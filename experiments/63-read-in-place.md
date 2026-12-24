# Experiment 63 — values read where they lie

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
