# Experiment 14 — the program is what it did

## Context

From Experimental phase 5 of ROADMAP.md:

> The program is what it did: compile the grammar of the execution trace. Run the program once in the interpreter, record the dynamic instruction stream, and compress it with a grammar inference algorithm (Sequitur, Re-Pair). Every repeated structure becomes a grammar rule, whether it is a loop, a function, or a sequence that crosses three function boundaries and no static compiler would ever see as one unit. Emit native code per rule, with a guard where the recorded trace diverged.

The roadmap asks for the count before the compiler: how much of the trace the top twenty rules cover.

## Hypothesis and threshold

Written before any measurement.

**A thesis only if the top twenty Sequitur rules cover over 90% of the trace of the five numeric benchmarks.** The five are the programs in `benchmarks/cpu` that hold only numbers: `fib`, `fib_iterative`, `loop`, `nested_loops`, `mandelbrot`. `sieve` and `matrix`, which use lists, are run too and do not decide.

- **Symbol.** One executed bytecode instruction: its function, its position in the function, and the kinds of the values it takes. The position fixes the opcode and its constant operands.
- **Coverage.** The share of trace positions inside at least one occurrence of a chosen rule, each position counted once however many rules contain it. The start rule, which is the trace itself, is not a rule. The twenty are chosen greedily, each time the rule that adds the most uncovered positions.
- **It holds** when the coverage is over 90% in each of the five.

That number can be reached without meaning anything: a trace that is one iteration repeated 2^k times has a rule that is half the trace. So the same count is made a second time with rules of at most 256 instructions, a size that could be emitted as one piece of straight code. It is written down here, before measuring, that the first number decides the box and the second decides whether it means what the roadmap says it means.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| branch | `experiment-13` from `main` (0376066) |
| cpu | Apple M5, 10 cores, shared with other experiments under a lock |
| os | macOS 27.2 |

## What was built

Nothing that stays in the interpreter. The tracer is the one of [experiment 13](13-start-in-the-future.md), in the same commit of this branch and taken out again later. With `KHIPU_TRACE=instructions` it keeps the native tier off and writes one 32-bit symbol per executed instruction, with a table of what each symbol is. The prelude's own instructions, about 290 at start-up, are left out of the trace.

- [`sequitur.rs`](14-trace-grammar/sequitur.rs) is Sequitur as Nevill-Manning and Witten describe it, the choice of the twenty rules, and a replay. Coverage is computed on the derivation tree, where two occurrences are either nested or apart, so counting a position once is exact.
- The **replay** is the closest thing to running the rules. It walks a trace from left to right, tries the rules that begin with the current instruction, the one that last succeeded first, and jumps over the rule that fits. A rule that was tried and did not fit is a bail. With no fit, one instruction is interpreted.
- [`static.py`](14-trace-grammar/static.py) makes the comparison a compiler would: it cuts the trace at every loop header and function entry, which are known from the bytecode without running it, and counts the distinct pieces that ran. It also shuffles the trace, to see what the coverage number gives when there is no structure, and counts what is inside the rules.

```
cargo build --release
rustc --edition 2024 -O -o sequitur experiments/14-trace-grammar/sequitur.rs
./sequitur test
python3 experiments/14-trace-grammar/run.py target/release/khipu ./sequitur <work folder>
```

`./sequitur test` builds the grammar of 200,000 random strings over one to five letters and of a Fibonacci word of 75,025, and checks that no pair of neighbours occurs twice except overlapping itself, that every rule is used at least twice, and that expanding the grammar gives back the input. Leaving out the step that removes a rule used once makes it fail, and so does leaving out the repair of overlapping pairs. The same three checks run on every benchmark trace under three million instructions. Every traced program is checked to print what the untraced one prints.

**Sizes.** The largest size of each program is the suite's own `cold` size, so nothing had to be scaled down for the deciding number. Two smaller sizes show whether the coverage moves.

## Numbers

### Coverage

