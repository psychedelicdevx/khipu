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

## The ceiling, measured

Apple M5, four performance and six efficiency cores, on mains power, with nothing else running. Each row is the median of 7 interleaved runs of whole processes, made with [ceiling.py](31-weave-copies/ceiling.py). The number is how much sooner the program ends with 2, 3 or 4 copies in each loop.

| Loop | 4 tasks | 40 tasks, all ten cores busy | Wall time with 40 tasks, 1 copy → 4 | Energy with 40 tasks, 1 copy → 4 |
|---|---|---|---|---|
| `many` | 1.82 / 2.45 / 2.96 | 1.94 / 2.75 / 3.11 | 409.8 ms (401.2–435.5) → 131.8 (126.3–140.3) | 6,688 → 2,513 mJ |
| `orbit` | 1.79 / 2.35 / 2.59 | 1.89 / 2.66 / 3.19 | 402.3 (393.3–421.2) → 125.9 (121.1–128.8) | 6,766 → 2,760 |
| `collatz` | 1.48 / 1.72 / 1.87 | 1.52 / 1.75 / 1.93 | 283.3 (281.0–299.9) → 146.8 (145.5–150.7) | 5,580 → 3,176 |
| `dice` | 1.52 / 1.74 / 1.89 | 1.54 / 1.79 / 1.83 | 511.9 (498.2–537.7) → 279.3 (274.2–290.0) | 8,385 → 5,285 |
| a harmonic sum | 1.49 / 1.68 / 1.70 | 1.58 / 1.80 / 1.79 | 183.2 (173.1–197.8) → 102.4 (100.6–103.4) | 3,376 → 2,291 |
| `full` | 1.10 / 1.11 / 1.03 | 1.08 / 1.09 / 0.98 | 256.4 (244.3–261.4) → 262.0 (256.4–271.1) | 4,963 → 5,171 |

The efficiency cores gain as much as the others. Four copies are better than two for the loops with the longest chains and worse for `full`. Here every copy in a loop has the same length, which real tasks do not promise. It is enough to build something.

## What was built

