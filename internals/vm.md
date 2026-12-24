# 3. Bytecode and the virtual machine

This chapter describes how a checked program becomes instructions and how the instructions run: what the compiler produces for a function, where variables live, how loops, `match` and contracts compile, how functions, methods and built-ins are called, and how an error finds its line and its calls. It rests on `src/compiler.rs` and `src/vm.rs`, with the start of a program in `src/interpreter/mod.rs`, the contract clauses in `src/parser.rs`, and the built-ins in `src/stdlib.rs` and `src/prelude.kp`. The rules a program sees are in the reference, mainly [Expressions](../reference/03-expressions.md), [Statements](../reference/04-statements.md), [Functions and contracts](../reference/05-functions-and-contracts.md) and [Errors](../reference/09-errors.md).

Two neighbours have their own chapters. How a value is laid out and freed is in [Values and garbage collection](memory.md). How a function or loop becomes machine code is in [Native code](jit.md); this chapter stops at the point where the VM hands one over.

## The pieces

`Interpreter::execute` runs a program in four steps: the checker reads it, `compile_script` turns it into a `Proto`, `sync_globals` makes room for the globals the compiler numbered, and `Vm::run` runs the `Proto`.

```text
 Block (syntax) --compile_script--> Proto --Vm::run--> Closure --> execute()
                                     code, constants,   Proto,       frames: callers
                                     inner protos       captures,    stack:  values
                                                        globals
```

A `Proto` is what the compiler knows about one function, and the top level of a file is one too, with no name and no parameters. It does not change once the program runs, apart from the caches and tiers named below.

- `code` is the list of instructions, and `lines` holds the source line of each, at the same index.
- `constants` holds the numbers and strings the code uses, and also the names of fields and methods. An equal string is stored once; numbers are not compared.
- `protos` holds the functions written directly inside this one, and `captures` says where a closure of this function finds each variable it takes from outside.
- `shapes`, `structs`, `enums` and `patterns` hold what does not fit in an instruction: the field names of a record or struct literal, the declarations, and the tests of `match` arms.
- `locals` says which local is in which slot between which instructions. Only errors read it.
- `caches` has one entry for each instruction, which an instruction that reads a field uses to remember where it found it.
- `source`, `loops`, `tier`, `top_level` and `kernel_struct_layouts` are there for native code.

A `Closure` is a `Proto` with its captured cells and the globals of the module it was made in. The `Vm` has one `stack` of values for all calls, and a list of `Frame`s, one for each caller that is waiting:

```excerpt src/vm.rs
struct Frame {
    closure: Rc<Closure>,
    ip: usize,
    base: usize,
    return_to: usize,
}
```

`ip` is the next instruction, `base` is where the function's slot 0 lies on the stack, and `return_to` is how far to cut the stack when it returns. The function that is running is not in `frames`. `execute` keeps its four fields in local variables and pushes them as a `Frame` only when it calls, yields or blocks.

## The instructions

`Code` in `src/compiler.rs` is an enum, and its operands are numbers: a slot, an index into one of the tables above, a count, or the index of an instruction to jump to. Most instructions take their operands from the top of the stack and leave their result there.

| Group | Instructions |
|---|---|
| Values | `Constant`, `None`, `True`, `False`, `Pop`, `PopN` |
| Variables | `GetLocal`, `SetLocal`, `MakeCell`, `GetCell`, `SetCell`, `GetCaptured`, `SetCaptured`, `GetGlobal`, `SetGlobal`, `DefineGlobal` |
| Operators | `Add` to `NotEqual`, `Negate`, `Not` |
| Jumps | `Jump`, `JumpIfFalse`, and for `&&`, `\|\|`, `??` and `?.` the forms that keep the value they tested: `JumpIfFalseKeep`, `JumpIfTrueKeep`, `JumpIfNotNoneKeep`, `JumpIfNoneKeep`; `CheckBool` tests the right side of `&&` and `\|\|` |
| Calls | `Call`, `CallGlobal`, `Invoke`, `Return`, `Closure` |
| Data | `List`, `Record`, `MakeStruct`, `Index`, `SetIndex`, `GetField`, `SetField`, `MakeStructDef`, `MakeEnumDef` |
| Strings | `TextStart`, `TextConst`, `TextLocal`, `TextValue`, `TextFrom`, `TextAdd` |
| `x = x + a + b` | `AddToLocal`, `JoinLocal`, `AddToUnder`, `JoinGlobal` |
| `match` and `for` | `Test`, `Squash`, `MatchFail`, `IterInit`, `ForNext` |
| Modules | `Import`, `ImportName` |
| Native code | `Loop` |

