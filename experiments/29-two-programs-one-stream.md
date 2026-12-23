# Experiment 29 — two programs in one stream of instructions

## Context

From phase 6 of the Experimental section of ROADMAP.md:

> weave the native code of two unrelated tasks into one function, so that one uses the units of the core that the other leaves idle. Experiment 22 measured `dot` at about 2.9 instructions a cycle, waiting for one addition at a time, on a core that can do several more. [...] the thesis needs 1.6× the work of one core in the same time.

A sum of floats has to be made in order, so `dot` can start one addition only when the last one is done. The multiplications, loads and the addition of another program have nothing to do with that chain. A core with hyperthreading fills such gaps from a second thread. Apple's cores have none, so the compiler would have to do it.

## Hypothesis

Written before the first measurement.

**The gain** of a pair is the time of loop A followed by loop B, divided by the time of one function that does the work of both. **The threshold is 1.6×**, as the roadmap has it. Times are medians of at least 7 interleaved runs.

**The pairs.** `dot` and `scale_add` are the loops of Experiment 22, over 2,000 items, small enough for the first cache. The others are loops of `benchmarks/cpu`.

| | Pair | Expected | Why |
|---|---|---|---|
| 1 | `dot` + `dot`, other lists | 1.9× | two chains that never meet |
| 2 | `dot` + `scale_add`, a turn of one for a turn of the other | 1.4× | 2.8 and 1.35 cycles a turn alone, and no weave can take less than 2.8, which makes 1.48× the most there is |
| 3 | `dot` + `scale_add`, two turns of `scale_add` for each of `dot` | 1.7× | the same loops, with the gap filled |
| 4 | `loop` + the inner loop of `nested_loops` | 1.4× | a sum of a counter, and a sum of remainders |
| 5 | `nested_loops` + `nested_loops` | 1.3× | two sums of remainders, whose checks already use the core |
| 6 | `scale_add` + `scale_add` | 1.0× | no item waits for another, so nothing is idle |
| 7 | `mandelbrot` + `mandelbrot`, other pixels | 1.4× | long chains, but the number of turns differs from pixel to pixel |

Pair 6 is the one expected to lose.

**Checks.** `main` checks each list access in every turn; the branch of Experiment 22 checks once before the loop. Each pair with a list is measured both ways. The form with one check decides, since that is where the 2.9 instructions a cycle were seen. With a check in every turn, `dot` ran at almost 9 instructions a cycle, and there I expect weaving to give nothing.

**Lengths.** The woven loop runs as many turns as the shorter loop has, then the rest of the longer one runs alone. `dot` + `dot` is also measured with the second loop at half and at a tenth of the length, and with lists too large for the caches.

**How it is judged.**

- *Yes*: pairs 1 and 2, which the roadmap names, both reach 1.6×, and still do when every performance core is busy, which is the only time weaving is of any use. A pair that comes out under 0.95× then needs a rule that keeps it apart, known before it runs.
- *Only for some loops*: pair 1 reaches 1.6× and pair 2 does not. The thesis is about two unrelated tasks, so this is a no for the thesis, and the write-up says which loops gain and whether the compiler could tell.
- *No*: pair 1 fails.
- Pairs 3 to 7 cannot turn a no into a yes. They show how far the result carries.

**Order.** First the loops in C, compiled by clang without vector instructions, then with them. Next to them the rivals: one `dot` with several sums, which changes the result, and two tasks on two cores. Real Khipu programs follow only if the C passes. A Khipu loop whose body holds both bodies is already a woven kernel, so that can be measured without touching the compiler.
