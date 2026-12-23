# Experiment 26: the door into native code

## Context

Two experiments of the same night met the same cost from two sides. A loop that stays on the bytecode and calls a tiny function runs slower once that function has been compiled than if it had never been.

- Experiment 23 ran 6 million calls to 300 tiny functions: 389 ms with native code, 236 ms without, about 25 ns lost on every call.
- Experiment 19 measured 77 ms against 62 ms on `write_heavy.kp`, one million calls to a function that adds a global to its argument.

A tiny body is only a few instructions on either side, so what is being measured is the door: checking and unpacking the arguments, setting up the context, the jump, and putting the answer back.

## Hypothesis

The cost of entering and leaving native code from the bytecode can fall so far that no tiny function is slower compiled than not.

Written before the first measurement, 2026-12-23:

- **The two programs.** `many` (experiment 23's program, 20,000 turns of 300 calls) and `write_heavy` (experiment 19's, with 6 million calls instead of one million so that start-up is a small share). On each, the median with functions compiled must be no higher than the median of the same source built so that a function is never compiled for being called often.
- **Eleven doors.** One program for each shape of tiny function that can be compiled: no body, a constant, its argument, one addition, one branch, a bool, four arguments, a global read, a global written, an item of a list, a field of a struct. Each is called 6 million times from a loop that stays on the bytecode. The same rule holds for each, except that a median inside the other build's range counts as equal.
- **Nothing pays for it.** On the twenty benchmarks of `benchmarks/suite.json` at their sustained size, no median may be above the slowest run of the binary before the change.
- Every program must print the same as before.

If the two programs pass and some of the eleven shapes do not, the answer is "partly", and the shapes that fail are named. If the door cannot be made cheap enough, the alternative is measured: not compiling a function whose body is too small to pay, decided from the size of its kernel.
