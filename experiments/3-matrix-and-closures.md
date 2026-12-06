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

### 1. Lists of lists

`matrix` builds two 150 × 150 lists of lists with `make` and then multiplies them in three nested loops at the top of the script. Timing the two parts apart on the base binary: the whole program takes 111 ms, the two calls to `make` 0.7 ms of it. The time is in the loops, and they were interpreted because `a` and `b` are lists of lists, which had no kernel representation. So the slice was cut in two, reading a list of lists first, since that is where the time is, and building lists inside a kernel second, measured on its own.

**The representation, decided before the code.** A list of lists in a kernel is the same three values as any list: a handle, a data pointer and a length. The handle is zero, because nothing in a kernel may grow a list of lists. The data pointer points at a table the boundary builds on entry, one 16-byte entry per inner list holding that list's data pointer and its length. The boundary first clones the inner lists' references, then holds the outer list and every inner list borrowed for the whole call, and checks that each inner list is a list of numbers; any other item, or an inner list already borrowed (because the same list is also a loop variable the kernel may push onto), and the call runs on the bytecode instead. Inside the kernel everything reached through a list of lists is read only: no `push`, no index store, no reassignment, and neither the outer list nor an inner one may be passed to a function, since a callee may write into a list parameter. That keeps Experiment 2's rule that one list never has two cached data pointers that could disagree: an inner list may appear in the table twice, but nothing changes it while the kernel runs.

**What a read costs.** `b[k][j]` is two bounds checks and three loads: check `k` against the outer length, load the inner list's data pointer and length from the table, check `j` against that length, load the number. `let row = a[i]` does the first half once and keeps the row as a read-only list local. Entering a kernel costs one reference clone, one borrow and one table entry per inner list, so it is linear in the number of rows; for `matrix` the outer loop is entered once.

**Failure.** Reading writes nothing, so a kernel that fails on an index out of range returns without having written, its loop variables are not written back, and the loop is rerun on the bytecode, which raises the same error at the same line.

**What it refuses.** Lists of lists as function parameters (only loop variables take this kind), lists whose items are not all number lists, `for row in rows`, and every write named above.

Tests: `native::tests::native_loops_read_lists_of_lists_like_the_interpreter` (the product of two small matrices through a row local and a double index, a row index and a column index out of range and a fractional index, each with the interpreter's message and line and the loop variable unchanged; a loop that pushes onto a list that is also an inner list of a list it reads, which must run on the bytecode and see the push; a list of lists changed by bytecode between entries; a list of lists with a string list inside); `jit::tests::lists_of_lists_lower_for_reading_and_refuse_every_write`; `tests/wasm_kernels.rs` `a_loop_over_a_list_of_lists_is_refused_rather_than_emitted`; and `tests/native_memory.rs`, which now also enters a loop over a list of lists half a million times and checks resident memory stays within 8 MB.