| program | N | trace | rules in the grammar | top rules, any length | top rules, at most 256 long |
|---|---|---|---|---|---|
| fib | 19 | 54,120 | 71 | 99.97% | 99.86% |
| | 23 | 370,944 | 93 | 100.00% | 99.90% |
| | 27 | 2,542,488 | 123 | **100.00%** | **99.86%** |
| fib_iterative | 1,000 | 167,012 | 58 | 99.99% | 99.99% |
| | 10,000 | 1,670,012 | 61 | 100.00% | 100.00% |
| | 100,000 | 16,700,012 | 64 | **100.00%** | **100.00%** |
| loop | 30,000 | 120,007 | 14 | 99.99% | 99.99% |
| | 300,000 | 1,200,007 | 18 | 100.00% | 100.00% |
| | 3,000,000 | 12,000,007 | 21 | **100.00%** | **100.00%** |
| nested_loops | 30 | 5,650 | 21 | 99.82% | 99.82% |
| | 100 | 60,810 | 46 | 99.98% | 99.98% |
| | 300 | 542,410 | 67 | **100.00%** | **100.00%** |
| mandelbrot | 15 | 106,451 | 127 | 99.99% | 99.99% |
| | 30 | 446,791 | 257 | 100.00% | 100.00% |
| | 60 | 1,784,198 | 682 | **100.00%** | **100.00%** |
| sieve | 100,000 | 2,363,644 | 1,194 | 100.00% | 100.00% |
| matrix | 40 | 689,554 | 99 | 100.00% | 99.99% |

The 90% is passed in every program, at every size, with both limits, and the number does not move as the trace grows. Often fewer than twenty rules are needed: `loop` takes one and `fib_iterative` five.

The number is not empty: the same instructions in a random order are covered 3% in `mandelbrot`, 41% in `fib_iterative`, 54% in `nested_loops` and 59% in `fib`. In `loop`, which has four instructions, a random order still gives 88%, so there it says almost nothing.

### What the rules are

The rules that carry the coverage, with the limit of 256:

| program | share of the trace | length | what it is |
|---|---|---|---|
| fib_iterative | 88% | 6 | one iteration of the `while` in `fib` |
| | 12% | 20 | one iteration of the outer loop, with the entry and the return of `fib` inside it |
| loop | 100% | 256 | 64 iterations of the loop |
| nested_loops | 90% | 210 | 35 iterations of the inner loop |
| mandelbrot | 92% | 27 | one iteration of the escape loop |
| | 5% | 27 | the body of the `px` loop before it |
| sieve | 49%, 25%, 15% | 6, 6, 4 | one iteration each of the marking, filling and counting loops |
| matrix | 84% | 9 | one iteration of the `k` loop |
| fib | 44% | 24 | a few neighbouring calls of the recursion, from the middle of one to the middle of another |
| | 32% | 3 | the descent `n < 2`, `n - 1`, call |
| | 14% | 12 | three calls that return |

**They are the loops a static compiler already sees**, starting at an arbitrary instruction of the body instead of its header, and unrolled where the count is steady. `fib` is the only program whose main rules are not loop iterations, and they are pieces of the recursion inlined into itself. None of these joins code that a compiler with inlining would not look at together: `fib_iterative` is the one case that crosses from one function to another, and it is an ordinary call.

Cutting the same traces at loop headers and function entries says it with a number:

| program (middle size) | distinct pieces | they cover | instructions in all | instructions in the rules (at most 256) |
|---|---|---|---|---|
| fib | 15 | 100% | 136 | 980 |
| fib_iterative | 6 | 100% | 38 | 49 |
| loop | 3 | 100% | 11 | 128 |
| nested_loops | 7 | 100% | 24 | 465 |
| mandelbrot | 10 | 100% | 83 | 693 |
| sieve | 13 | 100% | 71 | 450 |
| matrix | 16 | 100% | 84 | 1,590 |

The pieces found without running any inference cover everything, with fewer of them and less code. The grammar finds the same thing the hard way.

### Another input

The grammar of the largest size, against a run of the same program at another size (25, 73,000, 2,200,000, 263, 47, 73,000 and 33):

| program | rules that are rules there too | of the top rules | replay on its own trace | bails | replay on the other | bails |
|---|---|---|---|---|---|---|
| fib | 111 of 123 (90%) | 18 of 18 | 85.4% | 80% | 85.4% | 80% |
| fib_iterative | 64 of 64 (100%) | 5 of 5 | 100.0% | 0% | 100.0% | 0% |
| loop | 21 of 21 (100%) | 1 of 1 | 100.0% | 0% | 100.0% | 0% |
| nested_loops | 31 of 67 (46%) | 4 of 12 | 100.0% | 18% | 100.0% | 0% |
| mandelbrot | 243 of 682 (36%) | 6 of 10 | 100.0% | 3% | 100.0% | 3% |
| mandelbrot, half as wide | 185 of 682 (27%) | 5 of 10 | 100.0% | 3% | 100.0% | 3% |
| sieve | 930 of 1,194 (78%) | 18 of 20 | 100.0% | 5% | 100.0% | 5% |
| matrix | 18 of 99 (18%) | 8 of 20 | 99.7% | 28% | 98.8% | 62% |

