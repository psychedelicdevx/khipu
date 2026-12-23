# Experiment 28 — values of eight bytes

## Context

The roadmap item, under Performance:

> 8-byte values: NaN-boxing or a tagged word instead of the 16-byte `Rc`/`RefCell` enum, with `UnsafeCell` where the compiler proves there is no aliasing

A `Value` is 16 bytes: a tag and a number or a pointer. Every place on the VM's stack, every item of a list of mixed values, every field of a record, a struct or an enum value, every captured variable and every global is one. A word of 8 bytes that holds either a number or a tagged pointer would halve all of them.

Much of what this once promised is already had another way. Loops over numbers run as native code, where a number is a register. A list of numbers takes 8 bytes an item and a list of bools 1. What is left is the bytecode: lists of mixed values, records, structs with text in them, enums, closures, the HTTP server, and the memory all of these take.

The price is high. `Value` is a Rust enum, and the source names one of its variants in 853 places in 44 files, 691 of them outside the tests, and about 410 of those are patterns. A word cannot be matched on, so each of them changes, and the dropping, cloning and sharing that the compiler checks today become `unsafe` code that a reviewer has to check.

So the first question is not how to build it but how much it could give. This is phase one, which rewrites nothing in the runtime.

## Verdict

**No. All three lines are missed, so phase two is not proposed.**

| | Asked for | Found |
|---|---|---|
| speed, by padding: 32 bytes against 16, median of eight programs | at least 1.20× slower | **1.02×** |
| speed, by the model: NaN-boxing against the enum, median of five | at least 1.20× faster | **1.19×** |
| memory, by padding: predicted fall, median of five | at least 25% | **16%**, and 13% at most after rounding by the allocator |
| `UnsafeCell` in place of `RefCell`, median of five | at least 1.05× faster | **1.01×** |

The model misses its line by a hair, and a second run gave 1.18×. The padding misses by far, and both were needed. A third layout, added after these numbers were known, says why they disagree: a word of 16 bytes with the same hand-written copying and dropping is as fast as the one of 8. What the model gains does not come from the size.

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

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at e300caa |
| cpu | Apple M5, 10 cores, 16 GB |
| os | macOS 27.2 |

```
E=experiments/28-eight-byte-values
python3 $E/measure.py time 9 pad16,pad24,pad32 $E/mixed_list.kp ... $E/json.kp
python3 $E/measure.py memory 5 pad16,pad24,pad32 benchmarks/startup/empty.kp $E/keep_mixed.kp ... $E/parked.kp
python3 $E/measure.py serve 5 pad16,pad24,pad32 /hello /json
rustc --edition 2024 -C opt-level=3 -C panic=abort -C codegen-units=1 -o model $E/model.rs
python3 $E/measure.py model 9 enum,enum32,unchecked,nanbox,tagged model mixed_list record_fields records_made calls tree
python3 $E/measure.py model 5 enum,enum32,unchecked,nanbox,tagged model arithmetic keep
python3 $E/measure.py model 9 enum,wide,nanbox model mixed_list record_fields records_made calls tree arithmetic
```

`pad16` is a release build of `main`. `pad24` and `pad32` are the same with one more variant in `Value`, `Padding([u64; 2])` or `Padding([u64; 3])`, which is never made. They are not kept. The ways run in turn, each round starting with another one, after one round that is not counted. Tables give the median and the range, and every way printed the same answer. Other heavy work was kept off the machine by a lock.

The sizes of the eight programs were raised once, before any two binaries were compared, so that each runs for about 200 ms. With native code switched off they take the same time, between 0.92× and 1.00× of `main`, so they do stay on the bytecode.

## Padding

| Program | 16 bytes | 24 bytes | 32 bytes | 24 | 32 |
|---|---|---|---|---|---|
| `mixed_list` | 197.6 ms (196.2–201.7) | 196.1 ms (193.7–199.0) | 200.8 ms (198.9–203.1) | 0.99× | 1.02× |
| `inventory` | 227.5 ms (220.5–230.4) | 235.9 ms (227.0–248.2) | 238.8 ms (235.1–242.3) | 1.04× | 1.05× |
| `tree` | 215.6 ms (211.8–223.3) | 222.9 ms (220.8–225.5) | 218.4 ms (212.6–225.2) | 1.03× | 1.01× |
| `accounts` | 190.8 ms (186.8–206.7) | 193.2 ms (190.5–199.3) | 206.5 ms (199.6–232.9) | 1.01× | 1.08× |
| `expressions` | 250.1 ms (243.1–252.5) | 275.2 ms (268.9–296.8) | 254.0 ms (252.8–269.1) | 1.10× | 1.02× |
| `pipeline` | 190.7 ms (187.6–193.3) | 194.2 ms (193.5–197.8) | 193.7 ms (192.3–197.4) | 1.02× | 1.02× |
| `words` | 205.9 ms (204.4–209.2) | 210.6 ms (209.4–214.8) | 213.1 ms (210.8–221.8) | 1.02× | 1.04× |
| `json` | 226.8 ms (219.4–230.1) | 230.5 ms (223.1–234.3) | 229.7 ms (224.4–238.7) | 1.02× | 1.01× |
| **median** | | | | **1.02×** | **1.02×** |

