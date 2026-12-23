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

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| commit | c35c700 for the runs that decided, 7daa7d9 for the last comparison |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| build | `cargo build --release` |
| command | `python3 experiments/22-bounds-once/measure.py RUNS old,new program:arguments ...` |

`measure.py` takes any number of binaries, runs each program once with each before counting, then runs them one after another, round by round, and prints the median and range of the whole process, the ratio to the first binary, and whether every run printed the same. The tables come from

```text
measure.py 7 old,one,two dot:400000,2000 scale_add:400000,2000 largest:400000,2000 \
    columns:100000,2000 rows:100000,2000 matrix:150 matrix:600
measure.py 9 two,all smooth:400000,2000 scale_add_while:400000,2000 sieve:3000000
```

Other work was running on the machine, but nothing heavy during a measurement.

## What was built

A loop whose checks can be done early becomes two loops. In terms of the source, `for i in range(a, b) { ys[i] = xs[i + 1] }` turns into

```text
if a >= 0 && b <= len(ys) && a >= -1 && b <= len(xs) - 1 {
    the loop without checks
} else {
    the loop as it was
}
```

- **The analysis is a by-product of lowering.** `src/kernel.rs` lowers the body as before and notes each access at the loop's variable, or at the variable plus or minus a constant, to a list from outside the loop. If the notes allow it, it lowers the body a second time with those accesses marked. There is no pass over the finished kernel.
- **What rules a list or a loop out**: another loop in the body, a `push` onto the list, an assignment to the variable of the `for`. A list that is reassigned or shared under two names never reached native code, and still does not.
- **A failed check changes nothing.** The second loop is the old one, so side effects, the message, its line and the values left in the variables come out as they did. Odd bounds need no case of their own: a range with a fractional, infinite or `NaN` bound is refused before the check, a negative start fails it, and so does `NaN` in a `while`.
- **The address comes from the counter.** A range already counts in a 64-bit integer. In the loop without checks that integer is the index, and the `f64` is no longer converted back. This is the second slice.
- **`while`** needs more: `i < limit` or `i <= limit` as the condition or one side of its `&&`, `i = i + step` as the last statement and the only assignment to `i`, and a limit and a step that do not change. Whether `i` and `step` are whole and not negative is asked once, before the loop.
- **The offset is taken from the length, not added to the limit.** The limit of a `while` may be fractional. `2.0000000000000004 + 1` is rounded to `3`, which would pass for a list of 3, and the loop would then read a fourth item. `len(xs) - 1` is exact.

Two obstacles from Experiment 11 went away with it. A loop that reads a field of a struct held in a variable now compiles as one that reads a record does: three million turns of `total = total + p.x * i + p.y` take 10.5 ms (10.0–17.0) and took 91.1 (86.5–137.8). The other, a function's own `let i` that kept an unrelated loop over `i` on the bytecode, was fixed on `main` in the meantime (9cb6da6), and only tests are added here.

## Results

The six loops, whole processes, 7 runs. "Check dropped" is the first slice and "and the counter" both.

| Loop | Before | Check dropped | and the counter | |
|---|---|---|---|---|
| `scale_add` | 608.4 ms (604–613) | 349.9 ms (349–350) | 255.1 ms (254–255) | **2.39×** |
| `columns` | 506.9 ms (461–556) | 271.7 ms (268–277) | 200.0 ms (199–201) | **2.54×** |
| `rows` | 477.5 ms (439–529) | 222.6 ms (218–225) | 198.7 ms (198–200) | **2.40×** |
| `largest` | 576.8 ms (576–579) | 394.2 ms (393–395) | 393.6 ms (393–396) | **1.47×** |
| `dot` | 565.4 ms (564–566) | 519.1 ms (518–522) | 514.0 ms (513–516) | 1.10× |
| `matrix`, 150 | 8.85 ms (8.6–9.2) | 8.17 ms (7.9–8.4) | 8.25 ms (7.9–8.4) | 1.07× |
| `matrix`, 600 | 262.9 ms (262–265) | 243.2 ms (242–246) | 242.1 ms (241–243) | 1.09× |

Four of six pass 1.3×, where two were asked for. `matrix` is the only one of them that is in the suite, and it does not pass: a suite-only reading of the threshold would have failed.

