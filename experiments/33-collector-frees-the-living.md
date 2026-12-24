# Experiment 33 — the garbage collector frees what is still needed

**Verdict: no.** To run in a tenth of its memory a program must be able to drop nine tenths of it. One real program of eight can, `matrix`. The other seven can drop between 0 and 16% net of the records. Nothing was simulated and nothing was built.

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

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at facc6f4 |
| cpu, os | Apple M5, macOS 27.2 |
| the counting build | `python3 experiments/33-collector-frees-the-living/instrument.py`, then `cargo build --release`; it changes `src/` and is not kept there |
| the analysis | `rustc -O --edition 2024 -o analyze experiments/33-collector-frees-the-living/analyze.rs` |
| known answers, programs | `python3 count.py <counting binary> <analyze> <folder> known`, then `programs` |
| servers | `python3 serve.py <counting binary> <analyze> <folder>`; needs PostgreSQL |
| times and process memory | `python3 process.py <counting binary> <folder>`, after `programs` |

The counting build writes down each value made, freed, read and written, each variable read and written, and the start and end of each call. `analyze.rs` replays that file to the largest heap and works backwards from there. Each program printed the same with and without counting.

`serve.py` starts a PostgreSQL of its own and answers for Redis itself, with the five commands the example backend uses. The backend had five users with 100 notes each. A server has 20 worker threads, each with a heap of its own, and their largest heaps are added up, although they were not reached at the same moment.

## The counter against known answers

Ten programs in `known/`, most with a hundred lists of a hundred numbers, all counted as expected:

| Program | What it does | Counted |
|---|---|---|
| `pure` | each list from a call with one number | computable, 92.3% of the heap net |
| `changed` | the same, and one item changed afterwards | changed since |
| `input` | the text of a file, 100 times | from input |
| `gone` | the lines of that text, the text dropped | not computable; 72.9% net if the text is kept |
| `writes` | the function also counts its calls in a global | other |
| `chain` | each list from the one before | 49% at depth 1, 66% at 2, 98% without a limit |
| `thrown` | a chain of 100 of which only the last is alive | nothing for it at depth 8, all without a limit; the records cost more than keeping its input |
| `spoiled` | 100 lists from one list that is changed at the end | other |
| `field` | the function reads one field, another field is changed later | computable |
| `variable` | the function reads a global that changes on every turn | computable, 16 bytes more in each record |

## What the heap is made of

Percent of the bytes at the largest heap, without a limit on depth. "Input gone" is the part of "other" whose maker is pure but whose input is dead and came from outside. "Copied" was not foreseen: every worker of a server starts with its own copy of the handler and of all it reaches, which no instruction, built-in or call of that thread made. The first version of the analysis put values received from a channel there too. They are from input by the rules above, and were moved before these numbers were taken.

| | Values, KB | Computable | Changed | From input | Copied | Input gone |
|---|---|---|---|---|---|---|
| `sieve` | 128 | 0 | 100 | 0 | 0 | 0 |
| `lists` | 4,096 | 0 | 100 | 0 | 0 | 0 |
| `matrix` | 47 | 100 | 0 | 0 | 0 | 0 |
| `struct_list` | 282 | 0.0 | 100.0 | 0 | 0 | 0 |
| web server | 5,862 | 16.1 | 15.9 | 66.6 | 1.3 | 0 |
| HTTP benchmark server | 117 | 8.7 | 0 | 11.6 | 79.7 | 0 |
| `table` | 2,206 | 3.6 | 2.8 | 0 | 93.6 | 0 |
| backend | 1,284 | 15.8 | 0 | 36.5 | 47.6 | 0.1 |
| `derived` | 1,157 | 97.2 | 2.8 | 0 | 0 | 0 |
| `readings` | 1,522 | 61.6 | 8.4 | 0 | 0 | 30.0 |
| `orders` | 1,191 | 84.1 | 15.9 | 0 | 0 | 0 |

The other benchmarks hold at most 640 bytes. The remaining part of "other", a maker with an effect or with changed inputs, was zero in all of these.

