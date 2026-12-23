# Experiment 16 — the program runs before it is written, stage one

## Context

From "Experimental phase 3: Only a mad engineer would try" in ROADMAP.md:

> The program runs before it is written: execute everything up to the first I/O call at compile time and ship only the residue, every constant folded and every struct already built; then the Futamura projections, a Khipu interpreter written in Khipu fed to the same evaluator yields a compiler for free. Experiment: stop the interpreter at the first `Http`, `input` or file call, snapshot the globals, emit a program that starts from the snapshot, and measure how much of the HTTP server examples' start-up collapses; stage two is worth a month only if start-up drops to microseconds and the residue is smaller than the source.

This is stage one only: the snapshot. No partial evaluation of functions, no Futamura projection.

## Hypothesis and threshold

Written after timing the unchanged binary from outside and before the first run of the prototype.

Stage two is worth it only if both hold for the HTTP server examples:

1. **Start-up drops to microseconds.** The time from the first line of `main` to the first I/O call is at most 100 µs, the median of the runs. A looser reading, "under a millisecond", would be met by almost anything here and would prove nothing.
2. **The residue is smaller than the source.** The snapshot in bytes, without the copy of the source text it carries for error messages, is smaller than the `.kp` file.

There is a ceiling that no snapshot can lift: the operating system starts the process before any of our code runs. On this machine a C program whose `main` returns at once takes 1.0 ms from spawn to exit, and `khipu empty.kp` takes 3.5 ms. So start-up as a user sees it can fall by at most about 2.5 ms, to a millisecond and not to microseconds, whatever the snapshot does.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at 0376066 |
| cpu | Apple M5 |
| os | macOS 27.2.1 |
| rust | rustc 1.100.0 (0ef1bc386 2026-11-09) |
| builds | `cargo build --release`; the unchanged binary was built once and copied aside |

Other experiments ran on the same machine, one timing at a time under a lock. A first turn of the stage timings was thrown away, because the binary was replaced by a new build while it ran; it had given the same medians within 7%. Every figure is the median of 31 interleaved runs, or of 60 for the whole-process table, with the range. Three programs matter: `benchmarks/http/server.kp`, `examples/web/server.kp` and `examples/backend/main.kp`. `16-snapshot-start/table.kp` is added as a server with an expensive start: it makes 400 cities and sorts all of them by distance once for each city before it listens.

`KHIPU_STOP=1` makes the prototype print the time spent in each stage and exit at the first I/O call. `16-snapshot-start/measure.c` starts commands in turn and times them from outside, either to their exit or to the first connection a port accepts:

```
KHIPU_STOP=1 khipu benchmarks/http/server.kp
khipu freeze benchmarks/http/server.kp -o server.frozen
KHIPU_STOP=1 khipu thaw server.frozen
cc -O2 -o measure experiments/16-snapshot-start/measure.c
./measure 0 60 "khipu benchmarks/startup/empty.kp" "khipu thaw empty.frozen"
PORT=18416 ./measure 18416 31 "khipu benchmarks/http/server.kp" "khipu thaw server.frozen"
python3 experiments/16-snapshot-start/check.py /absolute/path/to/khipu
```

## Where start-up goes today

Microseconds from the first line of `main` to the first I/O call:

| Stage | http/server | web/server | backend/main | table |
|---|---:|---:|---:|---:|
| start the interpreter thread | 17 | 17 | 17 | 17 |
| read the file | 14 | 15 | 16 | 14 |
| register the built-in functions | 28 | 29 | 28 | 28 |
| library: parse | 777 | 766 | 754 | 761 |
| library: check | 524 | 521 | 524 | 523 |
| library: compile | 177 | 176 | 177 | 177 |
| library: run, method table | 55 | 54 | 53 | 54 |
| program: parse | 41 | 41 | 186 | 54 |
| program: check | 52 | 49 | 146 | 56 |
| program: compile | 7 | 8 | 59 | 17 |
| program: run to the first I/O call | 3 | 4 | 2 | 25 602 |
| **total** | **1 695** | **1 677** | **1 954** | **27 308** |

