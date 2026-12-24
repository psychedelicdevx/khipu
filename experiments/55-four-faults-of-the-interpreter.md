# Experiment 55 — four faults of the interpreter

**Verdict: yes. Eight ordinary programs are 1.19× faster in the median and up to 1.39×, no program is slower, and every answer is the same. The change is in `src/`.**

## Context

Experiment 51 asks what a native form for every typed function could give. To find the ceiling it wrote eight programs by hand in Rust over the interpreter's own values, and `inventory` and `words` came out 20 and 7 times faster. That is more than a missing compiler explains, so the bytecode was looked at first. Four things in it were slow without any need. They are mended here on their own, since they help every program and need no native code.

## What was slow

1. **Comparing two strings counted references.** `==` on anything but two numbers cloned both values, compared, and dropped both. A string that is compared with a constant in a loop paid for two counts up and two down each time. `holds` in `src/value.rs` compares two strings, or anything with `none`, where they lie.
2. **A field was found by its shape and then compared by name as well.** The name has to be compared in `record[key]`, where it can be another one each time. In `record.field` it is part of the instruction, and the shape alone decides. [Experiment 7](7-flat-typed-structs.md) did this for structs. Records now do the same.
3. **A loop that native code had refused gathered its variables at every start.** The interpreter collected the values of all variables of the loop, asked for native code, was told no, and threw them away. An inner loop with a string in it did that for every turn of the outer one. It now asks first.
4. **A method such as `text.len()` was a call that made a call.** Methods of built-in types are functions of the prelude, and 71 of them only hand their arguments to a built-in. Each needed its name looked up in a hash table, a frame, two instructions and a return. Such a function is now marked when the prelude is compiled, and the call goes to the built-in on the arguments where they lie. The last 64 methods are remembered by the address of their name.

## Hypothesis and thresholds

The first two lines were set after the four changes had been timed once in experiment 51, where they gave 1.21 in the median of the eight programs. So the gain itself is no prediction. What was open is whether it stands on today's `main`, whether anything else gets slower, and whether every answer is the same. The third line was set before the fifth change was timed.

1. The eight programs of experiment 51 are faster in the median, and none of them, nor any program of the suite in `benchmarks/`, is slower than 1.02 times what it took.
2. Every answer, error, line, trace and charge is the same, in at least 2,000 generated programs and in tests aimed at the places where something remembered could be wrong.
3. A fifth change, which remembers the methods of a struct and the fields of a struct that is built, is taken only if it gives at least 2% somewhere and loses nowhere.

## Results

Milliseconds with start-up, the median of nine rounds and the range. `again` is a copy of `main`, run in turn with the others, and shows what the machine alone does. A ratio above 1 is faster than `main`.

| | `main` | again | now | again | now |
|---|---|---|---|---|---|
| page | 148.9 (144.1 to 165.4) | 148.5 (143.0 to 155.4) | 108.7 (105.3 to 118.5) | 1.00× | 1.37× |
| slugs | 103.4 (101.4 to 110.6) | 105.1 (101.3 to 110.5) | 74.6 (71.7 to 78.2) | 0.98× | 1.39× |
| table | 148.3 (143.3 to 149.8) | 144.1 (141.3 to 149.4) | 109.6 (105.8 to 121.2) | 1.03× | 1.35× |
| words | 193.9 (191.3 to 198.9) | 194.7 (193.6 to 200.7) | 173.4 (171.4 to 180.3) | 1.00× | 1.12× |
| json | 216.9 (214.9 to 225.3) | 218.9 (217.8 to 238.6) | 215.3 (212.3 to 222.8) | 0.99× | 1.01× |
| inventory | 213.8 (211.9 to 217.7) | 213.5 (212.8 to 217.1) | 182.9 (181.4 to 184.7) | 1.00× | 1.17× |
| tree | 223.6 (219.6 to 225.9) | 221.9 (221.1 to 225.8) | 185.9 (183.9 to 191.1) | 1.01× | 1.20× |
| handler | 122.8 (121.1 to 125.6) | 122.2 (120.8 to 124.6) | 109.2 (108.0 to 110.3) | 1.00× | 1.13× |
| **median** | | | | 1.00× | **1.19×** |

