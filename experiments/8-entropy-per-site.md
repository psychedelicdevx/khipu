# Experiment 8 — entropy per site

## Context

From the Experimental section of ROADMAP.md, phase 5:

> Entropy-budgeted compilation: measure the information content of every site. Observe each call site, field access, loop and parameter while the tests run and compute the Shannon entropy of what passed through it, in bits. Zero bits is a constant and gets folded, a struct field with zero bits is removed from the struct, one bit gets two specialized versions, three bits get eight, and above a budget the site stays generic. [...] Experiment: instrument the VM to record a histogram per site over the examples' tests and print the entropy table; the thesis needs most sites under two bits and the hot ones under one. Known failures: tests with low entropy and production with high, so every specialization misses; entropy estimated from few samples is wrong in the direction that specializes too much

The same recording answers [Experiment 9](9-tests-as-warm-up.md), which asks whether the tests saw what the programs see.

## Hypothesis, written before measuring

Most sites carry under two bits and the hot ones under one.

- A site is one place in the source: a call, a field access or index, a parameter, a binary operator, a loop. The standard library's functions count, its top level does not.
- What is counted is the type that passed through: kind, record shape, struct, list representation, and for a call the callee and the number of arguments. Parameters are counted a second time with their values, and everything a third time with values.
- Most sites: more than half of the sites that ran, and separately of those that ran at least 16 times, since a site that ran once has zero bits whatever it is.
- The hot ones: the fewest sites that make up 90% of all site executions in a program. At least 90% of them must be under one bit.
- Measured over the tests of the examples and the standard library, then over the programs themselves.

These lines were committed before the first run. The documentation programs were added after it, as a larger sample.

## Machine and command

| | |
|---|---|
| date | 2026-12-23 |
| branch | `experiment-8` from `main` (0376066) |
| cpu, os | Apple M5, macOS 27.2 |
| rust | release build, link-time optimization off, native code off |
| record | `record.sh target/release/khipu out benchmarks`, `record.sh target/release/khipu out`, `docs.py target/release/khipu out` |
| tables | `python3 experiments/8-entropy-per-site/table.py out`, and `counts.py out` for the figures in the text |

`record.sh`, `docs.py`, `table.py` and `counts.py` are in `experiments/8-entropy-per-site/`. Nothing here is a timing.

## What was built

A counting build of the interpreter, about 600 lines, not meant to stay. It is one commit in the history of this repository, "The virtual machine counts what passes through every site", and the next commit takes it out. To repeat the experiment, build that commit and run the scripts.

- Before each instruction the virtual machine hands its operands to the counter. An instruction that fuses several, such as `JumpUnlessLocalConst`, is counted as the operator in the source, so a site has the same name however it was compiled.
- A site is named by file, function, line and its order on the line. The same function therefore has the same name under `khipu test` and in a program.
- Each site keeps a count per type and a count per value. After 4096 different values the rest are counted in 4096 buckets by hash, so the entropy of such a site is a lower bound. 82 sites met more than 4096 values and the lowest bound among them is above 4 bits, so none is on the wrong side of a threshold.
- A value of a list, record or struct is a hash of its first 16 items, to a small depth. A loop counts the type of what it runs over with its length, and the type and value of each item. A `while` counts the types and values of the variables it uses, on entry.
- Function and loop kernels are off, since native code hides its sites.

Checks: `fib(27)` makes 635,621 calls, and the counter has 635,621 for `n`, with the 2.74 bits that the Fibonacci numbers give by hand. The examples and benchmarks print what the ordinary binary prints. Whenever a type is counted by its hash, its name is compared with the stored one for the first 16 times and at every power of two, so two types sharing a hash stop the program; none did.

The numbers below are from the third recording. The first two were wrong in ways worth knowing:

- The first put all values after the 4096th in one bucket. A parameter with 300,000 different values came out at 0.27 bits, and 61.9% of the hot benchmark sites looked under one bit of value.
- The second combined two hashes so that a pair of equal operands always gave the same result. `x * x` looked constant, and `number, number` and `string, string` looked like one type at an operator. In all the recordings that hid one type at one site, `add` in the reference, and 4 percentage points of the hot benchmark sites' values.

## Numbers

Each program is counted on its own, so a library site used by two programs is two sites. The tests are one group.

### Types

| | sites | executions | under 1 bit | under 2 bits | hot sites | hot under 1 bit |
|---|---|---|---|---|---|---|
| tests | 423 | 3,999 | 99.5% | 100% | 71 | 100% |
| examples | 307 | 122,870 | 100% | 100% | 217 | 100% |
| benchmarks | 281 | 56,655,812 | 100% | 100% | 113 | 100% |
| servers | 114 | 780 | 97.4% | 100% | 67 | 97.0% |
| documentation | 3,037 | 55,155,617 | 99.3% | 100% | 2,632 | 99.2% |

