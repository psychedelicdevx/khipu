# Experiment 40 — workers share what never changes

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