The suite, seven rounds, at the sizes of its sustained runs:

| | `main` | again | now | again | now |
|---|---|---|---|---|---|
| fib | 19.1 (18.5 to 19.7) | 19.1 (19.0 to 19.2) | 19.2 (18.9 to 22.6) | 1.00× | 0.99× |
| fib_iterative | 13.6 (13.3 to 14.5) | 13.5 (13.4 to 13.7) | 13.5 (13.4 to 13.9) | 1.01× | 1.01× |
| loop | 22.4 (21.9 to 23.2) | 22.6 (22.0 to 23.2) | 22.5 (21.8 to 23.1) | 0.99× | 0.99× |
| nested_loops | 5.9 (5.8 to 6.1) | 5.9 (5.8 to 6.1) | 6.0 (5.9 to 6.1) | 1.01× | 1.00× |
| sieve | 15.4 (14.7 to 15.7) | 15.3 (15.1 to 15.4) | 15.3 (15.1 to 15.4) | 1.01× | 1.01× |
| matrix | 6.5 (6.3 to 6.8) | 6.4 (6.3 to 6.7) | 6.5 (6.2 to 6.6) | 1.01× | 1.00× |
| mandelbrot | 4.8 (4.6 to 5.0) | 4.8 (4.6 to 4.9) | 4.7 (4.6 to 5.0) | 1.00× | 1.01× |
| lists | 12.5 (12.3 to 20.0) | 12.4 (12.3 to 12.6) | 12.4 (12.2 to 12.4) | 1.01× | 1.01× |
| list_index | 6.8 (6.6 to 6.8) | 6.9 (6.6 to 7.0) | 6.8 (6.6 to 6.9) | 0.99× | 0.99× |
| records | 5.5 (5.5 to 5.8) | 5.6 (5.5 to 5.8) | 5.6 (5.4 to 5.7) | 0.99× | 0.99× |
| struct_list | 4.9 (4.7 to 4.9) | 4.8 (4.8 to 4.8) | 4.7 (4.6 to 4.9) | 1.02× | 1.03× |
| strings | 25.1 (24.7 to 25.8) | 25.1 (24.7 to 25.7) | 24.9 (24.8 to 25.7) | 1.00× | 1.00× |
| calls | 5.6 (5.4 to 6.2) | 5.5 (5.3 to 6.4) | 5.6 (5.4 to 6.1) | 1.01× | 1.00× |
| closures | 18.4 (18.3 to 18.6) | 18.3 (18.2 to 18.6) | 18.3 (18.2 to 18.4) | 1.01× | 1.01× |
| locals | 9.9 (9.4 to 10.0) | 10.0 (9.7 to 10.0) | 9.7 (9.4 to 10.0) | 0.99× | 1.02× |
| globals | 7.7 (7.4 to 9.0) | 9.1 (7.8 to 11.9) | 8.0 (7.6 to 11.5) | 0.85× | 0.96× |
| record_access | 9.6 (9.5 to 9.9) | 9.7 (9.5 to 10.1) | 9.6 (9.5 to 9.9) | 0.99× | 1.01× |
| struct_access | 9.0 (8.7 to 9.3) | 9.0 (8.8 to 9.3) | 9.1 (8.8 to 9.3) | 1.00× | 1.00× |
| parallel | 43.4 (42.7 to 44.3) | 43.0 (42.1 to 44.4) | 43.6 (42.0 to 44.2) | 1.01× | 0.99× |
| empty | 2.6 (2.4 to 2.8) | 2.6 (2.5 to 2.8) | 2.6 (2.4 to 2.7) | 0.99× | 0.99× |
| **median** | | | | 1.00× | 1.00× |

One row is over the limit by the letter: `globals` took 8.0 ms where 7.7 was measured before, 1.04 times as long. In the same row the copy of `main` took 9.1, so the machine was disturbed there. It was looked at again without a clock: both builds carry out 203.7 and 203.6 million instructions, and over 25 runs the new one takes 6% fewer cycles. So it is not slower. The other 18 programs that do no work in parallel are within 0.2% in instructions as well, and `parallel` takes 4% fewer.

What each step does to the work of a program, in millions of instructions the processor carried out, counted and not timed:

| | `main` | + 1, strings | + 2, fields | + 3, loops | + 4, methods | `main` over all four |
|---|---|---|---|---|---|---|
| page | 3,734 | 3,747 | 3,726 | 3,755 | 3,020 | 1.24 |
| slugs | 2,481 | 2,488 | 2,494 | 2,518 | 2,012 | 1.23 |
| table | 3,692 | 3,684 | 3,677 | 3,678 | 3,017 | 1.22 |
| words | 4,869 | 4,461 | 4,415 | 4,063 | 4,091 | 1.19 |
| json | 6,224 | 6,271 | 6,230 | 6,226 | 6,212 | 1.00 |
| inventory | 6,480 | 5,956 | 5,395 | 5,406 | 5,502 | 1.18 |
| tree | 5,396 | 4,982 | 4,609 | 4,627 | 4,692 | 1.15 |
| handler | 2,828 | 2,809 | 2,780 | 2,761 | 2,552 | 1.11 |

Each step helps other programs: the first and the second `inventory` and `tree`, the first and the third `words`, the fourth the programs that work with text. The fourth costs `inventory` and `tree` 1 to 2% more instructions, since every call now asks first whether it can go without a frame.

## The fifth change

It was built on the four and timed against them in 11 rounds:

| page | slugs | table | words | json | inventory | tree | handler | median |
|---|---|---|---|---|---|---|---|---|
| 1.00 | 1.01 | 0.98 | 1.01 | 1.00 | 0.98 | 0.99 | 1.01 | 1.00 |

It gives 2% nowhere and is left out.

## Where something remembered could be wrong

A cache that answers wrongly does so without a word, so the tests came from the question of what could change at one place in the code: records whose fields come in another order, or are missing after they were found in others; a name in `record[name]` that changes; two fields with one name out of `Json.parse`; one call on lists, strings, numbers, structs, enums and records in turn; a field with a function in it that is replaced while that function runs; tasks that read other shapes at the same place; more methods than are remembered. For a call without a frame: the line, the trace and the locals of an error, the limit of recursion, a method passed as a value, its clauses, and what the call costs. For strings: the same string, an empty one, one that is not ASCII, and a string beside another type.

The 15 tests pass on `main` as well, so they describe what Khipu did before. Then seven wrong versions were built, each with one check taken out:

| Taken out | Found by |
|---|---|
| the shape in the cache of a field | two tests |
| the name in the cache of `record[name]` | one |
| strings compared by length only | one |
| the name in the cache of methods | one |
| the turn a call takes from the budget | the test of what a call costs |
| the limit of recursion | one, **after it was mended** |
| the frame of a built-in that has to wait | the replay of a run with tasks, which hangs |

The sixth got through at first. A turn lasts 10,000 calls and the limit is 10,000 calls too, so the test always arrived at the limit at the moment when the call takes the ordinary way. It now goes 5,000 deep and back first.

`generate.py` writes programs that read, write, call and compare at the same places with records, structs, lists and strings of other kinds, partly in tasks. `compare.py` runs each with two builds and compares what they print and the code they end with. 5,700 programs printed over a million lines, and none of them differed. The first 3,200 ran before the branch was put on 798d882, the other 2,500 after that and once more after it was joined with 58f4e66.

Two versions of the generator were too weak to count. In the first 117 of 200 programs stopped at an escape Khipu does not have, and only 3 ran to their end. Now about two in three do, and the others end in errors of 30 kinds, whose message and line are compared as well.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24 |
| base | `main` at 565348c for the times; the branch was put on 798d882 and then joined with 58f4e66 afterwards |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/55-four-faults-of-the-interpreter
python3 $E/measure.py programs 9 <khipu of main> <khipu of the branch>
python3 $E/measure.py suite 7 <khipu of main> <khipu of the branch>
python3 $E/compare.py <khipu of main> <khipu of the branch> 20000 2500
```

Other work shared the machine between the runs and was kept off it by a lock while they ran.

## Limits

- The eight programs were chosen by experiment 51 because they spend their time in the bytecode. A program that runs in native kernels gains nothing here.
- Counting is from one processor. The ratios on another may differ.
- A program that calls more than 64 different methods in one loop, or two whose names fall on one place of the 64, goes through the table as before.
