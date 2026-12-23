# Experiment 25 — the library is compiled once

## Context

Experiment 16 asked for a program that starts from a snapshot and said no, but it found where the time goes. Of the 1.7 ms between the first line of `main` and the first line of the user's program, about 90% parses, checks and compiles `src/prelude.kp`, 1 263 lines that are the same at every start. Every worker thread does it once more before its first task, to get the methods of lists, strings and numbers (`TASK_METHODS` in `src/vm.rs`), so a program that spawns one task takes 5.6 ms where an empty one takes 3.4.

The question: can that work be done once, or not at all, without a program being able to tell?

## Hypothesis and threshold

Written before the first line of code and the first measurement.

1. **Inside.** The time from the first line of `main` to the first instruction of the user's program falls at least 3×, for `benchmarks/startup/empty.kp`, which needs nothing of the library, and for `benchmarks/http/server.kp`, which needs a good part of it. Both must hold.
2. **Outside.** The whole run of `empty.kp`, from spawn to exit, falls by at least 1 ms.
3. **Workers.** What a worker thread prepares for its first task and not for the next one takes less than 0.2 ms, for a task that calls methods.
4. **Nothing else changes.** Error messages, `khipu api`, `khipu test src/prelude.kp`, the types the checker finds, `khipu web`, the playground, programs that shadow a library name, and recordings give what they gave before. No benchmark of the suite is slower by more than its spread.

If one of the first three fails, the answer is no, or a partial yes that says which. If the fourth fails, the change is not offered.

The cheapest step that reaches the threshold is taken, in this order: do less with the source as it is; do not check at run time what a test can check once; store a prepared form of the library. The last needs a build step and a guard against a stale file, so it is tried only if the first two are not enough.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| before | `main` at e300caa, with experiment 24 |
| after | the two source commits of the branch `experiment-25` on top of it |
| cpu | Apple M5 |
| os | macOS 27.2.1 |
| builds | `cargo build --release`, each copied aside before the first timing |

Other experiments ran on the same machine, one timing at a time under a lock. Runs of the two builds alternate, and every figure is the median with the range.

`timing.patch` is applied to both builds for the times inside the process and is not part of the change. With `KHIPU_STOP` set it prints the time from the first line of `main` to the program's first instruction and exits; it also prints, for each task, the time a worker spends on it. `outside.c` starts whole processes, or waits for the first connection a port accepts, and says so when a command fails.

```
git apply -C1 experiments/25-library-compiled-once/timing.patch
python3 experiments/25-library-compiled-once/inside.py before-timed after-timed start benchmarks/startup/empty.kp benchmarks/http/server.kp
python3 experiments/25-library-compiled-once/inside.py before-timed after-timed tasks experiments/25-library-compiled-once/tasks.kp
cc -O2 -o outside experiments/25-library-compiled-once/outside.c
./outside 0 61 "before benchmarks/startup/empty.kp" "after benchmarks/startup/empty.kp"
PORT=18425 ./outside 18425 31 "before benchmarks/http/server.kp" "after benchmarks/http/server.kp"
python3 experiments/25-library-compiled-once/compare.py before after
```

## What was built

The first two steps of the list were enough, so there is no generated file, no build script, no new dependency and no unsafe code.

**Only what the program names.** `src/library.rs` cuts `prelude.kp` into its functions and structs by looking at the start of each line, without parsing. Before a program is checked, a walk over its tree collects every name in it. The pieces with those names are parsed, then the pieces they name in turn. A method counts by its last part, because the type in front of it is not known yet: `.len` brings the `len` of lists, strings and bytes. An empty program brings nothing.

**No checking of bodies at run time.** The checker takes the signatures of the pieces and trusts the bodies. The test `the_library_checks_and_its_signatures_say_its_types` checks the whole library as a program and then compares every type with what the signature alone said.

**Shared between threads.** A parsed piece is kept for the life of the process, and modules and worker threads use the same tree. A worker starts with the built-in functions only and compiles a method when a task first calls it.

**What is found late.** Three things reach a library function that the program never names, and each looks it up when it is needed: a method called by a function from a module, a method called in a task, and the server, which builds a `Request` for a handler that does not mention it. A program with a hole, `?`, gets the whole library, because the names that fit the hole may come from it.

The `example` lines of the library are tests and do nothing at a start, so a piece is parsed with `example true` in their place. Leaving the lines empty does not work: the parser accepts a `{` on its own line only after a clause. That mistake was in one of the builds timed here, and it showed as two benchmarks that were far too fast, because they had stopped with a panic. That turn was thrown away, `outside.c` was changed to report a failed command, and all tables below come from later turns.

### When the library changes

There is no prepared form that can be older than the source. What can go wrong is a body that no longer checks, or a function whose signature leaves out a type that callers need. Both were tried by editing `prelude.kp`: adding `1 + "a"` to the body of `first` fails three tests, and taking the return type away from `is_empty` fails one.

A new kind of statement or expression in the language does not compile until it is placed in the walk that collects names, since that `match` lists them all.

