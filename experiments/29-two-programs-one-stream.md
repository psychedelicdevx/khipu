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

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| os | Darwin 27.2.0, arm64 |
| clang | Apple clang 21.0.0 (clang-2100.5.3.3), `-mcpu=native -ffp-contract=off` |
| Khipu | d347439 (`main`, a check in every turn) and c689d77 (Experiment 22, one check before the loop), `cargo build --release` |

```text
bash experiments/29-two-programs-one-stream/build.sh DIRECTORY
DIRECTORY/scalar pairs      -O2, no vector instructions, no unrolling
DIRECTORY/vector pairs      -O3, both allowed
DIRECTORY/scalar sums       one dot with 1, 2, 4 and 8 sums
DIRECTORY/scalar cores      one core, two cores, four busy cores
python3 experiments/29-two-programs-one-stream/run.py BINARY BINARY
```

The C runs are 11, interleaved, most of them 5 to 30 ms long, with instructions and cycles from the counters behind `/usr/bin/time -l`, read before and after the loop. All of them ran on performance cores. The Khipu runs are 7, whole processes. Other experiments were using the machine between the measurements, not during them.

The C program first runs every weave with 81 combinations of lengths from 0 to 8, and with an index that fails in either loop, and compares each total and list, bit for bit, with the two loops run apart. A loop that fails stops alone and the other goes on to its end.

**One mistake on the way.** In the first run pair 5 gained 1.99×. Both loops computed the same remainders, and clang had seen that and computed them once. The two now start from different numbers, and the gain is 1.23×. Nothing below is from that run.

## Results in C

Without vector instructions. Cycles are for one turn of A.

| Pair | A | B | A then B | Woven | Woven, a cycle | Gain | Expected |
|---|---|---|---|---|---|---|---|
| 1 `dot` + `dot` | 2.50 | 2.52 | 23.20 ms (23.09–29.03) | 12.98 ms (12.95–17.09) | 4.6 instructions | **1.79×** | 1.9× |
| 2 `dot` + `scale_add` | 2.50 | 1.02 | 16.27 ms (16.23–16.68) | 12.77 ms (12.75–12.80) | 5.1 | **1.27×** | 1.4× |
| 3 `dot` + two turns of `scale_add` | 2.50 | 2.04 | 15.75 ms (15.69–16.06) | 9.20 ms (9.18–9.23) | 7.5 | 1.71× | 1.7× |
| 4 `loop` + `nested_loops` | 2.39 | 2.72 | 11.82 ms (11.79–11.85) | 6.91 ms (6.89–7.07) | 7.7 | 1.71× | 1.4× |
| 5 `nested_loops` twice | 2.71 | 2.72 | 12.57 ms (12.56–12.70) | 10.21 ms (10.15–10.36) | 8.6 | 1.23× | 1.3× |
| 6 `scale_add` twice | 1.02 | 1.02 | 18.86 ms (18.83–18.99) | 14.75 ms (14.71–15.02) | 9.4 | 1.28× | 1.0× |
| 7 `mandelbrot` twice, a pixel | 97.5 | 97.1 | 25.28 ms (25.25–25.33) | 20.29 ms (20.16–20.61) | 3.5 | 1.25× | 1.4× |

**Pair 2 could not have passed.** A weave takes at least as long as the slower of its two loops, here the one held up by its chain, so the most it can gain is (A + B) / max(A, B). For pair 2 that is 3.52 / 2.50, or 1.41×, on any processor with these two times. Two loops reach 1.6× only if the faster takes at least 0.6 of the time of the slower, for the stretch that they run together. Pair 3 is the same two loops with twice the turns of `scale_add`, and passes.

- Pair 6, the one expected to lose, gained. `scale_add` takes one cycle a turn, which is one jump a cycle, and two turns behind one jump are better. Unrolling the loop alone would do the same, and with clang free to do so the gain is 1.04×.
- Pair 7 waits for the longer of two pixels, and that difference is lost at each of 562,500 pixels.
- No pair lost.

With vector instructions and unrolling allowed:

| Pair | A then B | Woven | Gain |
|---|---|---|---|
| 1 `dot` + `dot` | 20.48 ms (20.48–20.51) | 10.88 ms (10.77–10.97) | 1.88× |
| 2 `dot` + `scale_add` | 12.02 ms (12.01–12.14) | 10.48 ms (10.44–10.53) | 1.15× |
| 3 `dot` + two turns of `scale_add` | 10.35 ms (10.34–10.40) | 8.06 ms (8.01–8.08) | 1.28× |
| 4 `loop` + `nested_loops` | 11.85 ms (11.84–11.89) | 6.99 ms (6.87–7.03) | 1.70× |
| 5 `nested_loops` twice | 12.38 ms (12.37–12.45) | 10.19 ms (10.16–10.39) | 1.21× |
| 6 `scale_add` twice | 7.08 ms (7.06–7.09) | 6.80 ms (6.78–6.83) | 1.04× |
| 7 `mandelbrot` twice | 26.93 ms (26.87–27.02) | 20.75 ms (20.65–20.92) | 1.30× |

