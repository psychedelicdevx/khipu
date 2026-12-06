# Experiment 3 — lists of lists and escaping closures

## Context

Second pass on "Whole-program typed AOT" in the Experimental section of ROADMAP.md. Experiment 2 left the "Competitive with Node" box at faster on 14 of 18 sustained benchmarks, and its "What is left" named two slices that each aim at one of the four still behind: lists made inside a kernel and lists of lists, for `matrix`, and closures that escape the function that made them, for `closures`. `strings` was measured allocation-bound there and `parallel` is a scheduler matter; neither is part of this.

Each slice was judged as in Experiment 2: kept only if, on the full suite at sustained sizes, it made at least one benchmark faster by more than that benchmark's run-to-run spread, made none slower by more than its spread, and kept start-up for an empty program under 5 ms.

## Machine and command

| | |
|---|---|
| date | 2026-12-06 |
| branch | from `main` (3896e2a) |
| cpu | Apple M5 |
| os | macOS-27.2.1-arm64-arm-64bit-Mach-O |
| python | Python 3.15.2 |
| node | v25.9.0 |
| c | Apple clang version 21.0.0 (clang-2100.3.34.2) |
| rust | rustc 1.100.0 (0ef1bc386 2026-11-09) |
| command | `python3 scripts/bench.py --no-write` |

The machine was not idle: other work kept load averages between 6 and 7 through every run. Where a number below could be noise, the base binary and the branch binary were run interleaved, seven times each on the same program at its sustained size, and the medians are shown.

## Before

`python3 scripts/bench.py --no-write` on 3896e2a, before any change. Full output:

```
fib             cold      Khipu 5.7 ms  Python 24 ms  Node 23 ms  C 2.7 ms  Rust 3.0 ms
fib             sustained Khipu 21 ms  Python 136 ms  Node 33 ms  C 5.7 ms  Rust 6.4 ms
fib_iterative   cold      Khipu 5.7 ms  Python 53 ms  Node 24 ms  C 3.0 ms  Rust 3.3 ms
fib_iterative   sustained Khipu 19 ms  Python 540 ms  Node 46 ms  C 10 ms  Rust 12 ms
loop            cold      Khipu 7.3 ms  Python 272 ms  Node 39 ms  C 2.8 ms  Rust 2.9 ms
loop            sustained Khipu 27 ms  Python 2364 ms  Node 158 ms  C 2.6 ms  Rust 3.1 ms
nested_loops    cold      Khipu 4.5 ms  Python 18 ms  Node 22 ms  C 2.1 ms  Rust 2.7 ms
nested_loops    sustained Khipu 9.4 ms  Python 224 ms  Node 25 ms  C 4.2 ms  Rust 4.2 ms
sieve           cold      Khipu 5.3 ms  Python 27 ms  Node 26 ms  C 2.4 ms  Rust 2.6 ms
sieve           sustained Khipu 18 ms  Python 510 ms  Node 50 ms  C 5.0 ms  Rust 5.4 ms
matrix          cold      Khipu 7.0 ms  Python 20 ms  Node 24 ms  C 2.5 ms  Rust 2.7 ms
matrix          sustained Khipu 119 ms  Python 264 ms  Node 31 ms  C 4.0 ms  Rust 5.1 ms
mandelbrot      cold      Khipu 4.5 ms  Python 25 ms  Node 23 ms  C 2.3 ms  Rust 2.6 ms
mandelbrot      sustained Khipu 6.9 ms  Python 232 ms  Node 26 ms  C 4.4 ms  Rust 4.4 ms
lists           cold      Khipu 6.5 ms  Python 45 ms  Node 32 ms  C 3.3 ms  Rust 3.8 ms
lists           sustained Khipu 16 ms  Python 274 ms  Node 83 ms  C 5.5 ms  Rust 6.4 ms
list_index      cold      Khipu 6.0 ms  Python 21 ms  Node 24 ms  C 2.4 ms  Rust 2.7 ms
list_index      sustained Khipu 16 ms  Python 90 ms  Node 30 ms  C 3.7 ms  Rust 3.4 ms
records         cold      Khipu 4.8 ms  Python 44 ms  Node 23 ms  C 2.1 ms  Rust 2.4 ms
records         sustained Khipu 7.8 ms  Python 323 ms  Node 27 ms  C 2.5 ms  Rust 2.4 ms
strings         cold      Khipu 23 ms  Python 39 ms  Node 25 ms  C 10 ms  Rust 11 ms
strings         sustained Khipu 195 ms  Python 280 ms  Node 45 ms  C 83 ms  Rust 106 ms
calls           cold      Khipu 8.1 ms  Python 53 ms  Node 36 ms  C 3.5 ms  Rust 3.8 ms
calls           sustained Khipu 20 ms  Python 206 ms  Node 37 ms  C 2.6 ms  Rust 2.7 ms
closures        cold      Khipu 16 ms  Python 38 ms  Node 27 ms  C 2.9 ms  Rust 2.9 ms
closures        sustained Khipu 129 ms  Python 248 ms  Node 35 ms  C 5.6 ms  Rust 5.6 ms
locals          cold      Khipu 5.4 ms  Python 44 ms  Node 31 ms  C 2.8 ms  Rust 3.1 ms
locals          sustained Khipu 13 ms  Python 284 ms  Node 63 ms  C 2.3 ms  Rust 2.9 ms
globals         cold      Khipu 6.0 ms  Python 83 ms  Node 26 ms  C 3.0 ms  Rust 4.4 ms
globals         sustained Khipu 11 ms  Python 337 ms  Node 29 ms  C 5.2 ms  Rust 11 ms
record_access   cold      Khipu 4.8 ms  Python 96 ms  Node 22 ms  C 2.4 ms  Rust 3.2 ms
record_access   sustained Khipu 11 ms  Python 818 ms  Node 26 ms  C 5.0 ms  Rust 11 ms
struct_access   cold      Khipu 4.8 ms  Python 32 ms  Node 23 ms  C 2.5 ms  Rust 3.4 ms
struct_access   sustained Khipu 11 ms  Python 230 ms  Node 29 ms  C 4.8 ms  Rust 12 ms
parallel        cold      Khipu 11 ms  Python 126 ms  Node 45 ms  C 2.8 ms  Rust 3.1 ms
parallel        sustained Khipu 235 ms  Python 369 ms  Node 73 ms  C 21 ms  Rust 22 ms
empty           cold      Khipu 3.7 ms  Python 13 ms  Node 23 ms  C 2.3 ms  Rust 2.6 ms
```

