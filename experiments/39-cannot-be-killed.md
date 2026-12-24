# Experiment 39 — a program that cannot be killed

## Context

From phase 6 of the Experimental section of ROADMAP.md:

> A program that cannot be killed: its tasks live on several processes or machines, each task a few kilobytes that can move in the middle of a loop, and when one machine dies the others carry on with its tasks. Written as an ordinary program, with no steps to declare. [...] Experiment: three processes on one laptop run `parallel` and a pipeline over channels while `kill -9` hits one of them every second for a minute; the thesis needs the right answer at under 1.5× the time. Known failures: an effect on the outside world done twice, a split network where two machines own one task, and tasks too large to copy often

Tasks in Khipu share nothing and meet only at channels, and `pack` in `src/task.rs` already turns any value into something that can leave its thread. [Experiment 16](16-snapshot-start.md) froze a whole program at its first call to the outside, frames and stack included, and thawed it in another process. What is new here is to do it many times a second, while the program runs, for tasks that are talking to each other.

## Hypothesis and threshold

Written before anything was measured.

**The thesis stands** if three processes run each program below for about a minute, one of them is killed with SIGKILL every second, every answer is the one of an undisturbed run, and the whole takes less than 1.5× the time of the same file under the unchanged `khipu`, which is one process with a thread for each core.

It is a **no** if one answer is wrong, or if `parallel` or `pipeline` is over 1.5×. It is **only for some programs** if those two pass and `long` or `thin` does not, and then the write-up says where the border is.

| Program | What it is | What it tries |
|---|---|---|
| `parallel.kp` | the benchmark `parallel` with 6,000 tasks of 20 million turns in place of 8 of 100,000 | many tasks waiting to start, a few running |
| `long.kp` | the same with 8 tasks that run for the whole minute | a task has to move in the middle of its loop, and the loop is native code |
| `pipeline.kp` | pages of 200 words made, counted, scored and added up by three tasks and the top level | messages of a few kilobytes with some work for each |
| `thin.kp` | numbers through the same shape, one multiplication or addition for each message | nothing but messages; expected to fail |

The numbers of turns, pages and messages may be changed once, so that the ordinary `khipu` takes about a minute, and nothing else of the programs.

A process that was killed is started again by the test, as a machine would come back. The test only starts and kills; it holds no state of the program, and a new process gets everything from the two that are left.

**The ceiling comes first.** Saving costs C each time and is done every T, a kill loses half of T on average and R for noticing it, loading the saved state and running one process short. With one kill a second the time grows by at least C / T + T / 2 s + R / 1 s. If the best T gives more than 1.5× for a task of a few kilobytes, or if passing a message of `pipeline` to another process costs more than half of the work done for it, nothing is built.

**Expected.** Small tasks cost microseconds to save. A task with a list of a million numbers costs tens of milliseconds and is near the border. A loop in native code cannot be stopped in the middle today, so `long` fails unless it learns to. `thin` fails, because a system call costs more than an addition.

## What right means

The program must look from outside as if nothing had happened. A task that has touched something since it was last saved cannot simply be run again, so:

**Nothing leaves the program before the state that produced it is held by another process.** All tasks and channels are saved at one moment, with no message under way, and after a kill all of them go back to the last moment that was saved completely. The work since then is done again. What follows for each kind of touch:

| Touch | After a kill |
|---|---|
| **a message to another task** | Its channel goes back together with its sender and its receiver, so it cannot arrive twice or be missing. |
| **`print`** | What is printed is kept with the state and written once that state is saved elsewhere. It is written to a file at the place where it belongs, so writing the same piece again changes nothing. A terminal or a pipe has no places: there the last piece can be shown twice if the process dies between showing it and saying so. |
| **a random number, the time** | Read again, and it may be another one. Nobody can have seen the first, because nothing that depends on it has left. |
| **writing a whole file, deleting one** | The state is saved, then it is done, then the answer is saved. If the process dies in between it is done again, with the same result. |
| **adding to a file** | The same, with the place to write at saved first. |
| **a request to another machine, a database** | The same, but doing it again is not harmless and no rule on this side can make it so. The other side has to recognise a number sent with the request, or the program has to be told that nobody knows whether it was done. |

