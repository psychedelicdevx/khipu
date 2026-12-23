# Experiment 24 — a task takes only what it reaches

## Context

Experiment 15 asked whether a GPU could run tasks faster than the thread pool and found that nine tenths of the thread pool's time was `spawn`. A task may read the globals of the module its function was written in, so `pack` in `src/task.rs` copies them, and it copies all of them: every function, struct and value of the program and of the standard library, whether the task names them or not. That was measured at about 29 µs a task and about 190 KB for each task that waits. A trial that left out what the task's code cannot reach took the same program from 2,859 to 314 ms. It was not meant to be merged, since it lost the globals of a function passed as an argument.

This experiment does it properly and measures what is left.

## Hypothesis and threshold, written before anything was measured

A task that gets only the globals it can reach is cheaper to start and to keep, and no program can tell.

- **Time.** `small.kp`: 100,000 tasks of `crunch` with 1,000 iterations, the program of Experiment 15, as a whole process. At least 5× faster than `main`.
- **Memory.** Peak memory for each waiting task, taken as the difference between a run with 4,000 tasks and a run with none. Twice: `parked.kp`, where every task has started and waits on a channel, and `queued.kp`, where every worker is busy and the tasks wait to start. Both at least 5× smaller.
- **Output.** Every program prints what it prints today, errors included: the test suite, the examples, and generated programs run by both binaries.

All of them are needed for a yes. A program whose output differs is a no whatever the numbers say.
