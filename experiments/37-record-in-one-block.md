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
