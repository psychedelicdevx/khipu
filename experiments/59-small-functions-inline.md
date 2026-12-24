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

## What was built

Two parts that touch different files, so that each can land alone.

**Native to native** (`src/jit.rs`, `src/kernel.rs`, 175 lines added and 51 taken out). A kernel with fewer than 48 statements and expressions, no loop and no text, everything it calls counted in, is lowered in place wherever another kernel calls it. It has its own variables and its own two ways out, for a return and for a failure. A loop that calls nothing after that holds the globals and captured variables of its group in registers and stores them when it ends, however it ends. Without the second half `closures` gave anything between 1× and 2.5× from one run to the next in cycles, because the counter went through the same place in memory on every turn.

**Bytecode to bytecode** (a new `src/inline.rs` with 221 lines, and `src/compiler.rs`, `src/vm.rs`, `src/task.rs`; 417 added and 73 taken out). After a script is compiled, the code of a small function is copied behind the code of each function that calls it, with its variables moved to where the arguments already are. The first instruction of the call becomes `Enter`, which goes to the copy if the global still holds that function, and to the ordinary call if not. Arguments that are plain variables, and that the function does not write to, are read where they are.

A forward, which experiment 55 built for functions of the prelude, was looked at first. It covers a body that is one call of a built-in and has no instructions of its own to run, so it cannot be widened to `sell`. `temps` of the compiler gives the place on the stack where a call's arguments begin, and is used for that.

## What stays the same, and what is left out

| | native | bytecode |
|---|---|---|
| line and calls below an error | the fault notes the line of the inlined body; the list comes from running again on the bytecode, as before | the frame and the variables are put back before the error is made |
| recursion limit | compared with the caller's depth plus the calls inlined at that place | `Enter` makes the ordinary call when no frame is left |
| `requires`, `ensures` | statements of the body like any other | the same |
| turns charged | native code charges none for a call | `Enter` charges the one that the call would |
| a function given a new value | decided when the group of kernels is entered, as before | `Enter` compares the function at every call |
| giving way to other tasks | the rules of experiment 48 ask about the group, whose size does not change | no loop is inlined |

There is no debugger, and no profiler that reads the VM's frames, to keep names for.

To keep the list of calls and the recursion limit exact, the bytecode part takes only functions that call no other Khipu function, have no loop, no closure and at most 24 instructions. Of the top-level functions in the programs of this repository:

| | put inline | over 24 instructions | calls another function | has a loop | another instruction, such as a method or a closure |
|---|---|---|---|---|---|
| the eight programs of experiment 55 | 1 | 3 | 2 | 0 | 4 |
| `examples/` | 7 | 3 | 3 | 3 | 4 |
| all programs in `experiments/` | 160 | 135 | 72 | 30 | 163 |

So the rule about calls costs 72 of 560 functions. `build` and `walk` of `tree` are two of them, and `tree` gains nothing for that reason.

## Results

Milliseconds for the whole process, medians of eleven interleaved runs with the range, on main at 7fad918. "Once more" is a copy of main's own binary.

| | main | once more | native part | ceiling |
|---|---|---|---|---|
| `calls` | 34.4 (27.7 to 41.1) | 31.4 | 19.0 (18.3 to 21.7), **1.81×** | 1.67× |
| `closures` | 155.7 (142.5 to 156.6) | 156.0 | 36.5 (35.8 to 37.1), **4.27×** | 4.14× |
| `inventory` | 184.4 (181.7 to 188.3) | 185.0 | 185.7 (182.5 to 191.6), 0.99× | 1.39× |
| `tree` | 187.1 (185.2 to 189.9) | 186.9 | 187.5 (184.5 to 193.0), 1.00× | 1.19× |
| `words` | 173.7 (171.8 to 177.9) | 175.5 | 177.4 (175.7 to 179.6), 0.98× | 1.01× |
| `handler` | 102.9 (99.8 to 104.1) | 103.3 | 102.2 (101.2 to 105.0), 1.01× | 1.05× |

| | main | bytecode part alone | main | both parts |
|---|---|---|---|---|
| `calls` | 37.3 (29.2 to 43.2) | 32.1 (27.8 to 41.8), inside the spread | 35.4 (28.8 to 43.1) | 19.2 (17.1 to 20.7), 1.84× |
| `closures` | 153.8 (152.6 to 157.3) | 153.8 (112.0 to 156.4), 1.00× | 153.7 (153.4 to 154.7) | 36.2 (36.1 to 36.4), 4.25× |
| `inventory` | 185.3 (181.8 to 189.1) | 147.4 (140.8 to 154.4), 1.26× | 185.0 (180.5 to 190.8) | 144.2 (140.2 to 147.7), 1.28× |
| `tree` | 186.8 (183.5 to 189.3) | 190.0 (187.0 to 192.7), 0.98× | 184.9 (184.2 to 189.0) | 189.2 (188.0 to 202.0), 0.98× |
| `words` | 173.8 (172.0 to 176.3) | 178.5 (175.8 to 185.0), 0.97× | 173.6 (171.4 to 177.7) | 178.6 (176.1 to 183.1), 0.97× |
| `handler` | 102.1 (100.1 to 103.2) | 101.3 (99.4 to 105.1), 1.01× | 102.3 (100.5 to 105.0) | 102.9 (101.5 to 103.6), 0.99× |
| median | | 1.00× | | 1.14× |