In this table a number over 1 is slower. A value of twice the size costs 2%.

Padding is a weak test in one way: cloning a number writes 16 bytes of the 32 and leaves the rest, so only moves pay for the full size. That is why the model was asked too.

The HTTP server, `wrk -t2 -c50 -d3s`:

| | 16 bytes | 24 bytes | 32 bytes |
|---|---|---|---|
| `/hello`, requests/s | 140,750 (140,187–141,145) | 141,796 (137,126–142,396) | 141,209 (140,662–142,624) |
| `/json`, requests/s | 138,053 (136,872–140,161) | 138,654 (135,924–139,698) | 139,954 (137,331–140,303) |
| `/hello`, peak memory | 69.7 MB (66.3–74.8) | 72.0 MB (67.2–78.1) | 70.7 MB (63.4–74.0) |
| `/json`, peak memory | 68.4 MB (64.9–72.0) | 74.9 MB (66.8–77.8) | 72.1 MB (68.0–73.2) |

The ranges overlap everywhere, so no difference was found.

## Memory

| Program | 16 bytes | 24 bytes | 32 bytes | 8 bytes, predicted fall |
|---|---|---|---|---|
| `empty` | 7.92 MB | 7.91 MB | 7.88 MB | |
| `keep_mixed`, two million numbers and `none` | 40.2 MB | 54.8 MB | 70.6 MB | 46% |
| `keep_records`, 300,000 records of five fields | 91.9 MB | 105.2 MB | 117.4 MB | 16% |
| `keep_tree`, 262,143 records of three fields | 48.2 MB | 56.2 MB | 60.2 MB | 20% |
| `keep_structs`, 300,000 structs of three fields | 62.6 MB | 71.1 MB | 78.6 MB | 16% |
| `parked`, 4,000 waiting tasks | 64.2 MB (59.1–64.9) | 70.3 MB (69.8–72.2) | 78.6 MB (77.8–79.4) | 11% |
| **median** | | | | **16%** |

The fall is what 24 bytes add, over the peak at 16 less the empty program. Only `parked` varied by more than 0.3 MB between runs.

The prediction is generous. The allocator gives blocks in steps of 16 bytes, so three fields take 48 bytes now, 80 with 24-byte values and 32 with 8-byte ones: the step up is 32 and the step down 16. Counted that way the records give 14%, the structs 13% and the tree 10%, and the median is 13% at most. The model has a real 8-byte word, and half a million records of three fields take 60.3 MB there against 68.4, 12% less.

It is not half because the values are not most of it. A record of three fields is a block of 64 bytes for its counts, its borrow flag, its shape and its vector, another of 48 for the values, 16 in the collector's list and 16 in whatever holds it. Only a list of mixed values comes close to half, and lists of numbers and of bools have been smaller than that since they lost their tags.

## The model

`model.rs` is about 1,200 lines: a stack, frames, counted references, a list in four forms, records with shapes and field caches, and weak pointers that are pruned as the collector does. The same loop is compiled once for each layout, with the 15 kinds of value that Khipu has. It has no budget, no globals, no error messages and no native calls, so more of its time goes to handling values than in Khipu, and what it finds is a ceiling.

| Program | enum | enum, 32 bytes | enum, no borrow flag | NaN-boxed | tagged |
|---|---|---|---|---|---|
| `mixed_list` | 209.7 ms (205.7–214.1) | 205.6 (201.0–208.5) | 206.1 (204.1–211.9) | 127.5 (124.2–128.9) | 156.2 (153.6–157.9) |
| `record_fields` | 45.5 ms (44.9–47.7) | 50.0 (49.0–54.8) | 45.1 (43.5–46.5) | 42.4 (41.6–45.4) | 49.2 (48.9–52.5) |
| `records_made` | 119.7 ms (116.1–121.5) | 116.8 (116.0–119.2) | 118.0 (112.6–122.6) | 111.0 (109.0–113.7) | 123.1 (120.1–125.5) |
| `calls` | 175.9 ms (163.3–197.0) | 177.8 (172.6–203.2) | 175.7 (173.9–188.8) | 148.1 (144.2–150.1) | 165.0 (159.8–166.2) |
| `tree` | 31.2 ms (30.0–32.0) | 31.4 (31.1–32.0) | 31.1 (29.9–32.0) | 25.6 (25.1–26.3) | 29.1 (28.7–29.8) |
| **median against the enum** | | 0.99× | 1.01× | **1.19×** | 1.07× |
| `arithmetic`, not counted | 202.2 ms (184.9–256.1) | 209.3 (202.2–259.5) | 202.7 (182.6–239.4) | 141.0 (136.3–157.9) | 207.7 (199.3–215.3) |

