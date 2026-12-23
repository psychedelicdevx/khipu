# Experiment 48 — a long loop gives way

## Context

Tasks share a few workers, one for each core. A task on the bytecode gives up its turn after 10,000 calls or backward jumps. A loop in native code does not: [experiment 4](4-kernels-inside-tasks.md) let the loops of a task compile and wrote down as its cost that such a loop holds its worker until it ends. [Experiment 39](39-cannot-be-killed.md) met the same loop from another side, since it had to save tasks in the middle of their work, and stopped `while` loops with a flag that they read each turn.

What this means for a server was measured first, on main at 6164290. [`server.kp`](48-loops-give-way/server.kp) answers long requests, a calculation of about a second, and small ones, and [`serve.py`](48-loops-give-way/serve.py) asks for as many long answers as there are workers and then for a small one every 10 ms. A server has two kinds of worker:

- **handlers**, two threads for each core, 20 here. A handler keeps its thread until it has answered.
- **the workers of the tasks**, one thread for each core, 10 here. A task from `spawn` runs on them, and so does the handler of every websocket.

So the calculation can run in the handler or in a task, and the small request can be answered by the handler itself, by a task started for it, or by a task that was already there and waits on a channel, as the task of a websocket does. The table has the median and the worst time of the small requests in ms, on main and on a build that never uses native code:

| Long ones | Small one answered by | Calculation | main, median | worst | bytecode, median | worst |
|---|---|---|---:|---:|---:|---:|
| 20 in handlers | the handler | `while` | 1,329 | 1,577 | 2,371 | 2,616 |
| | | `for` over a range | 1,270 | 1,511 | 2,390 | 2,632 |
| | | `for` over a list | 1,124 | 1,373 | 1,814 | 2,060 |
| | | recursion | 1,486 | 1,734 | 1,551 | 1,798 |
| 10 in tasks | the handler | all four | 0.4–3.6 | 13 | 0.5–3.1 | 14 |
| 10 in tasks | a new task | `while` | 478 | 732 | 994 | 1,240 |
| | | `for` over a range | 467 | 709 | 902 | 1,148 |
| | | `for` over a list | 448 | 695 | 766 | 1,026 |
| | | recursion | 638 | 856 | 553 | 802 |
| 10 in tasks | a waiting task | `while` | 416 | 673 | 1.9 | 11 |
| | | `for` over a range | 429 | 690 | 2.1 | 13 |
| | | `for` over a list | 481 | 709 | 3.1 | 15 |
| | | recursion | 570 | 816 | 1.0 | 10 |

The long requests took 0.8 to 1.4 s in a task and 1.7 to 2.9 s in a handler, where 20 of them share 10 cores. A small request that waits, waits until one of them ends. Three things follow:

1. **A waiting task is held up by native code alone.** This is the case of the title. A task never moves to another worker, so a loop holds the tasks that live beside it even while other workers are idle. With a single long task the 40 waiting ones of the test hid this, since the next question, 10 ms later, woke another of them; the task of a websocket has nobody to take its place.
2. **A new task is held up on the bytecode too.** A worker takes a new task only when none of its own can run, and a task that has given way can run again at once.
3. **A request is held up when every handler calculates**, in native code or not. Handlers do not take turns, the system shares the cores between their threads. There are only too few of them.

"Recursion" is `fib` called from a loop. `fib` called by a task directly stays on the bytecode, since a task enters native code only through a loop.

## Hypothesis and threshold

Written before any change was measured.

**In tasks.** With one long calculation for each worker, for each of the four shapes, the worst small request waits at most 20 ms, whether a new task or a waiting one answers it. The recursion is the one called from a native loop, and one more shape is added, a loop whose single turn takes longer than the 20 ms.

**In handlers.** With one long calculation for each handler, the worst small request waits at most 20 ms too.

**For both:**

- No benchmark of the suite and none of the seven loops of [experiment 22](22-bounds-once.md) gets slower by more than 2%, and neither do those seven and `fib` when they run inside a task, where the code is another one. Medians of interleaved runs; what seems slower is measured again.
- Every program gives the same output. At least 2,000 generated programs that mix loops, tasks, channels, writes to lists and globals and errors in the middle, with the wish to stop arriving at random moments, against main and against the bytecode.
- A run recorded with `khipu --record` in which loops gave way replays exactly.

The two are judged apart: one may be kept without the other.

**What is tried, in this order:** a flag that a loop reads once each turn and that is set only when something waits; leaving through the exit a loop's kernel already has, with its variables written back; for calls, the depth that every call already compares with a limit, by setting the limit to 0. No signals, and no stacks that are switched or moved.

**Expected.** One load and one branch that is never taken cost nothing measurable in a loop. A loop inside a loop, and a function called from a loop, cannot leave through the exit, because the state of the outer one is in registers and on the stack. Whether they can give way without another stack is the open question.
