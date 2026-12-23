# Experiment 9 — the test suite as the warm-up

## Context

From the Experimental section of ROADMAP.md, phase 2:

> The test suite is the warm-up: record every observed type, shape, arity and loop kind while `khipu test` runs, then compile the whole program ahead of time specialized to that profile, with guards and bytecode fallback, so there is no JIT and no warm-up. Experiment: dump the profile from the examples' tests, run the examples, count the sites that see a type the profile never saw; under 5% misses is a thesis. Known failure: tests that exercise other types than production, so every guard misses

It shares its instrumentation, its programs and its scripts with [Experiment 8](8-entropy-per-site.md), which measures how much varies at a site. This one asks whether what the tests saw is what the program sees.

## Hypothesis, written before measuring

Under 5% of site executions see a type the test profile never saw.

- Sites and types are those of Experiment 8, except that a call is a hit when the kind of callee, its parameter count and the receiver's type were seen; the same callee is a stricter count, reported beside it.
- A site the tests never reached has an empty profile, so every execution of it is a miss. Such misses are also reported apart from those at a site the tests did reach.
- `khipu test file.kp` runs the file's top level before its tests, so a profile of the whole command contains the program itself and says nothing. The deciding profile holds only what ran inside `test` blocks, `example` lines and random calls. The profile of the whole command is reported beside it.
- Decided on the examples, as the roadmap says. The benchmarks and the servers are reported in the same table.

These lines were committed before the first run. The standard library's own table and the documentation programs were added after the first run, when it was plain that the examples have almost no tests; they are extra evidence and do not decide.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| branch | `experiment-8` from `main` (0376066) |
| cpu, os | Apple M5, macOS 27.2 |
| rust | release build, link-time optimization off, native code off |
| record | `record.sh target/release/khipu out benchmarks`, `record.sh target/release/khipu out`, `docs.py target/release/khipu out` |
| tables | `python3 experiments/8-entropy-per-site/table.py out`, and `counts.py out` for the figures in the text |

The scripts are in `experiments/8-entropy-per-site/`. They need the counting build, which is described in Experiment 8. Nothing here is a timing, so there are no repeated runs; every count is exact, and a repeated recording gave the same count for every type at every site. Experiment 8 says what was wrong with the first two recordings; none of the numbers here changed with the third.

## What was compared

- **The profile.** `khipu test` on `src/prelude.kp` (185 `example` lines) and on every file in `examples/` and `examples/modules/`. Together the tests reach 423 sites, 398 of them in the standard library, and execute them 3999 times.
- **The programs.** 14 runs of examples, 19 benchmarks at the sizes in their files, and two servers: `examples/web/server.kp` with five requests by hand and two from `examples/web/fetch.kp`, and `benchmarks/http/server.kp` with seven.
- **More users of the library.** 333 programs from the README, the documentation, the book, the reference and the internals, each run on its own. 221 more were skipped: they serve, call the network, import a file, read input, or are there to show an error.

`examples/backend/main.kp` was not run. It needs PostgreSQL and Redis, and there is no Redis on this machine.

## Numbers

### The decision

| programs | sites | executions | sites that miss | executions that miss | misses at sites the tests reached |
|---|---|---|---|---|---|
| examples | 307 | 122,870 | 90.6% | 100.0% | 0.0% |
| benchmarks | 281 | 56,655,812 | 100% | 100% | none reached |
| servers | 114 | 780 | 59.6% | 34.7% | 1.2% |

The 100.0% for the examples is rounded: 31 of the 122,870 executions are hits. The threshold was 5%.

Nearly all of it is one cause. Of the 14 example files with code to run, only `testing.kp` and `contracts.kp` have tests, and `testing.kp` runs nothing but its tests. No benchmark has a test. An empty profile is not a wrong profile, but it compiles nothing.

`contracts.kp` is the one example that has both tests and a program. It misses 10.3% of executions, 3 of 29, all three at its top level, which is code no test can call. Every type at every site its tests reached was one they had seen.

Against the profile of the whole command the examples miss 0.0% of executions, because `khipu test` has already run the program once. The exception is `fetch.kp`, which is not in that profile. That number would pass, and it means only that a program run twice does the same thing twice.

