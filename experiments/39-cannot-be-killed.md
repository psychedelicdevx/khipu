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