The rest are combined: each does the work of two or three of these. `BinaryLocals(a, b, op)` is two `GetLocal`s and an operator, `ReturnLocal(slot)` is `GetLocal` and `Return`, `PopJump(count, target)` is `PopN` and `Jump`.

### Fusing

Fusing happens while the code is written, not in a pass afterwards. `emit` shows each new instruction and the end of the code so far to `fuse`, which either gives nothing or says how many instructions to take back and what to put in their place. `jump_unless` does the same for a condition, so that a comparison and its jump are one instruction.

An instruction may only be taken back if nothing jumps to the place after it. `here` records the latest place that is, or will be, the target of a jump, in `FnState::label`, and `fuse` keeps away from it:

```excerpt src/compiler.rs
    let free = |back: usize| label + back <= len;
```

`patch`, which fills in the target of a jump written earlier, always aims at the current end of the code and goes through `here`, so it moves the label too.

A few statements choose the shorter form directly. `x = x + e` and `x = x - e`, when `x` is a global or a local without a cell, compile to `e` followed by `UpdateGlobal` or `UpdateLocal`, or to `UpdateGlobalConst` or `UpdateLocalConst` when `e` is a number written out. So `x` is read after `e` has run, not before. In the VM the `update!` macro changes a number in place, and appends to a string in place through `Rc::make_mut`, which copies only a string that has another owner. [Experiment 5](../experiments/5-strings-without-the-allocator.md) measured what losing that would cost: building a string piece by piece becomes quadratic.

A template and the string literals and templates joined to it with `+` become one build. `Piece::push` flattens them and merges literals that are next to each other, `TextStart` pushes a new string with room for the expected length, and the others append to it where it lies on the stack. The VM keeps one `spare` string, the last one it popped that had no other owner, and `TextStart` writes into its buffer when it is not much too large.

A longer chain such as `"<td>" + cell + "</td>"` is built the same way as soon as it is certain to be text. The compiler knows no types, so it looks for the first operand that is a string literal or a template: from there on every `+` either joins text or fails. `text_chain` finds that place. What stands before a literal is compiled as it always was, and `TextFrom` then takes its value over: a string without another owner grows in place, one that is shared is copied once, with room for the rest, and anything else is the error `+` gives. Each later operand is evaluated and then added by `TextAdd`, which refuses what is not text. So the operands run from left to right, and one that is refused stops the program before the next has run, as separate `+`s would. A template that comes later in the chain is added by a plain `+` first, since its parts run before that `+` can fail.

`x = x + a + b` would copy `x` for its first `+`, because the variable still holds it, and a loop would be quadratic. `append` compiles it so that the parts are joined with each other first. For a local, `a` is evaluated and `AddToLocal` looks at it and at `x` where it lies. If both are strings, `a` becomes the start of what is added, and the `+`s that follow work on it; at the end `JoinLocal` finds text on the stack and appends it to `x` in place. If not, `AddToLocal` adds them as they are, the `+`s go on from there, and `JoinLocal` stores the result. It can tell the two apart by the value alone, since the result is text only if `x` was. This needs `x` to stay as it is while the operands run. A local without a cell can only be changed by a `match` with a block in one of them, which `assigns` finds, and then the statement is compiled as it is written. A global can be changed by any call, so it is read first and stays on the stack under the parts: `AddToUnder` leaves `none` there when there is nothing to append, and `JoinGlobal` puts the text it finds there back into the variable, whose own value is let go, and appends to it.

