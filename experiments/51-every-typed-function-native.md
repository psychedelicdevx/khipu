# Experiment 51 — every typed function in native code

**Verdict: no for the design that was built. It covers most of the instructions of ordinary programs and makes the median of eight 0.99 to 1.03× as fast, where 1.5× was asked. That a larger design could reach it is not ruled out.**

Where `handler`, a router that answers four requests, spends its time on the bytecode, by two rounds of samples:

| | Share |
|---|---|
| allocator | 26 to 34% |
| the loop of the interpreter: dispatch, frames, moving values | 22 to 28% |
| built-ins, and the helpers of the interpreter outside its loop | 13 to 23% |
| counting references and dropping values | 10 to 14% |
| JSON | 6 to 10% |
| memory copied and compared | 5% |

This is from before [experiment 42](42-json-without-a-tree.md), which has made JSON cheaper since.

- **The draft takes the second row and little else.** It runs seven eighths of `handler`'s instructions in native code, and `handler` takes 1.09 to 1.15× fewer cycles, where the rule asked for 1.3×. If the calls it still leaves to the bytecode cost nothing, it would be 1.17 to 1.26×, by an estimate from samples.
- **The rest of the gain is in counting references and in the helpers.** With the loop and the counting both for nothing, the median of the eight would be about 1.46×. By hand it is 1.70×, with as many blocks of memory. So native code that reaches 1.5× has to know which counts are not needed, and has to do in place what the helpers do.
- **A native tier would still pay for programs that call small functions and read fields, and make little:** `inventory` and `tree`, about 2×.
- **What the search found first was worth more.** Four faults of the interpreter gave the same eight programs 1.19× in the median. They are [experiment 55](55-four-faults-of-the-interpreter.md).

## Context

The roadmap item, under Performance:

> Whole-program typed AOT: extend the kernel IR from numbers and bools to records, structs, lists, strings and closures, so every function whose types the checker proves compiles to native code, with bytecode only for what stays dynamic

Experiments 2, 3, 4, 6, 7 and 44 took slices of it: numbers, bools, lists of numbers, fields of structs in a loop, closures called in a loop, a string built and measured in a loop. What builds strings, records or lists of values, or calls closures, is still bytecode, and that is what ordinary programs do.

The idea is to give every function the checker has typed a native form with Cranelift. Values stay as they are, 16 bytes in memory. There is no dispatch, a type the checker proved is not tested again, a field is read at a known offset behind one check of the shape, native functions call each other directly, and what is not worth inlining is a call into the runtime.

That is the largest change to Khipu so far, so the first question is what it could give.

## Hypothesis and thresholds, written before anything was measured

Native code makes ordinary programs at least **1.5×** faster, as the median of eight, and none slower than **1.05×**, the time to compile included.

The eight are `page`, `slugs` and `table` from experiment 43, `words`, `json`, `inventory` and `tree` from experiment 28, and `handler`, written for this: a router with three routes and an answer for the rest, called with four requests in turn, without sockets. They are measured on top of experiment 43, where built-ins read their arguments in place.

**The ceiling comes first**, from two sides:

1. *By hand.* Each of the eight is written in Rust over the same `Value`, making the same blocks, telling the collector of the same objects and calling the same built-ins. It reads what it can where it lies instead of counting a reference, keeps numbers in registers, and leaves out the time slices, the limit on recursion and the lines of errors. That is more than a compiler would reach. If the median of the eight is under **1.5×**, start-up included in both, native code is not built.
2. *By profile.* Where each program spends its time on the bytecode: the loop of the interpreter, counting references, the allocator, the collector, comparing and hashing, and the built-ins. It has to agree with the first, or one of the two is wrong and is looked at again.

**One kind of operation.** If the median misses, but one kind alone (calls between functions, fields of records, stepping through a list of values, comparing values) takes at least a third of the time in at least three of the eight, that kind is built. It is kept if at least two of the eight become **1.5×** faster and none is slower than 1.05×.

If the answer is no, the write-up says which part of the time would have to be attacked instead.

What I expect: `inventory`, `words` and `tree` pass 1.5× by hand, and the other five do not, because their time is in built-ins and the allocator.

## By hand

Milliseconds with start-up, the median of nine rounds. The interpreter was measured before and after the four faults of experiment 55 were mended, since they were found from the first run of this table.

| | before | four faults mended | by hand | by hand over before | by hand over mended |
|---|---|---|---|---|---|
| page | 147.5 | 106.5 | 83.8 | 1.75× | 1.27× |
| slugs | 103.8 | 73.5 | 61.8 | 1.67× | 1.18× |
| table | 145.6 | 109.1 | 77.8 | 1.86× | 1.40× |
| words | 191.3 | 174.7 | 27.9 | 6.75× | 6.19× |
| json | 224.5 | 216.0 | 218.6 | 1.02× | 0.99× |
| inventory | 219.3 | 181.5 | 10.7 | 19.7× | 16.5× |
| tree | 225.1 | 186.0 | 49.0 | 4.55× | 3.77× |
| handler | 123.1 | 113.1 | 55.8 | 2.19× | 2.01× |
| **median** | | **1.21×** | | **2.02×** | **1.70×** |

