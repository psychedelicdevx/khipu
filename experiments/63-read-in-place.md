# Experiment 63 — values read where they lie

**Verdict: yes. A program that searches a list is 1.43× faster, one that reads records 1.13×, the median of the eight is 1.046×, just over the 1.04× that was asked, and no program is slower beyond the spread. Every answer, error and line is the same. The change is in `src/`.**

## Context

The bytecode works on a stack. To compare `entry[0]` with `word` it puts the list on the stack, takes the item out of it, puts the word beside it, compares the two and drops them. Each of the three is counted up when it is put there and down when it is dropped, and nobody could have taken it away in between. [Experiment 51](51-every-typed-function-native.md) counted these pairs in eight ordinary programs and put a price on them: at most 1.20× for `words` and 1.15× for `inventory`, and less for the others. It proposed to read such a value where it lies, in its local, its constant or its field, and left that open.

Some instructions do it already. `IndexLocals` indexes one local by another, `GetLocalField` reads a field of a local, `UpdateLocal` changes a local in place, and since [experiment 55](55-four-faults-of-the-interpreter.md) a comparison of two strings no longer counts. Experiments 56 and 58 have changed how text is read and built since the numbers of experiment 51 were taken, so they have to be taken again.

## Hypothesis and thresholds

Written before anything was measured.

**First the ceiling.** On today's `main` the eight programs of experiment 55 (`page`, `slugs`, `table`, `words`, `json`, `inventory`, `tree`, `handler`) are run by a build that notes every count that goes up, by instruction. From that comes how many counts a run makes, where, and how many belong to a value that is only read by the next instructions and dropped. Then the two hottest pairs of instructions are done in place by a rough draft. If fewer than two of the eight can gain 1.1×, the experiment ends there.

**Then what is built**, against `main`:

1. At least two of the eight are 1.1× faster, and the median of the eight is at least 1.04×.
2. None of the eight and none of the programs in `benchmarks/` is slower than 1.02 times what it took, beyond the spread of a copy of `main`.
3. Compiling takes at most 1.1 times as long.
4. Under 400 lines are added to `src/` in all, tests not counted, and no new `unsafe`.
5. 3,000 random programs give the same output, errors, notes and lines as `main`, by generators that find two mistakes put in on purpose.

## The ceiling

What a run counts up, in millions, from a build that notes every count (`counts.py`). *Read and dropped* is a value that the next instruction which takes it only reads, with nothing in between that could change it.

| | counted up | read and dropped | read by a built-in | given to a function | the function called | item of a `for` | kept |
|---|---|---|---|---|---|---|---|
| words | 18.9 | 72% | 0% | 0% | 0% | 25% | 3% |
| table | 4.0 | 50% | 42% | 0% | 0% | 7% | 1% |
| inventory | 31.0 | 35% | 0% | 32% | 16% | 16% | 0% |
| tree | 10.8 | 18% | 0% | 18% | 55% | 0% | 9% |
| handler | 4.6 | 18% | 14% | 9% | 10% | 16% | 32% |
| slugs | 2.2 | 4% | 56% | 0% | 0% | 0% | 39% |
| page | 2.0 | 0% | 21% | 21% | 24% | 3% | 31% |
| json | 0.7 | 0% | 0% | 0% | 0% | 0% | 100% |

Only the first column of shares can be saved by reading in place. A built-in takes its arguments as one slice of values, so they have to lie side by side; a value given to a function is held by that function; and the item of a `for` has to stay alive when the loop changes the list.

The two hottest pairs are `entry[0] == word` in `words`, which counts the list, the item and the word, and `item.name != name` in `inventory`, which counts the field and the name. A rough draft that does the two in place needed 1.69 and 1.25 times fewer cycles, so the experiment went on.

## What was built

Five instructions join two that follow each other, as others already do:

1. `x == none` reads `none` from the constants. It was put on the stack as a value before, so this comparison was never joined with the jump behind it.
2. `IndexLocalConst` and `IndexLocal` read a list, or an index, in its local.
3. `BinaryLocal` and `JumpUnlessLocal` read the right side of an operator in its local.
4. `PeekLocalItem` and `PeekLocalField` stand where an item or a field is read and the next instruction is a jump that compares it with a local or a constant. They look at that next instruction, compare where the value lies, and go on behind it.

The fourth does so only for two numbers, two strings, or `none` on one side. In every other case, an index that is not there, a field nobody has, a list compared with a list, it puts the value on the stack as before and lets the next instruction do its work. So each error still comes from the instruction, and the line, it came from before.