- `matrix` reads `a[i][k] * b[k][j]` in its inner loop over `k`. The row of `b` is proven, but its column `j` belongs to the loop outside, and each row has a length of its own, so that check stays, and so does the one on `a[i]`.
- `dot` retires 21.7 billion instructions before and 6.5 after, and still takes 2.24 billion cycles where it took 2.45. That is 2.8 cycles for each item, which fits one addition waiting for the one before it. The checks ran beside that chain almost for free. In `scale_add`, where no item waits for another, instructions fall from 26.5 to 8.9 billion and cycles from 2.78 to 1.08. One run each, from `/usr/bin/time -l`.

So 1.5 to 2.5× is for loops whose items do not depend on each other. A sum gains a tenth.

### Neighbours and `while`

Against the first two slices alone, 9 runs:

| Loop | First two slices | With neighbours and `while` | |
|---|---|---|---|
| `smooth` | 872.3 ms (864–886) | 273.7 ms (266–278) | **3.19×** |
| `scale_add_while` | 748.3 ms (744–759) | 536.2 ms (532–540) | **1.40×** |
| `sieve` | 16.5 ms (16.3–17.0) | 26.0 ms (25.7–26.7) | 0.63× |

By the rule written above this fails: `sieve` is slower. The loop it runs, `while m <= limit` with `m = m + n`, had lost its check and yet took longer. The test for a whole number, `step % 1 == 0`, was the cause. `%` can call a helper, and a call before a loop made Cranelift keep the loop's values in memory instead of registers. The test is now a comparison of the number with itself truncated, which needs no call. The slow path of `%` has since been given a calling convention that leaves the registers alone (a65bc39), for the same reason. The rule and the programs were not changed, and all three binaries were run again, 9 runs:

| Loop | First two slices | With `%` | Without | |
|---|---|---|---|---|
| `sieve` | 17.6 ms (16.9–21.9) | 27.5 ms (27.3–29.1) | 17.2 ms (16.9–17.8) | 1.02× |
| `scale_add_while`, half the rounds | 383.1 ms (380–388) | 284.2 ms (283–285) | 283.8 ms (283–285) | **1.35×** |

Both are kept. `sieve` gains nothing that can be told from the spread: its inner loop writes one bool every `n` places. A `while` gains less than a `for`, because its variable is a number the program counts itself, and has to be converted for each address.

### On the newest `main`

While this was written, `main` gained a cheaper `%`, conditions that branch directly and a cheaper call into native code ([20](20-superoptimizer.md), [21](21-llvm-ceiling.md) and [26](26-native-door.md)). So the finished branch was measured again, against `main` at 7daa7d9. The named loops, 7 runs:

| Loop | `main` | This branch | |
|---|---|---|---|
| `scale_add` | 633.5 ms (620–663) | 257.0 ms (255–263) | **2.46×** |
| `columns` | 495.0 ms (459–559) | 201.6 ms (199–203) | **2.46×** |
| `rows` | 440.4 ms (409–446) | 198.9 ms (197–200) | **2.21×** |
| `largest` | 584.8 ms (581–651) | 399.5 ms (395–403) | **1.46×** |
| `dot` | 570.4 ms (568–682) | 518.5 ms (517–524) | 1.10× |
| `matrix`, 150 | 9.18 ms (8.9–9.3) | 8.47 ms (8.2–8.6) | 1.08× |
| `smooth` | 1,389.7 ms (1,356–1,510) | 316.0 ms (307–330) | **4.40×** |
| `scale_add_while` | 784.8 ms (758–831) | 576.7 ms (570–757) | **1.36×** |
| `sieve` | 17.94 ms (17.9–18.4) | 17.59 ms (17.2–17.7) | 1.02× |

`smooth` gains more here than above because this is against no single check at all.

The suite at its sustained sizes, 11 runs. Something else ran during five of the rows, `matrix` spread from 10 to 40 ms, so those five, marked with a star, were run again with 21 runs and that is what the table has. The first time they gave 0.96 to 1.19×.

