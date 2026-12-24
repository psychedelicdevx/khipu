# Experiment 40 — workers share what never changes

**Verdict: no, nothing is shared between workers.** The ceiling is high: 78 and 86% of the memory a table costs. Every design that reaches it either slows down every program, or makes a second form of most values. What was built instead is a copy that is no larger than its original: 20% less memory for one server with 10,000 products and 67% less for one with 10,000 records, no new `unsafe`, and both give their first answer in half the time or less. A server whose rows share nothing gains nothing.

## Context

This follows from experiment 33, which counted what the heaps of eight programs are made of. A server starts 20 workers on a machine with ten cores, and `Http.serve` gives each of them its own copy of the handler and of all it reaches. At the largest heap these copies were 94% of the values of `table`, a server that prepares 400 cities before it listens, 80% of the values of the HTTP benchmark server and 48% of those of the example backend. Nobody changes most of them.

A value cannot simply be read by two threads. Its count is an `Rc`'s, which is not atomic, and copying a value on the stack writes to it. The borrow flag of a `RefCell` is written by reading too. Two workers that read the same list would race on both.

The language says that each task and each worker has its own copy: a change in one is not seen by another. Whatever is shared must keep that.

## Hypothesis and thresholds, written before anything was measured

If the workers of a server read one copy of what nobody changes, the memory a table takes falls by at least half, and nothing else gets slower.

**The programs.** `table`, the program of experiment 16 with its number of cities taken from the environment, 400 as it was there. `catalogue`, a shop: 10,000 products with a code, a name, a description, a price, a stock and tags, found by binary search on the code, with a second route that reads every product. Each also runs with a table of one row, which is the idle server the others are compared with.

**Memory** is the physical footprint of the process, less that of the same server with one row. It is read twice: when the server has started, and after every worker has read every row. The second one decides. A server lives for days and its table is there to be read, so a design that only delays the copy is reported and does not pass.

**The ceiling.** With one worker nothing is copied for a second one, so what 20 workers take less what one worker takes is the most that sharing can save. Something is built only if, in both servers, this is

1. at least 50% of the memory above the idle server, and
2. at least 10% of the whole process in `catalogue`. A saving that nobody would notice in the process is not worth a new rule about values.

**The cost elsewhere**, before building, by a stand-alone model of the interpreter: a design is a candidate if programs that share nothing take at most 1.01× the time as the median and at most 1.03× in the worst one.

**The verdict on a build**: yes, if

1. the memory above idle falls by at least 50% in both servers after every worker has read every row,
2. no benchmark of the suite is slower beyond its spread, and neither is a request of either server, on the route that reads one row and on the one that reads them all,
3. neither server starts slower beyond its spread,
4. every generated program that shares, changes, compares, sends back and drops such data gives the output of `main`, and
5. there is no data race, including one that never shows. Any new `unsafe` states its invariant.

If the only designs that pass the first point are large or fragile, the experiment stops at the ceiling and the design.

What I expect: the ceiling passes easily on `table` and `catalogue`. Unpacking lazily saves much at the start and nothing after a while. An atomic count is too slow. A mark that says "never counted" costs a few percent everywhere, and `RefCell` is the harder half of it, since every read of a list or a record writes to its flag.

## Added after the ceiling and before anything was built

Counting what a copy is made of showed that it is larger than what it is copied from. A string that a thousand products share is written out a thousand times, and every record gets a list of field names of its own, where the records of one literal share one. The 20 copies are also all made at once, before the first worker has read any.

None of this shares anything between threads, so the thresholds above do not apply to it. A change to `pack` and `unpack` that keeps shared what was shared, and packs once for all workers, is kept if

1. the memory above idle after every row was read falls by at least 15% in `catalogue` and by at least 25% in `rates`, a third server written for this, which keeps 10,000 records of five fields, and
2. points 2 to 5 of the verdict above hold, and a channel carries small values as fast as before beyond the spread.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23, the last tables in the night to 2026-12-24 |
| base | `main` at 904897e |
| cpu, os | Apple M5, 10 cores, 16 GB, macOS 27.2 |

```
E=experiments/40-workers-share-what-never-changes
python3 $E/instrument.py        # KHIPU_WORKERS, and the times of pack and unpack; not kept in src/
python3 $E/servers.py memory 3 $E/catalogue.kp 0,1,4 1,10000 <instrumented build>
python3 $E/servers.py memory 3 $E/catalogue.kp 0 1,10000 <old> <new>
python3 $E/servers.py start 5 $E/catalogue.kp 0 10000 <old> <new>
python3 $E/servers.py speed 5 $E/catalogue.kp 10000 /7777,/all <old> <copy of old> <new>
python3 $E/model.py <folder>; python3 $E/model_time.py 9 <folder>
rustc -O --edition 2024 $E/contention.rs; rustc -O --edition 2024 $E/handles.rs
python3 $E/times.py 9 <old>,<copy of old>,<new> $E/carry.kp:record ... benchmarks/cpu/*.kp ...
python3 $E/fuzz.py 1500 <folder> <old> <new>
```

