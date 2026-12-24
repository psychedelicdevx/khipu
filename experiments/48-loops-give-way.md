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

## Verdict

**In tasks: yes.** With a long calculation on every worker, none of 4,026 small requests that a task answers waited longer than 20 ms. The medians are 0.3 to 4.2 ms and the longest wait 16.8 ms, where `main` has medians of 0.4 to 1.0 s in ten of the twelve cases. It costs nothing measurable, no output changes, and recorded runs replay.

**In handlers: no, and nothing was built for it.** With a long calculation in every handler a small request still waits for one of them to end. Native code is not the reason, and a loop that gives way cannot change it. What would is written down [below](#the-handlers-of-a-server).

A new task gets in early only if it runs another function than the long ones.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23, 22:00 to 2026-12-24, 10:00 |
| base | `main` at 6164290 for the table above and the first version, at 3b97169 for the second, at 43a9b35 for the rules in "Taking tasks early", at 58f4e66 and 5db661c for the rest; the outputs were compared once more at 96758c2 |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| build | `cargo build --release` |

```
E=experiments/48-loops-give-way
python3 $E/serve.py main,new while:100000000 range:100000000 list:100 turns:50000000 calls:38 --handlers 0 --rounds 5
python3 experiments/22-bounds-once/measure.py 11 main,main2,new $E/inside.kp:dot,200000,2000 ...
python3 experiments/22-bounds-once/measure.py 21 main,main2,new $E/crowd.kp:spawns,20000,10000 ...
python3 $E/generate.py programs 0 2400
python3 $E/compare.py programs 0 2400 main bytecode new nervous --replay nervous
```

The number after a kind is its size, chosen so that one calculation takes about 0.8 s. `main2` is a copy of `main`, `bytecode` is main with `entry` and `loop_entry` in `src/native.rs` answering that nothing compiles, and `nervous` is the new build with a clock that asks loops to give way at random moments, up to 10,000 times a second, whether or not something waits.

## What was built

**Asking.** Each worker has a `Wish`, two words that its native code reads. Somebody presses it when something waits for the worker and the worker runs native code. The first press asks the loop to leave, a second one asks for a pause. Who spawns a task or sends a value presses twice at once, at most once a millisecond, and a thread that sleeps for a millisecond at a time presses for whatever is left. That thread sleeps for good while no worker runs native code.

**Leaving** is the simple case. The loop ends after its turn through the exit it has, its variables are written back, and the task gives up its turn. When its next turn comes it enters the loop again. A `while` has no other state than its variables. A `for` also has a position and an end, which are kept beside the task, so that the range or the list is not worked out a second time.

**Pausing** is for what cannot leave: a loop inside a loop, and a function called from a loop, here `fib`. Their state is in registers and on the stack. They call a function that runs each waiting task for one turn, on top of the paused calculation and on the same stack, and then return. This answers the open question: no second stack is needed, but what runs on top must end before the calculation below goes on. So on top of a paused calculation only those loops may run as native code that can leave. For calls it is the depth limit that is set to 0, as planned, and every call already compares with it.

**Taking new tasks.** This was the second case of the first table, and it has nothing to do with native code. When a task gives way, its worker now looks for a new task that runs another function than the tasks it has, and takes it if fewer than four of its own can run. Why another function is told below.

**Woven loops.** [Experiment 31](31-weave-copies.md) landed while this one ran. It lets a worker run the same `while` loop of two or four waiting tasks as one kernel. Such a kernel runs between two tasks and stops after 100,000 turns anyway, so it needs no checks. What was missing is the same as above: before this change, more endless loops than workers kept every new task out for good.

The top level and the handlers of a server compile to the same code as before. Only code that a worker of the tasks compiles for itself has the checks.

## Small requests

Ten long calculations in tasks, one for each worker, and a small request every 10 ms, in ms. Ten rounds in two sittings for the new build, the median of each sitting and the worst of all; one round for `main`, which is the state after experiment 31.

| Small one answered by | Calculation | main, median | worst | now, median | worst |
|---|---|---:|---:|---:|---:|
| a new task | `while` | 414 | 648 | 1.1 | 10.4 |
|  | `for` over a range | 479 | 722 | 1.6 | 13.8 |
|  | `for` over a list | 437 | 678 | 0.4 | 11.6 |
|  | recursion | 437 | 672 | 0.3 | 16.8 |
|  | a loop inside a loop, 0.4 s for each outer turn | 1,030 | 1,273 | 0.3 | 12.9 |
|  | three tasks for each request, woven | 420 | 645 | 0.5–2.3 | 14.0 |
| a waiting task | `while` | 0.8 | 9 | 1.1–1.2 | 14.0 |
|  | `for` over a range | 405 | 646 | 1.6–4.2 | 16.5 |
|  | `for` over a list | 482 | 712 | 0.4 | 11.5 |
|  | recursion | 575 | 819 | 0.3 | 10.4 |
|  | a loop inside a loop, 0.4 s for each outer turn | 867 | 1,108 | 0.3 | 10.5 |
|  | three tasks for each request, woven | 0.9 | 9.8 | 1.0–1.4 | 11.0 |

**None of 4,026 small requests waited longer than 20 ms; the longest took 16.8.** What the handler answers itself took 10.6 ms at worst in the same runs, so more than half of what is left is the machine, whose ten cores are all busy.

A waiting task beside a plain `while` was fine on `main` already, because experiment 31 stops such loops every 100,000 turns.

## Runs that lost

**The first version** read the word every turn of every loop, through a pointer in the context, and only a clock of 5 ms pressed.

- Small requests waited up to 35 ms: two ticks of the clock for a calculation that has to pause, and what the clock itself was late.
- A loop with a small body paid for the word. Inside a task `smooth` ran at 0.75×, `largest` at 0.83×, `scale_add` at 0.87×, `rows` at 0.94× and `calls` at 0.97× of main. The expectation above, that one load and one branch cost nothing measurable, was wrong for loops whose turn takes less than a nanosecond.

What followed from it: a `for` whose body has no loop and no call runs in pieces of 4,096 turns and reads the word between two pieces, and the address of the word is a constant in the code. A `while` has no position to count by and still reads it each turn.

**The second version** had those and a clock of 1 ms, and passed everything but the 20 ms. In five rounds, 10 of 1,718 small requests answered by a task waited longer, the longest 22.5 ms, and one of an earlier round 30.7 ms. The clock was late: beside ten busy threads a sleep of 1 ms takes 1.5 ms as the median, but 8 to 11 ms in the worst of 2,000.

**A clock with a higher priority** was tried in a program of its own, with the class macOS gives to what a user waits for. The worst sleeps were 8 to 12 ms, no better. So whoever brings the work asks for the turn itself, and the clock is only for the rest.

### Taking tasks early

At first a worker whose task had given way took any new task, up to four at a time. A task never leaves the worker that started it, so four long ones can wait on one worker while others have nothing to do. The comparison with experiment 31's generated programs showed it by accident: a program that ends without waiting for its tasks warned that some still ran, which `main` never did.

Four other rules were measured on batches of tasks with unequal lengths, 9 interleaved runs each. The number is how much sooner than on `main` the program ends.

| Batch | any, up to 4 | any, up to 2 | up to 4, one in 10 ms | up to 4, one in 30 ms | another function | `main` again |
|---|---:|---:|---:|---:|---:|---:|
| 21 short tasks, one with another type | 0.62× | 0.61× | 0.99× | 0.99× | 0.99× | 1.02× |
| 40 tasks, up to 2,000,000 turns | 0.97× | 0.93× | 1.00× | 0.99× | 1.00× | 0.99× |
| 25 tasks, up to 20,000,000 turns | 0.92× | 0.94× | 0.98× | 0.99× | 0.98× | 0.98× |
| `collatz` of experiment 31 | 0.87× | 0.91× | 0.97× | 0.97× | 0.97× | 0.99× |
| `full` | 0.93× | 0.95× | 0.99× | 0.98× | 0.97× | 1.00× |
| `uneven` | 1.29× | 1.14× | 1.18× | 0.99× | 0.98× | 0.98× |
| `many` | 1.53× | 1.00× | 1.20× | 1.06× | 1.00× | 1.01× |
| `dice` | 1.37× | 1.05× | 1.34× | 1.30× | 1.05× | 1.05× |
| 40 tasks with a loop inside a loop | 0.85× | 0.92× | 0.79× | 0.83× | 1.00× | 1.00× |

The tasks of a batch run one function, so a worker that only takes another function shares a batch out exactly as before. A request that is answered by a task runs another function than the calculation, and still gets in at once. This rule was kept.

`many`, `uneven` and `dice` gained from the rule that lost, because more of their loops were woven. That is a gain experiment 31 could still have, by choosing partners more boldly, and not a matter of giving way.

### A test that timed itself

The first test of all this started one long calculation for each worker, then a new task, then asked a waiting one, and wanted both answers before the first calculation ended. On a busy machine it failed in up to half of its runs. Every press, wake and turn was written down in 165 such runs: 140 beside 16 busy processes, 40 of them in a release build, and 25 inside the whole test suite. 62 of them failed, and 59 of these left their trace.

- **No task was late.** The new one waited 1.8 ms as the median and 21 ms at most, the waiting one 0.4 and 22 ms, on a machine with more work than cores. The shortest calculation takes 44 to 70 ms.
- **The program's own thread was late.** In 56 of the 59 it asked its question when a calculation had already ended or was within 0.3 ms of its end, up to 281 ms after the new task was there, because it had no core. In the other 3 it lost its core before it had even spawned the new task. None failed for another reason.
- Two of the questions came less than a millisecond after another press, so theirs was dropped. The clock made up for it, and they waited 2.0 and 2.8 ms.
- The limit named below, a second calculation that can only pause and meets a paused one, was not met once, since there is one calculation for each worker.

The test now runs calculations without an end, a process of its own for each kind of loop. An answer that arrives at all is the proof, and no clock decides. It passed 200 times beside whatever else ran and 200 times beside 16 busy processes. With the presses taken out it fails and says which task got no turn. Before that, ten such calculations ran beside 6,900 pairs of a new and a waiting task, in a release build: every one was answered.

## Speed

Inside a task, where the loops now have the checks. Medians of 11 interleaved runs, in ms, with the range:

| | `main` | `main` again | new | |
|---|---:|---:|---:|---:|
| `dot` | 258.1 (257.0–259.7) | 258.2 | 259.5 (258.2–260.2) | 0.99× |
| `scale_add` | 254.0 (252.2–254.7) | 254.3 | 254.4 (252.6–255.8) | 1.00× |
| `scale_add_while` | 284.2 (282.6–286.5) | 284.9 | 248.1 (247.4–249.0) | 1.15× |
| `columns` | 293.6 (292.3–294.3) | 293.6 | 295.1 (294.1–295.6) | 0.99× |
| `largest` | 196.8 (195.1–199.5) | 197.1 | 197.8 (196.1–198.9) | 0.99× |
| `rows` | 292.5 (291.7–293.2) | 293.1 | 292.3 (291.2–294.2) | 1.00× |
| `smooth` | 228.7 (220.7–233.0) | 225.5 | 226.0 (221.8–231.9) | 1.01× |
| `items` | 269.2 (267.5–271.4) | 269.1 | 269.9 (266.0–271.9) | 1.00× |
| `plain` | 315.8 (314.3–317.0) | 315.7 | 318.0 (317.2–337.3) | 0.99× |
| `calls` | 291.0 (286.7–293.1) | 291.5 | 288.4 (286.0–291.8) | 1.01× |

`plain` is a `while` loop over numbers alone and `calls` is `fib` called from a loop. `scale_add_while` was not meant to gain. It did so in each of three sittings, and why was not looked into.

Outside of tasks nothing changed: the twenty programs of the suite are at 0.99 to 1.02×, 41 runs each, and the seven loops of experiment 22 at 0.99 to 1.00×. `globals` came out at 0.97× once, with 1.00× in the sitting before. Measured again with 201 runs it is 8.00 ms against 8.00, 1.00×.

A crowd of short tasks and of small messages, [`crowd.kp`](48-loops-give-way/crowd.kp), asks for a turn all the time. 21 runs each:

| | `main`, ms | `main` again | new | |
|---|---:|---:|---:|---:|
| 20,000 tasks of 10,000 turns | 62.4 | 62.3 | 64.5 | 0.97× |
| 2,000 tasks of 100,000 turns | 50.2 | 50.5 | 50.4 | 1.00× |
| 40,000 messages, 5,000 turns for each | 118.1 | 120.1 | 118.7 | 0.99× |
| 2,000 messages, 100,000 turns for each | 93.6 | 105.0 | 107.0 | 0.87× |
| 100,000 messages, 50 turns for each | 126.5 | 128.1 | 120.4 | 1.05× |

The fourth line says little: `main` against itself gives 0.89×.

The programs of experiment 31, which live from tasks that share a worker, 9 runs each: `many` 0.98×, `orbit` 0.95×, `dice` 1.06×, `small` 0.96×, `collatz` 0.98×, `full` 0.97×, `talk` 1.14×, `uneven` 0.98×. `full` and `small` also use 3 to 4% more processor time, so a few percent of the gain of weaving are given back there. None of them is in the threshold.

## The same output

`generate.py` writes programs of two to six functions, each spawned up to four times, with loops of all the shapes above, which write to lists, structs and globals, send, receive and select, and of which some fail in the middle. `compare.py` runs each on `main`, on the bytecode, on the new build and on `nervous`, and compares the output, the exit code and the error with its trace. Only the variables made inside a loop are left out of the error, which names them if the loop was on the bytecode when it failed.

- **2,400 programs, none differs.** 434 of them end with an error. In 7 more than one task fails, and which failure is printed is a race on `main` too; there each message had to be one that `main` prints in one of 60 runs, or the beginning of one, since the process may end while it prints.
- Loops did give way in them. Counted on 81 of the programs with an earlier version, there were 1,198 leaves of a `for`, 325 of a `while` and 1,373 pauses, and 12 programs without any.
- **1,600 programs of experiment 31's generator**, half on the new build and half on `nervous`: the results are the same. One was reported as different. It ends without waiting for its tasks, and the closing warning counts those still running, 1 to 9 of them, a number that changes from run to run on `main` as well.

A first run of the 2,400 reported 37 differences. All were mistakes of the comparison: 32 times it cut a struct in the list of variables at its first comma, and 5 times it did not know the race between failing tasks. A later run reported one more, on the bytecode of `main` itself: a message cut off by the end of the process.

## The order of tasks, and recorded runs

The reference says today that the order in which tasks run, and so the order of their output and of the values they send, is not fixed. That stays true and is all that changes: with loops that give way, tasks take turns at other moments than before. A program cannot see it in its own variables, since tasks share none.

`khipu --record` writes down what the tasks receive and in which order they print, and `khipu replay` waits until it is each task's turn. It never looks at when a loop gave way. All 2,400 programs were recorded on `nervous`, where loops give way at random moments, and replayed on `nervous`, where they give way at others. Every replay gave the output and the exit code of its recording, and every recording those of `main`.

## The handlers of a server

**Not met, and nothing was built.** With 20 long calculations in 20 handlers a small request still waits for the first of them to end, 1.1 to 1.7 s. This is not a matter of native code, the bytecode has the same wait, and so has a handler that waits for a slow database. The operating system already shares the cores between the handlers; there is just none left for the next request.

A loop that gives way does not help here, since a handler has no other work to turn to: its thread belongs to one connection. What would help is more threads while some are busy:

- A request that has waited for, say, 5 ms while no handler is free gets a new thread, up to a second limit. It ends when it has had nothing to do for a while.
- Two things speak against doing it in passing. The pool of database connections is as large as the number of handlers can be now, and one use more is an error today, not a wait. And a recorded run gives each handler its number, so the format would have to know that their number can grow.

That is an experiment of its own, about the server and not about loops.

## What this does not do

- **Of two long calculations with loops inside loops, or calls, on one worker, the second waits** until the first can leave its outer loop. It is started, and its bytecode runs, but its native loop may not run on top of a paused one.
- **A new task waits behind long ones of its own function**, until a worker has finished one of them, as before. A server in which one function does both the long and the short work gains nothing for its new tasks.
- **When every worker has four tasks that calculate**, no new one gets in, and a worker looks only at the first 64 tasks in the queue.
- **A loop over a list of lists or of structs pauses but never leaves**, since entering it again would copy the whole list into a table each time.
- **A built-in that takes long**, sorting a large list for instance, still holds its worker.
