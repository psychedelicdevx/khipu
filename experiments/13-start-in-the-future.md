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
