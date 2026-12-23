# Experiment 26 — the door into native code

**Verdict: no, not for every tiny function, but most of the cost is gone.** The rule written in advance asked two programs to be no slower compiled than not. `write_heavy` passes, 364 ms against 411. The one with 300 functions does not, 252 ms against 228. The loss on each of its calls went from about 25 ns to between 4 and 6, and in energy times time from 2.20 times the build that never compiles to 1.04. The cheaper door is kept, since no benchmark is slower for it.

## Context

Two experiments of the same night met the same cost from two sides. A loop that stays on the bytecode and calls a tiny function runs slower once that function has been compiled than if it had never been.

- Experiment 23 ran 6 million calls to 300 tiny functions: 389 ms with native code, 236 ms without, about 25 ns lost on every call.
- Experiment 19 measured 77 ms against 62 ms on `write_heavy.kp`, one million calls to a function that adds a global to its argument.

A tiny body is only a few instructions on either side, so what is being measured is the door: checking and unpacking the arguments, setting up the context, the jump, and putting the answer back.

## Hypothesis

The cost of entering and leaving native code from the bytecode can fall so far that no tiny function is slower compiled than not.

Written before the first measurement, 2026-12-23:

- **The two programs.** `many` (experiment 23's program, 20,000 turns of 300 calls) and `write_heavy` (experiment 19's, with 6 million calls instead of one million so that start-up is a small share). On each, the median with functions compiled must be no higher than the median of the same source built so that a function is never compiled for being called often.
- **Eleven doors.** One program for each shape of tiny function that can be compiled: no body, a constant, its argument, one addition, one branch, a bool, four arguments, a global read, a global written, an item of a list, a field of a struct. Each is called 6 million times from a loop that stays on the bytecode. The same rule holds for each, except that a median inside the other build's range counts as equal.
- **Nothing pays for it.** On the twenty benchmarks of `benchmarks/suite.json` at their sustained size, no median may be above the slowest run of the binary before the change.
- Every program must print the same as before.

If the two programs pass and some of the eleven shapes do not, the answer is "partly", and the shapes that fail are named. If the door cannot be made cheap enough, the alternative is measured: not compiling a function whose body is too small to pay, decided from the size of its kernel.

## What the door cost

A profile of the program that calls a function with one addition put about half of the samples in `native::call` and below, and 4% in the generated code. The body was never the problem. Four things were:

- Every call set up the borrows, the tables of nested lists and the tables of structs, and took them down again, also when all it passed was one number.
- The context of a call lived in a thread-local, and buffers of 16 numbers were copied by value on their way through.
- Any function that reads a global wrote all of them back.
- Each compiled function begins at the start of its own page. The instruction cache picks a set from the lower bits of an address, so many small functions, called in turn, pushed each other out while most of the cache stood empty.

## What was built

Nine small changes, one to a commit, in `src/native.rs`, `src/jit.rs` and `src/kernel.rs`. `src/vm.rs` and the generated code of a kernel's body are unchanged.

- A call with only numbers and bools fills the buffer in `plain_arguments` and sets up nothing else. The rest is in `call_with_lists`, a function of its own, so that the short way does not save registers for it.
- The context is on the stack of the call.
- A kernel knows whether anything it calls writes a global, and only then are they stored back.
- `compile` first takes up to 15 KB that it leaves empty, a different amount for each group, so that groups start at different places.
- The borrows of lists are held in the call's own frame instead of in a `Vec`.
- Records returned by one function share their list of field names, as they do on the bytecode. Before, each record allocated its own.
- The type of a returned struct is found by its slot. Before, its name was compared with the names of the globals, one after another.

The alternative is about twenty lines, `small` in the tables: a function of at most 12 instructions, with no loop and no call in it, is never entered from the bytecode. Kernels still call it natively. The 12 was set before measuring it, from the size of the tiny functions here, and not varied.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| os | macOS 27.2.1 |
| before | `main` at 4020b1a, where a function compiles after 1,024 calls |

