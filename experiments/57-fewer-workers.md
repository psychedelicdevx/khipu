# Experiment 57 — small tasks wake fewer workers

**No by the thresholds it was given.** `small.kp`, 100,000 tasks of 1,000 turns, was to be 2.5 times faster and to take a third of the energy. In four sittings it was 2.47, 2.56, 2.22 and 2.34 times faster, so the speed is missed narrowly and in most of them. The energy is missed clearly: 1.9 to 2.1 times less. It could not have been met, since 1,390 mJ is what the same work takes in 100 tasks instead of 100,000. No energy at all would have been left for 100,000 times `spawn`.

**Nothing else that has a limit was shown to break it, and some of it got better.** 100 tasks that send 1,000 values each end 1.46 times sooner, and a server whose handler starts four tasks answers 1.3 to 1.6 times as many requests a second. The one loss found is a handler that starts one task for a single connection: 5 to 13% fewer requests.

**Step 2 is dropped.** Taking a group of tasks at once makes `small.kp` 1.11 to 1.16 times faster than step 1 alone, where 1.3 were asked.

The change was complete, with tests and documentation. It stays out of `main`: it misses both thresholds, a handler that starts one task gets slower, and it puts 205 lines more into the scheduler, the part where a new way to wait has cost the most mistakes. `src/` is unchanged.

## Context

[Experiment 54](54-neural-engine.md) measured where the time of a small task goes. [small.kp](31-weave-copies/small.kp) spawns 100,000 tasks of 1,000 turns, each about 2 µs of work for one core. Ten workers need 0.28 s for it and 1.58 s of processor time, four workers 0.17 s and 0.72 s, one worker 0.26 s and 0.35 s. The loop is 38% of the time. The rest is the queue, waking, copying and memory that another core wrote last.

Two things cause it. `enqueue` wakes a sleeping worker for every task while one sleeps, although waking takes longer than the task. And the ten workers empty the queue so fast that two tasks of one loop seldom meet, so that the woven kernels of [Experiment 31](31-weave-copies.md) are hardly used.

A mock with the loop built in, in which one worker took 32 tasks at once, needed 0.08 s and 5.8 times less energy.

## Hypothesis and thresholds

Written and committed before anything was built or measured.

`small.kp` runs at least **2.5 times faster** than on `main` at e227fe0, for at most **a third** of the energy the system books to the process, and no other program notices.

It is built in two steps, which are measured apart.

1. **Wake fewer workers.** Tasks that are known to be short do not wake a worker each. Everything else is woken for as today.
2. **Take a group.** A worker takes up to 32 waiting tasks of one function together. This step is kept only if it makes `small.kp` at least **1.3 times** faster than step 1 alone.

### What may not get worse

- [hundred.kp](54-neural-engine/hundred.kp), every program in `benchmarks/` and the programs of Experiments 31 and [40](40-workers-share-what-never-changes.md): at most 5% slower.
- **Long tasks get a core each, at once.** 2, 4 and 10 tasks of 50 ms, spawned together or one by one, alone or after thousands of short ones, end at most 1 ms later than on `main`.
- **A bound for waiting.** While a worker sleeps, a task waits at most 1 ms in the queue, unless the pool takes at least one task every 5 µs all the while. A test holds this.
- **A task that blocks holds up nobody new.** Tasks in `sleep`, files, a database or a request, and tasks that wait on a channel, never keep others waiting that `main` would have run. No program ends in a deadlock that does not on `main`: tasks that send to each other, and a task that waits for another one of its own group.
- **The HTTP server:** p50, p99 and requests a second with handlers that answer at once and handlers of 20 ms, at 1, 16 and 256 connections, are inside the spread of `main`.
- **The same output**, the same error first, and the same replay of a recorded run, for generated programs with tasks, channels, loops and errors against `main`.
- The memory of waiting tasks is measured and reported. It has no threshold.

If step 1 breaks one of these and cannot be mended, the answer is no.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24, 08:40 to 17:02 |
| base | `main` at e227fe0 at first; at 1901435, with [Experiment 48](48-loops-give-way.md), from 10:15; at d50bb40, with Experiment 58, for most of the numbers here; at c714717 for the last two sittings |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| build | `cargo build --release` |

```
E=experiments/57-fewer-workers
python3 experiments/31-weave-copies/measure.py <main> <new> 7 experiments/31-weave-copies/small.kp $E/hundred.kp ...
T=<folder of khipu-main and khipu-new> python3 $E/times.py 5 main,new $E/long.kp $E/workers.kp $E/fork.kp
T=<folder> python3 $E/servers.py 8 2 main,new /task:1,/four:256
python3 $E/generated.py <main> <new> 3000 1200 <folder> replay
python3 $E/block.py <new> <folder>
```

