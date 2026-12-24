# Experiment 36 — the unsafe twin

## Context

The roadmap item, under "Experimental phase 6: Heresy":

> The unsafe twin: one core runs the program with every check removed, and the other cores run the same stretches with all checks, a little behind. Nothing leaves the program until its stretch is checked, and a failed check throws the fast run away. A serial program then gains from many cores. Closest prior work: Speck runs security checks behind a speculating process in this way (Nightingale and others, 2008). Experiment: time the bytecode programs of the suite with the checks compiled out, which is the ceiling, then copy the state with `fork` at intervals and check the stretches on four cores; the thesis needs 2× on one serial program. Known failures: checks that cost too little to be worth removing, copies of a large heap, and a run without checks that damages its own memory before anyone notices, so the twin has to live in a process of its own

The twin can never be faster than the program with no checks at all, so that is measured first. It costs a throwaway build, where the twin costs a second process, copies of the state and a way to undo.

Two things have changed since the item was written. The programs of the suite now run as native code, where most types are settled before the loop starts. And [experiment 22](22-bounds-once.md) took the bounds check out of the simple loops by proving it once. Both leave less for a twin to win.

## Hypothesis and threshold, written before anything was measured

**The threshold is the item's: 2× on one serial program.** The ceiling is judged first. A program's ceiling is its time today divided by its time with every check removed, as the median of whole processes, and also with the time of an empty program taken from both, whichever is larger. If no program below reaches 2×, the answer is no, since the twin's own costs come on top, and nothing further is built. If one does, a model of the fast run and its checkers has to keep 2× after those costs.

**The programs**, each at the sustained size of the suite or at the arguments of the experiment it comes from:

- the suite, 20 programs. `parallel` is not serial and `empty` only starts, so these two are reported and cannot decide;
- the loops of experiment 22: `dot`, `scale_add`, `columns`, `largest`, `rows`, `smooth` and `scale_add_while`, over 2,000 items;
- the eight programs of [experiment 28](28-eight-byte-values.md), whose hot loops native code refuses: `mixed_list`, `inventory`, `tree`, `accounts`, `expressions`, `pipeline`, `words` and `json`. No program of the suite is a bytecode program any more, and the item asks for those.

The suite and the loops are run twice, as they run today and with native code off. The second is the ceiling of the interpreter alone, and it counts too, although a user would get it only for a program native code refuses. That is the reading kindest to the idea.

**What counts as a check**: work that changes nothing when the program is right, and only finds out that it is wrong.

| Group | In native code | In the bytecode |
|---|---|---|
| bounds | an index against the length | an index against the length; the VM's own accesses to its stack, code, constants, captures and globals, and the room left when it pushes |
| whole numbers | an index is whole; the ends of a `range` are whole | an index is whole |
| types and shapes | the kinds of the values that enter a loop or a call, the layout of its structs, that the functions it calls are still the same | the tag of each operand and condition, that a callee is a function with that many parameters, that a global is defined, the shape behind a field |
| division | that both sides of `%` are small whole numbers, before the integer instruction | none: dividing by zero is not an error in Khipu |
| depth of calls | the counter in every function, and the test for an error after every call | the length of the list of frames |
| loop budgets | none | the counter in every jump back and every call, and the count of work |
| borrow flags | the lists and structs taken when a loop starts | every read and write of a list, record, struct, captured variable or global |
| contracts | none: no program above has one | the condition of every `requires` and `ensures` |

Counting references is not a check, and neither is choosing between adding numbers and joining strings where a program does both. Those stay.

**Contracts are measured apart and cannot decide.** A contract costs what its author makes it cost, so a program can be written with any ceiling at all. Two small programs show it, one with a contract that compares a number and one with a contract that walks a list, each against a copy with the contracts deleted.

What is expected: under 1.3× for most programs in native code, more for `matrix`, which still checks a column, and for `fib`, which counts its depth at every call; and 1.3 to 1.6× in the bytecode, where the time is in reading instructions and counting references rather than in checking. So the guess is no.