`calls` varies a lot on main, where the call goes through memory, and hardly any more once it is inline.

**The suite.** With the native part `closures` is 2.74×, `globals` 1.25× and `calls` 1.14× faster, `globals` because its loop now holds the global in a register. The other seventeen are between 0.98× and 1.05×, as the copy of main is between 0.91× and 1.02×. The bytecode part changes nothing in the suite.

**The eight programs of experiment 55.** The first run of the native part, seven runs each, had `table` at 0.95× and `json` at 0.97×, with wide ranges. Neither runs any code that changed, and main's copy had `json` at 0.97× too, so all eight were measured again with twenty-one runs: `page` 1.02×, `slugs` 0.98×, `table` 1.01×, `words` 0.99×, `json` 1.00×, `inventory` 0.99×, `tree` 1.00×, `handler` 1.00×. With the bytecode part, nine runs: `inventory` 1.28×, `words` 0.98×, `tree` 0.97×, the others within 1%.

**Compiling.** A program that is nearly all compiling, a hundred loops that each call four small functions, takes 38.9 ms on main and 41.2 ms with the native part. Of its instructions those that compile grow from 749 to 812 million, 1.08×. Ten thousand functions that call small ones and never run take 95.3 ms on main and 105.0 ms with the bytecode part, 1.10×, reading and checking the source included; the native part does not change it.

**The same answers.** `generated.py` writes programs of nested small functions with wrong types, contracts, functions given new values, recursion up to the limit and tasks; every second one is only numbers in long loops, to become native code. 5,000 programs with the native part gave main's output, error text, lines, lists of calls and exit code. 2,360 of them ran to the end, and the errors were of twelve kinds.

The first version of the generator was not good enough. It also found no difference in 2,600 programs, for the native part and for both parts, but then two mistakes were put in on purpose, a wrong comparison with the depth and globals that are not stored after a loop, and it found neither: nearly all its number programs used a list in a global or functions too large to inline. The one that wrote the 5,000 finds the first mistake in 11 programs of 1,000 and the second in 3, so a rarer mistake about globals could still pass. The bytecode part was only compared with the first version, whose other half, the programs with values of any kind, is the one that tests it.

The program of experiment 48 that mixes 600 tasks gave its one right answer 25 times of 25. A `costs` contract that holds and one that does not are reported word for word the same.

Two new tests in `src/native/tests.rs` hold the parts of the native half that could go wrong without anyone seeing it. The one for the recursion limit fails when the comparison with the depth is wrong, and the one for globals after a failed loop fails when they are not stored at the exit.

## Decision

Against the thresholds:

| | native part | bytecode part | both |
|---|---|---|---|
| 1.3× on three of six | no, two | no, none | no, two and one at 1.28× |
| median of the six 1.1× | no, 1.00× | no, 1.00× | yes, 1.14× |
| nothing slower than 1.02× | yes, once measured again | no, `words` and `tree` by 2 to 3% | no |
| compiling at most 1.2× | yes, 1.08× | yes, 1.10× | yes |
| the same answers | yes, 5,000 | yes, 2,600 with both parts | yes, 2,600 |
| under 500 lines | 175 | 417 | 592 added, 468 more than before |

**The hypothesis is wrong as it was written.** Putting small functions inline does not make programs of small functions 1.3× faster in general; it does so where the functions are numbers in native code.

**The bytecode part is a no.** It costs 344 lines net, a list of instructions that has to be kept complete, two new instructions, code that puts a frame back together when something fails, and six things that must stay true at a call that is no longer there. It brings one program 1.26×, and 1.39× was the most it could have. The way to `inventory` is native code that can hold a record with a string in it, which takes the same call and the field reads around it.

**The native part misses the first two thresholds and passes the others.** The two programs it is for get all of their ceiling, it costs nothing elsewhere, and it is 124 lines net. It is offered on its own.

## What was not looked at

- Loops over numbers inside a task check whether to give way at every turn when they call a small function, as before. With the function inline they could run in pieces as loops without a call do.
- A function put into itself once. By hand it made `tree` slower, and the native part leaves such functions out.
- `LARGE`, 48, was chosen once and not tuned.
- Other machines than an Apple M5, and WebAssembly, whose kernels still make the call.
