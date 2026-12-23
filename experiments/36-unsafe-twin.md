# Experiment 36 — the unsafe twin

## Context

The roadmap item, under "Experimental phase 6: Heresy":

> The unsafe twin: one core runs the program with every check removed, and the other cores run the same stretches with all checks, a little behind. Nothing leaves the program until its stretch is checked, and a failed check throws the fast run away. A serial program then gains from many cores. Closest prior work: Speck runs security checks behind a speculating process in this way (Nightingale and others, 2008). Experiment: time the bytecode programs of the suite with the checks compiled out, which is the ceiling, then copy the state with `fork` at intervals and check the stretches on four cores; the thesis needs 2× on one serial program. Known failures: checks that cost too little to be worth removing, copies of a large heap, and a run without checks that damages its own memory before anyone notices, so the twin has to live in a process of its own

The twin can never be faster than the program with no checks at all, so that is measured first. It costs a throwaway build, where the twin costs a second process, copies of the state and a way to undo.

Two things have changed since the item was written. The programs of the suite now run as native code, where most types are settled before the loop starts. And [experiment 22](22-bounds-once.md) took the bounds check out of the simple loops by proving it once. Both leave less for a twin to win.

## Hypothesis and threshold, written before anything was measured

**The threshold is the item's: 2× on one serial program.** The ceiling is judged first. A program's ceiling is its time today divided by its time with every check removed, as the median of whole processes, and also with the time of an empty program taken from both, whichever is larger. If no program below reaches 2×, the answer is no, since the twin's own costs come on top, and nothing further is built. If one does, a model of the fast run and its checkers has to keep 2× after those costs.

**The programs**, each at the sustained size of the suite or at the arguments of the experiment it comes from:

- the suite, 20 programs. `parallel` is not serial and `empty` only starts, so these two are reported and cannot decide;
- the loops of experiment 22: `dot`, `scale_add`, `columns`, `largest`, `rows`, `smooth` and `scale_add_while`, over 2,000 items;
- the eight programs of [experiment 28](28-eight-byte-values.md), whose hot loops native code refuses: `mixed_list`, `inventory`, `tree`, `accounts`, `expressions`, `pipeline`, `words` and `json`. No program of the suite is a bytecode program any more, and the item asks for those.

The suite and the loops are run twice, as they run today and with native code off. The second is the ceiling of the interpreter alone, and it counts too, although a user would get it only for a program native code refuses. That is the reading kindest to the idea.

**What counts as a check**: work that changes nothing when the program is right, and only finds out that it is wrong.

| Group | In native code | In the bytecode |
|---|---|---|
| bounds | an index against the length | an index against the length; the VM's own accesses to its stack, code, constants, captures and globals, and the room left when it pushes |
| whole numbers | an index is whole; the ends of a `range` are whole | an index is whole |
| types and shapes | the kinds of the values that enter a loop or a call, the layout of its structs, that the functions it calls are still the same | the tag of each operand and condition, that a callee is a function with that many parameters, that a global is defined, the shape behind a field |
| division | that both sides of `%` are small whole numbers, before the integer instruction | none: dividing by zero is not an error in Khipu |
| depth of calls | the counter in every function, and the test for an error after every call | the length of the list of frames |
| loop budgets | none | the counter in every jump back and every call, and the count of work |
| borrow flags | the lists and structs taken when a loop starts | every read and write of a list, record, struct, captured variable or global |
| contracts | none: no program above has one | the condition of every `requires` and `ensures` |

Counting references is not a check, and neither is choosing between adding numbers and joining strings where a program does both. Those stay.

**Contracts are measured apart and cannot decide.** A contract costs what its author makes it cost, so a program can be written with any ceiling at all. Two small programs show it, one with a contract that compares a number and one with a contract that walks a list, each against a copy with the contracts deleted.

What is expected: under 1.3× for most programs in native code, more for `matrix`, which still checks a column, and for `fib`, which counts its depth at every call; and 1.3 to 1.6× in the bytecode, where the time is in reading instructions and counting references rather than in checking. So the guess is no.

**Also asked**: which single group is the most expensive one left, and whether it could be proven away or moved out of the loop, which would give the same gain with one core and no twin.
