# Experiment 49 — an allocator of our own

**Verdict: no, and it is not merged.** The threshold was met once, by the first version. The last one is under it: 1.16× on `main` at 4072796, where 1.25× was asked. The code would have been 1,039 lines with 47 `unsafe` blocks in the one place where a mistake damages everything, for macOS alone, while servers mostly run on Linux. A review late in the work still found two faults, one where a write into a freed block could make the next allocation return any address, and one, brought in by a repair, that lost blocks when a thread ended. Both were cured. And a finished allocator, `mimalloc`, was as good in the first comparison, 1.29× against the 1.30× of the first version, and works on Linux too. So the next question is that one, below.

*What follows was written while the code was on its branch, so "what is here" means that branch and `src/heap.rs` and `tests/heap.rs` are files of it.*

**What it reached.** Against `main` with experiment 43, the median of the eight programs was 1.30× faster, where 1.25× was asked, no benchmark of the suite was slower beyond the noise, and peak memory was within 1.10×. That was a first version, and it had a fault these measurements could not show: programs that make many blocks on all cores took up to 3.8 times as long as on `main`. The second version, which is what is here, made those 1.2 to 1.9× faster than `main`, and `churn` is 1.7× faster in the end.

Meanwhile `main` had become faster itself at making text and JSON. From then on no run of what was on the branch reached 1.25× again: 1.23× on four versions of `main` and 1.19× on c714717. Then a review asked for checks that notice when memory is written after it was freed, which cost about 3%. With them the median is **1.16×** on 4072796: programs that make text gain 1.14 to 1.59×, a request on the server 1.18×, and programs that mostly walk through records 1.03 to 1.11×. On Linux nothing changes.

## Context

Khipu takes memory from the system for every string, record, struct instance and list. On macOS a pair of `malloc` and `free` costs 15 to 30 ns, by what is known of it, and takes a lock.

Three earlier experiments met this cost and went around it. Experiment 10 found the allocator to be the one memory cost worth going after. Experiment 5 took it out of `strings` by giving a dead string's buffer to the next one. Experiment 27 put mimalloc under the HTTP server: 1.08 to 1.15× less processor time for a request, and more memory at the peak. It was set aside, because it is a crate written in C and because the suite was not run with it.

The question here is whether an allocator written for Khipu, with no new crate, makes every program that builds values faster at once: size classes, free lists for each thread, and memory taken from the system in large pieces, set with `#[global_allocator]`.

## Hypothesis and threshold, written before anything was measured

**Programs that stay on the bytecode and build values.** Eight numbers: the time of the whole process for `tree`, `inventory`, `words` and `json` from experiment 28 and `page`, `slugs` and `table` from experiment 43, and the processor time of a request for `/json` on `benchmarks/http/server.kp` under 32 connections, measured as experiment 27 did.

The thesis stands if all three lines hold against `main`:

1. **Speed.** The median of the eight ratios is at least **1.25×**.
2. **No loss.** No benchmark of the suite at its sustained size is slower than **1.03×** the time of `main`. The machine is shared, so a benchmark over that line is measured again, beside a copy of `main`.
3. **Memory.** The peak of each of the seven programs, of each benchmark of the suite and of the server under load is at most **1.10×** that of `main`.

**The ceiling comes first.** Two things are taken before anything is built to last:

- how many blocks each program takes and gives back, and how much of its time a sampler finds in the allocator;
- the time of the same programs with allocators that are as fast as possible and not fit for use: one that only moves a pointer and never frees, and one that keeps free lists for each thread and never gives anything back.

The ceiling is, for each program, the best time of any of these. If the median of the eight is under 1.25×, no allocator can pass, and the experiment stops there.

**Cheaper ways** are looked at with the same numbers: free lists only for the few sizes that records and strings take, and fewer allocations in the hottest places.

**A second rule, written after a review and before its changes were measured.** The review found that in the shipped build a block freed twice, or one word written into a freed block, let a later allocation return any address. Links between free blocks are now to be checked, always, and that costs time. Against the `main` it is based on, the branch lands only if all of these hold:

- the median of the eight is at least 1.15×, and `churn` is at least 1.5× faster;
- peak memory is at most 1.10×, and nothing in the suite is slower beyond its spread;
- a double free, a write into a freed block and an overflow into a freed neighbour end the program or do no harm.

No check is weakened to reach a number, and the cost of each is given by itself.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24 |
| base | the ceiling on `main` at b7bf7c5; the verdict on 3b97169, which has experiment 43; again on 58f4e66, which has 42, and on 5db661c, d50bb40, 677b3c5, c714717, 4461b6e and 4072796 |
| cpu, os | Apple M5, 10 cores, 16 GB, macOS 27.2 |
| rust | 1.100.0, release build of the repository |