## Slices

| # | Slice | Kept | Benchmarks it moved (sustained, full suite) |
|---|---|---|---|
| 1a | Reading lists of lists in a loop kernel | yes | `matrix` 119 → 8.9 ms |
| 1b | Lists built inside a kernel | not built | measured first: at most 0.4 ms of `matrix`, under its spread |
| 2 | Loops that call an escaping closure held in a local | yes | `closures` 116 → 20 ms |

### 1. Lists of lists

`matrix` builds two 150 × 150 lists of lists with `make` and then multiplies them in three nested loops at the top of the script. Timing the two parts apart on the base binary: the whole program takes 111 ms, the two calls to `make` 0.7 ms of it. The time is in the loops, and they were interpreted because `a` and `b` are lists of lists, which had no kernel representation. So the slice was cut in two, reading a list of lists first, since that is where the time is, and building lists inside a kernel second, measured on its own.

**The representation, decided before the code.** A list of lists in a kernel is the same three values as any list: a handle, a data pointer and a length. The handle is zero, because nothing in a kernel may grow a list of lists. The data pointer points at a table the boundary builds on entry, one 16-byte entry per inner list holding that list's data pointer and its length. The boundary first clones the inner lists' references, then holds the outer list and every inner list borrowed for the whole call, and checks that each inner list is a list of numbers; any other item, or an inner list already borrowed (because the same list is also a loop variable the kernel may push onto), and the call runs on the bytecode instead. Inside the kernel everything reached through a list of lists is read only: no `push`, no index store, no reassignment, and neither the outer list nor an inner one may be passed to a function, since a callee may write into a list parameter. That keeps Experiment 2's rule that one list never has two cached data pointers that could disagree: an inner list may appear in the table twice, but nothing changes it while the kernel runs.

**What a read costs.** `b[k][j]` is two bounds checks and three loads: check `k` against the outer length, load the inner list's data pointer and length from the table, check `j` against that length, load the number. `let row = a[i]` does the first half once and keeps the row as a read-only list local. Entering a kernel costs one reference clone, one borrow and one table entry per inner list, so it is linear in the number of rows; for `matrix` the outer loop is entered once.

