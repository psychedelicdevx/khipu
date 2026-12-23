# Experiment 32 — the second request is a difference from the first

**Verdict: no.** In seven mixes of ten at least 90% of the instructions have the same inputs as in the last request of that route, but instructions are 8 to 20% of the processor time of an ordinary request. With the whole handler gone for free, `/hello` gains 1.1× and `/json` 1.2 to 1.3×, where 2× was asked. Only one mix passes both tests, a heavy page asked for again and again with nothing changed, and there the whole answer is the same. Nothing was built.

## Context

From phase 6 of the Experimental section of ROADMAP.md:

> keep the run of one request and, for the next, run only the instructions whose inputs changed. [...] Experiment: trace the examples' servers over recorded requests and count the instructions with equal inputs between one request and the next, before anything is built; the thesis needs 90% of them equal, and then half the processor time for each request. Known failures: keeping the old run costs more than running again, shared state that changes between requests, and one request that sees another's data, which must never happen

[Experiment 27](27-what-a-request-costs.md) already says where the time of a small request goes: a `/hello` costs about 21.5 µs of processor time, and a C program that only reads a request and sends a fixed answer costs 10.9 to 11.7 µs with as many threads. So two questions are asked here, and the second may decide alone: how much of the bytecode is the same, and how much of a request is bytecode.

## Hypothesis and threshold

Written before anything was measured.

**The thesis stands** if, in every mix below, at least 90% of the instructions of a request have the same inputs as in the run it is compared with, and if a request then could cost half the processor time. It is a **no** if either fails in most of the mixes, and **only for some handlers** if both hold in some, in which case the write-up says which.

**Expected.** Over 90% where the same request comes again, 70 to 90% where a parameter changes, and well under 90% where routes alternate and the run before is of another route. Bytecode under a fifth of the processor time on the benchmark server, so that the second number fails there whatever the first one says.

### The servers and the mixes

One worker, one connection, 400 requests in each mix, sent one after another. The first request of a kind has nothing to be compared with and is left out.

| Mix | Server | Requests |
|---|---|---|
| `hello` | `benchmarks/http/server.kp` | `/hello`, always the same |
| `json-same` | | `/json?page=1`, always the same |
| `json-params` | | `/json?page=N`, another number each time |
| `file` | | `/file` |
| `routes` | | `/hello`, `/json?page=N`, `/file` and `/missing` in turn |
| `web-read` | `examples/web/server.kp`, ten notes saved before | `/` and `/notes` in turn |
| `web-write` | | `POST /notes` with a new text and `GET /notes` in turn, so the shared state changes before every comparison |
| `router-params` | `router.kp`, the example of `Http.router` in the reference | `/notes/N`, another number each time |
| `report-same` | `report.kp`, written for this experiment | `/report?least=50`, always the same |
| `report-params` | | `/report?least=N`, another number from 0 to 99 each time |

`examples/web/server.kp` runs as it is but for its port. `examples/backend` is left out: it stops at once without a Postgres and a Redis address, and every route of it but `/` for a visitor who is not signed in asks one of them. `report.kp` is there to give the thesis its best chance: a page made from a table in memory, filtered, summed and formatted in Khipu, with no call to the outside. The others are handlers of a few lines.

### What is compared

The instructions of one request are those between the call of the handler and its return, with native code off, the prelude's included. The server's own work in Rust, reading, parsing and sending, is not made of instructions and is counted as time only.

Two streams are aligned by their longest common subsequence, where two instructions match if they are at the same position of the same function. An instruction without a partner counts as changed. Every request is compared twice:

- with **the request before it**, whatever route that was, as the roadmap says it;
- with **the last request that had the same method and path pattern**, as if one run were kept per route. This is the more generous one, and it decides.

### What "equal inputs" means

An instruction reads operands from the stack, locals, captured variables and globals, and sometimes the inside of an object. Its constant operands are fixed by its position.

- **No inputs** (`Constant`, `Jump`, `TextStart` and the like): equal when aligned. The share without them is given too.
- **Numbers, bools, none, strings and bytes** are equal when their contents are.
- **A list, record, struct, enum value, closure or cell** is a reference. Two references are equal when they are the same object, or when each was made during its own request, and they first appeared at the same place in aligned instructions. That is what a kept run would give: the new object takes the place of the old one, and moving it about is the same work even if something inside it changed.
- **An instruction that reads inside an object**, a field, an item, a captured variable, a global: the reference has to be equal and so has the value it reads there. The rest of the object does not matter. So reading `request.path` is equal if the path is, although the two requests have different ids.
- **An instruction that writes**: equal if the place and the value are.
- **A built-in** may read all it is given, so its arguments are compared through to the bottom: every field and every item.
- **A built-in that reads or changes something outside its arguments** is never equal, since it has to run again whatever it was given: the ones `src/record.rs` lists as taken from outside, shown outside or handled by the scheduler, and all that begin with `metrics` or `log`. `push`, which changes its argument, counts as an ordinary built-in.

