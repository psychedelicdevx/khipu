# Experiment 28 — values of eight bytes

## Context

The roadmap item, under Performance:

> 8-byte values: NaN-boxing or a tagged word instead of the 16-byte `Rc`/`RefCell` enum, with `UnsafeCell` where the compiler proves there is no aliasing

A `Value` is 16 bytes: a tag and a number or a pointer. Every place on the VM's stack, every item of a list of mixed values, every field of a record, a struct or an enum value, every captured variable and every global is one. A word of 8 bytes that holds either a number or a tagged pointer would halve all of them.

Much of what this once promised is already had another way. Loops over numbers run as native code, where a number is a register. A list of numbers takes 8 bytes an item and a list of bools 1. What is left is the bytecode: lists of mixed values, records, structs with text in them, enums, closures, the HTTP server, and the memory all of these take.

The price is high. `Value` is a Rust enum, and the source names one of its variants in about 850 places in 50 files. A word cannot be matched on, so each of them changes, and the dropping, cloning and sharing that the compiler checks today become `unsafe` code that a reviewer has to check.

So the first question is not how to build it but how much it could give. This is phase one, which rewrites nothing in the runtime.

## Hypothesis and thresholds, written before anything was measured

An 8-byte value makes the programs that stay on the bytecode faster, or everything that holds values smaller, by enough to pay for changing every file that matches on one.

**Speed.** Eight programs in `experiments/28-eight-byte-values`, written for this, whose hot loops the native code refuses because text, `none`, records or enums are in them: `mixed_list`, `inventory`, `tree`, `accounts`, `expressions`, `pipeline`, `words` and `json`. An 8-byte value would have to make the median of them **1.20× faster**. Since it is not built, that is judged from two sides, and both must hold:

- *Padding.* Khipu with `Value` padded to 32 bytes is at least 1.20× slower than with 16, as the median of the eight. If doubling a value costs less than that, halving it will not give more. A build with 24 bytes is measured beside it.
- *Model.* A small interpreter outside Khipu, with counted references, runs the same bytecode over three layouts: the enum as it is, a NaN-boxed word, and a tagged word. The better of the two words is at least 1.20× faster than the enum, as the median of five programs: `mixed_list`, `record_fields`, `records_made`, `calls` and `tree`. A sixth, `arithmetic`, is reported and does not count, since Khipu runs such loops as native code.

**Memory.** Five programs that keep what they make: `keep_mixed`, `keep_records`, `keep_tree`, `keep_structs`, and `parked` with 4,000 tasks. Their peak memory, less that of an empty program, would have to fall by **25%** as the median. It is predicted from the padded build: going from 16 to 24 bytes adds 8 for each value held, and going to 8 takes the same 8 away.

**Nothing may get worse.** No program of the model may be slower than 0.97× of the enum with the layout that would be chosen.

Phase two is worth proposing if speed holds, or if memory holds, and nothing gets worse. Otherwise the answer is no.

The HTTP server is measured with the padded builds, `/hello` and `/json`, in requests a second and peak memory. It is reported and does not decide: experiment 10 found 57 to 69% of its time in system calls.

**`UnsafeCell` instead of `RefCell`** is the second half of the item and does not need the first. It is a fourth layout of the model: the enum, with no borrow flag. It is worth a proposal of its own at 1.05× as the median of the same five.
