# Experiment 21 — the ceiling of an LLVM backend

## Context

From phase 1 of the Experimental section of ROADMAP.md:

> LLVM backend for `khipu build --release`: inlining, loop-invariant motion and SIMD that Cranelift does not do; Cranelift stays for the JIT and the web

A second backend is a second compiler to keep correct for as long as the language lives. Before anyone starts, one question can be answered in a night: if LLVM compiled the kernels Khipu already makes, with every check left in, how much faster would they be?

## Threshold, written before measuring

The roadmap gives this item no number. The rule set beforehand (8681561): the kernels of the seven benchmarks in `benchmarks/cpu` are compiled by Cranelift and by clang at -O2 and -O3 from the same kernel IR, with the same checks and the same results. The gain of a benchmark is the time inside its kernels with Cranelift divided by the time with clang, compilation excluded. If the median gain over the seven is under 1.3× at both levels, a second backend is not justified. The other benchmarks that run in kernels are reported but do not count towards the median.

## Machine

| | |
|---|---|
| date | 2026-12-23 |
| branch | `experiment-20`, shared with Experiment 20; the numbers were taken on `main` at 0376066 |
| cpu | Apple M5 |
| os | Darwin 27.2.0, arm64 |
| cranelift | 0.138.0, `opt_level=speed` |
| clang | Apple clang 21.0.0 (clang-2100.5.3.3), `-mcpu=native` |

There is no `opt` or `llc` on this machine, so the kernels go through C and clang rather than through LLVM IR. The optimizer behind it is the same.

## What was built

A translator from the kernel IR of `src/kernel.rs` to C (439 lines) and a hook of 34 lines that sits where `jit::compile` is called. With `KHIPU_CLANG=-O2` set, a kernel group is written as one C file, compiled to a library, loaded, and its entry points are handed to the runtime in place of Cranelift's. Nothing else changes: the interpreter, the boundary that copies arguments, and the context are the same code, so a benchmark runs whole and prints its answer either way. The hook also adds up the time spent inside kernels.

The C has the semantics of `src/jit.rs`, statement by statement:

- `-ffp-contract=off` and no fast-math flag, so no fused multiply-add and no reordering of floating point.
- `-fno-strict-float-cast-overflow`, so a float too large for an integer saturates as `fcvt_to_sint_sat` does.
- Every index check with its three conditions, `range`'s check for whole numbers, the call depth and its limit, the error, line, index and length left in the context, and the flag that says a list was written.
- `%` with the same quick path and the same call to the runtime for the rest; `push` through the same runtime functions.
- The context is `restrict`: a list's memory never overlaps it, which any backend would know.

A kernel that builds text is not translated, so `strings` is left out; `parallel` measures threads and `empty` has no kernel.

The translator and the hook are not kept in the tree, because they are too long for a write-up and are not a feature. They are in this branch's history at 9f46b86, as `experiments/21-llvm-ceiling/`.

## Same answers

The seventeen benchmarks print the same output under Cranelift, -O2 and -O3 on every run that was timed; the driver stops if one differs.

Nine more programs were written for the edges, and each printed the same under the three: arithmetic, comparisons and `%` over 20 × 20 awkward numbers (NaN, infinities, both zeros, denormals, the neighbours of 2^53; 278,150 bytes of output, with reciprocals to show the sign of a zero), a list that grows while it is read, a recursion that ends just under the limit, and six that stop with an error: too deep, an index of 0.5, of NaN, of -1 and one past the end, and a `range` over a fraction. The errors have the same code, text and line.

## Numbers

`python3 experiments/21-llvm-ceiling/run.py measure 11` at commit 3f265d5: sustained sizes of `benchmarks/suite.json`, eleven runs of each, interleaved, milliseconds inside kernels, median and range.

