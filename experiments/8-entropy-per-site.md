# Experiment 8 — entropy per site

## Hypothesis, written before measuring

Most sites carry under two bits and the hot ones under one.

- A site is one place in the source: a call, a field access or index, a parameter, a binary operator, a loop. The standard library's functions count, its top level does not.
- What is counted is the type that passed through: kind, record shape, struct, list representation, and for a call the callee and the number of arguments. Parameters are counted a second time with their values, and everything a third time with values.
- Most sites: more than half of the sites that ran, and separately of those that ran at least 16 times, since a site that ran once has zero bits whatever it is.
- The hot ones: the fewest sites that make up 90% of all site executions in a program. At least 90% of them must be under one bit.
- Measured over the tests of the examples and the standard library, then over the programs themselves.