"Never" is the new code with `CALLS_BEFORE_COMPILING` set to `u32::MAX`, so only functions with a loop compile. Times are of the whole process, start-up included, as medians with the range in brackets. The binaries take turns in random order, one run of each is thrown away first, and the script says so when any two outputs differ. None did.

```
python3 experiments/26-native-door/programs.py programs 6000000
python3 experiments/26-native-door/compare.py programs 9 before,after,never
python3 experiments/26-native-door/compare.py benchmarks/suite.json 9 before,after
python3 experiments/26-native-door/fuzz.py before after 600 1
```

## Results

### The two programs

Milliseconds, 9 runs, 6 million calls each. `many` was run in two turns, once from this experiment's generator and once from experiment 23's with 20,000 calls; the programs are the same.

| | before | after | never | |
|---|---|---|---|---|
| `many` | 395.3 (377.1 to 465.5) | 253.9 (250.4 to 267.5) | 230.8 (220.3 to 264.7) | fails |
| `many`, experiment 23's file | 377.8 (373.8 to 410.2) | 252.3 (246.9 to 360.0) | 227.6 (217.8 to 252.2) | fails |
| `write_heavy` | 498.0 (479.6 to 547.7) | 364.1 (356.2 to 469.3) | 411.1 (393.0 to 477.1) | passes |

### The eleven shapes

| | before | after | never | |
|---|---|---|---|---|
| no body | 196.5 | 110.1 (105.4 to 148.8) | 110.9 (108.1 to 120.5) | passes |
| a constant | 197.8 | 106.6 (105.3 to 113.6) | 113.1 (110.2 to 117.1) | passes |
| its argument | 205.7 | 120.1 (118.1 to 126.9) | 115.0 (112.3 to 119.4) | fails |
| one addition | 207.5 | 121.3 (118.9 to 136.1) | 129.6 (126.1 to 144.9) | passes |
| one branch | 210.2 | 126.0 (123.7 to 130.1) | 174.4 (171.5 to 190.2) | passes |
| a bool | 211.8 | 119.9 (118.5 to 123.0) | 134.0 (132.4 to 167.2) | passes |
| four arguments | 247.7 | 176.1 (169.3 to 207.2) | 223.4 (220.1 to 237.4) | passes |
| a global read | 250.8 | 163.6 (151.9 to 190.2) | 151.8 (146.3 to 205.5) | passes by the letter |
| a global written | 255.2 | 171.5 (169.2 to 220.0) | 152.5 (146.5 to 169.1) | fails |
| an item of a list | 298.9 | 202.5 (189.7 to 224.9) | 186.3 (179.0 to 190.3) | fails |
| a field of a struct | 238.2 | 205.8 (198.9 to 214.0) | 151.4 (149.2 to 154.2) | fails |

The global read passes only because one run of the other build took 205.5 ms. In the second turn below it was slower than every run of that build, so it should be read as a failure.

Two shapes were added later and are not part of the rule: a function that returns a record, 703.9 ms before, 293.5 after and 307.6 never compiled, and one that returns a struct, 781.8, 306.8 and 428.0. With 300 more globals in the program the struct took 596.7 ms before and 155.0 after for 3 million calls, which is the comparing of names.

### How many functions take turns

6 million calls spread over that many functions, 5 runs, medians.

| functions | 1 | 4 | 12 | 24 | 48 | 100 | 200 | 300 |
|---|---|---|---|---|---|---|---|---|
| before | 764.2 | 412.1 | 337.0 | 334.7 | 331.1 | 369.0 | 378.3 | 388.7 |
| after | 653.6 | 332.0 | 259.8 | 243.0 | 222.4 | 219.1 | 240.7 | 256.0 |
| never | 713.1 | 381.1 | 289.6 | 259.8 | 251.6 | 251.2 | 252.1 | 238.2 |

The compiled build is ahead up to 200 functions and behind at 300. So the instructions of the door are paid for, and what is left comes with the number of functions. Each lives in a page of its own, and past about 200 pages the processor's table of recent page addresses would be full. That is a reading of the numbers: the misses were not counted.

### Not compiling small functions instead