```
E=experiments/49-own-allocator
python3 $E/measure.py share main
python3 $E/measure.py programs 11 main,again,own
python3 $E/measure.py serve 7 main,again,own /json /hello
python3 $E/measure.py suite 9 main,again,own
python3 $E/measure.py watch own,main 120 3
cargo test --release --test heap
cargo test --features checked-heap
```

`again` is a copy of `main`. The builds take turns, each round starts with another one, and one round before the first is not counted. Tables give the median and the range. Memory is the peak of resident memory. A lock kept other heavy work off the machine while times were taken.

## The ceiling

**What the allocator costs.** A pair of `malloc` and `free` in a loop takes 10 to 14 ns for blocks of 16 to 512 bytes. With a list of free blocks for each thread it takes 1.3 ns. Part of the difference is that `free` on macOS reads the clock now and then: `mach_absolute_time`, called from `libsystem_malloc`, was 11% of `slugs`.

What each program does with blocks, and the share of its samples that were in the system's allocator:

| | Blocks made | Of 16 bytes or less | Over 1 KB | In the allocator |
|---|---|---|---|---|
| `tree` | 1,967,176 | 0% | 117 | 11% |
| `inventory` | 12,658 | 8% | 49 | 0% |
| `words` | 1,733,065 | 33% | 1,567 | 9% |
| `json` | 9,134,449 | 50% | 217 | 50% |
| `page` | 6,795,740 | 52% | 631 | 44% |
| `slugs` | 4,927,349 | 39% | 86 | 50% |
| `table` | 5,383,437 | 47% | 112 | 34% |

For `slugs` the clock is counted in. Almost no block is over 1 KB. A request for `/json` makes 39 blocks.

**The best that could come of it.** Seven rounds against `main`. `bump` only moves a pointer and never frees. `lists` has a list for each size and thread and never gives memory back, neither to the system nor to another thread. `mimalloc` was already on this machine from experiment 27 and stands for a finished allocator.

| | `bump` | `lists` | `mimalloc` |
|---|---|---|---|
| `tree` | 1.09× | 1.10× | 1.07× |
| `inventory` | 1.02× | 0.97× | 1.00× |
| `words` | 1.08× | 1.10× | 1.10× |
| `json` | 1.20× | 1.57× | 1.50× |
| `page` | 1.51× | 1.69× | 1.61× |
| `slugs` | 1.51× | 1.67× | 1.59× |
| `table` | 1.33× | 1.47× | 1.36× |
| `/json`, a request | not run | 1.24× | 1.21× |
| **median of the eight** | | **1.36×** | **1.29×** |

`bump` is slower than `lists`, since memory that is never used again is never in a cache. By the rule above the ceiling is 1.36×, over the 1.25×, so the allocator was built. The gain is not everywhere, as the idea hoped. It is in programs that make text, and small in those that walk through records.

The same table shows the danger. On the server `lists` takes 39 MB where `main` takes 15, and `mimalloc` 31.

## What was built

`src/heap.rs`, one file of 1039 lines, of which about 110 are the checked mode. No new crate.

- **Sizes.** Blocks of up to 1 KB come in 20 sizes: steps of 16 bytes up to 128, then four steps for each doubling. Larger blocks, and those with an alignment over 16, go to the system as before, so a long list or string still grows in place there. Growing a small block within its size does nothing, and otherwise it moves.
- **A thread's lists.** Each thread has a list of free blocks for each size. Taking and giving a block is a few instructions and no lock. A list may hold 4 blocks at first and doubles each time it runs empty or full, up to 8 KB, so a thread that does little holds little. One that goes on running empty or full may make its lists longer still, by 128 KB in all.
- **Whole batches.** Half of what an 8 KB list holds is a batch. Up to 16 batches of a size wait in a common place, and a thread gives or takes one as a single pointer under a lock. A block freed by another thread than the one that took it is an ordinary case: it goes into the list of the thread that frees it, and from there on in a batch.
- **Shards.** Only when no batch waits, or there is no room for one more, does a thread go to the spans. Those of a size are shared out among eight shards with a lock each. All threads start with the first and move on only when they keep finding it taken. A block goes back to the shard its span belongs to.
- **Spans.** A shard cuts blocks from spans of 16 KB, one size each, whose header counts the blocks in use. A span with none in use is kept for any size. Up to 4 MB of such spans stay ready, and the memory of the others goes back to the system with `madvise`.
- **Early blocks.** The first 2 KB of each size come from spans that all sizes share. Without this an empty program took 1.16× the memory of `main`, a page for each size.
- **Threads that end** give all their blocks back. The lists are not in a `thread_local!` with a destructor, whose own memory may be gone while other destructors still free blocks. A thread that frees after its lists were given back gets new ones, and they are given back too.

**Only macOS.** Linux has another allocator, which is faster than this one's rival, and no Linux was at hand to measure. There, and on WebAssembly, the default stays. The file is not compiled at all.