## Numbers

### Inside the process, in µs

From the first line of `main` to the program's first instruction, 31 runs:

| Program | Before | After | |
|---|---:|---:|---:|
| startup/empty | 1 907 (1 856–2 033) | **136** (129–160) | 14.0× |
| http/server | 1 951 (1 886–2 116) | **543** (524–582) | 3.6× |
| web/server | 1 957 (1 898–2 076) | 559 (524–608) | 3.5× |
| modules/main | 1 939 (1 857–2 070) | 205 (193–236) | 9.5× |
| backend/main | 2 270 (2 201–2 455) | 1 322 (1 267–1 375) | 1.7× |

`modules/main` is timed to the first instruction of the main file, before its imports run. `backend/main` gains least: it uses HTTP, databases, sessions, limits and tokens, so it names a large part of the library, and its own 195 lines have to be parsed as before.

### Outside, in µs

From spawn to exit, 61 runs for `empty` and 31 for the rest. `http/server` is timed to its first connection. The table was run twice and this is the first turn. In the second, on a busier machine, `empty.kp` went from 4 522 to 2 543, and every other row fell by about as much as here.

| Command | Before | After | Less |
|---|---:|---:|---:|
| `khipu empty.kp` | 3 827 (3 672–5 424) | **2 012** (1 925–2 323) | 1 815 |
| `khipu check empty.kp` | 3 879 (3 752–4 183) | 2 018 (1 922–2 322) | 1 861 |
| `khipu check backend/main.kp` | 4 267 (4 029–9 884) | 3 067 (2 948–12 003) | 1 200 |
| a program that spawns one task | 5 842 (5 593–11 972) | 2 203 (2 096–3 219) | 3 639 |
| `khipu modules/main.kp` | 7 242 (6 940–12 170) | 2 319 (2 249–2 735) | 4 923 |
| `khipu http/server.kp` | 4 272 (3 967–54 556) | 2 574 (2 402–33 417) | 1 698 |

The program with modules gains more than any other, because each imported file used to compile the library again.

### Workers, in µs

`tasks.kp` runs eight tasks one after the other, each calling `sorted`, `map`, `len` and `upper`. The time a worker spends on its first task and on its second, 31 runs:

| | Before | After |
|---|---:|---:|
| first task | 1 664 (1 600–1 814) | 98 (85–147) |
| second task | 8 (5–10) | 6 (4–10) |
| only the first pays | 1 656 | **92** |

From the second task on the two builds are equal, 4 to 8 µs. The change was first measured before experiment 24 was merged. Then it also took the later tasks from about 23 to 6 µs, because a spawned function carried all the globals of its file and a program now has fewer of them. Experiment 24 copies only the globals a task reaches and took that gain already. A library function that is compiled late goes through the same compiler as any other, so the globals it uses are listed in its `Proto`, as experiment 24 needs.

### The suite

Whole processes in ms, the cold sizes with 21 runs and the sustained sizes with 9:

| Benchmark | Cold before | Cold after | Sustained before | Sustained after |
|---|---:|---:|---:|---:|
| fib | 5.6 (5.4–6.0) | 3.8 (3.7–4.0) | 19.9 (19.7–29.2) | 18.6 (18.1–23.0) |
| fib_iterative | 5.8 (5.5–17.2) | 3.9 (3.7–9.8) | 17.2 (16.2–18.6) | 14.6 (14.5–15.7) |
| loop | 6.2 (6.0–6.4) | 4.4 (4.2–4.7) | 26.0 (25.2–28.0) | 24.4 (22.3–26.9) |
| nested_loops | 4.4 (4.3–4.6) | 2.6 (2.5–2.7) | 8.3 (7.9–8.9) | 6.3 (5.9–6.9) |
| sieve | 5.0 (4.8–5.3) | 3.2 (3.1–3.4) | 16.9 (16.3–17.2) | 15.1 (14.9–15.3) |
| matrix | 4.8 (4.7–5.4) | 3.1 (3.0–3.4) | 9.3 (9.1–10.7) | 7.3 (7.1–8.5) |
| mandelbrot | 4.4 (4.3–4.6) | 2.6 (2.6–2.8) | 6.1 (6.0–6.2) | 4.3 (4.1–4.4) |
| lists | 5.4 (5.2–5.6) | 3.7 (3.5–4.3) | 13.4 (13.3–13.7) | 11.7 (11.6–11.9) |
| list_index | 5.3 (4.7–5.6) | 3.6 (3.5–4.0) | 14.9 (9.1–15.0) | 13.0 (12.9–13.2) |
| records | 4.6 (4.4–5.0) | 2.8 (2.7–2.9) | 6.7 (6.6–7.5) | 5.0 (4.9–5.0) |
| struct_list | 5.1 (5.0–5.5) | 3.3 (3.1–3.6) | 6.0 (6.0–6.2) | 4.3 (4.2–4.4) |
| strings | 6.2 (6.1–6.3) | 4.5 (4.4–4.7) | 27.4 (26.9–28.1) | 25.8 (25.6–28.3) |
| calls | 4.8 (4.6–5.3) | 3.0 (2.8–3.2) | 7.2 (6.4–7.7) | 4.9 (4.7–5.4) |
| closures | 5.9 (5.7–6.0) | 4.1 (3.1–4.2) | 19.7 (19.6–20.4) | 18.0 (6.9–18.5) |
| locals | 4.8 (4.7–5.0) | 3.0 (2.9–3.2) | 12.1 (11.8–12.4) | 10.2 (9.9–10.5) |
| globals | 5.7 (5.2–6.2) | 3.6 (3.3–4.6) | 10.2 (9.1–13.3) | 7.4 (7.0–11.3) |
| record_access | 4.8 (4.7–4.9) | 3.0 (2.9–3.2) | 10.9 (10.8–11.3) | 9.1 (8.8–9.5) |
| struct_access | 4.7 (4.6–4.9) | 2.9 (2.9–3.1) | 11.2 (11.1–11.3) | 9.3 (9.3–9.4) |
| parallel | 10.6 (10.2–12.3) | 4.3 (4.1–5.1) | 51.8 (49.8–57.8) | 44.3 (42.5–49.6) |
| empty | 3.9 (3.7–4.5) | 2.0 (1.9–2.3) | | |

