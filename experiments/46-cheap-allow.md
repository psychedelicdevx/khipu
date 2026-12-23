# Experiment 46 — a limit on files that costs nothing

## Context

`khipu --allow file=data main.kp` follows every path a program opens to where it really leads, and refuses it when that is outside `data`. [Experiment 34](34-served-file-read-once.md) made a served file 2.87× cheaper, and only 1.52× cheaper with a list, because the check costs more than reading the file. A limit that costs speed is a limit people switch off.

### What a request pays today

µs of processor time for a request, `main` at 6164290, median and range of seven interleaved turns, `cost.py`. The folder the server runs in is 11 folders deep, the one of the other two rows 8.

| | Connections | Without a list | With a list | |
|---|---|---|---|---|
| `/file` of the benchmark server, a relative path | 1 | 10.27 (9.34–11.05) | 31.56 (28.18–32.00) | 3.07× |
| | 32 | 24.90 (24.57–25.97) | 96.45 (94.06–97.15) | 3.87× |
| a whole path | 1 | 10.19 (9.98–10.59) | 17.67 (17.47–18.52) | 1.73× |
| | 32 | 25.02 (24.79–25.23) | 47.49 (47.22–47.97) | 1.90× |
| a whole path ten folders deeper | 1 | 10.86 (10.35–11.25) | 26.90 (26.39–27.47) | 2.48× |
| | 32 | 26.39 (25.57–26.69) | 84.84 (83.11–86.99) | 3.22× |

The 78 µs of experiment 34 are 72 here.

### Where it goes

`calls.c` writes down the calls to the system that a program makes. One `File.read_bytes("data/a/b/x")` with a list makes 14 `getattrlist` calls or so, one for each folder of the whole path and one for the file, before the four calls that open, look at, read and close it. In front of them stand the calls that find out in which folder the program runs. Time of each part alone, `today.rs`, median of nine:

| | 1 thread | 8 threads | 20 threads |
|---|---|---|---|
| the current folder | 7.74 | 65.23 | 159.36 |
| following a path of 8 folders | 6.27 | 34.82 | 87.60 |
| of 13 | 9.68 | 55.03 | 145.36 |
| of 23 | 18.05 | 99.60 | 255.84 |
| `stat` of the file, 8 to 23 folders | 0.59–0.79 | 6.75–7.69 | 9.77–13.26 |
| open, read and close, 8 folders | 7.67 | 59.54 | 143.57 |

So it is two things and not one. **Asking for the current folder costs as much as following the path**, and only a relative path pays it: it is opened and closed again like a file, and threads wait for each other there. Following the path takes about 0.8 µs for each folder alone and 4 to 5 with eight threads. `stat` walks the same folders inside the system in one call, and hardly notices how many there are.

### Two holes, closed first

Reading the check found two ways past it, both through `Sqlite.connect`, which follows links by itself: a link to nothing with a slash after it, and a path through more links than the system follows. The check took every error for "it does not exist yet". Both are closed in a commit of their own before this experiment, and the build that every answer is compared with has that fix.

## What is tried, simplest first

1. **Let the system refuse links.** A path that starts with the given folder, letter for letter, has no `..` and goes through no link leads into that folder. macOS can open or look at a path and fail if any part of it is a link (`O_NOFOLLOW_ANY`, `AT_SYMLINK_NOFOLLOW_ANY`), Linux with `openat2` and `RESOLVE_NO_SYMLINKS`. That is one call where there were many, and it is the call that opens the file, so nothing can be changed in between.
2. **Everything else goes the old way**: a link that stays inside, `..`, another way to write the folder, and every error. The path is followed as today, and what is opened is the path that was found, again with links refused, so that a link put there after the check is refused too.
3. **Open first and ask the open file where it is** (`F_GETPATH`, `/proc/self/fd`), if 1 does not cover enough. An open can already do harm, so it cannot come first for a path that may lead outside.
4. **Keep the answer with the file that is kept**, only if 1 is too slow. The answer would have to be dropped when a link in the path changes.

The file that `Response.file` keeps is compared with `stat` at every request. If that `stat` refuses links, it answers both questions at once, and nothing about the limit is kept at all.

The current folder must not be asked for at every open. How a program notices that its folder was moved has to be answered before that is dropped.

## Hypothesis and threshold

Written before any change was measured. Processor time of the server for a request, medians of interleaved runs of the new build with and without a list. **It is kept** if all of this holds:

1. With `--allow file=…`, a small file sent with `Response.file` costs at most 1.1× what it costs without a list, with 1 and with 32 connections, for a relative path, a whole path, and one ten folders deeper.
2. The same for a small file that a handler reads with `File.read`, which is opened every time.
3. A path through a link that stays inside costs no more than on `main`, and so does a file that does not exist. Without a list nothing is slower than on `main`.
4. Nothing that `main` refuses is given, in at least 3,000 generated trees, for reading, writing, creating, appending, asking, listing, deleting, SQLite and certificates. One such answer ends the experiment.
5. Everything that `main` gives in those trees is given, with the same contents and the same error text. A difference here is written down and decided.
6. While another process swaps a link between inside and outside, reading never gives out the file outside. `main` does; how often is counted.
7. No new dependency, and the old way on every other system.

"Slower" means a median above the highest run of the other build. A difference under 5% is taken as nothing.

**Expected.** 1.02× for `Response.file`, since it makes the same one call. 1.05× for `File.read`. A path through a link inside stays as slow as it is today, less the current folder.