Times and energy were measured with nothing else of ours running, builds in turn. Tables give the median and the range. A difference under 5% is taken as nothing.

## What was built

**An average says whether tasks are short.** The pool keeps a moving average of the time a worker spends on a job. While it is 20 µs or more, every `spawn` wakes a worker, as before. While it is less and a worker is awake, `spawn` only queues the task.

**One sleeping worker looks after the queue.** It wakes every 100 µs. If fewer than 40 tasks were taken since its last look, it wakes more workers, and all of them if none was taken. It stops looking when the queue is empty and nothing moves.

**Three events wake workers at once.** A task that waits on a channel, or a loop that has to pause, shows that its job was not short: the average goes back to a millisecond and every waiting task gets a worker. And when the top level starts to wait, it can queue nothing more, so it wakes workers for what is there.

**The top level is woken only for a reason.** Every task that ended used to wake it, 100,000 times in `small.kp`. Now a task that ends or parks does so only if that can end somebody's wait.

**A lock is tried 100 times before the thread sleeps.** On macOS a thread that finds a lock taken goes to sleep at once, which costs far more than the few hundred nanoseconds the scheduler holds one.

### First a sleeping worker, then a loop that gives way

Since Experiment 48 a waiting task can be served in two ways: wake a worker, or interrupt a loop. **The worker comes first, and a loop is interrupted only when no worker sleeps.** Waking costs a few microseconds of a core that is free, and disturbs nobody. An interrupted loop loses its turn, and the new task then shares its core for good, since tasks never move. The sleeping worker also comes sooner: it looks every 100 µs, the clock that asks loops to give way every millisecond.

`spawn` already did it in this order. The clock did not have to care, because a waiting task used to mean that nobody slept. Now `Pool::extra` asks for it.

## Results

### Small tasks

The first two sittings were quiet and measured d50bb40. The last two measured the final state against c714717, while other programs of the machine were at work.

| | main | step 1 alone | all of it | against main |
|---|---:|---:|---:|---:|
| `small.kp`, ms | 298.9 (275–333) | 167.4 (159–179) | 120.9 (115–126) | 2.47× |
| second sitting, ms | 301.0 (289–314) | | 117.7 (115–131) | 2.56× |
| third sitting, ms | 324.3 (276–382) | | 145.7 (131–169) | 2.22× |
| fourth sitting, ms | 326.2 (292–356) | | 139.4 (127–151) | 2.34× |
| processor time, ms | 1,658 | 909 | 796 | 2.08× |
| energy, mJ | 4,148 | 2,588 | 2,027 | 2.05× |
| second sitting, mJ | 4,395 | | 2,116 | 2.08× |
| third sitting, mJ | 3,759 | | 1,962 | 1.92× |
| fourth sitting, mJ | 3,424 | | 1,682 | 2.04× |
| `hundred.kp`, ms | 83.2 (81–88) | 83.8 (83–86) | 56.5 | 1.47× |

`calls.kp` does the work of `small.kp` with plain calls on one core. It needs 646 ms and 2,290 mJ. So 100,000 tasks now cost a quarter more processor time than no tasks at all, and less energy.

One of 15 runs of `hundred.kp` took 368 ms, and the one before it, of a build that differs by one field, 363. In 120 more runs of each of three builds none took longer than 118. Something on the machine is the likely reason, but that is not shown.

### What was not to get worse

| | main | now |
|---|---:|---:|
| `many` | 83.0 | 81.9 |
| `dice` | 284.6 | 287.3 |
| `orbit` | 23.0 | 23.7 |
| `collatz` | 26.6 | 26.5 |
| `talk` | 340.6 | 322.2 |
| `uneven` | 67.4 | 64.9 |
| `parallel`, the suite's only program with tasks | 5.1 | 5.1 |
| `workers.kp`: ten tasks that share a channel of work | 100.0 | 95.8 |
| the 18 other programs of the suite | | 0.96 to 1.02 times as fast |
| `carry` of Experiment 40: numbers, records, lists | 40.9, 156.8, 129.6 | 41.7, 161.4, 132.0 |

All in ms, 7 to 31 runs. In the sitting before, with 7 runs, `collatz` had looked 12% slower (28.0 against 31.7) and `talk` 14% faster; 31 and 11 runs show neither. The programs of Experiment 31 keep their gain, and so does what Experiment 40 shares.

