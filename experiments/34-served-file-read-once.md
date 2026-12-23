# Experiment 34 — a served file is read once

**Verdict: yes.** `/file` costs 24.3 µs of processor time with 32 connections where it cost 69.7, 2.87×, 3.04× with 128 and 2.06× with one. A file that is written, replaced, deleted or closed to the program on the same disk is answered as before from the next request on. What the rule cannot see, such as a write through a memory mapping, is wrong for a second at most.

## Context

[Experiment 32](32-request-as-difference.md) looked for work that two requests have in common and found one piece worth having, outside the bytecode. `Response.file` for a file of 12 bytes costs 67 µs of processor time with 32 connections, where `/hello` costs 20. The difference is opening, reading and closing the file: 8.6 µs alone and 69 with eight threads at once. Asking the system whether the file changed takes 0.5 and 6.9. If small files stayed in memory and the server asked first, `/file` should come near 27 µs.

That was an estimate from two system calls. This experiment builds it, and the question that comes before the speed is when a kept file may be used.

## The rule

A worker keeps what `Response.file` read, and uses it again only if all of this holds:

1. **The path leads to the same file, unchanged.** `stat` of the path, asked at every request, gives the same device, inode, size, modification time and change time as when the file was read. Symbolic links are followed, so a link that moves leads to another inode.
2. **It was quiet when it was read.** Before the file was opened, three seconds had passed since the later of its two times. A file system gives times in steps, up to two seconds on FAT, one on HFS+ and older network servers, a few milliseconds on Linux. A second write in the same step leaves the same time, and one that comes three seconds later cannot be in the same step. A file changed a moment ago is answered as before and not kept.
3. **It was read at most a second ago.** After a second it is read again, whatever `stat` says. This is not needed for the promise below. It is there for the changes that rules 1 and 2 cannot see, so that the wrong answer lasts a second and not until the next restart.

Only regular files are kept, of at most 64 KB, and only if as many bytes were read as `stat` had said and there was at least one. The files in `/proc` say they are empty and those in `/sys` give another size than they have, so neither is kept.

**The promise.** On a local file system, a change that finished before the handler called `Response.file` is in the answer, if it was made by writing, appending, truncating, replacing by a rename, deleting, changing permissions or moving a link. A time set back with `touch` or kept by `cp -p` does not hide it, because the change time cannot be set by a program.

**What is not caught**, and is wrong for a second at most:

- a write through a memory mapping, whose time the system sets when it pleases;
- a change made by another machine on a network file system, where `stat` may be answered from the system's own memory;
- a file whose modification time was set back on a file system that has no change time, such as FAT;
- a content that is made up by the file system as it is read and has a true size.

Anything else than a use of a kept file is the path of today: open, read, and the error the system gives. An error is never kept.

## What is built

`Response.file` and `File.read_bytes` share one built-in. Only the first is changed; a program that reads a file by itself gets it from the system every time, as before. The permission check stays in front, and the recording stays around it under the same name, so an old recording can still be replayed.

A thread keeps at most 1 MB, counting 256 bytes for each file beside its content and path. When a file does not fit, everything is thrown out. The server has two workers for each core and at most 64.

Two kinds of table are compared in a program of their own before either goes into `src/`: one for each worker, with nothing shared, and one for all behind a lock for many readers, which copies the content out. The first is the choice unless the second is faster with eight threads.

## Hypothesis and threshold

Written before anything was measured. The number is processor time of the server for a request, as in [experiment 27](27-what-a-request-costs.md), from its `load.py`, medians of interleaved runs against `main`. "Slower" means that the median is above the highest run of `main`.

**It is kept** if all of this holds:

1. `/file` takes at least 1.8× less with 32 connections, and also with 128, and is not slower with 1.
2. `/hello` and `/json` are not slower with 1, 32 or 128 connections.
3. The requests that gain nothing are not slower with 32 connections: a file too large to keep, and a file that is written so often that it never is quiet.
4. A server that is asked for 2,000 files of 60 KB has a peak memory of at most 1 MB for each worker above `main`, beyond the spread.
5. No old answer after a change of the kinds in the promise: none in a generated sequence with several threads, and none from the server itself when each kind of change is made to a file it has kept.
6. Status, headers, body, the text of errors, the refusals of `--allow` and the replay of a recording made by `main` are the same.

