# Experiment 66 — mimalloc under Khipu

**Verdict: no.** None of the eight builds that were measured holds all four thresholds, and `mimalloc` does not come in. It is fast: as it comes, the eight programs are 1.28× faster as the median, where 1.20× was asked, and `churn` was faster in every build with pages of the usual size. But a server takes 17 MB at rest where `main` takes 7.5, and a minute after a burst 136 and 267 MB where `main` has 39 and 52. The one setting that helps, giving free memory back at once, brings the second down to 48 and 53 and leaves the first as it is. Giving `mimalloc` only the small blocks brings the first down and the second up again. `src/` and `Cargo.toml` are unchanged.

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

Only one setting helps. mimalloc gives free memory back when a thread asks for memory after the delay has passed, and in a server at rest none does, so a shorter delay changes nothing and no delay does. What is left over `main` is most likely how pages are held: each thread has its own for each size of block, 64 KB each, and touches at least the 16 KB that macOS hands out. With 33 threads that adds up to the 10 MB more at rest. It was not counted page by page.

**Only the small blocks.** This was thought of after the table above and was not part of the plan. Experiment 49 found nearly the whole gain in blocks of up to 64 bytes. If only blocks up to a limit go to mimalloc and all others to the system as before, a thread has pages for a few sizes and not for forty.

## The builds and the thresholds

Measured in the night of 24 December on a quiet machine: Apple M5, 10 cores, 16 GB, macOS 27.2, `main` at 1673609. The programs had 9 rounds, a request 7, the suite 15 cold and 7 sustained, the start 61, all interleaved. Memory is the median of three runs with three bursts each; `main` was measured three times over.

Every build but the first gives free memory back at once. "Up to 64" means that only blocks of up to 64 bytes go to mimalloc. "16 KB pages" are pages of a quarter of the usual size, which has to be set when the C code is compiled.

| | median of the eight | suite, beyond the spread | at rest, MB | a minute after: database | `Http.get` | start, ms |
|---|---:|---|---:|---:|---:|---:|
| **asked** | **1.20×** | **1.02** | **12.5** | **48.1** | **65.0** | **+0.3** |
| `main` | 1 | | 7.5 | 38.5 (22.6–39.1) | 52.0 (23.0–155.6) | 2.80 |
| as it comes | 1.28× | not run | **17** | **136.0** (128.7–149.9) | **267.4** (203.6–296.7) | not run |
| all blocks | 1.22× | **`lists` 1.08** | **17** | 48.1 (46.6–48.8) | 52.8 (48.4–55.9) | +0.09 |
| up to 1,024 | 1.24× | none | **15** | **50.1** (49.2–51.2) | **117.5** (94.3–142.5) | +0.05 |
| up to 128 | 1.22× | none | 10.9 | **52.8** (52.4–53.2) | **106.1** (48.5–150.5) | +0.06 |
| up to 64 | **1.18×** | none | 9.5 | **49.5** (48.9–49.9) | **107.6** (35.2–155.5) | +0.11 |
| all blocks, 16 KB pages | **1.14×** | **`lists` 1.10** | **16.5** | 44.7 (42.8–45.6) | 48.4 (43.9–50.9) | +0.16 |
| up to 128, 16 KB pages | **1.14×**, 1.18× | none | 10.9 | **49.4** (49.1–49.9) | **99.1** (59.3–147.1) | +0.08 |
| up to 64, 16 KB pages | **1.16×** | not run | 9.3 | 45.2 (42.9–46.1) | **87.8** (51.1–135.0) | not run |

In bold what misses. The last two lines and the memory of "all blocks, 16 KB pages" were measured with the smallest range that goes back set to 16 KB as well, since mimalloc otherwise keeps anything under 64. That last memory run with `Http.get` logged 137 failed requests; the run before it, without that setting, had none and gave 48.2.

- **Speed is not what fails.** With all blocks `slugs`, `page` and `table` are 1.57 to 1.69× faster, `json` 1.27× and a request for `/json` 1.18×. `tree` and `words` gain 1.06 and 1.07×, and `inventory` reads 0.97×.
- **`Http.get` after a burst is a wide number**, for `main` too: 23 to 156 MB. The builds with a limit are over the line by their medians, but their ranges and that of `main` lie over each other. Their loss after the database is small and steady, 1 to 5 MB over the line. So "up to 64" fails narrowly there, and in speed as well.
- **A quieter number points the other way.** After `Http.get` with all blocks memory stays between 48 and 56 MB. mimalloc gives a burst back more reliably than macOS does.
- **`lists`** makes one long list, and with all blocks its peak is 45 MB for 31 and its time 14.2 ms (13.9–14.3) for 13.1 (13.0–13.3). Large blocks that go to the system do not have this.

## Beside the thresholds

| | `main` | all blocks | up to 64 | up to 128 | up to 1,024 | up to 128, 16 KB pages |
|---|---:|---:|---:|---:|---:|---:|
| `churn`, ms | 1108 | 853 | 581 | 561 | 531 | **3654** |
| its system time, ms | 124 | 3555 | 1419 | 1388 | 1328 | 19144 |
| `large`, 16 large tasks, ms | 1083 | 1077 | **1911** | **1916** | **1885** | **2246** |
| `passed`, made on one thread and freed on another, ms | 124 | 83 | 97 | 87 | 85 | 87 |
| a page, 256 connections, µs | 9.20 | 6.76 | 6.97 | 6.81 | 6.76 | 6.85 |
| 1,000 threads that sleep, MB | 232 | 236 | 233 | 234 | 237 | 234 |
| ten seconds after they ended, MB | 119 | **22** | 111 | 112 | 64 | 111 |
| an empty program, peak MB | 3.5 | 4.6 | 4.1 | 4.3 | 4.4 | 4.3 |

- **Memory that goes back at once has a price on many cores.** `churn` spends 3.6 s in the system where `main` spends 0.12, and the builds with a limit need 1.7 to 1.8× the time of `main` for `large`. That alone would have been a reason not to take one of them.
- **1,000 sleeping threads** are 1,000 WebSockets whose handler has built and split a text once. Nearly all of it is each thread's copy of the program, so the allocator hardly shows.
- **The binary** grows by 398 KB, 3.9%, from 10.29 to 10.69 MB. Two crates come in besides `mimalloc`: `libmimalloc-sys` and `rustversion`, and not one as the thresholds said.

## What is not known

- **Linux.** Nothing was compiled or measured there. The allocator of glibc is another rival, and Linux hands out 4 KB where macOS hands out 16, so both the gain and the memory can be different.
- The change was only built and measured. The tests, clippy and the build for the web were not run with it, since it does not go in.

## Next

The memory at rest comes from many threads that each keep something of their own. A server that starts with fewer threads than two for each core would take less with any allocator, and experiment 27 found that it also costs less processor time. If that is ever done, "all blocks" is the build to measure again: it missed by the memory at rest and by `lists`.
