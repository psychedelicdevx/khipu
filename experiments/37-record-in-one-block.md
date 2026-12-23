# Experiment 37 — a record is one block of memory

## Context

Experiment 28 asked what values of 8 bytes would give, and the answer was too little. On the way it found where the memory of a record goes: not into its values but into the blocks around them. It ended with a hypothesis for an experiment of its own, and this is it.

A record is two blocks. The first holds the two counts of the `Rc`, the borrow flag, the shape and the vector of fields. The second is what that vector points to, 16 bytes a field. A struct instance is the same, with its `StructDef` in place of the shape and one more word for the fields a request makes late.

| | now | in one block, at best |
|---|---|---|
| counts | 16 | 16 |
| borrow flag | 8 | 8 |
| shape, or `StructDef` | 16, or 8 | 8 |
| vector | 24 | |
| late fields | 0, or 8 | 0 |
| first block | 64 | |
| fields | 16 for each, in a second block | 16 for each |
| three fields | 64 + 48 = 112 | 80 |
| five fields | 64 + 80 = 144 | 112 |

The vector is there so that the number of fields can change, and it never does. `set_field` in `src/vm.rs` refuses a name the record does not have, and a struct has the fields it was declared with. So a record needs no spare capacity and no move to a larger block. Two places change the length after the block is made: `unpack` in `src/task.rs` makes an empty record and fills it later, since the values of a task can form a cycle, and the collector empties a record to break one.

The difficulty is the pointer. `Rc<RefCell<Record>>` with the fields at its end is safe Rust, but a pointer to a type without a fixed size is two words, and a `Value` would be 24 bytes. It has to be one word, with the length read from the block, and that needs `unsafe`.

The table also says what to expect. A record gives back 32 bytes whatever its size, and experiment 28 measured 191 bytes for each struct of `keep_structs`, all told. That is a sixth, so the memory may well fall short.

## Verdict

**No. Both ceilings are under their lines, so nothing was built.**

| | Asked for | Ceiling |
|---|---|---|
| peak memory, median of three | at least 25% less | **18% less** (11%, 18% and 20%) |
| `tree` | at least 1.15× faster | **1.09×** |
| `points` | at least 1.15× faster | 1.37×, but 1.24× of it needs no new layout |

In the model one block is faster than two at everything, by 9 to 13 ns over the life of an object, and it saves 32 bytes for each. It is not enough to pay for a counted pointer written by hand under every record and struct.

Most of what `points` gains comes from something else, found on the way: building a struct instance makes two vectors where one would do.

## Hypothesis and thresholds, written before anything was measured

With the fields in the same allocation as the header, programs with many records and struct instances take less memory and less time.

**Memory.** `keep_records`, `keep_tree` and `keep_structs` of experiment 28. Peak memory, less that of an empty program, falls by at least **25%** as the median of the three.

**Time.** `tree` of experiment 28, which makes about a million records and walks each twice, and `points`, which makes a million struct instances and drops each. **Both** are at least **1.15× faster**.

**Nothing may get worse.** No benchmark of the suite and none of the eight timed programs of experiment 28 is slower beyond its spread, and none takes more memory beyond its spread. One danger is known in advance: the collector's list holds a weak pointer to every record, and a weak pointer keeps the block of a dead one. Today that is the first block only, and the fields are given back at once.

All three must hold to keep the change.

**The ceiling comes first.**

- *Bytes.* A build of Khipu with an allocator that counts writes down which blocks are live at the peak, with the sizes the system really gives. From that, what the best layout of the table above saves in each of the three programs is counted, against the peak measured from outside. If the median is under 25%, the ceiling is under the threshold.
- *Time, by a model.* `model.rs` makes, reads, writes and drops objects of three and of five fields in both layouts, with the collector's weak list. The nanoseconds saved for each object, times the objects a program makes, over the time it takes, is the most that program can gain.
- *Time and bytes, in Khipu itself.* Experiment 28 had a gain in its model that did not carry over. So a throwaway build keeps the fields inside the first block when there are exactly three of them, or exactly five in a second build. That is safe Rust and correct for every program, and it is no layout to keep, since every other record pays for the room.

If either the bytes or the time is under its line, nothing is built, and the design is written down.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at 904897e |
| cpu | Apple M5, 10 cores, 16 GB |
| os | macOS 27.2 |

