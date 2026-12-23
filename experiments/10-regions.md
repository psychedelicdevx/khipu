# Experiment 10 — memory is a compile-time problem

**Verdict: no.** The thesis needed over 80% of values to stay in the frame that made them. On the HTTP server 37% do, and on the benchmarks with native code off 51% do. No region allocator was built.

## Hypothesis and threshold, written before anything was counted

From ROADMAP.md, Experimental phase 2:

> Memory is a compile-time problem: infer regions (frame, loop, task) for every allocation and free them with a pointer reset, so the hot path has no refcounts and no collector; escaping values are promoted at the `pack` boundary. Experiment: count `Rc` traffic and allocations per benchmark tagged by whether the value escaped its frame; the thesis stands if over 80% never escape. Known failure: a long loop allocating into a region that frees only at exit

**What is counted.** Every value on the heap that the program makes after the built-in library is loaded: lists, records, instances, enum values, closures, cells, struct types, strings and bytes. The interpreter's own objects are left out.

**The frame that made it** is the activation of the innermost Khipu function running when the value is made. A built-in written in Rust has no frame, so what it makes belongs to its caller. The top level of the program is a frame.

**Escaped.** A value escaped its frame if it is still alive when that activation has returned and its slots have been dropped. A value given back by `return` has escaped. A value passed down to a function and dropped there has not. A value still alive when the program ends escaped if a function made it, and did not if the top level did.

**The number.** Values that did not escape divided by values made, pooled over the benchmarks, and the same for the examples and for the HTTP server. The thesis stands if each of the three is over 80%, both as shipped and with native code switched off, since native code already removes the allocations it can.

**Reported beside it**, since the known failure is about loops: whether the value outlived the turn of the innermost loop running when it was made, in its own function or a caller; and whether it outlived its task, where a request to the HTTP server counts as a task.

Added after the counter was tried on ten small programs whose answers are known, and before it was run on anything else: the values a task is given at its start are left out too. A `spawn` copies the program's functions and struct types to the task, about 230 values, before a line of it runs.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at 0376066 |
| cpu, os | Apple M5, macOS 27.2 |
| counting | `python3 experiments/10-regions/count.py <counting binary>` |
| known answers | `python3 experiments/10-regions/count.py <counting binary> experiments/10-regions/known` |
| cost | `python3 experiments/10-regions/cost.py <switch binary> records strings struct_list matrix closures record_access`, then with `/hello` and `/json` |
| profile | `python3 experiments/10-regions/profile.py <switch binary> collections/records 100000000`, and the others below |

Other work shared the machine. Timings were taken under a lock that kept heavy work off, nine interleaved runs each, and are given as median and range.

## What was built, to be thrown away

Two builds, which were throwaway and are not kept in the repository.

**The counting build** (`experiment-10-counting`) puts a wrapper around `Rc` that counts each clone and drop and sees each value made and freed. The VM keeps a second stack beside its frames, with a number for each activation and a counter for each loop, moved on at every jump backwards. A value remembers its frame, that frame's caller, the turn of the innermost loop around it, in its own function or a caller, and its task. When its last count goes, those are compared with what is still running. A string built in the buffer of a dead one counts as made, and is also counted as reused. `TRACE_BYTECODE=1` turns native code off.

**The switch build** (`experiment-10-ceiling`) has three switches read once at the start: `NO_TRACK` makes `gc::track` return at once, `TWICE` adds one more increment and decrement to every clone, and `NO_NATIVE` turns native code off. All ways are the same binary, so they differ in nothing else.

## The counter against known answers

Ten programs in `experiments/10-regions/known`, a thousand values each (a hundred tasks for `task.kp`), native code off:

| Program | What its lists do | Expected | Counted |
|---|---|---|---|
| `local` | used and dropped in the function | all stay | all stay |
| `passed` | passed down to another function | all stay | all stay |
| `returned` | returned, read, dropped | all escape to the caller, die in its turn | the same |
| `twolevel` | returned through two functions | all escape past the caller | the same |
| `kept` | pushed to a global list | all escape, alive at the end | the same |
| `cycle` | a record that holds itself | all outlive the frame by their count | the same |
| `inloop` | one of a thousand kept past its turn | 99.9% die in their turn | 99.9% |
| `toploop` | every second one kept until the next | half die in their turn | 50.0% |
| `strings` | one string stays, one is returned by a method | half of the strings escape | 1,000 of 2,000 |
| `task` | made in a task and sent | all stay | all stay |

Their output is the same as the base binary's. A server whose handler pushes a list to a global was also tried: 200 requests left 200 lists counted as alive at the end.

`cycle` shows a limit of the method. The record is garbage when the function returns, but its count is not zero, so it counts as escaped. No value in the real programs was freed by the collector, so this does not touch the numbers below.

## The numbers

"Stayed" is the deciding number. "Caller" and "further" are values that outlived their frame and died while its caller was running, or later. "Own turn" is the share, of values made inside a loop, that died in the turn they were made in.

| | Values | Stayed | Caller | Further | Own turn |
|---|---|---|---|---|---|
| benchmarks, as shipped | 2,114 | 96.0% | 4.0% | 0.0% | 0.4% |
| benchmarks, native code off | 405,884 | **50.7%** | 49.3% | 0.0% | 99.5% |
| examples, as shipped | 305 | 95.7% | 3.9% | 0.3% | 98.2% |
| examples, native code off | 305 | 95.7% | 3.9% | 0.3% | 98.2% |
| HTTP server, as shipped | 2,591,386 | **36.9%** | 50.8% | 12.3% | 80.3% |
| HTTP server, native code off | 2,354,944 | **36.6%** | 51.2% | 12.2% | 80.0% |

