# Experiment 23 — adaptive thresholds

**Verdict: there is something to find for two numbers of four, and no controller was built.** The compile threshold and the number of tasks have no single value that suits every workload. In both cases the measurements point at something cheaper than a controller. One fixed number changed because of the sweep: a function now compiles after 1,024 calls, not 64.

## Context

From "Experimental" in ROADMAP.md:

> Adaptive thresholds instead of magic constants: the 64 calls before a function compiles, the size of a task chunk and when an idle worker is woken are today fixed numbers chosen by hand. Replace them with a feedback controller that measures energy × delay (joules times seconds, from `powermetrics` on macOS and RAPL on Linux) and moves each knob toward the minimum while the program runs. Experiment: sweep each constant by hand across `parallel`, `sieve` and the HTTP examples and record energy × delay; if the best value differs by more than 2× between workloads, a controller has something to find, and the thesis needs it to beat every fixed value on the mixed run.

## Hypothesis, written before the first measurement

- Four numbers are swept: the calls before a function compiles (64), the worker threads (one for each core), the tasks a fixed amount of work is cut into, and the smallest number of new objects before a collection (32,768).
- The measure is energy times time for the whole process.
- The best value of a workload is the one with the lowest median. Values whose range overlaps the best one's count as equally good, so a workload has a band of best values.
- A controller has something to find for a number only if two workloads have bands more than 2 times apart, with no value in both, **and** the best single fixed value costs one of them more than 1.1 times its own best. The first half is the roadmap's threshold. The second keeps a difference nobody would notice from counting.
- If a number passes, a controller has to beat every fixed value on the workloads run together.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| os | macOS 27.2.1 |
| base | `main` at 0376066 with `23-adaptive-thresholds/knobs.patch`, which reads three of the numbers from the environment |

`powermetrics` needs an administrator, so the energy is what the operating system accounts to the process, `ri_energy_nj` of `proc_pid_rusage`, read by `energy.c` after the process ends and before it is reaped. Each figure is the median of 7 runs, the values taken in turn, with nothing else running from this work.

```
git apply experiments/23-adaptive-thresholds/knobs.patch && cargo build --release
python3 experiments/23-adaptive-thresholds/sweep.py calls 7
python3 experiments/23-adaptive-thresholds/sweep.py more-calls 7
python3 experiments/23-adaptive-thresholds/sweep.py workers 7
python3 experiments/23-adaptive-thresholds/sweep.py chunks 7
python3 experiments/23-adaptive-thresholds/sweep.py gc 7
python3 experiments/23-adaptive-thresholds/memory.py
```

`sieve` and the HTTP server were left out. `sieve` has one loop and no functions, so none of the four numbers reaches it, and a server that waits for a client has no end to its delay. Programs that do reach the numbers were written instead: one with 300 small functions, which `sweep.py` generates, `chunks.kp`, `keep.kp`, `drop.kp` and `cycles.kp`.

## Results

Energy times time against the best value of the row. Bold values overlap the best one's range.

### Calls before a function compiles, today 64

| | 64 | 1,024 | 4,096 | 16,384 | 65,536 | 262,144 | 1,000,000 |
|---|---|---|---|---|---|---|---|
| `fib(22)` | **1.01** | **1.00** | **1.02** | **1.14** | 1.41 | 1.43 | 1.46 |
| `fib(26)` | **1.02** | **1.00** | **1.02** | **1.13** | 1.62 | 4.12 | 6.14 |
| `fib(32)` | **1.01** | **1.00** | **1.03** | **1.04** | 1.14 | 1.59 | 3.82 |
| `calls`, 3 million | **1.10** | **1.05** | **1.05** | **1.06** | **1.00** | **1.10** | **1.06** |
| 300 functions, 1,000 calls each | 6.16 | **1.01** | **1.00** | **1.00** | **1.01** | **1.01** | **1.03** |
| 300 functions, 20,000 calls each | 2.10 | 2.03 | 1.87 | 1.31 | **1.01** | **1.00** | **1.01** |

The values above 1,024 were added after a first sweep, which jumped from there to 1,000,000. That sweep had two more programs: `fib(18)` does not care, and 300 functions with 100 calls each are 17 times worse at 64 than at 256 and above, 24.9 ms against 6.3.

### Worker threads, today 10

| | 1 | 2 | 4 | 6 | 8 | 10 | 14 |
|---|---|---|---|---|---|---|---|
| 8 tasks, 40 million turns together | 7.47 | 3.95 | 2.28 | 1.99 | **1.01** | **1.00** | **1.05** |
| 64 tasks, 400 million turns | 12.86 | 6.54 | 3.52 | 2.00 | 1.27 | **1.02** | **1.00** |
| 2,000 tasks, 40,000 turns | 1.29 | **1.00** | **1.27** | **1.35** | **1.42** | 1.51 | 1.60 |
| `parallel` at its small size | **1.00** | **1.26** | **1.67** | **1.91** | 2.26 | 2.29 | 2.27 |

