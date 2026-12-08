# Experiment 4 — kernels inside tasks

## Context

Third pass on "Whole-program typed AOT" in the Experimental section of ROADMAP.md, aimed at the one benchmark Experiments 2 and 3 both set aside as "the scheduler's": `parallel`, where Khipu was 3.6× behind Node. Experiment 3 left the "Competitive with Node" box at faster on 16 of 18 sustained benchmarks, with `strings` and `parallel` behind.

The finding this starts from: `parallel` spawns eight tasks that each run `crunch`, a plain number loop, and the same loop ran about three times slower inside one spawned task than when `crunch` was called from the main program. A loop in the main program compiles to a native kernel the first time it is reached; a loop inside a task never did.

Judged as in Experiments 2 and 3: kept only if, on the full suite at sustained sizes, it made at least one benchmark faster by more than that benchmark's run-to-run spread, made none slower by more than its spread, and kept start-up for an empty program under 5 ms.

## Machine and command

| | |
|---|---|
| date | 2026-12-08 |
| branch | from `main` (11e93ba) |
| cpu | Apple M5 |
| os | macOS-27.2.1-arm64-arm-64bit-Mach-O |
| python | Python 3.15.2 |
| node | v25.9.0 |
| c | Apple clang version 21.0.0 (clang-2100.3.34.2) |
| rust | rustc 1.100.0 (0ef1bc386 2026-11-09) |
| command | `python3 scripts/bench.py --no-write` |

The machine was not idle: other sessions kept load averages between 3 and 7 through every run. Where a number below could be noise, the base binary and the branch binary were run interleaved, seven times each on the same program at its sustained size, and the medians are shown.

## Confirming the finding

Before any change, on the base binary (11e93ba), the task body of `parallel` with `N = 3,000,000` and one task, against the same function called directly from the main program and its result read from the same channel; `/usr/bin/time`, three runs each after a warm-up:

```
direct   0.02 s  0.02 s  0.02 s
task     0.08 s  0.07 s  0.08 s
```

Two gates kept every loop in a task on the bytecode, and either alone would have been enough:

- `spawn` packs the function into a `Send` form and the worker unpacks it into a fresh `Proto`. The pack carried the code, constants, inner functions, struct and enum tables and patterns, but not `loops` (the `LoopSource` entries the `Loop` instruction consults), not `source` (the function's AST, which a function kernel is lowered from), not `kernel_struct_layouts` and not `top_level`. `unpack_proto` set them empty, so the `Loop` instruction found no source and fell through to the bytecode, and `entry` found no source and could not compile the function either.
- A task's VM is preemptive: it yields to the worker's other tasks every `SLICE` backward jumps or calls. Both the function-kernel call and the `Loop` instruction were skipped outright when the VM was preemptive, since a kernel runs to its end without yielding, and the same flag served `run_with_budget`, which must be able to stop a program.

## What was built

**The pack carries what a kernel needs.** A `LoopSource` holds the loop's AST statement and a `Cell<Tier>`; the AST held `Rc<Block>`, `Rc<StructDecl>` and `Rc<EnumDecl>`, none of which may cross a thread. Those three became `Arc` (the parser makes each once and the compiler, checker and kernel only read them, so the only cost is an atomic increment per clone at compile time). `PortableProto` gained the loop sources without their tiers (owner, line, index, statement, variables), a clone of the function's `Source`, the struct layouts and the top-level flag, and `unpack_proto` rebuilds each `LoopSource` with a fresh default tier. The function's `Source` derives `Clone` for this; `Proto` keeps its `Rc<Source>` so nothing in the native tier changed.

**A task's VM compiles its loops like the main program's.** The `Loop` instruction no longer asks whether the VM is preemptive. It asks a new `budgeted` flag that only `run_with_budget` sets, since that is the one caller that must be able to stop a program that never ends: the first attempt gated on nothing, and the pre-commit hook sat for eleven hours on `a_budget_stops_a_program_that_never_ends`, whose `while true` loop had compiled to a kernel that could never yield. What a task gives up is preemption inside a loop kernel: it runs to its end before the worker looks at its other tasks. A kernel never blocks, receives or sleeps, since none of those lowers, so what it costs is that tasks queued behind it on the same worker wait until the loop ends, as they would behind a busy worker thread in Node. The loop's values are written back to the task's locals and globals when the kernel returns, so a task that yields later resumes on the bytecode with the state the kernel left.

Function kernels stay off in a preemptive VM. `parallel` does not need them (`crunch` ends with `send`, which no kernel lowers, so the function is rejected and its loop is what compiles), and `tasks_take_turns_inside_deep_recursion` tests that a task recursing 8,000 deep yields in the middle, which a compiled function would not do. Turning them on is a decision about fairness, not a slice of this experiment.

**Compiled code stays on the thread that made it.** Each worker has its own Cranelift context in a `thread_local`, compiles its own copy of a function (the unpacked `Proto` and its tiers are per thread, since the unpack cache is per thread too), and keeps its `GENERATION` counter per thread, so a global redefined inside a task invalidates only that worker's code. Nothing compiled is ever reached from another thread.

**A kernel checks what it was compiled against.** A worker's unpack cache hands every task that runs the same function the same `Proto`, tiers included, so a loop kernel compiled while task A ran is what task B finds on that worker. The kernel calls the global functions and builtins it resolved by name when it was compiled, and the main thread's `invalidate` bumps only the main thread's generation, so a `step` redefined on the main thread between two spawns would have gone unnoticed: the second task's globals hold the new `step`, the kernel calls the old one. Found by review. Each `Native` now carries the bindings its group resolved (the slot and name of every global function it calls, with the `Proto` it found there, and of every builtin it treated as the builtin), and a cached loop kernel is reused only while every binding still holds in the entering closure's globals, checked by pointer the way the closure guard is. A proto that did not change packs to the same `Arc` and unpacks on a worker to the same `Rc<Proto>`, so the check passes for an unchanged callee and fails for a rebound one, which recompiles against the new globals. Two tasks with different bindings taking turns on one worker would recompile on each entry, bounded by the cap. The cost is one slot read per binding per loop entry, not per iteration.

**The compile cap is one counter for the process.** It was per thread, so a machine with ten workers could leak ten times `MAX_COMPILES` kernels; it is now one atomic that counts installs that succeeded, since a refused group or a retry with another list kind compiles nothing. For a long-lived server this means the process compiles at most 2,000 groups in its life over every worker together: once reached, every further loop and function runs on the bytecode, on the main thread too. A server that spawns tasks running the same functions does not approach it, since a worker compiles a function once and reuses it; one that defines new functions without end would, as it did before per thread.

Tests: `native::tests::native_loops_run_inside_spawned_tasks_like_the_interpreter` (the benchmark's loop in one task gives the value the interpreter gives and the test build's record of compiled kernels names that loop's owner, which is deterministic where a process-wide count under parallel tests is not; a struct and a list inside a task's loop; eight tasks summed through a channel), `native::tests::a_task_loop_sees_a_callee_rebound_between_spawns` (a task's loop calls a global once, the main thread rebinds the global, and 64 more tasks of the same function must all see the new one; without the binding check 4 of 64 did) and `tests/cli.rs` `a_kernel_fault_inside_a_spawned_task_is_the_task_error` (an index out of range in a task's loop ends the program with `in a spawned task: index 2 is out of range, the length is 2` pointing at the line, through the binary, since a task's error exits the process). Putting the loop gate back on `preemptive` makes the first test fail with "the loop inside the task ran on the bytecode".

## Before

`python3 scripts/bench.py --no-write` on 11e93ba, before any change. Full output:

```
fib             cold      Khipu 6.4 ms  Python 24 ms  Node 23 ms  C 2.5 ms  Rust 2.7 ms
fib             sustained Khipu 23 ms  Python 150 ms  Node 36 ms  C 6.4 ms  Rust 6.2 ms
fib_iterative   cold      Khipu 7.4 ms  Python 61 ms  Node 28 ms  C 3.4 ms  Rust 3.7 ms
fib_iterative   sustained Khipu 18 ms  Python 441 ms  Node 43 ms  C 9.6 ms  Rust 11 ms
loop            cold      Khipu 7.6 ms  Python 262 ms  Node 36 ms  C 2.4 ms  Rust 2.7 ms
loop            sustained Khipu 28 ms  Python 3063 ms  Node 155 ms  C 2.9 ms  Rust 3.5 ms
nested_loops    cold      Khipu 5.6 ms  Python 20 ms  Node 24 ms  C 2.3 ms  Rust 2.6 ms
nested_loops    sustained Khipu 11 ms  Python 244 ms  Node 27 ms  C 4.3 ms  Rust 4.5 ms
sieve           cold      Khipu 5.7 ms  Python 27 ms  Node 25 ms  C 2.3 ms  Rust 2.4 ms
sieve           sustained Khipu 20 ms  Python 529 ms  Node 51 ms  C 4.9 ms  Rust 5.3 ms
matrix          cold      Khipu 5.5 ms  Python 18 ms  Node 22 ms  C 2.1 ms  Rust 2.5 ms
matrix          sustained Khipu 9.8 ms  Python 259 ms  Node 27 ms  C 3.1 ms  Rust 4.7 ms
mandelbrot      cold      Khipu 4.9 ms  Python 25 ms  Node 22 ms  C 2.2 ms  Rust 2.4 ms
mandelbrot      sustained Khipu 7.0 ms  Python 229 ms  Node 24 ms  C 3.6 ms  Rust 4.1 ms
lists           cold      Khipu 6.3 ms  Python 39 ms  Node 28 ms  C 2.6 ms  Rust 3.0 ms
lists           sustained Khipu 15 ms  Python 276 ms  Node 70 ms  C 5.1 ms  Rust 5.5 ms
list_index      cold      Khipu 6.1 ms  Python 20 ms  Node 23 ms  C 2.4 ms  Rust 2.5 ms
list_index      sustained Khipu 15 ms  Python 79 ms  Node 26 ms  C 3.0 ms  Rust 2.6 ms
records         cold      Khipu 5.7 ms  Python 46 ms  Node 25 ms  C 2.3 ms  Rust 2.6 ms
records         sustained Khipu 9.8 ms  Python 330 ms  Node 28 ms  C 2.6 ms  Rust 2.4 ms
strings         cold      Khipu 24 ms  Python 41 ms  Node 25 ms  C 11 ms  Rust 11 ms
strings         sustained Khipu 193 ms  Python 282 ms  Node 41 ms  C 82 ms  Rust 106 ms
calls           cold      Khipu 6.4 ms  Python 31 ms  Node 23 ms  C 2.2 ms  Rust 2.4 ms
calls           sustained Khipu 19 ms  Python 189 ms  Node 33 ms  C 2.2 ms  Rust 2.6 ms
closures        cold      Khipu 6.6 ms  Python 36 ms  Node 23 ms  C 2.6 ms  Rust 2.6 ms
closures        sustained Khipu 22 ms  Python 233 ms  Node 27 ms  C 4.8 ms  Rust 4.3 ms
locals          cold      Khipu 5.5 ms  Python 38 ms  Node 25 ms  C 2.2 ms  Rust 2.4 ms
locals          sustained Khipu 13 ms  Python 269 ms  Node 64 ms  C 2.3 ms  Rust 2.7 ms
globals         cold      Khipu 6.4 ms  Python 77 ms  Node 23 ms  C 2.9 ms  Rust 4.2 ms
globals         sustained Khipu 11 ms  Python 332 ms  Node 27 ms  C 4.7 ms  Rust 11 ms
record_access   cold      Khipu 5.7 ms  Python 95 ms  Node 23 ms  C 2.5 ms  Rust 3.4 ms
record_access   sustained Khipu 12 ms  Python 828 ms  Node 27 ms  C 5.1 ms  Rust 11 ms
struct_access   cold      Khipu 5.5 ms  Python 32 ms  Node 23 ms  C 2.5 ms  Rust 3.4 ms
struct_access   sustained Khipu 11 ms  Python 190 ms  Node 26 ms  C 4.6 ms  Rust 11 ms
parallel        cold      Khipu 14 ms  Python 131 ms  Node 48 ms  C 2.9 ms  Rust 3.2 ms
parallel        sustained Khipu 236 ms  Python 356 ms  Node 64 ms  C 21 ms  Rust 21 ms
empty           cold      Khipu 5.2 ms  Python 15 ms  Node 24 ms  C 2.5 ms  Rust 2.8 ms
```

## Measured

The task body alone, as above, on the branch binary: `direct` 0.02 s and `task` 0.02 s. The full `parallel` program at its sustained size (`N = 5,000,000`, eight tasks), three runs each: base 0.26, 0.24, 0.25 s; branch 0.05, 0.05, 0.05 s.

The base binary (11e93ba) and the branch binary interleaved, seven runs each at sustained sizes, median and range, on every benchmark but start-up:

```
fib            base    26.7 ms  head    23.4 ms    1.1x   base 24-48  head 22-37
fib_iterative  base    21.4 ms  head    22.6 ms    0.9x   base 19-34  head 19-31
loop           base    27.6 ms  head    27.7 ms    1.0x   base 27-30  head 27-57
nested_loops   base    10.6 ms  head    12.1 ms    0.9x   base 10-19  head 10-23
sieve          base    25.6 ms  head    24.1 ms    1.1x   base 21-28  head 23-28
matrix         base    10.2 ms  head    10.3 ms    1.0x   base 9-13  head 10-11
mandelbrot     base     8.9 ms  head     8.4 ms    1.0x   base 8-10  head 7-10
lists          base    17.4 ms  head    18.0 ms    1.0x   base 16-19  head 16-20
list_index     base    17.8 ms  head    18.0 ms    1.0x   base 17-22  head 17-22
records        base     8.9 ms  head     8.6 ms    1.0x   base 8-10  head 8-9
strings        base   243.4 ms  head   224.4 ms    1.1x   base 209-326  head 212-280
calls          base    23.2 ms  head    23.1 ms    1.0x   base 21-26  head 21-27
closures       base    22.6 ms  head    22.9 ms    1.0x   base 21-24  head 22-25
locals         base    22.1 ms  head    15.7 ms    1.4x   base 12-33  head 13-31
globals        base    22.7 ms  head    22.8 ms    1.0x   base 18-25  head 19-25
record_access  base    16.8 ms  head    13.8 ms    1.2x   base 13-24  head 13-19
struct_access  base    11.9 ms  head    12.0 ms    1.0x   base 12-15  head 12-14
parallel       base   313.6 ms  head    69.9 ms    4.5x   base 290-411  head 58-90
```

## After

`python3 scripts/bench.py --no-write` on dd6e39a, the last code change of the branch. Full output:

```
fib             cold      Khipu 6.2 ms  Python 24 ms  Node 23 ms  C 2.5 ms  Rust 2.7 ms
fib             sustained Khipu 21 ms  Python 133 ms  Node 34 ms  C 5.8 ms  Rust 5.8 ms
fib_iterative   cold      Khipu 6.3 ms  Python 53 ms  Node 24 ms  C 2.9 ms  Rust 3.2 ms
fib_iterative   sustained Khipu 18 ms  Python 479 ms  Node 43 ms  C 9.4 ms  Rust 11 ms
loop            cold      Khipu 7.5 ms  Python 235 ms  Node 36 ms  C 2.4 ms  Rust 2.7 ms
loop            sustained Khipu 26 ms  Python 2132 ms  Node 140 ms  C 2.4 ms  Rust 2.8 ms
nested_loops    cold      Khipu 5.2 ms  Python 18 ms  Node 23 ms  C 2.3 ms  Rust 2.5 ms
nested_loops    sustained Khipu 10 ms  Python 222 ms  Node 26 ms  C 4.3 ms  Rust 4.0 ms
sieve           cold      Khipu 5.6 ms  Python 26 ms  Node 24 ms  C 2.2 ms  Rust 2.4 ms
sieve           sustained Khipu 19 ms  Python 470 ms  Node 48 ms  C 4.9 ms  Rust 4.9 ms
matrix          cold      Khipu 5.2 ms  Python 17 ms  Node 21 ms  C 2.0 ms  Rust 2.2 ms
matrix          sustained Khipu 9.6 ms  Python 249 ms  Node 27 ms  C 2.8 ms  Rust 4.6 ms
mandelbrot      cold      Khipu 4.9 ms  Python 25 ms  Node 22 ms  C 2.1 ms  Rust 2.4 ms
mandelbrot      sustained Khipu 6.7 ms  Python 228 ms  Node 23 ms  C 3.3 ms  Rust 3.4 ms
lists           cold      Khipu 5.8 ms  Python 38 ms  Node 25 ms  C 2.4 ms  Rust 2.8 ms
lists           sustained Khipu 14 ms  Python 272 ms  Node 69 ms  C 4.6 ms  Rust 5.3 ms
list_index      cold      Khipu 5.7 ms  Python 18 ms  Node 22 ms  C 2.0 ms  Rust 2.2 ms
list_index      sustained Khipu 14 ms  Python 75 ms  Node 23 ms  C 2.7 ms  Rust 2.4 ms
records         cold      Khipu 5.2 ms  Python 43 ms  Node 22 ms  C 2.0 ms  Rust 2.2 ms
records         sustained Khipu 7.4 ms  Python 320 ms  Node 24 ms  C 2.3 ms  Rust 2.3 ms
strings         cold      Khipu 23 ms  Python 39 ms  Node 24 ms  C 10.0 ms  Rust 10 ms
strings         sustained Khipu 190 ms  Python 277 ms  Node 40 ms  C 82 ms  Rust 107 ms
calls           cold      Khipu 6.1 ms  Python 30 ms  Node 22 ms  C 2.1 ms  Rust 2.2 ms
calls           sustained Khipu 20 ms  Python 190 ms  Node 33 ms  C 1.9 ms  Rust 2.4 ms
closures        cold      Khipu 6.5 ms  Python 35 ms  Node 22 ms  C 2.5 ms  Rust 2.3 ms
closures        sustained Khipu 21 ms  Python 229 ms  Node 25 ms  C 4.6 ms  Rust 3.9 ms
locals          cold      Khipu 5.4 ms  Python 38 ms  Node 25 ms  C 2.1 ms  Rust 2.4 ms
locals          sustained Khipu 12 ms  Python 275 ms  Node 64 ms  C 2.2 ms  Rust 2.6 ms
globals         cold      Khipu 6.7 ms  Python 80 ms  Node 25 ms  C 3.0 ms  Rust 4.3 ms
globals         sustained Khipu 12 ms  Python 335 ms  Node 27 ms  C 5.0 ms  Rust 11 ms
record_access   cold      Khipu 5.7 ms  Python 99 ms  Node 23 ms  C 2.6 ms  Rust 3.4 ms
record_access   sustained Khipu 12 ms  Python 837 ms  Node 25 ms  C 4.9 ms  Rust 11 ms
struct_access   cold      Khipu 5.2 ms  Python 30 ms  Node 22 ms  C 2.2 ms  Rust 3.1 ms
struct_access   sustained Khipu 11 ms  Python 186 ms  Node 25 ms  C 4.5 ms  Rust 10 ms
parallel        cold      Khipu 12 ms  Python 122 ms  Node 44 ms  C 2.9 ms  Rust 3.1 ms
parallel        sustained Khipu 54 ms  Python 360 ms  Node 68 ms  C 21 ms  Rust 22 ms
empty           cold      Khipu 4.3 ms  Python 12 ms  Node 21 ms  C 2.1 ms  Rust 2.2 ms
```

The load averages were between 6 and 8 for every run, higher than in Experiment 3, and every row of the interleaved table is slower on both binaries than the full-suite medians by a few milliseconds for it. `parallel` is 4.5× faster (314 → 70 ms interleaved; 236 → 54 ms in the full suite). No other row moved beyond its range: `fib_iterative` 21.4 → 22.6 ms sits inside both ranges of 19 to 34, and `nested_loops` 10.6 → 12.1 ms inside 10 to 23. The branch binary has nothing new on the path of a loop in the main program, so no change there was expected; `locals` and `record_access` reading faster on the branch is the load, not the code. Start-up 4.3 ms, under the 5 ms target, against 5.2 ms for the base run a few minutes earlier on the same busy machine. Kept.

Against Node, sustained: faster on 17 of 18 (was 16), `parallel` now 54 ms against Node's 68 ms; the one left behind is `strings`, measured allocation-bound in Experiment 2.

## What was kept

Everything built: the AST shared through `Arc`, the pack carrying loop sources, source, struct layouts and the top-level flag, the loop gate on `budgeted` instead of `preemptive`, the binding check on a cached loop kernel, and the one compile counter for the process. `parallel` 4.5× faster (314 → 70 ms interleaved), nothing slower beyond its spread, and the binding check left the full `parallel` program at 0.05 s. Tests: `native::tests::native_loops_run_inside_spawned_tasks_like_the_interpreter`, `native::tests::a_task_loop_sees_a_callee_rebound_between_spawns` and `tests/cli.rs` `a_kernel_fault_inside_a_spawned_task_is_the_task_error`. No new `unsafe`: compiled code is reached only from the thread that compiled it, and the pack boundary copies plain data, so CONTRIBUTING.md's count stays at 23.

## What was rejected, and why

- Loop kernels in a budgeted run: tried by accident, as the first version of the gate, and found by the hook when `a_budget_stops_a_program_that_never_ends` never ended. A run that must be stoppable cannot hand a loop to code that does not yield.
- Function kernels in a preemptive VM: not turned on, since `parallel` does not need them and a task recursing deep is tested to take turns.

## What is left

- Function kernels inside tasks, once the scheduler decides how a compiled function should share a worker; the gate is one condition in `src/vm.rs`.
- A loop kernel inside a task holds its worker until the loop ends, and a loop that never ends holds it forever. A task running `while true` with no `break` now pins its worker where before it took turns, and with one such task per worker every other task waits and the main thread's next `receive` never returns. Such a loop computes nothing anyone can read, since a kernel lowers no `receive`, `send` or `sleep`, so this was left as a documented change rather than keeping exit-less loops on the bytecode; a yield point in the kernel, or a rule that an exit-less loop stays on the bytecode, is what would restore the turns.
- `strings`, the one benchmark still behind Node, carried over from Experiment 2.
