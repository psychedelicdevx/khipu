# 5. Native code

This chapter describes how Khipu turns some functions and loops into machine code while the program runs: which ones qualify, what they are lowered to, how the Cranelift IR is built from that, how values cross into native code and back, and what happens when native code fails. It rests on `src/kernel.rs`, `src/jit.rs` and `src/native.rs`, with the instructions that enter native code in `src/vm.rs` and `src/compiler.rs`, and the WebAssembly backend in `src/wasmgen.rs`. [Chapter 14 of the book](../book/14-performance.md) says what a program's author needs to know; this chapter is for someone changing the compiler, and ends with what to check when it changes.

Every `excerpt` block below is copied from the file it names, and `python3 scripts/check-docs.py` fails if the file no longer contains it as written, so the code shown here is the code that runs.

## The pieces

A function or loop that has been lowered for native code is a *kernel*. It is made in two steps, and a third module owns the border between values and machine code.

```text
 parsed AST             kernel::Kernel              machine code
 (Source, LoopSource)   typed, flat, no Values      jit::Entry
        |                       |                        |
        |  kernel.rs            |  jit.rs                |  native.rs
        |  lower, lower_loop    |  compile               |  entry, call
        +---------------------->+----------------------->+  loop_entry, run_loop
             may refuse         |                        |  called from src/vm.rs
                                |  wasmgen.rs
                                +---------------> a WebAssembly module, for khipu web
```

- A `Source` is what lowering needs of a function: its name, parameters, annotated types, body and the names it captures. The bytecode compiler puts one on every function's `Proto`. A `LoopSource` is the same for one `while` or `for`: its statement, and the outer variables it uses with where each lives, a local slot or a global slot.
- A `Kernel` is the typed tree in `src/kernel.rs`: a `Signature`, the `Kind` of every local, and a body of `Stmt` and `Expr` in which every name is already a slot number. It has no `Value` and no Cranelift type in it, which is why two backends can read it.
- A `Native` is a compiled kernel ready to be called: the `target`, the leaked `Kernel` the boundary reads the layouts from, and the `generation` and `bindings` that say when it is stale.
- A `Tier` is the state of one function or loop, held in a `Cell` on its `Proto` or `LoopSource`:

```excerpt src/native.rs
pub enum Tier {
    Counting(u32),
    Rejected(u32),
    Native(Native),
}
```

