# Experiment 25 — the library is compiled once

## Context

Experiment 16 asked for a program that starts from a snapshot and said no, but it found where the time goes. Of the 1.7 ms between the first line of `main` and the first line of the user's program, about 90% parses, checks and compiles `src/prelude.kp`, 1 263 lines that are the same at every start. Every worker thread does it once more before its first task, to get the methods of lists, strings and numbers (`TASK_METHODS` in `src/vm.rs`), so a program that spawns one task takes 5.6 ms where an empty one takes 3.4.

The question: can that work be done once, or not at all, without a program being able to tell?

## Hypothesis and threshold

Written before the first line of code and the first measurement.

1. **Inside.** The time from the first line of `main` to the first instruction of the user's program falls at least 3×, for `benchmarks/startup/empty.kp`, which needs nothing of the library, and for `benchmarks/http/server.kp`, which needs a good part of it. Both must hold.
2. **Outside.** The whole run of `empty.kp`, from spawn to exit, falls by at least 1 ms.
3. **Workers.** What a worker thread prepares for its first task and not for the next one takes less than 0.2 ms, for a task that calls methods.
4. **Nothing else changes.** Error messages, `khipu api`, `khipu test src/prelude.kp`, the types the checker finds, `khipu web`, the playground, programs that shadow a library name, and recordings give what they gave before. No benchmark of the suite is slower by more than its spread.

If one of the first three fails, the answer is no, or a partial yes that says which. If the fourth fails, the change is not offered.

The cheapest step that reaches the threshold is taken, in this order: do less with the source as it is; do not check at run time what a test can check once; store a prepared form of the library. The last needs a build step and a guard against a stale file, so it is tried only if the first two are not enough.
