# Experiment 59 — small functions put inline

## Context

People write `fn price(item: Item) -> number { return item.net * 1.2 }` and call it a million times. Three earlier experiments met what that costs:

- [Experiment 21](21-llvm-ceiling.md) found that small calls are where clang leads Khipu's native code by the most: `closures` 6.4× and `calls` 2.0×. Its last section names putting small kernels inline as the next thing to try.
- [Experiment 26](26-native-door.md) made a call from the bytecode into native code cheaper. It still loses 4 to 6 ns.
- [Experiment 51](51-every-typed-function-native.md) wrote eight programs by hand in Rust, and `inventory` and `tree`, which call small functions and read fields, gained the most after `words`. It did not say how much of that is the call.

## Hypothesis and thresholds, written before anything was measured

Putting small functions into the place that calls them makes programs that are built of small functions at least 1.3× faster.

**The ceiling comes first.** Six programs: `calls` and `closures` from the suite, `inventory`, `tree` and `words` from experiment 28, `handler` from experiment 55. In each, the small functions are put inline by hand in the Khipu source, and the same `khipu` runs both. That is what a perfect inliner would give, in the kernel IR or in the bytecode compiler. Nothing is built unless the ceiling is at least **1.3×** on three of the six.

How the ceiling is measured:

- The time of the whole process, start-up included, as the median of at least nine interleaved runs. The original runs twice in each round, and the second copy says how much the machine alone gives.
- `calls` and `closures` run at ten times their sustained size, 30 and 50 million turns, since at the sustained size start-up is a large part of the time.
- Where there is a choice in how to write the inlined program, the faster one counts, as long as it does what the original does.
- `tree` calls itself, and no inliner removes that. It is written with one and with two levels put inline, and the faster counts.

If the ceiling is there, what is built is kept only if all of this holds:

- at least 1.3× on three of the six, and 1.1× as the median of the six;
- nothing in the suite, and none of the eight programs of experiment 55, slower than 1.02×;
- the time to compile at most 1.2×;
- 2,500 generated programs with nested small functions, errors inside them, contracts and functions that are given new values answer as before, errors and their lines included;
- fewer than 500 lines in `src/`.

What must not change: the line and the list of calls below an error, the limit on recursion, `costs` and the turns charged, `requires` and `ensures`, a function given a new value while the program runs, the names a profiler shows, recording and replay. A function for which one of them stands in the way is left out, and counted.

## The ceiling

Milliseconds for the whole process, the median of fifteen runs with the range.

| | as it is | once more | inline by hand | |
|---|---|---|---|---|
| `calls` | 33.4 (24.0 to 41.3) | 33.5 | 20.0 (18.9 to 22.1) | **1.67×** |
| `closures` | 157.9 (157.5 to 159.4) | 158.1 | 38.1 (37.9 to 38.7) | **4.14×** |
| `inventory` | 182.6 (180.6 to 184.6) | 183.4 | 131.5 (128.3 to 136.2) | **1.39×** |
| `tree` | 186.2 (182.9 to 193.3) | 186.0 | 156.8 (153.0 to 170.2) | 1.19× |
| `words` | 175.7 (172.0 to 180.7) | 174.8 | 173.3 (172.0 to 175.7) | 1.01× |
| `handler` | 102.1 (99.4 to 106.0) | 102.0 | 97.2 (95.3 to 98.7) | 1.05× |

Three of the six are over 1.3×, so there is something to build. The median is 1.29×. At the sustained size of the suite, with start-up a larger share, `calls` gives 1.14× and `closures` 2.83×.

`tree` was written five ways: one level put inline 0.91×, two levels 1.19×, and with the test for `none` in front of each call that is left 1.14× and 1.14×; that test alone 0.91×. So a function put into itself once costs more than it saves.

Which calls count, and what stops them today:

| | the call | what stops it |
|---|---|---|
| `calls` | `identity(i)`, 1 for each turn | nothing: the loop and the function are native code, and the call between the two is made |
| `closures` | `next()`, 1 for each turn | the same, and `count`, the closure's variable, is read from memory and written back each time |
| `inventory` | `sell(item, wanted)`, 5 million | a record with a string in it and a comparison of strings: neither the loop nor the function can be native, so it is a call from the bytecode |
| `tree` | `build` and `walk`, 5.9 million | the same, and both call themselves |
| `words` | `count`, 500 | it is not small, and nothing else is called: the time is in its loop |
| `handler` | several for each request, most of them functions of the prelude around one built-in | most of those are entered without a frame since experiment 55, and the three handlers are called through a value |

So the calls that count are of two kinds, in two places: between two native functions, and between two functions on the bytecode.
