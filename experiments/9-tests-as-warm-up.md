# Experiment 9 — the test suite as the warm-up

## Hypothesis, written before measuring

Under 5% of site executions see a type the test profile never saw.

- Sites and types are those of Experiment 8, except that a call is a hit when the kind of callee, its parameter count and the receiver's type were seen; the same callee is a stricter count, reported beside it.
- A site the tests never reached has an empty profile, so every execution of it is a miss. Such misses are also reported apart from those at a site the tests did reach.
- `khipu test file.kp` runs the file's top level before its tests, so a profile of the whole command contains the program itself and says nothing. The deciding profile holds only what ran inside `test` blocks, `example` lines and random calls. The profile of the whole command is reported beside it.
- Decided on the examples, as the roadmap says. The benchmarks and the servers are reported in the same table.