This is the count that decides, and it leans towards a yes. Beside it stands a strict one, where a reference is equal only if everything reachable from it is.

### Time

- **The share of a request that is bytecode** is the time inside the handler less the time inside built-ins, over the processor time of the server for a request. The time inside each built-in is summed by name.
- **By time**, the equal share is the equal share of the bytecode instructions times the time of the bytecode, plus the time of the built-ins that were equal, over the processor time of the request.
- **The ceiling** is measured, not worked out: a build in which the worker remembers the value a handler returned for the same bytes and gives it back without calling the handler. It is a comparison that costs nothing and finds everything equal. If that is not half the processor time, no way of running only the difference can be.
- `web-write` has no ceiling of that kind, since its answers change.

### The cost of comparing

A stand-alone program walks a kept run of the measured length and compares each instruction's inputs with new ones, and that is set against the measured time of an instruction in the interpreter. The memory is counted from the trace: what one kept run needs, times the routes and the workers. Beside comparing every instruction, the cheapest design is counted: compare only what enters the handler from outside, the fields of the request, the globals and the built-ins of the last group, and take what follows from them as known.

Nothing is built in `src/` unless both numbers allow it, and then only a design is written.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at facc6f4, with [`tracer.patch`](32-request-as-difference/tracer.patch) on top, which is not in `src/` |
| cpu, os | Apple M5, 10 cores, macOS 27.2 |
| counting | `python3 count.py khipu khipu compare folder`, with `compare.rs` built by `rustc -O` |
| time in handlers | `python3 cost.py handler khipu 3` |
| the ceiling | `LOAD=1,1 python3 cost.py ceiling khipu 7`, then `LOAD=2,32` (threads, connections of `wrk`) |
| cost of comparing | `check.rs`, and `file.rs` for reading a file |
| the shares by time | `python3 share.py` over the three outputs above |

All in `experiments/32-request-as-difference/`. Other work shared the machine; the times were taken under a lock that kept it off.

The patch adds one module. It writes a line for each instruction, with its inputs, or times each built-in, or keeps the handlers' answers, by an environment variable. Every traced answer was checked against the answer without tracing. `compare test` checks the alignment and the rules for equality on small cases with known answers, and the 39 instructions of `/hello` were read by hand: 38 are equal, and the last is `metrics_route#`.

## How much is the same

Share of the instructions of a request whose operation and inputs are equal. The third column decides.

| Mix | Instructions | Against the last of its route | Against the request before | Strict | Built-ins that were equal |
|---|---|---|---|---|---|
| `hello` | 39 | **97.4%** | 97.4% | 87.2% | 1 of 2 |
| `json-same` | 59 | **98.3%** | 98.3% | 84.7% | 3 of 4 |
| `json-params` | 59 | **94.9%** | 94.9% | 72.9% | 2 of 4 |
| `file` | 73 | **97.3%** | 97.3% | 86.3% | 3 of 5 |
| `routes` | 61 | **97.5%** | 39.9% | 84.0% | 2.3 of 3.5 |
| `web-read` | 28 | **92.7%** | 18.2% | 85.5% | 1 of 3 |
| `web-write` | 47 | 72.9% | 25.8% | 50.3% | 0 of 5 |
| `router-params` | 45 | 77.8% | 77.8% | 48.9% | 0 of 2 |
| `report-same` | 1,561 | **99.9%** | 99.9% | 99.6% | 64 of 65 |
| `report-params` | 1,574 | 39.5% | 39.5% | 28.4% | 1 of 66 |

- Without the instructions that have no inputs the shares fall by at most 6 points, and the same seven pass.
- **A small handler hides what matters.** In `json-params` three instructions of 59 differ: `json_stringify#`, the struct made from its text, and the label for the metrics. The first is most of the handler's built-in time.
- **One run for each worker is not enough.** Where routes alternate, 18 to 40% is equal to the request before.
- **A parameter that decides something spreads.** In `report-params` it is compared with 60 prices, other rows are chosen, and every sum, position and piece of text after the first difference is another one. The alignment is part of this: it pairs the first row with the first row, not a row with itself. Counting an instruction as equal if the same one with the same inputs occurs anywhere in the old run, a count added after seeing the 39.5%, gives 58.7%.
- The strict count fails nearly everywhere because the request holds its id, which is always new.