The roadmap expects a different input to give a different grammar, and for the grammar as a whole it does: between 18% and 100% of the rules survive, and what is lost are the rules that spell out how many times a loop ran. The rules at the top survive in effect even when they are not rules of the other grammar, because an iteration is an iteration. That is again the loop, not the grammar.

`fib` shows the other known failure. Its rules fit the derivation, where the end of the trace is known, but at run time which rule fits depends on `n`, which no rule has looked at yet. Four tries in five bail, and the replay covers 85% where the grammar covers 99.86%. Rules of any length are worse: in `fib_iterative` at 10,000 they cover 100% of the derivation and 12% of the replay, because one rule is a whole period of fifty outer iterations and fits only when it is entered at the right one.

### What a compiled version would remove

Counted inside the rules of at most 256 instructions, weighted by how often the replay runs them, per 100 bytecode instructions at the middle size:

| program | dispatches | branches that stay as guards | kind checks | kind checks left | entries into a rule |
|---|---|---|---|---|---|
| fib | 100 | 25 | 140 | 42 | 18 |
| fib_iterative | 100 | 16 | 114 | 76 | 15 |
| loop | 100 | 25 | 125 | 2 | 1 |
| nested_loops | 100 | 17 | 133 | 5 | 2 |
| mandelbrot | 100 | 8 | 128 | 22 | 4 |

"Kind checks left" counts the first read of each variable in a rule and takes the rest as known. It is an estimate, and a low one. So a compiled rule would drop nearly every dispatch and between a third and all but a few of the kind checks.

Khipu's kernels already drop all of them, since they compile the same loops from the source with the kinds settled at entry. At the sustained sizes:

| program | bytecode | native tier today |
|---|---|---|
| fib | 150 ms | 15.0 ms |
| fib_iterative | 519 ms | 11.9 ms |
| loop | 373 ms | 19.1 ms |
| nested_loops | 183 ms | 3.6 ms |
| mandelbrot | 98 ms | 1.7 ms |

The bytecode column is one run with experiment 13's sampler on, start-up included, so it is a little high; the native column is a median of seven less the start-up. Compiled rules would remove what is between the two columns, and it is already gone. Against the native tier the estimate is no gain, and probably a loss where a rule starts with a guard in the middle of a loop that the kernel runs straight through.

### Cost

A trace is 4 bytes an instruction, and the bytecode runs about 300 million a second on `loop`, so a second is over a gigabyte, as the roadmap says. The grammar is small whatever the trace, 21 rules for 12 million instructions. Recording that trace took 0.25 s and reading, inferring, choosing and replaying took 2.3 s, three runs each, on a machine busy with builds.

## Verdict

**The threshold is passed and the idea is not worth building.** The top twenty rules cover at least 99.86% of the trace of each of the five numeric benchmarks, against the 90% asked for, with rules short enough to emit. By the number written down first, the hypothesis holds.

What the number was meant to show does not. The rules are iterations of loops the parser already names, a cut at loop headers and function entries covers 100% with at most sixteen pieces and less code, and the native tier already compiles those loops. The interesting claim, a unit that crosses function boundaries and that no static compiler would see, does not appear in any of the seven programs.

The threshold was too easy, and that is worth keeping: a program that spends its time in loops has a trace that repeats, and any grammar covers a repeating trace. A test that could have failed would ask how much the rules cover beyond the static pieces.

## What this does not show

- The seven programs are small, and all of them are loops or one recursion. A large program with dispatch through many small functions, an interpreter or a request handler, is where a rule across functions could appear, and none was traced.
- Nothing was compiled. The table of what would be removed is a count, not a time.
- Kinds never change in these programs, so guards on kinds were never tested.

## What would come next

Nothing on these benchmarks. If the idea is taken up again, the first step is one trace of `examples/backend` under load, the same static cut, and one question: is there a rule with more than 5% of the trace that crosses two calls and is not a loop body with its callees inlined.