Nothing can change a value while it is read, since a comparison and an index run no code of the program. A right side that does, `xs[0] == put(xs, 1)`, is not a local and not a constant, so its left side is counted and kept as before.

## Does it add up?

Experiment 51 gave `words` at most 1.20×, and the draft gave 1.6. So the clean version was built twice more, with every count it saves taken and given back once, and three times.

| `words` | instructions | cycles |
|---|---|---|
| `main` | 4,240 million | 1,061 million |
| in place, its counts put back three times | 4,523 | 1,157 |
| in place, its counts put back once | 3,517 | 860 |
| in place | 2,850 | 700 |

`main` counts 18.94 million values up and the new version 5.89, so 13.05 million pairs of a count up and a count down are gone. Putting them back costs 160 million cycles, 12.3 a pair, and 11.4 by the build with three. That alone is 1.18×, which is what experiment 51 said. The other 201 million cycles of the 361 are 48 for each of the 4.16 million turns of the inner loop. A turn takes three instructions of the bytecode instead of seven, so it is 12 cycles for each of the four that are gone, with the values they put on the stack and took off it. That was left out of the estimate, which said so.

What each part gives, by instructions of the processor, from one build in which the parts are switched on one after the other:

| | none of them | + `none` | + index | + right side | + item | + field instead | all |
|---|---|---|---|---|---|---|---|
| words | 0.99 | 0.99 | 1.18 | 1.29 | 1.49 | 1.29 | 1.49 |
| inventory | 0.99 | 0.99 | 0.99 | 1.06 | 1.06 | 1.16 | 1.16 |
| tree | 0.99 | 1.09 | 1.08 | 1.08 | 1.09 | 1.09 | 1.08 |
| table | 0.99 | 1.00 | 1.04 | 1.04 | 1.04 | 1.04 | 1.03 |
| handler | 0.99 | 1.00 | 1.00 | 1.02 | 1.01 | 1.04 | 1.04 |

Every part is worth something somewhere, so all of them stay. This was counted beside other work on the machine, where cycles moved by up to a quarter and instructions by less than one percent.

## Results

Milliseconds with start-up, the median of eleven rounds and the range. `again` is a copy of `main`, run in turn with the others. A ratio above 1 is faster than `main`.

| | `main` | again | now | again | now |
|---|---|---|---|---|---|
| words | 190.5 (186.3 to 207.4) | 187.6 (186.8 to 209.9) | 132.8 (128.7 to 145.8) | 1.02× | 1.43× |
| inventory | 197.2 (185.3 to 200.5) | 196.8 (187.2 to 199.4) | 175.1 (168.5 to 177.7) | 1.00× | 1.13× |
| tree | 196.1 (192.2 to 218.8) | 195.7 (192.0 to 219.5) | 186.4 (185.1 to 192.7) | 1.00× | 1.05× |
| table | 132.6 (120.1 to 150.9) | 131.0 (120.3 to 152.1) | 126.5 (115.6 to 168.0) | 1.01× | 1.05× |
| handler | 97.6 (94.7 to 100.5) | 96.7 (95.1 to 99.3) | 93.6 (92.6 to 96.3) | 1.01× | 1.04× |
| json | 82.0 (78.4 to 83.4) | 82.8 (78.6 to 85.3) | 81.2 (78.2 to 84.7) | 0.99× | 1.01× |
| slugs | 76.5 (73.8 to 97.8) | 77.0 (74.2 to 82.5) | 77.9 (75.1 to 129.6) | 0.99× | 0.98× |
| page | 42.3 (40.7 to 79.7) | 44.0 (41.6 to 84.8) | 44.3 (42.2 to 86.4) | 0.96× | 0.96× |
| **median** | | | | 1.00× | **1.046×** |

The median stands between `table` and `handler`, and each of the two gains less than its range is wide. So it was looked at a second way, by the work of the processor, eleven rounds of the same two builds:

| | words | inventory | tree | table | handler | json | slugs | page | median |
|---|---|---|---|---|---|---|---|---|---|
| instructions | 1.46 | 1.15 | 1.09 | 1.04 | 1.03 | 1.00 | 1.00 | 0.99 | 1.035 |
| cycles | 1.52 | 1.11 | 1.04 | 1.00 | 1.01 | 1.04 | 1.00 | 0.99 | 1.025 |