## How much of a request is instructions

One connection, µs of processor time for each request. The handler is the difference between the server as it is and the server that keeps its answers; built-ins were timed one by one, less 13.5 ns for reading the clock.

| Mix | Request | Handler | Built-ins that must run again | Other built-ins | Bytecode | Bytecode, of the request | Equal, of the request |
|---|---|---|---|---|---|---|---|
| `hello` | 7.75 | 0.95 | 0.02 | 0.02 | 0.91 | 12% | 12% |
| `json-same` | 9.03 | 2.22 | 0.02 | 0.51 | 1.69 | 19% | 24% |
| `json-params` | 9.13 | 2.31 | 0.02 | 0.51 | 1.78 | 20% | 22% |
| `file` | 20.56 | 13.81 | 12.07 | 0.05 | 1.69 | 8% | 8% |
| `routes` | 11.87 | 4.97 | 3.09 | 0.16 | 1.72 | 14% | 15% |
| `web-read` | 9.63 | 2.75 | 0.90 | 0.38 | 1.47 | 15% | 18% |
| `router-params` | 7.94 | 1.26 | 0.02 | 0.11 | 1.13 | 14% | 11% |
| `report-same` | 19.94 | 13.02 | 0.02 | 1.88 | 11.12 | 56% | 65% |
| `report-params` | 20.18 | 13.16 | 0.02 | 2.02 | 11.12 | 55% | 22% |

"Bytecode" is all of the handler that is not a built-in, so it holds the allocations, the freeing and the entry into the interpreter too. That is why an instruction costs 23 to 54 ns in the small handlers and 7 ns in the report. The last column takes the equal built-ins of `json-params` at the average of the three, which is too much, since the expensive one is the one that differs.

`web-write` was sent by a slower client, 400 requests, and is not in the table: 22.7 µs for a request, 9.6 in the handler, 7.0 of them in built-ins, nearly all `receive`, `send` and `json_stringify#` over a list that grows.

**The ceiling**, seven interleaved runs of a second each, median and range:

| Mix | One connection | Answer kept | | 32 connections | Answer kept | |
|---|---|---|---|---|---|---|
| `hello` | 7.75 (7.61–7.82) | 6.80 (6.70–7.19) | 1.14× | 20.28 (20.01–21.33) | 18.38 (18.19–18.70) | 1.10× |
| `json-same` | 9.03 (8.66–9.89) | 6.81 (6.77–7.25) | 1.33× | 22.66 (22.61–22.84) | 18.35 (18.10–18.78) | 1.24× |
| `json-params` | 9.13 (9.04–9.22) | 6.82 (6.75–6.87) | 1.34× | 22.78 (22.49–23.17) | 18.54 (18.42–18.68) | 1.23× |
| `file` | 20.56 (20.26–20.86) | 6.75 (6.72–6.85) | 3.05× | 67.38 (66.38–68.01) | 18.44 (18.14–18.84) | 3.65× |
| `routes` | 11.87 (11.75–12.81) | 6.90 (6.84–7.20) | 1.72× | 28.66 (28.54–28.99) | 18.56 (18.38–18.86) | 1.54× |
| `web-read` | 9.63 (9.55–10.31) | 6.88 (6.76–6.90) | 1.40× | 30.88 (30.05–31.63) | 18.48 (18.24–18.65) | 1.67× |
| `router-params` | 7.94 (7.89–8.00) | 6.68 (6.63–6.79) | 1.19× | 20.79 (20.40–21.18) | 18.44 (18.28–18.85) | 1.13× |
| `report-same` | 19.94 (19.75–20.39) | 6.92 (6.83–7.14) | **2.88×** | 42.73 (41.90–43.70) | 18.53 (18.44–18.69) | **2.31×** |
| `report-params` | 20.18 (19.81–20.45) | 7.02 (6.99–7.12) | **2.88×** | 43.85 (42.06–44.16) | 18.85 (18.76–19.17) | **2.33×** |

This ceiling is too high where a built-in has to run again. In `file` it leaves out reading the file, which is 12.07 of the 13.81 µs, and in `web-read` the shared state. What is left when nothing at all runs, 6.8 and 18.4 µs, is the system's sockets and the server's own code, and no kept run can touch it.