- **The benchmarks fail for one reason.** A list is made empty and filled by a loop, at the top level. No call returned it, and every `push` changed it.
- **What a server could compute again is not worth dropping.** In the web server and the backend it is nearly all the text of a JSON answer, on its way out.
- **`table` prepares its data by changing it.** It makes 400 cities and then gives each a list of its neighbours.

## What could be dropped, and what is left after paying for it

Percent of the heap. "Gross" is what can be dropped together at that depth; the difference to the last column is what must stay as an input. "Every record" is a record for each maker of a value alive, which a runtime would have to keep, as it cannot know what will pay.

| | Gross, depth 1 | 2 | 4 | 8 | no limit | Net, depth 1 | 2 | no limit | Every record |
|---|---|---|---|---|---|---|---|---|---|
| `sieve` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | **0** | 0.0 |
| `lists` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | **0** | 0.0 |
| `matrix` | 99.9 | 100 | 100 | 100 | 100 | 99.5 | 99.5 | **99.5** | 0.3 |
| `struct_list` | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | **0.0** | 22.2 |
| web server | 16.1 | 16.1 | 16.1 | 16.1 | 16.1 | 16.0 | 16.0 | **16.0** | 0.7 |
| HTTP benchmark server | 7.0 | 8.7 | 8.7 | 8.7 | 8.7 | 1.6 | 1.8 | **1.8** | 41.2 |
| `table` | 1.4 | 1.6 | 3.6 | 3.6 | 3.6 | 0.4 | 0.4 | **0.4** | 37.5 |
| backend | 15.6 | 15.8 | 15.8 | 15.8 | 15.8 | 15.0 | 15.0 | **15.0** | 21.5 |
| `derived` | 97.2 | 97.2 | 97.2 | 97.2 | 97.2 | 86.4 | 86.4 | **86.4** | 5.4 |
| `readings` | 61.6 | 61.6 | 61.6 | 61.6 | 61.6 | 44.1 | 65.7 | **65.7** | 41.1 |
| `orders` | 77.5 | 84.1 | 84.1 | 84.1 | 84.1 | 35.1 | 39.6 | **39.6** | 40.8 |

Net at depths 4 and 8 is the same as without a limit everywhere.

- **Chains are rare.** Depth 2 reaches nearly everything that can be reached at all. The feared touch that computes thousands of values did not come up, because almost nothing here is computed from something computed.
- **A record is as large as a small value.** An order is a struct of 112 bytes, and a record for it takes 96: 16, three operands of 16 and the block of 32, and it holds what the order held. An invoice is a string of 224 bytes and its record takes 80. That halves `orders`, from 84.1 to 39.6%.
- **Even `derived` stays under 90%**, with lists of 576 bytes and records of 64.
- **`readings` gains by keeping the file.** The net number is above the gross one because the text of 83 KB may be kept for the records, and is a small part of what was parsed out of it. That is a statement about how much room values take, not about lineage.

## Against the threshold

1. The thesis needs 90% net in every real program. Seven of eight are under it, and three are at zero.
2. "Large" was at least 50% on at least half of the real programs. It is one of eight. So no policy was simulated.

If copying again counted as computing again, four of the eight would pass 50% (`matrix`, `table`, the HTTP benchmark server and the backend), and the simulation would have been due. It does not count under the rules above. The first point does not depend on it.

## What it would cost

Times with native code off, median of nine interleaved runs, on the counting build with counting off. "Again" is the work of every maker once, as its share of the program's time above that of an empty program.

