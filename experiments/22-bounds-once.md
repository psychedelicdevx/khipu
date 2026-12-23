# Experiment 22 — check the bounds once

## Context

[Experiment 11](11-loop-decides-layout.md) laid a list of structs out as columns by hand and found the columns slower, and traced it to the bounds checks. `for p in ps` needs none, and `x[i]` checks each access. From what would come next in that experiment:

> `for i in range(n)` with `x[i]` checks every access, and that is half the time of the column version. Checking `n` against each list's length once before the loop, where the lists do not grow and `i` is not assigned, could be worth up to 2× on one thread.

An access `xs[i]` in a kernel is three comparisons of `f64` (whole, not negative, less than the length), a branch, a conversion of the index to an integer, and the load. In `for i in range(a, b)` the first comparison is true by construction, and the other two hold for every turn if `a >= 0` and `b <= len(xs)`.

## Hypothesis

Written before the first measurement.

- Checking the bounds once before the loop makes at least two of the six loops below at least 1.3 times faster, and makes no benchmark of the suite slower beyond its spread. Otherwise the code is dropped.
- The six loops, named before anything was measured: `matrix`, the only benchmark of `benchmarks/cpu` with a `for` over a range that indexes a list, and five written for this experiment, in [the folder](22-bounds-once):
  - `dot`, the sum of `xs[i] * ys[i]`;
  - `scale_add`, `ys[i] = ys[i] + 3 * xs[i]`;
  - `columns`, the particles of `struct_list` as four lists of numbers, the loop that gave Experiment 11 its question;
  - `largest`, the greatest item and its place;
  - `rows`, the same particles as a list of structs, read and written as `ps[i].x`.
- `matrix` runs at the suite's sustained size, 150. The others run over 2,000 items, with as many rounds as make the old binary take between 0.3 and 1 second, so that the 5 ms of start-up do not matter. The ratio is of whole processes, medians of at least 7 interleaved runs.
- Two slices, measured apart: dropping the check, and then also taking the address from the loop's own integer counter instead of converting the `f64` back.
- `xs[i + 1]`, `xs[i - 1]` and `while i < len(xs)` are looked at only if the simple case passes.

Written after the two slices above passed and before the next two were measured:

- `xs[i + c]` and `xs[i - c]`, with `c` a whole number written out, are kept if `smooth`, `ys[i] = (xs[i - 1] + xs[i] + xs[i + 1]) / 3`, is at least 1.3 times faster than with the first two slices alone.
- `while i < n` with `i = i + step` as its last statement is kept if `scale_add` written with `while`, or `sieve` at the suite's sustained size of 3,000,000, is at least 1.3 times faster, and neither is slower.