**The checked mode.** `--features checked-heap` puts a tag with the size and alignment before each block and 16 known bytes after it, and fills what is freed with a pattern. The program ends with a message if a block is freed twice, freed with another size or address, written past its end, or written after it was freed and before it is used again. It is for tests, and it covers blocks that go to the system as well. The library's own tests use the heap as well, in both modes.

## How it was tested

- `tests/heap.rs`: 8 threads take, resize, free and pass on blocks of 1 byte to 40 KB with alignments up to 4 KB, and check every byte before a block is freed. It also fills 100 MB with blocks of one size, frees them on another thread and asks that 90 MB go back to the system. Then 4,000 threads end while destructors, with a key made before the heap's own and one after, still take and free blocks, 1,000 end with full lists that a destructor goes on using, and 2,000 more end while others hold what they made. Memory has to stay flat. Once with 160 million steps instead of 800,000.
- Wrong uses that have to end the program, each in a child: a block freed twice and a freed block written to, as shipped, and four more in the checked mode.
- In `threads_that_meet`, eight threads take 48-byte blocks by the 20,000 and free each other's, so that they spread over the shards.
- **Threads that ran a program and end.** Experiment 56 keeps the last texts that were read by index in a `thread_local!` with a destructor, which frees blocks while a thread ends. 1,200 threads run a program that reads eight texts by index, and end. Every answer is right and the checked mode finds nothing.
- All tests of the repository, 619 of the library and those of the programs and servers, on 4072796, as shipped and in the checked mode.
- The generated programs of experiments 31, 40, 41 and 44, 500 of each on 3b97169, 250 others on 5db661c, 340 others on c714717, and 340 more on 4072796 after the review, against `main`: once with the checked mode and once without. Every output is the same. Three programs of experiment 31 (12007, 12247 and 40143) were reported as different: they end while tasks still run, and the number in the warning about that changes from run to run, on `main` as well. Run 25 times with each build, their output and exit status never change.
- The server in the checked mode, 45 seconds with 100 connections: no fault.
- **Threads of a server that come and go.** A client opens 3,600 WebSockets one after the other, each with a thread of its own, sends a text and reads the answer by index. All 3,600 answers are right, as shipped and in the checked mode, which finds nothing. The server levels off at 7.6 MB, and at 6.5 on `main`.
- **Sixteen faults put in on purpose**, each run with and without the checked mode. The shipped build finds all sixteen: no lock when blocks go back, a guard that unlocks what it did not lock, a block that goes back under the lock of another shard, a batch handed out twice, a batch lost, a batch that is not cut off from the list, a thread that still points at its lists after they went back, sizes one step too small, empty spans never given back, a thread's lists lost when it ends, blocks over the end of a span, a span handed out twice, and four of the review: a link that is not checked, a head that is not compared, lists made anew for a thread that has some, and lists in use taken for empty. The first shows as a run that never ends. In the checked mode the unchecked link and head are not noticed, because its own checks come first. The third passed until `threads_that_meet` put threads on different shards, and the seventh until a test made its keys before the heap's own. The review's checks end the program for five of them in the shipped build, where before only a wrong value in the test gave them away.

## Measured on 3b97169, at 06:31

This is the run the verdict rests on. Time, 11 rounds; for a request processor time in µs, 7 rounds:

| | `main` | own | | a copy of `main` |
|---|---|---|---|---|
| `tree` | 224.7 (224.0–240.6) | 205.9 (203.9–218.5) | 1.09× | 1.00× |
| `inventory` | 221.8 (217.1–238.4) | 220.9 (213.2–230.5) | 1.00× | 0.99× |
| `words` | 191.7 (190.0–195.8) | 176.2 (173.3–198.2) | 1.09× | 0.99× |
| `json` | 226.2 (221.6–233.4) | 161.2 (160.2–163.7) | 1.40× | 1.00× |
| `page` | 143.6 (139.3–151.5) | 98.6 (97.5–102.7) | 1.46× | 1.00× |
| `slugs` | 121.3 (101.0–155.6) | 81.5 (72.5–100.5) | 1.49× | 1.02× |
| `table` | 155.3 (141.2–212.8) | 107.9 (104.8–139.5) | 1.44× | 1.06× |
| `/json`, a request | 22.94 (22.71–23.30) | 19.19 (19.04–19.28) | 1.20× | 1.00× |
| **median of the eight** | | | **1.30×** | 1.00× |

`slugs` and `table` were noisy in this run. Their instructions, which hardly depend on the load of the machine, fall by 1.64× and 1.47×. A request for `/hello` was 1.16× in an earlier run.

An earlier full run, before the early blocks, was disturbed on `words`, `json`, `page` and `slugs`, with ranges up to twice the lowest time, and the copy of `main` read 1.22× on `slugs`. Its median of the eight was 1.29×. It was taken again because of the ranges and because the build had changed.

**The suite**, 9 rounds: the slowest is `record_access`, 9.87 to 10.02 ms, 1.015× the time of `main`, with ranges that overlap; the copy of `main` lies up to 1.03× away. The median is 1.00×. The suite runs in native code and allocates little.