A second copy of the interpreter came to 1.00 in the median. So the first ceiling is over 1.5× and did not say no.

## By profile

The two ceilings had to agree, and they do not. By hand gives `handler` 2×, while the loop of the interpreter is about a quarter of its time.

An earlier reading of this experiment was that the programs by hand make fewer values. It was wrong, and counting the calls of `malloc` corrected it:

| | bytecode | by hand |
|---|---|---|
| page | 2,525,120 | 2,525,161 |
| slugs | 2,352,452 | 2,350,107 |
| table | 3,963,313 | 3,960,568 |
| words | 1,161,044 | 1,159,076 |
| inventory | 11,727 | 10,092 |
| tree | 1,967,239 | 1,966,150 |
| handler | 1,782,380 | 2,175,770 |

`json` was not counted. So what is saved by hand is all on the side of the interpreter, and more of it than the loop: references that are not counted since the value is read where it lies, and helpers such as the one that reads a field, which are functions outside the loop. How much each of the two gives was not measured apart.

## The draft

To decide between the two, the narrowest native form was built: Cranelift code that works on the interpreter's own slots and frames. Arithmetic, comparing, fields behind one check of the shape, indexing, loops over lists, text, records, and calls of built-ins are in it. A call of a Khipu function, a return, and every rare case go back to the bytecode at the same instruction.

The rule for the draft was 1.3× on both `page` and `handler`. **It was changed once, before the draft was first compiled:** after the four faults were mended `page` had only 1.27× left by hand, so it could not decide anything any more, and `handler` alone was to decide.

It gives the right output on all eight programs. Nothing else was tested with it. Processor cycles with start-up and compiling, the median of nine runs, in two rounds of the whole measurement:

| | draft over the interpreter | the same, if what is left of the interpreter's loop took no time | the interpreter, if its loop took no time |
|---|---|---|---|
| page | 1.06, 0.95 | 1.12, 1.02 | 1.17, 1.17 |
| slugs | 0.95, 1.02 | 0.96, 1.02 | 1.10, 1.07 |
| table | 1.00, 0.96 | 1.03, 1.01 | 1.23, 1.20 |
| words | 0.98, 0.97 | 1.01, 1.05 | 1.48, 1.58 |
| json | 0.93, 0.97 | 0.93, 0.97 | 1.00, 1.00 |
| inventory | 1.24, 1.30 | 2.05, 2.38 | 1.96, 1.84 |
| tree | 1.10, 1.08 | 2.19, 1.90 | 1.89, 2.56 |
| handler | 1.15, 1.09 | 1.26, 1.17 | 1.29, 1.38 |
| **median** | **1.03, 0.99** | **1.08, 1.03** | **1.26, 1.29** |

The last two columns are estimates from samples of a longer run. The second is what direct calls between native functions could give at most, since those are what the draft lacks. The third is **not a limit for native code**: it frees only the loop, and neither the counting nor the helpers outside it. With the counting for nothing as well, by the shares of the second round:

| page | slugs | table | words | json | inventory | tree | handler | median |
|---|---|---|---|---|---|---|---|---|
| 1.25 | 1.22 | 1.30 | 2.38 | 1.01 | 3.23 | 4.17 | 1.61 | 1.46 |

That is close to 1.5×, and the helpers are not in it. So the ceilings do not say no. The draft does, for its own design.

Instructions of the bytecode that were still interpreted:

| | interpreted before | with the draft | times native code was left |
|---|---|---|---|
| handler | 10.7 million | 1.3 million | 0.52 million |
| page | 6.4 million | 1.8 million | 0.56 million |
| inventory | 61 million | 20 million | 10 million |

Compiling is not what holds it back. On `handler` with six times the requests the draft saves 9% of the processor's instructions, and on the short run 7%.

## One kind of operation

The second way to a yes was one kind that takes a third of the time in three of the eight. Shares by kind, after the four faults were mended:

| | calls | fields | comparing | stepping and indexing | built-ins |
|---|---|---|---|---|---|
| page | 27% | 0% | 0% | 0% | 44% |
| slugs | 35% | 0% | 0% | 0% | 55% |
| table | 18% | 0% | 0% | 11% | 37% |
| words | 4% | 0% | 25% | 23% | 7% |
| json | 2% | 0% | 0% | 0% | 89% |
| inventory | 16% | 14% | 11% | 6% | 0% |
| tree | 18% | 21% | 4% | 0% | 0% |
| handler | 16% | 11% | 1% | 5% | 36% |

Up to 26% of the samples could not be given to a kind. Calls pass a third once, in `slugs`, and nothing else does. So no kind is built.

## What would have to be attacked instead

For native code, what the next design has to do and this one does not:

- no reference counts where a value is only read;
- the helpers inlined, such as reading a field;
- calls between Khipu functions that never touch the bytecode.

Two estimates say what that could give in the median: 1.46× with the loop and the counting for nothing, from one round of samples, and 1.70× by hand. Neither was reached by anything a compiler made.