Benchmarks ran at their cold sizes. The benchmark programs that make more than ten values:

| | Values | Stayed | Own turn | Clones | Drops |
|---|---|---|---|---|---|
| `struct_list`, as shipped | 2,002 | 100% | 0% | 6,004 | 6,064 |
| `matrix`, as shipped | 85 | 3.5% | 0% | 410 | 469 |
| `parallel`, as shipped | 11 | 100% | 100% | 19 | 94 |
| `records`, native off | 200,002 | 0.0% | 100% | 200,002 | 200,061 |
| `strings`, native off | 200,001 | 100% | 100% | 1 | 61 |
| `matrix`, native off | 3,486 | 97.6% | 97.7% | 131,526 | 131,585 |
| `struct_list`, native off | 2,002 | 100% | 0% | 308,344 | 308,404 |
| `nested_loops`, native off | 301 | 100% | 100% | 1 | 61 |
| `mandelbrot`, native off | 61 | 100% | 100% | 1 | 61 |

The server, per request:

| | Values | Stayed | Caller | Further | Outlived the request |
|---|---|---|---|---|---|
| `/hello` | 15 | 6 | 7 | 2 | 0 |
| `/json` | 26 | 9 | 14 | 3 | 0 |

- **The pooled benchmark number rests on two programs.** `records` makes half of the values and all of them escape, `strings` makes the other half and none do. Without `records` it is over 99%. The server does not depend on such a mix: it is the same for every request, and fails by itself.
- **What escapes is what a function is for.** `records` calls `point(x, y)`, which returns a record. In the server it is `Response.text`, the parts of a path, the result of a string method.
- **As shipped, the benchmarks have nothing left to save.** Native code took 405,884 values down to 2,114.
- **At the top level "stayed" says little.** The top level returns when the program ends, so all it makes stays by definition. That is the known failure the roadmap names, and why the turn is reported beside it.

## What regions could save

Same binary, native code off for the programs, on for the server:

| | As it is | No tracking | Every count twice |
|---|---|---|---|
| `records` | 166.8 ms (151.0–440.2) | 157.0 ms (149.5–160.5) | 167.9 ms (158.8–175.4) |
| `strings` | 57.6 ms (56.9–63.9) | 58.1 ms (56.6–58.8) | 57.8 ms (56.9–58.6) |
| `struct_list` | 108.9 ms (105.1–110.8) | 107.0 ms (104.9–112.5) | 112.8 ms (110.7–116.6) |
| `matrix` | 121.3 ms (117.6–125.7) | 121.0 ms (113.6–123.7) | 125.7 ms (121.1–130.4) |
| `closures` | 120.4 ms (117.1–124.0) | 119.3 ms (117.8–126.7) | 125.7 ms (124.3–132.1) |
| `record_access` | 200.6 ms (193.2–241.3) | 199.0 ms (191.6–216.3) | 197.0 ms (189.7–206.9) |
| `/hello`, requests/s | 139,827 (137,639–141,782) | 139,920 (134,380–140,728) | 139,562 (137,873–141,145) |
| `/json`, requests/s | 134,936 (134,766–136,572) | 136,299 (134,901–137,093) | 135,819 (135,068–137,372) |

Only `closures` with doubled counts lies outside the other range, by 4.4%. The 5.9% that `records` gains without tracking is inside the spread. A doubled count hits memory the first one just loaded, so this prices the instructions and not a cache miss.

That the switches work was checked apart from time: without tracking a program that leaves 300,000 cycles grows from 13 to 32 MB, and doubled counts add 44 million instructions to `closures` with two million calls.

Where the time goes, by function on top of the stack, waiting threads left out:

| | Allocator | Collector | Dropping values | System calls |
|---|---|---|---|---|
| `records`, native off | 28.1% | 3.4% | 13.2% | 0.2% |
| `strings`, native off | 0% | 0% | 9.8% | 0% |
| `struct_list`, native off | 0% | 0% | 18.4% | 0% |
| `/hello` | 14.1% | 0% | 0.7% | 68.6% |
| `/json` | 16.9% | 0.3% | 1.6% | 57.4% |

The counts and the collector are cheap. The allocator is the one cost worth going after, and in `records`, where it is largest, every value escapes its frame, so a frame region would free none of them. The server makes about 80 allocations for each `/hello`, and 15 of them are the blocks of values.

## What this says about ownership instead of refcounting

The phase 1 item puts values that never leave a function on the stack. The same count applies: it would catch none of the 200,000 records of `records` and 6 of the 15 values of a request. What it would save in counts is bounded by the few percent above. Looking through the call is what would help, by inlining the function that builds the value or letting the caller say where it goes.

## What this does not show

- It counts lifetimes and does not infer them. A compiler would prove fewer values local than the counter saw.
- The examples are small, and 214 of their 305 values come from `tasks.kp`.
- The server has two routes and a handler of one line. One that keeps a cache has values that outlive the request.
- The shares by loop turn and by request were looked at beside the threshold. They were not the hypothesis, and are not a yes to it.

## What was not done

No region and no slice of one: the plan was to build only if the thesis held. Not tracking values that cannot be part of a cycle was one candidate. Its ceiling is the "no tracking" column, which shows no gain beyond the spread.

## What would come next

A new hypothesis with its own threshold: the region is the caller's loop turn or the request, not the frame. All values of a request died with it, and 99.5% of the benchmark values made in a loop died in their turn, `records` included. Its ceiling is the allocator's share, 14 to 17% on the server and 28% on `records`, and it needs an answer for a handler that stores a value in a global.
