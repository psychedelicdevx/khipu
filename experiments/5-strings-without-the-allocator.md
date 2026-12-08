# Experiment 5 — strings without the allocator

## Context

Fourth pass on "Whole-program typed AOT" in the Experimental section of ROADMAP.md, aimed at the one benchmark Experiments 2, 3 and 4 all left behind: `strings`, where Khipu was 4.7× slower than Node (190 ms against 40 ms at sustained size). The benchmark builds `"item ${i}: " + "ok"` and adds its `len` to a count, two million times.

Experiment 2 profiled it and found about 60% of the time in the allocator and the copies around it, and concluded that native code would not help and fewer allocations would. This experiment is that: take the allocator out of the way of a string that is built and dropped, without changing what any string means.

Judged as in Experiments 2 to 4: a slice is kept only if, on the full suite at sustained sizes, it makes at least one benchmark faster by more than that benchmark's run-to-run spread, makes none slower by more than its spread, and keeps start-up for an empty program under 5 ms.

## Machine and command

| | |
|---|---|
| date | 2026-12-08 |
| branch | `exp5-strings` from `main` (4ea085b) |
| cpu | Apple M5 |
| os | macOS-27.2.1-arm64-arm-64bit-Mach-O |
| python | Python 3.15.2 |
| node | v25.9.0 |
| c | Apple clang version 21.0.0 (clang-2100.3.34.2) |
| rust | rustc 1.100.0 (0ef1bc386 2026-11-09) |
| command | `python3 scripts/bench.py --no-write` |

The machine was shared with other work, load averages between 3 and 8. Every slice was judged on the base binary and the branch binary run interleaved, seven runs each on every benchmark at its sustained size, median and range. The base binary is `main` at 4ea085b, built once into its own checkout.

## The profile before

`strings` at ten times its sustained size (20,000,000 iterations) on the base binary, `sample` at 1 ms for 2 s, the main thread's samples by the function on top of the stack:

```
allocator (malloc, free, realloc)    49.2%
clock read inside free               9.8%
bytecode loop                        12.7%
memmove, memcpy                      7.9%
Value drop and clone                 6.9%
number formatting                    4.5%
String and Vec growth                4.3%
UTF-8 check                          1.7%
len                                  1.2%
```

The same picture as Experiment 2's: nearly 60% of the time in the allocator, the bytecode loop an eighth. Each iteration allocated four times. `Concat` split the template's parts off the stack into a new `Vec`, grew a `String` from empty, and boxed it in an `Rc`. Then the `+ "ok"` grew that `String` again in place. All of it was freed at the end of the iteration.

## Slices

### 1. `Rc<str>` in place of `Rc<String>`: measured, not built

`Rc<str>` saves one allocation and one indirection per string, but it cannot grow. Today `s = s + x` is linear because the VM appends in place: `update!` and `binary` call `Rc::make_mut(x).push_str(y)`, which copies only when the string is shared. With `Rc<str>`, every append allocates a new string of the whole length and copies both halves into it.

Measured on the base binary by forcing that copy: a second variable holds the old `s` before each append, so `make_mut` must copy every time, as `Rc<str>` would. Appending `"abcdefghij"` n times:

```
n         in place    copied every time
20,000    8.4 ms       35.7 ms
40,000    4.4 ms      142.1 ms
80,000    5.0 ms      775.4 ms
```

Appending in place stays flat. Copying every time is quadratic: four to five times slower per doubling of n, 155× at 80,000. Building a page or a response piece by piece is ordinary code, so trading that for one allocation saved per string is a bad trade. Slice 3 removes that allocation another way. Not built.

### 2. A template and the strings joined to it build once (a86d926)

The compiler flattens a template, or a string literal, joined with `+` to further templates or literals, into one list of parts and compiles them as one template. `"item ${i}: " + "ok"` became one `Concat` of four parts where it had been a `Concat` of three and an `Add`. Only literals and templates are flattened, since `+` on anything else must still fail with its own message: `"a" + "${1}" + 2` still says `cannot use '+' on string and number`. A computed part is still turned into text before the next part runs, so a later call that changes an earlier list does not change the text. `Concat` reads its parts where they lie on the stack instead of splitting them off into a new `Vec`, and reserves the length of its literals plus 24 bytes for each computed part. `write_number` writes its digits one character at a time instead of checking them as UTF-8.