**Long tasks.** Tasks of 60 ms, in ms until the last one has ended:

| | 1: main | now | 2: main | now | 4: main | now | 10: main | now |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| together | 60.8 | 60.9 | 61.0 | 61.1 | 61.3 | 61.2 | 76.2 | 77.0 |
| one by one | 60.0 | 60.0 | 60.8 | 60.8 | 61.5 | 61.4 | 77.7 | 78.4 |
| after 3,000 short ones | 60.6 | 60.4 | 61.1 | 61.0 | 61.3 | 61.3 | 80.6 | 73.5 |
| one by one after them | 60.5 | 60.4 | 61.1 | 61.4 | 61.5 | 61.7 | 79.1 | 75.2 |
| behind 3,000 short ones still queued | 60.4 | 60.9 | 61.0 | 61.6 | 61.2 | 62.1 | 77.8 | 72.9 |

The worst is 0.9 ms later, where 1 ms was allowed. The third sitting could not show this: with the machine at work, `main` itself took 61 to 168 ms for 2 tasks alone, and the medians were up to 12 ms later. The fourth, with 15 rounds, gave differences of 0.9 ms and less for 2 and 4 tasks. For 10 tasks alone it gave 2 ms, inside a spread of 20 ms, and for one task behind short ones 2.4 ms. Step 1 alone was up to 1.6 ms later in the last row and broke the limit; waking workers when the top level starts to wait mended it.

**The bound.** A task that waits while a worker sleeps is seen after 100 µs. If the queue moves by fewer than 40 tasks in that time, one every 2.5 µs, workers are woken; the threshold allowed 5 µs. The timer of a sleeping thread can be late when every core is busy, which no test can exclude.

**Fork and join.** Rounds of 2 or 10 tasks that the top level waits for: 10 tiny tasks take 11.0 ms for 300 rounds instead of 13.7, tasks of 1,000 turns 5.6 instead of 6.2 and 14.1 instead of 15.8, and all longer ones are equal. Step 1 alone was a third slower here.

**The server**, requests a second, and the 99th percentile in ms:

| Handler | Connections | main | now | p99 main | p99 now |
|---|---:|---:|---:|---:|---:|
| at once | 1 | 52,438 | 52,554 | 0.03 | 0.03 |
| | 16 | 141,578 | 141,658 | 0.19 | 0.20 |
| | 256 | 152,846 | 153,086 | 2.4 | 2.4 |
| 20 ms | 1 | 47.3 | 47.2 | 37.3 | 37.2 |
| | 16 | 391 | 393 | 58.9 | 59.6 |
| | 256 | 391 | 389 | 790 (669–837) | 823 (687–891) |
| 20 ms in a task | 1 | 48.7 | 48.5 | 21.7 | 21.9 |
| | 16 | 616 | 621 | 35.4 | 34.3 |
| | 256 | 771 | 762 | 432 (402–433) | 465 (352–497) |
| starts one small task | 1 | 32,165 (31,895–32,531) | **30,607 (30,320–30,943)** | 0.07 | 0.07 |
| | 16 | 108,977 | 108,893 | 0.28 | 0.27 |
| | 256 | 125,040 | 127,626 | 5.3 | 4.1 |
| starts four small tasks | 16 | 68,561 | 90,893 | 14.5 | 2.6 |
| | 256 | 61,117 | 95,986 | 76 (52–98) | 91 (65–104) |

For the handlers that the threshold names, requests and the 50th percentile differ by at most 1%. Taken to the letter, three medians of theirs lie just outside the spread of `main`, all by less than 1%, and this is counted as nothing. The 99th percentile of the 20 ms in a task at 256 connections is 7% higher, with a spread that holds all of `main`'s; in two sittings before it was equal. A single connection whose handler starts one task loses 5%, about 1.6 µs a request, and 8 and 13% in the two later sittings: the worker is woken when the handler starts to wait, and no longer a moment before. At 256 connections and four tasks the 99th percentile is higher in both sittings, inside the spread of `main` in one of them, at 1.6 times the requests.

The row with one task at 256 connections is from the build before the last two changes.

**The guarantee of Experiment 48 holds.** Beside ten long calculations none of 1,228 small requests waited longer than 20 ms, the longest 16.4 ms (`main`: none of 1,215, the longest 13.9).

**Memory.** The queue of `small.kp` grows longer, since fewer workers empty it: 32 MB instead of 23. `hundred.kp` takes 12 instead of 16, the others are equal.

### The same answers

