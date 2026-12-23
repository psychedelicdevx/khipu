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