`strings` 192 → 127 ms interleaved, every other row inside its range, start-up 4.0 ms. Kept.

### 3. What the profile said next

After slice 2 the allocator was still the largest cost: 36% of the samples, now two allocations per iteration (the buffer and the `Rc` box), with the bytecode loop at 27%. The roadmap's two suggestions for this point were weighed first:

- A small-string optimization does not fit. `Value` is 16 bytes, a tag and one word. Inline text would get at most 14 bytes after the tag and a length. `"item 1999999: ok"` is 16, and most real strings are longer. It would mean growing `Value` for every number and list in every program, which this slice was not allowed to do.
- The UTF-8 check was 1.7% before slice 2 and gone after it.

Three slices followed, each committed and measured.

**3a. A dead string lends its buffer (12f7fc7).** The VM keeps one spare `Rc<String>`. When `Pop`, `PopN` or `PopJump` drops a string whose `Rc` has no other owner (strong count 1, no weak references) and whose capacity is at most 4 KiB, the string becomes the spare instead of being freed. The next string the VM builds takes the spare, clears it and writes into it. It does so only when the spare's capacity is under four times what the new string needs, so a short string that escapes cannot hold on to a large buffer. This is a dynamic answer to the escape analysis of slice 4. A string whose `Rc` count is 1 when its scope ends has, by that fact, not escaped: no list, record, global, closure, channel or return value holds it. That is checked when it is popped, not proven when it compiles, so it needs no analysis and no `unsafe`. In `strings`, `line` dies at the end of each iteration and the next iteration's template is built in its buffer and box, so the loop allocates nothing once it is running.

`strings` 126 → 91.5 ms interleaved, nothing else moved. The profile after it has no allocator samples at all. Kept.

**3b. A template builds in place on the stack (8f86d64).** With the allocator gone, a quarter of the time was cloning and dropping the `Rc` of each literal pushed only to be copied out again. `Concat` and `Stringify` were replaced by four instructions. `TextStart` pushes a new string (the spare, when there is one) holding the template's first literal. `TextConst` appends a literal from the constant table. `TextValue` pops a computed part and appends its text. `TextLocal`, fused from `GetLocal` and `TextValue`, appends a local without copying it. Adjacent literals are merged when the template compiles: `": " + "ok"` is one constant. `strings` went from five instructions and three `Rc` clones per template to three instructions and none. Each computed part is appended as soon as it is evaluated, which is what `Stringify` was there to guarantee.

`strings` 91.5 → 67.2 ms interleaved. `loop` and `records` read 1 ms slower in the first run and inside their ranges; a second run gave 25.2 → 25.3 and 8.4 → 7.4. Kept.

**3c. A builtin reads its one local argument in place (9ae650b).** `len(line)` was `GetLocal`, which cloned the `Rc`, then `CallGlobal`, which called `len` and dropped the clone. A `GetLocal` followed by a one-argument `CallGlobal` now fuses into `CallGlobalLocal`. When the global is a builtin, it is called on a one-element slice that borrows the local. When it is a Khipu function, or anything else, the local is pushed and the ordinary call runs. A builtin that blocks (`receive` in a task) leaves the instruction to run again, as `CallGlobal` does. The string builder also takes `Rc::get_mut` over `Rc::make_mut`, since the string being built is never shared and `make_mut` was not inlined.

`strings` 67.1 → 53.1 ms interleaved, every other row inside its range. Kept.

Tried and reverted, no gain beyond noise on `strings` at 2,000,000: formatting whole numbers through `i64`'s `Display`, two digits per step from a table of digit pairs, `from_utf8` and one `write_str` in place of a write per character (slower), and `len` answering `s.len()` for an ASCII string without counting characters.

Tests:

- `interpreter::tests::joins_a_template_and_the_strings_after_it_in_one_build`: the joined form gives the text it gave before and compiles to one `TextStart` with no `Add`. The benchmark's template compiles to exactly `TextStart`, `TextLocal` and one merged `TextConst`. A list printed before a call that grows it shows the list as it was, and `+` of a number still fails.
- `interpreter::tests::a_dead_string_lends_its_buffer_only_to_the_next_string_built`: strings built in a loop and kept in a list, a global, a record field, a closure's capture, a function's return value and a channel between tasks all keep their own text. Recycling a string that still has another owner makes this test fail.
- `interpreter::tests::a_global_called_with_one_local_reads_it_in_place`: `len` on a local string counts characters, not bytes. A user function called with a local works, as does a task blocking in `receive` on a local channel. An error from the builtin points at its line, and `len` rebound to a Khipu function is called as that function.
- `interpreter::tests::interpolates_every_kind_of_value`: numbers, bools, `none`, strings, nested lists, records, a struct, both enum forms, bytes, a function and a builtin interpolate exactly as on the base binary.

`Value::Str` is still `Rc<String>`, so equality, ordering, slicing, JSON, HTTP, the pack boundary in `src/task.rs` and the WebAssembly build are untouched. The existing suite covers them, and `cargo build --target wasm32-unknown-unknown` builds.

### 4. A per-iteration arena: measured, not built

Slice 4 was to be built only if slices 1 to 3 left `strings` behind Node, and they did. Its premise is that the allocator is what costs. After slice 3a it costs nothing in this benchmark: the profile of the final branch has no `malloc`, `free` or `realloc` samples. The spare buffer already gives a string that never escapes its iteration what an arena would, a pointer reuse instead of a free and a malloc, and it gets there from the reference count with no escape analysis and no `unsafe`.

What an arena with escape analysis would remove beyond that is the reference counting itself: the `Rc` increments and decrements and the out-of-line `Value` drops. In the final profile that is

9.6% (`Value` drops and clones, plus 5.5% popping the stack)

of the samples, short of the 30% `strings` still needs to beat Node. Doing it would mean a second string representation that points into the arena, so `Value` gains a variant every string operation must handle; an analysis in the compiler that proves non-escape through every path listed in the roadmap; and `unsafe` for the arena's lifetimes. That is more than a day, for less than what is left. Written up, not built.

## Measured

The base binary (4ea085b) and the branch binary (9ae650b) interleaved, seven runs each at sustained sizes, median and range, on every benchmark but start-up:

```
fib            base    20.8 ms  head    20.6 ms    1.0x   base 20-28  head 20-285
fib_iterative  base    17.2 ms  head    17.0 ms    1.0x   base 16-18  head 16-17
loop           base    23.6 ms  head    24.1 ms    1.0x   base 23-24  head 23-24
nested_loops   base     9.3 ms  head     9.3 ms    1.0x   base 9-9  head 9-10
sieve          base    18.2 ms  head    18.3 ms    1.0x   base 18-18  head 18-19
matrix         base     8.8 ms  head     8.9 ms    1.0x   base 8-9  head 9-9
mandelbrot     base     6.4 ms  head     6.3 ms    1.0x   base 6-7  head 6-7
lists          base    13.9 ms  head    14.0 ms    1.0x   base 14-14  head 14-14
list_index     base    14.1 ms  head    14.3 ms    1.0x   base 9-14  head 12-14
records        base     7.5 ms  head     7.5 ms    1.0x   base 7-8  head 7-8
strings        base   194.5 ms  head    53.1 ms    3.7x   base 189-198  head 53-53
calls          base    18.4 ms  head    18.2 ms    1.0x   base 15-19  head 16-19
closures       base    20.4 ms  head    20.3 ms    1.0x   base 20-21  head 11-21
locals         base    11.1 ms  head    11.1 ms    1.0x   base 11-11  head 11-11
globals        base     9.7 ms  head     9.8 ms    1.0x   base 9-13  head 9-11
record_access  base    10.9 ms  head    11.0 ms    1.0x   base 11-11  head 11-11
struct_access  base    10.5 ms  head    10.6 ms    1.0x   base 10-11  head 10-11
parallel       base    50.0 ms  head    50.2 ms    1.0x   base 49-52  head 49-53
```

The 285 ms at the top of `fib`'s head range is one run the busy machine delayed; the other six were 20 to 21 ms. The same happened to one run in each earlier comparison, on whichever binary ran at that moment.

## Before

`python3 scripts/bench.py --no-write` on 4ea085b, before any change. The base and branch binaries were being built during the cold rows of `fib_iterative` and `globals`, which read twice their usual time. Full output:

```
fib             cold      Khipu 6.0 ms  Python 23 ms  Node 22 ms  C 2.3 ms  Rust 2.6 ms
fib             sustained Khipu 21 ms  Python 131 ms  Node 32 ms  C 5.2 ms  Rust 5.6 ms
fib_iterative   cold      Khipu 13 ms  Python 89 ms  Node 43 ms  C 5.6 ms  Rust 6.0 ms
fib_iterative   sustained Khipu 34 ms  Python 1075 ms  Node 78 ms  C 13 ms  Rust 16 ms
loop            cold      Khipu 7.9 ms  Python 257 ms  Node 38 ms  C 2.6 ms  Rust 2.9 ms
loop            sustained Khipu 27 ms  Python 2178 ms  Node 150 ms  C 2.5 ms  Rust 2.8 ms
nested_loops    cold      Khipu 5.2 ms  Python 18 ms  Node 22 ms  C 2.2 ms  Rust 2.6 ms
nested_loops    sustained Khipu 10 ms  Python 227 ms  Node 25 ms  C 4.0 ms  Rust 4.2 ms
sieve           cold      Khipu 5.8 ms  Python 26 ms  Node 25 ms  C 2.3 ms  Rust 2.5 ms
sieve           sustained Khipu 19 ms  Python 527 ms  Node 51 ms  C 4.7 ms  Rust 5.3 ms
matrix          cold      Khipu 5.4 ms  Python 18 ms  Node 22 ms  C 2.2 ms  Rust 2.4 ms
matrix          sustained Khipu 9.9 ms  Python 256 ms  Node 29 ms  C 3.2 ms  Rust 4.9 ms
mandelbrot      cold      Khipu 5.3 ms  Python 26 ms  Node 23 ms  C 2.3 ms  Rust 2.6 ms
mandelbrot      sustained Khipu 7.8 ms  Python 234 ms  Node 27 ms  C 4.0 ms  Rust 4.3 ms
lists           cold      Khipu 6.3 ms  Python 39 ms  Node 27 ms  C 2.6 ms  Rust 3.1 ms
lists           sustained Khipu 16 ms  Python 279 ms  Node 83 ms  C 5.3 ms  Rust 6.0 ms
list_index      cold      Khipu 6.2 ms  Python 20 ms  Node 23 ms  C 2.3 ms  Rust 2.5 ms
list_index      sustained Khipu 15 ms  Python 83 ms  Node 27 ms  C 3.2 ms  Rust 3.2 ms
records         cold      Khipu 5.4 ms  Python 44 ms  Node 23 ms  C 2.2 ms  Rust 2.4 ms
records         sustained Khipu 8.0 ms  Python 325 ms  Node 26 ms  C 2.3 ms  Rust 2.2 ms
strings         cold      Khipu 24 ms  Python 40 ms  Node 26 ms  C 10 ms  Rust 11 ms
strings         sustained Khipu 195 ms  Python 275 ms  Node 41 ms  C 83 ms  Rust 105 ms
calls           cold      Khipu 6.4 ms  Python 31 ms  Node 23 ms  C 2.3 ms  Rust 2.5 ms
calls           sustained Khipu 20 ms  Python 189 ms  Node 34 ms  C 2.1 ms  Rust 2.2 ms
closures        cold      Khipu 6.5 ms  Python 35 ms  Node 23 ms  C 2.5 ms  Rust 2.5 ms
closures        sustained Khipu 21 ms  Python 226 ms  Node 26 ms  C 4.8 ms  Rust 4.1 ms
locals          cold      Khipu 5.6 ms  Python 37 ms  Node 25 ms  C 2.1 ms  Rust 2.5 ms
locals          sustained Khipu 12 ms  Python 268 ms  Node 62 ms  C 2.1 ms  Rust 2.5 ms
globals         cold      Khipu 13 ms  Python 150 ms  Node 46 ms  C 6.7 ms  Rust 8.3 ms
globals         sustained Khipu 12 ms  Python 396 ms  Node 30 ms  C 5.2 ms  Rust 12 ms
record_access   cold      Khipu 6.8 ms  Python 110 ms  Node 28 ms  C 2.9 ms  Rust 3.8 ms
record_access   sustained Khipu 12 ms  Python 887 ms  Node 28 ms  C 5.0 ms  Rust 11 ms
struct_access   cold      Khipu 5.3 ms  Python 30 ms  Node 22 ms  C 2.5 ms  Rust 3.2 ms
struct_access   sustained Khipu 12 ms  Python 196 ms  Node 26 ms  C 4.9 ms  Rust 11 ms
parallel        cold      Khipu 11 ms  Python 114 ms  Node 41 ms  C 2.8 ms  Rust 3.0 ms
parallel        sustained Khipu 54 ms  Python 347 ms  Node 66 ms  C 20 ms  Rust 21 ms
empty           cold      Khipu 4.4 ms  Python 13 ms  Node 22 ms  C 2.1 ms  Rust 2.3 ms
```