A second turn, 7 runs, 9 for the first row. The machine was slower than in the first, so only compare inside a row.

| | after | `small` | never |
|---|---|---|---|
| `many`, experiment 23's file | 275.3 (251.9 to 291.3) | 232.1 (224.2 to 259.7) | 239.8 (222.7 to 267.9) |
| `many` | 271.8 (270.5 to 298.3) | **245.4** (235.4 to 252.8) | 246.1 (242.2 to 264.4) |
| `write_heavy` | 389.6 (382.1 to 413.2) | 406.5 (400.2 to 423.8) | 426.2 (420.7 to 441.7) |
| no body | 117.7 (115.7 to 129.4) | 114.5 (109.9 to 119.0) | 119.8 (117.2 to 247.7) |
| a constant | 121.8 (112.8 to 298.3) | 120.6 (114.3 to 137.0) | 146.2 (121.1 to 180.0) |
| its argument | 132.5 (127.7 to 151.2) | 120.1 (117.3 to 129.0) | 126.3 (123.7 to 127.5) |
| one addition | 134.3 (130.6 to 141.9) | 133.7 (131.0 to 144.4) | 140.5 (135.4 to 149.1) |
| one branch | **132.1** (128.5 to 137.0) | 175.1 (172.8 to 187.5) | 182.8 (180.1 to 190.5) |
| a bool | 129.8 (124.1 to 133.1) | 137.2 (132.7 to 152.4) | 141.4 (138.9 to 145.4) |
| four arguments | **185.7** (180.7 to 187.1) | 227.3 (221.5 to 239.4) | 235.0 (222.6 to 271.4) |
| a global read | 169.9 (163.2 to 190.9) | 150.9 (149.8 to 177.7) | 156.3 (154.3 to 165.7) |
| a global written | 178.4 (173.4 to 186.8) | **146.5** (140.6 to 152.3) | 156.0 (149.0 to 158.3) |
| an item of a list | 201.6 (190.8 to 244.8) | 177.4 (173.2 to 335.6) | 186.2 (179.9 to 214.2) |
| a field of a struct | 205.2 (199.2 to 211.9) | **145.4** (139.4 to 149.0) | 152.5 (149.8 to 160.1) |
| a record returned | 300.0 (293.6 to 310.2) | 297.9 (291.9 to 304.8) | 308.0 (299.6 to 429.4) |
| a struct returned | 307.7 (298.2 to 524.9) | 471.3 (439.0 to 578.1) | 435.8 (411.7 to 487.7) |

Bold where the ranges of the first two do not touch. The two answers split the rows. The size rule removes the loss on `many`, the struct and the written global, and gives away the gain on a branch and on four arguments. By the medians it also gives away a returned struct and part of `write_heavy`. The number of instructions does not tell the two groups apart. What a function is handed does. So it was not added.

### Experiment 23's measure

Energy times time on the program with 300 functions and 20,000 calls each, the row that experiment 23 left open. 9 runs, against the median of the build that never compiles.

| | time | energy | energy times time |
|---|---|---|---|
| before | 477.4 ms | 2,059.7 mJ | 2.20 (1.94 to 3.26) |
| after | 326.7 ms | 1,566.8 mJ | 1.04 (0.96 to 1.37) |
| `small` | 279.1 ms | 1,499.9 mJ | 0.96 (0.79 to 1.75) |
| never | 276.1 ms | 1,528.5 mJ | 1.00 (0.80 to 1.34) |

By that experiment's own rule, where overlapping ranges count as equal, 1,024 calls is now as good as never. This turn was noisy and the ranges are wide, and by time alone the loss is still there in every turn. The other thresholds of its sweep were not run again.

### Nothing pays for it

The twenty benchmarks at their sustained size, 9 runs. No median is above the slowest run before the change, and none moved by more than its spread.