**Memory**, peak in MB:

| | `main` | own | |
|---|---|---|---|
| `json` | 10.67 | 8.36 | 0.78 |
| the other six programs | | | 0.99 to 1.03 |
| the suite, median | | | 1.05 |
| the suite, worst: `empty` | 3.41 (3.39–3.42) | 3.73 (3.72–3.75) | 1.09 |
| the server, 32 connections | 15.23 | 15.67 | 1.03 |

A small program takes about 0.3 MB more. The crude lists, which hold almost nothing back, already take 0.18 MB more than `main` for an empty program, though the memory it writes to is the same. That part is most likely code, since taking a block is now part of every function that does it. The rest is the common store.

## Measured on 58f4e66, at 08:50

`main` had moved, so the same was measured again on what it had become. A second rule was set for this run at 08:15 by the one who decides what goes into `main`, after 1.22× in processor cycles was known: it goes in if the median of the eight is at least 1.15×, nothing in the suite is slower beyond its spread, and memory stays within 1.10×. That is not the threshold of the experiment, which this run would have missed.

| | `main` | own | | a copy of `main` |
|---|---|---|---|---|
| `tree` | 246.5 (226.0–318.9) | 228.9 (206.5–345.1) | 1.08× | 1.06× |
| `inventory` | 238.9 (226.5–449.3) | 233.5 (216.6–304.5) | 1.02× | 0.99× |
| `words` | 203.9 (192.8–246.4) | 190.5 (178.1–192.0) | 1.07× | 1.00× |
| `json` | 80.6 (76.9–93.4) | 62.9 (61.9–75.2) | 1.28× | 1.03× |
| `page` | 152.3 (141.1–214.7) | 102.4 (96.7–161.4) | 1.49× | 1.01× |
| `slugs` | 113.3 (107.0–124.5) | 77.2 (76.5–83.0) | 1.47× | 0.97× |
| `table` | 167.9 (155.2–186.1) | 117.9 (115.3–153.6) | 1.42× | 1.02× |
| `/json`, a request | 23.18 (21.20–23.47) | 19.59 (18.92–20.63) | 1.18× | 1.00× |
| **median of the eight** | | | **1.23×** | 1.01× |

`json` itself went from 226 to 81 ms by experiment 42, and the allocator's part of what is left is smaller. Memory was 0.98 to 1.02 for the eight, 1.02 as the median of the suite, and 1.06 at worst, for `loop` and `struct_access`. `empty` was 1.04.

In the suite `globals` took 9.08 ms (7.53–11.83) for 8.01 (7.75–11.71). Its times fall in two groups in every build, near 8 and near 12. So it was taken again with 25 rounds on the next `main`: 7.97 ms for 8.07, and 8.04 for the copy of `main`. It is not slower.

`inventory` read 0.96× in the cycles of one run. It makes 12,658 blocks in 220 ms, so the allocator has no part in it. It runs 0.5% more instructions, 6 or 7 for each of its five million turns, which can only come from how the compiler laid out the interpreter's loop with the new code in it. In time it is not slower: 181.8 ms for 184.8 over 25 rounds on the next `main`, and 184.4 for the copy of `main`.

## Measured on 5db661c, at 09:24

`main` had moved once more, and this is the `main` the branch was merged with. 7 rounds, 5 for the request:

| | `main` | own | |
|---|---|---|---|
| `tree` | 187.6 (185.3–191.2) | 171.5 (169.9–172.5) | 1.09× |
| `inventory` | 185.7 (181.3–188.9) | 181.3 (178.9–184.0) | 1.02× |
| `words` | 172.4 (170.0–173.2) | 169.6 (168.9–174.1) | 1.02× |
| `json` | 78.8 (76.1–80.5) | 62.4 (61.7–62.8) | 1.26× |
| `page` | 108.7 (105.6–113.5) | 61.4 (60.9–64.4) | 1.77× |
| `slugs` | 77.5 (71.2–81.8) | 43.4 (42.6–43.6) | 1.79× |
| `table` | 113.3 (109.2–122.7) | 73.9 (73.6–74.3) | 1.53× |
| `/json`, a request | 23.21 (22.47–23.27) | 19.55 (19.49–19.65) | 1.19× |
| **median of the eight** | | | **1.23×** |

In the suite, 9 rounds, the slowest are `strings` and `globals` at 0.99×, with ranges that overlap, and the median is 1.00×. Memory is 0.98 to 1.04 for the eight, 1.04 as the median of the suite and 1.07 at worst, for `loop`.

## Where the first version failed

Everything above was measured with a first version that had one `pthread_mutex` for each size, with its spans behind it. It was fast in all of it, and it was wrong. `churn.kp`, 20,000 tasks that build, join and split texts on all workers, took 6.61 s for the 1.75 s of `main`, and 13.3 s of system time for 0.2. This was found while the branch was checked for `main`, after the verdict.

