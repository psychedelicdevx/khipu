# Experiment 15 — the GPU is the scheduler

## Context

First pass on "The GPU is the scheduler" in Experimental phase 4 of ROADMAP.md:

> The GPU is the scheduler: run the bytecode VM itself on the GPU, one GPU thread per Khipu task, with the `pack` graph as the flat memory a GPU wants and channels as atomic queues in device memory. [...] Experiment: a cut-down VM in WGSL that runs only numbers, bools, lists and channels; `spawn` 100 000 tasks that each do 1 000 iterations and compare against the thread pool. Under 10× kills it, since the transfer and divergence costs only grow from there.

## Hypothesis and threshold, written before anything was measured

The bet: 100,000 spawned tasks of 1,000 iterations each run at least 10× faster on a bytecode VM on the GPU than on the CPU thread pool.

- The program is `crunch`, the function of `benchmarks/concurrency/parallel.kp`, with 1,000 iterations and 100,000 tasks: one `spawn` a task, one `send` a task, and the main program receives and sums them.
- The CPU side is what Khipu does with that program today: the thread pool, with loops in native code. The same program with every loop on the bytecode is measured beside it and does not decide.
- The GPU side counts the whole program from its first statement to its last: the main program's own `spawn` and `receive` calls, upload, every round and read-back. Opening the device and compiling the pipeline happen once per process and are given on their own.
- The answers have to be the ones Khipu gives, bit for bit. The number format that gives them is the one that decides; `f32` and pairs of `f32` are measured to see what exactness costs.
- 10× or more on that row is a yes. Anything less is a no. The other programs and sizes say where the answer changes, and do not change it.

## Verdict

Yes by the threshold above, and the reason is mostly not the GPU. `crunch` takes 2,859 ms on the thread pool and 73 ms on the GPU, 39× faster, with all 100,000 answers identical bit for bit.

About nine tenths of the thread pool's time is `spawn` copying every global of the program, the whole standard library included, into each task. A build that copies only the globals a task can reach runs the same program on the same thread pool in 314 ms. Against that the GPU is 4.4× faster, which is under the threshold. Against the same work written as 100 tasks instead of 100,000 it is 1.5× faster.

So the item is confirmed against Khipu as it is today, and would not be confirmed after a fix to `pack` that is worth making anyway. The fix comes first.

## What was built

A side project outside the repository, about 2,000 lines, that links Khipu as a library and wgpu 31.0.1 for the device. It parses, checks and compiles a normal `.kp` file with the repository's own compiler and runs the main program in the ordinary interpreter. Only `spawn`, `send` and `receive` are replaced. It is not kept in this repository.

**From bytecode to the device.** The first `spawn` of a function translates its `Code`, and that of every function it can call or spawn, into a table of four words an instruction. The compiler balances the stack, so the depth at each instruction is known, and the translation turns stack positions into registers. The loop of `crunch` becomes six instructions:

```
  2 jnlt    8 r2 1000
  3 mul     4 r2 r0
  4 add     3 r1 r4
  5 rem     1 r3 1000003
  6 add     2 r2 1
  7 jmp     2
```

A number, bool, channel or function held by a global is read once and becomes a constant; a later `spawn` that finds it changed is refused. A string, a record, a struct, a closure that captures, or a call to anything but `len`, `push`, `range`, `send`, `receive` and `spawn` is refused with the reason, before anything runs.

**The VM.** One WGSL compute shader. A GPU thread takes one task, loads its registers, runs up to a budget of 16,384 instructions and puts the task back on the queue if it has not finished. Values carry a tag, so `1 + true` or an index out of range stops the task, and the error names the line in the Khipu source.

**Scheduling.** Each round, the tasks still alive are packed together in a queue in device memory and the next round is sized from its length on the device, without asking the CPU. `spawn` inside a task takes a free slot with one atomic add and the new task starts in the next round.

**Channels.** A channel is a ring in device memory with an atomic head and tail. WGSL has no ordering between different addresses within one dispatch, so an item sent in one round can be received from the next. A task that finds nothing to receive, or no room to send, gives up its thread until then. If a round moves no task at all, that is a deadlock and is reported.

**Numbers.** Three versions of the arithmetic, same VM:

- `f32`, what the hardware has.
- A pair of `f32`, about 48 bits. wgpu compiles for Metal with fast math on, which cancels the error terms the method depends on, so each step goes through an integer the compiler cannot see through.
- `f64` in software, on 64-bit integers, rounded as IEEE says, for `+ - * / %` and comparisons.

The last was checked against the CPU on 4.2 million pairs of numbers, which include infinities, subnormals, both zeros, near-equal pairs and random bit patterns: 25,165,824 results and no difference. NaN counts as equal to NaN.

## How it was measured

| | |
|---|---|
| date | 2026-12-23 |
| cpu and gpu | Apple M5, 4 + 6 CPU cores, 10 GPU cores, 16 GB |
| os | macOS 27.2.1 |
| base | `main` at 0376066 |

Both sides run in one process from the same source file, interleaved, seven runs each after one that is not counted. The time is that of the whole main program. Tables give the median and the range. Other work was kept off the machine by a lock while a measurement ran.

```
gpuvm selftest
gpuvm kp/crunch.kp native bytecode f64 pair f32 --runs 7
gpuvm kp/crunch.kp lean f64 --runs 7
gpuvm kp/crunch_chunked.kp native bytecode --runs 7
gpuvm direct 100000 1000 7
```

`native` is the thread pool with loops in native code, `bytecode` the same with the native tier off, and `lean` the thread pool with the smaller `pack`. After each program the received values of every way are sorted and compared bit for bit with those of the first.

The deciding pair was checked a second way, as whole processes under `time`, seven of each in turn: the shipped `khipu` 3.18 to 3.34 s, the GPU program 0.09 to 0.10 s with opening the device included, the same sum printed.

## The deciding row, and the other programs

100,000 tasks. `crunch` and `logistic` do 1,000 iterations each. `collatz` counts the steps from the task's number down to 1, from 0 to 350. `lists` builds a list of 100 numbers with `push`, sums it in place and adds it up.

| Program | Thread pool, native | Thread pool, bytecode | GPU, `f64` | Native / GPU |
|---|---|---|---|---|
| **`crunch`** | **2,859 ms** (2,810–2,998) | 3,158 ms (3,037–3,327) | **73.3 ms** (72.9–75.2) | **39×** |
| `logistic` | 2,873 ms (2,794–3,021) | 3,117 ms (2,968–3,210) | 74.2 ms (73.8–74.7) | 39× |
| `collatz` | 2,817 ms (2,809–2,895) | 2,772 ms (2,738–2,802) | 34.6 ms (34.1–35.1) | 81× |
| `lists` | 2,873 ms (2,793–2,981) | 2,861 ms (2,785–2,933) | 42.8 ms (37.9–55.9) | 67× |

Every value on every row is identical to the thread pool's, 100,000 of 100,000.

Four programs with very different work take the same 2.8 seconds on the thread pool. That is what pointed at `spawn`.

## Where the thread pool's time goes

`crunch` with one iteration instead of 1,000 still takes 2.9 s of the shipped binary's 3.3. A profile shows the workers waiting and the main program in `pack`: allocation, hashing and copying. `pack` follows the function to its globals and copies all of them, names included, and `unpack` builds them again in the worker.

`lean` is a 50-line change that packs only the globals the function's code can reach. It is a measurement, not a patch to merge: it does not follow a function handed over as an argument.

| Program | Thread pool | Thread pool, `lean` | GPU, `f64` | `lean` / GPU |
|---|---|---|---|---|
| `crunch` | 2,859 ms | 314 ms (277–318) | 72.1 ms (71.8–73.2) | 4.4× |
| `logistic` | 2,873 ms | 332 ms (330–333) | 73.0 ms (70.9–73.2) | 4.5× |
| `collatz` | 2,817 ms | 316 ms (311–322) | 33.5 ms (32.8–33.8) | 9.4× |
| `lists` | 2,873 ms | 334 ms (330–350) | 35.3 ms (35.2–35.7) | 9.5× |

The first column is from the table before; `lean` and the GPU were interleaved with each other. None of the four reaches 10×.

The other way to pay less for `spawn` needs no change to Khipu: 100 tasks that each loop over 1,000 seeds and send the same 100,000 results.