Everything ran in turn, other heavy work was held back by a lock, and tables give the median and the range. The machine was shared with other work, so `main` ran beside a copy of itself, and a difference under 5% is taken as nothing. After a server has started it gets 40 connections for a second on one row and then for another (two in the ceiling) on the route that reads every row, so that all workers have served it. Strings have no order in Khipu, so `catalogue` searches by a number, `id`, and not by the code as written above.

## The ceiling

Footprint in MB. "Above idle" is less the same server with one row.

| | Workers | Started | After every row was read | Above idle, started | Above idle, after |
|---|---|---|---|---|---|
| `table`, 400 rows | 1 | 4.2 | 4.7 | 0.9 | 0.6 |
| | 4 | 5.3 | 7.6 | 1.7 | 1.1 |
| | 20 | 8.9 | 18.3 | 3.9 | 2.8 |
| `catalogue`, 10,000 rows | 1 | 28.9 | 29.8 | 25.3 | 25.6 |
| | 4 | 59.9 | 63.8 | 55.7 | 57.1 |
| | 20 | 188.6 | 202.5 | 182.1 | 186.3 |

1. What 20 workers take less what one takes is **78%** of the memory above idle in `table` and **86%** in `catalogue`. Asked for: 50%.
2. In `catalogue` that is **161 MB, 79% of the process**. Asked for: 10%. In `table` it is 2 MB of 18.

The ceiling passes. A product is about 900 bytes in each worker, and a worker costs 8.5 MB.

The first answer of `catalogue` comes after 92 ms (72–94), and 63 ms of that are the 20 calls of `pack`, one after the other on the main thread. A worker unpacks its copy in 3.4 ms, and they do it side by side. `table` packs for 1.7 ms of 54.

**What a program can do today.** `owner.kp` keeps the products in one task, and handlers ask it over a channel. With 10,000 products it takes 8 MB above idle after the load, not 186, so the pattern exists today and needs no change to the language. It is slower: 44,539 requests a second for one row and 587 for every row, where `catalogue` gives 135,903 and 2,460, since one task does all the reading. It also fails now and then, because of the bug at the end.

## What each design would cost

**Atomic counts, or a mark for "never counted".** `model.py` builds the interpreter of experiment 28 four times. Its programs share nothing, so any difference is what the rest of Khipu would pay.

| Program | `Rc`, as today | Atomic count | Mark | List with one more form |
|---|---|---|---|---|
| `mixed_list` | 207.7 ms (204.3–209.3) | 1.03 | 1.02 | 1.00 |
| `record_fields` | 46.0 ms (44.5–46.3) | 1.00 | 1.01 | 1.03 |
| `records_made` | 120.1 ms (116.7–124.7) | 0.98 | 1.03 | 0.99 |
| `calls` | 177.0 ms (171.3–185.5) | 1.09 | 0.95 | 1.03 |
| `tree` | 31.6 ms (31.1–32.2) | 1.02 | 1.01 | 1.01 |
| **median, worst** | | **1.016, 1.092** | **1.014, 1.033** | **1.013, 1.028** |

Asked for: 1.01 and 1.03. None passes. The last column says how far to trust that: it adds one arm to a `match` that these programs never take, and it "costs" as much as the mark. The model cannot see differences under about 3%. It does rule out the atomic count, which is 9% slower on `calls` alone, and `contention.rs` rules it out again. Copying and dropping one pointer, in ns, slowest thread:

| | 1 thread | 4 threads | 10 threads |
|---|---|---|---|
| own copy | 1.2–1.9 | 1.2 | 2.4–4.2 |
| one value, atomic | 3.3 | 77 | **715** |
| 400 values, atomic | 1.4 | 32 | 70 |
| 10,000 values, atomic | 1.8 | 25 | 41 |

Every read of a shared table would write to it, and the cores would pass the counts around.

**Reading the packed form.** `handles.rs` reads the graph that `pack` makes, and builds a handle for a row when it is touched. This is safe and small, and nothing stays unpacked. It is also slow, because every string that is read is copied out again. Unpacking each part on first use and keeping it is as fast as today after the first read, but then a server that has read its table holds all of it 20 times. That is the design that only delays the copy.