| Program | `main` | This branch | |
|---|---|---|---|
| `matrix`* | 10.01 ms (9.7–11.2) | 9.25 ms (9.0–9.6) | 1.08× |
| `sieve` | 18.22 ms (17.9–18.6) | 17.73 ms (17.5–18.2) | 1.03× |
| `struct_list` | 7.03 ms (6.8–7.3) | 6.96 ms (6.6–7.2) | 1.01× |
| `lists` | 16.95 ms (14.6–19.7) | 17.03 ms (14.6–17.7) | 1.00× |
| `list_index`* | 9.49 ms (8.8–9.7) | 9.42 ms (8.9–9.6) | 1.01× |
| `parallel`, the lowest | 50.00 ms (49.0–54.9) | 50.57 ms (48.8–51.5) | 0.99× |
| the other 14, with `mandelbrot`*, `records`* and `calls`* | | | 0.99 to 1.01× |

At the sizes in the repository, where most of the time is start-up and compiling, 15 runs of the same 20 programs give ratios from 0.97 to 1.03, all with ranges that overlap. Compiling the body twice does not show.

## Checked against the bytecode

- Tests run 14 bodies over 14 ranges, some of which start below zero, end past the list, are empty, fractional, infinite or `NaN`, natively and on the bytecode, and compare the message, the line and what every list and variable holds afterwards. A second test does the same for `while`, with starts, limits and steps of the same kinds. Others look into the kernel and count which loops lost their checks. One calls functions in the loop that change the limit, the variable and the list. The first two can only be globals there, which the check before the loop is never used for, and a function that pushes keeps the loop on the bytecode.
- 14,500 generated programs ran on an old and a new binary. Each also ran a third time with an `if false { print("") }` in every loop and function, which keeps it on the bytecode, and message, line and state agreed. The programs nest up to three loops over lists of numbers, bools, lists and structs, with random bounds, `push`, `break`, `continue`, reassigned and shadowed variables, and lists passed twice to one function. About half end in an error. The generator is a script of about 150 lines and is not kept.
- In 8,500 of them the old binary was one that already had the struct change, and every output was the same to the letter. In the other 6,000 it was `main`, and 113 differed in one line, the note under an error with the values of the variables (`with j = 3`). All 113 read a struct held in a variable. An error raised by native code after a write has no such note, on `main` as well, and those loops are native code now. In the last 3,000 the programs also had functions that raise and lower the limit, move the counter, and write to and grow a list; about half called one.
- Six rules were broken one at a time, and the tests failed each time: a length one too long, the start not compared, a body that assigns the variable of its `for`, the offset added to the limit instead of taken from the length, a `while` that starts between two whole numbers, and the counter of an outer `for` used in a `while` that moves the same variable.

## Verdict

**Yes.** Four of the six loops named in advance are 1.47 to 2.54× faster, against 1.3× on two, and no program of the suite is slower beyond its spread. On the newest `main` the same four gain 1.46 to 2.46×. Over the first version, loops over neighbours gain 3.19× and counting `while` loops 1.35 to 1.40×. The suite itself hardly moves, `matrix` by 1.08×, because its other loops have no list, walk one with `for item in list`, which never had a check, or index it by a remainder.

`columns` now takes as long as `rows`, 200.0 against 198.7 ms. The factor of two that columns lost in Experiment 11 was the checks, as it said, and without them the layouts are still equal.

## What was not done

- **WebAssembly.** The browser build shares the lowering, but refuses any kernel with a list, so it has no check to drop.
- **Loops with a loop inside.** Only the innermost loop is doubled, or the code would double at every level. An index that belongs to an outer loop, such as `a[i]` in a loop over `k`, keeps its check.
- **The column of a list of lists.** `b[k][j]` checks `j` against each row.
- **Other shapes of `while`**: counting down, a limit that is an expression such as `len(xs) - 1`, the step anywhere but at the end, and `xs[i]` in the condition.
- **Indexes that are not the variable plus a constant**, such as `xs[i * 2]` or `xs[i + k]`.
- Instruction selection was not touched, and nothing is vectorized. Code size and compile time were not measured on their own.

## What would come next

- **An index from outside the loop**, `a[i]` and `b[k][j]` in the loop over `k`. The first is one check before the loop. The second needs the shortest row, which the boundary could work out when it builds the row table. Together they are what stands between `matrix` and a loop without checks.
- **Vector instructions.** With the checks and the conversions gone, the loop of `scale_add` is two loads, an addition, a multiplication and a store. That is the shape a compiler that vectorizes needs, and the case in which columns could win.
