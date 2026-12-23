# Experiment 34 — a served file is read once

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