**Also asked**: which single group is the most expensive one left, and whether it could be proven away or moved out of the loop, which would give the same gain with one core and no twin.

## Verdict

**No. The best ceiling is 1.64×, where the twin needs 2×.** That is `list_index` with every check gone and the start of the process taken off. As a whole process it is 1.30×, and the best whole process is `columns` in the bytecode at 1.52×. No program reaches 2× either way, so the model of the checkers was not built, and neither was anything in the runtime. The guess written above was right about most programs and wrong about `matrix`, which gains 1.10×.

| | Median ceiling | Best | Slower or the same (1.02× or less) |
|---|---|---|---|
| 18 serial programs of the suite, as they run today | 1.01× | 1.45×, `fib` | 11 |
| 7 loops of experiment 22, as they run today | 1.00× | 1.26×, `scale_add` | 5 |
| 8 programs of experiment 28, on the bytecode | 1.15× | 1.32×, `mixed_list` | 1 |
| the first 25 with native code off | 1.19× | 1.52×, `columns` | 2 |

These are whole processes. With the start taken off the best four are 1.58×, 1.26×, 1.32× and 1.53×, and `list_index` takes the first row with 1.64×.

**The most expensive check left is a contract**, and not for what it computes. A function with a `requires` or an `ensures` is refused by native code. A small one called three million times takes 148.6 ms, and 7.0 ms with its two contracts deleted, 21×. The same two tests written as `if` take 7.6 ms. That is worth more than everything else on this page, and needs no second core.

Of the checks in native code, the most expensive is the counter for the depth of calls, with the test for an error after each call: 1.60× on `fib`, 1.32× on `calls` and 1.22× on `globals`.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at fa787df |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| build | `cargo build --release`, one build for each group |

```
E=experiments/36-unsafe-twin
python3 $E/measure.py 15 native main,none,all fib fib_iterative ...
python3 $E/measure.py 7 native main,none,all dot scale_add ...
python3 $E/measure.py 9 native main,none,mixed mixed_list inventory ...
python3 $E/measure.py 5 bytecode none,all fib ...
python3 $E/count.py native none all
```

`main` is a plain release build. `none` is the throwaway build with nothing taken out, `all` has every check taken out, and `mixed` is `all` for programs that also add or compare things that are not numbers. The binaries take turns, after one round that is not counted, and nothing else heavy ran during a measurement. Tables give the median, with the range in brackets.

## The throwaway builds

They are one patch of about 600 changed lines with a constant for each group, and are not kept. It is too long to read with care, and a build that can write anywhere should not be one command away.

- In the bytecode, an access goes through a function that skips the length, the VM's stack starts with room for 131,072 values and never asks for more, and each arm of a `match` that ends in an error is declared unreachable. `RefCell` is replaced by a copy whose flag can be left out. The body of the interpreter's loop falls from about 21,000 machine instructions to 7,300, and its calls to a failing helper from 415 to 19.
- In native code, the instructions of the check are not emitted.
- `NO_NATIVE=1` turns native code off, in these builds only.

**No program was measured without checks before it was known to pass them.** Another build has all the same places but keeps each test and reports the ones that fail. Every program ran on it, both ways. Seven of them reported something. In `struct_list` and `rows` it is the first item of a list, which has no earlier one to be compared with, and that is harmless. In `mixed_list`, `inventory`, `tree`, `pipeline` and `words` it is an addition or a comparison of something that is not a number, which `all` would turn into nonsense. So those five use `mixed`, which keeps that choice and reports nothing. The checks inside native code and the borrow flags are not in that build. For those the evidence is that `main` runs every program to its end, and that every build printed what `main` prints.

Twice this rule was broken by mistake: the counting of instructions ran these five on `all`, and the first comparison of groups ran two of them on the build without type checks. `tree` stopped at once, `words` ran 30 times as long as it should, and one printed a wrong answer. None of those numbers is used. It shows what the fast twin would be: a program that has gone wrong and does not know it.

