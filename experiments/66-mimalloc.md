# Experiment 66 — mimalloc under Khipu

**Not measured yet.** What follows was written before anything was built.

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