```
E=experiments/28-eight-byte-values
O=experiments/37-record-in-one-block
python3 $O/builds.py <copy of the repository> count|direct|room3|room5
count $E/keep_records.kp
python3 $E/measure.py memory 5 base,direct,room3,room5 benchmarks/startup/empty.kp $E/keep_records.kp $E/keep_tree.kp $E/keep_structs.kp
python3 $E/measure.py time 15 base,direct,room3,room5 $E/tree.kp $O/points.kp
python3 $E/measure.py time 9 base,direct,room3,room5 $E/mixed_list.kp ... $E/json.kp
rustc --edition 2024 -C opt-level=3 -C panic=abort -C codegen-units=1 -o model $O/model.rs
```

`base` is a release build of `main`. The others are throwaway builds that `builds.py` makes from it:

- `count` has the counting allocator.
- `room3` and `room5` keep exactly three, or exactly five, fields inside the first block. The shape is one word and the word for late fields is gone, so the block is 80 or 112 bytes, the best layout of the table above.
- `direct` keeps the two blocks and builds a struct instance without the spare vector. It was added before the first run, when reading the code showed that an instance costs three allocations and not two. The count agrees: three million for the million of `points`. `room3` and `room5` have it too.

The ways run in turn, each round starting with another one, after one round that is not counted. Tables give the median and the range, and every way printed the same answer.

## Bytes

The blocks live at the peak, as the allocator sizes them, in millions of bytes:

| Program | first blocks | field blocks | blocks over 64 KB | all | 32 bytes less for each |
|---|---|---|---|---|---|
| `keep_records` | 294,393 of 64 | 294,373 of 80 | 47.0 MB | 89.5 MB | 9.4 MB, 11% |
| `keep_tree` | 262,155 of 64 | 262,150 of 48 | 12.6 MB | 42.0 MB | 8.4 MB, 20% |
| `keep_structs` | 262,170 of 64 | 262,157 of 48 | 21.0 MB | 50.5 MB | 8.4 MB, 17% |

The system gives blocks in steps of 16 bytes here, so nothing is lost or won by rounding. Peak memory from outside, where an MB is 2<sup>20</sup> bytes, agrees with the count:

| Program | base | `direct` | fields inside | less, without the empty program |
|---|---|---|---|---|
| `empty` | 3.36 MB (3.36–3.38) | 3.44 (3.42–3.44) | 3.48 (3.47–3.48), 3.58 (3.56–3.58) | |
| `keep_records`, `room5` | 86.39 MB (86.38–86.42) | 86.44 (86.41–86.45) | 77.39 (77.39–77.42) | 11% |
| `keep_tree`, `room3` | 43.58 MB (43.56–43.64) | 43.64 (43.62–43.69) | 35.75 (35.73–35.77) | 20% |
| `keep_structs`, `room3` | 55.53 MB (55.52–55.56) | 55.58 (55.52–55.61) | 46.45 (46.44–46.47) | 18% |
| **median** | | | | **18%** |

With the wrong room the same programs grow: `keep_tree` takes 1.28× the memory in `room5`. A fixed room inside every record, which safe Rust would allow, is therefore no way out.

The danger named in advance is real and small. In `points`, where every instance dies at once and up to 4,096 dead ones wait for the collector's list to be pruned, the peak goes from 4.27 MB (4.23–4.31) to 4.42 (4.42–4.45), of which 0.12 is the larger empty program. `tree` goes from 7.58 MB (7.58–7.61) to 7.38 (7.36–7.39).

## Time

The model, medians of eleven rounds, in nanoseconds for each object or each field:

| | two blocks, three fields | one block | | two blocks, five fields | one block | |
|---|---|---|---|---|---|---|
| made and dropped at once | 28.80 (28.41–29.75) | 15.75 (15.19–15.83) | 1.83× | 30.19 (29.85–30.70) | 17.63 (17.37–17.85) | 1.71× |
| made and kept | 16.13 (16.03–19.57) | 10.53 (10.47–12.50) | 1.53× | 16.46 (15.95–17.53) | 11.83 (11.61–12.45) | 1.39× |
| a field read | 1.30 (1.23–1.33) | 1.00 (0.99–1.01) | 1.30× | 1.51 (1.47–1.52) | 1.21 (1.17–1.24) | 1.25× |
| a field written | 1.42 (1.39–1.43) | 1.04 (1.03–1.04) | 1.36× | 1.67 (1.63–1.70) | 1.23 (1.22–1.28) | 1.36× |
| kept ones dropped | 11.82 (11.60–12.27) | 7.13 (6.75–7.46) | 1.66× | 12.98 (12.65–13.71) | 8.49 (8.42–8.67) | 1.53× |

The ratios look large and the nanoseconds are few. `tree` makes 982,980 records and reads six fields of each, so the model promises it 12 ms of 240, which is 1.05×. `points` makes a million and is promised 14 ms of 143, 1.11×.

In Khipu itself:

| Program | base | `direct` | `room3` | `room5` |
|---|---|---|---|---|
| `tree` | 239.9 ms (235.0–256.8) | 239.2 (236.7–255.1) | 220.4 (215.8–238.9), **1.09×** | 248.6 (239.8–267.5), 0.96× |
| `points` | 142.7 ms (138.4–147.3) | 115.1 (109.4–127.3), **1.24×** | 104.0 (102.4–108.8), **1.37×** | 119.6 (115.6–125.8), 1.19× |

A number over 1 is faster. Between `direct` and `room3`, which differ only in where the fields are, `points` gains 1.11×, as the model said. So the layout is worth about a tenth on programs that do little but make objects, and neither reaches 1.15× by it.

The other programs of experiment 28, which read and write more than they make:

| Program | base | `direct` | `room3` | `room5` |
|---|---|---|---|---|
| `mixed_list` | 194.0 ms (191.1–261.4) | 194.0 (190.9–194.7) | 194.4 (192.9–198.1) | 192.1 (191.1–195.0) |
| `inventory` | 216.4 ms (213.0–223.9) | 218.9 (217.2–224.1) | 220.8 (218.2–223.0) | 222.0 (219.4–243.2) |
| `accounts` | 184.3 ms (179.1–191.0) | 185.5 (181.6–188.7) | 185.4 (182.7–190.8) | 183.2 (181.5–198.2) |
| `expressions` | 241.9 ms (236.6–252.2) | 262.7 (250.5–266.8) | 254.2 (249.3–256.7) | 241.5 (238.2–245.2) |
| `pipeline` | 186.5 ms (183.1–191.1) | 187.0 (185.2–197.0) | 179.5 (178.1–181.6) | 194.1 (190.9–195.6) |
| `words` | 195.0 ms (191.7–196.5) | 195.6 (192.2–199.1) | 193.3 (190.0–195.0) | 190.5 (188.5–193.3) |
| `json` | 222.5 ms (214.1–227.3) | 222.1 (214.6–232.9) | 219.7 (215.4–225.0) | 222.4 (218.6–228.2) |

`inventory` reads fields of five thousand records a thousand times over and has five fields in each, so `room5` is its case, and it gains nothing. `expressions` is slower in `direct` by 9% although it has no struct and no record in it. The likely cause is where the compiler puts the code of the interpreter's loop, but that was not looked into.

## The design, for a later attempt

- **A record does not grow.** Neither spare capacity nor a move to a second block is needed. The vector is there for `unpack` and for the collector. `unpack` knows the names before it makes the record, so it could make it with every field `none` and store into it. The collector could set each field to `none` in place of emptying the vector.
- **The pointer.** The block is `Rc<Body>`, where `Body` ends in `[Value]`, and the `Value` holds only its address. The length is that of the shape, or of the fields of the `StructDef`, and is read from the block before the full pointer is put together again. That is a small module of `unsafe` over `Rc::into_raw` and `Rc::from_raw`, with the counting and the weak pointers left to the standard library.
- **The shape** is a pointer of two words today, `Rc<[Rc<str>]>`. It has to become one word, or 8 of the 32 bytes are lost and rounding takes 8 more.
- **Late fields**, which only a request has, need another place than a word in every instance. The throwaway builds keep them as another form of the fields.
- **Enum values** have the same two blocks and no borrow flag, and never change. They would be the simplest to do first. Not measured.
- **A smaller header.** Counts of 32 bits, with the borrow flag in spare bits, and one pointer make a header of 16 bytes and save 48 for each object. On paper that is 17%, 30% and 26%, a median just over the line. This was worked out after the numbers were known and decides nothing: it gives up `Rc` for counts written by hand, and `tree` would still have to find another 12 ms.

## What this does not show

- No layout with one block for any number of fields ran in Khipu.
- One machine and one allocator. One with a header on each block, as in glibc, gives back more for each block saved.
- The three memory programs keep nothing but records. A real one keeps text too and would gain less.
- The benchmark suite was not run, since nothing was built.

## What would come next

- **One vector for a struct instance.** `Code::MakeStruct` in `src/vm.rs` takes the values off the stack into one vector and copies them, in the order of the declaration, into another. When the literal names every field in that order, the first can be kept: about ten lines and no `unsafe`, 1.24× on `points`. It is `direct` in `builds.py`. It is not merged here, because it is not what this experiment asked and because `expressions` has to be explained first.
- **The collector's own tables.** At the peak of `keep_records` 47 MB of 89 are in large blocks, and the program's list is 8 of them. The rest fits the sizes of what `collect` holds while it runs: the live objects, a hash table from address to index, the counts, the pending ones and the new list of weak pointers. That is about four times what one block would save. It was read off the sizes and not measured on its own.