The library is `src/prelude.kp`, 1 263 lines that every start parses, checks and compiles again. For the two small servers it is 90% of the time inside the process. The program itself costs about 100 µs, and running its top level costs 2 to 4 µs. The premise of the experiment, work done before the first I/O call, is hardly there in the HTTP examples: they build a list of routes.

Seen from outside, `empty.kp` takes 3 395 µs. About 1 640 µs of that is starting and ending the process with an empty `main`, 0.7 ms more than for a C program, and the rest matches the 1 656 µs measured inside.

## What was built

The prototype was not merged and is not kept in this repository, so `khipu freeze` and `khipu thaw` below do not exist in Khipu. There is no `khipu build` to put this in; `khipu web` embeds a program, but as its source. `pack` in `src/task.rs` turns values into a graph that another thread can own, and has no form in bytes. So the prototype has two commands, `khipu freeze <file.kp> -o <file>` and `khipu thaw <file> [arguments]`.

- **Stopping.** Every built-in function goes through one place, `Native::call`, which recording a run already uses. While freezing, a built-in on a list of 43 pure ones runs, and any other one answers "blocked". The bytecode loop already knows what to do then, because a task waiting on a channel does the same: it saves its frames with the instruction about to run again. The call that stopped the program is therefore the first thing the thawed program does, and it was never started at freeze time.
- **What is frozen.** The frames, the stack and everything reachable from them, through `task::pack`. Shared objects, cycles and captured variables keep their identity, since that is what `pack` was written for. The graph is written with `serde` and `postcard`, each function body once.
- **What is left out.** Library functions the program cannot reach. A walk follows values, global slots and method names in the bytecode. Two things are looked up by name from Rust and are kept: `Request`, for a server, and `range`, `len` and `push`, for native loops.
- **What must not be frozen.** The list names what is allowed, so a new built-in stops the freeze until somebody adds it. Printing, input, files, the environment, arguments, the clock, random numbers, `spawn`, channels, sockets, databases, keys, sessions, logging settings, metrics and exiting all stop it.
- **Imports** stop it too. A module may do I/O halfway through its own top level, and undoing that is not possible once it has changed a value of another module.
- **Errors.** A program that fails before its first I/O call is frozen at its first instruction instead, so that it fails when it runs, with the same message, line and call list. Line tables, names and the source text are in the snapshot for this.

## Equality

`check.py` runs a program normally and thawed, and compares standard output, standard error and the exit code. It covers every file in `examples` and `benchmarks`, and 14 small programs aimed at the risks above: shared lists, a list inside itself, `-0` and `NaN`, closures over one variable, I/O at the bottom of a recursion inside two loops, enums and struct methods, an error before and after the first print, a failed `assert`, tasks, arguments, and a loop interrupted halfway. The servers are started both ways and asked for the same pages. All agree, and `Math.random()` differs from one thaw to the next.

`backend/main.kp` was compared only on the path where its databases are not configured. The web server runs on another port than its file says, and `fetch.kp` runs with nothing to talk to. The Rust test suite was not run through a freeze.

A thawed program keeps its native tier: a loop of 30 million calls after the first `print` takes 209.3 ms (208.0 to 223.4) thawed and 210.5 ms (209.4 to 224.9) on the unchanged binary.

## Numbers

### Start-up inside the process, in µs

Three snapshots were measured. *Whole* keeps the entire library. *Trimmed* is the prototype. *Bare* also drops the syntax trees that the native tier compiles from; it is a floor for timing and not usable, because hot code would stay on the bytecode.

| Program | Today | Whole | Trimmed | Bare |
|---|---:|---:|---:|---:|
| http/server | 1 695 (1 657–5 093) | 354 (341–993) | **159** (153–310) | 118 (113–264) |
| web/server | 1 677 (1 644–2 114) | 355 (343–514) | **153** (148–320) | 114 (110–258) |
| backend/main | 1 954 (1 909–2 199) | 417 (398–668) | **330** (317–495) | 216 (207–379) |
| table | 27 308 (26 942–30 386) | 469 (446–681) | **284** (270–455) | 225 (218–390) |
| empty | 1 656 (1 611–1 951) | 353 (334–503) | **60** (58–202) | 60 (57–176) |

Of the 159 µs for `http/server`, 72 decode the bytes, 44 rebuild the values, 31 start the thread and read the file, 5 set up the machine and 4 run to the first I/O call.