**Failure.** Reading writes nothing, so a kernel that fails on an index out of range returns without having written, its loop variables are not written back, and the loop is rerun on the bytecode, which raises the same error at the same line.

**What it refuses.** Lists of lists as function parameters (only loop variables take this kind), lists whose items are not all number lists, `for row in rows`, and every write named above.

Tests: `native::tests::native_loops_read_lists_of_lists_like_the_interpreter` (the product of two small matrices through a row local and a double index, a row index and a column index out of range and a fractional index, each with the interpreter's message and line and the loop variable unchanged; a loop that pushes onto a list that is also an inner list of a list it reads, which must run on the bytecode and see the push; a list of lists changed by bytecode between entries; a list of lists with a string list inside); `jit::tests::lists_of_lists_lower_for_reading_and_refuse_every_write`; `tests/wasm_kernels.rs` `a_loop_over_a_list_of_lists_is_refused_rather_than_emitted`; and `tests/native_memory.rs`, which now also enters a loop over a list of lists half a million times and checks resident memory stays within 8 MB.

**Measured.** The full suite on 19c05b4, against Before: `matrix` 119 → 8.9 ms, now ahead of Node's 31 ms; every other row within its spread, `parallel` 235 → 256 ms the largest move, and start-up 3.7 ms both times. The base binary and the branch binary interleaved, seven runs each at sustained sizes, median and range:

```
matrix         base   114.7 ms  head     8.8 ms   13.0x   base 110-118  head 9-141
parallel       base   221.8 ms  head   223.3 ms    1.0x   base 212-286  head 212-271
closures       base   116.2 ms  head   119.3 ms    1.0x   base 107-119  head 116-121
mandelbrot     base     6.1 ms  head     5.9 ms    1.0x   base 6-7  head 6-7
locals         base    11.4 ms  head    11.3 ms    1.0x   base 11-12  head 11-12
```

The 141 ms is one run among seven that landed on a busy moment; the other six were 9 ms. Kept.

**1b. Lists built inside a kernel: measured, not built.** With the loops native, `make` is what is left of the interpreter in `matrix`, so its cost was measured before any code: the two calls take 0.42 ms (an empty program 3.86 ms, the program up to the second `make` 4.28 ms, medians of 21), against a whole run of 9.0 ms whose 10th to 90th percentile spans 0.6 ms. Even if native code built the lists for nothing, and Cranelift compiling `make` costs about a tenth of a millisecond on its own, the gain is below the spread, so by the keep rule it would not be kept, and it was not built. The design, decided before measuring, is written down for when a benchmark needs it: a list made inside a kernel is a `Rc<RefCell<List>>` created by a helper and owned by an arena the boundary hands the kernel through its context for the length of the call; the kernel holds only its index, so a list of lists can switch from numbers to values as the interpreter's `push` does; a list crosses the boundary only by being returned, when the boundary takes it out of the arena, and if the kernel fails the arena is dropped with everything in it, so nothing it made can be seen, and a push onto a list the kernel made does not set the write flag, since the rerun on the bytecode builds it again. The cost is one more `unsafe` helper that reaches the arena through the context pointer.

### 2. Closures that escape

`closures` makes a counter with `counter()`, keeps the closure it returns in `next`, and calls it five million times in a loop at the top of the script; each call adds one to the captured `count`. Three things kept it on the bytecode. The compiler only made a native loop when every name the loop calls is a global, and `next` is a local of the main script. The native tier refused any closure with captures. And a captured variable lives in a cell shared with the function that made it, which the tier had no way to reach.

**Inline or a separate kernel.** In `src/compiler.rs` a captured variable is boxed into a `Cell` (`Rc<RefCell<Value>>`) when its scope declares it, and a closure value is its `Proto` plus the list of cells it captured, in an order fixed by the `Proto`; `GetCaptured(i)` and `SetCaptured(i)` read and write the i-th cell. The body is the same for every closure made from one `Proto`; only the cells differ. That decided it: the closure's body is lowered once as a separate kernel in the loop's group, the way a called global function is, and the loop calls it directly. Inlining would have bought one call per iteration and cost a second lowering path for function bodies.

**The representation.** A local that a loop calls is now one of the loop's variables, of a new kind that takes no value in the kernel. When the loop is first compiled, the closure in that local gives the `Proto`, and the closure's captured variables become entries in the same 16-slot buffer the globals use, named by the loop variable and the capture's position rather than by a name, so a captured `count` and a global `count` never meet. A captured variable must hold a number or a bool when the loop is compiled, as a global must.

**The guard, and what it costs.** On every entry to the loop kernel the boundary checks that each such local still holds a closure made from the same `Proto`, sharing the same module globals, and that no cell is reached through two buffer entries; then it loads each captured cell into the buffer, checking its kind as it does for globals. After the kernel returns, or fails having written, each buffered value is written back into its cell. The guard is a pointer comparison per closure and a borrow per captured cell, once per loop entry and not per call; inside the loop the call is a direct call to compiled code.

**Invalidation.**
- The local reassigned to another closure inside the loop: the kernel cannot assign a function to a variable, so a loop that does this is not compiled and runs on the bytecode.
- The local reassigned between two entries of the same loop: the guard compares `Proto`s, so a second closure from the same `counter` runs natively with its own cells, and a closure from any other function fails the guard and that entry runs on the bytecode.
- The cell read or written by bytecode between calls: inside a loop kernel no bytecode runs, since a kernel never calls back into the interpreter; before the kernel the cell's current value is loaded and after it the result is written back, so bytecode on either side sees what the interpreter would.
- Two closures sharing one cell, or one closure in two locals, both called by the loop: two buffer entries would hold two copies of one variable, so the guard sends that entry to the bytecode.
- The closure's body redefined: a `Proto` never changes; what can change is a global function the body calls, or a built-in, and redefining either already throws compiled code away through the generation counter.

**What it refuses.** A captured variable that holds anything but a number or a bool when the loop is compiled (the closure stays on the bytecode, as `worded` in the test checks), calling a captured variable from inside the closure, a loop that calls two locals holding closures of the same `Proto` (two counters), and a call from any other function of the group to a name the loop holds a closure under. The last two were found by tests written while reviewing the lowering, before the commit: both kernels of two counters read the first counter's cells, giving 10110 where the interpreter gives 5555, and a global `helper` calling the global `next` was handed the loop's local `next`, giving 210 for 10055. The fix for each is a refusal, since neither pattern is in a benchmark.

Tests: `native::tests::native_loops_call_escaping_closures_like_the_interpreter` (the benchmark's shape with the cell read by bytecode after the loop; a loop that swaps the closure for another halfway, which stays on the bytecode; one loop entered with the first counter, a second counter, then a closure from another function, which passes the guard twice and fails it twice; two closures sharing a cell, and one closure in two locals, called in one loop; a global the closure calls, redefined between two loops; a captured string; two counters in one loop; a global function and a local closure with the same name; and a closure failing inside the loop with the interpreter's message, line, and cell value afterwards), and `tests/wasm_kernels.rs` `a_loop_that_calls_a_closure_is_refused_rather_than_emitted`. Removing the write-back, the duplicate-cell check or the guard each makes the first test fail.

**Measured.** The full suite on bfbb3ad, against the run after slice 1: `closures` 116 → 20 ms, now ahead of Node's 28 ms; `matrix` holds at 9.0 ms; every other row within its spread, start-up 3.5 ms. The base binary (3896e2a) and the branch binary interleaved, seven runs each at sustained sizes, median and range, on every benchmark but start-up:

```
closures       base   113.9 ms  head    20.0 ms    5.7x   base 108-125  head 20-173
matrix         base   111.4 ms  head     8.6 ms   12.9x   base 107-119  head 9-9
records        base     6.3 ms  head     6.6 ms    0.9x   base 6-8  head 6-8
mandelbrot     base     5.7 ms  head     5.7 ms    1.0x   base 5-6  head 6-6
sieve          base    17.4 ms  head    17.5 ms    1.0x   base 17-18  head 17-18
globals        base     8.4 ms  head     9.5 ms    0.9x   base 8-12  head 8-13
calls          base    18.1 ms  head    18.1 ms    1.0x   base 18-18  head 18-18
fib_iterative  base    16.3 ms  head    16.9 ms    1.0x   base 15-17  head 16-17
lists          base    13.5 ms  head    13.4 ms    1.0x   base 13-14  head 13-14
list_index     base    13.4 ms  head    13.4 ms    1.0x   base 8-14  head 13-14
locals         base    10.6 ms  head    10.6 ms    1.0x   base 10-11  head 10-11
fib            base    19.7 ms  head    19.9 ms    1.0x   base 20-20  head 20-20
loop           base    23.5 ms  head    24.1 ms    1.0x   base 23-24  head 23-25
nested_loops   base     8.5 ms  head     8.5 ms    1.0x   base 8-9  head 8-11
record_access  base    10.3 ms  head    10.5 ms    1.0x   base 10-11  head 10-11
struct_access  base     9.7 ms  head     9.7 ms    1.0x   base 10-10  head 9-10
strings        base   191.2 ms  head   193.3 ms    1.0x   base 183-199  head 190-196
parallel       base   220.2 ms  head   245.3 ms    0.9x   base 213-226  head 199-259
```

`globals`, `parallel` and `records` came out a little slower in that run, and `globals` goes through the buffer code this slice changed, so the three were run again, fifteen times each:

```
globals        base     8.6 ms  head     8.5 ms    1.0x   base 8-20  head 8-15
parallel       base   232.8 ms  head   236.8 ms    1.0x   base 206-243  head 200-260
records        base     7.5 ms  head     7.3 ms    1.0x   base 6-8  head 6-8
```

None is slower beyond its range. The single 173 ms run of `closures` was the first launch of a freshly copied binary, most likely macOS checking it before the first run, as seen earlier in this slice; the other six were 20 ms. Kept.

## After

`python3 scripts/bench.py --no-write` on bfbb3ad, the last code change of the branch. Full output:

```
fib             cold      Khipu 5.5 ms  Python 24 ms  Node 23 ms  C 2.5 ms  Rust 2.7 ms
fib             sustained Khipu 21 ms  Python 140 ms  Node 34 ms  C 5.8 ms  Rust 5.8 ms
fib_iterative   cold      Khipu 5.7 ms  Python 53 ms  Node 24 ms  C 2.9 ms  Rust 3.2 ms
fib_iterative   sustained Khipu 17 ms  Python 417 ms  Node 42 ms  C 9.2 ms  Rust 11 ms
loop            cold      Khipu 6.2 ms  Python 228 ms  Node 33 ms  C 2.1 ms  Rust 2.5 ms
loop            sustained Khipu 25 ms  Python 2079 ms  Node 144 ms  C 2.3 ms  Rust 2.7 ms
nested_loops    cold      Khipu 4.2 ms  Python 17 ms  Node 21 ms  C 2.1 ms  Rust 2.3 ms
nested_loops    sustained Khipu 9.1 ms  Python 219 ms  Node 24 ms  C 3.8 ms  Rust 3.8 ms
sieve           cold      Khipu 4.8 ms  Python 25 ms  Node 23 ms  C 2.0 ms  Rust 2.2 ms
sieve           sustained Khipu 19 ms  Python 514 ms  Node 50 ms  C 5.0 ms  Rust 5.0 ms
matrix          cold      Khipu 4.8 ms  Python 18 ms  Node 23 ms  C 2.3 ms  Rust 2.4 ms
matrix          sustained Khipu 9.0 ms  Python 244 ms  Node 27 ms  C 2.9 ms  Rust 4.5 ms
mandelbrot      cold      Khipu 4.4 ms  Python 26 ms  Node 22 ms  C 2.3 ms  Rust 2.5 ms
mandelbrot      sustained Khipu 6.9 ms  Python 232 ms  Node 25 ms  C 4.4 ms  Rust 4.2 ms
lists           cold      Khipu 5.6 ms  Python 39 ms  Node 27 ms  C 2.8 ms  Rust 3.0 ms
lists           sustained Khipu 14 ms  Python 265 ms  Node 75 ms  C 4.8 ms  Rust 5.5 ms
list_index      cold      Khipu 5.3 ms  Python 19 ms  Node 22 ms  C 2.1 ms  Rust 2.4 ms
list_index      sustained Khipu 14 ms  Python 76 ms  Node 23 ms  C 2.9 ms  Rust 2.6 ms
records         cold      Khipu 4.5 ms  Python 43 ms  Node 23 ms  C 2.1 ms  Rust 2.3 ms
records         sustained Khipu 8.2 ms  Python 326 ms  Node 31 ms  C 2.5 ms  Rust 2.5 ms
strings         cold      Khipu 23 ms  Python 41 ms  Node 26 ms  C 10 ms  Rust 11 ms
strings         sustained Khipu 191 ms  Python 280 ms  Node 39 ms  C 81 ms  Rust 114 ms
calls           cold      Khipu 5.8 ms  Python 31 ms  Node 23 ms  C 2.2 ms  Rust 2.5 ms
calls           sustained Khipu 19 ms  Python 184 ms  Node 33 ms  C 2.0 ms  Rust 2.5 ms
closures        cold      Khipu 5.8 ms  Python 34 ms  Node 22 ms  C 2.4 ms  Rust 2.4 ms
closures        sustained Khipu 20 ms  Python 232 ms  Node 28 ms  C 4.8 ms  Rust 3.9 ms
locals          cold      Khipu 4.7 ms  Python 38 ms  Node 26 ms  C 2.2 ms  Rust 2.4 ms
locals          sustained Khipu 11 ms  Python 268 ms  Node 62 ms  C 2.0 ms  Rust 2.6 ms
globals         cold      Khipu 5.2 ms  Python 74 ms  Node 22 ms  C 2.6 ms  Rust 3.9 ms
globals         sustained Khipu 9.7 ms  Python 313 ms  Node 26 ms  C 4.3 ms  Rust 10 ms
record_access   cold      Khipu 4.7 ms  Python 94 ms  Node 22 ms  C 2.3 ms  Rust 3.2 ms
record_access   sustained Khipu 11 ms  Python 814 ms  Node 26 ms  C 5.1 ms  Rust 10 ms
struct_access   cold      Khipu 4.7 ms  Python 31 ms  Node 22 ms  C 2.5 ms  Rust 3.3 ms
struct_access   sustained Khipu 11 ms  Python 189 ms  Node 25 ms  C 4.7 ms  Rust 11 ms
parallel        cold      Khipu 10 ms  Python 106 ms  Node 40 ms  C 2.7 ms  Rust 3.0 ms
parallel        sustained Khipu 227 ms  Python 329 ms  Node 62 ms  C 20 ms  Rust 21 ms
empty           cold      Khipu 3.5 ms  Python 12 ms  Node 21 ms  C 2.0 ms  Rust 2.2 ms
```

Against Node, sustained: faster on 16 of 18 (was 14), the two left being `strings` and `parallel`, neither part of this experiment. Start-up for an empty program 3.5 ms against 3.7 ms Before, under the 5 ms target.

## What was kept

Slices 1a and 2: `matrix` 13× faster (111 → 8.6 ms interleaved) and `closures` 5.7× faster (114 → 20 ms interleaved), nothing slower beyond its spread. Tests: `native::tests::native_loops_read_lists_of_lists_like_the_interpreter` and `native_loops_call_escaping_closures_like_the_interpreter`, `jit::tests::lists_of_lists_lower_for_reading_and_refuse_every_write`, `tests/wasm_kernels.rs` `a_loop_over_a_list_of_lists_is_refused_rather_than_emitted` and `a_loop_that_calls_a_closure_is_refused_rather_than_emitted`, and the list-of-lists crossing in `tests/native_memory.rs`. No new `unsafe`: the row table is plain memory the boundary owns and the kernel only reads, and captured cells are read and written by the boundary through `RefCell`, so CONTRIBUTING.md's count stays at 23.

## What was rejected, and why

- Lists built inside a kernel (1b): designed, measured, not built; the code it would make native costs 0.42 ms of a 9 ms run whose spread is 0.6 ms.
- Two locals holding closures of one `Proto` called in one loop, and a group function calling a name the loop holds a closure under: refused rather than supported, each found by a test that gave the wrong answer before the refusal.
- Inlining the closure body into the loop: one call per iteration saved, a second lowering path for function bodies paid; not tried, since the separate kernel was already ahead of Node.

## What is left

- Lists built inside a kernel, with the arena design above, when a benchmark spends its time building lists.
- Lists of lists as function parameters, `for row in rows`, and writes into a list of lists; each needs the table kept in step with the lists it points into.
- Closures called from a function kernel rather than a loop, and closures that capture lists or records.
- Strings, if allocation is first made cheaper in the interpreter, and records as `record` parameters, both carried over from Experiment 2.
- `parallel`, which is the scheduler's.