**Why the measurements did not show it.** Seven of the eight programs have one busy thread. The suite allocates little, and its only program on all cores, `parallel`, counts. The request to `/json` makes few blocks, and each thread frees what it made, so its own lists are enough. The stress test has eight threads, but it asks whether the blocks are right and not how long they take. Nothing asked for many blocks on all cores at once, which is what such an allocator is most likely to be bad at.

**What it was.** A text of many pieces makes far more blocks than the 8 KB a thread's list may hold, so nearly every 64th block went to the common store. In `churn.kp` the locks of two sizes, 16 and 48 bytes, were taken 2.5 and 2.7 million times.

| `churn.kp`, for each time a lock is taken | 16 bytes: waited | held | 48 bytes: waited | held |
|---|---|---|---|---|
| `os_unfair_lock` in place of the mutex | 12,846 ns | 753 ns | 2,539 ns | 465 ns |
| whole batches | 826 ns | 123 ns | 902 ns | 122 ns |

**What changed**, in this order:

1. `os_unfair_lock`. Less system time, but the threads still stood in line: 4.5 to 5.0 s.
2. **Whole batches.** Half a full list is cut off before the lock is taken and changes hands as one pointer. Up to 16 batches of a size wait to be taken, and no span is looked at: 1.6 to 1.8 s, next to 1.1 to 1.6 for `main`.
3. **Longer lists for a thread that keeps asking**, up to 128 KB more for a thread over all sizes. With 256 KB the two locks were taken 41,000 and 179,000 times, and it took 0.4 to 0.7 s, next to 1.6 to 1.9.
4. **Eight shards.** `large.kp`, 16 tasks that each hold megabytes of small texts, still took 1.7 to 2.3 s for 1.1 to 1.2. Its threads waited longest for the spans of the same two sizes. The spans of a size are now shared out among eight locks. A thread moves on to the next one only when it finds its own taken more than once in nine times. When one chance meeting was enough, the server took 1.09 to 1.19× the memory of `main`.

**On d50bb40, at 13:20**, which has experiments 48 and 58 too, 11 rounds, 5 for the server. Another rule was set for this after `churn.kp` was found: programs that allocate on all cores must not be slower than `main` beyond the spread. Time in ms, for the server µs of wall time for each request:

| | `main` | own | | system time, `main` | own | memory |
|---|---|---|---|---|---|---|
| `churn`, 20,000 tasks | 1109 (982–1237) | 585 (578–596) | 1.90× | 102 | 339 | 1.02 |
| `large`, 16 large tasks | 910 (878–1065) | 758 (753–767) | 1.20× | 36.8 | 546 | 1.01 |
| `passed`, one makes and another frees | 124 (113–138) | 77 (71–81) | 1.61× | 41.0 | 97 | 0.95 |
| `parallel` of the suite, short | 5.5 (5.1–5.8) | 4.8 (4.5–5.1) | 1.14× | 5.0 | 4.0 | 0.99 |
| `/json`, 1 connection | 19.5 (19.3–20.2) | 18.3 (18.2–18.7) | 1.06× | 5.2 | 5.1 | 1.01 |
| `/json`, 16 | 6.2 (6.1–6.2) | 5.9 (5.9–5.9) | 1.05× | 13.1 | 12.5 | 1.02 |
| `/json`, 256 | 5.8 (5.7–6.0) | 5.5 (5.5–6.0) | 1.04× | 14.2 | 14.1 | 1.05 |
| a page, 1 | 43.5 (43.1–44.0) | 34.6 (34.4–34.7) | 1.26× | 4.7 | 5.1 | 1.03 |
| a page, 16 | 10.8 (10.4–12.5) | 8.0 (7.8–8.1) | 1.35× | 15.1 | 14.5 | 0.99 |
| a page, 256 | 9.6 (8.8–11.2) | 6.8 (6.6–7.1) | 1.42× | 14.2 | 14.8 | 0.98 |

None is slower. With 256 KB of longer lists in place of 128, `churn` took 312 ms, but the server with 256 connections took 1.13× the memory of `main`, over the 1.10× allowed, so half of that was given up.

**The system time** in `churn`, `large` and `passed` comes from the lock: a thread that finds it taken waits in the kernel. In `large` it stays the same without `madvise` (0.21 to 0.39 s, and 0.20 to 0.32 as built), page faults are as many as on `main`, and with a lock that spins instead of waiting it falls to 0.05 to 0.07 s, while the program is no faster. Processor time as a whole is lower than on `main`, 5.8 to 6.6 s for 7.1 to 9.0. It depends on how many threads take blocks of one size at the same moment and not on how long a program has run, so a server does not gather it over days: on `/json` and on a page it is within 0.6 µs a request of `main`. A server whose requests each build megabytes of small texts on all cores would see it.

The eight programs on the same `main`, 9 rounds, 7 for the request:

| `tree` | `inventory` | `words` | `json` | `page` | `slugs` | `table` | `/json` | median |
|---|---|---|---|---|---|---|---|---|
| 1.11× | 1.03× | 1.07× | 1.27× | 1.63× | 1.69× | 1.50× | 1.18× | **1.23×** |

That is under the 1.25× the experiment asked of an older `main`, and over the 1.15× asked of a newer one. A copy of `main` read 0.97 to 1.01×. In the suite the slowest is `empty` at 0.97×, with ranges that overlap, and the median is 1.00×. Memory is 0.99 to 1.04 for the eight and 1.07 at worst in the suite, for `loop`.

**On newer versions of `main`** only a part was repeated: the eight programs with 9 rounds, 7 for the request, then `churn` and `/json` with 256 connections. 677b3c5, at 13:59, also has experiments 56 and 59. c714717 is from 16:58. Both are from before the review.

| | `tree` | `inventory` | `words` | `json` | `page` | `slugs` | `table` | `/json` | median | `churn` | `/json`, 256 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 677b3c5 | 1.06× | **0.97×** | 1.04× | 1.27× | 1.52× | 1.63× | 1.50× | 1.18× | 1.23× | 1.89× | 1.03× |
| c714717 | 1.11× | 1.03× | 1.08× | 1.28× | 1.56× | 1.62× | 1.46× | 1.10× | **1.19×** | 1.86× | 1.01× |

On c714717 `churn` takes 688 ms (674–704) for 1281 (1255–1423), with 260 ms of system time for 124. `/json` with 256 connections takes 6.88 µs (6.78–7.17) for 6.95 (6.87–7.25), with 1.05× the memory. Memory is 1.00 to 1.04 for the eight. `inventory` was slower once, 186.5 ms (183.4–188.7) for 181.2 (179.8–186.6), and faster in the builds before and after. A request read 1.10× in the last run and 1.18× in the three before, with a wider range (19.9–21.7 µs).

## After a review

An independent review of this branch found no data race and no broken promise of `GlobalAlloc`, and three things that had to change. All numbers here are against `main` at 4461b6e, before the last merge.

**Links that anyone could write.** A free block starts with the address of the next one. In the shipped build a block freed twice, or one word written into a freed block, made a later allocation return any address, shown with an array on the stack. Now:

- The link is multiplied by an odd number that is random for each process and mixed with the block's own address. Whoever follows it undoes that and asks that the result is a multiple of 16 and lies between the lowest and the highest region of this heap. Any other word turns into a number spread over all 64 bits, so one in billions passes. In a simulation of 720,000 damaged links, with single bits and bytes changed, zeros, plain addresses and the links of other blocks, none passed.
- A block that is at the head of its list cannot be freed again.
- Both end the program with one line on stderr, written without allocating.

This is less than asking for the header of the span, since a link that passes could still point into the middle of a block. That is left to chance, which is as rare as the rest, and saves reading the header each time.

What each step costs, as time over that of the version before the review, in two runs:

| | `tree` | `inventory` | `words` | `json` | `page` | `slugs` | `table` | `/json` | mean | median against `main` | `churn` against `main` |
|---|---|---|---|---|---|---|---|---|---|---|---|
| before | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 1.22×, 1.23× | 1.92×, 1.93× |
| links mixed | 0.98 | 0.99 | 0.95 | 1.08 | 1.05 | 1.00 | 1.08 | 1.00 | 1.02 | 1.17× | 1.81× |
| and checked | 0.99, 0.99 | 0.99, 0.99 | 1.02, 1.02 | 1.09, 1.10 | 1.05, 1.06 | 1.01, 1.01 | 1.06, 1.07 | 1.01, 1.00 | 1.03, 1.03 | 1.17×, 1.17× | 1.80×, 1.80× |
| and the head compared, on the fast path | 1.05, 1.03 | 0.98, 0.99 | 0.95, 0.97 | 1.09, 1.06 | 1.10, 1.12 | 1.18, 1.19 | 1.10, 1.09 | 1.01, 1.00 | 1.05, 1.05 | 1.17×, 1.19× | 1.79×, 1.79× |
| the same, with its message on the slow path | 1.02 | 0.99 | 1.04 | 1.07 | 1.05 | 1.03 | 1.07 | 1.01 | 1.04 | 1.18× | 1.78× |
| the same, with one multiplication for two | 0.91 | 0.98 | 1.06 | 1.12 | 1.04 | 1.02 | 1.08 | 1.01 | 1.03 | 1.22× | 1.77× |

So mixing the links costs about 2%, checking them 1%, and comparing the head nearly nothing once it no longer adds a call to every place that frees. `json`, `page` and `table` pay most, 4 to 12%. The 0.91 of `tree` is noise: that run was disturbed and its ranges are wide. The last line is what is here.