### Start-up from outside, in µs

| | Today | Trimmed |
|---|---:|---:|
| `empty`, spawn to exit | 3 395 (3 252–3 808) | 1 746 (1 643–2 077) |
| http/server, spawn to first connection | 4 382 (3 816–58 993) | 2 196 (2 067–34 456) |
| table, spawn to first connection | 32 436 (30 413–109 129) | 2 539 (2 309–54 377) |

The second turn gave the same picture for the servers: 4 209 to 2 249 and 31 713 to 2 524. The long tails appear with both binaries. The unchanged binary and the prototype running a plain `.kp` file are equal within the spread (3 395 and 3 415 for `empty`).

### Size, in bytes

| Program | Source | Whole | Trimmed | Trimmed, without the source text | Against the source |
|---|---:|---:|---:|---:|---:|
| http/server | 830 | 38 247 | 11 926 | 11 096 | 13× larger |
| web/server | 709 | 38 087 | 11 735 | 11 026 | 16× larger |
| backend/main | 8 257 | 57 137 | 45 595 | 37 338 | 4.5× larger |
| table | 934 | 72 942 | 46 972 | 46 038 | 49× larger |
| empty | 9 | 36 282 | 526 | 517 | 57× larger |

Even the bare snapshot of `backend/main` is 28 998 bytes, 20 741 without the source. Bytecode, a line for each instruction and the names of variables take more room than the text they came from, and a server also carries the part of the library it calls. Data can be far worse: `benchmarks/collections/lists.kp` is 173 bytes and freezes to 2.7 MB, because the list it builds is now stored instead of the loop that builds it.

## Verdict

**No.** Both conditions fail.

1. Start-up inside the process falls 10.7×, from 1 695 to 159 µs for the HTTP benchmark server and from 1 677 to 153 for the example. The threshold was 100 µs. Even the floor, a snapshot without what native code needs, is at 118 and 114.
2. The residue is 13 to 16 times larger than the source of the small servers and 4.5 times larger for the large one. It was meant to be smaller.

Stage two is not worth a month on this evidence. What the user of a server sees falls from 4.4 to 2.2 ms, and most of what remains is the operating system starting a 10 MB program.

The gain is real where the premise is: a server that works for 26 ms before it listens is ready in 2.5 ms instead of 32. No example or benchmark server in this repository is like that, so one was written to show the case, and its number says nothing about how common such programs are.

What the measurement does say is that the waste is somewhere else. The *whole* snapshot freezes the library with the program and already takes 1 695 to 354 µs. Nearly all of that gain comes from not compiling `prelude.kp` again, which is the same for every program and needs no knowledge of the program at all.

## Why the prototype is not offered

It is correct on everything it was compared on, but it is not ready to be a feature:

- A snapshot holds bytecode by the number of each instruction, so it fits only the exact binary that wrote it. The header checks the version and not the build. Embedding it in a copy of the binary would solve this.
- Bytecode from a file is trusted. A damaged or hostile snapshot can crash the virtual machine.
- A program that loops for ever before its first I/O call never finishes freezing.
- Numbers from `sin` and the like are computed on the machine that freezes, which may differ in the last digit from the one that runs.
- It adds two dependencies, for a gain that a snapshot of the library alone would mostly bring to every program.

## Not done

- Stage two, and any folding of functions.
- One file that holds both Khipu and the snapshot.
- Freezing through imports.
- Reading the syntax trees only when a function gets hot. The bare column bounds what it could bring: 40 µs on the servers.

## What would come next

A snapshot of the library, made when Khipu is built and used on every start without the user seeing it. The library costs about 1.5 ms of the 3.4 ms of an empty program. The work is larger than here in one way: a program that is not frozen still has to be checked against the library, so the checker's types would have to be stored too. That was not built or measured.

It would pay a second time. Each worker thread builds a whole interpreter of its own for its first task, only to get the method table (`TASK_METHODS` in `src/vm.rs`). A program that spawns one task and waits for it takes 5.6 ms (5.3 to 6.0), 2.2 more than an empty one, and freezing it does not remove that part: 3.8 ms (3.5 to 4.1).