### Tasks for the same work

| | 1 | 2 | 4 | 8 | 16 | 64 | 512 | 4,096 |
|---|---|---|---|---|---|---|---|---|
| 400,000 turns | **1.00** | **1.60** | **2.21** | 3.27 | 3.96 | 4.11 | 15.34 | 561.78 |
| 40 million turns | 8.83 | 4.69 | 2.69 | **1.22** | **1.18** | **1.00** | **1.19** | 11.16 |
| 400 million turns | 13.33 | 6.74 | 3.66 | 1.33 | 1.32 | 1.08 | **1.00** | 1.27 |

### New objects before a collection, today 32,768

| | 2,048 | 8,192 | 32,768 | 131,072 | 524,288 | 2,097,152 |
|---|---|---|---|---|---|---|
| `records` | **1.02** | **1.01** | **1.04** | **1.04** | **1.00** | **1.03** |
| `keep`, 400,000 records kept | 1.91 | 2.33 | 2.81 | 3.58 | **1.00** | **1.01** |
| `drop`, 2 million records dropped | 1.32 | **1.11** | **1.04** | **1.00** | **1.05** | **1.01** |
| `cycles`, 400,000 lists that hold themselves | 1.92 | 1.81 | 1.81 | 1.94 | 1.95 | **1.00** |

Peak memory in MB, the median of 3 runs. `worker-cycles` makes the same garbage in 40 tasks:

| | 32,768 | 131,072 | 524,288 | 2,097,152 |
|---|---|---|---|---|
| `keep` | 94 | 96 | 66 | 66 |
| `drop` | 8 | 8 | 8 | 8 |
| `cycles` | 15 | 41 | 115 | 125 |
| `worker-cycles` | 159 | 572 | 1,408 | 1,411 |

## The rule applied

| Number | Bands more than 2 times apart | Best fixed value | It costs at worst | Something to find |
|---|---|---|---|---|
| calls before compiling | yes, up to 16,384 and from 65,536 | 16,384 | 1.31 | **yes** |
| worker threads | no, up to 6 and from 10 | | | no |
| tasks for the same work | yes, up to 4 and only 512 | 8 | 3.27 | **yes** |
| objects before a collection | no, 2,097,152 is in every band | | | no |

## Why no controller

**Tasks.** The number is in the wrong unit. One task for every 800,000 turns gives 1, 51 and 512 tasks for the three rows, and each lies inside the row's band. That was worked out from the table afterwards and not measured on other work. It needs no feedback, only an estimate of the work, and Khipu does not cut loops into tasks by itself today: Experiment 12 decided against it.

**Calls.** Only one row wants a value above 16,384, and it wants the function never compiled. Those functions are tiny, and calling one in native code from a loop on the bytecode costs more than running its few instructions there. The number of calls is not what is wrong, the price of the call is. A controller would learn to avoid native code for them when the better answer is a cheaper way in.

**Workers.** By the letter there is nothing to find, because 6 and 10 are less than 2 times apart. The cost is there all the same: starting ten threads for work of 10 ms uses 138 mJ where one thread uses 54, for 1.3 ms less waiting. Not starting a worker before there is a job for it would be the direct answer.

**Collections.** 2,097,152 looks like a free gain until memory is measured. Garbage in cycles then waits for 64 times as many new objects before its collection, in every worker, and a program that peaked at 159 MB peaks at 1.4 GB. The number stays.

The second half of the thesis, a controller that beats every fixed value on a mixed run, is therefore not tested. The roadmap's box stays open.

## What changed

`CALLS_BEFORE_COMPILING` goes from 64 to 1,024. Every row is at its best there except the last, which is as bad as before, and a program with many functions called a few hundred times no longer pays for compiling them: 40.2 to 15.0 ms, and 24.9 to 6.1 ms. A function with a loop still compiles at its first call. The unit tests keep 64, so that the programs in them still reach native code.

## What this does not show

- Only this machine. The energy is an estimate the system makes, not a meter.
- A function with a long body and no loop pays more for each of the 960 extra calls on the bytecode than the small ones here. At a microsecond more for each call that is a millisecond, once.
- `keep` is slower at 131,072 than at 32,768. Why was not looked into.
- The programs written for this are extreme on purpose.

## What would come next

A cheaper call into native code, then this sweep again. If the last row of the first table then agrees with the others, the compile threshold has one good value and drops out as well.