Bytecode is always compiled first and always kept. Every way native code can decline, before it starts or after it fails, ends in running that bytecode, with the one exception described in [Faults that cannot fall back](#faults-that-cannot-fall-back).

## What qualifies

There is no separate analysis that decides whether something can be native. `lower` and `lower_loop` try to translate the body, and the first thing they cannot translate ends the attempt with `Rejected::Unsupported` and a phrase saying what it was. The phrase is not shown to anyone; it is there for whoever debugs the lowering.

### Kinds

Each expression is lowered together with its `Kind`, and each kind has one fixed layout in native code:

| Kind | In native code |
|---|---|
| `Num` | an `f64` |
| `Bool` | an 8-bit integer holding 0 or 1 |
| `Struct(layout)` | one value for each field, each a number or a bool; also used for records |
| `List(elem)` | three values: a handle, a data pointer, a length as `f64` |
| `Text` | a pointer to a buffer, with the character count beside it as `Num` |
| `Closure` | nothing: a closure held in a loop's variable takes no value in the kernel |
| `None` | an `f64` nobody reads: the result of a function that returns nothing |

A struct with no fields has no layout, so a function or loop that uses one stays on the bytecode.

A variable has one kind for the whole kernel. An assignment that would change it is refused with `a variable that changes type`.

For a function the kinds come from `assumed_signature`. A parameter with no annotation is assumed to be a number, and so is a return with no annotation, unless the body returns nothing or every `return` is a record literal with the same field names. An assumption can be wrong. The lowering may then refuse the body, and otherwise the boundary finds a value of another kind in the arguments and runs the call on the bytecode. A function's list parameters can only be `list<number>` and `list<bool>`.

For a loop the kinds come from the values. `loop_entry` looks at what each variable holds the first time the loop is reached, so a loop can take what no annotation describes: a record, an instance of a struct, a list of lists of numbers, a list of instances of one struct, a closure. An empty list has the representation of a list of numbers, so when a loop does not lower that way, `loop_entry` tries once more with every empty list taken as a list of bools.

### What is refused to keep one copy of the truth

Some refusals are there because native code has no way to do the thing: a string literal outside the case below, `match`, a nested function, making a list. The others are there because a kernel keeps copies of what the interpreter shares, and two copies could disagree:

- A struct variable is its fields, copied. `let q = p` is refused, and a kernel may write to or return only a struct it created, tracked in `fresh`, since the interpreter would share the instance.
- A list's data pointer and length are cached in the kernel's locals, and `push` can move the one and changes the other. So a list variable cannot be copied or assigned, `push` is allowed only on a list in `owned`, which holds the parameters of a root function and the list variables of a loop, and a call back to the root that passes a list is refused.
- A list of lists, and any row taken from it, is in `readonly`: no `push`, no store, and it cannot be passed to a function.
- Two lists of structs in one loop are refused, since they may share an instance.
- A loop variable that a called function also uses as a global is refused, since the kernel would hold it in two places.

A string is lowered only in a loop's own kernel, when it is built from literals and numbers and read only by `len`. `text` recognises those; any other use of a string reaches the ordinary path, which refuses it.

### Groups

A kernel calls other kernels directly and never calls the interpreter, so everything a function calls must qualify too. `resolve_group` finds the group by lowering repeatedly. It lowers the root; if that meets a call to a name it has no signature for, the error is `Rejected::Needs(name)`, the function is looked up, given an assumed signature and an index, and the whole group is lowered again from the start. It ends when everything lowers or anything is refused. The root is index 0, and a group holds at most 64 functions besides it. A call to the root's own name is looked up like any other, since the global may hold another function by now; it is index 0 only if the lookup gives back the root's own `Source`.

`Lookup::find` in `src/native.rs` decides what a name may resolve to: a function with no captures, declared at the top level, whose globals are the same store as the root's. The last condition keeps a module's helper from being confused with a function of the same name in the program that imports it.

There are fixed limits, all of 16: parameters, flat values in the parameters or in the result, and globals used by the group. They match the 16-slot buffers described in [Crossing the boundary](#crossing-the-boundary).

```js
struct Particle {
    mass: number,
    fixed: bool,
}

let calls = 0

fn weigh(p: Particle, scale: number) -> number {
    calls = calls + 1
    return p.mass * scale
}

let total = 0
for i in range(100) {
    let p = Particle { mass: i, fixed: false }
    total = total + weigh(p, 2)
}
print(total, calls)
```

```output
9900 100
```

The loop is one group of two kernels. `total` is the loop's only variable. `i` and `p` are locals of the kernel, and `p` is two of them. `weigh` takes three flat values, and `calls` is a global in the group's buffer. No instance of `Particle` is ever made.

## When something is compiled

A function is counted. `entry` is asked on every call of a Khipu function that the VM makes outside a preemptive VM, and compiles on the 1,024th call, or on the first if the body has a loop:

```excerpt src/native.rs
    let source = proto.source.as_ref()?;
    if count < CALLS_BEFORE_COMPILING && !source.looping {
        proto.tier.set(Tier::Counting(count));
        return None;
    }
```

A function with captures is rejected here; a closure is compiled only as the callee of a loop.

A loop is not counted. `native_loop` in `src/compiler.rs` emits a `Code::Loop` before the loop's own bytecode, holding the index of its `LoopSource` and the address after the loop. It emits none when the loop uses or calls a variable that lives in a cell, or when it has more than 16 variables. When the VM reaches `Code::Loop` it reads the variables and asks `loop_entry`, which compiles at once. If there is no kernel, or the kernel hands back `Ok(None)`, the VM simply goes on to the next instruction, which is the bytecode loop. If the kernel ran, the VM stores the variables and jumps past the loop.

`install` turns compiled kernels into `Native`s. A function that was compiled as part of someone else's group gets its own `Tier::Native` from the same compilation, unless its kernel reads captured variables. It is found by `Kernel::called`, the name the group reached it by, and not by `Kernel::name`, the name it was declared with, since two globals can have swapped functions. A thread that is no worker, such as a handler's in a server, looks in `SHARED` first: its code holds no address of a worker's `Wish`, so it depends on nothing but the kernels, and their text is the key. A server with 256 threads for its handlers compiles a loop once. `COMPILES` counts the groups that were compiled in the whole process, and after `MAX_COMPILES`, 2,000, nothing more is compiled. A thread also takes at most as many into use (`INSTALLS`). The bound exists because compiled code is never freed: [the audit](../docs/audit.md), finding 10b, records that reassigning a function in a loop otherwise leaked without end.

### When compiled code is thrown away

A kernel is compiled against what the names in it meant at that moment. When `SetGlobal` or `DefineGlobal` replaces a global that holds a function or a built-in, the VM calls `invalidate`, which adds one to the thread's `GENERATION`. A `Tier` of an older generation is not used: `entry` starts counting again, and `loop_entry` compiles again. A `Rejected` carries its generation too, so a function refused because of what it called gets another chance.

The generation belongs to a thread, while each task has its own copy of the globals, so there is a second check. `bound` compares the function and built-in in each slot the kernel resolved against the `Binding`s it was compiled with, every time a kernel is entered from the bytecode, by a call or by a loop. The audit, under "Kernels inside tasks", records the case that needed it: the main thread rebinding a function between two spawns.

## Building the Cranelift IR

`compile` in `src/jit.rs` takes a group and returns one `Entry` per kernel. It makes a new `JITModule` with `opt_level` set to `speed`, registers the addresses of the eight helper functions, declares every kernel before it defines any, so that they can call each other in any order, defines the slow path of `%` once for the group, and defines two functions for each:

- `k{index}` is the kernel, with a typed signature: the context pointer, for a loop also the pointer to its variables, then each flat parameter in its own type. It returns each flat result as a value.
- `e{index}` is a small wrapper with the one signature Rust calls, `Entry`. It loads the flat parameters from a buffer of `f64`, calls `k{index}`, and stores the results in another.

```excerpt src/jit.rs
pub type Entry = unsafe extern "C" fn(*mut Context, *mut f64, *mut f64) -> f64;
```

A bool travels through the buffers as 0.0 or 1.0, and an address as an `f64` with the same bits, which the wrapper turns back with `bitcast`.

Each group's code lies in memory of its own, because a page cannot be written to once it may be executed. If every group began at the start of its page, the code of many small functions would compete for the same few sets of the instruction cache, so `compile` first takes up to 15 KB that it does not use, a different amount for each group:

```excerpt src/jit.rs
    let skipped = group * 448 % 3072 + group / 48 % 4 * 4096;
```

At least 1 KB of the page is left after the gap, on machines with 4 KB pages too. [Experiment 26](../experiments/26-native-door.md) has the measurements.

### The shape of a kernel

Every kernel has the same frame around its body:

```text
 entry:      declare every local, set parameters, depth += 1
             depth > MAX_DEPTH ?  ---- yes ----> overflow: error = 1 ---+
                  | no                                                  |
 body:       the lowered statements                                     |
                  |        |  a check fails: fault(kind, line) ------>  propagate
                  |        |  a call returned with error != 0 ------->  |
                  | return                                              |
 exit:  <---------+-----------------------------------------------------+
             free text buffers, store a loop's variables, depth -= 1, return
```

There is one exit. A normal return, a fault and a fault in a callee all reach it, so what must happen on every path, freeing the text buffers and taking the depth back down, is written once. On a failing path the results are `failure_values`, `NaN` and 0, which nobody reads.

Each local of the `Kernel` becomes a Cranelift `Variable`, set with `def_var` and read with `use_var`. `cranelift_frontend` turns those into SSA values and block parameters, so the lowering never builds a phi for a variable itself; it does so by hand only for a value that is not a variable, such as the result of a `&&` that is stored or returned, or of the two paths of `%`. For this to work each block must be sealed, with `seal_block`, once every branch to it has been created. For most blocks that is as soon as they are entered. A loop's header is sealed after the body, when the jump back exists, and a `for` loop's `latch`, where `continue` goes, after the body too.

`terminated` records that the current block already ends in a jump, after a `return`, `break` or `continue`. `block` stops there, since Cranelift does not accept an instruction after a terminator. An `if` whose two arms both terminate leaves a `merge` block no one jumps to, and that block is given a jump to `exit` so that it is well formed.

### Small kernels are put inline

A call from one kernel to another costs little, but a function like `fn double(n) { return n * 2 }` does even less. `resolve_group` sets `small` on a kernel whose body has fewer than `LARGE`, 48, statements and expressions, no loop and no text, with everything it calls counted in. Where a kernel calls a small one, `Lowering::inline` lowers the callee's body in place, as often as it is called. `Effects` in `src/kernel.rs` does the counting together with its other work. A function that calls itself, or that two functions reach through each other, counts itself again on each round and so is never small.

The inlined body gets its own set of variables from `bind`, the function that sets up the parameters of any kernel, and its own `exit` and `propagate` blocks, which lead back into the caller. Three things stay as with a real call:

- **The recursion limit.** `deeper` is the depth of the kernel that holds the code and `inlined` the number of calls inlined at this place, one in the other. The body begins with a comparison of the two against `MAX_DEPTH` and faults as the call would. The depth in the context is not changed, since nothing in between reads it.
- **Faults.** A failed check stores the line of the callee, and the way back goes through each `propagate` in turn. The list of calls below an error comes from running again on the bytecode, as for every kernel.
- **A function given a new value.** What a name means is decided for the group as a whole and checked where the group is entered, so it makes no difference whether the body stands in the caller or beside it.

The kernel of a small function is still compiled on its own, since the bytecode calls it through its `Entry`. The questions about [giving way](#the-checks-that-let-a-loop-give-way) are answered from the group, not from what is left of its calls: a loop that calls a small function checks at the end of each turn, as it did when the call was made.

A loop that makes no call at all after this, which `resolve_group` notes as `stays`, holds the globals of its group in variables of their own. It loads them from the buffer at its start and stores them at `exit`, which every path passes, so that a counter kept by a closure can stay in a register for the whole loop. A kernel that does call another reads and writes the buffer each time, because the callee may too.

### Expressions that need care

- **Indexing.** `in_range` checks that the index is whole, not negative and less than the length, all in `f64`. Each of the three comparisons is false for `NaN`, so `NaN` fails. Only then is the index converted with `fcvt_to_sint_sat`, which saturates rather than trapping, multiplied by the element's size and added to the data pointer. A `for item in list` skips the check, because its counter was compared with the length at the head of the same turn and a kernel never shortens a list.
- **Indexing by a loop's variable** is checked once, before the loop, when that is possible. `turns` in `src/kernel.rs` lowers the body of a loop and notes each access to a list outside the loop at the variable, or at the variable plus or minus a whole number written out. If nothing in the body could spoil the result, the body is lowered a second time with those accesses marked as proven, which is a line of `None`, and the two loops go into the arms of an `If`. When every index the loop can reach is inside its list the loop without those checks runs, and otherwise the loop with all of them, so a loop that is going to fail runs up to the turn that fails exactly as if there were no other. [Experiment 22](../experiments/22-bounds-once.md) has the measurements. What has to hold:
  - The loop has no other loop in its body, so a body is never lowered more than twice.
  - No list whose access is proven is pushed onto in the body.
  - A `for` over a range never assigns its variable. The range starts at 0 or later and ends no later than the list, each moved by the access's offset. The address then comes from the 64-bit counter.
  - A `while` has `i < limit` or `i <= limit` as its condition or as one side of an `&&`, its last statement is `i = i + step`, `i` is assigned nowhere else, and neither `limit` nor `step` changes. `i` and `step` are whole and not negative when the loop starts. The limit may be fractional, so it is compared with the length less the offset, which is exact, and not the limit plus the offset with the length, which is rounded.
- **`push`** calls a helper with the handle, the address of the `Vec`. The helper returns the data pointer after the push, and the kernel replaces its cached pointer and adds one to its cached length.
- **`%`** takes the integer `srem` when both sides are whole, smaller than 2^53 and the divisor is not zero, and otherwise calls Rust's `%`. `srem` traps on a zero divisor, so that test is not only for speed. `fcopysign` then gives the result the sign of the left side, which an integer remainder of zero has lost. Rust's `%` is reached through `define_remainder`, a small function with the calling convention `PreserveAll`. An ordinary call may overwrite the floating-point registers, so Cranelift would keep every running total of the loop on the stack, on the quick path too. A function with that convention cannot return a value, so the answer goes through the context.
- **Bit operations** convert both sides to `i64`, do the one instruction and convert back. A single branch then checks everything that can be wrong: that each side is whole and within 53 bits and a sign, that a shift is by 0 to 53 places and that `<<` lost nothing. It leaves with `BITS` plus the place of the operator in `BIT_OPS`, and `bits` in `src/value.rs`, which the virtual machine uses for every such operation, is run once more on the two numbers to write the error. A bit operation inside another hands its `i64` on as it is, and a whole constant is one from the start, so `(x << 5) & 0xff` converts and checks `x` once.
- **A condition** of an `if` or a `while` is never made into a bool when it is built from `&&`, `||` and `!`. `branch` gives each part its own jump to the block that follows from it, so Cranelift sees that the body runs only after every part of a `&&` was computed, and does not compute the same thing again there.
- **A range** has its bounds checked once by `Stmt::Whole`, before the loop: finite and whole. The loop then counts in a 64-bit integer, converted from the bounds with the same saturation as the bytecode's `range`, and converts it to an `f64` for the loop's variable on each turn. A counter kept as an `f64` would stop moving at 2^53.
- **An item of a list of structs** is read at `row * width * 8 + field * 8` in a table of `f64`, since every field, a bool too, takes one slot.

## Crossing the boundary

`call` and `run_loop` in `src/native.rs` do the same three things: unpack the values into a buffer, run, and put back what changed. The buffer is `[f64; 16]`, and `arguments` fills it, checking each value against the kind the kernel was compiled for. Any mismatch returns `None`, which becomes `Ok(None)` and sends the caller to the bytecode. Nothing is assumed because it was true last time.

A function called from the bytecode may be only a few instructions long, so for `call` the way in and out is a cost that counts. When all parameters are numbers and bools, `Native::plain`, `plain_arguments` fills the buffer and none of the borrows and tables below are set up. Everything else is in `call_with_lists`, a function of its own, so that the short way does not save registers for it.

What each kind puts in the buffer:

- A list of numbers or bools puts the address of its `Vec`, its data pointer and its length. The list is borrowed mutably and the borrow is kept in `Held` until the kernel has returned. If the same list arrives twice, the second borrow fails and the call runs on the bytecode, so one list never has two cached lengths.
- A list of lists puts a pointer to a table with a data pointer and a length for each row. The outer list and every row are borrowed for the call. A row that is also passed as a list of its own fails one of the two borrows.
- A list of structs is copied into a table. `items_table` refuses a list that holds one instance twice, since a write through one row would not be seen through the other. `write_items` copies the table back into the instances afterwards.
- A record or an instance puts its fields, found by name for a record. When the kernel also takes a list of structs, `items_table` refuses an instance that is both in a variable and in the list, since the variable's fields are a copy that a write through the list would not change.

A returned record or struct is built from the same buffer. `Native::shape` keeps the field names of a record, so that all records from one function share them as they do on the bytecode, and `Kernel::returned` keeps the slot of the struct's type.

Globals and captured variables go through a second buffer of 16 slots. `load_globals` fills it, checking kinds again, and `store_globals` writes it back if a kernel of the group assigns to any of them:

```excerpt src/native.rs
    let outcome = run(native, raw, out, Some(&mut buffer), depth, turns);
    if native.kernel.writes_globals && !matches!(outcome, Ok(None)) {
        store_globals(native, globals, values, &buffer);
    }
    outcome
```

So a write to a global inside a kernel is not visible until the kernel has ended, and is never visible if the kernel is going to be run again on the bytecode.

A loop may also call a closure held in one of its variables. The kernel was compiled from that closure's `Proto`, so `run_loop` first checks that the variable still holds a closure made from the same `Proto` and sharing the same globals. A second closure made by the same function passes, and its own cells are loaded; any other function fails, and that entry runs on the bytecode. Two buffer slots that reach the same cell are refused by `load_globals`.

## The context

Native code reports through one structure, passed by pointer to every kernel:

```excerpt src/jit.rs
#[repr(C)]
#[derive(Default)]
pub struct Context {
    pub depth: u32,
    pub error: u32,
    pub line: u32,
    pub wrote: u32,
    pub index: f64,
    pub length: f64,
    pub globals: usize,
    pub remainder: f64,
    pub turns: usize,
}
```

The generated code reads and writes it by offset: `depth` at 0, `error` at 4, `line` at 8, `wrote` at 12, `index` at 16, `length` at 24, `globals` at 32, `remainder` at 40 and `turns` at 48. Except for the last two, which are `REMAINDER` and `TURNS`, those offsets are plain numbers in the lowering, not computed from the structure, so the fields cannot be moved without changing them.

- `depth` starts at the number of frames the interpreter has, so recursion that alternates between bytecode and native code is counted once. Each kernel adds one on entry and takes one off at its exit.
- `error` is 0 while all is well, and otherwise says which fault happened.
- `line`, `index` and `length` describe the fault.
- `wrote` is set to 1 by every store into a list, every `push` and every store into a list of structs.
- `globals` is the address of the globals buffer, or 0 when the kernel uses none.
- `remainder` is where the slow path of `%` leaves its answer.
- `turns` is the address of a `Turns`, in which a `for` loop that leaves early notes where it was, or 0 for a function's kernel.

`run` makes a new `Context` on the stack for each call.

## The five faults

There are five ways a kernel can fail:

```excerpt src/jit.rs
pub const TOO_DEEP: u32 = 1;
pub const NOT_WHOLE: u32 = 2;
pub const OUT_OF_RANGE: u32 = 3;
pub const BROKEN_CONTRACT: u32 = 4;
pub const STOPPED: u32 = 5;
```

| Fault | Raised by | Writes |
|---|---|---|
| `TOO_DEEP` | the `overflow` block, when `depth` passes `MAX_DEPTH`, 10,000 | `error` |
| `NOT_WHOLE` | `Stmt::Whole`, when a range's bound is fractional, infinite or `NaN` | `error`, `line` |
| `OUT_OF_RANGE` | `in_range`, when an index is not whole, is negative or is past the end | `error`, `line`, `index`, `length` |
| `BROKEN_CONTRACT` | `Stmt::BrokenContract`, when a `requires` or an `ensures` does not hold | `error` |
| `STOPPED` | a [check](#the-checks-that-let-a-loop-give-way) at the prompt, after Ctrl-C | `error` |

Everything else that could go wrong is ruled out when the kernel is lowered, or has an answer: a division by zero gives an infinity or `NaN` as it does on the bytecode.

A kernel does not unwind. After each call to another kernel it loads `error` and, if it is not 0, jumps to `propagate` and leaves through its own `exit`. The fault travels up in this way until the wrapper returns to `run`, which looks at the context:

```excerpt src/native.rs
        if context.wrote == 0 {
            return Ok(None);
        }
        Err(fault(&context))
```

If nothing was written, the fault is dropped and the answer is `Ok(None)`: the kernel had no effect anyone could see, so the interpreter runs the same call or loop from the start on the bytecode, meets the same problem and reports it in its own way. The kernel's fault is only a signal to start over. This is the ordinary case:

```js
let xs = [1, 2, 3]
let seen = 0
for i in range(5) {
    seen = seen + xs[i]
}
```

```error
error[K401]: index 3 is out of range, the length is 3
 --> main.kp:4
  |
4 |     seen = seen + xs[i]
  |     ^^^^^^^^^^^^^^^^^^^
  = with i = 3
```

### Contracts

The parser has already turned a contract into an `if` whose `else` calls `contract#` with a message, as [the chapter on the front end](frontend.md) describes, so its condition is lowered like any other and may use whatever a kernel can hold. The call becomes `Stmt::BrokenContract`, and its message is not lowered. The kernel leaves, and the bytecode evaluates the contract again and words it, with the value of each parameter, the line of the caller for a `requires`, and the list of calls.

That works only when the bytecode can run the call or the loop again, so a contract must never fail after a write to a list. `checks_after_writing` in `src/kernel.rs` looks for that in a finished group. It follows each kernel from its first statement with one question, whether something may have been written by now, goes through the body of a loop a second time if the first left a write behind, and takes a call to stand for everything its callee may write and check. If any contract is reached with the answer yes, the whole group is refused and stays on the bytecode. These are refused:

- an `ensures` on a function that writes to a list or pushes onto one, since it is checked after the body;
- a loop that writes to a list and calls a function with a contract, since the second turn checks it after the first turn's write;
- a function that writes to a list and then calls one with a contract.

A `requires` on a function that writes is fine when the function is called from the bytecode, since the parameters are checked before the body. A write to a global, a captured variable, a struct the kernel made or a loop's own variable does not count: it is dropped with the buffer or the kernel.

An `ensures` also puts each `return` in a block of its own, `if true { ... }`. Lowering takes such a block as the statements in it, and leaves out what comes after a statement that always leaves, since a function without a declared result ends in a second copy of its checks that nothing reaches.

`costs` is not part of the body, so it never kept a function out of native code. `khipu test` measures it with `run_with_budget`, which runs everything on the bytecode and counts there.

### Faults that cannot fall back

If the kernel had written into a list, which cannot be so for a broken contract, running it again would write a second time. An element that had gone from 1 to 2 would go to 3, and a list pushed onto once would be pushed onto twice. So when `wrote` is set, `run` returns the fault as an error, and the interpreter does not touch that call or loop again. The audit has the case under "No double writes from a failed kernel": before the change a function that added one to an element and then failed, called twice, left the element four higher instead of two.

Only a write to a list sets `wrote`. A write to a global or a captured variable does not, since it is still in the buffer, and dropping the buffer undoes it. The same is true of a loop's own variables. When a fault is raised, those buffers are written back first, so the program is left in the state it had reached when the fault happened.

`fault` builds the message from the context. For an index it calls `position` in `src/vm.rs`, the function the bytecode calls, with the recorded index and length, so the two cannot word it differently:

```excerpt src/native.rs
            jit::OUT_OF_RANGE => {
                crate::vm::position(&Value::Number(context.index), context.length as usize)
                    .err()
                    .unwrap_or_default()
            }
```

The line comes from the lowering. `Lowering::block` in `src/kernel.rs` sets `line` for each statement, and the statements and expressions that can fault, `Whole`, `IndexList`, `IndexRow`, `ItemField` and the two stores, carry it as a number into the IR, where `fault` stores it as a constant. This is the last program with a write added before the failing line:

```js
let xs = [1, 2, 3]
let seen = 0
for i in range(5) {
    xs[0] = xs[0] + 1
    seen = seen + xs[i]
}
```

```error
error[K401]: index 3 is out of range, the length is 3
 --> main.kp:5
  |
5 |     seen = seen + xs[i]
  |     ^^^^^^^^^^^^^^^^^^^
```

The message and the line are the same, and `with i = 3` is gone: `i` was a local of the kernel, and the context has no room for it. A fault raised from native code says less than the bytecode in three ways, each of which follows from what the context holds.

- **The line is the statement's.** `expression` lowers an `Expr::Line`, which marks the part of a statement that starts on a later line, by dropping the line. In a call written over several lines, the bytecode names the line of the argument that failed and native code the line the statement starts on.
- **`TOO_DEEP` has no line at all.** The `overflow` block does not know which statement called it. `line` stays 0, `Fault::line` is `None`, and the VM reports the error where native code was entered: the line of the call, or of the loop.
- **Kernels called by kernels are not in the trace.** The VM adds the function it called, since it knows that one:

```js
fn bump(xs: list<number>, at: number) -> number {
    xs[0] = xs[0] + 1
    return xs[at]
}

let counts = [0, 0, 0]
for i in range(100) {
    bump(counts, 1)
}
print(counts)
bump(counts, 5)
```

```error
error[K401]: index 5 is out of range, the length is 3
 --> main.kp:3
  |
3 |     return xs[at]
  |     ^^^^^^^^^^^^^
  = in bump(xs = [101, 0, 0], at = 5), called on line 11
```

`xs[0]` is 101 in the trace: the hundred calls of the loop, and one from the call that failed.

## Why the unsafe code is sound

The code outside the WebAssembly build has six `unsafe` blocks, five in `src/jit.rs` and one in `src/native.rs`, not counting the tests. Each carries a `SAFETY` comment. This is what each one needs and what provides it.

| Where | What must be true | What makes it true |
|---|---|---|
| `compile`, `transmute` to `Entry` | The address is code with the signature `Entry` describes, and stays mapped | `define_entry` gives every wrapper that signature. The `JITModule` is leaked, so nothing can free its memory |
| `run`, the call to `target` | The context, both buffers and the globals buffer are valid for the whole call and large enough | They are owned by `run` and its callers. `valid_signature` and `Lowering::global` keep every index below 16 |
| `grow`, `&mut *list` | The handle points at a live `Vec` of the right element type that nothing else uses | `arguments` takes the address from a list it holds borrowed mutably in `Held` until after the call, matching `List::Numbers` with `Elem::Num` and `List::Bools` with `Elem::Bool`. `push` onto a list of any other kind, or one not in `owned`, is not lowered |
| `text`, `&mut *text` | The buffer is alive and not aliased | Each `Text` local gets its own from `text_new` in the entry block, and no expression copies a `Text` |
| `text_free`, `Box::from_raw` | The buffer came from `Box::into_raw` and is freed once | The only call is in the kernel's single `exit` block, once for each `Text` local |
| `literal`, `(*literal).as_str()` | The string lives as long as the code | `Lowering::literal` in `src/jit.rs` leaks it |

These blocks are the smaller part of it. The generated code loads and stores through raw addresses that Rust does not check, all marked `MemFlagsData::trusted()`, which promises Cranelift that the address is aligned and cannot trap. That promise rests on the following.

- **Every index is checked against the length that goes with the pointer.** Pointer and length are read together, from the buffer or from one row of the table, and only `push` changes them, which updates both. An access whose line is `None` was checked before its loop: every value the variable takes lies between its first and the loop's limit, which were compared with 0 and with the length, and the list was declared outside the loop and is not pushed onto in it, so its pointer and length are those that were compared.
- **A cached data pointer is never stale.** Only `push` can move a list's memory. It is allowed only where the kernel that caches the pointer is the one that pushes, and no kernel that was passed a list can grow it. No interpreter code runs during a kernel, so nothing else can.
- **A bool in memory is 0 or 1.** A kernel stores bytes directly into a `Vec<bool>`, where any other byte would be undefined behaviour. Every bool in the IR comes from a constant, a comparison, or an operation on two such values, and `!` is an exclusive or with 1.
- **Buffers do not overlap where it matters.** `call` passes one buffer for both arguments and results, which is sound because the wrapper reads every argument before it stores a result. `run_loop` passes two, because a loop's kernel writes its variables back into the argument buffer at its exit, and the wrapper stores its result after that.
- **The stack is large enough for `MAX_DEPTH` kernels.** Nothing in a kernel looks at the stack pointer; the depth count is what stops recursion. So `define_kernel` asks Cranelift for the size of the frame and refuses a function whose frame is larger than `LARGEST_FRAME`, half the stack divided by `MAX_DEPTH`, and the function stays in bytecode. A function that keeps 850 numbers across a call to itself, each made with `%`, came to 13,616 bytes, just over it. The top level, HTTP workers and the workers of tasks all have a stack of 256 MiB, which for a task is also enough for the others that its worker may run on top of a paused calculation.

## Loops inside tasks

How a loop in a task compiles, and how it gives way to the worker's other tasks, is described in [the chapter on the scheduler](scheduler.md#loops-inside-tasks). What matters here is which gate applies where. A function's kernel needs `!self.preemptive`, and a loop's, woven or not, needs `!self.budgeted`:

| VM | `preemptive` | `budgeted` | Functions | Loops |
|---|---|---|---|---|
| top level | no | no | native | native |
| HTTP handler | no | no | native | native |
| task | yes | no | bytecode | native |
| `run_with_budget` | yes | yes | bytecode | bytecode |

The gate is on entering native code from the bytecode, not on what a kernel calls. A loop inside a task still calls the functions of its group natively.

A fault in a task's loop follows the same rules. If the kernel wrote nothing, the loop runs again on the bytecode; if it wrote, the `Fault` becomes the task's error at the recorded line. Either way `report` in `src/task.rs` prints it as it prints any other error of a task.

### The checks that let a loop give way

Code compiled on a worker of the tasks, where `task::wish()` answers, has checks that no other code has. They read the `Wish` of that worker, words whose address is a constant in the code, since each worker compiles its own copy. The top level and the HTTP handlers run without them, except at the prompt in a terminal, whose thread has a `Wish` of its own in `src/interrupt.rs` that Ctrl-C presses. There are three places:

| Where | Reads | When asked |
|---|---|---|
| the end of a turn of the kernel's outermost loop | `wish.leave` | jumps to `exit` with the value `LEFT` |
| the end of a turn of any other loop | `wish.limit`, against 0 | calls `khipu_pause` and goes on |
| the start of every kernel | `wish.limit`, in place of the constant `MAX_DEPTH` | calls `khipu_pause`, unless the depth is really too great |

The body of a loop can be so small that reading a word each turn costs a quarter of its time. A `for` loop whose body has no loop and no call therefore runs in pieces of `PIECE`, 4,096 turns: its header compares the position with the end of the piece instead of the end of the loop, and the check stands where a piece ends. A `while` has no position to count by and checks each turn.

The loads are marked volatile. Without that Cranelift would see that nothing in the loop writes to the address and load it once, before the loop. Everything that happens after a check says yes is in blocks marked cold, and `khipu_pause` is called through a small function with the convention `PreserveAll`, like the slow path of `%`, so that the call does not make Cranelift keep the loop's values in memory.

Leaving is an ordinary exit: the loop's variables are written back, and `run_loop` answers `Some(true)` in place of `Some(false)`. A `while` has no other state. A `for` has its position and its end, which the program cannot see, so it stores them in `Turns`; when the loop is entered again `Stmt::Begin` takes them from there instead of working out the range, which would run the program's own expressions a second time. A position beyond 2^53 has no exact number, and such a loop goes on without leaving.

A loop over a list of lists or of structs does not leave, since entering it again would build its table from the whole list. It pauses instead.

After each `khipu_pause` the code reads `wish.stop`, which only Ctrl-C at the prompt sets, and raises `STOPPED` if it is not 0. A kernel that wrote nothing then runs on the bytecode, where `Vm::execute` looks at the same flag every `SLICE` turns; one that wrote ends the program there.

## Woven loops

Several tasks at the same loop can run it in one kernel, `weave` in `src/kernel.rs`. When the worker does this is described in [the chapter on the scheduler](scheduler.md#loops-woven-together). The body of the loop is lowered once for each copy, each time with variables of its own, and the copies are put one after the other into one loop:

```text
 left = 100000
 while left > 0 && condition of A && condition of B {
     body of A
     body of B
     left = left - 1
 }
 return which conditions still hold, and left
```

The result is an ordinary `Kernel`, so `src/jit.rs` knows nothing about it. It takes the variables of all copies, which must fit in the 16 slots of the buffer, and writes them back like those of any loop.

It stops before a turn in which any copy would not run, so every copy has always done whole turns, in its own order and with its own values. No result is computed in another way than alone. A copy that is not finished goes on from its variables. That works because a `while` has no other state: its body declares its own names again in every turn. A `for` has a counter that is not one of the program's variables, so it is not woven. Neither is a `while` inside a loop that is compiled as a whole.

What qualifies is narrow, so that a woven kernel has no way to fail: the variables are numbers and bools, and the body holds only assignments, `let` and `if`. There are no lists, calls, inner loops, `break`, `continue` or `return`. Nothing in such a loop can raise an error, so the question whose error it is does not come up.

`worth_weaving` decides how many copies, from two numbers that `Pace` reads off the lowered body. The chain is how many cycles a turn needs to wait for the turn before, with a fixed latency for each operation. The work is how many instructions a turn has, divided by eight for what the core retires in a cycle. Copies gain as long as their work fits into the chain of one. A loop that should gain less than 1.5× with two copies is left alone. The numbers were measured on an Apple M5.

`run_woven` in `src/native.rs` compiles a kernel for one, two and four copies when each is first needed. It keeps account of the turns each entry was good for. A loop that is entered again and again for a few turns loses more by coming together than it gains, and is not woven again on that worker.

A woven kernel has none of [the checks that let a loop give way](#the-checks-that-let-a-loop-give-way). `weave` compiles and runs it between two tasks, when `CURRENT` is empty, so `task::wish()` answers `None`. The count of turns in the loop does their work.

## WebAssembly

In a browser there is no Cranelift. `khipu web` compiles kernels when the page is built: `page` in `src/web.rs` parses the program, `group_all` in `src/kernel.rs` lowers every top-level function and every loop it can, and `module` in `src/wasmgen.rs` writes the bytes of a WebAssembly module by hand. The page holds that module, a table of the kernels' names and arities, and the interpreter itself compiled to WebAssembly.

At run time the interpreter in the page goes through the same `src/native.rs`, lowering included, with another `backend`. Its `targets` does not compile. It looks up each kernel of the group in `KERNELS`, by name and arity, and declines if one is missing. A loop's name is its owner, line and index joined together, from `LoopSource::key`. `run` calls the page's `native_call`, which sets the module's depth and calls the export.

`wasmgen` reads the same `Kernel` as `jit.rs` and differs in these ways:

- It takes only numbers and bools. `unsupported_kernel` refuses globals, lists, structs, strings, closures and functions that return nothing. `module` returns an error if any kernel it was given is refused, and `page` then embeds an empty module, so the whole program runs on the bytecode in the browser.
- WebAssembly has structured control flow, so instead of blocks there are nested `block`, `loop` and `if`, and a branch names how many of them to leave. `labels` counts the open ones, and `break`, `continue` and the jump to the exit are worked out from it.
- A loop kernel returns all of its variables, as a function with several results, instead of writing them through a pointer.
- The context is two exported globals, `depth` and `error`. There is no line and no `wrote`: with no lists there is nothing a kernel can write that anyone could see, so every fault falls back to the bytecode.
- `%` is a function of its own, `remainder_body`, at index 0 of the module, since WebAssembly has no such instruction for `f64` and the module imports nothing.
- Bit operations are refused, so a function or loop with one runs as bytecode there.
- `group_all` runs before the program does, so it has no values to look at. It takes every variable of a loop to be a number, and no global to have a kind.
- Contracts are not lowered: `group_all` leaves `Outer::native` off, so in a browser a function with one stays on the bytecode.
- A range's counter is an `f64`, so the check on its bounds also fails a bound past 2^53, and the loop runs on the bytecode.

A stack overflow in the browser is an exception in JavaScript rather than a fault. The page catches it and sets `error`, and the interpreter runs the call again.

## Reviewing a change to the native tier

A change here is safe when every one of these still holds.

- **Native code gives the interpreter's answer or none.** A new construct is lowered only if every value it can produce, `NaN` and `-0` included, and every error is the same as on the bytecode. The way to test it is to run one program both ways, which `agree` in `src/jit.rs` and the tests in `src/native/tests.rs` do; a call to `print` in a branch never taken keeps a function or loop on the bytecode.
- **The kind of every value stored is the kind of its slot.** `operand` checks it, and `expression` alone does not. A `def_var` with a value of another type is a panic inside Cranelift, not a refusal, so a lowering that uses `expression` must compare the kind itself.
- **The shape is checked on every entry.** What `loop_entry` learned about the values is true only of that entry. A new kind needs its check in `arguments`, and that check must return `None`, never panic, on any value a program could put there, an empty one too.
- **Names mean what they mean at that place in the source.** Lowering resolves names again, from the AST, after the bytecode compiler has already done so. Shadowing, a function held under another name, and a global replaced after compiling are where the two can disagree. `loop_names` follows scopes for the same reason: a name bound inside a loop does not hide the outer variable of that name from the rest of it.
- **Every write that outlives a failed kernel sets `wrote`.** A new store into something the interpreter can see must call `wrote`, or a fault after it runs the write twice. A store into a buffer that is dropped on `Ok(None)` must not need to.
- **Every fault is known to both sides.** A new kind needs a constant, a case in `fault` in `src/native.rs` with the interpreter's own wording, a line, and a jump to `propagate`. The last arm of that `match` is the recursion message, so a forgotten kind is reported as too much recursion.
- **Every path leaves through `exit`.** A block that returns directly leaks the text buffers and leaves `depth` too high.
- **No two copies of one thing.** A list, instance, global or cell that reaches a kernel twice must be refused, at lowering if it can be seen there and otherwise at the boundary. The borrows in `Held` do this for lists, `items_table` for instances and `load_globals` for cells.
- **A kernel never calls back into the interpreter.** The borrows and the cached pointers rely on it.
- **`Context` and its offsets change together.** So do the 16 slots of the buffers and the limits in `valid_signature` and `Lowering::global`.
- **No contract is checked after a write.** A new statement or expression needs a case in `Effects` in `src/kernel.rs`, which says whether it writes to something that outlives the kernel.
- **`wasmgen.rs` refuses what it does not emit.** A new `Stmt` or `Expr` needs a case in `unsupported_kernel`, or in the emitter; its last arms are `unreachable!()`.
- **Compiled code is leaked, so compiling is bounded.** Anything new that compiles goes through `install` and its count.

The tests are in `src/jit.rs` (`recursion_and_arithmetic_match_the_interpreter`, `runaway_recursion_is_an_error_not_a_crash`, `list_kernels_reject_what_they_cannot_keep_in_step`, and one for each kind that lists what must be refused), `src/native/tests.rs` (`a_kernel_that_fails_after_a_list_write_raises_without_writing_twice`, `a_kernel_that_fails_after_a_push_raises_without_pushing_twice`, `native_code_keeps_every_rule_of_the_interpreter`, `a_task_loop_sees_a_callee_rebound_between_spawns`), `tests/native_memory.rs`, which crosses into native code half a million times and checks that memory stays flat, and `tests/wasm_kernels.rs`, which runs the emitted module in `node` and is skipped where `node` is not installed.