The first version of `all` still tested every value it took from the stack, because the compiler could not see that one was always there. It was corrected and everything was measured again. The best ceiling had been 1.59× and became 1.64×.

## The ceiling, program by program

As they run today. "Inside" is the ratio with the time of `empty` taken from both.

| Program | Today | No checks | Whole | Inside |
|---|---|---|---|---|
| `list_index` | 6.77 ms (6.6–7.0) | 5.20 ms (5.1–5.4) | 1.30× | **1.64×** |
| `fib` | 18.43 ms (17.8–19.1) | 12.67 ms (12.4–13.0) | 1.45× | 1.58× |
| `calls` | 5.60 ms (5.0–6.7) | 4.75 ms (4.4–5.2) | 1.18× | 1.43× |
| `globals` | 8.19 ms (7.5–11.9) | 6.92 ms (6.0–11.7) | 1.18× | 1.31× |
| `matrix` | 6.56 ms (6.2–6.7) | 5.97 ms (5.7–6.4) | 1.10× | 1.20× |
| `nested_loops` | 5.86 ms (5.7–6.0) | 5.51 ms (5.2–5.8) | 1.06× | 1.14× |
| `sieve` | 15.04 ms (14.6–15.5) | 14.67 ms (14.3–15.0) | 1.03× | 1.04× |
| `mandelbrot`, `loop`, `record_access`, `closures`, `records`, `struct_list`, `locals`, `lists`, `strings` | | | 0.99 to 1.02× | 0.99 to 1.06× |
| `struct_access` | 9.03 ms (8.5–10.6) | 9.74 ms (9.4–10.7) | 0.93× | 0.91× |
| `fib_iterative` | 13.27 ms (12.9–13.9) | 21.75 ms (21.5–23.2) | 0.61× | 0.56× |
| `parallel`, not serial | 43.27 ms (41.8–43.9) | 43.12 ms (41.8–44.2) | 1.00× | 1.01× |
| `scale_add` | 252.3 ms (250–254) | 200.2 ms (198–203) | 1.26× | 1.26× |
| `smooth` | 292.6 ms (287–298) | 253.3 ms (251–258) | 1.16× | 1.16× |
| `dot`, `largest`, `columns`, `rows`, `scale_add_while` | | | 0.98 to 1.00× | 0.98 to 1.00× |
| `mixed_list` | 193.4 ms (190–195) | 146.8 ms (145–151) | 1.32× | 1.32× |
| `inventory` | 215.9 ms (213–220) | 174.3 ms (173–177) | 1.24× | 1.24× |
| `tree` | 234.0 ms (233–258) | 190.5 ms (189–196) | 1.23× | 1.23× |
| `words` | 194.1 ms (192–198) | 164.8 ms (163–170) | 1.18× | 1.18× |
| `accounts` | 183.0 ms (181–187) | 164.0 ms (160–213) | 1.12× | 1.12× |
| `pipeline` | 186.5 ms (185–189) | 171.7 ms (169–178) | 1.09× | 1.09× |
| `expressions` | 241.6 ms (237–258) | 228.0 ms (224–239) | 1.06× | 1.06× |
| `json` | 226.8 ms (219–237) | 225.0 ms (214–241) | 1.01× | 1.01× |

`none` is within 3% of `main` everywhere but in two programs, `globals`, which is 5% faster in it, and `expressions`, 10% slower. The second says how far the place of the code alone can move an interpreter.

With native code off, with the rounds of the loops of experiment 22 divided by a hundred:

| Program | With checks | No checks | Whole |
|---|---|---|---|
| `columns` | 210.2 ms (209–214) | 138.3 ms (134–144) | **1.52×** |
| `fib` | 111.2 ms (111–114) | 75.4 ms (74–76) | 1.47× |
| `dot` | 138.4 ms (137–139) | 96.5 ms (94–100) | 1.43× |
| `record_access` | 209.4 ms (202–215) | 147.2 ms (143–156) | 1.42× |
| `locals` | 108.6 ms (105–110) | 80.4 ms (77–84) | 1.35× |
| `matrix` | 94.9 ms (94–98) | 72.0 ms (71–74) | 1.32× |
| `calls` | 48.1 ms (48–49) | 36.7 ms (37–37) | 1.31× |
| the other 18, and `parallel` | | | 0.96 to 1.29× |

**Fewer instructions are not less time.** Without checks `list_index` executes 2.07 times fewer instructions, the only program that passes 2 even by that count, and takes 1.40 times fewer cycles. `nested_loops` executes 1.62 times fewer and takes 1.14 times fewer cycles. A check is a comparison and a branch that is always predicted, and the processor does it beside the work that decides the time: the addition that waits for the one before it, or the division.

**`fib_iterative` is slower without its checks**, by 1.8 times, with fewer instructions. It is the depth counter alone that does it. Its inner loop runs 0 to 49 times, a different number at each call. With a fixed number of turns the gap falls from 1.8 to 1.1 times, so it is probably how well the processor guesses where the loop ends. That was not looked into further.

**`closures` has a fast mode.** About one run in ten without the depth counter takes 6 to 7 ms where the others take 19, which would be 2.9×. Of 480 runs of six binaries, 16 were that fast, all of them among the 160 without the counter; in another series two builds that have the counter each had one run at about 8 ms. The median does not move, 1.01×, so it does not decide. The time there is one number read from memory, raised and written back, five million times, and keeping it in a register would take all of it away, checks or not.

## Group by group

One group taken out at a time, whole processes, as they run today. A series of its own, so the last column differs a little from the table above. Groups that show nothing are left out of the first table.

| Native code | bounds | whole numbers | division | depth of calls | all |
|---|---|---|---|---|---|
| `fib` | 1.00× | 1.01× | 0.99× | **1.47×** | 1.47× |
| `calls` | 1.00× | 1.00× | 1.00× | **1.15×** | 1.14× |
| `globals` | 0.99× | 1.01× | 1.01× | **1.13×** | 1.13× |
| `list_index` | 1.08× | 1.09× | 1.12× | 1.01× | 1.32× |
| `scale_add` | **1.26×** | 1.00× | 1.00× | 1.00× | 1.26× |
| `smooth` | **1.17×** | 1.00× | 1.01× | 1.00× | 1.17× |
| `nested_loops` | 1.00× | 1.03× | 1.06× | 1.01× | 1.07× |
| `matrix` | 1.01× | 1.00× | 1.01× | 1.00× | 1.08× |

- **Depth of calls.** Every function in native code adds one to a counter in memory, compares it, and takes one off again, and after every call the caller reads whether an error came back. Inside the program that is 1.60× on `fib`, 1.32× on `calls` and 1.22× on `globals`.
- **Bounds** in `scale_add` and `smooth` is no comparison at all. Experiment 22 took those out. What is left is one store in every turn, which notes that something has been written, so that a later failure is not run again on the bytecode. The list above does not name it. A build without that store alone gives the same 1.26× and 1.16×.
- **`list_index`** reads `values[at % n]`. It checks that `at` and `n` are whole before it divides, then that the remainder is whole, not negative and less than the length. Each is worth about a tenth, and they add up.
- **`matrix`** gains nothing from any one group, since the test for a whole column and the test for its bounds share one branch.
- **Types and shapes** and **borrow flags** cost nothing that shows in native code. They are looked at once, when a loop or a call begins.