**Expected.** 2.4× with 32 connections, from 67 to about 28 µs. About 2× with one. With 128, more than with 32, since more threads open the same file. Nothing measurable elsewhere.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at fa787df |
| cpu, os, disk | Apple M5, 10 cores, 20 workers, macOS 27.2, APFS |
| the tables, the ways to read | `rustc -O --edition 2024 table.rs`, `reads.rs` |
| cost of a request | `python3 cost.py 9 "2,32 4,128 1,1" "/file /hello /json" main new` (threads, connections of `wrk`), one second a turn, the order of the two turning |
| each kind of change | `python3 changes.py main new` |
| recordings | `python3 taped.py main new` |

All in `experiments/34-served-file-read-once/`. `cost.py` divides as `load.py` of experiment 27 does. It is a program of its own because it also has to serve other files, one of them rewritten 50 times a second from outside. Other work shared the machine; the times were taken under a lock that kept it off.

## Which table

Time of one answer in µs, median of nine and range. The last three ask with `stat` first.

| | 12 bytes, 1 thread | 8 threads | 20 threads | 60,000 bytes, 1 thread | 8 threads | 20 threads |
|---|---|---|---|---|---|---|
| read the file | 8.37 (8.32–8.99) | 68.80 (68.08–69.79) | 170.88 | 10.34 (9.77–10.60) | 68.10 (67.72–69.21) | 171.13 |
| `stat` alone | 0.53 (0.51–0.64) | 7.00 (6.78–7.07) | 17.29 | 0.53 (0.52–0.64) | 7.12 (7.03–7.28) | 17.56 |
| a table for each thread | 0.54 (0.53–0.66) | 7.02 (6.92–7.09) | 17.32 | 0.56 (0.56–0.59) | 7.13 (6.92–7.22) | 17.57 |
| one table, many readers | 0.57 (0.56–0.67) | 6.86 (6.74–6.90) | 16.99 | 1.36 (1.21–1.50) | 9.55 (9.51–9.65) | 22.50 |
| one table, one lock | 0.58 (0.56–0.60) | 6.94 (6.66–6.98) | 17.09 | 1.42 (1.23–1.52) | 10.20 (10.12–10.61) | 23.33 |

The table was not the queue in any of them. The queue is in the system, where threads that ask about one file wait for each other, and it is there for `stat` too. With 12 bytes and eight threads the shared table is 2% faster, with 60,000 it is 34% slower, because the content has to be copied out of it: a value of one thread cannot be used by another. The rule written first did not say which size decides. The table for each worker was taken. Its price is memory, twenty times the content, and a file is read once a second by each worker and not once in all.

## What was built, and what lost on the way

`src/kept.rs`, 151 lines and its tests, and one more argument in the prelude.

1. **First version**: `fstat` after opening, then the library's `read_to_end`, which asks `fstat` once more and where it stands in the file. `/file` was 2.67× cheaper, but the requests that gain nothing lost: a file written all the time 70.87 µs (68.83–72.62) against 63.97 (63.00–64.50), a file of 65,537 bytes 87.93 (85.50–89.60) against 84.64 (83.24–85.63). Both fail the threshold. These two questions about an open file cost 0.4 µs alone and 7 to 10 with eight threads.
2. **Asking after the read**, which is as safe, spares the large file and not the small one. Stopped before it was measured.
3. **The same calls as `main`**: one `fstat`, then a read into a buffer of that size. It has to be filled with zeros first, 4 µs for each MB. A file of 1 MB came out at 539.6 µs (517.6–558.6) against 531.3 (488.3–539.0), again above the highest run.
4. **Kept**: as 3 for a file of at most 64 KB. A larger one is noted as too large for a second, and until then it is read by the call that `main` uses.

The limit is 768 KB for a thread and not the 1 MB of the plan. With 1 MB the server took 22.9 MB more than `main` for 20 workers, since the allocator rounds up, and the threshold allows 20.

## The cost of a request

µs of processor time, median and range of nine interleaved turns.

| Connections | Route | `main` | kept | |
|---|---|---|---|---|
| 32 | `/file` | 69.69 (67.91–70.50) | 24.25 (23.72–24.70) | **2.87×** |
| | `/hello` | 22.41 (20.96–22.70) | 22.30 (20.51–22.68) | 1.01× |
| | `/json` | 22.68 (22.37–24.56) | 22.99 (22.29–24.51) | 0.99× |
| 128 | `/file` | 72.64 (68.42–73.70) | 23.88 (23.48–23.97) | **3.04×** |
| | `/hello` | 20.73 (20.32–20.83) | 20.73 (20.53–20.95) | 1.00× |
| | `/json` | 22.46 (22.06–22.95) | 22.30 (22.01–22.51) | 1.01× |
| 1 | `/file` | 20.94 (20.80–21.25) | 10.15 (10.10–10.27) | **2.06×** |
| | `/hello` | 7.85 (7.84–7.86) | 7.81 (7.74–7.82) | 1.01× |
| | `/json` | 8.99 (8.80–9.27) | 9.00 (8.76–9.18) | 1.00× |