### Where tests exist: the standard library

The library is the only code in the repository with a test for each function and with users who did not write those tests.

| programs | library sites | executions | executions that miss | at sites reached | with the same callee | at sites reached |
|---|---|---|---|---|---|---|
| examples | 30 | 41 | 63.4% | 0.0% | 63.4% | 0.0% |
| servers | 73 | 668 | 23.8% | 1.2% | 23.8% | 1.2% |
| documentation | 1095 | 4487 | 11.6% | 8.1% | 23.6% | 20.6% |

The benchmarks call no library function written in Khipu.

The documentation programs are the largest sample and still miss more than twice the threshold. By site it is 18.1%. The tests reached 376 of the 457 library sites that any program used.

The library was also tried with a profile of other programs instead of tests, each program against all the rest. The documentation programs then miss 5.5% of executions, 1.3% at sites reached. Other people's use predicts use better than the tests do.

### What the tests got wrong

The misses at reached sites are one mistake repeated. The library is generic, and its examples are written with numbers:

| site | misses | the program had | the tests had |
|---|---|---|---|
| the items in `list.filter` | 276 of 285 | string | number |
| `item` in `list.push` | 7 of 8 | string | number |
| the items in `list.map` | 9 of 117 | string, a record | number |
| the items in `list.sort_by` | 6 of 6 | string, a record | list |
| `value` in `Response.from_json` | 5 of 8 | three record shapes | list of numbers |
| `labels` in `Metrics.counter` | 3 of 3 | `{}`, `{shop}` | `{queue}` |

This is the failure the roadmap names, tests that exercise other types than production, and it is confined to parameters typed `T`, `any` or `record`. A single loop in `filter` is 276 of the misses. Most of the values that surprise a site are record shapes, and a record shape belongs to the program that wrote it, so no test of the library could have seen it.

A guard on the callee would be worse still. `map` and `filter` call the function they are given, and the function the tests gave is never the program's. That is the step from 11.6% to 23.6%.

### Values instead of types

If the profile's parameter values were trusted as well as their types, it would miss almost everything. At the parameters the tests reached:

| programs | executions | a type the tests never saw | a value the tests never saw |
|---|---|---|---|
| examples | 9 | 0.0% | 77.8% |
| servers | 191 | 3.1% | 65.4% |
| documentation | 1547 | 3.2% | 89.5% |

### Programs with tests of their own

Ten documentation programs have tests. Their own code has 23 sites that run outside the tests, each once. 8 miss, all at the top level; the 15 the tests reached all hit. That is too few to conclude from.

## What breaks the hypothesis

1. **Code without tests.** 12 of the 14 examples and all 19 benchmarks.
2. **The top level.** Half of the benchmarks' executions (50.2%) are in loops at the top level of the file. A test can only call functions, so no test suite reaches them, however complete.
3. **Generic code**, whose types belong to the caller.
4. **Servers.** `khipu test examples/web/server.kp` never gets to a test: the file ends in `Http.serve`, which does not return.

## Verdict

No. 100% of the examples' executions see a type the tests never saw, against a threshold of 5%, and where tests do exist, in the standard library, it is 11.6%.

The part that holds is narrower than the thesis. At the 127 parameters declared with a concrete type (`number`, `string`, `bool`, `bytes`, `Request`, `Response`, `channel`) that a test reached and a program used, there was not one miss. Those are the parameters whose types the checker already knows without running anything, so the profile is right where it is not needed and wrong or empty where it is.

## What this does not show

- Whether a well-tested Khipu application would pass. There is none in the repository to measure. The library is the nearest thing, and its tests are one-line examples.
- The cost of a miss. A miss falls back to the bytecode here, by count. A guard that fails in a hot loop once and one that fails every turn are counted by execution and not by time.
- A list is known by its representation and its first item, so a list of mixed items counts as a list of the first one's type. That hides some misses.
- The probe stops at calls into built-ins written in Rust.

## What would come next

Nothing on this path until there is a tested application. Compiling ahead of time from the declared types needs no profile and covers the same functions. For generic library functions the types at the call sites of the program being compiled say more than the library's tests, and the checker has them.
