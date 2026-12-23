# Experiment 32 — the second request is a difference from the first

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
