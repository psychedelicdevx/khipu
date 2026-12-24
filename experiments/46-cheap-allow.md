# Experiment 46 — a limit on files that costs nothing

**No, twice.** The build made for this gave an answer that `main` refuses, and by the rule written down below one such answer ends the experiment. A server runs in `app` with `--allow file=data` and reads the relative path `data/name.txt`. Someone renames `app` to `app.old` and puts another folder in its place. The program still stands in `app.old`, so `main` refuses; the new build answered with the file in the new `app/data`. Nothing in `src/` was changed. [What ended it](#what-ended-it) has the details. [A second design](#a-second-design), tested from zero, gave such an answer too, within 400 generated trees: macOS does not always name the place of an open file in the spelling that is on disk. There is no third.

What is left and safe: open a small file by its whole path. Under a list that costs 1.7 to 1.9× a request without one for a file 8 folders deep and 2.5 to 3.2× ten folders deeper, against 3.1 to 3.9× for a relative path from a folder 11 deep, since the folder the program runs in is then not asked for. Only the path in the program matters; the one in the list is followed once, at the start.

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

## What was built

Candidates 1 and 2 together, `first.patch`, for `main` at b7bf7c5:

- A path to read is made whole as text, by putting the folder the program was started in before a relative one. If the result begins with a given folder and has no `..`, it is opened with links refused, and the open file is asked where it lies (`F_GETPATH`), which must be the same path, letter for letter. That catches another case of the same name and the other names macOS has for the start of a path.
- For a kept file one `getattrlist` with links refused answers with the path and with everything that `stat` was asked for.
- Everything else is followed as on `main`, and the path that was found is opened with links refused. A link put there after the check gives an error, and the program gets a refusal. Writing and appending always go this way.
- Linux would do the same with `openat2`. That part was never compiled into Khipu, since the target is not installed here. `openat2.pl` asks a Linux 7.2 the same questions: it opened the plain paths and refused every link, in the middle and at the end, to a file and to nothing, for reading, creating and appending.

## What ended it

`moved.py` starts a server, asks 200 times so that the file is kept, changes the folders and asks again, with `Response.file` and with `File.read`. Of 18 cases, nine changes with a relative and with a whole path, 16 are the same on both builds and two are not:

| Asked for `data/name.txt`, after | `main` | The new build |
|---|---|---|
| `app` was renamed and another folder put in its place | refused | the file in the new folder |
| the same, with hard links to the old files in the new folder | refused | the file |

The remembered folder is the mistake. `/…/app/data/name.txt` was the right name of the file when the program started, and after the rename it is the name of another file. That file lies inside the folder that was given, so nothing outside `data` could be read this way. It is still a file the program had not asked for, and `main` refuses it.

The generated trees did not find it: 1,500 trees with 36,000 questions gave the same answers and the same trees as `main`, because no tree moved the folder a program runs in. An earlier run of 1,000 had found 163 answers that differed in another way. Most were a different error text (`Is a directory` for `Not a directory`), and some were a file given where `main` gives an error, for a path that goes through a file and back with `..`; none was a refusal. Those were mended before the 1,500. A test that finds nothing says something only about what it tries.

## What was not run

The runs stopped when this was found. There is no timing of this build, no count of what a swapped link reaches in it, and 1,500 trees of the 3,000 that were asked for. Of `main` there is a count: while another process swaps a link between inside and outside, `swapped.py`, one second each, 8 connections, `main` at 6164290:

| | A link moves | A folder and a link change places |
|---|---|---|
| `Response.file` | 372 of 20,604 answers from outside | 110 of 10,542 |
| `File.read` | 248 of 9,305 | 34 of 12,446 |
| `File.append` | 138 of 12,936 written outside | 38 of 12,606 |

The reference says that someone who can change the links while the program runs can lead it elsewhere, so this is known and not new.

## A second design

Written before this build was tested or timed. It starts from zero: no run above counts for it. It is not on `main`, whatever comes out; it is on a branch of its own.

A path is opened **as the program wrote it**, with links refused, so the system starts from the folder the program really stands in. Then the open file says where it lies. That has to be the whole path that the program meant when it started, letter for letter, and inside a given folder. If the folder was moved the two differ, and the old way decides. The `getattrlist` for a kept file asks the same way. A file with more than one name (a hard link) always goes the old way, since the system may answer with the other name. The rest is as in the first design.

### What has to hold

1. The generator, `moving.py` with `gate.c`, finds the fault of the first design by itself. Until it does, its silence about the second one means nothing.
2. At least 10,000 generated trees, compared with `main`. In them the folder the program runs in, the folders above it, the given folder, folders and files inside it and links between them are renamed, replaced, exchanged and put back: before the start, between two requests, and during one. With hard links, files deleted and made again under the same name, names that differ only in case or in Unicode form, and files moved out while they are open.
3. **Before the start and between two requests** the answer, the error and the tree have to be those of `main`. A refusal of `main` that the new build does not repeat ends the experiment for good, without a third design.
4. **During a request** the change is made just before one of the calls to the system that the request makes, a different one each time. `main` is asked before the change and after it. If it refuses both times and the new build gives an answer, `main` is asked again with the same change made before every one of its own calls in turn, since it can give a file in the middle of a change that it refuses before and after: once in 1,000 trees when it was compared with itself. If it never gives that answer, that ends the experiment in the same way. So does an answer with the contents of a file that is outside the given folder before and after the change, and a write to one. An answer that is neither the one before nor the one after, but holds none of these, is counted and explained, next to the same count for `main`.
5. 10,000 of the older trees (`trees.py`) as well, by the rule of 3, and `moved.py` without a difference.
6. The times of the threshold above: at most 1.1× for `Response.file` and for `File.read` with a list, a path through a link and a missing file no slower than on `main`, nothing slower without a list.

### What came out

The generator found the fault of the first design by itself: 68 answers in 400 trees that `main` refuses. Two copies of `main` compared over 1,000 trees never differed before the start or between two requests.

The second design, `second.patch`, for `main` at 3b97169, was stopped by the first 400 trees. They made 4,464 comparisons before the start and between requests, and two answers, both in tree 106, were a refusal on `main` and a file on the new build. Three runs of each build gave the same.

1. A server runs in `up/over/app` with `--allow file=café`, so the list holds `…/up/over/app/café`.
2. `app` is renamed to `APP`.
3. `app` and `spare` change places in one step (`renamex_np` with `RENAME_SWAP`). The disk does not tell upper from lower case, so `app` finds `APP`, and the folder that comes in its place is listed as `APP` too.
4. The program reads `…/up/over/app/café/name.txt`. `main` follows the path, arrives at `…/APP/café`, which is not the folder in the list, and refuses. The new build opens the file and asks it where it lies. `F_GETPATH` answers `…/app/café/name.txt`, in the spelling the exchange was asked for and not the one on disk. That is the path in the list, and the file is given.

The file does lie in the folder of that name, and only the case of a letter differs, so nothing outside was reachable. But the design rests on the system giving the place as it is on disk. It does not always, and a check cannot rest on that.

During a request, over the same 400 trees, neither build gave a file that `main` refuses before and after the change. `main` once wrote to a file outside the folder, when a folder above was moved away between the check and the opening; the new build gave an error there. 400 trees are too few to say how often either happens.

### What was not run

Neither the 10,000 trees nor the older ones, `moved.py` or `swapped.py` on this build, and no timing: the rest was cancelled, since it could not change the answer. The gain is therefore not known. The calls alone, `ways.rs`, one thread, give an upper bound for a file that is opened each time: 9.35 µs to open and read it, 9.57 with links refused and the file asked where it lies (but not how many names it has), 19.22 when the path is followed first.
