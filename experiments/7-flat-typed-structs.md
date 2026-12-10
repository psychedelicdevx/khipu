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
| branch | `exp7-flat-structs` from `main` (4e3f4dc) |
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

## Scope

The kernel takes a list of structs only as a loop variable, and only in this shape:

- Every item is an instance of one struct the program declares with number and bool fields only (one definition when the loop compiles; on each later entry the boundary compares the name and field names, as it does for a single struct argument), and every field holds a number or bool of its declared kind when the loop is entered.
- Inside the loop an item is used only through its fields: `p.x` and `p.x = ...` for `p` in `for p in ps`, and `ps[i].x` and `ps[i].x = ...` with a number index. `len(ps)` reads the length.
- The list is not grown, shrunk, assigned, indexed for a whole item, or passed to a function, an item is not copied, passed, compared or reassigned, and the loop holds no second list of structs.

Everything else keeps the loop on the bytecode, decided when the loop lowers, so nothing is compiled that would have to stop halfway. What the boundary checks on each entry (one struct, number and bool field values, no instance twice) sends that entry to the bytecode when it fails. Function kernels do not take a list of structs as a parameter: `list<P>` is still a type the kernel refuses. The WebAssembly backend refuses any kernel with a list local, so it refuses these too, and `cargo build --target wasm32-unknown-unknown` builds.

## Slices

### 1. The interpreter's field path (5dd7894)

`FieldCache` gains `constant`, used by every instruction whose field name is part of the instruction (`GetField`, `GetLocalField`, `GetGlobalField`, `SetField` and the method call): when the shape is the cached one, the cached offset is returned with no name comparison, since a shape is immutable and the cache holds it alive. `record[key]`, whose name changes from one run of the instruction to the next, keeps `position`, which still compares. `GetLocalField` reads the field from the local where it lies instead of cloning the local onto the side and dropping it after.

Measured with the native tier switched off in both binaries (a build-time edit to `native::entry` and `native::loop_entry`, not committed), so the interpreter's path is what is timed, interleaved, seven runs each at sustained sizes:

```
records        base   154.4 ms  head   146.6 ms    1.1x   base 151-162  head 144-157
struct_list    base   144.6 ms  head   101.8 ms    1.4x   base 142-150  head 101-102
record_access  base   224.2 ms  head   188.8 ms    1.2x   base 217-230  head 184-193
struct_access  base   253.7 ms  head   170.9 ms    1.5x   base 249-264  head 167-177
```

With the native tier on, against the base binary on the whole suite:

```
fib            base    20.7 ms  head    20.8 ms    1.0x   base 20-26  head 20-22
fib_iterative  base    17.6 ms  head    17.2 ms    1.0x   base 17-18  head 17-18
loop           base    23.9 ms  head    23.6 ms    1.0x   base 24-24  head 23-25
nested_loops   base     9.3 ms  head     9.4 ms    1.0x   base 9-11  head 9-11
sieve          base    18.1 ms  head    18.6 ms    1.0x   base 18-20  head 18-20
matrix         base     9.0 ms  head     9.1 ms    1.0x   base 9-9  head 9-9
mandelbrot     base     6.4 ms  head     6.4 ms    1.0x   base 6-7  head 6-7
lists          base    14.2 ms  head    14.3 ms    1.0x   base 14-15  head 14-15
list_index     base    14.2 ms  head    14.2 ms    1.0x   base 14-15  head 9-15
records        base     7.9 ms  head     8.4 ms    0.9x   base 7-9  head 7-9
struct_list    base   145.5 ms  head   105.7 ms    1.4x   base 142-148  head 103-108
strings        base    26.9 ms  head    26.8 ms    1.0x   base 26-27  head 26-27
calls          base    18.3 ms  head    18.4 ms    1.0x   base 18-19  head 18-19
closures       base    20.1 ms  head    20.1 ms    1.0x   base 20-20  head 11-20
locals         base    11.2 ms  head    11.4 ms    1.0x   base 11-11  head 11-12
globals        base     9.3 ms  head     9.9 ms    0.9x   base 9-10  head 9-13
record_access  base    11.0 ms  head    11.0 ms    1.0x   base 11-12  head 11-11
struct_access  base    10.5 ms  head    10.6 ms    1.0x   base 10-11  head 10-11
parallel       base    48.6 ms  head    48.2 ms    1.0x   base 48-50  head 48-50
empty          base     4.3 ms  head     4.2 ms    1.0x   base 4-5  head 4-7
```