| | Time, ms | Again, ms | Makers | One maker | Largest maker, % of the heap |
|---|---|---|---|---|---|
| empty program | 6.0 (5.6–12.8) | | | | |
| `sieve` | 13.6 (13.5–13.9) | 0 | 0 | | |
| `lists` | 18.0 (17.7–19.0) | 0 | 0 | | |
| `matrix` | 8.4 (8.1–8.5) | 0.14 | 2 | 70 µs | 49.9 |
| `struct_list` | 19.8 (19.5–20.0) | 0 | 1 | | |
| `derived` | 20.2 (19.9–21.0) | 13.3 | 2,000 | 6.7 µs | 0.05 |
| `readings` | 9.9 (9.8–10.5) | 2.5 | 5,002 | 0.5 µs | 30.0 |
| `orders` | 8.6 (8.3–8.9) | 1.4 | 6,183 | 0.2 µs | 0.03 |

In the servers the makers did between 0.3 and 22% of the work of their threads.

The last column was looked at beside the threshold. A maker gives back all it made at once, so the room for its result is the least a program can run in. `matrix`, the one program that passes the count, has two makers of half the heap each. It cannot run in a tenth of its memory this way, and its inner loop reads both.

`derived`, the program written to suit the idea, reads its 2,000 lists 8,000 times in an order that never returns to a recent one. With room for a tenth of them about 7,200 of those reads would compute a list again, at 6.7 µs each: 48 ms on top of 14, or 4.4× the time. This is a reckoning and not a simulation, but it is over 3× in the best case we could think of.

**The process is larger than its values.** An empty program takes 5.9 MB. `sieve` takes 6.0, `derived` 7.2 and `lists` 9.8. Dropping every value of `lists` would leave 60% of the process, and of the other programs about 80% or more, so a tenth of the memory of the *process* is out of reach for all of them.

## The generous count

Running the stretch again from the instruction that made a value to its last change, with the numbers of the frame taken as given:

| | More bytes this way | One such value costs, of all the work done |
|---|---|---|
| `sieve` | 100% | 83% |
| `lists` | 100% | 73% |
| `struct_list` | 11.4%, the list without its structs | 1.6% |
| web server | 18.6% | 0.1% |
| `table` | 0.5% | 0.2% |
| `derived` | 2.8%, the outer list | 95% |
| the others | 0 | |

So "no call made it" is not the whole reason. Where a stretch can be found, it is most of the program, and one touch of the list runs it. The structs of `struct_list` change on every step together with all the others, and have no stretch.

## What the data suggests instead

None of these was built or timed. They are bytes counted in the same runs, and each is a ceiling.

| | Copies held by workers | Room in buffers that nothing uses | Strings in one block and not two |
|---|---|---|---|
| `sieve` | | 23.7% | 0 |
| `lists` | | 42.8% | 0 |
| `matrix` | | 33.4% | 0 |
| `struct_list` | | 0.3% | 0 |
| web server | 1.3% | 15.9% | 21.7% |
| HTTP benchmark server | 79.7% | 0.0% | 22.3% |
| `table` | 93.6% | 0.4% | 12.6% |
| backend | 47.6% | 4.7% | 21.5% |
| `derived` | | 0.1% | 0 |
| `readings` | | 6.6% | 20.5% |
| `orders` | | 27.5% | 8.3% |

- **Workers could share what never changes.** Each of the 20 workers of `table` holds its own 103 KB of the same cities. It is the largest number here, and needs values that threads can share, which an `Rc` cannot be.
- **The collector could give back unused room.** A list grows by doubling, so up to half of its buffer is empty. A collection could shrink the lists that did not grow since the last one. It is the smallest change of the three. A list that grows again would pay for a copy, and a program like `lists`, which makes one object, never starts a collection.
- **A string is two blocks**, 48 bytes and the text. Experiment 5 tried `Rc<str>` for speed and did not keep it. For memory it is worth up to a fifth where strings are kept.

## What this does not show

- The benchmarks are small programs and were not written to hold much. The servers are examples, and were given a few thousand requests at most.
- A real cache of results, which is where the idea would fit, is in none of them. `derived` stands for it.
- What is dropped together is chosen greedily, oldest or newest first and with the innermost or the outermost maker, and the best of the four is given. It need not be the best there is. Without a limit on depth everything computable is dropped and there is nothing to choose.
- The strings in a list that was read are not charged when that list is dead and kept. That leans towards yes.