| Benchmark | Cranelift | clang -O2 | | clang -O3 | |
|---|---|---|---|---|---|
| fib | 16.00 (15.48–16.47) | 17.27 (16.54–18.59) | 0.93× | 16.43 (15.67–17.00) | 0.97× |
| fib_iterative | 12.57 (11.80–13.66) | 9.51 (9.37–10.62) | 1.32× | 12.23 (11.93–13.24) | 1.03× |
| loop | 20.33 (19.55–22.37) | 15.81 (15.37–16.88) | 1.29× | 15.72 (15.38–16.72) | 1.29× |
| nested_loops | 3.71 (3.27–3.87) | 2.49 (2.49–2.54) | 1.49× | 2.43 (2.43–2.48) | 1.53× |
| sieve | 11.97 (11.76–12.77) | 11.28 (10.76–11.87) | 1.06× | 11.09 (10.90–11.75) | 1.08× |
| matrix | 3.55 (3.39–3.70) | 2.53 (2.48–2.66) | 1.40× | 2.55 (2.47–2.64) | 1.40× |
| mandelbrot | 1.71 (1.70–1.72) | 1.35 (1.32–1.37) | 1.27× | 1.35 (1.34–1.36) | 1.27× |
| **median of the seven** | | | **1.29×** | | **1.27×** |
| lists | 9.03 (8.95–9.45) | 8.85 (8.80–9.27) | 1.02× | 8.87 (8.77–9.64) | 1.02× |
| list_index | 9.50 (9.49–9.58) | 3.22 (3.18–3.29) | 2.95× | 2.98 (2.93–3.14) | 3.19× |
| records | 2.60 (2.32–3.15) | 2.12 (2.09–2.15) | 1.23× | 2.14 (2.07–2.17) | 1.21× |
| struct_list | 1.20 (1.16–1.26) | 0.79 (0.79–0.80) | 1.51× | 0.80 (0.80–0.81) | 1.50× |
| calls | 2.93 (2.64–3.47) | 1.49 (1.48–1.51) | 1.97× | 1.51 (1.50–1.52) | 1.94× |
| closures | 15.43 (15.42–15.46) | 2.43 (2.40–2.45) | 6.34× | 2.43 (2.40–2.45) | 6.35× |
| locals | 6.85 (6.69–7.03) | 5.78 (5.77–5.90) | 1.19× | 5.78 (5.71–5.86) | 1.19× |
| globals | 4.89 (4.22–8.77) | 3.17 (3.16–3.28) | 1.55× | 3.31 (3.14–3.51) | 1.48× |
| record_access | 6.88 (6.47–7.03) | 5.17 (5.08–5.48) | 1.33× | 5.20 (5.04–5.28) | 1.32× |
| struct_access | 6.20 (6.17–6.23) | 5.77 (5.47–5.85) | 1.07× | 5.77 (5.56–5.83) | 1.07× |

The -O2 median was taken again in five later turns: 1.26×, 1.26×, 1.27×, 1.28× and once 1.30×, which is the line itself. The answer is "at the line or just under it", never clearly over.

**How firm the line is.** Code placement alone moves a tight loop by as much as the distance to the threshold. The inner loop of `fib_iterative`, the same nine instructions started at sixteen different byte offsets, took between 3.37 and 4.05 ms (1.20×). That is why clang's -O2 and -O3 differ by a quarter on that row. The verdict rests on a median of seven, not on any one row.

## Where the lead comes from

The same measurement with parts of clang switched off, seven runs each, gain over Cranelift:

| Benchmark | -O2 | no SIMD | and no unrolling | and no inlining |
|---|---|---|---|---|
| fib_iterative | 1.33× | 1.33× | 1.31× | 1.14× |
| nested_loops | 1.45× | 1.45× | 1.45× | 1.11× |
| matrix | 1.41× | 1.41× | 1.44× | 1.42× |
| mandelbrot | 1.26× | 1.27× | 1.27× | 1.27× |
| list_index | 2.97× | 2.98× | 2.95× | 2.18× |
| struct_list | 1.51× | 1.52× | 1.52× | 1.52× |
| calls | 1.78× | 1.63× | 1.57× | 1.24× |
| closures | 6.31× | 5.35× | 5.48× | 4.25× |
| median of the seven | 1.28× | 1.28× | 1.28× | 1.14× |

SIMD, which the roadmap item names first among the reasons, gives nothing. Numbers in Khipu are floats added in order, and an exact sum cannot be split into lanes; every list access can fail, which stops the vectorizer too. The `no inlining` column also turns the quick path of `%` into a call, since it is a function in the C, so `nested_loops` and `list_index` overstate what inlining is worth.

What is left has names, and none of them needs LLVM:

1. **A call on a path that is never taken.** `%` calls the runtime for fractions and huge numbers. Cranelift keeps no floating-point register across a call, so the running total of every loop with a `%` lived on the stack, on the quick path too, and the loop ran at the speed of a store followed by a load of the same address.
2. **`&&` in a condition made into a bool first.** The parts of `while i < 50 && x * x + y * y <= 4` met in a block that tested the bool again, so Cranelift could not see that the body runs only after `x * x` was computed, and computed it twice.
3. **The call depth read again on the way out.** Each kernel loads the depth, takes one off and stores it, though it is always the value the kernel found. Storing the old value instead made `fib` 1.41× faster (15.95 → 11.27 ms), at each of eight code layouts. It was not kept: over the same eight layouts `globals` went from 5.03 to 6.00 ms in the median, and `fib_iterative` stayed at 10.3 to 12.5 ms in six of them but took about 17 ms in two, one of which is the layout it would have shipped with. Why is not known.
4. **Checks that are always true.** `for k in range(n)` followed by `row[k]` asks whether `k` is whole and not below zero. With the loop's integer counter used for the check and the address, `matrix` went from 3.62 to 3.04 ms (1.19×), the ranges just touching. That belongs to the work on list bounds checks in Experiment 22 and was not kept here; it is on the branch `experiment-20-counter-index`.
5. **Inlining of small kernels**, worth about 1.3× on `calls` and on `closures` by the last two columns above. Not built.

## What was kept

Two changes for 1 and one for 2, in `src/jit.rs`, a commit each:

- The slow path of `%` goes through a small function compiled with Cranelift's `preserve_all` convention, which saves every register it touches and leaves its answer in the context. The quick path keeps its totals in registers.
- Each side of `%` is checked on its own, so the check of a divisor that stays the same leaves the loop.
- `if` and `while` turn `&&`, `||` and `!` into jumps instead of a bool.

Milliseconds inside kernels, eleven interleaved runs, before and after the three, and what clang -O2 still gains on the result:

| Benchmark | before | after | | clang still |
|---|---|---|---|---|
| list_index | 9.42 (9.39–9.45) | 3.47 (3.46–3.47) | **2.72×** | 1.08× |
| fib_iterative | 12.61 (11.48–13.34) | 10.08 (9.99–10.65) | **1.25×** | 1.09× |
| nested_loops | 3.47 (3.25–4.16) | 2.80 (2.75–2.80) | **1.24×** | 1.12× |
| mandelbrot | 1.70 (1.68–1.74) | 1.51 (1.49–1.57) | **1.13×** | 1.13× |
| fib | 15.69 (15.32–16.05) | 15.95 (15.35–16.19) | 0.98× | 0.97× |
| loop | 19.45 (18.68–19.67) | 18.81 (18.43–19.68) | 1.03× | 1.29× |
| sieve | 11.65 (11.42–11.88) | 11.73 (11.54–12.00) | 0.99× | 1.09× |
| matrix | 3.62 (3.39–3.67) | 3.54 (3.38–3.71) | 1.02× | 1.36× |
| globals | 5.12 (4.48–9.21) | 5.79 (4.34–9.63) | 0.88× | 1.83× |

The first four are clear of the spread. `globals` swings by a factor of two from run to run with both, so its row says nothing. The other twelve of the seventeen, eight of them not in the table, are between 0.98× and 1.10× with ranges that overlap.

A whole run of `khipu`, start-up included, against `main` at 7f9669a, eleven runs each: `list_index` 19.2 → 11.2 ms (1.71×), `nested_loops` 10.5 → 9.4 (1.11×), `fib_iterative` 19.4 → 17.8 (1.09×), `mandelbrot` 8.2 → 7.9 (1.04×, ranges overlapping). The other sixteen, `empty` among them, are between 0.98× and 1.03×, inside their ranges, and all twenty print the same as before.

## Verdict

**No.** The median gain is 1.29× at -O2 and 1.27× at -O3, under the 1.3× that was to justify a second backend. After three small changes to the lowering it is 1.12× at -O2. The margin was thin: the seven alone put LLVM at the line, not far below it. What settles it is that more than half of the lead in the median came from two things that could be put right in the backend there is.

## What this does not show

- Only kernels were compiled. A backend that also compiled what stays on the bytecode would have more to win, but that is the first item of phase 1, not this one.
- One machine, one architecture. On x64 the gap was not measured, and the three changes were not run there; Cranelift supports `preserve_all` on both.
- The time clang takes is excluded: 36 ms for a kernel group (median of fifteen groups, 34 to 40). That is fine for `khipu build --release` and rules it out for the JIT.
- LLVM was given the kernel IR as it is. An IR that kept integers and lists' lengths as integers would help both compilers.

## What would come next

Inlining a small function kernel into the loop that calls it, in the kernel IR and so for every backend including the web. `closures` (6.4×), `calls` (2.0×) and `globals` (1.8×) are where clang still leads by the most; switching its inlining off took away part of the lead on the first two.