| Bytecode | bounds | types and shapes | borrow flags | loop budgets | depth of calls | whole numbers | all |
|---|---|---|---|---|---|---|---|
| `columns` | **1.60×** | 1.37× | 1.09× | 0.98× | 0.99× | 1.01× | 1.53× |
| `dot` | **1.39×** | 1.09× | 1.06× | 1.03× | 1.00× | 1.01× | 1.43× |
| `matrix` | **1.33×** | 1.16× | 1.10× | 1.00× | 1.05× | 1.02× | 1.31× |
| `record_access` | 1.13× | **1.27×** | 1.07× | 1.04× | 1.01× | 0.99× | 1.39× |
| `mixed_list` | **1.21×** | 1.14× | 1.02× | 1.00× | 0.99× | 1.00× | 1.33× |
| `inventory` | 1.05× | **1.15×** | 1.05× | 1.03× | 1.01× | 1.00× | 1.29× |
| `fib` | 1.03× | **1.18×** | 0.95× | 1.06× | 1.01× | 1.00× | 1.47× |
| median of 26 programs | 1.12× | 1.09× | 1.02× | 0.99× | 1.00× | 1.00× | 1.19× |

The 26 are 18 with native code off and the eight of experiment 28. In the bytecode the cost is in two groups, bounds and types:

- **Bounds** are mostly the VM's own: each instruction reads its code, its constants and its stack through a length, and asks for room when it pushes. A compiler that knows how deep each function's stack goes could ask once per call. That is a proof about the bytecode compiler, and it holds for every program.
- **Types** are the tag of each operand. The checker knows most of them before the program starts.
- **Borrow flags** give 1.02×, close to the 1.01× of [experiment 28](28-eight-byte-values.md). The budget and the depth of calls give nothing.

`columns` is faster with only the bounds gone than with everything gone, 1.60 against 1.53×. An interpreter moves by several percent with the place of its code, so differences of that size mean nothing. The kindest reading, the best build for each program, is 1.71× inside for `list_index` in this series and 1.60× for `columns`: still not 2×.

## What the most useful answer is

**Nothing here needs a second core.** The checks that cost are few, and each can be proven or moved:

1. **Contracts in native code: up to 21×.** Native code refuses a function that calls `contract#`, which every `requires` and `ensures` becomes, and any loop that calls such a function stays on the bytecode with it. In the bytecode the two contracts cost only 1.30×; the rest is lost native code. Written as `if`, the same tests cost 1.08× in native code. A failed contract could leave the kernel as an index out of range does. When nothing has been written yet, the bytecode already runs the call again and words the message, and that covers a function of numbers. `contract_walk` shows the other case: its contract walks 2,000 items for each search, 108.2 ms (82–126) against 16.6, 6.5×, and that is the work it asks for.
2. **The depth counter: 1.60× on `fib`, 1.32× on `calls`.** A function that calls nobody who calls it back cannot go deep. The compiler has the whole group of functions in hand when it lowers them, so such a group needs one test on the way in, and a call to a function that cannot fail needs no test after it. That covers `calls` and `globals`. `fib` calls itself, so its counter can only be made cheaper, for example passed along in a register.
3. **The note that something was written: 1.26× on `scale_add`, 1.16× on `smooth`.** It can live in a register and be stored only on the way out through an error.
4. **Knowing that a number is whole: up to 1.32× on `list_index`.** `at` starts at 0 and only grows by 1, and `n` is a length, so both are whole, and the remainder is inside the list whenever `at` is not negative.

These are estimates from builds with the check gone, not from the fix. Each needs its own measurement.

## What was not done

- **The model of the fast run and its checkers**, since the ceiling failed. It would have had to answer what a copy of the state costs at each stretch, how the fast run is confined, and what undoing costs. All of these only take away from 1.64×.
- **A program with a costly contract as a case for the twin.** `contract_walk` would pass 2× by itself. A checker on another core that evaluates only the contracts, on a copy of the arguments, is a smaller idea than the twin and does not need code without checks. It was ruled out of the decision before measuring, and is not proposed here: most contracts are cheap, and the first item above comes before it.
- **The cause of the slow `fib_iterative` and the fast `closures`** was not found.
- **WebAssembly and other processors.** A core that does less at once than this one would pay more for a check.