Every row is faster by about the start it no longer pays, and none is slower. The ranges of the two builds overlap for `fib`, `loop`, `list_index`, `strings` and `globals` at sustained sizes and for `fib_iterative` at the cold one, so there the row alone does not prove the gain.

The lookup of a method in the interpreter changed, and the suite hardly calls one, so a loop of 300 000 turns with four method calls in each was timed too: 93.3 ms (89.7–98.1) before and 95.7 (88.5–98.8) after, which is no difference within the spread. The HTTP benchmark server answers 119 382 requests a second (106 311–138 573) before and 122 612 (96 735–138 743) after, with `wrk -t2 -c32 -d3s`, seven runs each.

### Size and memory

| | Before | After |
|---|---:|---:|
| `khipu` with the web runtime in it, bytes | 11 213 936 | 11 252 928 (+0.3%) |
| playground runtime, bytes | 1 263 054 | 1 303 175 (+3.2%) |
| `khipu check empty.kp`, peak memory | 8.1 MB (8.0–8.3) | 3.3 MB (3.3–3.3) |
| `khipu check backend/main.kp`, peak memory | 8.5 MB (8.4–8.6) | 6.3 MB (6.2–6.3) |

Memory is the median of seven runs. In the playground, `print(1)` takes 0.07 ms instead of 1.82.

## Equality

`compare.py` gives both builds the same programs: 19 written for the risks of this change, among them modules, tasks, shadowed library names, holes and errors inside the library; every file in `examples`, `examples/modules` and `src/*.kp`, which includes `khipu test src/prelude.kp`; every code block in the documentation and the book; and the program texts in the tests of `src`, without those that sleep. Each is run, checked, checked with `--json`, tested and passed to `khipu api`, and four sessions are typed at the prompt. Output, errors and exit codes are compared.

Of 7 019 runs, five are listed:

- Two are a block of the book that prints something different each time, with either build.
- Two are a program that runs longer than the limit of ten seconds with both builds.
- One is a real difference. A block in `docs/tour.md` spawns a worker that prints a line. Under `khipu test`, which does not wait for tasks when the file ends, the line appeared in none of 200 runs before, and now it appears in 199. The process used to end while the worker was still compiling the library. Which side wins was never promised, but a program that relied on the slow start can notice.

The playground runtime was built from both versions, and `run`, `check` and `tidy` agree on 15 programs. Recording and replay are covered by the tests in `tests/cli.rs`. The example backend was only started without its databases, where it stops with a message.

## Verdict

**Yes, on all four.**

1. Inside: 14.0× for the empty program and 3.6× for the HTTP server, where 3× was asked.
2. Outside: 1.82 ms less for the empty program, where 1 ms was asked.
3. Workers: 92 µs for the first task, where 200 was the limit.
4. Nothing else changes, except who wins the race described above. No benchmark is slower.

A server gets less than an empty program, and a program that uses most of the library gets 1.7×. The thresholds did not ask for that, and it is the limit of this approach: what a program names is still parsed at every start.

## Not done

- **A prepared form of the library.** The thresholds were met without it. It could bring at most about 0.4 ms more to the HTTP server and less than 1 ms to a program like `backend/main`, and it would bring a format, a build step and a guard.
- **Narrowing methods by type.** `.len` brings three functions where one is used. The type is known only after checking, and the checker needs the signatures first.
- **Modules checked ahead.** An imported file still goes through its own checker and its own globals.

## What would come next

For an empty program, 136 µs are left inside and nearly 2 ms outside, which is the system starting an 11 MB program and ending it. The next gain for short scripts is there: what the process loads and touches before `main`. For servers and larger programs it is parsing the pieces of the library, and that is worth a prepared form only if somebody needs a start below half a millisecond.