**A kind that never changes.** A value may point to data that is `Sync`, with no count, no borrow flag and no `Rc` in it, and that is never freed. The compiler then proves there is no race, and no `unsafe` is needed.

| | Own copy, as today | Packed form | A kind that never changes |
|---|---|---|---|
| read five fields of 10,000 rows | 92 µs (89–103) | 1,284 µs (1,173–1,502), 14× | 72 µs (69–79), 0.8× |
| find a row by its number, 100 times over | 13.0 µs (12.9–18.4) | 37.5 µs (36.4–56.6), 2.9× | 8.7 µs (8.6–11.8), 0.7× |

**Fewer workers** is the only cheap one: 4 workers take 57 MB above idle where 20 take 186. The number is fixed at two for each core because a handler that waits for a database holds its worker. `Http.serve` has no option for it.

## Which of them keeps the meaning, and how a change is caught

All but fewer workers have to answer the same question: a worker changes a row, and must see its change through every way it can reach that row, while no other worker sees it.

- Copying the row on its first change is not enough. The row is reached from a list, and the list is shared too, so it still points to the old one. The worker holds a pointer to the row and does not know the list.
- So each worker needs a table from shared address to own copy. Whoever follows a pointer to shared data looks there first, if the worker has changed anything at all. Own values never pay for this.
- The change itself is caught where a value is borrowed to be written to. With a mark that is the borrow flag. With a kind of its own the compiler shows it, since there is nothing to borrow.

This works for the mark and for the kind that never changes. What they cost is not time but size:

| | The mark | A kind that never changes |
|---|---|---|
| new `unsafe` | a counted pointer, its weak pointer and a borrow flag of our own in place of `Rc`, `Weak` and `RefCell` | none |
| places to change | every `borrow` and `borrow_mut`, 171 in 27 files | every pattern on a string, list, record or struct, 197 in up to 21 files |
| what a forgotten place does | a data race, or a change that others see | `needs a list, got list` at run time, in a server only |
| methods of a struct, shapes of records | point to values of one worker, so they need an index into a table of the worker | the same |
| native code | writes through the pointer of a list, and must refuse a shared one or learn to read it; until then a loop over a shared table is a loop on the bytecode | the same |
| freed | never, so only for servers and not for tasks | the same |

## Verdict on sharing

**No, not now.** The ceiling is high, 78 and 86% of what a table costs. The atomic count is out. Of the two designs that would pass, the mark puts our own `unsafe` under every value in the language. The kind that never changes is the right one, with no `unsafe` and faster reads in the model, but it is a second form of five kinds of value in about 20 files, with a table for changes and a new path in the native code. That is large for a gain that only servers with large tables see, so it stops here, as the last line of the thresholds says. Nothing of this kind was built, so its row in the model is a promise and not a result.

What would make it worth doing is a server someone runs whose table does not fit 20 times. The order would be: strings and structs inside lists first, everything else copied on first touch, and the native code last.

## What was built: a copy no larger than the original

Three changes to `pack` and `unpack` in `src/task.rs`, and one to `Http.serve`:

- **Text and bytes** that several places hold are packed once and stay shared in the copy.
- **Field names.** Records with the same names share one list of them in the copy, also when they did not before, as after `Json.parse`. The field caches then hit too.
- **One graph for all workers.** `unpack` now only reads the graph. `Http.serve` packs once and every worker unpacks from the same one, which is freed by the last.

Each worker still has its own copy, so the language means what it did.

Memory above idle in MB, after every row was read, with the whole process in brackets:

| | `main` | now | |
|---|---|---|---|
| `catalogue`, 10,000 products | 186.4 (202.2) | 149.2 (165.1) | **−20%**, 15% asked for |
| `rates`, 10,000 records | 126.5 (141.4) | 42.3 (57.8) | **−67%**, 25% asked for |
| `table`, 400 cities | 2.7 (17.8) | 2.9 (18.6) | the same: its rows share nothing, and the ranges overlap |

Time to the first answer, 5 runs:

| | `main` | now |
|---|---|---|
| `catalogue` | 91.3 ms (68.3–94.6) | 44.3 ms (23.6–46.8) |
| `rates` | 71.1 ms (48.1–74.6) | 20.5 ms (18.3–21.1) |
| `table` | 31.6 ms (30.7–36.3) | 33.3 ms (31.5–52.6) |

Requests a second, 5 runs of one second:

| | `main` | `main` again | now |
|---|---|---|---|
| `catalogue`, one row | 135,903 (132,927–146,097) | 133,268 (121,728–139,491) | 135,911 (131,553–137,223) |
| `catalogue`, every row | 2,460 (2,284–2,979) | 2,567 (2,441–2,661) | 2,397 (2,104–2,747) |
| `rates`, one row | 149,096 (118,192–154,848) | 147,656 (124,080–153,661) | 140,506 (121,098–152,789) |
| `rates`, every row | 9,152 (8,371–9,964) | 8,280 (7,624–10,148) | 10,765 (8,707–11,390) |
| `table`, one row | 116,627 (60,828–144,061) | 113,136 (97,926–137,346) | 110,580 (79,798–137,421) |
| `table`, every row | 70,960 (53,562–76,389) | 67,173 (64,693–80,229) | 67,996 (36,534–78,055) |
| HTTP benchmark, `/hello` | 143,235 (139,751–147,805) | 143,389 (129,129–154,895) | 147,766 (138,951–158,946) |

All ranges overlap. Some are wide, up to a factor of two on `table`, so a loss of a few percent would not show here.

What a channel carries, 400,000 times there and back, 9 runs. The six kinds are in `carry.kp`:

| | `main` | `main` again | now |
|---|---|---|---|
| a number | 38.4 ms (36.3–40.3) | 0.98 | 39.2 (38.0–42.4), 1.02 |
| a string | 54.2 ms (53.0–61.0) | 1.01 | 55.2 (52.9–62.5), 1.02 |
| a record of three fields | 171.2 ms (164.7–176.6) | 1.00 | 167.4 (156.1–177.7), 0.98 |
| a list of three strings | 145.7 ms (141.2–243.5) | 1.01 | 150.9 (136.9–198.3), 1.04 |
| a record with a record and a channel | 196.1 ms (189.8–240.4) | 1.04 | 183.5 (177.4–187.9), 0.94 |
| a record with one long text twice | 220.6 ms (216.9–229.3) | 1.00 | 199.0 (193.3–208.4), 0.90 |

On 20 programs of the suite, one of them empty, the median is 1.02 and the worst 1.08, with `main` beside itself between 0.92 and 1.08. All ranges overlap. They run for 3 to 6 ms at these sizes, so this shows only that nothing large happened, and `parallel` is the only one that packs anything.

1,500 generated programs share, change, compare, send back and drop such data in 2 to 30 tasks each. All print what `main` prints. 6,000 more did with two earlier versions. The generator makes no large texts or bytes, so those rest on the tests in `src/task/tests.rs`.

There is no new `unsafe`, and the shared graph is only read: it holds no `Rc` and no `RefCell`, or the compiler would refuse to hand it to several threads. A test unpacks one graph in four threads.

**Verdict on this part: yes**, it passes both points set for it. The memory is well above what was asked for. That nothing is slower holds within the noise given above.

### Versions that lost

- **Field names in a hash table.** A record of three fields on a channel took 1.15× the time, outside the spread. Now the names are compared with the last eight sets, by pointer first. A graph that mixes more than eight kinds of record in turn shares less.
- **A second list in the graph for the names**, 1.09×. Making them a node like the others changed nothing, 1.09× again. Packing that node before the record did help, to 1.05×, since `unpack` then makes the record with its names at once.
- **Every shared text remembered**, 1.05× on the record and 1.07× on the list, outside the spread. That is about 20 ns for each round, more than copying a short text.
- **Remembering only in graphs of 64 nodes or more.** This made small messages fast, but a flat list is one node: 100,000 places that hold one text of a megabyte would have been 100,000 copies, as on `main`. Now shared text and bytes may be copied apart up to 1,024 bytes for each graph, counted as their length and 48 more. That bounds both their number and their size, and a test packs such lists of a long and of a short text, and of bytes.

## A bug found on the way

`owner.kp` answers between one request in 400 and one in 1,400 with status 500 and `deadlock: every task is waiting on a channel that will never get a value`, on `main` too. Nothing is stuck, and the next requests are answered. `push` in `src/task.rs` disarms a waiter under the channel's lock and takes it off `blocked` later, in `Waiter::woken`, under the `World` lock. In between, a server's worker can see that it is disarmed, take its value, answer, and wait again, and it is then counted twice. If all the others wait at that moment, `blocked` reaches `live`. This is from reading the code. It was not fixed here, and the reading was not tested.

## What this does not show

- One machine. The footprint is what macOS counts, and its allocator keeps some freed memory.
- The servers were written for this. How much a real table shares inside itself decides the gain: nothing in `table`, two thirds in `rates`.
- The kind that never changes was modelled outside Khipu, for reads only, and without the table of changes.