**The lists of ended threads were lost.** macOS lets go of a thread's data in the order in which the keys for it were made. If another library made a key before this heap took its first block, its destructor ran when the pointer to the thread's lists was already cleared but the lists were not yet given back. The heap then made new lists over them: 4,435 MB after 20,000 threads. An earlier version of this text said that keys before and after the heap's own were tested. They were not, because the heap is in use before `main` starts. Now the heap asks first whether the thread still has its lists, and the test makes its key before anything of Rust runs. The same program stays at 2.0 MB.

The first cure had a fault of its own, found by reading: the way that fetches new blocks took the lists it was given for empty, and lost what was in them or counted their room below zero. It takes from them first now. The test for that fails in all three builds without it, by 122 MB in a release build and by an overflow in the others.

**A limit on what a thread holds, tried and left out.** 1,000 threads that each used all sizes once and then sleep hold 257 MB, and 19 with the system's allocator. If the growth of all lists of a thread is paid from one budget, that is 169 MB with 128 KB for each thread and 108 with 64 KB. But with 64 KB `churn` is only 1.29× faster than `main`, for 1.79×. So it stays as it was.

**All of it, on `main` at 4072796**, 9 rounds, 7 for the server. This is what is here:

| | `main` | own | | a copy of `main` | memory |
|---|---|---|---|---|---|
| `tree` | 189.0 (184.6–194.7) | 169.5 (166.6–175.9) | 1.11× | 1.00× | 0.99 |
| `inventory` | 164.8 (161.9–166.3) | 160.7 (159.0–161.9) | 1.03× | 1.00× | 1.04 |
| `words` | 117.8 (115.9–123.1) | 103.7 (101.5–112.1) | 1.14× | 1.01× | 1.02 |
| `json` | 79.9 (77.7–81.9) | 70.2 (69.4–71.2) | 1.14× | 1.01× | 1.00 |
| `page` | 39.8 (38.1–41.2) | 25.4 (25.1–25.8) | 1.56× | 1.00× | 1.02 |
| `slugs` | 69.9 (66.5–73.6) | 43.9 (43.6–44.0) | 1.59× | 1.00× | 1.01 |
| `table` | 106.0 (103.5–121.6) | 73.7 (72.6–85.3) | 1.44× | 0.99× | 1.01 |
| `/json`, 32 connections, µs | 22.95 (22.89–23.06) | 19.40 (19.28–19.62) | 1.18× | 1.00× | 1.06 |
| **median of the eight** | | | **1.16×** | 1.00× | |
| `churn` | 1145 (1114–1243) | 672 (649–687) | 1.70× | 0.96× | 1.06 |
| `/json`, 256 connections, µs | 5.65 (5.60–5.91) | 5.44 (5.40–5.71) | 1.04× | 1.00× | 1.08 |

In the suite no benchmark is slower beyond its spread. `nested_loops` read 0.91× and `locals` 0.92× with ranges that overlap, in a run where the copy of `main` lay between 0.94 and 1.08×. Measured again with 25 rounds they are 1.02× and 1.00×. The median of the suite is 1.01×, and its worst peak of memory 1.07 times that of `main`, for `empty`.

So the second rule holds, with little to spare: 1.16× where 1.15× was asked, 1.70× for 1.5×, 1.08 for 1.10, and the three faults end the program. The first threshold, 1.25×, stays missed.

## Memory over time

**The server over time**, on 677b3c5, with three loads one after the other, two minutes each for the own allocator and 45 seconds each for `main`. Footprint in MB:

| | before | median under each load | most | at rest |
|---|---|---|---|---|
| `main` | 4.6 | 12.2, 12.2, 12.2 | 12.2 | 12.2 |
| own | 4.7 | 12.7, 12.7, 12.8 | 12.8 | 12.8 |

It does not grow over six minutes. An idle server held 0.6 MB more than on `main` there. On c714717 the two are level: 13.2 MB at rest for 13.4.

**After a peak**, `after.kp` builds 400,000 records, drops them and waits for a line. In MB of footprint, which is what macOS charges to a process:

| | `main` | own |
|---|---|---|
| at once | 77.3 | 54.4 |
| after a minute, ten minutes and an hour | 33.4 | 36.9 |

That was the first version, and in the first minute the machine ran short of memory. The second version on 677b3c5, on a machine that did not, for ten minutes:

| | `main` | own |
|---|---|---|
| after 5 seconds and a minute | 77.4 | 54.7 |
| after ten minutes | 57.3 | 54.7 |

So the own allocator gives memory back sooner, and `main` can give a little more of it once the system asks. The hour was not repeated for the second version.

**After a burst of threads** memory stays high. This was measured for experiment 60, whose server adds threads for waiting requests, with this heap merged in; it is one run with two bursts. The server goes from 20 to about 250 threads for 3 seconds, the extra threads end, and the numbers are from 40 seconds later:

| | idle before | after the first burst | after the second |
|---|---|---|---|
| footprint, MB | 8.2 | 36.2 | 33.6 |
| spans with blocks in use | 255 | 1,402 | 1,228 |
| spans kept ready, empty | 0 | 256 | 256 |
| spans given back to the system | 0 | 696 | 919 |

