# Experiment 12 — speculative parallelism

## Context

From "Experimental phase 3: Only a mad engineer would try" in ROADMAP.md:

> Speculative parallelism: run the iterations of a plain `for` loop on every core with private copies via `pack`, commit in order, roll back on conflict, with `print` buffered so output stays in iteration order. Experiment: write the records and struct benchmark loops as chunked tasks by hand to measure the ceiling with zero speculation cost; under 2× on eight cores kills it, 5× or more earns a conflict detector for list indices only.

The programs, the machine and the way of measuring are those of [Experiment 11](11-loop-decides-layout.md), and the programs are in [its folder](11-loop-decides-layout). The loops keep the layout they are written with, since Experiment 11 found it the faster one.

## Hypothesis

Written before the first measurement.

- The same loops written by hand as chunked tasks on eight workers, with no speculation cost at all, run at least 5 times faster than the sequential loop. Under 2 times on eight cores kills the idea; from 5 times a conflict detector for list indices is worth building; between the two nothing is built.
- The ratio that decides is the one of Experiment 11: start-up taken off, one hundred times the suite's sustained size, the best chunk size of the sweep. The lowest of the three loops decides.
- This machine has four performance cores and six efficiency cores, so eight workers are not eight equal cores. That is stated with the result and does not move the threshold.

## What was written

Eight tasks take chunks from a channel until it is closed. Nothing is checked, buffered or rolled back, so this is the most any version could reach. For `struct_list` each chunk is a slice of the particles that a worker keeps for all the steps.

## The ceiling

One hundred times the sustained size, 7 interleaved runs, whole process, with the ratio of the loops after start-up is taken off:

| `record_access`, turns in a chunk | Time | Ratio |
|---|---|---|
| sequential | 696.9 ms (678–705) | |
| 125,000,000 | 107.1 ms (106–111) | 6.79× |
| 10,000,000 | 108.5 ms (107–109) | 6.70× |
| 1,000,000 | 106.9 ms (107–109) | 6.80× |
| 100,000 | 108.5 ms (108–112) | 6.70× |
| 10,000 | 145.1 ms (145–146) | 4.95× |

| `struct_access`, turns in a chunk | Time | Ratio |
|---|---|---|
| sequential | 629.3 ms (622–641) | |
| 125,000,000 | 107.3 ms (104–111) | 6.12× |
| 10,000,000 | 105.6 ms (105–108) | 6.22× |
| 1,000,000 | 103.9 ms (103–108) | 6.33× |
| 100,000 | 104.4 ms (104–110) | 6.29× |

| `struct_list`, particles in a chunk | Time | Ratio |
|---|---|---|
| sequential | 121.5 ms (120–123) | |
| 250 | 34.3 ms (32–37) | 4.09× |
| 125 | 35.1 ms (33–38) | 3.97× |
| 50 | 34.2 ms (34–36) | 4.09× |
| 20 | 32.8 ms (33–33) | **4.31×** |
| 5 | 35.1 ms (33–40) | 3.97× |

The chunk size hardly matters between an eighth of the loop and about 70 µs of work. Below that the channel shows.

`struct_list` at this size is 116 ms of work, and starting the tasks is still part of the 27 ms that are left. Ten times larger again, 500,000 steps, which the rule above does not use:

| `struct_list`, 500,000 steps | Time | Ratio |
|---|---|---|
| sequential | 1146.7 ms (1129–1167) | |
| four workers, 500 in a chunk | 318.9 ms (318–339) | 3.65× |
| eight workers, 20 in a chunk | 230.4 ms (229–235) | 5.09× |

The ranges allow anything from 4.9 to 5.2×. So the third loop comes to the threshold when it runs for more than a second, and not before.

At the suite's own sustained size, whole processes, eight workers give 1.03× on `record_access` (11.3 → 11.0 ms, inside the ranges) and make `struct_list` slower (6.8 → 10.6 ms).

## The smallest loop that pays

`rounds.kp` runs a loop of a given size many times, on one thread or split across workers that wait on a channel between rounds. This is what splitting a loop costs with tasks that already exist and nothing to copy. Time for one round:

| Turns | One thread | Four workers | Eight workers |
|---|---|---|---|
| 1,000 | 0.9 µs | 15.9 µs | 30.3 µs |
| 3,200 | 2.5 µs | 15.9 µs | 31.9 µs |
| 10,000 | 7.0 µs | 16.8 µs | 33.7 µs |
| 32,000 | 21.9 µs | 19.0 µs | 35.5 µs |
| 100,000 | 67.9 µs | 32.6 µs | 41.6 µs |
| 1,000,000 | 682.5 µs | 196.1 µs | 168.2 µs |

- A split across four costs about 16 µs, and across eight about 30. Four workers break even at about 20 µs of work and eight at between 35 and 40.
- Eight workers beat four somewhere between 0.07 and 0.7 ms of work, and at 0.7 ms they give 4.1×.
- Spawning the tasks for each round instead costs 186 µs for four at 32,000 turns.

One step of `struct_list` is 2.3 µs. Split at each step, which is what an analysis of its `for` loop would do, it would be about seven times slower. The 4.31× comes from giving each worker its particles for the whole program.

## What the copies cost

The item copies with `pack`. A particle costs 130 to 164 ns to send and receive once, and 1.1 ns to move one step, as measured in Experiment 11. One pass over 200,000 particles:

| One pass, 200,000 particles | Time |
|---|---|
| sequential | 60.9 ms (59–65) |
| four workers | 133.0 ms (131–134) |
| eight workers | 140.0 ms (137–146) |

About 55 ms of each is making the list. At 100 passes eight workers still lose, 142 ms against 87. Private copies through `pack` rule out any loop that does not spend some hundreds of steps on each item it copies.

## Verdict

**Not enough: nothing is built.** `struct_list` decides with 4.31×, above the 2× that kills the idea and below the 5× that earns a conflict detector. `record_access` and `struct_access` reach 6.8× and 6.3×.

The number is close to the line, and a loop ten times longer stands on it. Two things that do not depend on which side it falls say the same:

- **A version that is provably right would not touch these loops.** `record_access` and `struct_access` are sums of floating-point numbers. The hand-written versions add the parts in another order, which gives the same answer here only because every partial sum is a whole number below 2^53. A compiler cannot assume that, so it must refuse both.
- **The third would be split at the wrong place.** Its steps depend on each other, so the loop that has no dependency is the inner one, 2.3 µs long, a seventh of what splitting costs.

So the automatic split of loops proven independent would leave all three of these benchmarks as they are.

## What was not done

- No conflict detector, no buffered `print`, no rollback, and no automatic split. No code in `src/` was changed.
- Eight equal cores were not available. The four performance cores alone give 3.3 to 3.6×, and what the efficiency cores add differs by loop. A machine with eight equal cores may well put `struct_list` over 5×.
- Threads that share the kernel's table, with no `pack`, were not tried. They would remove the copies and make the split cheaper than a channel does. How much cheaper is not known.
- Energy was not measured.

## What would come next

If this is taken up again, not with speculation. A loop that writes only `x[i]` at its own index, in lists of numbers, needs no copies: the threads can share the lists, and the proof is in the kernel already. It would pay from some tens of microseconds, about 30,000 items, in a single pass. No benchmark in the suite has that shape, so one is needed first, taken from a real program. The single-thread gain from hoisting bounds checks, in Experiment 11, comes before it: it is simpler and helps short loops as well.