## After

`python3 scripts/bench.py --no-write` on 9ae650b, the last code change of the branch. Full output:

```
fib             cold      Khipu 6.2 ms  Python 23 ms  Node 22 ms  C 2.4 ms  Rust 2.7 ms
fib             sustained Khipu 21 ms  Python 132 ms  Node 32 ms  C 5.5 ms  Rust 6.0 ms
fib_iterative   cold      Khipu 6.3 ms  Python 53 ms  Node 23 ms  C 2.9 ms  Rust 3.1 ms
fib_iterative   sustained Khipu 19 ms  Python 413 ms  Node 40 ms  C 9.0 ms  Rust 10 ms
loop            cold      Khipu 6.8 ms  Python 217 ms  Node 32 ms  C 2.2 ms  Rust 2.4 ms
loop            sustained Khipu 24 ms  Python 2112 ms  Node 140 ms  C 2.3 ms  Rust 2.6 ms
nested_loops    cold      Khipu 5.0 ms  Python 17 ms  Node 21 ms  C 2.1 ms  Rust 2.4 ms
nested_loops    sustained Khipu 9.9 ms  Python 222 ms  Node 24 ms  C 4.1 ms  Rust 4.1 ms
sieve           cold      Khipu 5.6 ms  Python 25 ms  Node 23 ms  C 2.2 ms  Rust 2.3 ms
sieve           sustained Khipu 19 ms  Python 542 ms  Node 49 ms  C 4.8 ms  Rust 5.0 ms
matrix          cold      Khipu 5.4 ms  Python 17 ms  Node 22 ms  C 2.1 ms  Rust 2.4 ms
matrix          sustained Khipu 9.5 ms  Python 245 ms  Node 26 ms  C 2.9 ms  Rust 4.4 ms
mandelbrot      cold      Khipu 5.0 ms  Python 25 ms  Node 22 ms  C 2.2 ms  Rust 2.4 ms
mandelbrot      sustained Khipu 7.0 ms  Python 212 ms  Node 23 ms  C 3.7 ms  Rust 3.7 ms
lists           cold      Khipu 5.8 ms  Python 38 ms  Node 25 ms  C 2.6 ms  Rust 2.9 ms
lists           sustained Khipu 15 ms  Python 258 ms  Node 67 ms  C 4.5 ms  Rust 5.3 ms
list_index      cold      Khipu 6.0 ms  Python 19 ms  Node 22 ms  C 2.3 ms  Rust 2.3 ms
list_index      sustained Khipu 15 ms  Python 76 ms  Node 24 ms  C 2.8 ms  Rust 2.8 ms
records         cold      Khipu 5.2 ms  Python 43 ms  Node 22 ms  C 2.1 ms  Rust 2.3 ms
records         sustained Khipu 7.8 ms  Python 313 ms  Node 26 ms  C 2.3 ms  Rust 2.3 ms
strings         cold      Khipu 9.2 ms  Python 39 ms  Node 24 ms  C 9.8 ms  Rust 10 ms
strings         sustained Khipu 54 ms  Python 272 ms  Node 38 ms  C 81 ms  Rust 102 ms
calls           cold      Khipu 6.6 ms  Python 31 ms  Node 22 ms  C 2.3 ms  Rust 2.4 ms
calls           sustained Khipu 19 ms  Python 191 ms  Node 32 ms  C 2.1 ms  Rust 2.2 ms
closures        cold      Khipu 6.6 ms  Python 34 ms  Node 22 ms  C 2.5 ms  Rust 2.5 ms
closures        sustained Khipu 20 ms  Python 229 ms  Node 25 ms  C 4.6 ms  Rust 3.7 ms
locals          cold      Khipu 5.3 ms  Python 37 ms  Node 24 ms  C 2.1 ms  Rust 2.3 ms
locals          sustained Khipu 12 ms  Python 259 ms  Node 60 ms  C 2.0 ms  Rust 2.4 ms
globals         cold      Khipu 5.9 ms  Python 73 ms  Node 22 ms  C 2.6 ms  Rust 3.8 ms
globals         sustained Khipu 10 ms  Python 310 ms  Node 25 ms  C 4.4 ms  Rust 11 ms
record_access   cold      Khipu 5.3 ms  Python 92 ms  Node 22 ms  C 2.3 ms  Rust 3.0 ms
record_access   sustained Khipu 12 ms  Python 803 ms  Node 25 ms  C 4.7 ms  Rust 10 ms
struct_access   cold      Khipu 5.1 ms  Python 29 ms  Node 21 ms  C 2.2 ms  Rust 3.0 ms
struct_access   sustained Khipu 11 ms  Python 185 ms  Node 24 ms  C 4.5 ms  Rust 10 ms
parallel        cold      Khipu 10 ms  Python 103 ms  Node 39 ms  C 2.7 ms  Rust 3.0 ms
parallel        sustained Khipu 50 ms  Python 313 ms  Node 61 ms  C 20 ms  Rust 20 ms
empty           cold      Khipu 4.2 ms  Python 12 ms  Node 20 ms  C 1.9 ms  Rust 2.2 ms
```