The empty spans are the 4 MB that are kept on purpose. The rest is spans that a few blocks hold: after the first burst 551 of the 1,402 had at most 8 blocks in use, 176 of them at most 2, and each keeps its 16 KB. The waiting batches are not the cause, they alone held 1 span and then 5. "In use" also counts free blocks in the lists of the threads that still live, so it is not known how many of these blocks are alive, nor what they are. The same server with the system's allocator stays at 38 to 39 MB, so this heap is not worse here, but it does not solve it either.

**A program that swings by 50 MB**, `forest.kp`, with the first version: a tree of 262,143 records built and dropped six times takes 1.76 billion cycles on `main` and on the own allocator, and 45 MB for 51. Handing spans back and forth costs what it saves there.

## Cheaper ways

- **Lists only for blocks of up to 64 bytes.** With the crude lists, cycles on `main`, with these, and with what was built:

| | `main` | up to 64 bytes | built |
|---|---|---|---|
| `tree` | 1301 | 1285 | 1178 |
| `words` | 1192 | 1022 | 1094 |
| `json` | 1386 | 870 | 796 |
| `page` | 821 | 560 | 491 |
| `slugs` | 546 | 373 | 382 |
| `table` | 800 | 525 | 586 |

  Nearly the whole gain is in the four smallest sizes. But the store, the spans, the locks and the end of a thread are needed for four sizes as for twenty, and the others are entries in a table. It would save no code.
- **Fewer allocations.** Experiment 43, which landed between the ceiling and the build, is this way: built-ins no longer copy their arguments. It took a part of the gain first. The crude lists gave 1.69× on `page` before it, and what was built gives 1.46× after it.

## What is new to trust

- **How much.** `src/heap.rs` has 47 `unsafe` blocks, 22 `unsafe` functions and 4 `unsafe impl`, against 31 lines with `unsafe` in all the rest of `src/`. Without the checked mode, which is not in what people run, it is 40 blocks, 17 functions and 3 `impl`. Each states what it relies on.
- **What a fault does.** Most of it damages memory without a sign. The system's allocator notices some double frees and overruns and ends the program. This one notices a write into the first 8 bytes of a freed block, once the block is taken again or goes back, and a block freed twice in a row. Then it ends the program with one line. Safe Rust makes no such faults, so what is exposed is the `unsafe` of the native code and of this file.
- **What the shipped build does not catch:** a block freed twice with another one freed in between, which is then handed out twice; a block freed after its thread's list was emptied or went on; a block freed with another size, which then lies in the wrong list; a write to a freed block behind its first 8 bytes, or one that puts back an older link of the same block; any read; and any write to a block in use. The random number keeps out accidents. It is no defence against someone who can read the memory of the process, since one link and two addresses give it away.
- **What the checked mode catches:** a block freed twice, a block freed with another size, alignment or address, writing up to 16 bytes past the end, and a write after a block was freed, seen when the block is handed out again. For the heap itself: a block handed out while in use, and one that goes back to a span of another size.
- **What it does not catch:** reading a freed block, writing further than 16 bytes past the end or before the start by more than 8, a write after free into a block that is never handed out again or was larger than about 1 KB, blocks with an alignment over 16, and faults that need two threads at the same moment and do not get them. It is slower and changes that timing.
- **How to switch it off.** Delete the three lines of `#[global_allocator]` in `src/main.rs` and build. Everything then comes from the system as before, and nothing else depends on the heap.

## What it does not show, and what it costs

- **Sleeping threads keep their lists.** 1,000 that once used all sizes hold 257 MB, for 19 with the system's allocator. A server with a few dozen threads does not notice, a program with thousands of them would.
- **Blocks freed in no order.** After 100 MB of 16-byte blocks were freed in random order by one thread, 82 MB stayed, and 54 with the system's allocator. With 48 bytes it was 50 for 54.
- **`fork` without `exec` from a program with many threads.** Of 300 children made while eight threads took blocks, and that took blocks themselves, 18 hung and 3 were ended by a signal, since another thread held a lock at that moment. With the system's allocator all 300 were fine. Khipu makes no such children. Starting another program is not affected, because nothing is taken from this heap in between.
- One machine and one version of macOS. If a later one has a faster allocator, the gain shrinks. The file can be deleted then, with its tests and about 20 lines elsewhere.
- The tools of macOS that list blocks, `leaks` and `heap`, no longer see the small ones.
- A block's list is found through `_tlv_get_addr`, a call that was about 4% of `slugs`. Reading the thread register directly would save it, by a layout Apple does not document. It was not done.

## Next

Whether `mimalloc` should be under Khipu on both systems. It is a crate written in C, which experiment 27 set aside for that reason, and on the server it took 31 MB where `main` took 15. What has to be known is the median of the eight programs on today's `main`, the suite, the memory of a server at rest and after a burst, and the same on Linux.