Of the sites that ran 16 times or more, 100% are under one bit in every group: 24 in the tests, 34 in the examples, 184 in the benchmarks, 13 in the servers and 113 in the documentation.

Both halves of the threshold are met with room to spare.

### Parameters with their values, then everything with values

Share of the hot sites under one bit, and of the sites that ran 16 times or more:

| | hot: types | hot: parameter values | hot: all values | 16 or more: parameter values | 16 or more: all values |
|---|---|---|---|---|---|
| tests | 100% | 71.8% | 53.5% | 70.8% | 41.7% |
| examples | 100% | 97.2% | 74.7% | 94.1% | 26.5% |
| benchmarks | 100% | 96.5% | 15.0% | 97.3% | 17.9% |
| servers | 97.0% | 82.1% | 64.2% | 76.9% | 46.2% |
| documentation | 99.2% | 94.2% | 86.2% | 90.3% | 28.3% |

In the second column only the parameters change and the other sites keep their types, so it is mostly a measure of how many sites are parameters. Taken alone, the parameters that ran 16 times or more are under one bit of value like this: tests 0 of 7, examples 0 of 2, benchmarks 0 of 5, servers 2 of 5, documentation 5 of 16. All of them are under one bit of type.

With all values, the benchmarks spend 17.0% of their executions at sites under one bit, and the documentation programs 4.9%.

By class, for the benchmarks' sites that ran 16 times or more:

| sites | number | types under 1 bit | values under 1 bit |
|---|---|---|---|
| calls | 18 | 100% | 100% |
| fields and indexes | 29 | 100% | 20.7% |
| parameters | 5 | 100% | 0.0% |
| binary operators | 104 | 100% | 1.9% |
| loops | 28 | 100% | 25.0% |

A call is constant because its value is its callee, and no call that ran 16 times or more in any program had two callees worth a bit.

## Surprises

**There is nothing between zero and many.** Of the 4,162 sites in the table, 4,122 saw exactly one type. 40 saw more, 25 of those carry one bit or more, and none reaches two. A budget that gives two versions to one bit and eight to three has almost nothing to share out: 99% of the sites want one version. With values it is the other way round. A hot site is a constant or it is a counter with thousands of values, and neither wants two or eight versions.

**The constants are not worth finding.** 7 of the 104 hot benchmark sites that are not calls have a single value. They are the fields `x` and `y` of the one record in `record_access` and of the one struct in `struct_access`, their product in each, and `flags[m] = false` in `sieve`. Both benchmarks build one object and read it in every turn.

**Low entropy under the tests does not carry over.** 14 sites other than calls ran twice or more under the tests, always with one value, and were then used by a program. 3 kept that value. At those 14, 77.4% of the programs' executions had another value. Folding a zero-bit site would have been wrong at 11 of 14, which is the first known failure in the roadmap.

**The tests are short.** They execute 423 sites 3,999 times. Only 24 sites ran 16 times, so for the other 399 the entropy is a statement about the sample. That is the second known failure.

## What breaks the hypothesis

With types, no program does. The sites that vary are generic or untyped functions called with different things: `apply_twice` in the book, `first_or`, `second` and `add` in the reference, `router` choosing among three handlers (1.52 bits, the highest anywhere), `Response.from_json` given a list and a record, and `list.len`.

With values, every benchmark does. Each has at least two hot sites of one bit or more, and in nine of them every hot site is one: `fib_iterative`, `list_index`, `locals`, `loop`, `mandelbrot`, `matrix`, `nested_loops`, `parallel` and `struct_list`. A loop that computes has operands that change.

## Verdict

Yes by the letter, and no reason to build it. Every site is under two bits of type and every hot benchmark site under one, but 99% of the sites have exactly zero. The number the compiler would budget with comes out as a yes or no, and one version behind a guard, which is what a loop kernel is today, covers the yes. Counted with values, as the roadmap's folding needs, the thesis fails: 15.0% of the benchmarks' hot sites are under one bit where 90% was asked.

## What this does not show

- No specialization was built, so nothing is said about speed.
- The programs are small. The largest is a page long. A large program with shared generic code would have more sites that vary, and that is where a budget could matter.
- 70 of the 764 parameters in the examples, benchmarks and documentation have no declared type. How many of those the checker could work out without a profile was not measured.
- The type of a list is its representation and its first item. A list of mixed items looks like one type, which lowers the entropy.
- The entropy of what is stored in a struct field over all instances was not recorded, only of what each access read, so removing zero-bit fields from a struct was not tested. Neither was code layout.
- String templates, `!` and unary minus were not counted.
- `examples/backend/main.kp` was not run, since it needs Redis.

## What would come next

Nothing under this name. The finding worth keeping is that the types at a hot site are fixed in every program here, so a compiler that picks one version from the first values it sees is right. The loop kernels already do that, with a guard at the entry.