`struct_list` faster beyond both ranges; `records` and `globals` read 0.9× with ranges that contain each other. Kept.

**1b. An opcode with the field's offset and no shape check: measured, not built.** The compiler has no checker types to pick the offset from, and the checker does not prove one: `struct_list`'s particles are `any` to it, and an `any` value may be assigned to a variable of a struct type. Its ceiling was measured before deciding: a build whose `constant` returns the cached offset without even comparing the shape pointer, which is wrong for a site that sees two shapes and was only run on the two benchmarks, native tier off, against slice 1:

```
struct_list    base   101.3 ms  head    98.3 ms    1.0x   base 99-103  head 98-99
struct_access  base   173.1 ms  head   167.0 ms    1.0x   base 166-177  head 164-170
```

At most 3%, with ranges that touch. The pointer comparison that is left costs that little, and removing it would need a sound proof of the receiver's struct the checker does not give. Not built. The test of slice 1 fails on that build (108360 for 138390).

### 2. A loop kernel over a list of structs (9bb3f34)

`Elem` gains `Struct(layout)`, so a loop variable can be a list of structs. It is three locals like any list: a handle that is zero, since nothing may grow it, a data pointer and a length.

**The representation, decided before the code.** The boundary checks that every item is an instance of the struct the loop compiled for, whose declared fields are all numbers or bools, that each field holds a value of its kind, and that no instance is in the list twice (pointers sorted and compared). It then copies the fields into a table of `f64`, one row of fields per instance, a bool as 0 or 1, and passes its address and the item count. `p.x` in `for p in ps` is one load at `data + (counter × width + offset) × 8`, with no bounds check since the counter runs below the length the kernel cannot change; `ps[i].x` checks `i` like any list index first. A write is one store and sets the context's write flag. After the kernel returns, or when it fails having written, the boundary writes every row back into its instance; when it fails before writing, nothing was changed and the loop is rerun on the bytecode, which raises the same error. The list is not held borrowed while the kernel runs, and that is sound only because nothing a kernel can reach, neither the globals, the captures nor the built-ins its loop body calls, can touch an instance except through the one table. An `f64` table and not the instances' own `Vec<Value>`, because a field read through `Value` would need its tag and the layout of a Rust enum, and a copy in and out is linear in the list once per entry: `struct_list` enters its loop once.

**Why the instance must not be there twice, and the second list refused.** Two rows for one instance would each take half the writes and the write-back would keep the last; the test's `shared` case gives 573 where the interpreter gives 493 with the check taken out. A second list of structs, or the same instance reached through a struct loop variable, would be the same hazard across two tables, so a loop with two lists of structs is refused when it lowers; a struct loop variable can only hold a record, which is never an instance.

Measured against the base binary on the whole suite, interleaved, seven runs each:

```
fib            base    20.7 ms  head    20.3 ms    1.0x   base 20-25  head 20-22
fib_iterative  base    17.2 ms  head    17.4 ms    1.0x   base 17-18  head 17-18
loop           base    24.4 ms  head    24.1 ms    1.0x   base 23-25  head 24-25
nested_loops   base     9.4 ms  head    11.0 ms    0.9x   base 9-11  head 9-11
sieve          base    18.4 ms  head    18.1 ms    1.0x   base 18-19  head 18-19
matrix         base     8.9 ms  head     9.0 ms    1.0x   base 9-9  head 9-9
mandelbrot     base     6.6 ms  head     6.4 ms    1.0x   base 6-7  head 6-7
lists          base    14.7 ms  head    14.5 ms    1.0x   base 14-15  head 14-15
list_index     base    14.3 ms  head    14.1 ms    1.0x   base 9-15  head 8-15
records        base     7.2 ms  head     7.5 ms    1.0x   base 7-8  head 7-8
struct_list    base   146.6 ms  head     6.7 ms   21.8x   base 145-155  head 7-8
strings        base    26.9 ms  head    27.1 ms    1.0x   base 26-27  head 26-28
calls          base    18.8 ms  head    18.7 ms    1.0x   base 19-19  head 19-19
closures       base    20.4 ms  head    20.4 ms    1.0x   base 20-21  head 20-21
locals         base    11.2 ms  head    11.4 ms    1.0x   base 11-12  head 11-12
globals        base     9.5 ms  head     9.9 ms    1.0x   base 9-13  head 9-13
record_access  base    11.4 ms  head    11.5 ms    1.0x   base 11-13  head 11-13
struct_access  base    10.6 ms  head    10.6 ms    1.0x   base 11-11  head 10-11
parallel       base    48.7 ms  head    48.3 ms    1.0x   base 48-50  head 48-50
empty          base     4.2 ms  head     4.2 ms    1.0x   base 4-4  head 4-4
```