| | before | after | | before | after |
|---|---|---|---|---|---|
| `fib` | 22.7 (22.1 to 23.2) | 22.5 (22.2 to 23.0) | `struct_list` | 7.6 (7.2 to 7.8) | 7.6 (7.1 to 7.9) |
| `fib_iterative` | 19.4 (18.7 to 20.4) | 19.4 (18.4 to 20.3) | `strings` | 28.0 (27.7 to 28.3) | 27.9 (27.2 to 28.9) |
| `loop` | 28.5 (27.1 to 69.1) | 27.1 (25.4 to 31.2) | `calls` | 9.1 (8.4 to 10.0) | 9.1 (8.5 to 10.2) |
| `nested_loops` | 10.0 (9.6 to 10.4) | 10.1 (9.7 to 10.5) | `closures` | 22.0 (19.9 to 22.3) | 22.0 (20.2 to 22.3) |
| `sieve` | 19.6 (18.8 to 19.9) | 19.8 (19.0 to 20.3) | `locals` | 13.0 (12.3 to 13.5) | 13.0 (12.3 to 13.6) |
| `matrix` | 12.6 (10.2 to 30.3) | 11.3 (10.1 to 24.0) | `globals` | 11.3 (10.5 to 12.6) | 11.1 (10.8 to 15.0) |
| `mandelbrot` | 8.6 (8.1 to 9.6) | 8.5 (8.1 to 10.0) | `record_access` | 13.4 (12.7 to 14.1) | 13.3 (12.8 to 15.6) |
| `lists` | 16.5 (16.1 to 18.5) | 16.4 (15.8 to 17.1) | `struct_access` | 12.4 (11.9 to 13.2) | 12.2 (11.7 to 12.7) |
| `list_index` | 16.6 (15.9 to 17.7) | 16.7 (15.9 to 16.9) | `parallel` | 54.6 (52.7 to 56.4) | 53.6 (52.9 to 58.0) |
| `records` | 9.4 (8.7 to 10.1) | 9.3 (8.8 to 10.7) | `empty` | 5.5 (5.3 to 6.8) | 5.6 (5.3 to 11.8) |

## Same answers

`fuzz.py` writes programs with one to four small functions that take and return numbers, bools, lists and structs, read and write globals and call each other. It passes NaN, -0, indexes out of range and wrong types, lets some recurse without end, replaces functions and globals just after they have compiled, and puts a quarter of the loops in a spawned task. Every function is called more than 1,024 times unless the program fails first.

Of 600 programs, 308 ran to the end and 292 stopped with an error. The output, the error, its line and its trace were the same before and after in all 600. Each was also compared with itself on the bytecode, by a line in every function that keeps it from compiling, and none differed. That comparison leaves out the source line and the values of locals, which the added line changes, and for endless recursion it looks only at the message, for the reason below.

Two new tests fail without the change they belong to: that groups compiled one after another start at different places, and that records from native code share their field names. A third passes NaN, -0 and bools both ways and has a global that only a callee writes. It passed before too, and is there so that the shortcuts cannot lose it.

## Tried and not kept

- One path for all calls, with the shortcut inside it. Less code, but lists, structs and globals lost about 10 ns a call.
- Remembering the last struct type an argument had, to skip comparing its name. Built, not measured, left out.

## What this does not show

- Only this machine. Caches and page sizes differ, and the stagger of the start was chosen with 16 KB pages and this instruction cache in mind. On machines with 4 KB pages it was not run.
- The programs are nothing but calls. One that does something with the answer sees less of either the loss or the gain.
- What each step gave alone on the final code. They were measured as they were built, some of them together.

## Found on the way

A native call from the bytecode is allowed one call deeper than the same call on the bytecode. In a function that calls a leaf and then itself without end, the error names the line of the recursion if the leaf is compiled and the line of the leaf if it is not. It was so before this experiment and still is.

## What would come next

Putting small groups into one page. That should show whether pages are what is left on `many`. It needs a memory provider of Khipu's own that opens a page for writing while code in it is live, and an answer for the case where it cannot be made executable again. Two mappings of the same memory, one to write and one to run, might avoid that case.

For a struct or a list, checking the argument costs more than a body of one instruction. A rule that looks at the kinds of the parameters as well as at the size could leave just those on the bytecode.
