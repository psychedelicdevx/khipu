# Experiment 20 — the compiler that searches for its own output

## Context

From phase 3 of the Experimental section of ROADMAP.md:

> The compiler that searches for its own output: a stochastic superoptimizer (STOKE-style) as the backend for hot kernel blocks, verified against the interpreter on thousands of inputs and proven with an SMT solver, with results cached by block hash so the compiler gets faster the longer you own it. Experiment: random search of 10 million candidates per block over the five numeric benchmark kernels; a thesis only if any block beats the Cranelift output. Known failures: floating-point edge cases that agree on a million inputs and disagree on one, compile times in minutes before the cache warms

## Threshold, written before measuring

Random search of 10 million candidates per block over the five numeric benchmark kernels; a thesis only if any block beats the Cranelift output. The five were fixed beforehand (8681561) as `fib_iterative`, `loop`, `nested_loops`, `matrix` and `mandelbrot`, the benchmarks in `benchmarks/cpu` whose inner loop is number arithmetic; `fib` is a call and `sieve` a store of bools. A block beats the Cranelift output if the candidate gives the same bits on every test input and its measured time is lower by more than the spread of the runs. A lower instruction count or a lower estimated cost does not count.

The machine is the one of [Experiment 21](21-llvm-ceiling.md), which was done first: an Apple M5, Cranelift 0.138.0 at `opt_level=speed`.

## What was built

`experiments/20-superoptimizer/search.c` and `blocks.h`, 297 lines of C.

