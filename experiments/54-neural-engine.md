# Experiment 54 — the Neural Engine runs the program

**Yes by the threshold it was given, and nothing is built.** 100,000 tasks of 1,000 turns give 100,000 right answers on the Neural Engine, for 464 mJ of the whole machine where the thread pool needs 6,416: about 14 times less, where 3 were asked, and 5 times sooner (59 against 294 ms). That is measured for this one loop.

The engine is not the best place for it. The GPU gives the same answers in 1.9 ms for 25 mJ, and one ordinary core with 32 tasks side by side in 16.5 ms for 117 mJ, both without the start of a program; the engine with its model already loaded needs 34 ms and 224 mJ. What the experiment found is less a good engine than an expensive pool.

Two more reasons not to build it: of the 55 loops in `benchmarks/` and `examples/`, one fits, and it has 8 tasks where the engine wants thousands. And what runs on the engine is Core ML's choice, which it neither promises nor reports.

[Why the pool is so expensive](#why-the-pool-needs-so-much) is measured at the end. Of 18 µs of processor time a task, 7 are the loop. With ten workers a program of small tasks is held up by its own `spawn`; the same program on four workers takes 0.17 s instead of 0.28, and a mock of a worker that takes 32 tasks at once takes 0.08 s. That is proposed as experiment 57.

## Context

"The Neural Engine runs the program" in ROADMAP.md:

> Turn a function with branches and loops into operations on tensors and run it for thousands of tasks at once on the part of an Apple chip that is idle in most programs. [...] Experiment: the same 100,000 tasks as Experiment 15, against the thread pool and the GPU, counting joules; the thesis needs every answer right and a third of the thread pool's energy. Known failures: the engine calculates in 16-bit floats, so whole numbers above 2048 have to be split into parts, loops of unknown length do not fit a fixed graph, and starting the engine may cost more than the work

Since [Experiment 15](15-gpu-scheduler.md) the thread pool has changed twice. [Experiment 24](24-spawn-what-it-reaches.md) made a `spawn` cheap, and since [Experiment 31](31-weave-copies.md) a worker runs up to four copies of one loop in one kernel. The pool to beat is the one of `main` at 565348c.

## Hypothesis

Written and committed before anything was measured.

100,000 tasks that each run `crunch`, 1,000 turns of `total = (total + i * seed) % 1000003`, give the same 100,000 answers on the Neural Engine as on the thread pool, for at most a third of the energy.

- **The program** is [small.kp](31-weave-copies/small.kp) of Experiment 31: one `spawn` and one `send` a task.
- **The engine's side** is a model written by hand, which is the most that a translator could reach. It has to calculate `total` after every turn. Replacing the loop by a formula for its sum, or leaving the `%` to the end, is not allowed, since the thread pool does neither. `i * seed` may be kept as a running sum, which an ordinary compiler does as well.
- **The deciding row** compares two whole processes: `khipu run small.kp`, and a program that loads the finished model, writes the 100,000 seeds, runs the model and adds up the answers. Turning the model file into the engine's own format happens once on each machine and is given on its own.
- **Beside it, not deciding:** the same 100,000 answers from 100 tasks of 1,000 seeds each, which nearly removes the cost of `spawn`, against the engine with its model already loaded.

### How energy is read

The engine works outside the process, so the energy the system books to the process is not enough. The chip's own counters for the processor, the engine and the memory can be opened without a password, but on macOS 27.2 they stand still for a program without special rights. So the power of the whole machine is read from its sensor (`PSTR` of the system management controller), which needs no password and leaves nothing out. One side runs again and again for several seconds, the machine rests before and after, and the energy of one run is the mean power above rest, times the time, divided by the runs. For the thread pool the energy that the system books to the process is read as well, as a check of the method.

### The order, and where it ends

1. The work has to run on the engine, shown by more than a setting.
2. All 100,000 answers have to be right.
3. The deciding row has to be at most one third.
4. The loops of `benchmarks/`, `examples/` and the programs of the experiments are counted: how many could be written this way at all.

The first clear no among 1 to 3 ends the experiment. If all three hold, a small translator from the kernel's intermediate code is written outside `src/` and tried on at least three loops.

## Does it run on the engine

The setting `cpuAndNeuralEngine` is a wish, and so is Core ML's own plan. A model with 125 turns, 375 convolutions, was planned for the engine from the first operation to the last and ran on the processor: 5.7 to 14 seconds for a run, 2.3 of them processor time in the program itself, and no message. With 100 turns the same work takes about 35 ms. So each claim here rests on four things:

- The engine's own energy counter moves by 87 to 131 mJ for each run, and by nothing when the same model is loaded for the processor.
- The program uses 6 ms of processor time in a run of 34 to 45 ms. On the processor alone the same model takes 0.9 to 1.2 seconds.
- A variant with the operation `sigmoid_hard` in place of `clip` gives the right answers on the processor and the GPU and 100,000 wrong ones here. Something calculates that is neither of the two.
- The power of the whole machine rises by about what the counters say.

## Are the answers right

Yes, all 100,000, after one failed attempt.

A number is kept as two digits of 1,024. The model works on a tensor with one place for each task and one channel for each digit. A turn needs only two kinds of operation: a weighted sum over the channels, which is a convolution of size 1, and a `clip` between 0 and 1. A comparison such as "is the low digit at least 1,024" is a sum that `clip` turns into 0 or 1, and later sums use it as a weight. There is no branch.

**The first attempt was wrong for every task.** It built comparisons as the difference of two large terms, and sums in 16 bits lose the small part on the way: with a factor of 64, terms above 65,504 overflow. The processor in Core ML makes the same mistakes. In the second, no partial sum passes 2,048 units in any order, so that nothing is ever rounded. [crunch.py](54-neural-engine/crunch.py) checks this on every turn of seven tasks before it writes the model.

**One turn is three convolutions and three clips**, with 18, 14 and 6 channels, 444 multiplications for each task. `i * seed` is a running sum, reduced by the same remainder; both remainders are taken in every turn.

## The deciding row

Medians of seven interleaved rounds, with the range. Each side is a whole process, from its start to its end.

| One run | Time | Whole machine above rest | Booked by the system |
|---|---|---|---|
| thread pool, `khipu small.kp` | 294 ms (283–299) | **6,416 mJ** (4,848–6,600) | 3,935 mJ (3,879–4,259) |
| Neural Engine, model on disk | 59 ms (59–60) | **464 mJ** (87–510) | 126 mJ processor + 130 mJ engine |

13.8 times less for the whole machine and 15.4 times less by what is booked; the threshold was 3. The worst reading of the engine against the best of the pool still gives 9.5. The reading of 87 mJ is not to be believed: the machine was not at rest before it.

Beside it:

| The same 100,000 answers | Time | Whole machine above rest | Booked |
|---|---|---|---|
| thread pool, 100 tasks of 1,000 seeds | 80 ms | 1,994 mJ (1,857–2,052) | 1,271 mJ |
| Neural Engine, model already loaded | 34 ms | 224 mJ (138–276) | 12 + 130 mJ |
| one core, 32 tasks side by side in C, the loop as written, 64-bit fractions | 16.5 ms | 117 mJ (59–202) | 92 mJ |
| the same with whole numbers of 32 bits | 12.1 ms | not read well enough | 59 mJ |
| GPU, a plain Metal shader | 1.9 ms | 25 mJ (18–27) | 6 mJ, processor only |

The last four leave out the start of the program. The rows on one core are medians of three and of seven rounds. The two versions in C and the shader were written by hand, as the model was.

**Starting.** The first time a machine sees a model, the system translates it for the engine. That took 0.6 to 2.3 seconds here, most of it for 300 convolutions, and it is kept on disk for the next start. After that, loading takes about 20 ms.

**Fewer tasks.** The engine calculates a tile of 20,032 places whether they are used or not.

With tiles of 1,024 places the 100,000 tasks take 142 ms instead of 34 and 1,233 mJ (561–1,272, three rounds) instead of 224, most of it for calling the engine 980 times. One core needs a tenth of that. A program with a thousand small tasks also pays the 20 ms of loading, so it has nothing to gain here.

## Loops whose length is not known

A graph has a fixed number of turns. A task that ends early waits, and its place calculates on. [wasted.py](54-neural-engine/wasted.py) counts the turns, with tiles of 20,000 tasks:

| Loop | Mean and longest | As spawned | Sorted by length | Packed again after every look |
|---|---|---|---|---|
| `collatz` from 1 to 100,000, a look every 100 turns | 107.5, 350 | 72% wasted | 46% | 30% |
| the same, a look every 10 turns | | 67% | 31% | 4% |
| `is_prime` from 1 to 100,000, every 100 turns | 27.5, 315 | 90% | 83% | 77% |
| the same, every 10 turns | | 89% | 63% | 21% |
| any length from 0 to 1,000, every 100 turns | 500, 1,000 | 50% | 22% | 9% |

Sorting needs the length before the loop runs, which is what is missing. Looking every 10 turns instead of 100 costs ten times as many calls to the engine: with 10 turns a model instead of 100 a run took 238 ms instead of 45 on a busy machine.

## The translator

The first three points hold for one loop, so the small translator was written: [kernel/main.rs](54-neural-engine/kernel/main.rs) prints Khipu's intermediate code of a function, and [translate.py](54-neural-engine/translate.py) makes the model from it, 313 lines. It takes a function of one number with one `while` loop whose length can be calculated before the loop begins, and sums, with or without a remainder, of values that grow evenly with the counter.

For `crunch` it finds the same three layers as the version by hand. Answers were compared with the ones that `khipu` prints for the same function.

| Function | What it is | Layers a turn | Wrong of 100,000 | Pool | Engine, model loaded |
|---|---|---|---|---|---|
| `crunch` | the loop of this experiment | 3 | 0 | 294 ms, 6,416 mJ | not measured again |
| `full` | three sums with remainders 7, 11 and 13 | 2 | 0 | 312 ms, 7,664 mJ (6,925–8,127) | 29 ms, 183 mJ (177–189) |
| `uneven` | `crunch` with 0 to 1,000 turns | 5 | 0 | 304 ms, 6,707 mJ (6,685–6,790) | 78 ms, 510 mJ (485–527) |

Three rounds each for the last two. The pool's side is a whole process and the engine's is not; a start adds about 24 ms and 115 mJ of processor energy. In `uneven` half of all turns are wasted, and it is still 13 times cheaper than the pool.

Two were refused. `random`, `state = (state * 16807) % 2147483647`, has a product of 46 bits. Four digits and a chain of 20 additions with a remainder would do it, and by the cost of the others that is more than 60 layers a turn. `collatz` has a branch, a length nobody knows and numbers without a bound: 77,671 climbs to 1,570,824,736 on its way to 1.

Loops with fractions cannot be translated at all: the same bits as Khipu's 64-bit numbers would have to be calculated in software from pieces of ten bits.

## How many loops could run this way

[loops.py](54-neural-engine/loops.py) sorts the loops of the repository by what their bodies touch, and the ones left over were read by hand.

| `benchmarks/` and `examples/` | Loops |
|---|---|
| all | 55 |
| call the outside or a channel, or touch a list or a record | 33 |
| text | 3 |
| fractions, or a struct that holds them | 4 |
| whole numbers, but a remainder by a variable and an unknown length | 2 |
| whole numbers with a bound | 13 |
| of these, in a function that many tasks run | **1** |

The one is `parallel`, and it has 8 tasks, where the engine wants thousands. The other twelve are one chain of turns each, where every turn needs the one before, so that the engine would calculate one place of a tile.

Of the 433 loops in the programs of the other experiments, three run on whole numbers in at least 1,000 tasks: `small.kp` twice, which is the loop of this experiment, and a `parallel` of 3,800 tasks with 20,000,000 turns each.

## Why the pool needs so much

One core with 32 tasks side by side books 92 mJ, the pool 3,978. (The 6,416 above are of the whole machine; booked energy is what can be compared here.) This part uses `main` at 58f4e66, with the woven loops of Experiment 31 and the smaller copies of Experiment 40. Experiment 40 changes nothing here: 290 ms against 294.

### Where a task's time goes

A copy of Khipu was marked in a dozen places ([spent.patch](54-neural-engine/split/spent.patch)). At each mark a thread reads its own time and instructions. Everything is for one task, medians of seven runs, processor time summed over all threads. The number of workers was set by hand.

| For each task | 10 workers | | 4 workers | | 1 worker | |
|---|---|---|---|---|---|---|
| | µs | instructions | µs | instructions | µs | instructions |
| the loop itself | 7.04 | 39,900 | 2.36 | 32,900 | 1.96 | 31,800 |
| copying the values and making the machine | 2.57 | 12,900 | 2.25 | 13,100 | 0.85 | 13,200 |
| queue and locks: put in, take, end | 4.35 | 10,000 | 2.75 | 8,300 | 0.72 | 5,100 |
| waking workers and putting them to sleep | 2.61 | 7,800 | 0.05 | 200 | 0 | 0 |
| bytecode of the task around the loop | 1.00 | 2,800 | 0.76 | 2,800 | 0.30 | 2,600 |
| sending and receiving the result | 0.56 | 2,600 | 0.37 | 2,400 | 0.78 | 5,300 |
| bytecode of the main program | 0.23 | 1,300 | 0.23 | 1,400 | 0.19 | 1,300 |
| together | 18.4 | 77,300 | 8.8 | 61,000 | 4.8 | 59,300 |
| the same without marks | 15.8 | 76,200 | 7.2 | | 3.5 | |

The marks themselves cost more than the 0.14 µs that is subtracted for each, so the shares are right only roughly. The instructions agree within 2%.

- **The instructions hardly change with the number of workers, the time does.** Ten workers spend 4.5 times the processor time of one for the same program. Six of the ten cores are slow ones, and all of them wait for the same locks and fetch memory that another core wrote last.
- **The loop is 38% of the time, and slow for a reason of its own.** A loop runs for 1.2 tasks on average with ten workers, for 3.5 with four and for 4 with one. The workers take the tasks faster than the main program makes them, so there is seldom a second one to weave with. Called 100,000 times from one thread, without weaving, the loop takes 6.4 µs.
- **The main program holds everything up.** It alone can spawn, and it needs 3.1 µs of wall time for each task, which is the 0.29 s of the whole run. Without any worker to disturb it, it puts 100,000 tasks into the queue in 0.03 s. Ten times as long is what the shared locks, the memory other cores hold, and waking a worker for every second task cost.
- **The workers sleep half of the time**, 17.8 of 34.4 µs of wall time a task. Sleeping is free; falling asleep and waking is the 2.61 µs above.
- **The energy cannot be split this way.** The system updates a thread's energy too seldom for pieces of a microsecond.

So fewer workers finish sooner. Seven runs each, to a hundredth of a second:

| `small.kp` today | Time | Processor time |
|---|---|---|
| 10 workers, as it is | 0.28 s | 1.58 s |
| 4 workers | 0.17 s | 0.72 s |
| 2 workers | 0.21 s | 0.52 s |
| 1 worker | 0.26 s | 0.35 s |

One worker is as fast as ten, for a fifth of the processor time.

### The ceiling of taking many tasks at once

The simplest thing that could change this is a worker that takes 32 waiting tasks of the same function at once, runs their loops side by side without a machine for each, and hands back the 32 results under one lock. A mock of it, in the same patch, has the loop of `crunch` built in as Rust; everything before and after is Khipu's own queue. All answers are right.

| Mock | Time | Processor time |
|---|---|---|
| 32 tasks at once, 32 side by side, 10 workers | 0.24 s | 1.10 s |
| the same, 4 workers | 0.15 s | 0.49 s |
| the same, 2 workers | 0.09 s | 0.23 s |
| the same, **1 worker** | **0.07 s** | **0.12 s** |
| 32 at once, 4 side by side as the kernels weave today, 2 workers | 0.07 s | 0.19 s |
| the same, 10 workers | 0.25 s | 1.03 s |
| 64 at once, 32 side by side, 10 workers | 0.25 s | 1.11 s |

Read with the meter, the best row takes 76.5 ms (76.5–79.8) and books 691 mJ, against 290 ms (269–303) and 3,978 mJ for `main`: **3.8 times faster and 5.8 times less energy**. That is the ceiling, and it needs both halves. Taking tasks in groups alone, with ten workers, gives 1.2 times. Waking fewer workers alone gives 1.7 times and needs no new kind of worker. Against that, groups add another 2.2 times.

The mock leaves out what makes it hard: a task that fails, one that waits in the middle, tasks with different values around the loop, recording and replay.

### Proposed as experiment 57: a worker that takes a group

The ceiling is over 3, so it is worth an experiment, in two steps that are measured apart.

1. **Wake fewer workers.** `enqueue` wakes a sleeping worker for each task. It should wake one only when the tasks already waiting are more than the awake workers will soon finish. Long tasks have to get all ten cores as fast as today.
2. **Take a group.** A worker takes up to 32 waiting tasks of one function, starts one machine for them, runs the loop in the woven kernels of today, and sends the results and ends the tasks under one lock each. Whatever does not fit goes the ordinary way.

**Threshold:** `small.kp` at least 2.5 times faster than `main`, for at most a third of the booked energy; `hundred.kp` and every program in `benchmarks/` at most 5% slower; every answer, error and recording the same. If step 2 adds less than 1.3 times to step 1, only step 1 is kept.

**In `src/task.rs`** it touches `enqueue` (whom to wake), `Pool` and `Pool::partner` (taking a group instead of one partner), `start` (one machine for the group), `weave` and `run_worker` (the group as one unit), `push` (many results at once) and `finish` with `World` (ending many tasks at once). The kernels stay as they are, since 4 side by side did as well as 32.

## What this does not show

- One chip and one version of the system. What Core ML sends to the engine can change with an update.
- The energies in the split and for the mock are three rounds, the deciding row seven.
- Four workers were tried only with `small.kp`. Nothing here says that four are right for other programs.
- `main` has moved on since 58f4e66: Experiment 55 made the interpreter faster, which touches at most the two rows of bytecode, 1.2 of 18.4 µs.

## How it was measured

| | |
|---|---|
| date | 2026-12-24 |
| machine | Apple M5, 4 + 6 cores, 16 GB, on mains power |
| os | macOS 27.2.1, Xcode's Core ML compiler 3610.2.3 |
| base | `main` at 565348c |

Nothing was downloaded or installed. The model file is written byte by byte by [package.py](54-neural-engine/package.py), and `coremlcompiler`, which comes with Xcode, turns it into what Core ML loads.

```
python3 crunch.py <bin>/crunch.mlpackage 100 2 10016
clang -O2 -fobjc-arc -framework Foundation -framework CoreML -framework CoreVideo engine.m -o <bin>/engine
clang -O2 -framework IOKit meter.c -o <bin>/meter
bash measure.sh <bin> <khipu> 7 pool engine hundred loaded shader
bash measure.sh <bin> <khipu> 3 plain pool-full full pool-uneven uneven tasks-1024 now mock
bash split/measure.sh <bin>
```

[meter.c](54-neural-engine/meter.c) starts one side again and again for about 4 seconds and reads the power of the whole machine all the while. It rests before and after, and subtracts the rest. The sensor changes about 1.3 times a second and runs one to two seconds behind, so one reading is rough, and the energies are medians of interleaved rounds.

**Lost runs.** A first set of seven rounds waited 1.2 seconds after the work, not 4, and read the pool at 2,124 mJ where the system alone books 3,950. All its readings of the whole machine are thrown away; its times and booked energies agree with the final ones within 2% and are used for the row with whole numbers of 32 bits. An earlier start was stopped after one round. One of three readings of today's pool was −371 mJ, because the machine was busy before it.

Two more numbers check it. The system books the energy of a process's own work on the processor, and it also keeps, for each group of processes, the energy the engine spent for it (`coalition_info_resource_usage`). That last counter is undocumented; it was found by watching which one moves when the engine works, and it needs no password. The two together are lower than the whole machine, by about 40% for the pool and for the loaded engine, since memory, the power supply and everything else count only for the machine. The order of the rows is the same both ways.

The hypothesis says `khipu run small.kp`. Since `khipu run` now starts a project, the command is `khipu small.kp`.
