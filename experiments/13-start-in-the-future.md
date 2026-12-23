# Experiment 13 — start every core in the future

## Context

From Experimental phase 4 of ROADMAP.md:

> Start every core in the future: a sequential loop runs on all cores at once, each core starting at an iteration the runtime has not reached yet, with its starting variables predicted from the first iterations (counters are linear, sums are linear, most induction variables are a line). When the real execution arrives at that iteration, the prediction is checked; if it was right the whole chunk is already done, if it was wrong the chunk is thrown away.

The roadmap asks for an offline measurement before anything is built: log the loop variables at every iteration of the benchmark loops and see how many iterations ahead a linear predictor is still right. It expects `loop` and `sieve` to be predictable forever and `mandelbrot` for zero iterations.

## Hypothesis and threshold

Written before any measurement.

**A thesis only if over half of the loop time in the suite sits in predictable loops.** The suite is the seven programs in `benchmarks/cpu`; the other benchmarks are looked at as a second set and do not decide.

- **State.** The state of a loop is every variable its body reads or writes that is bound outside the body, the hidden counter of a `for`, the length of every list among them, and every user global and captured variable, taken each time control reaches the loop's header.
- **Right.** A prediction is right when the `f64` is equal, with no tolerance.
- **Predictors.** Last value `x[s]`; stride `x[s] + D·(x[s] − x[s−1])`; linear from the first two iterations `x[0] + (s+D)·(x[1] − x[0])`. Each variable gets the one of the three that does best on it with hindsight, which favours the idea. A state is right when all its variables are right at once.
- **Distances.** D = 1, 10, 100, 1,000, 10,000, 100,000, 1,000,000 iterations ahead, from every iteration of every entry of the loop that is long enough.
- **Memory.** A loop in which an iteration reads a list element or a field written by an earlier iteration of the same entry is unpredictable. Writes nothing later reads are independent. `push` writes at the list's length, so it is independent when the length is predicted; the stricter reading, where every loop that pushes is unpredictable, is reported beside it.
- **Predictable loop.** Right for at least 99% of the predictions at every one of D = 1, 10, 100 and 1,000 that the loop is long enough to reach.
- **Time.** Samples of a running program, given to the innermost loop around the line they fall on. A sample counts as predictable when any loop around it is predictable, since one level of a nest is enough to spread it. Functions called from a loop belong to that loop.

A predictor that is not a line, such as second differences, is measured too, but it is not what the roadmap item says and does not decide.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| branch | `experiment-13` from `main` (0376066) |
| cpu | Apple M5, 10 cores, shared with other experiments under a lock |
| os | macOS 27.2 |
| runs | one trace per program at its `cold` size, one sampled run at its `sustained` size, seven native runs interleaved |

## What was built

Nothing that stays. A tracer (`src/trace.rs`, about 440 lines, with a hook before each bytecode instruction) was added in one commit of this branch, "The interpreter can log its instructions, its loops or its current line, for experiments 13 and 14 only", and taken out again in a later one. It keeps the native tier off and has three modes. Two serve this experiment:

- `KHIPU_TRACE=loops` writes, each time control reaches a loop's header, every variable of its state, and between headers every read and write of a list element or a field. The loops and their variables come from `LoopSource`, the same list the kernel compiler uses.
- `KHIPU_TRACE=time` keeps the current source line in one atomic, and a second thread reads it every 50 microseconds or a little more.

[`predict.rs`](13-start-in-the-future/predict.rs) reads the log, tries the predictors at every distance, finds the reads of earlier iterations' writes, and joins the result with the samples. [`run.py`](13-start-in-the-future/run.py) runs all of it. With the tracer commit checked out:

```
cargo build --release
rustc --edition 2024 -O -o predict experiments/13-start-in-the-future/predict.rs
for step in trace time native report; do
  python3 experiments/13-start-in-the-future/run.py $step target/release/khipu ./predict <work folder>
done
```

Every traced run is checked to print what the untraced one prints. Two programs are rewritten before they run, with the same loops and the same answer. `parallel` calls `crunch(seed)` in place of spawning it, because the tracer follows one thread. `matrix` has the variables of `make` renamed, because the interpreter boxes `i` and `row` at the top level when a function uses the same names, and a loop around a boxed variable has no `LoopSource`.

Loops are given their time from the bytecode, because a kernel compiles a whole nest at once and the time of an inner loop cannot be read from outside it. So the pooled share is given three ways: weighted by bytecode time, by each program's native time (its median less the 4.7 ms of an empty program), and with every program equal. Predictions start at the third iteration of an entry, so that every predictor has the history it needs.

## Numbers

### The seven programs of the threshold

`fib` has no loop. The columns are the share of predictions right at each distance with the best of the three line predictors per variable. A dash means the loop is never that long. Samples are inclusive: a nest is counted at each level.