| Program | 100 tasks, native | 100 tasks, bytecode | GPU, 100,000 tasks |
|---|---|---|---|
| `crunch` | 110 ms (105–113) | 640 ms (607–653) | 73.3 ms |
| `logistic` | 73.1 ms (71.8–73.4) | 542 ms (514–548) | 74.2 ms |
| `collatz` | 66.2 ms (64.3–67.9) | 93.9 ms (92.3–106.2) | 34.6 ms |

These two sides were not interleaved. On `logistic` the CPU cores and the GPU are level.

## Transfer, set-up and compile time

For `crunch` with `f64`, one run of 73.3 ms is about 7.7 ms of main program (100,000 calls each of `spawn` and `receive`), 1.4 ms of upload (6.8 MB), 63.4 ms on the device and 0.8 ms of read-back. Transfer is small because the CPU and GPU share memory here; a card on a bus would pay more.

Once per process, not in the tables: opening the device takes 11 to 47 ms, with one reading of 77, and building the pipelines about 4 ms when macOS has the shader in its cache. The first time a shader is ever seen it takes 145 ms for `crunch` and up to 375 ms for a program with lists, calls and channels. The very first run of `crunch` took 220 ms plus 11 to open the device, which is still 12× under the thread pool.

## What exactness costs

| | `crunch` | equal | `logistic` | equal | `collatz` | equal |
|---|---|---|---|---|---|---|
| VM, `f32` | 35.3 ms | 16,578 | 37.2 ms | 0 | not run | |
| VM, pair | 41.0 ms | 100,000 | 40.7 ms | 0 | 18.3 ms | 100,000 |
| VM, `f64` | 73.3 ms | 100,000 | 74.2 ms | 100,000 | 34.6 ms | 100,000 |
| Direct shader, `f32` | 2.1 ms | 17,007 | 1.9 ms | 0 | 0.3 ms | 99,945 |
| Direct shader, pair | 5.6 ms | 100,000 | 3.3 ms | 0 | 2.2 ms | 100,000 |
| Direct shader, `f64` | 23.9 ms | 100,000 | 24.8 ms | 100,000 | 5.9 ms | 100,000 |

The direct shaders are the three functions written by hand in WGSL with the same arithmetic, timed without a main program, so they are the ceiling for a compiler from Khipu to shaders.

- `f32` is not Khipu. In `crunch` the products pass 2^24 and five answers in six are wrong, by 25 at the median and 257 at worst.
- A pair is exact while every number is whole and below about 2^48, and wrong as soon as there is a fraction to round differently. `logistic` is chaotic, so its error grows to the size of the answer: 0.3 at the median, on a value between 0 and 1.
- `f64` in software costs twice an `f32` in the VM, because most of the time goes to interpreting. In a direct shader it costs 11 to 17 times.
- The VM takes 2.7× the direct shader's time on the device for `crunch` with `f64`, and 12× with `f32`.

## Divergence

Threads in a group of 32 run one instruction at a time between them. Four functions of 1,000 iterations each, 25,000 tasks of each, the same tasks spawned in two orders:

| Order of the spawns | `f64` | pair | `f32` |
|---|---|---|---|
| one function after another | 79.0 ms (77.9–83.8) | 51.7 ms | 42.8 ms |
| the four in turn | 168 ms (168–169) | 90.2 ms | 64.4 ms |

2.1× slower for the order of four lines in the main program. A scheduler that sorts its queue by function would get this back; it was not built.

`collatz` diverges by length. A smaller budget sends the finished tasks away sooner and packs the rest: 23.0 ms with 4,096 instructions a round, 19.6 ms with 256 (ranges 22.9–23.2 and 19.4–20.2). `crunch`, which gains nothing from it, goes from 61.8 to 63.4 ms. These ran without the thread pool in between, and the GPU is then about 15% faster than in the first table, presumably because its clock has no time to drop.

## Sizes

`crunch`, 1,000 iterations, by number of tasks:

| Tasks | Thread pool | GPU, `f64` | |
|---|---|---|---|
| 1 | 0.51 ms | 5.97 ms | 0.1× |
| 10 | 1.08 ms | 4.14 ms | 0.3× |
| 100 | 3.27 ms | 3.46 ms | level |
| 1,000 | 29.2 ms | 7.34 ms | 4.0× |
| 10,000 | 294 ms | 18.1 ms | 16× |
| 100,000 | 2,859 ms | 73.3 ms | 39× |
| 1,000,000 | not run | 608 ms | |

`crunch`, 10,000 tasks, by iterations. The last column divides by the GPU runs interleaved with `lean`, which agree with those shown except at 1,000 iterations, where they took 8.0 ms (7.7–17.8). The GPU's clock seems to follow what ran just before it, and work this short shows it:

| Iterations | Thread pool | `lean` | GPU, `f64` | Pool / GPU | `lean` / GPU |
|---|---|---|---|---|---|
| 1 | 283 ms | 30.8 ms | 2.46 ms | 115× | 12× |
| 100 | 295 ms | 31.9 ms | 5.12 ms | 58× | 6.0× |
| 1,000 | 287 ms | 27.9 ms | 17.8 ms | 16× | 3.5× |
| 10,000 | 329 ms | 86.0 ms | 71.3 ms | 4.6× | 1.2× |
| 100,000 | 898 ms | 812 ms | 603 ms | 1.5× | 1.3× |

The more work a task has, the smaller the gain. Doing the arithmetic, the GPU is about 1.3 to 1.5 times the ten CPU cores; starting tasks is where it is far ahead.

## Channels and tasks that spawn tasks

`pingpong` runs pairs of tasks that pass a number back and forth 100 times. `tree` starts one task, which splits its range and spawns until 4,096 tasks each have one number to do 1,000 iterations with.

| Program | Thread pool | `lean` | GPU, `f64` |
|---|---|---|---|
| `pingpong`, 1 pair | 1.11 ms | not run | 4.98 ms |
| `pingpong`, 10 pairs | 5.99 ms (3.8–7.0) | not run | 5.12 ms |
| `pingpong`, 1,000 pairs | 410 ms (359–639) | 409 ms (367–426) | 15.7 ms (14.2–32.2) |
| `tree`, 4,096 leaves | 358 ms (275–632) | 37.5 ms (30.8–45.4) | 59.4 ms (59.0–59.8) |
| `tree`, 65,536 leaves | did not finish in 100 s | 537 ms (487–583) | 130 ms (129–130) |

A message costs one round, about 25 µs with one pair and 75 µs with a thousand, whether one task is waiting for it or all of them. So a single conversation is slower on the GPU and a thousand at once are 26× faster, and `lean` does not change that one: there the cost is waking a thread for each message.

A tree is the shape rounds suit least. The first rounds have one, two, four tasks, and each round lasts as long as its longest task. At 4,096 leaves the `lean` thread pool wins.

## What this does not show

- Only this machine. The shader is WGSL and should run through Vulkan on Linux, where `f64` may exist in hardware at a fraction of the speed and memory is not shared. Neither was tried.
- Only what the VM can hold. Strings, records, structs, closures that capture and every host call are refused. A program that touches one of them in a task gains nothing.
- Channels are bounded here, 16 items for one passed as an argument and twice the task count for one held by a global. Khipu's are not, so a program that relies on that would report a deadlock.
- A task has a fixed 4 KB for its lists, and nothing in it is freed until every spawned task has ended.
- The order results arrive in differs from the thread pool's, which has no fixed order either.
- The screen shares the GPU. Rounds here stay far below the time at which the system stops a program, but what the desktop feels while they run was not looked at.

## What would come next

1. `pack` should copy only what a task can reach. The same program gets 9× faster on every machine, and no program has to change. It also fixes memory: 16,384 pending tasks of `tree` took 3.1 GB, about 190 KB a task.
2. Measure this experiment again after that. On these numbers `crunch` would be at 4.4× and the item would be closed by its own rule.
3. If it is still worth pursuing, the ceiling is in compiling a task's function to a shader rather than interpreting it, 24 ms against 63 on the device, with `f64` in software, and in sorting the queue by function.

Khipu itself is unchanged by this experiment. The measurements used a private copy with three additions: a way to replace a built-in function, a switch for the native tier, and `lean`.