### Counting, which the bytecode could save by itself

A build that notes every count that goes up gives the number, and two builds that take and give back each count one and three times more give the price: 7 to 13 cycles for a count up and the count down that belongs to it. The price is on the high side, since the added pairs are not as well folded into the code around them as the real ones. So all shares here are *at most*. They are for the counting alone: an instruction that no longer puts the value on the stack saves a little more.

| | counts changed in a run, up and down | all of them, share of the cycles | of these, a value loaded only to be read | which would give at most |
|---|---|---|---|---|
| words | 37.9 million | 24% | 72% | 1.20× |
| inventory | 62.1 million | 40% | 32% | 1.15× |
| table | 8.0 million | 9% | 91% | 1.09× |
| page | 9.4 million | 13% | 58% | 1.08× |
| handler | 9.8 million | 11% | about 35% | 1.04× |
| tree | 21.6 million | 10% | none | 1.00× |

`slugs` changes about 4 million, 5% in all, and `json` 1.5 million, under 1%.

The largest place in each of the three programs that were asked about:

| | where | counts changed | at most | can the bytecode avoid it alone? |
|---|---|---|---|---|
| page | `Html.escape` loads a text and ten constants for its five calls of `replace` | 4.6 million | 6.5% | yes, a built-in only reads its arguments |
| table | the list, the record and the name are loaded to be indexed: `cells[1]`, `sums[city]` | 3.9 million | 4.4% | yes, the instruction can read them where they lie, as `IndexLocals` does for two locals |
| handler | a `for` holds the item it is at: the routes, and the search through `items` | 1.5 million | 1.7% | not simply, since the loop may change the list it goes through |

None of these is worth much on its own. What they share with `words` and `inventory` is one pattern: a value is put on the stack, counted, read by the next instruction and dropped. `entry[0] == word` does it three times.

**Proposed as an experiment, not built:** an operand that an index, a comparison or a built-in only reads is read where it lies, a local, a constant or a field, without being counted. It should be kept if at least two of the eight programs are **1.1×** faster, none of the eight and none of the suite is slower than 1.02×, and at least 2,000 generated programs give the same answers. The table says 1.20× for `words` and 1.15× for `inventory` at most, so the room is small. The value must stay alive while it is read, also when a built-in changes the list or record it came from, and that is where such a change could go wrong.

### Memory

Native code cannot give this at all, since the programs by hand make as many blocks. The shares are of the whole time of the program on the bytecode, from three runs of samples. *At most* is what would be saved if the cost named beside it were gone completely.

| | where | what is made without need | at most |
|---|---|---|---|
| 1 | `split` and `lines`, in `table` | a string for each part. Of four cells in a line one is never read and two only become numbers. Making the parts takes 16%, and freeing at a return or a `Pop`, most of it these parts, 20% | 36% of `table` |
| 2 | `Html.escape`, in `page` | five calls of `replace` in a row, and each makes a new string, also when it finds nothing. One pass makes one. Four fifths of the 21% spent making them, and most of the 10% spent freeing at a return or a `Pop` | 25% of `page` |
| 3 | `"<td>" + x + "</td>"`, in `page` | the first `+` copies the constant, and that copy and then its result grow. The same text written with `${}` is made once, with room for all of it | 14% of `page` |

The searching that `replace` does five times is another 20% of `page`. One pass would save part of it, which is not in the table. In `handler` nothing is as large. Its largest place was JSON: `Json.parse` and `Json.stringify` built the whole value a second time as a tree of the JSON library, and making and counting there took 10% of `handler`. [Experiment 42](42-json-without-a-tree.md) has taken that tree away since, so the shares of `handler` above are from before it.

The second and the third are small changes. The first is not: a part that points into its line keeps the line alive, and a string would get a second form.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24 |
| base | experiment 43 for the table by hand; experiment 55 on `main` at 798d882 for the draft and the shares |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/51-every-typed-function-native
cp $E/hand.rs examples/ && cargo build --release --example hand
python3 $E/measure.py 9 <khipu before>,<khipu mended> <hand>
python3 $E/bound.py <khipu> <khipu with the draft>
python3 $E/where.py <khipu, built with line tables>
git apply $E/counts.patch   # then build with COUNTS=9, COUNTS=1 and COUNTS=3
TOP=30 python3 $E/pair.py <khipu> <COUNTS=9> <COUNTS=1> <COUNTS=3>
clang -O2 -dynamiclib -o allocations.dylib $E/allocations.c && DYLD_INSERT_LIBRARIES=./allocations.dylib <khipu> $E/handler.kp
```

The draft is not in `main`. It is kept on its own branch, about 1,900 lines, and nothing in `src/` was changed by this experiment.

## Limits

- The draft and the interpreter were compared by cycles, not by time, and cycles move by several percent between runs: `json`, which hardly touches the interpreter, came to 0.93 and 0.97.
- The eight programs are small. A larger one compiles more functions that run for a shorter time, which is worse for native code, not better.
- `handler` runs without sockets, so a real server spends an even smaller share in the interpreter.