| program | loop | samples | D=1 | 10 | 100 | 1,000 | 100,000 | 1,000,000 | what breaks it | predictable |
|---|---|---|---|---|---|---|---|---|---|---|
| fib_iterative | outer `while` | 6,585 | 0 | 0 | 0 | 0 | – | – | `total`, a sum modulo a prime | no |
| | `while` in `fib` | 5,468 | 0 | 0 | – | – | – | – | `a` and `b`, Fibonacci numbers | no |
| loop | `while` | 4,725 | 0 | 0 | 0 | 0 | 0 | 0 | `total`, a sum of the counter | no |
| nested_loops | outer `for` | 2,293 | 0 | 0 | 0 | – | – | – | `total` | no |
| | inner `for` | 2,292 | 14 | 14 | 14 | – | – | – | `total` | no |
| sieve | `push` the flags | 948 | 100 | 100 | 100 | 100 | – | – | | yes |
| | `while p * p <= N` | 1,819 | 100 | 100 | 100 | – | – | – | 250 of 315 iterations read a flag an earlier one wrote | no |
| | `while m <= N` | 1,819 | 100 | 100 | 100 | 100 | – | – | | yes |
| | count the flags | 491 | 0 | 0 | 0 | 0 | – | – | `count` | no |
| matrix | both loops of `make` | 36 | 100 | 100 | – | – | – | – | | yes |
| | `for i` | 1,449 | 0 | 0 | – | – | – | – | `total` | no |
| | `for j` | 1,449 | 0 | 0 | – | – | – | – | `total` | no |
| | `for k` | 1,445 | 2 | 3 | – | – | – | – | `sum` | no |
| mandelbrot | `for py` | 1,182 | 0 | 0 | – | – | – | – | `inside` | no |
| | `for px` | 1,182 | 95 | 61 | – | – | – | – | `inside` | no |
| | `while i < 50` | 1,127 | 3 | 3 | – | – | – | – | `x` and `y` | no |

Share of the loop time that sits in a predictable loop:

| weight | a line | a line, no loop that pushes | second differences | a line, sums set aside |
|---|---|---|---|---|
| bytecode time | **14.3%** | 9.3% | 38.4% | 100% |
| native time | **19.3%** | 12.6% | 56.4% | 100% |
| programs equal | **14.6%** | 9.3% | 31.2% | 100% |

The counters are right at every distance the loops reach. The sums are not: the roadmap has "sums are linear", and a sum is a line only when it adds the same number every time. `total = total + i` is 0, 0, 1, 3, 6, a parabola, and a line through any two of its points misses every later one. So `loop`, which the roadmap expected to be predictable forever, is predictable for zero iterations. `sieve` is what the roadmap said, except for its last loop, and `mandelbrot` is too: the escape loop is right 3% of the time, for orbits that have settled.

### The whole suite

Not part of the threshold: the same count with the eleven other programs that have a loop.

| weight | a line | second differences | a line, sums set aside |
|---|---|---|---|
| bytecode time | 26.9% | 75.9% | 96.8% |
| native time | 12.9% | 86.3% | 98.4% |
| programs equal | 36.7% | 66.0% | 94.4% |

`parallel`, run one seed after another, is most of the native loop time here (247 ms of 383). A line is enough for `closures`, `globals`, `record_access`, `struct_access`, `struct_list` and the first loop of `lists`. In the first four, what the loop adds up is a constant. `strings` just misses, right 98.5% of the time at 1,000 iterations, because the length of a number changes at every power of ten; counting it as predictable gives 28, 18 and 42%, still under half.

The second-differences column of this table is too kind. It credits `parallel` for its loop over eight seeds, where a handful of predictions one iteration ahead happen to be right; the loop inside, which is where the time is, is right for 0.05% of predictions at 1,000. Without that credit the column falls to 44, 21 and 60%.

### Other predictors

Second differences, which get a parabola exactly right, were measured beside the line and named as not deciding before the run. They take `loop` from never to always, and with native time as the weight the seven programs then come to 56.4%, over half. That is one program: `loop` is 37% of the native loop time of the seven, and it is there to be the simplest loop possible. By bytecode time or with programs equal the share stays under 40%.

The last column sets aside every variable that is only added to (`total`, `sum`, `inside`, `acc`, `count`), as a compiler does when it gives each core its own sum and adds them at the end. All the loop time of the seven programs is then predictable, and what is left to predict in the loops that count is the counter alone. That is not this idea. It is the ordinary recognition of a reduction, decided from the source with nothing predicted, checked or thrown away. The sums here are whole numbers under 2^53, so adding them in another order gives the same answer; with fractions it would not. In `fib_iterative` and `parallel` the sum is taken modulo a constant at every step, and each core's part would need the same.

## Verdict

**No.** 14.3% of the loop time in `benchmarks/cpu` sits in loops a linear predictor gets right, 19.3% by native time, against the 50% the item asked for. No weighting and neither set of programs reaches half with a line.

The loops it does get right carry nothing but counters, list lengths and constant increments. Every one of those can be read from the source, so a compiler could split the same loops without guessing. The loops that would need the guess, where the next state depends on the last one in a way the source does not simplify, are `fib`'s pair, the modular sum and the escape loop, and the predictor is right there for 0 to 3% of iterations.

## What this does not show

- Nothing was run on several cores. A predictable loop might still not pay: the list writes of a chunk have to be held back until it is confirmed, and the native loops of the seven programs last 2 to 19 ms in all.
- "Predictable" is counted for state, not for the end of the loop. A core started past the last iteration is wasted work, not a wrong answer, and is not counted.
- The benchmarks are small and built around sums. A program whose loops walk and update separate things, like `struct_list`, would score higher.
- One sampled run per program gives the shares inside it, with about 500 to 6,600 samples in each loop that takes time. The distance from 19% to 50% is far outside what that can move.

## What would come next

Not this. The measurement points at reductions: a kernel whose only carried variables are counters and whole-number sums can be split across cores with no prediction, and that covers `loop`, `nested_loops`, `matrix`, `mandelbrot` and all but one level of `sieve`. It needs a proof that the sums stay whole and under 2^53, or a check at the end that they did, since the answer must be the bytecode's to the last bit.
