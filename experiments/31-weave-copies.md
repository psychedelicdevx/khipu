# Experiment 31 — copies of one function woven together

## Context

[Experiment 29](29-two-programs-one-stream.md) wove two loops into one stream of instructions, so that one uses the units of the core that the other leaves idle. Two unrelated loops gained 1.27× to 1.43×, under the 1.6× that was asked. Two copies of one loop gained more, and the loop of `parallel`, `total = (total + i * seed) % 1000003`, gained 1.95× on one core. Copies of one function are what `spawn` in a loop makes, and they need one woven kernel for each loop instead of one for each pair.

A worker of the pool runs one task at a time. When every worker is busy and tasks wait in the queue, a worker could take two of them and run both loops in one kernel. This experiment asks whether the whole program then ends clearly sooner.

## Hypothesis

Written and committed before the first measurement.

When more equal tasks are spawned than there are workers, and each spends its time in one loop that waits on a chain of results, weaving two or more of them on each worker finishes the program at least 1.5× sooner, and nobody can tell from the output.

### The programs

All tasks of a program run one function. "Long" is 40 tasks of 5,000,000 turns, four for each of the ten workers.

| Program | Loop | Expected with two copies |
|---|---|---|
| `many.kp` | `parallel`'s, long | 1.7× |
| `small.kp` | the same loop, 100,000 tasks of 1,000 turns, from [Experiment 24](24-spawn-what-it-reaches.md) | 1.4×, since a third of its time is `spawn` |
| `dice.kp` | a random number generator and a count of the hits in a circle, long | 1.6× |
| `orbit.kp` | `x = r * x * (1 - x)`, long | 1.9× |

And those where it should not help:

| Program | Why not | Expected |
|---|---|---|
| `parallel` as the suite runs it | 8 tasks for 10 workers, so no task waits for a worker | 1.0× |
| `collatz.kp`, long | the length of a task is not known, and one is many times as long as the next | 1.0× to 1.3× |
| `full.kp`, long | several calculations in each turn that do not wait for each other already fill the core | 1.0× to 1.2× |
| `talk.kp`, 40 tasks | each turn sends on a channel, so the loop is never a kernel | 1.0× |

### The thresholds

1. **Gain.** `many.kp` and at least one of `small.kp`, `dice.kp` and `orbit.kp` take at least 1.5× less wall time as whole processes, with all ten workers busy. Medians of at least 7 interleaved runs.
2. **No loss.** No program of the suite, and none of the four that should not gain, is slower by more than its spread.
3. **Same result.** Every output and every error, with its message, its line and the task it names, is the same as without weaving, in the test suite and in generated programs.

A yes needs all three. `parallel` in the suite is the program this is named after, and it has fewer tasks than workers. It is in the second line and not in the first, and the verdict has to say so whatever the first line gives.

### The ceiling

Before anything is built, the woven loops are written by hand in Khipu, with 2, 3 and 4 copies in the body of one loop. A worker compiles such a loop as one kernel, so this is what a weaver inside the compiler could reach, with the real scheduler around it. Two settings:

- 4 tasks, which leaves six cores free, for the performance cores alone.
- 40 tasks, which keeps all ten cores busy. The six efficiency cores are narrower and may gain less.

**If neither `many.kp`'s loop nor any other reaches 1.5× with ten busy cores, nothing is built.** If only some do, what is built must keep the others apart.