The prototype does the first three and refuses the others with an error.

Right is judged on standard output and the exit code: the same bytes as the ordinary `khipu`, once each, in the same order. These programs have one right output whatever the order of their tasks.

---

Everything above was written before the measurements, everything below after. The counts were changed once, as allowed: `parallel` 3,800 tasks, `long` 7.8 billion turns, `pipeline` 650,000 pages. `thin` got 5 million numbers, which is five seconds and not a minute: its queue grows by about 100 bytes a number even in the ordinary `khipu`, and a minute of it would need gigabytes.

Machine: Apple M5, 10 cores, 16 GB, macOS 27.2. Khipu at 904897e. Every timing alternates the two sides; medians, with the range in brackets.

## The ceiling

What a task weighs when it is taken in the middle of its work, every 20 ms, packed, thrown away and made again from the bytes:

| Task | Size | Saving | Loading |
|---|---:|---:|---:|
| `long`, `parallel`: in the middle of a native loop | 159 B | 7–11 µs | 4–5 µs |
| `thin`: receive, multiply, send | 151 B | 1 µs | 1 µs |
| blocked on a channel (`waiting.kp`, 20,000 of them) | 104 B | 1.4 µs | 2 µs |
| `pipeline`: a page of words in its hands | 9 KB, at most 12 | 8–9 µs | 36–42 µs |
| a list of a million numbers (`numbers.kp`) | 8.0 MB | 0.4–0.9 ms | 0.4–0.9 ms |
| a list of 100,000 structs (`structs.kp`) | 4.4 MB | 3.1 ms | 7.2 ms, at most 16 |

The outputs stayed the same in every run, with about 690 moves in each run of `long`. The million numbers are far cheaper than expected, because a list of numbers is one copy of memory. What costs is the number of objects, not the number of bytes.

Two things had to be made first:

- **Code is not saved, only named.** Every process has the same program, so a function is a number in a table that all of them build in the same order.
- **A native loop can be stopped.** The outermost `while` of a loop in native code reads one flag each turn. When it is set, the loop writes its variables back and leaves, and starts again where it was. No cost was visible: `long` took 2.28–2.60 s with it and 2.28–2.32 without, with one slow run.

A message through a Unix socket (`message.c`):

| Size | Asked and answered | One way | One way, 64 at a time |
|---|---:|---:|---:|
| 16 B | 4.9 µs | 0.54 µs | 0.02 µs |
| 1.5 KB | 4.3 µs | 0.8–0.9 µs | |
| 4 KB | 4.7 µs | 2.1–2.4 µs | |

A page of `pipeline` is about 240 µs of work, so a message to another process is about 1% of it. `thin` does 0.85 µs for each number: it can only live if nobody waits for an answer and messages travel together. Both limits set in advance hold, so the prototype was built.

## What was built

`khipu cluster <file> <folder> <number> <count>` starts one of the processes. They meet through Unix sockets in the folder; nothing listens on the network. The program is the ordinary file, unchanged.

1. **Every 50 ms all processes stop at one moment.** The first one says "save number n". Each stops its workers at a safe point, sends a mark on every link, and waits for the mark of every other. What arrives before the mark belongs to the save, so no message is lost between two processes.
2. **Each takes what changed** since the last save: the tasks that ran, what was added to and taken from its channels, what was printed. Then the program runs on, and the bytes are sent to all the others. The stop is 0.3 to 0.5 ms.
3. **When everybody has all parts, the save counts.** Only then is what was printed written to the file, at the place where it belongs. Each process holds the state of the whole program.
4. **When one dies**, the others go back to the last save that all of them have, share its tasks, and go on. The one that is started again gets the whole state from the first process and takes a share.

