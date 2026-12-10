# Experiment 7 — flat typed structs in lists

## Context

Third pass on "Flat typed structs" in the Experimental section of ROADMAP.md:

> Flat typed structs: a struct instance is plain memory with field offsets known at compile time, one load per field, no shape check; lists of structs can be laid out column-wise

Experiments 1 and 1B made a struct that a kernel creates, reads and writes into flat locals, and let one cross a kernel call as its field values. `struct_access` runs native since then. What the sentence asks and the suite did not measure is a list of struct instances: the bytecode reads every field by name, and a loop over such a list never compiles, because no kernel kind takes a list of instances.

The suite gains a benchmark for it, `struct_list`: two thousand `Particle { x, y, vx, vy }` instances in a list, moved for N steps, each step reading all four fields of every particle and writing two or four of them, then the positions summed. The same algorithm and the same answer in all five languages. On the base binary, sustained, Khipu takes 148 ms, Python 123 ms, Node 26 ms, C and Rust 3 ms.

The question: can the interpreter's field read and write, and then a loop kernel over a list of structs, make `struct_list` faster without slowing any other benchmark beyond its spread or pushing empty-program start-up over 5 ms?

Judged as in Experiments 2 to 6: a slice is kept only if at least one benchmark is faster by more than its run-to-run spread, none is slower by more than its spread, and an empty program still starts in under 5 ms.

## Machine and command

| | |
|---|---|
| date | 2026-12-10 |
| branch | `claude/exp7-flat-structs-7272ee` from `main` (4e3f4dc) |
| cpu | Apple M5 |
| os | macOS-27.2.1-arm64-arm-64bit-Mach-O |
| python | Python 3.15.2 |
| node | v25.9.0 |
| c | Apple clang version 21.0.0 (clang-2100.3.34.2) |
| rust | rustc 1.100.0 (0ef1bc386 2026-11-09) |
| command | two binaries run interleaved, seven runs each at the suite's sustained sizes, median and range; `python3 scripts/bench.py --no-write` for the other languages |

The base binary is `main` at 4e3f4dc, built once and copied aside. Load averages were between 2.8 and 4 while measuring.

## What the reading found

- A struct instance is a `Rc<Instance>` holding its definition and a `RefCell<Vec<Value>>` of fields in declaration order. A field read by name (`GetField`, `GetLocalField`, `SetField`) goes through a cache kept per instruction: if the shape pointer is the cached one and the name at the cached offset equals the instruction's name, that offset is used; otherwise the shape is searched.
- The compiler does not see the checker's types. The checker types `[]` filled by `push` as a list of `any`, so the particles of `struct_list` are `any` to it, and an `any` value may be assigned to a variable of a struct type, so a struct-typed variable is not proof of what it holds at run time.
- The profile of `struct_list` on the base binary, interpreter thread, by function on top of the stack: the bytecode loop 43%, dropping values 17%, the field cache 11%, `memcmp` 9% (the cache comparing the name on every hit), cloning values 8%, `field_of` 7%, the lazy-field check 2%. A third of the time is finding a field.
- In a loop kernel a loop variable may be a list of numbers or bools, a list of number lists (read only, Experiment 3), a record or struct instance (copied in, read only), or a closure. A list of instances is none of these, so the loop stays on the bytecode.

## Hypothesis and slices

1. **(a) The interpreter's field path.** A field instruction's name never changes, so when the shape pointer matches the cached one the cached offset is right without comparing the name; and a local's field can be read without cloning the local. The `record[key]` path, whose name changes, keeps the comparison. A checker-typed opcode with no shape check at all would need types the compiler does not have and the checker does not guarantee; its ceiling is measured with a deliberately unsound build before deciding whether to build it.
2. **(b) A loop kernel over a list of struct instances.** A loop variable holding a list whose items are all instances of one struct with number and bool fields becomes a new kind, a list of structs. The boundary copies the fields into a flat table, row after row, so `ps[i].x` and `p.x` in `for p in ps` are a bounds check and one load at a known offset, and a write is one store. After the kernel, or when it fails having written, the table is written back into the instances. Refused when lowering: growing or shrinking the list, passing it or an item to a function, using an item other than by its fields, and a loop that holds the list together with another struct or list of structs (which could share an instance). Refused at the boundary: an item of another struct, a field that is not a number or bool, and an instance in the list twice.
3. **(c) Column-wise layout**, only if (b) is kept and the profile says the layout is the cost: the same table, field after field, measured against (b).

Anything a slice cannot lower keeps the loop on the bytecode, decided when lowering. The WebAssembly backend refuses a list of structs rather than emitting it.