`strings` 195 → 54 ms in the full suite (194.5 → 53.1 ms interleaved), 3.6×. That is now faster than C (81 ms) and Rust (102 ms) at this size, whose versions allocate a new string each iteration. Node takes 38 ms, so Khipu is still 1.4× behind it. No other row moved beyond its range. The two cold rows that read high in the run before are back to their usual times. Start-up 4.2 ms, under the 5 ms target.

Against Node, sustained: faster on 17 of 18, as before. `strings` is still the one behind, now 1.4× where it was 4.7×.

## The profile after

`strings` at thirty times its sustained size on the branch binary, `sample` at 1 ms for 1 s, by function on top of the stack:

```
bytecode loop                         33.6%
number formatting                     29.7%
memmove, memcpy                       11.8%
len                                    9.8%
Value drop and clone                   9.6%
popping the stack (pop_to)             5.5%
allocator                              0.0%
```

## What was kept

Slices 2, 3a, 3b and 3c: one build for a template and the strings joined to it, the spare buffer a dead unshared string lends to the next string built, templates built in place on the stack with their literals merged, and a one-argument global call reading its local in place. `strings` 194.5 → 53.1 ms interleaved (3.7×), nothing else slower beyond its spread. No new `unsafe`, so CONTRIBUTING.md's count stays at 23.

## What was rejected, and why

- `Rc<str>` for `Value::Str`: it would make `s = s + x` quadratic, measured above at 155× slower for 80,000 appends, to save one allocation per string that the spare buffer saves anyway.
- A small-string optimization: it does not fit in a 16-byte `Value`, and the benchmark's strings are 16 bytes.
- A per-iteration arena with escape analysis: after the spare buffer there is no allocation left for it to remove. What it would remove is reference counting, too small a share for its cost.
- Four rewrites of number formatting and string `len`, none faster beyond noise.

## What is left

- `strings` is still behind Node, 1.4× at sustained size. The bytecode loop is now the largest cost with number formatting, and the rest is spread across reference counting, `len` and small copies. Nothing large is left in the interpreter. Native code is what remains: a loop kernel that holds a string being built as a native buffer, formats numbers into it and counts its characters, with the bytecode's `Rc<String>` only at the kernel's boundary. Experiment 2 set strings aside as kernel values when 60% of the time was in the allocator. With the allocator gone, the dispatch native code would remove is now a third of the time and not a fifth, so that measurement is worth taking again.
- The spare buffer is recycled from `Pop`, `PopN` and `PopJump`. It is not recycled from a function's return, which truncates the whole frame: a string built and dropped inside a function called in a loop still allocates once per call.
- Concatenation that is not a literal or a template (`a + b` with two string variables) still goes through `Add`, which appends in place when the left string is unshared and allocates when it is not.