The two large gains and the one of `tree` stand in all three. The median reaches 1.04 by the clock, which is what was asked, and not by the other two. Read it as a gain for programs that compare in a loop, and as nothing or little for the rest. `page` came out at 0.96 beside a copy of `main` that came out at 0.96 as well; it carries out 1.5% more instructions than before.

An earlier timing is not used. It was cut off after five programs, in a disturbed hour in which single runs took five times as long, and had `words` at 1.54, `table` at 1.04, `page` at 0.99, `slugs` and `json` at 0.98.

The suite, seven rounds:

| | `main` | again | now | again | now |
|---|---|---|---|---|---|
| fib | 20.2 (19.8 to 20.3) | 20.2 (19.3 to 23.4) | 20.1 (20.1 to 20.4) | 1.00× | 1.00× |
| fib_iterative | 14.3 (14.1 to 14.5) | 14.4 (14.0 to 15.0) | 14.4 (13.9 to 14.8) | 0.99× | 1.00× |
| loop | 24.5 (22.5 to 24.8) | 24.7 (23.1 to 25.0) | 24.6 (23.5 to 24.8) | 0.99× | 1.00× |
| nested_loops | 6.3 (6.1 to 6.6) | 6.4 (6.2 to 6.5) | 6.4 (6.2 to 6.5) | 0.98× | 0.98× |
| sieve | 20.1 (16.3 to 23.1) | 21.1 (16.1 to 27.6) | 19.1 (16.2 to 26.2) | 0.95× | 1.05× |
| matrix | 7.0 (6.7 to 7.3) | 7.1 (6.9 to 7.2) | 7.1 (6.9 to 7.3) | 0.99× | 0.98× |
| mandelbrot | 5.1 (4.8 to 5.3) | 5.0 (4.8 to 5.2) | 5.1 (5.0 to 5.4) | 1.03× | 0.99× |
| lists | 13.3 (13.0 to 13.5) | 13.2 (13.0 to 13.3) | 13.2 (13.0 to 13.6) | 1.01× | 1.01× |
| list_index | 7.1 (6.8 to 7.6) | 7.2 (7.0 to 7.3) | 7.2 (6.9 to 7.7) | 0.99× | 0.99× |
| records | 6.1 (5.9 to 6.7) | 6.3 (6.0 to 6.8) | 6.1 (5.7 to 6.6) | 0.98× | 1.00× |
| struct_list | 5.4 (5.1 to 5.9) | 5.5 (5.2 to 5.7) | 5.5 (5.2 to 5.7) | 0.98× | 0.97× |
| strings | 25.7 (25.1 to 26.8) | 25.9 (25.7 to 26.8) | 26.0 (25.8 to 27.2) | 0.99× | 0.99× |
| calls | 5.2 (4.7 to 5.7) | 5.2 (5.0 to 5.3) | 5.2 (4.8 to 5.8) | 0.99× | 1.00× |
| closures | 7.2 (6.9 to 7.9) | 7.3 (7.0 to 7.8) | 7.2 (7.0 to 7.3) | 0.98× | 1.00× |
| locals | 10.5 (10.0 to 10.9) | 10.3 (9.7 to 10.4) | 10.3 (10.2 to 11.1) | 1.02× | 1.02× |
| globals | 7.1 (6.9 to 7.7) | 7.0 (6.6 to 7.4) | 6.9 (6.8 to 7.1) | 1.02× | 1.03× |
| record_access | 12.5 (10.6 to 13.9) | 11.4 (10.9 to 14.9) | 11.6 (10.8 to 14.3) | 1.10× | 1.08× |
| struct_access | 10.8 (10.2 to 12.0) | 10.7 (10.4 to 12.2) | 10.7 (10.1 to 11.5) | 1.01× | 1.01× |
| parallel | 50.4 (46.2 to 51.0) | 48.6 (47.8 to 54.4) | 46.9 (46.5 to 50.0) | 1.04× | 1.07× |
| empty | 3.1 (2.7 to 3.2) | 2.9 (2.7 to 3.2) | 3.0 (2.9 to 3.3) | 1.05× | 1.05× |
| **median** | | | | 0.99× | 1.00× |

`nested_loops`, `matrix` and `struct_list` are at 0.97 to 0.98, each within a hundredth of the copy of `main` beside it, and they run in native code, which has not changed.

