# Experiment 33 — the garbage collector frees what is still needed

## Context

From "Experimental phase 6: Heresy" in ROADMAP.md:

> The garbage collector frees what is still needed: the heap is a cache. When memory runs short, drop a live value that can be computed again, keep the call that made it, and compute it when someone touches it. Closest prior work: Spark recomputes lost partitions from their lineage, and training of neural networks drops activations and computes them again; no collector of a general language does it that we found. Experiment: run each benchmark and the example backend, take the heap at its largest, and count the bytes that a pure call with inputs still alive could make again, and what that call cost; then run the suite with a tenth of its memory. The thesis needs every program to finish with the right answer at under 3× the time. Known failures: a value whose inputs were changed since, a chain where one touch computes thousands of dropped values, and programs whose memory is input from outside, which nothing can compute again

This is the first half: the count. The runtime is not changed.

## Hypothesis and threshold, written before anything was counted

**The thesis**, fixed by the roadmap: every program finishes with the right answer in a tenth of its memory at under 3× the time.

A program can run in a tenth of its memory only if nine tenths of it can be dropped, after paying for the records that say how to make it again. So:

1. **The thesis fails** if one real program has a net share under 90% at its largest heap, whatever the policy. "Real" means the benchmarks and servers below, not the three programs written for this experiment.
2. **Large** means a net share of at least 50% on at least half of the real programs. Only then is dropping simulated, at a half, a quarter and a tenth of the memory.
3. Otherwise the experiment stops at the count.

What I expect: it fails. A list filled by a loop at the top level was made empty and changed by every `push`, and no call returned it. `matrix`, whose two matrices come from a function of two numbers, should pass almost whole.

## The programs, named in advance

| Group | Programs |
|---|---|
| benchmarks that hold at least 16 KB of values, by reading them | `sieve`, `lists`, `matrix`, `struct_list`, at their cold sizes |
| servers | `examples/web/server.kp` with 2,000 notes posted, `examples/backend/main.kp` with users who sign up, sign in and write notes, `benchmarks/http/server.kp`, and `16-snapshot-start/table.kp`, which prepares a table before it would listen |
| should suit the idea | `derived.kp`: 2,000 lists of 64 numbers, each computed from one number |
| should not | `readings.kp`: 5,000 lines of a file, parsed and kept |
| in between | `orders.kp`: orders drawn from a generator that changes a global, customers changed by every order, and an invoice in words for each order, written by a pure function |

The other benchmarks hold a handful of values. They are run too, to check that this is so, and do not count towards the threshold.

## What counts as computable again

Native code is off, so that every value is seen. Counted are the values made on the heap after the program's first line: strings, bytes, lists, records, instances, enum values, closures and cells, each with its block, its buffer by capacity, and the rounding of the allocator to 16 bytes. The largest heap is the moment when the sum of these is highest, for each thread by itself.

Added after the counter was tried on small programs whose answers are known, and before it was run on anything else: the moment taken is the last one at which the heap is within 1% of its largest. The very largest moment is often inside the call that makes the last value, where that value has no maker yet.

**The maker** of a value is any of these, if the value has not been changed since it ended:

- the instruction that built it, such as a list literal or a string template,
- the call of a built-in it was made in,
- any call of a Khipu function it was made in, however far out, that has returned.

**The maker is pure** if it did not write to anything that existed before it began (a field, an item, a global, a captured variable), did not write to the outside, and took nothing from outside: files, network, databases, channels, the clock, random numbers, arguments, the environment.

**Its inputs** are what it read and did not make itself.

- A variable, global or captured, is remembered by its value. It counts as unchanged, and costs 16 bytes in the record if it was changed later.
- An object is remembered by a pointer. Each field or item that was read must not have been written since the maker began. A read of a whole object, by `len` or by a built-in, is spoiled by any later write to it.
- An input must be alive at the largest heap, or be computable again itself. Depth 1 means all inputs are alive. Depth *d* allows a chain of *d* makers. Reported at 1, 2, 4, 8 and without a limit.

These rules lean towards yes. A field that was read is watched by itself, which a runtime would pay for, and nothing is charged for noticing that an input changed.

**The groups**, by bytes at the largest heap:

| Group | Meaning |
|---|---|
| computable again | dropped together with everything else in this group, at the given depth |
| needed as an input | could be computed again, but must stay because a dropped value needs it at that depth |
| changed since | no maker, since it was written to after the last one ended |
| from input | it was taken from outside, or every call that could make it again took something from outside |
| other | the maker wrote to something older, or its inputs are changed or gone |

**The record.** 16 bytes for the function and the place, 16 for each argument or operand, 16 for each variable that changed later, and 32 for the empty block that stays behind so that pointers to the value still have an address, one for each maker and not one for each value. The net share is the bytes freed minus these, and a maker is left out when it would lose. An input that is dead may be kept alive for the record instead of being computed again: then its bytes count against it. The net share may use this and the gross share may not, so the net is not always the smaller one.

The runtime cannot know which values will pay, so the cost of a record for every value alive is given beside it.

**The cost** of a maker is the work it did, in instructions and in the units that `costs` already charges for work inside built-ins, as a share of the work the program had done by then. Times come from the same share of the program's time with native code off.

**The generous count beside it**, not used for the verdict: a value with no maker may be made again by running the program once more from the instruction that built the value to the last one that changed it, if that stretch took nothing from outside and what it read is unchanged. It needs the numbers of the frame at that point, which are taken as given. It is there because "no call made it" is a rule about how programs are written, and a compiler could draw the line elsewhere.