A channel lives in one process, and moves to the process of its receiver when only one receives from it.

It is 2,600 lines with the packing and the measuring, kept as [`prototype.patch`](39-cannot-be-killed/prototype.patch) against 904897e.

## A kill every second, for a minute

| Program | `khipu` | Three processes, a kill every second | Against `khipu` | Without kills | Kills | Wrong | Memory together |
|---|---:|---:|---:|---:|---:|---:|---:|
| `parallel` | 62.7 s (61.9–62.9) | 65.7 s (65.6–65.8) | 1.05× | 1.01× | 195 in 3 runs | 0 | 55 MB |
| `long` | 61.6 s (61.5–61.9) | 64.0 s (63.9–64.2) | 1.04× | 1.01× | 190 in 3 runs | 0 | 46 MB |
| `pipeline` | 45.7 s | 74.5 s | **1.63×** | not run | 73 in 1 run | 0 | **4.7 GB** |
| `thin`, 5 s and not a minute | 4.8 s (4.5–5.6) | 5.3 s (5.2–5.8) | 1.11× | not run | 29 in 6 runs | 0 | 1.2 GB |

"Without kills" is one run. The way back, from noticing the death to running again, is 0.3 to 0.4 ms for the first three and 7 ms for `thin`.

**`pipeline` fails, and only at its full length.** Shorter versions of the same file, one run each with a kill every second:

| Pages | `khipu` | Three processes | Against `khipu` | Memory together |
|---:|---:|---:|---:|---:|
| 100,000 | 9.7 s | 6.9 s | 0.71× | 1.2 GB |
| 200,000 | 19.8 s | 14.3 s | 0.72× | 2.0 GB |
| 650,000 | 45.7 s | 74.5 s | 1.63× | 4.7 GB |

At the speed of the 200,000 pages, the full run would have taken 46 s. What is measured is that memory grows with the length of the run, while the ordinary `khipu` holds 193 MB at 200,000 pages without kills. A channel in Khipu has no limit, so when one stage is slower than the one before it, the messages pile up, and here they pile up in three processes. A process that comes back needs all of it: the test found one still missing when the next kill was due, and looked again 394 times, against none in the shorter runs.

What is not known is how the 28 s divide between copying that state and a machine short of memory. The long run was also made once only, while someone was working on the machine, so its time is less certain than the others. It was not repeated: the memory is no accident of timing, and a second run would have gone over what the machine could spare.

`pipeline` and `thin` have four tasks, so without kills one of the three processes has no task and only holds the copy. After a kill the tasks are spread anew.

How often to save matters little between 20 and 100 ms (three rounds, a kill every second, programs of about 6 and 4 s):

| Save every | `parallel` | `pipeline` |
|---:|---:|---:|
| 20 ms | 1.06 (1.06–1.13) | 0.70 (0.64–0.87) |
| 50 ms | 1.06 (1.05–1.06) | 0.87 (0.67–0.96) |
| 100 ms | 1.07 (1.04–1.09) | 0.75 (0.71–0.91) |
| 200 ms | 1.18 (1.13–1.21) | 0.80 (0.66–0.95) |

## Kills at random moments

One process, chosen at random, killed after 0.05 to 0.6 s, again and again until the program ends. Output, exit code and error message compared with the ordinary `khipu`, eight runs of each program:

| Program | Kills | Wrong | Time |
|---|---:|---:|---:|
| `parallel`, short | 53 | 0 | 0.87× |
| `long`, short | 68 | 0 | 0.99× |
| `pipeline`, short | 35 | 0 | 0.87× |
| `thin`, short | 56 | 0 | 1.26× |
| `mixed.kp`: channels sent through channels, tasks that spawn tasks, 9 receivers on one channel, random numbers, printing everywhere | 20 | 0 | 1.14× |
| `fails.kp`: ends with an error in a task | 54 | 0 | 1.10× |
| `waiting.kp`, 20,000 blocked tasks | 137 | 0 | 1.10× |
| `numbers.kp` | 66 | 0 | 1.21× |
| `structs.kp` | 78 | 0 | 1.40× |
| **together** | **567** | **0** | |