## Where a variable lives

`resolve` finds a name in one of four places, tried in this order: a local of this function that is a plain stack slot, or one that is a cell; a variable captured from a function outside; and otherwise a global.

### Slots

A local's slot is its position in `FnState::locals`, and the VM finds it at `base + slot`. No instruction makes a local. `let` compiles the value, which leaves it on top of the stack, and `declare_local` gives that place a name. This works because the compiler's list of locals and the VM's stack always have the same length between statements. `end_scope` drops a block's locals from the list and emits a `PopN` for as many values.

An expression breaks that match while it is half evaluated. In `10 + match x { ... }` the 10 is already on the stack when the arms bind their names. `operands` and `template` count such values in `FnState::temps`, and before a `match` inside an expression the compiler declares that many locals without a name, so that the slots of the arms come out right. They are dropped from the list again after the `match`, with no code, since the values are still wanted.

### Globals

`Globals` in the compiler gives each global name a number the first time it is met, and never takes it back. The VM keeps the values in a list at the same numbers, where `None` means not defined yet, so a function may name a global that is defined later in the file; reading it too early is `'x' is not defined`. The names of the built-ins come first, then those of the parts of the prelude the program names. Each module has its own globals, and a closure carries those of the module it was made in, so a function imported from a file still sees that file's variables.

Not every variable at the top of a file is a global. The main program, run through `run_main`, is compiled with `promote` set, and then `defines_global` asks one more thing:

```excerpt src/compiler.rs
    fn defines_global(&self, name: &str) -> bool {
        self.at_global_level() && (!self.promote || self.fns[0].captured.contains(name))
    }
```

`captured` holds every name that some function of the file uses without making it itself, as a parameter, with `let` or as a loop variable. A variable at the top whose name is not among them becomes a local of the top level, in a slot. A function declared at the top is always a global, whoever uses it; 9ea6038 made it so because a top-level loop can then compile to native code when it calls one. A module and a line at the prompt are compiled without `promote`, since what they define must be found by name later.

### Cells

A local that an inner function uses must outlive the call that made it, and both sides must see a change. Such a local is kept in a cell, a shared box on the heap. `captured_names` walks the function's body before it is compiled and collects every name an inner function uses without making it itself, as a parameter, with `let` or as a loop variable. When a local with such a name is declared, `MakeCell` takes the value out of the slot and puts a cell holding it there, and from then on `GetCell` and `SetCell` go through the cell. This is by name, so a local can be given a cell it does not need when an inner function uses another variable of that name.

`Closure(index)` makes a function value. It walks the `captures` of the inner `Proto`, taking each cell either from a slot of the running function (`Capture::Local`) or from that function's own captures (`Capture::Outer`). `resolve_capture` builds this chain. A name found two functions out is added to the captures of the function between them as well, as `Local`, and to the inner one as `Outer`. Here `twice` changes `count` through two steps:

```js
fn outer() -> number {
    let count = 0
    let add = fn(by: number) {
        let twice = fn() {
            count = count + by * 2
        }
        twice()
    }
    add(1)
    add(2)
    return count
}

print(outer())
```

```output
6
```

A `let` inside a block that binds a function is compiled in another order: `None`, then the declaration and its `MakeCell`, then the function, then `SetCell`. The cell exists before the closure is made, so the function can capture itself and call itself. A struct declared inside a block does the same, for its methods.

`MakeCell` runs each time control passes the declaration, so every turn of a loop has a cell of its own, and functions made in different turns do not share the loop's variable.

## One program from source to instructions

No command prints bytecode. The listing below was derived by hand by following `src/compiler.rs`.

```js
fn count(items: list<number>, wanted: number) -> number {
    let found = 0
    for item in items {
        if item >= wanted {
            found = found + 1
        }
    }
    return found
}

let prices = [3, 8, 5]
print(count(prices, 5))
```

```output
2
```

The function `count` has `items` in slot 0 and `wanted` in slot 1, put there by the caller. Its constants are 0, 0 and 1.

