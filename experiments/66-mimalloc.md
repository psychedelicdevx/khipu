# Experiment 66 — mimalloc under Khipu

**Not decided yet.** The settings have been tried, the runs that decide are under way.

## Context

Experiment 49 wrote an allocator for Khipu and did not merge it: 1.16× as the median of eight programs where 1.25× was asked, 1,039 lines with 47 `unsafe` blocks, and only for macOS. Its first comparison put `mimalloc` beside it, a finished allocator written in C, and that was as good, 1.29× for 1.30×. Experiment 27 had put it under the HTTP server, 1.08 to 1.15× less processor time for a request, and set it aside because it is a dependency in C and took more memory. In experiment 49 the server took 31 MB with it where `main` took 15.

So the question is whether the memory can be had down with its settings while the speed stays. One new dependency is allowed for this, `mimalloc` 3.7.3, which brings `libmimalloc-sys` and nothing else that is not in `Cargo.lock` already.

## Thresholds, written before anything was measured

Against `main`, on macOS. All have to hold, for one build with one choice of settings.

1. **Speed.** The median of the eight programs of experiment 49 is at least **1.20×**: `tree`, `inventory`, `words`, `json`, `page`, `slugs` and `table` by the time of the whole process, and a request for `/json` by its processor time.
2. **No loss.** No benchmark of the suite, at its cold and at its sustained size, takes more than **1.02×** the time of `main` beyond its spread. One that does is measured again with more rounds, beside a copy of `main`, and the second run counts.
3. **Memory of a server.** At rest, and a minute after a burst of 250 connections, the footprint is at most **1.25×** that of `main` or **5 MB** more, whichever is larger. The bursts are those of experiment 60, with handlers that wait for a database and with handlers that call `Http.get`.
4. **Start.** An empty program takes at most **0.3 ms** longer.

Reported beside them, without a threshold: 1,000 threads that have worked and now sleep, `churn.kp`, `passed.kp`, where one thread makes blocks and another frees them, the peak memory of the programs and of the suite, and what the binary grows by.

**How the settings are chosen.** First with the settings mimalloc comes with. If memory is over the line, the ones that change it are tried one at a time and then together: the delay before free memory goes back, how much address space is reserved at once, whether it is committed at once, and whether free pages are reset or decommitted. They are compared by the memory of a server first and by `page`, `churn` and `/json` second. The choice is fixed before the runs that decide, and those are taken once for it.

**What cannot be known here.** There is no Linux machine to measure on. That it compiles and passes the tests there is for CI to say. Speed and memory on Linux stay open, whatever the outcome.

## The settings

A first look, one run of each on a machine that was busy with other work. Footprint of the server of experiment 60 in MB: at rest, in the first burst of 250 connections, and a minute after the third.

| | database: at rest | in a burst | after | `Http.get`: at rest | in a burst | after |
|---|---:|---:|---:|---:|---:|---:|
| `main` | 7.6 | 49.4 | 38.8 | 7.5 | 135.4 | 26.0 |
| mimalloc as it comes | 17.0 | 140.0 | 149.6 | 17.9 | 227.7 | 289.2 |
| free memory goes back after 0.1 s, not 1 | 16.5 | 141.2 | 149.6 | 17.8 | 239.5 | 298.2 |
| 32 MB of addresses reserved at once, not 1 GB | 16.0 | 141.9 | 144.4 | 17.2 | 231.8 | 292.2 |
| reserved memory committed at once | 17.9 | 141.1 | 149.7 | 17.9 | 233.0 | 293.3 |
| free pages reset, not decommitted | 17.2 | 141.9 | 149.3 | 16.5 | 224.4 | 300.4 |
| pages committed as they are used | 17.2 | 142.7 | 149.9 | 16.4 | 234.3 | 291.4 |
| **free memory goes back at once** | 17.2 | 140.0 | 47.5 | 16.7 | 153.3 | 49.2 |
| at once, and 32 MB reserved | 16.4 | 142.2 | 49.5 | 16.0 | 156.1 | 51.6 |
| at once, and reset | 15.7 | 139.5 | 46.3 | 15.7 | 202.5 | 48.2 |
| at once, and committed as used | 15.3 | 138.1 | 45.9 | 15.8 | 153.4 | 48.1 |
| at once, and no free pages kept by a thread | 16.4 | 141.7 | 47.3 | 15.3 | 152.0 | 47.3 |
| at once, and a thread looks for free pages 100 times as often | 15.3 | 138.4 | 45.8 | 15.2 | 152.4 | 47.4 |

Only one setting helps. mimalloc gives free memory back when a thread asks for memory after the delay has passed, and in a server at rest none does, so a shorter delay changes nothing and no delay does. What is left over `main` is not free memory. Each thread has pages of its own for each size of block, 64 KB each, and touches at least the 16 KB that macOS hands out, so 33 threads at rest cost 10 MB more.

**Only the small blocks.** This was thought of after the table above and was not part of the plan. Experiment 49 found nearly the whole gain in blocks of up to 64 bytes. If only blocks up to a limit go to mimalloc and all others to the system as before, a thread has pages for a few sizes and not for forty.