- **The blocks.** The hottest loop of each kernel, copied by hand from the machine code Cranelift printed: 6, 7, 25, 32 and 23 instructions from the top of the loop to the jump back. A branch out of the loop (the loop's end, a failed check, the slow path of `%`) is an exit with a number.
- **An emulator** of 47 arm64 instructions with flags, conditional compares and memory. Floating-point arithmetic runs as the real instruction, so NaN payloads and signed zeros are the processor's own. A load outside the list, or of an address not a multiple of 8, is a crash.
- **The inputs.** Each test fills every register, the ones a block must not read with noise. Numbers are drawn from eight shapes: NaNs of any payload, infinities, both zeros, denormals, the neighbours of 2^53 and 2^63, whole numbers, fractions, and arbitrary bits. What the kernel guarantees is kept: a list's length is a whole number, a `range` counter starts at 0.
- **The comparison.** Same exit, and the same 64 bits in every register that lives on, including at the exits.
- **The search.** Markov chain Monte Carlo as in STOKE: change, swap, move, replace or delete an instruction; accept by the cost, which is the number of wrong bits plus an estimate of the latency; eight restarts of 1.25 million steps. A cheaper candidate that passes 24 inputs is run on 4,000 fixed ones and then on 2 million fresh ones.
- **Hints.** Constants the block needs in every turn, and a list's length as an integer, are offered in registers, as if hoisted out of the loop. The search may use them or not; it did not have to discover hoisting.

The timing harness assembles the original and the best block into the same loop, runs both on the benchmark's own data, and compares every live register at the end. It and the z3 script are in this branch's history at 3f265d5, as `timing.py` and `prove.py`, not in the tree.

## How it was run

```
clang -O2 -ffp-contract=off -o search experiments/20-superoptimizer/search.c
./search matrix 10000000 8 1
```

The five searches took 4 to 11 seconds each on the efficiency cores.

## Numbers

Milliseconds for the same work, 21 interleaved runs after five discarded, median and range:

| Block | Cranelift's | the search's | | instructions |
|---|---|---|---|---|
| loop | 4.53 (4.50–5.17) | 4.26 (4.12–4.55) | 1.06× | 6 → 4 |
| fib_iterative | 4.92 (4.82–5.21) | 4.66 (4.62–4.81) | 1.06× | 7 → 6 |
| nested_loops | 2.79 (2.74–3.00) | 2.52 (2.50–2.72) | 1.11× | 25 → 22 |
| **matrix** | **5.71 (5.69–5.81)** | **4.13 (4.12–4.17)** | **1.38×** | 32 → 21 |
| mandelbrot | 4.56 (4.44–4.85) | 4.59 (4.40–4.69) | 0.99× | 23, nothing found |

Where a loop starts in memory can change its time by a fifth, so every pair was timed again at eight different byte offsets. `matrix` gained 1.38× or 1.39× at all eight, `nested_loops` 1.10× to 1.15×, `loop` 1.06× to 1.10×, `fib_iterative` 1.03× to 1.05×, `mandelbrot` nothing.

`nested_loops` is timed here without the store and load of the running total that Cranelift really had in that loop, because the emulator has no stack. With them the original takes 3.16 ms.

## What it found

**matrix.** Cranelift's block asks of the counter `k`, already an integer, whether it is whole and not negative once turned into a float, and turns it back into an integer to index with. The search dropped all of that and indexes with the counter. It is a real finding and it holds in the compiler: the same idea written into the lowering makes the whole `matrix` kernel 1.19× faster (3.62 → 3.04 ms). It is a list bounds check, so it was left to Experiment 22; the change is on the branch `experiment-20-counter-index`.

**loop, fib_iterative.** The constant 1 loaded once instead of every turn, and a register copy fewer. Cranelift rebuilds cheap constants on purpose.

**nested_loops.** It dropped the flags that say 7 is whole, small and not zero, and the test for division by zero.

**mandelbrot.** Nothing in 10 million. The block computes `x * x` and `y * y` twice. Removing the copies takes several steps that each make the block worse first. With five times the budget two seeds got the estimate from 55 to 39 and to 44. The better one, which has a conditional compare in place of the branch, was timed and is *slower*: 4.75 against 4.47 ms. Reading the block by eye found the cause in the lowering, and fixing it there gave 1.12× (below).

**The estimate is not the time.** That was the clearest lesson, and it caught the hand-written change too. Dividing by a constant through a multiplication is the textbook improvement, and Cranelift does it when it sees the constant. Showing it the constant made `nested_loops` slower, 2.80 → 3.53 ms (3.25–3.57), and did nothing for `fib_iterative`, 10.25 → 11.00 ms with ranges that overlap. The likely reason is that this processor divides quickly while the multiplier is a 64-bit constant rebuilt from several instructions every turn; that was read from the code, not measured apart. It was taken out again.

## Where the tests were not enough

| | passed 24 inputs, failed on 4,000 | passed 4,000 too, failed within 2 million |
|---|---|---|
| the five searches of 10 million | 409,000 | 0 |
| the six searches of 50 million | 1,558,000 | 1 |

The failure the roadmap predicted happened once, in the larger runs on `nested_loops`: a candidate right on 4,000 inputs chosen to be awkward, and wrong on one of two million more. So testing finds candidates; it does not accept them.

**What z3 can do.** z3 5.4.1, 64-bit floats, single process on the efficiency cores. It was asked for the facts the faster blocks rest on, not for the blocks as a whole:

| Claim | Answer | Seconds |
|---|---|---|
| 7 is whole, small and not zero | proved | 0.01 |
| a counter turned into a float is whole | proved | 1.1 |
| a counter from 0 up, turned into a float, is not negative | proved | 0.06 |
| the float check and one unsigned integer compare agree, for lengths under 2^53 | proved | 3.1 |
| a counter in range survives the trip through a float | proved | 0.9 |
| a remainder that is not 0 has the sign of the left side | proved | 1.2 |
| `x * x + y * y` is the same in either order | proved | 0.01 |
| `2 * x * y` is `(x + x) * y` | no answer in 45 | |
| `a + b + 1` is `a + (b + 1)` | refuted | 1.0 |
| a fused multiply-add is the two steps | refuted | 3.3 |

**Where it cannot.** It answers about comparisons, conversions, signs and rounding to whole numbers. When two blocks compute products of unknown numbers in different ways it has to compare two 53-bit multipliers, and it gave no answer on the smallest case. If the arithmetic is untouched and only its order in the text changes, the two sides are the same formula and there is nothing to solve. Its floats have one NaN, so it cannot speak about payloads; Khipu cannot show them either. It also proves nothing about memory here, which was only tested.

## What was kept

Nothing of the search itself. Reading the blocks side by side with clang's (Experiment 21) gave three changes in `src/jit.rs`, a commit each: the slow path of `%` leaves every register alone, each side of `%` is checked on its own, and conditions jump instead of making a bool. In kernel time `list_index` is 2.72× faster, `fib_iterative` 1.25×, `nested_loops` 1.24× and `mandelbrot` 1.13×; nothing else moved beyond its spread. The table is in Experiment 21.

## Tests

- `jit::tests::a_remainder_keeps_every_bit`: `n % d` for 38 awkward numbers and 11 divisors gives the bits of Rust's `%`, on the quick path and the slow one.
- `native::tests::a_remainder_of_fractions_keeps_every_other_value_of_the_loop`: a loop with 22 running values, two counters and a list alive across slow remainders gives the bytecode's answer. With the convention broken on purpose this test crashes or hangs, and the other two still pass.
- `native::tests::conditions_in_native_loops_stop_where_the_interpreter_does`: `&&`, `||` and `!` that guard an index out of range, nest, or compare NaN, each compiled and equal to the same loop kept on the bytecode.

## Verdict

**Yes, by the rule set beforehand:** in 10 million candidates the search beat Cranelift on four blocks of five, `matrix` by 1.38×. **As a backend, not yet, and probably not first.** All that it found is a missing rule in the lowering, and a rule fixes every program at once, needs no cache, and can be read. The one block it could not improve, `mandelbrot`, had 1.13× waiting in the lowering.

## What this does not show

- The blocks were copied by hand and the hoisted constants were offered. A backend would need to cut blocks, know what lives on, and place what it hoists.
- Nothing was put back into a kernel: a block is timed in a loop of its own.
- One core and one cost table, made from estimates. Another processor would rank the candidates differently.
- The proofs cover the facts, not whole blocks, and no proof was tied to a candidate automatically.

## What would come next

Use the search as a tool for whoever works on the lowering, not in the compiler: run it over the blocks of a new benchmark, and read what it removes. Before it could be a backend it needs a cost that is measured rather than estimated, since the estimate misled twice here: it preferred a slower block for `mandelbrot`, and the same reasoning by hand preferred a slower division.
