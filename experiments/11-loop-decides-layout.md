# Experiment 11 — the loop decides the layout

## Context

From "Experimental phase 2: Hypotheses" in ROADMAP.md:

> The loop decides the layout: when the kernel IR sees a loop touching two fields of a struct list with no cross-iteration dependency, choose struct-of-arrays for that list and split the iterations across workers, without the programmer writing SIMD or tasks. Experiment: hand-convert `record_access` and `struct_access` to struct-of-arrays and a four-worker split in Khipu itself; under 3× means the analysis is not worth building.

The item is older than `struct_list`, the suite's only loop over a list of structs, which came with [Experiment 7](7-flat-typed-structs.md). It is added here, since it is the only one of the three with a list to lay out. [Experiment 12](12-speculative-parallelism.md) uses the same programs on eight workers.

Nothing in the language was changed. The question is whether to build the analysis, and the programs an analysis would have to produce can be written by hand.

## Hypothesis

Written before the first measurement.

- Converting `record_access`, `struct_access` and `struct_list` to struct-of-arrays by hand, and splitting each across four workers by hand, makes each at least 3 times faster than the benchmark as it is written. Under 3 times on any of them, the analysis is not worth building.
- The ratio that decides is taken with the start of the process taken off, on the largest size, one hundred times the suite's sustained size, where every fixed cost is smallest. That is the reading most favourable to the idea. The ratio of whole processes at the suite's own sustained size is reported beside it.
- The gain is split in two: the layout alone (one thread), the workers alone (the layout as written), and both.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| commit | 0376066 |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| build | `cargo build --release` |
| command | `python3 experiments/11-loop-decides-layout/measure.py RUNS program:arguments ...` |

`measure.py` runs the programs one after another, round by round, and prints the median and range of the whole process and every output it saw. Every version of a loop printed the same answer. Khipu has no clock finer than a second (`Process.now`), so a loop's own time is the process less the same program with no iterations. Each table is 7 runs, or 9 at the sustained size. Other light work was running on the machine.

The first table of results came from

```text
measure.py 7 record:0 record:1000000000 record_split:1000000000,4,250000000 \
    particles:0,2000 particles:50000,2000 particles_split:50000,2000,4,500 \
    particles_soa_split:50000,2000,4,500 ...
```

## What was written

- `record.kp` and `particles.kp` are `record_access` and `struct_list` with their sizes taken from the command line. `struct_access` was done in the same way.
- **The layout.** `struct_list` becomes four lists of numbers, `x`, `y`, `vx` and `vy`. The other two have one object and no list, so struct-of-arrays can only mean its two fields in two variables.
- **The workers.** Tasks take chunks from a channel, run them and send back a sum or their part of the particles. For `struct_list` each worker takes a slice of the list and runs all the steps on it, since no particle reads another. That is one copy out and one back for the whole program, the cheapest split there is, and more than the roadmap's analysis would find: it has to see that the loop over steps and the loop over particles can change places.
- `particles_split.kp`, `record_split.kp` and `particles_soa_split.kp` are kept in [the folder](11-loop-decides-layout). The versions not kept differ from these by the lines described.

## Results

One hundred times the sustained size: a billion turns, and 50,000 steps over 2,000 particles. "Loop" is the median less the start.

| Loop | As written | Layout | Four workers | Both |
|---|---|---|---|---|
| `record_access` | 652.9 ms (647–658) | 653.4 ms (638–665) | 186.9 ms (186–201) | 186.0 ms (185–188) |
| `struct_access` | 587.2 ms (586–592) | 586.8 ms (586–593) | 167.8 ms (167–173) | the same program |
| `struct_list` | 119.5 ms (119–120) | 236.1 ms (216–264) | 40.1 ms (39–41) | 80.3 ms (75–87) |

| Loop, start taken off | Layout | Four workers | Both |
|---|---|---|---|
| `record_access` | 1.00× | 3.56× | 3.58× |
| `struct_access` | 1.00× | 3.58× | 3.22× |
| `struct_list` | **0.49×** | 3.32× | **1.53×** |

For `struct_access` "both" was not run on its own: with the fields in two variables it is the converted `record_access`, and 3.22× is that program's time against `struct_access`.

At the suite's sustained size, whole processes:

| Loop | As written | Layout | Four workers | Both |
|---|---|---|---|---|
| `record_access` | 11.3 ms (10.9–11.6) | 11.2 ms (10.9–11.8) | 10.2 ms (9.9–10.4) | 10.5 ms (10.3–10.7) |
| `struct_access` | 10.5 ms (10.4–10.6) | 10.4 ms (10.2–11.0) | 10.2 ms (9.7–10.8) | the same program |
| `struct_list` | 6.8 ms (6.6–7.1) | 8.8 ms (8.4–9.0) | 9.7 ms (9.2–10.1) | 10.3 ms (10.1–11.0) |

Start-up is 5 ms of each. `struct_list` spends 0.8 ms in its loop, and starting four tasks costs more than that.

## Why the layout loses

A kernel already does what the layout is for. Since Experiment 1 the fields of a record or struct that a loop reads are plain locals of the kernel, so for one object there is nothing left to convert. A list of structs is copied into a flat table of numbers.

The 2× loss on `struct_list` is not the layout. `for p in ps` needs no bounds check, and `x[i]` checks each access. The loop with `particles[k].x` in place of `p.x`, rows as before and with checks, separates the two:

| `struct_list`, 50,000 steps | Time |
|---|---|
| rows, `for p in particles` | 117.1 ms (117–120) |
| rows, `particles[k].x` | 236.7 ms (194–250) |
| columns, `x[i]` | 237.4 ms (227–265) |

Rows and columns take the same time under the same checks. Experiment 7 found the same from the other side, with a column table inside the kernel and no checks: 1.15 against 1.18 s.

That loop reads every field, which is the worst case for columns. The roadmap speaks of two fields, so a loop of `b.x = b.x + b.v` over a struct with eight fields was measured as well, start and building taken off:

| Two fields of eight | Rows | Columns |
|---|---|---|
| 2,000 structs, 50,000 passes | 63.0 ms | 79.2 ms |
| 500,000 structs, 100 passes | 43.3 ms | 47.2 ms |

The second list is 32 MB as rows and 8 MB as columns, and the columns still do not win. Their checks are part of that. Cranelift does not vectorize, so a kernel handles one number at a time whatever lies next to it, and that is the gain columns exist for.

## Where the layout does help

Copying between tasks. One `send` and `receive` of the same particles, per particle:

| | 2,000 particles | 200,000 particles |
|---|---|---|
| a list of structs | 130 ns | 164 ns |
| four lists of numbers | 25 ns | 28 ns |

A list of numbers is copied as one block and a struct is a node with a value for each field. One step of the loop takes 1.1 ns for each particle, so copying a particle out and back as a struct costs about as much as 240 steps on it. With 200,000 particles and 100 steps, eight workers take 142 ms and one takes 87.

Entering the kernel has a cost of the same kind, on one thread. Copying the structs into the table and back takes 10.6 ns for each of 2,000, about ten steps.

## Verdict

**No.** `struct_list`, the one loop with a list to lay out, gets 1.53× from both together, and the threshold was 3×. The layout is worth 1.00× on the other two and 0.49× on this one. The workers alone give 3.3 to 3.6×, which is not a finding about layout, and is the subject of Experiment 12. The analysis is not worth building.

## What was not done

- No analysis, no change to the kernel, no SIMD. With a backend that vectorizes, columns could win where they lose here, and the question should be asked again then.
- Columns without bounds checks were measured only in Experiment 7, on a loop that reads every field.
- Memory was not measured.

## What would come next

- **Hoisting the bounds check.** `for i in range(n)` with `x[i]` checks every access, and that is half the time of the column version. Checking `n` against each list's length once before the loop, where the lists do not grow and `i` is not assigned, could be worth up to 2× on one thread. It needs no layout and no threads.
- **A loop that reads a struct held in a variable runs on the bytecode.** `loop_entry` takes a record there and not an instance. The first hand-written split of `struct_access` was five times slower than the benchmark for this reason. Three million turns take 60 ms with a struct and 10 ms with a record, one run each. Experiment 7 says in its reading that both compile.
- **A name used twice keeps a loop on the bytecode.** `captured_names` counts a function's own `let i` as a captured `i`, so a loop in a top-level block that uses another `i` has its variable in a cell and is not compiled. It made the first sequential baseline in this experiment 30 times too slow, and those numbers were thrown away.