```text
     line
  0  2     Constant(0)                      0, which becomes slot 2, found
  1  3     Loop(0, 10)                      run the loop as native code and go to 10, or go on
  2  3     GetLocal(0)                      items
  3  3     IterInit                         check that it is a list: slot 3, no name
  4  3     Constant(1)                      0, the position: slot 4, no name
  5  3     ForNext(3, 9)                    push the next item as slot 5, item, or go to 9
  6  4     JumpUnlessLocals(5, 1, >=, 8)    unless item >= wanted, go to 8
  7  5     UpdateLocalConst(2, +, 2)        found = found + 1
  8  5     PopJump(1, 5)                    drop item, back to 5
  9  5     PopN(2)                          drop the list and the position
 10  8     ReturnLocal(2)                   found
 11  8     None
 12  8     Return
```

Instruction 6 was first `GetLocal(5)`, `GetLocal(1)`, `GreaterEqual`. `emit` made that `BinaryLocals`, and `jump_unless` made it the jump. Instruction 8 was `PopN(1)` from the end of the body and `Jump(5)`. Instruction 10 could be fused although 10 is where the loop's exit lands, since the jump goes to the start of the fused instruction and not into it. The last two are written at the end of every function, for a body that ends without a `return`; here nothing reaches them.

The top level has `prices` in slot 0, since no function uses that name, and its constants are 3, 8, 5 and 5.

```text
     line
  0  1     Closure(0)
  1  1     DefineGlobal(count)
  2  11    Constant(0)
  3  11    Constant(1)
  4  11    Constant(2)
  5  11    List(3)                          slot 0, prices
  6  12    GetLocal(0)
  7  12    Constant(3)
  8  12    CallGlobal(count, 2)
  9  12    CallGlobal(print, 1)
 10  12    Return
```

The names stand for the numbers of the globals. If the last statement of a file is an expression, its value is returned, which is what the prompt shows.