Here a number over 1 is faster. The tagged word keeps the kind above the 48 bits of the address and most numbers rotated into the word; the rest are allocated. It loses to the NaN-boxed one everywhere and to the enum on two of five.

## What the size is worth

This was added after the numbers above were known and decides nothing. `model.rs` was changed for it, so the enum and the NaN-boxed word ran again. `wide` is a tag and a word side by side, 16 bytes like the enum, with the hand-written copying and dropping of the NaN-boxed word.

| Program | enum | `wide`, 16 bytes | NaN-boxed, 8 bytes | `wide` against NaN-boxed |
|---|---|---|---|---|
| `mixed_list` | 209.9 ms (206.7–212.1) | 132.3 (126.6–135.9) | 135.7 (132.5–137.8) | 0.97× |
| `record_fields` | 45.3 ms (44.2–45.6) | 41.4 (40.5–42.2) | 42.8 (41.9–43.6) | 0.97× |
| `records_made` | 118.6 ms (115.2–124.3) | 114.8 (111.1–120.6) | 113.5 (109.6–118.3) | 1.01× |
| `calls` | 178.4 ms (169.1–185.1) | 153.0 (147.5–158.8) | 152.8 (148.7–167.4) | 1.00× |
| `tree` | 31.2 ms (30.3–31.4) | 28.5 (27.6–29.4) | 26.1 (25.5–26.6) | 1.09× |

So going from 16 to 8 bytes gives nothing on four of the five and 9% on the tree, which agrees with the padding. The rest of the 1.19× is the code that copies and drops a value.

If so, Khipu could have it without changing the layout, and that was tried in a throwaway build: `Value` stays the enum, a clone of a number, a bool or `none` is done in place, and the VM tests for those three before it drops anything. It is **slower**, 1.04× as the median of the eight programs, from 0.97× on `mixed_list` to 1.12× on `accounts`. What the model gains does not carry over to the real loop in this form, one more reason to read its 1.19× as a ceiling. Not kept.

## What NaN-boxing would have asked for

Nothing here stops it. It is what a later attempt should know.

- **Kinds.** Twelve kinds hold a pointer. Six tags above the 48 bits and the lowest bit of an address, which is always zero, are exactly twelve. A thirteenth needs another bit of the address.
- **Channel** is an `Arc`, so its count is atomic and copying has to look at the kind. **Native** is a `&'static` and has no count.
- **NaN.** The machine makes `7ff8…` on arm64 and `fff8…` on x86-64, and the tags start at `fff9`, so arithmetic needs no check. A NaN read from outside as raw bits would. Nothing in the source makes a number that way today.
- **-0.0**, infinities and the smallest numbers stay as they are when NaN-boxed. The tagged word has to allocate for -0.0. `model.rs` checks these for both when it starts.
- **Pointers.** The model checks that each address fits in 48 bits, and on this machine all did. Linux on x86-64 gives a program 47 unless it asks for more. This was not run on Linux.
- **Native code** does not mind: it reads the raw numbers of a `List::Numbers`, never a `Value`.
- **Patterns.** About 410 become calls, and `value.rs`, `vm.rs`, `task.rs`, `native.rs` and `stdlib.rs` hold two thirds of the uses outside tests. `cargo` would no longer say which kind a `match` forgot.

## What this does not show

- No 8-byte `Value` ran in Khipu. The answer rests on padding and on a model.
- One machine with large caches. A smaller one may care more about size.
- Programs written for this experiment, not programs people run.
- The memory a list of mixed values would save is real, 46%. No benchmark or example here keeps a large one.

## What would come next

Nothing under this item. Where memory matters, the block around the values is the larger part: a record keeps its values in a second block behind a vector of 24 bytes, although its number of fields never changes. Putting them in one block would save a record of three fields as much as halving its values, and an allocation as well. That is a hypothesis for an experiment of its own, not a result of this one.