`scale_add` takes a third of its time here, so it has less to put into the gaps of `dot`. The better a compiler gets at loops without a chain, the less there is to weave with one.

### Checks in every turn

| Pair | A then B | Woven | Gain |
|---|---|---|---|
| 1 `dot` + `dot` | 25.60 ms (25.57–25.64) | 14.34 ms (14.30–14.84) | 1.79× |
| 2 `dot` + `scale_add` | 21.67 ms (21.65–21.73) | 15.34 ms (15.31–15.53) | 1.41× |
| 3 `dot` + two turns of `scale_add` | 15.28 ms (15.23–15.50) | 12.83 ms (12.77–13.02) | 1.19× |
| 6 `scale_add` twice | 17.74 ms (17.68–17.84) | 15.87 ms (15.83–16.00) | 1.12× |

This table flatters Khipu. clang needs 12 instructions for a turn of the checked `dot`, since it knows that a counter is whole and not negative. Khipu's own code on `main` takes 27, and there the first pair gains 1.22× (below).

### Lengths

| `dot` + `dot` | A then B | Woven | Gain | Most possible |
|---|---|---|---|---|
| both 2,000 | 23.20 ms (23.09–29.03) | 12.98 ms (12.95–17.09) | 1.79× | 2× |
| 2,000 and 1,000 | 17.31 ms (17.30–17.45) | 12.31 ms (12.27–12.34) | 1.41× | 1.5× |
| 2,000 and 200 | 12.74 ms (12.69–13.00) | 11.76 ms (11.73–11.97) | 1.08× | 1.1× |
| both 2,000,000, 64 MB of lists | 23.59 ms (23.54–23.66) | 12.99 ms (12.97–13.34) | 1.82× | 2× |

Memory is not the limit. Lengths are.

## The rivals

**Several sums in one `dot`.** Without vector instructions:

| Sums | Time | Gain | Total |
|---|---|---|---|
| 1 | 23.17 ms (23.06–23.33) | | 52155000.001257263 |
| 2 | 11.95 ms (11.93–11.99) | 1.94× | 52155000 |
| 4 | 5.87 ms (5.86–5.90) | 3.95× | 52154999.999976054 |
| 8 | 4.65 ms (4.63–4.70) | 4.98× | 52154999.999930218 |

This needs no second program and gains more than any weave of two, but no two of the totals are the same, so Khipu may not do it.

**Two cores, and all cores busy.** Each row is wall time. In the columns for four cores, all four performance cores do both loops, apart or woven.

| Pair | One core, apart | Woven | Two cores, a loop each | Four cores, apart | Four cores, woven | Gain when busy |
|---|---|---|---|---|---|---|
| 1 `dot` + `dot` | 23.10 ms | 12.97 | 11.72 (1.97×) | 23.66 (23.55–24.78) | 13.25 (13.22–14.98) | **1.79×** |
| 2 `dot` + `scale_add` | 16.30 ms | 12.79 | 11.61 (1.40×) | 16.71 (16.58–20.83) | 13.05 (13.00–16.26) | **1.28×** |
| 3 with two turns | 15.75 ms | 9.18 | 8.76 (1.80×) | 16.07 (16.02–16.30) | 9.54 (9.43–9.89) | 1.68× |
| 4 `loop` + `nested_loops` | 11.83 ms | 6.95 | 6.37 (1.86×) | 12.03 (12.02–16.84) | 7.06 (7.05–10.94) | 1.70× |
| 5 `nested_loops` twice | 12.62 ms | 10.21 | 6.36 (1.98×) | 12.81 (12.79–12.91) | 10.71 (10.41–12.33) | 1.20× |
| 6 `scale_add` twice | 20.29 ms | 15.85 | 9.94 (2.04×) | 19.76 (19.60–24.81) | 16.19 (16.09–17.28) | 1.22× |
| 7 `mandelbrot` twice | 25.32 ms | 20.10 | 12.84 (1.97×) | 25.76 (25.74–26.04) | 20.53 (20.47–20.86) | 1.25× |

A second core is better than a weave in every pair. When there is none to be had, weaving gains nearly as much as it does on one core, at most 0.06× less.

## The same pairs in Khipu

A loop with both bodies in it is lowered to one kernel, so these are the weaves as Cranelift compiles them, with nothing changed in the compiler. The programs are in [the folder](29-two-programs-one-stream), and each prints the same apart, woven, and with its loops kept on the bytecode. Cycles are for one item, medians of 7 whole processes, start-up included, which hides a few hundredths of the gain.

