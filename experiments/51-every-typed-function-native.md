# Experiment 51 — every typed function in native code

## Context

The roadmap item, under Performance:

> Whole-program typed AOT: extend the kernel IR from numbers and bools to records, structs, lists, strings and closures, so every function whose types the checker proves compiles to native code, with bytecode only for what stays dynamic

Experiments 2, 3, 4, 6, 7 and 44 took slices of it: numbers, bools, lists of numbers, fields of structs in a loop, closures called in a loop, a string built and measured in a loop. What builds strings, records or lists of values, or calls closures, is still bytecode, and that is what ordinary programs do.

The idea is to give every function the checker has typed a native form with Cranelift. Values stay as they are, 16 bytes in memory. There is no dispatch, a type the checker proved is not tested again, a field is read at a known offset behind one check of the shape, native functions call each other directly, and what is not worth inlining is a call into the runtime.

That is the largest change to Khipu so far, so the first question is what it could give.

## Hypothesis and thresholds, written before anything was measured

Native code makes ordinary programs at least **1.5×** faster, as the median of eight, and none slower than **1.05×**, the time to compile included.

The eight are `page`, `slugs` and `table` from experiment 43, `words`, `json`, `inventory` and `tree` from experiment 28, and `handler`, written for this: a router with three routes and an answer for the rest, called with four requests in turn, without sockets. They are measured on top of experiment 43, where built-ins read their arguments in place.

**The ceiling comes first**, from two sides:

1. *By hand.* Each of the eight is written in Rust over the same `Value`, making the same blocks, telling the collector of the same objects and calling the same built-ins. It reads what it can where it lies instead of counting a reference, keeps numbers in registers, and leaves out the time slices, the limit on recursion and the lines of errors. That is more than a compiler would reach. If the median of the eight is under **1.5×**, start-up included in both, native code is not built.
2. *By profile.* Where each program spends its time on the bytecode: the loop of the interpreter, counting references, the allocator, the collector, comparing and hashing, and the built-ins. It has to agree with the first, or one of the two is wrong and is looked at again.

**One kind of operation.** If the median misses, but one kind alone (calls between functions, fields of records, stepping through a list of values, comparing values) takes at least a third of the time in at least three of the eight, that kind is built. It is kept if at least two of the eight become **1.5×** faster and none is slower than 1.05×.

If the answer is no, the write-up says which part of the time would have to be attacked instead.

What I expect: `inventory`, `words` and `tree` pass 1.5× by hand, and the other five do not, because their time is in built-ins and the allocator.