Requests per second on `/file` rise from 101 to 155 thousand with 32 connections, and from 101 to 146 with 128.

**The requests that gain nothing**, 32 connections:

| | `main` | kept | |
|---|---|---|---|
| 65,537 bytes, one too many | 86.83 (84.13–88.38) | 87.48 (86.52–89.13) | 0.99× |
| written 50 times a second | 65.67 (65.36–66.50) | 66.17 (65.59–66.72) | 0.99× |
| 1 MB, nine turns | 530.7 (511.2–543.2) | 545.6 (524.1–556.0) | 0.97× |
| 1 MB, 21 turns, with a copy of `main` | 545.9 (508.3–555.3), the copy 539.3 (512.4–555.8) | 540.2 (512.9–555.8) | 1.01× |
| 2,000 files of 60 KB in turn | 78.26 (74.36–78.79) | 80.44 (79.95–80.80) | 0.97× |

The 1 MB file was above the highest run of `main` in the first measurement, by 2.4 µs. Since it is read by the same call in both, it was measured again with a second copy of `main` in the rotation, and there the new server lies between the two. The first number is taken as noise.

The last row is a real loss, 3%, and every run shows it. It is the worst case for the table, 120 MB of files asked for one after another where 768 KB fit, so nearly everything is kept and thrown out before it is asked for again. The threshold used this load for memory and did not name it for time.

**Memory**, on that same load: 17.8 MB (17.7–18.3) at the peak for `main`, 34.8 (31.5–35.5) with the table. That is 17 MB for 20 workers, under the 20 allowed. With one small file there is no difference.

**With `--allow file=benchmarks`** the gain on `/file` is 1.52×, 155.3 to 102.5 µs. The check follows the path to where it leads on every request, and that costs more than reading the file. It has to stay in front, as a link may have moved.

## Whether it is ever old

- **The generated sequence.** 600 changes to four paths, drawn from twelve kinds: writing in place, over the end of the limit, truncating, deleting, renaming one over another, a link or a folder in the place of a file, permissions taken and given back, times set back. After each, four threads with a table each read every path twice, and once past the table. No answer differed, errors included. In a second test four threads read while one writes 255 numbers in turn, and none ever got less than what had been written before it asked. In the tests the quiet time is 20 ms, so that kept files are used often enough; both tests count that they were.
- **The rule broken on purpose.** Without the change time the first test fails, without both times both do. With times cut to steps of 10 ms and no quiet time both fail; with the same steps and the quiet time both pass. That is the case rule 2 is for, and the disk here, which gives nanoseconds, would not have shown it.
- **The server itself**, with the real three seconds. One file for each kind of change, asked for 320 times over 64 connections until kept, changed, and asked for again as often: the same status, headers and body from both binaries after all 12 kinds of change in the promise, and the same 1,280 error lines. Among them is a link that moves out of the folder given by `--allow`, refused at once.
- **What is not caught, seen.** A write through a mapping that stays open: all 320 answers were the old text, and 1.1 seconds later all 320 were the new one. On this system the time of such a file changes only when the program calls `msync` or closes the mapping. A network file system and FAT were not tried.
- **Recordings.** A server was recorded with each binary while a file changed and another was deleted. Both tapes hold the same 160 reads, and each binary replays either tape with the same output.

## Verdict

**Yes**, on all six points: 2.87× and 3.04× where 1.8× was asked, one connection faster too, the other routes unchanged, 17 MB where 20 were allowed, no old answer, and the same errors, refusals and recordings. The 1 MB file needed a second measurement to pass. The guess of experiment 32, 27 µs, was close.

`File.read` and `File.read_bytes` are unchanged. The rule would be right for them too, but nothing measured here asks for it, and a program that reads a file often in a loop may be looking for the very changes that are seen a second late.

## What this does not show

- One system and one disk. On Linux the calls are the same, but how long threads wait for each other there is unknown, and so is the gain.
- A file that everyone asks for. Files asked for less than once a second by each worker are never found in the table, and gain nothing.
- The time a file was last read, which some systems keep, is no longer updated by an answer from memory.

## What would come next

Nothing for `/file` itself: it is 2 µs above `/hello` with 32 connections. With `--allow file=...` following the path is 78 of the 102 µs, and a program that is given only what it needs should not pay that for each file. Whether the same kind of rule can hold for a path, whose every folder may be a link, is a question of its own.