These times were taken while other work ran on the machine and are only a guide.

**The first version failed this test.** `parallel` stopped for ever in one of its runs. A process that was killed, started again and killed again before the others had noticed the first death was taken for its former self, and they waited for a link that no longer existed. A process is now known by its number and the moment it was born. The table is from after that.

**The test can fail.** Three faults were put in on purpose (`KHIPU_WRONG` in the patch): forgetting the messages that arrived during a save hangs `mixed.kp`, not taking received messages out of the copy gives a wrong count, and writing the output at the end of the file in place of its own position prints a piece twice. All three were caught in the first run.

## Where the border is

**Messages that wait.** This is what decides `pipeline`, and `thin` would meet it too: it holds 1.2 GB after five seconds.

**Large state that changes.** With kills at random moments, a list of a million numbers cost 1.21× and 100,000 structs 1.40×, close to the threshold.

The state that changed is what costs, not the state there is. A list of a million numbers in the hands of a task that is running is copied at every save, even if one number changed, because a task is saved whole.

Memory is the other price. Every process holds the whole program, so three of them hold three copies of every message that waits.

## The same thing with one process and a file

With `KHIPU_KEEP=1` a single process writes its state to a file in place of sending it, and when it is killed it is started again and reads the file. Three runs of each of the nine programs above, 185 kills at random moments, no wrong answer, 1.00 to 1.32×; `thin` took 1.70×. No second process, no links, no agreement on who is alive. The file is not forced to the disk, so this survives the death of the process and not a power cut.

## Verdict

**No, by the rule set in advance.** `pipeline` took 1.63× at its full length, over the 1.5× allowed.

The other half of the thesis held. No answer was wrong in 487 kills at one a second and 567 at random moments. `parallel` and `long` stay at 1.05× and 1.04×, and a task does move in the middle of a native loop. `thin` was expected to fail and took 1.11×, but over five seconds and not the minute the threshold asks for, so it does not count as passed.

The border is not the size of a task, as the item in the roadmap feared, but how much waits in the channels. A program whose tasks keep up with each other pays about 5%. One whose queues grow pays for every waiting message three times, and again each time a process comes back.

**What might change the answer, and was not tried:** holding back a task that sends into a channel which was already long at the last save, for a limited time so that nothing can lock up; and giving a returning process its copy in pieces while the program runs. Either would need the full `pipeline` again.

## What it does not show

- **A split network.** With processes on one machine a closed socket means a dead process. Between machines it does not, and two halves could both go on. The rule would be that only a side with more than half of the processes goes on: two of three. The prototype does not have it, and goes on with one.
- **Effects outside.** Files, requests and databases are refused with an error. What the table above says about them is a design. So is `select`, imports of other files, and channels that nobody uses any more: they are never given back.
- **More than one death at a time.** The test kills one and starts it again. With no second process alive, all is lost.
- **Loops that do not stop.** Only `while` loops at the outside of a native loop read the flag. A long `for` in native code holds up the save of the whole program until it ends.
- **Many processes.** Each sends everything to all others. With ten that is ten copies; two or three holders for each state would do.

## Cheap and worth having alone

1. **Save a program to a file and continue it later.** It is the part with one process: the packing (`src/vm/save.rs`, 730 lines), a stop of all workers, and a way to refuse what cannot be saved. A small task is 100 to 160 bytes and a few microseconds.
2. **The flag in native loops.** Today a long native loop holds its worker until it ends, and other tasks wait. It is about 45 lines, and nothing was measurable in the loops.
3. **Packing messages flat.** The short runs of `pipeline` were faster than the ordinary `khipu`, which hints that sending a message as bytes is cheaper than building it twice. It needs its own measurement.