## What comparing costs

`check.rs` walks 64 kept runs in turn. A step holds its instruction, two inputs and its result, 56 bytes; the measured handlers have 1.3 to 1.6 inputs an instruction.

| Steps in a run | Compare | Compare and take the old result | Record a new run |
|---|---|---|---|
| 30 | 1.70 ns a step (1.64–2.03) | 3.18 (3.09–3.37) | 4.33 (4.10–4.59) |
| 1,000 | 2.10 (2.02–2.19) | 3.09 (2.93–3.31) | 4.72 (4.59–5.48) |
| 4,000 | 2.37 (2.25–4.27) | 3.19 (3.10–18.60) | 4.66 (4.40–7.06) |

That is a best case: nothing ever differs, objects are equal by address, and every branch is predicted. An instruction of the report costs 7.1 ns, so comparing and taking the old result is over 40% of it before anything goes wrong, and an instruction that did change costs another two thirds to record. With 3.1 ns for each instruction and no other cost, the best a request could gain at one connection:

| | Comparing free | Comparing at 3.1 ns |
|---|---|---|
| `hello` | 1.13× | 1.11× |
| `json-same`, `json-params` | 1.32×, 1.29× | 1.28×, 1.26× |
| `file` | 1.09× | 1.08× |
| `routes`, `web-read` | 1.18×, 1.22× | 1.16×, 1.21× |
| `router-params` | 1.12× | 1.11× |
| `report-same` | 2.87× | **1.69×** |
| `report-params` | 1.28× | 1.14× |

So the one mix that passes both tests falls under 2× once each instruction is compared.

**Memory.** A run of `/hello` is 2.2 KB of steps and one of the report 88 KB, before the texts and objects it keeps alive. Each of the 20 workers needs its own, since values are not shared between threads: 44 KB and 1.8 MB a route. A kept run also holds the last visitor's body and headers until somebody asks for that route again.

**Comparing only what comes in** is far cheaper: 11 values for `/hello`, 16 for `/json`, 229 for the report, most of them items of the table. If all are equal and nothing outside is asked, the old answer is the answer. That is true for `hello`, `json-same` and `report-same`, in all comparisons but the first, where the tracer cannot tell yet which objects are older than the request, for half of `routes`, and never for the other six. It is a cache for a handler, keyed by what the handler read, and not a difference.

## Verdict

**No.** The first number holds in seven mixes of ten. The second, half the processor time, could be reached in the two mixes of the report; the ceiling of `file` is a file that has to be read. Both hold in one mix, `report-same`, and only while comparing is free. The rule written first says no when either fails in most of the mixes, and the second fails in eight.

Bytecode was expected to be under a fifth of a request on the benchmark server, and is 8 to 20%. A changed parameter was expected to leave 70 to 90% equal; it left 95, 78 and 40%.

## What is cheap and worth having instead

- **A file that has not changed.** `/file` costs 67 µs with 32 connections where `/hello` costs 20, and the difference is opening, reading and closing a file of 12 bytes. Alone, that takes 8.62 µs (8.40–9.44) against 0.49 (0.48–0.49) for asking the system whether the file changed, and with eight threads at once 68.6 µs (68.2–74.6) against 6.9 (6.9–7.0). If `Response.file` kept small files and asked first, `/file` should come near 27 µs. This is an estimate from the two calls, not a build, and it needs a rule for a file rewritten within the clock's resolution.
- **Whole pure calls with equal arguments** are 85% of the instructions in `report-same`, 1% in `report-params`, and 0 to 35% in the small handlers, there mostly matching the path. A cache for these pays only for a heavy function asked the same thing again, which the programmer knows and the runtime would have to guess. The checker already knows which functions use the outside, so a mark on such a function would be a safe way to ask for it. No measurement here says that programs need one.
- **An answer that never changes** can be made once, in a global, today. It would save part of the 0.95 µs of `/hello`.

## What this does not show

- The servers are small, and `examples/backend` did not run. Its handlers wait for a database, whose answers have to be asked for again each time, so the share that could be kept is likely smaller, but that was not measured.
- The requests were made up, not recorded from real visitors.
- Native code was off while counting and while timing the bytecode. With it on, the time in the handlers is within 5% of that in every mix, and why it gains nothing was not looked into.
- One alignment was used. Matching a row with itself, as a system for incremental computation would with keys, was only bounded, at 58.7%.