This is the bytecode the compiler makes, not always what runs. `count` has a loop, so the VM offers it to native code at its first call, as [Handing over to native code](#handing-over-to-native-code) describes.

## Loops

A `while` tests its condition at the top, leaves with a `jump_unless`, and ends with a `Jump` back. A `for` holds two values without a name on the stack for as long as it runs: the list and the position. `IterInit` leaves a list as it is, makes a list of characters from a string, and refuses anything else. `ForNext` reads the item at the position, so items pushed to the list during the loop are visited.

`break` and `continue` leave blocks early, so they must drop the locals of those blocks. `begin_loop` notes how many locals there are when the body starts, and either statement emits a `PopN` for the ones above that before it jumps. `continue` jumps to the start of the loop, which is the condition or the `ForNext`. The jumps of `break` are collected in `Loop::breaks` and patched when the loop is finished; in a `for` they land on the `PopN(2)` that drops the list and the position.

## `match`

`match_expr` compiles the subject, which stays on the stack in a slot without a name, and then the arms in order. Each arm is a `Test`, the names it binds, its body, and a `Jump` to the end. For

```text
fn area(s: Shape) -> number {
    return match s {
        Shape.Circle(r) => r * r
        Shape.Point => 0
    }
}
```

the code, again derived by hand, is

```text
  0  GetLocal(0)               the subject, slot 1
  1  Test(0, 5)                Circle? push r as slot 2, or go to 5
  2  BinaryLocals(2, 2, *)
  3  Squash(1)                 drop r from under the result
  4  Jump(9)
  5  Test(1, 8)                Point? or go to 8
  6  Constant(0)
  7  Jump(9)
  8  MatchFail(1)
  9  Squash(1)                 drop the subject from under the result
 10  Return
 11  None
 12  Return
```

`Test` names an entry of `patterns`, which is a constant to compare with, an enum variant or a `Shape`. A variant that matches pushes the values it holds, and those are at once the locals the pattern names; `_` in their place declares a local without a name. A plain name or `_` as the whole pattern needs no `Test`.

Those two tests are for the patterns that need one look at the value. Every other pattern, such as `Some(Circle(r))`, `{ kind: "a" }`, `[first, ..rest]`, `1..10` or `1 | 2`, becomes a `Shape` in `src/shape.rs`: a tree that `matches` walks in one instruction. The names get their slots before the walk, holding `none`, and the walk fills them; when it fails, the slots are dropped again. So a pattern inside another costs no jumps, and the tests of a `|` need no code of their own.

The condition of an arm is compiled after its names are bound. When it is false the names are dropped with a `PopN` and the next arm is tried.

`Squash(count)` removes values from under the top one. It is used where the result of the `match` is wanted. For a `match` that is a statement, `keep` is false: each arm drops its own value, and the locals go with `PopN`. An arm with a block gives `none` when a value is wanted. `MatchFail` is reached when no arm fits, and fails with `no match arm for` and the value.

## Contracts

The VM knows nothing of `requires` and `ensures`. The parser turns them into statements, so they compile like any others. A `requires` becomes an `if` at the start of the body with an empty block and an `else` that calls the built-in `contract#`, which does nothing but fail with the message it is given. The message is a template that shows each parameter through `show#`. For

```text
fn divide(a: number, b: number) -> number
    requires b != 0
{
    return a / b
}
```

the code, derived by hand, is

```text
  0  JumpUnlessLocalConst(1, 0, !=, 2)      unless b != 0, go to 2
  1  Jump(11)
  2  TextStart(1, 84)                       "divide requires b != 0 (a = "
  3  CallGlobalLocal(show#, 0)
  4  TextValue
  5  TextConst(2)                           ", b = "
  6  CallGlobalLocal(show#, 1)
  7  TextValue
  8  TextConst(3)                           ")"
  9  CallGlobal(contract#, 1)
 10  Pop
 11  BinaryLocals(0, 1, /)
 12  Return
 13  None
 14  Return
```

A `requires` that holds costs instructions 0 and 1. The message is built only on failure.

An `ensures` is put at every `return` of the body by `with_ensures`. The `return` becomes a block that binds the value to a local called `result`, checks each clause the same way, and returns `result`. A function with no declared result type gets the check at the end of its body too.

A broken `requires` is the caller's mistake, so its message starts with the character `\u{1}`, which no message shows. The VM takes it as the sign to report the line of the call; see [Errors](#errors). `clause` in `src/parser.rs` recognises the generated `else` when the `if` is compiled, so that a clause that is not a bool fails with `requires needs true or false`, and not with a message about `if`.

## Calls

The caller pushes the arguments, and those places on the stack become the first slots of the function, where they lie. A callee that is not a plain global name is pushed first, below the arguments, and `Call(argc)` finds it there. `CallGlobal(slot, argc)` reads it from the globals when the arguments are ready, so nothing is pushed for it.

```text
 count(prices, 5), at the first instruction of count:

 stack:  [ prices | prices  5 ]           [ ... ] = slots of the function
           ^        ^
           base of  base and return_to of count
           the top level

 frames: [ top level, ip = 9 ]            running: count, ip = 0
```

All calls of Khipu functions go through the `enter!` macro in `execute`. In order, it:

1. compares the number of arguments with `arity`;
2. calls the built-in itself, if the function does nothing but hand its arguments to one, as described in [Methods](#methods);
3. asks native code for the function, unless the VM is preemptive;
4. checks the depth;
5. takes 1 off `budget`, and yields if a preemptive VM has used it up;
6. pushes the caller as a `Frame` and makes the callee the running function.

`Return` takes the result off the stack, cuts the stack to `return_to`, which removes the arguments, the locals and the callee if it was pushed, puts the result there and restores the caller. When there is no caller, the result is what `execute` returns. A Khipu call therefore uses no Rust stack, and neither does `xs.map(f)`, since `map` is written in Khipu in `src/prelude.kp`. Only `Import` runs a program inside a program: `load_module` makes a new `Interpreter`, with its own `Vm`, for the file, and the importing `Vm` keeps it while it waits for a channel.

### Built-ins

A built-in is a `Native`: a name and a Rust function that takes a slice of values and gives a value or a message (`NativeFn` in `src/value.rs`). No frame is pushed. The slice is the arguments where they lie on the stack. A built-in is given neither the VM nor its line; the VM turns the message into an error. `CallGlobalLocal(slot, local)` is `CallGlobal` with one argument that is a local: when the global is a built-in it is called on a slice of the slot itself, and when it is a function of the program the local is pushed and the call goes on as usual.

A built-in reads its arguments where they are. `expect_text` in `src/value.rs` gives a `&str` into the string that was passed, and `items` in `src/stdlib.rs` a borrow of the list, so a call allocates only for what it gives back. A built-in that finishes a `String` hands it over with `Value::text`; `Value::str` is for text that belongs to something else, and copies it.

Both `expect_text` and `items` call `charge` with the length of what they lend. That number is the work `khipu test` compares with a function's `costs`, and it is what the built-in may have to read, not what it did read: `starts_with` charges the whole text and looks at its start. `len`, `slice` and an index into a string charge what they walk, which is the text once and then [nothing](memory.md#strings-and-bytes) while they are asked about the same one, so a loop that reads a text by index costs its length. `Interpreter::work_of` forgets what is known of any text before it counts, so that the answer does not depend on what ran before.

`Native::call` is the one door to all of them, and it is where a run is recorded or replayed.

### Methods

`Invoke(name, argc)` calls `target.name(...)`, with the target pushed below the arguments. What it does depends on the target.

- A list, string, number, bool, bytes or channel has its methods in `Vm::library`, one table for each of the six kinds. The target is left where it is, below the arguments, and so becomes the first slot of the method, `self`.
- A struct instance looks in its struct's `methods`, and calls what it finds in the same way. If there is no such method, a field of that name holding a function is called without the instance.
- A struct type calls a method without an instance, as in `Math.sqrt(9)`. An enum type makes a variant with values, and no call happens.
- A record calls the function in the field of that name.

The tables of the first case come from the prelude. The lexer allows `#` in a name only for the prelude (`lex_prelude`), so a program cannot write such a name, or collide with one. The prelude uses it in two ways, and both show in one of its functions:

```excerpt src/prelude.kp
fn string#upper(self: string) -> string
    example "ab".upper() == "AB"
{
    return upper#(self)
}
```

`string#upper` is an ordinary global, and `Library::method` in `src/library.rs` looks for it under that name at the first call and keeps it in the table of its kind. `Library::called` stands in front of the table and remembers 64 of the last names by their address, so a call does not hash its name each time. `upper#` is a built-in from `NATIVES` in `src/stdlib.rs`. So a method such as `"ab".upper()` is a Khipu call that makes a built-in call, and the checker takes its type from the signature in the prelude. `mark_builtin` sets `builtin` on every `Proto` of the prelude, which matters for errors and for one short cut. A function of the prelude like `string#upper`, whose code only pushes its arguments in order, calls a built-in and returns, gets a `Forward` with the slot of that built-in. `enter!` then calls it on the arguments where they lie, without a frame. Nobody can tell: the call takes its 1 off `budget`, a call that would be too deep with a frame is refused, an error gets the line and the calls it had, since frames of the prelude are never shown, and a built-in that blocks gets the frame after all, so that it runs again as before. When the budget is about to run out the call takes the ordinary way and yields there.

When the global is not there, `Library::find` compiles that one piece of the prelude and what it names. This happens in two places. A function imported from a module calls its methods through the `Vm` that runs it, and the main program may not name them. And a task has its own `Vm`, whose library is the `TASK_LIBRARY` of its thread: it starts with the built-ins only and grows by the methods the tasks of that thread call. The parsed pieces are shared by all threads, so a thread only compiles.

Rust code that needs a struct of the library by name goes through `Library::find` too. The server does for `Request`, since a handler from a module that never names `Request` has none in its globals.

### Handing over to native code

There are two places. The first is step 3 of `enter!`:

```excerpt src/vm.rs
                    if !self.preemptive
                        && let Some(native) = crate::native::entry(&function)
                    {
```

`entry` counts the calls and gives nothing until the function has been called `CALLS_BEFORE_COMPILING` times, which is 1,024 and in the unit tests 64, or at once if it contains a loop. If the native function runs, its result is pushed and no frame was ever made. If it answers `Ok(None)`, it could not take these arguments or gave up, and the call goes on in bytecode.

The second is the `Loop(index, exit)` before every loop that qualifies. `native_loop` emits it when the loop's variables are plain locals and globals, no more than 16 of them; a cell or a captured variable rules the loop out. The VM copies the variables' values into a list and calls `loop_entry` and `run_loop`. On success it writes them back and jumps to `exit`, past the loop. If the loop does not compile, or stops with `Ok(None)`, the VM goes on to the next instruction, which is the loop in bytecode. The bytecode is always there.

Native code is compiled on the assumption that the functions and built-ins it calls stay what they are. `SetGlobal` and `DefineGlobal` call `crate::native::invalidate` when they replace one. What happens on the other side is in [Native code](jit.md).

## Depth and time

The depth of calls is limited by a constant and not by the machine's stack, since calls only grow two vectors: `enter!` refuses one when `frames` and the running function together reach `MAX_FRAMES`, 10,000. The VM passes the number of frames to native code as the depth to start from, so a chain of calls that goes in and out of native code is counted as one.

`budget` and what a preemptive VM does when it reaches zero are described in [Taking turns](scheduler.md#taking-turns). A call that yields has already been made: `enter!` saves the caller after the call and the function at its first instruction, and the task goes on from there. A built-in that blocks is run again: its frame is saved with `ip - 1`. The two places where the budget goes down are a call and a jump backwards, so no loop and no recursion in bytecode escapes it, except in a VM that is not preemptive, which only refills it. `run_with_budget` sets `budgeted` too, which keeps every loop off native code, so that a program that never ends can be stopped after a number of slices. The property tests of `khipu test` use it.

Running an instruction again is right only if the stack is as it was when the instruction began. `Invoke` on a record, a struct type or a field of an instance writes the function over the target, so when a built-in called that way blocks, `call_at!` puts the target back before it saves the frame.

## Errors

Inside `execute` an error is raised with `fail!`, which takes a message. The line comes from `lines` at `ip - 1`, the instruction that is running. `emit` gives each instruction the line being compiled. That is the line of the statement, or of an item of a list, call or record that starts on a later line, which the parser wraps in `Expr::Line`. A fused instruction has the line of its last part.

Two kinds of failure are reported on a caller's line instead:

```excerpt src/vm.rs
                    let line = if proto.builtin || blame_caller {
```

`proto.builtin` holds in the prelude, whose lines mean nothing to the user. `blame_caller` holds when the message starts with `\u{1}`, for a broken `requires` and a function without a body. In both cases the line is that of the nearest frame that is not in the prelude. Here the failing instruction is in `list#insert`:

```js
fn place(xs: list<number>, at: number) {
    xs.insert(at, 0)
}

place([1, 2], 9)
```

```error
error[K401]: insert index 9 is outside a list of length 2
 --> main.kp:2
  |
2 |     xs.insert(at, 0)
  |     ^^^^^^^^^^^^^^^^
  = in place(xs = [1, 2], at = 9), called on line 5
```

`with_calls` then adds the lines that start with `=`. It runs only when there is an error, while the frames and the stack are still as they were, so a program that does not fail pays nothing for it. It walks from the running function out through `frames` and leaves out the prelude, the top level, which has no `source`, and the bodies of tests and examples, whose names contain spaces. For a broken `requires` it leaves out the function that was called wrongly as well. The value of a parameter is what its slot holds now, which is not what was passed if the function has assigned to it. Calls in a row to the same function from the same line are folded into one, and after ten the rest are counted.

The line with `with` lists the locals of the innermost function that is not in the prelude. `declare_local` records for each named local its slot and the instruction where it starts, and `drop_locals` the instruction where it ends. `locals` picks the ones alive at `ip - 1`, and of two with the same name the later one. Parameters are not in the list, since they are shown with the call, and neither are the locals at the top level outside any block. A local that holds a function, a struct or an enum type is left out.

```js
fn check(xs: list<any>) -> list<any> {
    let least = 2
    return xs.map(fn(x: any) -> any {
        return x - least
    })
}

print(check([5, "a"]))
```

```error
error[K305]: cannot use '-' on string and number
 --> main.kp:4
  |
4 |         return x - least
  |                  ^
  = in anonymous(x = "a"), called on line 3
  = in check(xs = [5, "a"]), called on line 8
```

The function that failed has no locals of its own, and `least`, which it captured, is not listed. `list#map`, which made the call, is skipped, and its caller's line is given.

An error in native code has either no line, and goes through `fail!`, or a line of its own. For a function that failed that way `enter!` pushes the caller first, so the calls look as they would from bytecode.

An error ends the run: there is no way to catch one, and `run` and `resume` drop the frames and what the run left on the stack. `BLOCKED`, `YIELDED` and `MEETS` travel the same way, as errors with a message no program can produce, and are the three that leave the frames in place.

## Reviewing a change to `src/compiler.rs` or `src/vm.rs`

- **The compiler's locals match the stack.** Whatever pushes a value that stays between statements declares a local, with an empty name if need be, and whatever drops one emits the pop. A new expression that holds values while another is evaluated must compile its parts through `operands`, or count them in `temps`, or a `match` inside it reads the wrong slots.
- **Every way out of a block pops the same number.** The end of a block, `break`, `continue` and the end of a `match` arm each work it out from `locals`. `Return` needs nothing, since it cuts to `return_to`.
- **A new jump goes through `here` and `patch`.** `patch` ends in `other => other`, so a jump missing from its list keeps the target 0 without a complaint. A target that does not move `label` lets `fuse` swallow the instruction being jumped to.
- **A fused instruction does what its parts did.** That means the same order of evaluation, the same message and the same line when the operands are not numbers. It also must not reach back past the value a `let` left on the stack, which `locals` relies on.
- **An instruction that blocks leaves the stack as it found it.** It runs again from the start. One that yields must save a frame that does not run it again, as `enter!` and the jumps do.
- **A captured variable is a cell from its declaration on.** `captured_names` must walk every new kind of statement and expression. If it misses one, the compiler stops with `'x' is captured but not boxed`.
- **A new table in `Proto` crosses to tasks.** `pack_proto` in `src/task.rs` copies a `Proto` field by field, and what it does not copy is missing in every spawned task.
- **`enter!` stays the only way into a Khipu function.** The depth, the budget and the number of arguments are checked there and nowhere else, apart from `prepare`, which starts the first call.
- **A line is never taken from the prelude.** An error raised in built-in code must go through `fail!`, which finds the program's own line.
- **The bytecode stays complete.** `Loop` and `entry` may refuse at any time, so the instructions after them must give the same result by themselves.
- **Replacing a function calls `invalidate`.** A new instruction that writes a global has to do what `SetGlobal` does, or native code goes on calling the old function.

`a_call_that_ends_a_time_slice_runs_once` and `a_blocking_function_in_a_field_can_wait` in `src/task/tests.rs` pin how calls yield and block. The other tests that pin this behaviour are in `src/interpreter/tests.rs` (`reports_every_error_with_its_line`, `match_is_an_expression_anywhere`, `each_loop_round_gets_its_own_variable`, `updates_variables_in_place_safely`, `a_global_called_with_one_local_reads_it_in_place`, `checks_contracts`, `a_budget_stops_a_program_that_never_ends`) and `src/vm/tests.rs` (`a_runtime_error_lists_the_calls_that_led_to_it`, `a_runtime_error_gives_the_locals_alive_where_it_stopped`, `a_failure_in_machine_code_gives_the_same_values_and_call`). `tests/fuzz.rs` runs random programs and fails if one crashes the interpreter.