Compiling: a program of 36,000 lines that only defines functions takes 54.3 ms (50.5 to 67.7) on `main`, 55.0 as a copy and 56.0 (51.8 to 126.2) now, 1.03 times as long.

| asked | reached |
|---|---|
| 1.1× on two of the eight | `words` 1.43×, `inventory` 1.13× |
| median at least 1.04× | 1.046× by the clock |
| nothing slower than 1.02 times, beyond the spread | nothing |
| compiling at most 1.1 times as long | 1.03 |
| under 400 lines in `src/`, no new `unsafe` | 182 net, none |
| 3,000 random programs the same | 3,100 on the merged build, 5,672 before it |

## Is every answer the same?

`generate.py` writes programs that compare items, fields and locals in loops, in functions that captured a variable, in `match` and in tasks. `edges.py` writes files of about 27 tests, each at an edge: an index that is out of range, a half, or a name; a field that is missing or a method; `none` where a list should be; `NaN`; lists, records, structs and enums compared by value; a right side that changes the list or the record the left side was read from; a list that a task changes; contracts and examples, which show the values in their message; and things of several shapes read one after the other at one place. `khipu test` shows each error with its notes, so one file compares many. `compare.py` runs both builds, and with `tapes` lets each replay what the other recorded.

| | programs | different |
|---|---|---|
| `generate.py`, merged build | 1,800 | 0 |
| `edges.py`, merged build, 997 kinds of ending | 1,000 | 0 |
| recorded and replayed across the builds | 300 | 0 |
| the same three before the merge | 2,550 | 0 |
| the generator of experiment 55 | 700 | 0 |
| three more, for texts by index, texts built in one go, and small functions | 2,422 | 0 |

Three wrong versions were built to see whether this would find a mistake:

| | first `edges.py` | as it is now |
|---|---|---|
| a field is looked up by the number of fields and not by the shape | 1 of 100 files | 67 of 100 |
| an index of 0.5 reads the first item | 1 of 100 | 21 of 100 |
| `!=` on two kinds of value is true and no error | 14 of 100 | 12 of 100 |

One file in a hundred was too few, so the test with things of several shapes was added, and everything was compared again. `generate.py` finds none of the three in 300 programs. It covers ordinary programs, and the edges rest on the other one.

The five new tests hold on `main` as well: they say what a comparison did before, in which order it reads, which error it gives with which line and notes, and what it costs.

## What was left out

- **Moving a value out of a local at its last use.** It would save one count of six in `inventory`, at most 6% of its cycles, and little in the others, and an error could then no longer show the value of that local without knowing where it went.
- **Arguments of built-ins.** They are 56% of the counts in `slugs` and 42% in `table`, but these programs count so little for the work they do that it would be worth 4% at most, for another way to call every built-in.
- **The function that is called** is counted once for each call, 55% of the counts in `tree` and at most 7% of its cycles. It is not an operand, so not looked at here. It is the largest place that is left.
- **Setting an item**, `xs[0] = x`, still counts the list, and `a.x == b.x` counts both fields.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24 |
| base | `main` at 677b3c5 for the ceiling and the parts, at c714717 for the times and the last comparison |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/63-read-in-place
git apply $E/counts.patch                         # then build with COUNTS=9
python3 $E/counts.py <khipu that counts>
git apply $E/parts.patch                          # then build as it is, and with PAIRS=1 and PAIRS=3
python3 $E/work.py 9 <khipu of main> <khipu with parts>@nxb <khipu with parts>@nxbif
python3 experiments/55-four-faults-of-the-interpreter/measure.py programs 11 <khipu of main> <khipu of the branch>
python3 experiments/55-four-faults-of-the-interpreter/measure.py suite 7 <khipu of main> <khipu of the branch>
python3 $E/compiling.py 9 <khipu of main> <khipu of the branch>
python3 $E/compare.py <khipu of main> <khipu of the branch> 400000 1800 programs    # or edges, or tapes
```

The parts are `n` for `none`, `x` for the index, `b` for the right side, `i` for the item and `f` for the field.

## Limits

- The eight programs were chosen by experiment 51 because they spend their time in the bytecode, and one of them, `words`, does little else than the comparison that was made faster.
- The cycles in the section on adding up were counted while other work ran. The price of a pair, 11 to 12 cycles, is from one program and one processor.
- Times and cycles of a run moved by several percent. A gain of 1.04 on one program is not told apart from noise by them, only by the instructions.
- An item compared with an item or a field on the right side, and a text read by index, take the way they took before.