- 3,300 programs full of tasks, channels, loops and errors: same output, same error, and the same again when recorded and replayed.
- 800 programs from the generator of Experiment 31. Two were reported, and neither has to do with this change. Both end without waiting for their tasks. For 5760 it is chance how many of them the warning at the end names, on `main` too. 6498 is reported just the same when `main` is compared with itself, since the bytecode the generator compares with is too slow for the 50 ms a program waits at its end.
- 1,000 programs from the generator of Experiment 48 with a replay, and 300 from that of Experiment 40: none differs.
- All 659 tests of the repository, and 652 snippets and examples of the documentation.

## Runs that lost

**Groups (step 2).** A worker took up to 32 tasks under one lock and kept them in a list of its own. The tasks behind a long one had to be recalled by somebody else, which took a flag, a generation counter and a scan of all workers every 100 µs. Measured with everything else equal: 131 instead of 150 ms, and with the lock that is tried first 122 instead of 135. That is 1.15 and 1.11 times. The mock of Experiment 54 promised 3.8 times because it had no locks to wait for; once those waits are gone, little is left for a group to save.

**Ending tasks in groups.** A worker told the program about 32 ended tasks at once. It saved nothing in time (137 against 139 ms), and it made the warning at the end of a program name tasks that had ended.

**Sending workers to sleep.** When tasks turn out to be short, ten workers are awake and six would do. Letting the others go made `small.kp` slower, 147 instead of 139 ms.

**The constants matter little.** 30 to 200 tasks between two looks, 50 µs to 1 ms from one look to the next, and 30 to 2,000 tries for a lock all give the same within a few percent. Only the limit for "short" must be over 10 µs, since small tasks look that long when many workers push for the queue.

## Faults on the way

**A look that was lost.** The sleeping worker gave up its duty under the pool's lock, but wrote that into its own inbox a moment later. A `spawn` in between gave it the duty back, and the late write erased it: from then on nobody looked, and a task could wait for ever. It was in step 1 from the start and passed 1,100 generated programs and every measurement. It was found while the rule "while a task waits and a worker sleeps, somebody looks" was written down for the documentation. With the moment stretched to 1 ms the old order loses a task in 3 of 3 runs and the new one in none, and a test now has the case.

**Tests that could not fail.** With a worker that looks and never wakes anybody, the first tests for this still passed: in a debug build no task is short, so nothing was ever held back. They now set the average to "short" all the while, and three of them fail without the looking worker.

**A test that hung, for a fault that was there before.** After the merge with 677b3c5 the tests stopped for good, with nine workers asleep and one blocked. It happened in 3 of 65 further runs of the scheduler's tests. The state of such a run showed that this experiment had lost nothing: the queue was empty. The blocked worker had a loop on its desk that had given way. Beside it, it had taken a task that blocks in `File.read`, and then a short one, which now waited behind that task on a worker it could not leave. This comes from Experiment 48, and `main` at c714717 hangs in 20 of 20 runs of a program made for it: ten endless loops that run as bytecode, one task that reads a pipe, and 3,000 short tasks. A task that is taken beside a loop now runs at once. With that, none of 100 runs of the tests stopped, the program ends in 20 of 20 runs, and a test has it. `main` has this fix since 23c623a.

**What a held worker still costs.** `block.py` starts ten loops, one for each worker, then a task that waits in a built-in for six seconds, then 300 short tasks. It does so for `File.read` on a pipe, `input`, `Http.get`, Redis, Postgres and Sqlite with a locked file. Each of them holds its worker until it returns. The short tasks ended at once in every case. The one loop that was already on that worker had to wait for the full time, in every case where the program lived to see it: tasks never move. Without Experiment 48 the loop would have run to its end first and the waiting task would have come later.

**A server without an answer.** One run of `servers.py` stopped because `wrk` printed no times. The script did not keep the text, so neither the build nor the load is known. 360 more loads on the busy machine and 64 on the quiet one were all answered. It is not explained.

## What this does not show

- Other machines. The cost of waking a thread and of a taken lock is that of macOS; on Linux a mutex already spins before it sleeps, so part of the gain may be missing there.
- Tasks whose length changes between short and long all the time, but for the mixes in `long.kp` and the generated programs.
- A database or an outside request that blocks a worker. The tests block workers with named pipes, which hold a thread in the same way.

## Next to other experiments

[Experiment 50](../ROADMAP.md) adds a pool of its own for the top level and asks `World` whether the program is alone (`live == 1`). Nothing here changes `live`, so the two do not clash. Its workers and these can both be awake, which nobody has measured.
