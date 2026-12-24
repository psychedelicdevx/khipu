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