`nested_loops` read 11.0 against 9.4 ms inside the same 9 to 11 ms range on both; eleven runs of it alone gave 9.6 against 9.6 ms (ranges 9–12 and 9–11). Against slice 1, `struct_list` 104.9 → 6.7 ms (ranges 103–107 and 6–7). Kept.

### 3. Column-wise: measured, not kept

The profile of slice 2 at a thousand times the sustained size (`N = 500000`, a billion particle updates, 1.15 s against C's 0.69 s, wall clock) has every sample of the interpreter thread in the kernel's own code; the copy in and out, the checks and the interpreter do not show. Each step reads all four fields of a particle, which sit in one 32-byte row, so a column-wise table splits one stream into four and has nothing to win. By the plan it was not to be built. It was measured anyway, since it is a different address and a transpose at the boundary: `struct_list` 6.4 → 6.6 ms against slice 2 (ranges 6–7 and 6–7), and 1.15 → 1.18 s at the larger size. Not kept.

## Tests

- `interpreter::tests::a_field_site_keeps_each_shape_and_a_named_index_keeps_each_key`: one field read and write site alternating between two structs that hold the field at different offsets, a `record[key]` site whose key changes on one record, and the error for a struct without the field after the site has cached another.
- `native::tests::native_loops_read_and_write_lists_of_structs_like_the_interpreter`: the benchmark's walk with a bool field toggled, and an indexed loop that writes a field and reads it back and reads a neighbour's, each compiled and equal to the same loop kept on the bytecode by a string copy in every loop, checked not to compile. A loop that grows the list with `push`, one that shrinks it with `pop`, and one that passes an item to a function stay on the bytecode with the interpreter's answer. A list holding instances of two different structs with the same fields, and a list holding one instance twice, give the interpreter's answer. Taking out the write-back or the duplicate check makes it fail.
- `native::tests::a_list_of_structs_out_of_range_fails_like_the_interpreter`: a loop that writes a field and then indexes past the end raises `index 7 is out of range, the length is 7` at the line of the index, with the field written once a round as on the bytecode; a loop that indexes out of range before writing is rerun on the bytecode and raises the same error.
- `jit::tests::lists_of_structs_lower_by_field_and_refuse_the_rest`: reads and writes by field through `for p in ps` and `ps[i]` lower and compile; `push`, assigning an item or the list, copying an item, passing the list or an item to a function, an unknown field, a field written with the wrong kind, `ps.pop()` and two lists of structs are refused.
- `tests/wasm_kernels.rs` `a_loop_over_a_list_of_structs_is_refused_rather_than_emitted`, and `tests/native_memory.rs`, which now enters a loop over a list of structs 550,000 times and checks resident memory stays within 8 MB.

The existing suite is green and `cargo build --target wasm32-unknown-unknown` builds.

## Measured

The base binary (4e3f4dc) and the branch binary (9bb3f34) interleaved, seven runs each at sustained sizes, median and range, as under slice 2 above: `struct_list` 146.6 → 6.7 ms (21.8×), nothing else outside its range, empty-program start-up 4.2 ms on both (ranges 4–4). Start-up does not change because nothing new runs before a loop compiles.

## Before

`python3 scripts/bench.py --no-write` in a clean checkout of 4e3f4dc with the `struct_list` files and `suite.json` copied in, since the script builds the binary it runs. Full output:

```
fib             cold      Khipu 6.2 ms  Python 22 ms  Node 21 ms  C 2.3 ms  Rust 2.4 ms
fib             sustained Khipu 21 ms  Python 130 ms  Node 31 ms  C 5.3 ms  Rust 5.5 ms
fib_iterative   cold      Khipu 6.2 ms  Python 52 ms  Node 22 ms  C 2.7 ms  Rust 3.0 ms
fib_iterative   sustained Khipu 18 ms  Python 409 ms  Node 40 ms  C 9.0 ms  Rust 10 ms
loop            cold      Khipu 6.8 ms  Python 218 ms  Node 32 ms  C 2.0 ms  Rust 2.2 ms
loop            sustained Khipu 25 ms  Python 2198 ms  Node 138 ms  C 2.1 ms  Rust 2.8 ms
nested_loops    cold      Khipu 5.0 ms  Python 16 ms  Node 21 ms  C 1.9 ms  Rust 2.2 ms
nested_loops    sustained Khipu 9.8 ms  Python 223 ms  Node 24 ms  C 4.0 ms  Rust 4.0 ms
sieve           cold      Khipu 5.6 ms  Python 25 ms  Node 23 ms  C 2.0 ms  Rust 2.2 ms
sieve           sustained Khipu 19 ms  Python 457 ms  Node 46 ms  C 4.7 ms  Rust 4.9 ms
matrix          cold      Khipu 5.3 ms  Python 17 ms  Node 21 ms  C 1.9 ms  Rust 2.2 ms
matrix          sustained Khipu 9.4 ms  Python 241 ms  Node 25 ms  C 2.8 ms  Rust 4.3 ms
mandelbrot      cold      Khipu 5.0 ms  Python 24 ms  Node 21 ms  C 2.1 ms  Rust 2.3 ms
mandelbrot      sustained Khipu 7.0 ms  Python 221 ms  Node 23 ms  C 3.5 ms  Rust 3.7 ms
lists           cold      Khipu 5.9 ms  Python 37 ms  Node 25 ms  C 2.4 ms  Rust 2.8 ms
lists           sustained Khipu 15 ms  Python 271 ms  Node 67 ms  C 4.5 ms  Rust 5.4 ms
list_index      cold      Khipu 5.9 ms  Python 18 ms  Node 21 ms  C 2.0 ms  Rust 2.2 ms
list_index      sustained Khipu 15 ms  Python 75 ms  Node 23 ms  C 2.7 ms  Rust 2.7 ms
records         cold      Khipu 5.2 ms  Python 42 ms  Node 22 ms  C 1.9 ms  Rust 2.2 ms
records         sustained Khipu 8.5 ms  Python 314 ms  Node 25 ms  C 2.2 ms  Rust 2.2 ms
struct_list     cold      Khipu 19 ms  Python 23 ms  Node 22 ms  C 2.0 ms  Rust 2.3 ms
struct_list     sustained Khipu 145 ms  Python 112 ms  Node 23 ms  C 2.6 ms  Rust 2.5 ms
strings         cold      Khipu 6.9 ms  Python 38 ms  Node 23 ms  C 9.7 ms  Rust 10 ms
strings         sustained Khipu 27 ms  Python 271 ms  Node 37 ms  C 84 ms  Rust 106 ms
calls           cold      Khipu 6.3 ms  Python 29 ms  Node 21 ms  C 2.0 ms  Rust 2.1 ms
calls           sustained Khipu 19 ms  Python 185 ms  Node 31 ms  C 2.2 ms  Rust 2.2 ms
closures        cold      Khipu 6.4 ms  Python 33 ms  Node 21 ms  C 2.2 ms  Rust 2.4 ms
closures        sustained Khipu 21 ms  Python 225 ms  Node 24 ms  C 4.3 ms  Rust 3.8 ms
locals          cold      Khipu 5.3 ms  Python 36 ms  Node 24 ms  C 2.0 ms  Rust 2.1 ms
locals          sustained Khipu 12 ms  Python 258 ms  Node 60 ms  C 1.9 ms  Rust 2.2 ms
globals         cold      Khipu 6.2 ms  Python 73 ms  Node 21 ms  C 2.5 ms  Rust 3.8 ms
globals         sustained Khipu 10 ms  Python 321 ms  Node 25 ms  C 4.5 ms  Rust 10 ms
record_access   cold      Khipu 5.4 ms  Python 91 ms  Node 21 ms  C 2.2 ms  Rust 3.0 ms
record_access   sustained Khipu 12 ms  Python 814 ms  Node 24 ms  C 4.7 ms  Rust 10 ms
struct_access   cold      Khipu 5.3 ms  Python 29 ms  Node 21 ms  C 2.2 ms  Rust 3.0 ms
struct_access   sustained Khipu 11 ms  Python 183 ms  Node 23 ms  C 4.5 ms  Rust 10 ms
parallel        cold      Khipu 11 ms  Python 103 ms  Node 40 ms  C 2.8 ms  Rust 3.0 ms
parallel        sustained Khipu 50 ms  Python 312 ms  Node 61 ms  C 20 ms  Rust 19 ms
empty           cold      Khipu 4.5 ms  Python 12 ms  Node 20 ms  C 2.0 ms  Rust 2.3 ms
```

## After

`python3 scripts/bench.py --no-write` on the branch at 9bb3f34, a few minutes earlier under the same load. Full output:

```
fib             cold      Khipu 6.2 ms  Python 22 ms  Node 21 ms  C 2.2 ms  Rust 2.4 ms
fib             sustained Khipu 21 ms  Python 130 ms  Node 31 ms  C 5.3 ms  Rust 5.5 ms
fib_iterative   cold      Khipu 6.3 ms  Python 52 ms  Node 22 ms  C 2.7 ms  Rust 3.0 ms
fib_iterative   sustained Khipu 18 ms  Python 408 ms  Node 40 ms  C 8.6 ms  Rust 10 ms
loop            cold      Khipu 6.9 ms  Python 212 ms  Node 31 ms  C 2.0 ms  Rust 2.2 ms
loop            sustained Khipu 25 ms  Python 1994 ms  Node 139 ms  C 2.1 ms  Rust 2.5 ms
nested_loops    cold      Khipu 5.1 ms  Python 16 ms  Node 21 ms  C 2.0 ms  Rust 2.2 ms
nested_loops    sustained Khipu 9.6 ms  Python 220 ms  Node 25 ms  C 4.0 ms  Rust 3.9 ms
sieve           cold      Khipu 5.6 ms  Python 25 ms  Node 23 ms  C 2.1 ms  Rust 2.2 ms
sieve           sustained Khipu 19 ms  Python 438 ms  Node 48 ms  C 4.4 ms  Rust 4.8 ms
matrix          cold      Khipu 5.3 ms  Python 17 ms  Node 21 ms  C 1.9 ms  Rust 2.1 ms
matrix          sustained Khipu 9.7 ms  Python 234 ms  Node 26 ms  C 2.8 ms  Rust 4.3 ms
mandelbrot      cold      Khipu 5.0 ms  Python 24 ms  Node 21 ms  C 2.0 ms  Rust 2.2 ms
mandelbrot      sustained Khipu 7.0 ms  Python 219 ms  Node 23 ms  C 3.5 ms  Rust 3.5 ms
lists           cold      Khipu 6.0 ms  Python 38 ms  Node 25 ms  C 2.4 ms  Rust 2.9 ms
lists           sustained Khipu 15 ms  Python 264 ms  Node 66 ms  C 4.6 ms  Rust 5.4 ms
list_index      cold      Khipu 5.8 ms  Python 18 ms  Node 20 ms  C 2.0 ms  Rust 2.1 ms
list_index      sustained Khipu 14 ms  Python 74 ms  Node 23 ms  C 2.6 ms  Rust 2.7 ms
records         cold      Khipu 5.3 ms  Python 42 ms  Node 22 ms  C 2.0 ms  Rust 2.2 ms
records         sustained Khipu 8.6 ms  Python 322 ms  Node 24 ms  C 2.3 ms  Rust 2.1 ms
struct_list     cold      Khipu 5.6 ms  Python 23 ms  Node 22 ms  C 2.0 ms  Rust 2.2 ms
struct_list     sustained Khipu 6.9 ms  Python 113 ms  Node 24 ms  C 2.5 ms  Rust 2.6 ms
strings         cold      Khipu 7.0 ms  Python 38 ms  Node 23 ms  C 9.7 ms  Rust 10 ms
strings         sustained Khipu 27 ms  Python 276 ms  Node 38 ms  C 80 ms  Rust 106 ms
calls           cold      Khipu 6.3 ms  Python 29 ms  Node 21 ms  C 2.0 ms  Rust 2.1 ms
calls           sustained Khipu 19 ms  Python 186 ms  Node 32 ms  C 2.0 ms  Rust 2.1 ms
closures        cold      Khipu 6.3 ms  Python 33 ms  Node 21 ms  C 2.2 ms  Rust 2.3 ms
closures        sustained Khipu 21 ms  Python 227 ms  Node 25 ms  C 4.3 ms  Rust 3.9 ms
locals          cold      Khipu 5.4 ms  Python 36 ms  Node 24 ms  C 2.1 ms  Rust 2.1 ms
locals          sustained Khipu 12 ms  Python 261 ms  Node 60 ms  C 1.8 ms  Rust 2.2 ms
globals         cold      Khipu 6.1 ms  Python 73 ms  Node 21 ms  C 2.5 ms  Rust 3.8 ms
globals         sustained Khipu 10 ms  Python 321 ms  Node 24 ms  C 4.4 ms  Rust 10 ms
record_access   cold      Khipu 5.5 ms  Python 91 ms  Node 21 ms  C 2.1 ms  Rust 3.1 ms
record_access   sustained Khipu 12 ms  Python 827 ms  Node 25 ms  C 4.8 ms  Rust 10 ms
struct_access   cold      Khipu 5.3 ms  Python 29 ms  Node 21 ms  C 2.2 ms  Rust 3.0 ms
struct_access   sustained Khipu 11 ms  Python 184 ms  Node 24 ms  C 4.3 ms  Rust 10 ms
parallel        cold      Khipu 11 ms  Python 104 ms  Node 40 ms  C 2.8 ms  Rust 3.0 ms
parallel        sustained Khipu 50 ms  Python 316 ms  Node 61 ms  C 19 ms  Rust 19 ms
empty           cold      Khipu 4.4 ms  Python 12 ms  Node 20 ms  C 1.9 ms  Rust 2.2 ms
```

`struct_list` 145 → 6.9 ms, 21×, against Python's 112 to 113 ms and Node's 23 to 24 ms, so Khipu goes from 6× slower than Node on it to 3.5× faster. C and Rust take 2.5 ms, most of it process start-up. Every other row is within a millisecond or two of Before, which is the run-to-run drift of this script. Against Node, sustained: faster on 19 of 19, where Before was 18 of 19 with `struct_list` behind Python as well.

## What was kept

Slices 1 and 2. A field instruction trusts its cached offset on a shape-pointer match and reads a local's field in place (interpreted `struct_access` 253.7 → 170.9 ms, `struct_list` 144.6 → 101.8 ms, native tier off). A loop over a list of instances of one flat struct compiles to a kernel that reads and writes their fields in a flat table, one load or store per field at an offset fixed when the loop compiles, copied in on entry and written back after (`struct_list` 146.6 → 6.7 ms with the native tier on). No new `unsafe`; the count in CONTRIBUTING.md stays at 26.

## What was rejected, and why

- A field opcode with the offset and no shape check (slice 1b): at most 3% over slice 1, measured with an unsound build, and it needs a proof of the receiver's struct the checker does not give. Not built.
- A column-wise table (slice 3): 6.4 → 6.6 ms at sustained size and 1.15 → 1.18 s at a thousand times it, since every step reads all four fields of a particle and a row keeps them in one 32-byte line. Not kept.

## What is left

- Outside a kernel, a struct instance is still a `Vec<Value>` behind a `RefCell`, reached through a shape-pointer check. Plain memory with no check everywhere needs sound struct types from the checker in the compiler, and 8-byte values, the next roadmap item, to be worth it.
- A list of structs as a function parameter (`list<P>` is still refused by the kernel), a list of structs grown, shrunk or made inside a kernel, an item copied into a local, passed to a function or compared, a struct with a field that is not a number or bool, and two lists of structs in one loop all keep the loop on the bytecode.
- The copy in and out is linear in the list on every entry. `struct_list` enters once; a loop over a long list entered once per outer iteration from the bytecode would pay it each time, and no benchmark has that shape.
- The kernel is 1.7× C's time at a thousand times the size; the profile puts all of it in the kernel's own code (number-to-index conversions and `f64` compares), not in the layout.