A task that comes to a loop worth weaving gives its worker back at the head of the loop. The worker takes one to three more tasks of the same function from the queue, lets them run to the same loop, and runs all of them in one kernel. [The chapter on the scheduler](../internals/scheduler.md#loops-woven-together) describes the worker's side and [the chapter on native code](../internals/jit.md#woven-loops) the kernel.

What Experiment 29 listed as hard came out like this:

- **Two of everything in the context.** Avoided. Only a plain `while` over numbers and bools is woven, with no lists, calls, inner loops, `break`, `continue` or `return`. Such a loop cannot fail and needs nothing from the context, so there is no error to assign to a task. No new `unsafe` was needed.
- **Leaving in the middle.** At the head of a `while`, the variables are all the state it has. When one copy ends, the kernel writes everyone's variables back and the others go on from there.
- **A loop that never ends.** The kernel returns after 100,000 turns at the latest. This also changes something for the better: a task in an endless loop used to keep its worker for good, and a loop that can be woven no longer does.
- **Deadlock counting, record and replay.** No code of a task runs while the kernel does, so nothing is sent, received or written to the recording. A waiting task counts as running.
- **Which loops.** The compiler adds up how long a turn waits for the turn before and how many instructions it has, and weaves four copies, two or none.

### Attempts that lost

The first version met the first threshold and failed the second.

Medians of 7 or 9 interleaved runs. A dash was not measured.

| Version | `collatz`, long | `collatz` with 50,000,000 turns | `uneven` | One task alone |
|---|---|---|---|---|
| First | 0.90× | 0.90× | 1.64× | `collatz` 0.97×, `orbit` 0.98× |
| A task that outlived a partner gets no other while the queue is short | – | 0.95× | 1.51× | – |
| And after four rounds alone, with nobody waiting, a task runs the ordinary kernel | 0.95× | 0.95× | – | 0.99×, 1.01× |
| And a loop for two copies does not weave again after a partner has ended | 0.97× | 1.00× | 1.44× | – |

`collatz` lost because its longest task decides when the program ends, and that task shared its core with short ones. `uneven.kp` has 40 tasks of `many` with lengths between nothing and all of it; the rules that repaired `collatz` cost it some of its gain. These rules were found with the same programs they are measured with below.

## Results

Medians of 11 interleaved runs of whole processes with their ranges, made with [measure.py](31-weave-copies/measure.py). The machine did nothing else.

| Program | Before | After | Gain | Processor time | Energy |
|---|---|---|---|---|---|
| `many` | 170.3 ms (168.1–175.9) | 87.4 (84.5–90.3) | **1.95×** | 2.54× | 1.52× |
| `orbit` | 56.9 (52.6–58.6) | 31.4 (29.9–31.9) | **1.81×** | 2.15× | 1.41× |
| `dice` | 430.0 (426.2–440.1) | 291.8 (267.0–303.7) | 1.47× | 1.74× | 1.26× |
| `small` | 258.5 (229.1–291.4) | 272.3 (260.8–286.1) | 0.95× | 1.04× | 0.93× |
| `parallel` in the suite | 51.3 (50.0–57.0) | 50.8 (50.0–56.1) | 1.01× | 1.01× | 0.88× |
| `collatz` | 34.1 (30.8–37.5) | 36.4 (33.3–41.5) | 0.94× | 1.05× | 1.01× |
| `full` | 103.2 (99.4–111.2) | 101.9 (100.5–105.8) | 1.01× | 1.00× | 1.01× |
| `talk` | 270.2 (255.1–284.5) | 266.0 (247.4–290.6) | 1.02× | 1.01× | 0.94× |

The number of tasks decides, with `many`'s loop:

| Tasks | Before | After | Gain |
|---|---|---|---|
| 8 | 49.4 ms (48.1–51.4) | 50.2 (48.3–51.1) | 0.98× |
| 11 | 80.1 (76.2–81.8) | 52.4 (51.3–53.2) | 1.53× |
| 13 | 82.0 (80.7–82.4) | 52.6 (51.3–60.6) | 1.56× |
| 20 | 90.9 (90.1–95.0) | 52.6 (51.6–57.1) | 1.73× |
| 40 | 170.3 (168.1–175.9) | 87.4 (84.5–90.3) | 1.95× |
| 80 | 328.2 (324.1–334.5) | 130.8 (129.5–132.4) | 2.51× |

`small` was expected to gain 1.4× and does not gain. A loop of 1,000 turns is over before the program has spawned enough tasks for others to wait. With 4,000 turns the same program gains 1.70× (396.1 ms → 232.4), with one turn it is 1.00×, both medians of 7 runs.

The suite at its sustained sizes, 11 interleaved runs of each of its 20 programs: every median lies within the range before the change, `parallel` at its upper edge (49.7 ms, 48.1–50.1, before and 50.1, 49.1–51.0, after). The gains are between 0.98× and 1.01×.

### The same result

- **Test suite.** All tests pass, but one had to be changed. It allowed a loop one compilation on each worker. A woven loop has up to four kernels, the ordinary one and those for one, two and four copies, so the test now allows one compilation of each.
- **Generated programs.** [generated.py](31-weave-copies/generated.py) writes programs with 11 to 60 tasks of different lengths, endless tasks beside others, errors in one task or in two at once, NaN, infinities and −0.0. Each program is compared with the build before the change and with its own loops kept on the bytecode. Of 1,600 programs none differs. 635 of them wove, 30 with four copies, and in 533 a copy ended while others went on.
- **Record and replay.** 60 of these programs were recorded and replayed with the new build, recorded with the old and replayed with the new, and the other way round. All 180 replays are the same as their recordings.

The first 2,000 generated programs were worth nothing for this. They were all equal, but a count showed that none had woven: each had its loop inside a `for`, and Khipu compiles the two as one kernel. The numbers above are from after the repair.

When two tasks fail at once, which of them is reported first is left to chance, with and without weaving. The comparison therefore asks that each report is the one the task gives when it fails alone.

## Verdict

**Yes, by the thresholds.** `many` ends 1.95× sooner and `orbit` 1.81× with all ten workers busy, no program is slower beyond its spread, and no output or error differs.

**`parallel` in the suite gains nothing**, 1.01×. It has 8 tasks for 10 workers, so nobody waits, and no number in the README changes. The gain begins with the eleventh task.

What it is limited to:

- Two of the four programs that were meant to gain missed 1.5×: `dice` with 1.47×, and `small`, which gains nothing.
- Only a plain `while` over at most 8 numbers and bools. A `for`, a call, a list, a `break` or a loop inside another compiled loop is not woven. That leaves out most loops people write.
- The wall time gains less than the ceiling of 3.11× for `many` with 40 tasks, since the queue is short at the end. With 80 tasks it is 2.51×.
- The latencies and the limits that choose the number of copies were set on one Apple M5, and the rules for the queue were found with the programs they are measured with.
- A short loop in a few tasks costs a little more processor time for the extra kernels: 40 tasks of 10 turns take 57.6 ms (50.1–59.8) instead of 52.7 (41.6–54.7), and the same wall time within the spread.

It adds 582 lines to `src/` and removes 77, most of them in the kernel compiler and the scheduler, and adds no `unsafe`. The next step that would reach more programs is `for`, whose counter would have to become a variable that can be written back.