| Program | `main`: apart | woven | Gain | One check: apart | woven | Gain |
|---|---|---|---|---|---|---|
| 1 `dot_dot` | 6.15 (6.13–6.17) | 5.06 (5.04–5.10) | 1.22× | 5.60 (5.55–5.61) | 2.87 (2.87–2.89) | **1.95×** |
| 2 `dot_scale` | 6.58 (6.44–6.89) | 5.08 (5.04–5.16) | 1.30× | 4.20 (4.18–4.21) | 2.93 (2.93–2.94) | **1.43×** |
| 3 `dot_scale2` | 4.95 (4.87–5.12) | 4.14 (4.12–4.67) | 1.20× | 2.82 (2.81–2.83) | 2.40 (2.34–2.46) | 1.18× |
| 4 `loop_nested` | 5.99 (5.93–6.06) | 3.23 (3.20–3.25) | 1.86× | 6.02 (5.94–6.09) | 3.23 (3.20–3.25) | 1.86× |
| 5 `nested_nested` | 6.01 (5.93–6.10) | 5.18 (5.11–5.28) | 1.16× | 6.07 (5.94–6.13) | 5.15 (5.13–5.22) | 1.18× |
| 6 `scale_scale` | 6.87 (6.70–7.23) | 5.90 (5.53–6.50) | 1.16× | 2.79 (2.74–2.81) | 2.72 (2.70–2.72) | 1.03× |

- The picture is that of the C, and pair 2 fails here too.
- On `main` the woven `dot_dot` runs at 8.2 instructions a cycle. The checks already use what weaving would have used, as expected. Weaving is only worth a thought after Experiment 22.
- `dot_scale2` is held back by how it has to be written. Its second turn reads `vs[HALF + i]`, which keeps its check. A weaver in the compiler would not have that problem, and the C shows what it could reach.
- `mandelbrot` was not written in Khipu. Its two loops end at different turns for each pixel, and the C had already put it far below the threshold.

**A pair that was not named in advance.** The one program of the suite that spawns tasks, `parallel`, starts eight copies of one function, so its natural pair is that loop with itself. The loop computes `total = (total + i * seed) % 1000003`, a long chain. It was added after the C tables were known, so it cannot count towards the verdict. `crunch_crunch` takes 58.7 cycles a turn apart (58.5–60.2) and 30.2 woven (30.1–30.2), **1.95×**, and 1.94× on `main`.

## Verdict

**No, by the rule above: only for some loops.** `dot` with `dot` gains 1.79×, and keeps it with every performance core busy. `dot` with `scale_add`, the pair of two different programs, gains 1.27× in C and 1.43× in Khipu, where 1.6× was asked, and its limit is 1.41× in C whatever the weaver does. Three of the seven pairs pass in C, and two of the six written in Khipu.

The core does leave units idle, and a second program can use them. What fails is "unrelated". To gain 1.6× the two loops must both spend their time waiting on a chain, or fill each other's gaps in the right proportion, and they must run for about as long. Two tasks picked at random have no reason to fit.

A compiler could tell in advance. The length of the chain and the number of instructions in a turn are both known from the kernel, and so is the count of a `range` when the loop starts. The gain can be no more than (A + B) / max(A, B), and no more than what the core can retire.

## What it would take in the runtime

Nothing was built, since the ceiling did not pass and the change is not small. Read from the source:

- **Meeting.** A worker runs a task's loop to its end and takes a new task only when none of its own is ready (`run_worker` in `src/task.rs`). To weave, a task would have to stop at the head of its loop while the worker runs another one, on the bytecode, until that one reaches a loop, blocks or ends.
- **One function for two loops.** Each pair needs a kernel of its own, compiled on each worker, since compiled code belongs to a thread. A program with 20 loops has 210 pairs.
- **Two of everything.** A kernel has one context, with one error, one line and one flag that says a list was written, and one buffer of 16 arguments. A failure in one loop must become the error of its own task and leave the other running.
- **Leaving in the middle.** A task whose loop is done should not wait for the rest of the other's. The kernel would have to return at that point and the longer loop go on from the turn it had reached. The counter of a `for` is not one of the program's variables, so there is no way in today except at the start.
- **A loop with no end** holds its worker today. Woven, it would hold a second task as well, unless the point above is solved.

## What was not done

- Only one machine. A processor with hyperthreading does this in hardware, and one with a smaller window would show other numbers.
- The time to compile a pair was not measured, and neither was energy.
- No weave of more than two loops, and none that gives a finished `mandelbrot` pixel's place to the next pixel, which might mend pair 7.
- Placement of code moves a tight loop by up to 1.2× (Experiment 21). It was not varied here. Pair 1 is 1.12 times above the threshold in C and 1.22 times in Khipu, so its pass in C alone would not be firm. Pair 2 is too far below for placement to matter.

## What would come next

- **Copies of one function.** `spawn` in a loop starts many tasks with the same code and often the same length. That is one kernel for each loop instead of one for each pair, and chains of equal length, the case that gained 1.95×. It is a different thesis, two copies of one program and not two programs, and needs a threshold of its own.
- **One program with itself.** In `matrix` each `sum` over `k` is separate from the next one's. Two turns of the loop over `j` woven together would keep every sum in order and so every result, with no scheduler involved. Not measured.
