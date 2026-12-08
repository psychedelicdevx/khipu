# Experiment 6 — strings in native code

## Context

Fifth pass on "Whole-program typed AOT" in the Experimental section of ROADMAP.md, and the second on `strings`, the one benchmark where Khipu was still behind Node: 53 ms against 38 to 39 ms at sustained size after Experiment 5. The benchmark builds `"item ${i}: " + "ok"` and adds its `len` to a count, two million times.

Experiment 2 set strings aside as kernel values because 60% of the time was in the allocator, which native code would not remove. Experiment 5 took the allocator out in the interpreter. Its final profile was a third bytecode dispatch, a third number formatting, and the rest reference counting, `len` and small copies. Its write-up named what the last 1.4× would take: a loop kernel that holds the string being built as a native buffer. This experiment builds that and measures it.

The question: can a loop kernel that appends literal bytes and formatted numbers to a native buffer, and counts characters for `len`, make `strings` faster than Node without slowing any other benchmark beyond its spread or pushing empty-program start-up over 5 ms?

Judged as in Experiments 2 to 5: a slice is kept only if, on the full suite at sustained sizes, it makes at least one benchmark faster by more than that benchmark's run-to-run spread, makes none slower by more than its spread, and keeps start-up for an empty program under 5 ms.

## Machine and command

| | |
|---|---|
| date | 2026-12-08 |
| branch | `exp6-native-strings` from `main` (5b99759) |
| cpu | Apple M5 |
| os | macOS-27.2.1-arm64-arm-64bit-Mach-O |
| python | Python 3.15.2 |
| node | v25.9.0 |
| c | Apple clang version 21.0.0 (clang-2100.3.34.2) |
| rust | rustc 1.100.0 (0ef1bc386 2026-11-09) |
| command | `python3 scripts/bench.py --no-write` |

The machine was shared with other work. Load averages ran between 3 and 19 while slices were built and fell to between 2.7 and 7 for the measurements. Every slice was judged with two binaries run interleaved, seven runs each, median and range. The base binary is `main` at 5b99759, built once into its own checkout. A slice was first compared against the slice before it on `strings` alone, then the final binary against the base on the whole suite.

## Scope

The kernel takes only the shapes the benchmark and the test corpus use:

- A `let` without a type annotation, or an assignment to a variable such a `let` made, whose value is a template, a string literal, or literals and templates joined with `+`. That is the same flattening the compiler does since Experiment 5, and the kernel reuses the compiler's `text_parts` for it.
- The computed parts of the template must be numbers.
- The string may be read only by `len`.
- The string must live in the loop's own kernel. A function the loop calls that builds a string is not lowered, and so the loop is not lowered either.

Everything else keeps the loop on the bytecode. That covers a string used any other way (copied, compared, interpolated into another template, passed to a function, pushed, assigned to a variable outside the loop) and a bool or string interpolated. The check is made when the loop lowers, so nothing is compiled that would need a fallback halfway through. A string never crosses the kernel boundary: a loop variable holding a string already kept the loop on the bytecode, and still does. The WebAssembly build is not affected. Its ahead-of-time kernels lower without strings, and `wasmgen` refuses any kernel with a string local.

## Slices

### 1. A string built and measured in a native buffer (9c68d4f)

The kernel IR gains a `Text` kind, a `Text(slot, parts)` statement whose parts are literals or number expressions, and a `TextLen(slot)` expression. In Cranelift, a text local is a pointer to a `String` the kernel allocates when it starts (32 bytes reserved) and frees at its single exit, which every path takes, faults included. A build is one call that clears the buffer and appends the first literal, then one call per part: a literal is appended from a string leaked when the kernel compiles, and a number is written by `value::write_number`, the function the interpreter uses, so the text is the same. `len` counts characters. Nothing written to a text buffer is visible outside the kernel, so a kernel that fails before its first write to a list or global is rerun on the bytecode as before. Three new `unsafe` blocks, each with its reason: turning the buffer pointer back into the `String`, reading a leaked literal, and freeing the buffer at exit.

`strings` 57.0 → 38.6 ms interleaved against the base (ranges 55–58 and 38–40). Nothing else moved beyond its range. `records` read 7.5 → 8.3 ms with a head range of 7 to 11 that contains the base's. It does not touch strings, and the final comparison below has it at 7.3 against 7.4. Kept.

That put `strings` level with Node, not ahead. The profile at thirty times the sustained size, main thread, by function on top of the stack:

```
number formatting (write_number)     51%
memmove, memcpy                       20%
len (counting characters)             15%
appending literals                     7%
the kernel's own code                  7%
```

The bytecode loop, `Value` clones and drops, and popping the stack are gone, as expected.

### 2. Whole numbers through a stack buffer and one append: measured, reverted

The digits written one `write_char` at a time into a stack buffer instead, then appended with one `push_str`. `strings` 36.7 → 36.5 and 37.3 → 36.2 ms against slice 1, every range overlapping. Experiment 5 found the same in the interpreter. Not kept.

### 3. A string carries its character count (2d81530)

A text local gets a second, hidden number local beside it: its length in characters. A literal's character count is known when the kernel compiles. `write_number` writes only ASCII, so the number helper returns the bytes it wrote and that is the count it added. `len` becomes a register read, and the helper that walked the text is gone. The test of slice 1 has a non-ASCII literal (`é`) and checks the count against the interpreter.

`strings` 36.8 → 29.7 and 36.4 → 29.5 ms against slice 1 (ranges 35–39 and 29–31 in the second run). More than the 15% the profile gave `len`: the call and the walk over the text both went. Kept.

### 4. Number formatting, twice more: measured, reverted

The profile after slice 3 had number formatting at 55% of the main thread. It was tried twice more in the kernel's helper, where it is a far larger share than it was in the interpreter:

- Whole numbers through `i64`'s `Display`: 29.4 → 32.6 and 29.5 → 32.6 ms, slower. The formatting machinery costs more than the per-character writes it replaces.
- A table of digit pairs into a stack buffer, appended once: 29.7 → 31.0 and 29.4 → 31.9 ms, slower.

Neither kept. Number formatting is the largest cost left, and Rust's own per-digit loop into the `String` is the fastest of the four ways measured here and in Experiment 5.

## Tests

- `native::tests::a_loop_kernel_builds_and_measures_strings_like_the_interpreter`. The benchmark's template, a reassignment of it with a fraction, a non-ASCII literal, a negative number, a number past 10^15 and `NaN`, and an empty string. The loop compiles to a kernel, and its count equals that of the same loop kept on the bytecode by one string copy, a loop that is checked not to compile. A string that escapes the loop into a variable outside it gives the last text built and keeps the loop on the bytecode. A loop that interpolates a bool and pushes the string into a list falls back and shows the interpreter's text. A non-whole `range` bound raises "range needs whole numbers" at its line from a loop that builds strings.
- `jit::tests::strings_lower_only_when_built_from_text_and_numbers_and_measured`. The shapes above lower and give a `Text` local. These are refused: interpolating a bool, `"a" + i`, copying the string, assigning it a number, interpolating it into another template, passing it to a function, comparing it, an annotated `let`, and a string built inside a function the loop calls.

The existing suite is green and `cargo build --target wasm32-unknown-unknown` builds.

## Measured

The base binary (5b99759) and the branch binary (2d81530) interleaved, seven runs each at sustained sizes, median and range, on every benchmark but start-up:

```
fib            base    21.1 ms  head    20.2 ms    1.0x   base 20-25  head 20-21
fib_iterative  base    17.3 ms  head    17.0 ms    1.0x   base 17-18  head 16-18
loop           base    24.2 ms  head    23.8 ms    1.0x   base 23-25  head 24-25
nested_loops   base     9.2 ms  head     9.2 ms    1.0x   base 9-11  head 9-10
sieve          base    18.1 ms  head    18.2 ms    1.0x   base 18-19  head 18-19
matrix         base     8.8 ms  head     8.8 ms    1.0x   base 9-9  head 9-9
mandelbrot     base     6.4 ms  head     6.5 ms    1.0x   base 6-7  head 6-7
lists          base    14.3 ms  head    14.3 ms    1.0x   base 14-15  head 14-15
list_index     base    13.9 ms  head     8.7 ms    1.6x   base 8-14  head 8-15
records        base     7.3 ms  head     7.4 ms    1.0x   base 7-8  head 7-8
strings        base    52.7 ms  head    29.8 ms    1.8x   base 52-54  head 29-31
calls          base    18.7 ms  head    18.7 ms    1.0x   base 18-19  head 17-19
closures       base    20.2 ms  head    20.3 ms    1.0x   base 11-20  head 20-20
locals         base    11.2 ms  head    11.1 ms    1.0x   base 11-11  head 11-12
globals        base     9.4 ms  head     9.7 ms    1.0x   base 9-10  head 9-14
record_access  base    11.1 ms  head    11.2 ms    1.0x   base 11-11  head 11-11
struct_access  base    10.5 ms  head    10.6 ms    1.0x   base 10-11  head 10-11
parallel       base    51.0 ms  head    49.5 ms    1.0x   base 48-57  head 49-55
```

`list_index` reads 1.6× because its runs fall at two levels, about 8 and about 14 ms, on both binaries alike (ranges 8–14 and 8–15). Experiment 5's comparison showed the same. Nothing else is outside its range.

## Before

`python3 scripts/bench.py --no-write` on 5b99759, before any change. Full output:

```
fib             cold      Khipu 6.2 ms  Python 23 ms  Node 23 ms  C 2.5 ms  Rust 2.7 ms
fib             sustained Khipu 21 ms  Python 130 ms  Node 32 ms  C 5.5 ms  Rust 5.7 ms
fib_iterative   cold      Khipu 6.5 ms  Python 54 ms  Node 24 ms  C 3.0 ms  Rust 3.3 ms
fib_iterative   sustained Khipu 18 ms  Python 419 ms  Node 41 ms  C 8.9 ms  Rust 11 ms
loop            cold      Khipu 6.8 ms  Python 216 ms  Node 32 ms  C 2.1 ms  Rust 2.4 ms
loop            sustained Khipu 25 ms  Python 2057 ms  Node 143 ms  C 2.2 ms  Rust 2.7 ms
nested_loops    cold      Khipu 4.8 ms  Python 17 ms  Node 21 ms  C 2.0 ms  Rust 2.3 ms
nested_loops    sustained Khipu 10 ms  Python 223 ms  Node 27 ms  C 3.9 ms  Rust 4.1 ms
sieve           cold      Khipu 5.6 ms  Python 25 ms  Node 24 ms  C 2.2 ms  Rust 2.4 ms
sieve           sustained Khipu 19 ms  Python 464 ms  Node 47 ms  C 4.6 ms  Rust 5.0 ms
matrix          cold      Khipu 5.6 ms  Python 18 ms  Node 24 ms  C 2.1 ms  Rust 2.4 ms
matrix          sustained Khipu 9.7 ms  Python 243 ms  Node 27 ms  C 3.0 ms  Rust 4.3 ms
mandelbrot      cold      Khipu 5.6 ms  Python 28 ms  Node 25 ms  C 2.4 ms  Rust 2.8 ms
mandelbrot      sustained Khipu 9.3 ms  Python 307 ms  Node 33 ms  C 4.5 ms  Rust 5.0 ms
lists           cold      Khipu 7.4 ms  Python 48 ms  Node 33 ms  C 2.9 ms  Rust 3.3 ms
lists           sustained Khipu 15 ms  Python 266 ms  Node 69 ms  C 4.4 ms  Rust 5.6 ms
list_index      cold      Khipu 5.8 ms  Python 19 ms  Node 23 ms  C 2.3 ms  Rust 2.3 ms
list_index      sustained Khipu 13 ms  Python 74 ms  Node 22 ms  C 2.5 ms  Rust 2.4 ms
records         cold      Khipu 4.8 ms  Python 42 ms  Node 22 ms  C 1.9 ms  Rust 2.1 ms
records         sustained Khipu 8.3 ms  Python 346 ms  Node 27 ms  C 2.4 ms  Rust 2.4 ms
strings         cold      Khipu 8.7 ms  Python 37 ms  Node 22 ms  C 9.3 ms  Rust 9.8 ms
strings         sustained Khipu 52 ms  Python 259 ms  Node 37 ms  C 78 ms  Rust 101 ms
calls           cold      Khipu 5.7 ms  Python 28 ms  Node 20 ms  C 1.9 ms  Rust 2.1 ms
calls           sustained Khipu 18 ms  Python 180 ms  Node 33 ms  C 2.3 ms  Rust 2.2 ms
closures        cold      Khipu 5.9 ms  Python 32 ms  Node 20 ms  C 2.1 ms  Rust 2.3 ms
closures        sustained Khipu 19 ms  Python 218 ms  Node 23 ms  C 4.4 ms  Rust 3.6 ms
locals          cold      Khipu 4.9 ms  Python 35 ms  Node 23 ms  C 2.1 ms  Rust 2.2 ms
locals          sustained Khipu 12 ms  Python 255 ms  Node 58 ms  C 1.9 ms  Rust 2.5 ms
globals         cold      Khipu 5.7 ms  Python 70 ms  Node 21 ms  C 2.5 ms  Rust 3.7 ms
globals         sustained Khipu 9.6 ms  Python 309 ms  Node 24 ms  C 4.2 ms  Rust 9.8 ms
record_access   cold      Khipu 5.0 ms  Python 88 ms  Node 20 ms  C 2.2 ms  Rust 2.9 ms
record_access   sustained Khipu 11 ms  Python 760 ms  Node 23 ms  C 4.3 ms  Rust 9.7 ms
struct_access   cold      Khipu 4.9 ms  Python 28 ms  Node 20 ms  C 2.1 ms  Rust 2.9 ms
struct_access   sustained Khipu 10 ms  Python 175 ms  Node 22 ms  C 4.2 ms  Rust 9.9 ms
parallel        cold      Khipu 12 ms  Python 141 ms  Node 49 ms  C 3.4 ms  Rust 3.4 ms
parallel        sustained Khipu 58 ms  Python 429 ms  Node 71 ms  C 22 ms  Rust 22 ms
empty           cold      Khipu 4.5 ms  Python 14 ms  Node 25 ms  C 2.3 ms  Rust 2.4 ms
```

## After

`python3 scripts/bench.py --no-write` on the branch with the code of 2d81530. The machine's load average was between 11 and 7 during this run, against a quieter machine for the run before, so every language's rows read about 10% higher than in Before: Node, C and Rust as much as Khipu. Full output:

```
fib             cold      Khipu 7.4 ms  Python 27 ms  Node 27 ms  C 3.0 ms  Rust 3.2 ms
fib             sustained Khipu 22 ms  Python 139 ms  Node 37 ms  C 6.5 ms  Rust 6.4 ms
fib_iterative   cold      Khipu 6.7 ms  Python 55 ms  Node 25 ms  C 3.2 ms  Rust 3.4 ms
fib_iterative   sustained Khipu 18 ms  Python 446 ms  Node 44 ms  C 9.8 ms  Rust 11 ms
loop            cold      Khipu 7.9 ms  Python 242 ms  Node 37 ms  C 2.7 ms  Rust 2.8 ms
loop            sustained Khipu 28 ms  Python 2278 ms  Node 155 ms  C 3.0 ms  Rust 3.8 ms
nested_loops    cold      Khipu 5.4 ms  Python 19 ms  Node 24 ms  C 2.3 ms  Rust 2.7 ms
nested_loops    sustained Khipu 11 ms  Python 240 ms  Node 28 ms  C 4.5 ms  Rust 4.7 ms
sieve           cold      Khipu 6.3 ms  Python 28 ms  Node 28 ms  C 2.5 ms  Rust 2.8 ms
sieve           sustained Khipu 19 ms  Python 582 ms  Node 56 ms  C 5.2 ms  Rust 5.4 ms
matrix          cold      Khipu 6.1 ms  Python 20 ms  Node 26 ms  C 2.5 ms  Rust 2.7 ms
matrix          sustained Khipu 11 ms  Python 359 ms  Node 29 ms  C 3.2 ms  Rust 4.6 ms
mandelbrot      cold      Khipu 5.5 ms  Python 28 ms  Node 24 ms  C 2.5 ms  Rust 2.8 ms
mandelbrot      sustained Khipu 7.7 ms  Python 239 ms  Node 26 ms  C 4.0 ms  Rust 4.1 ms
lists           cold      Khipu 6.3 ms  Python 40 ms  Node 28 ms  C 2.8 ms  Rust 3.1 ms
lists           sustained Khipu 17 ms  Python 299 ms  Node 93 ms  C 6.1 ms  Rust 7.4 ms
list_index      cold      Khipu 6.1 ms  Python 20 ms  Node 23 ms  C 2.4 ms  Rust 2.5 ms
list_index      sustained Khipu 17 ms  Python 90 ms  Node 29 ms  C 3.2 ms  Rust 3.2 ms
records         cold      Khipu 5.6 ms  Python 47 ms  Node 25 ms  C 2.4 ms  Rust 2.7 ms
records         sustained Khipu 8.5 ms  Python 339 ms  Node 28 ms  C 2.5 ms  Rust 2.3 ms
strings         cold      Khipu 7.5 ms  Python 39 ms  Node 25 ms  C 10 ms  Rust 11 ms
strings         sustained Khipu 30 ms  Python 279 ms  Node 41 ms  C 82 ms  Rust 106 ms
calls           cold      Khipu 7.0 ms  Python 35 ms  Node 26 ms  C 2.8 ms  Rust 2.8 ms
calls           sustained Khipu 20 ms  Python 190 ms  Node 37 ms  C 2.4 ms  Rust 2.9 ms
closures        cold      Khipu 7.3 ms  Python 38 ms  Node 25 ms  C 2.7 ms  Rust 2.8 ms
closures        sustained Khipu 22 ms  Python 241 ms  Node 27 ms  C 4.7 ms  Rust 4.0 ms
locals          cold      Khipu 6.0 ms  Python 39 ms  Node 27 ms  C 2.4 ms  Rust 2.6 ms
locals          sustained Khipu 12 ms  Python 277 ms  Node 65 ms  C 2.2 ms  Rust 2.7 ms
globals         cold      Khipu 6.4 ms  Python 76 ms  Node 24 ms  C 2.8 ms  Rust 4.3 ms
globals         sustained Khipu 11 ms  Python 356 ms  Node 31 ms  C 4.9 ms  Rust 11 ms
record_access   cold      Khipu 5.8 ms  Python 97 ms  Node 23 ms  C 2.7 ms  Rust 3.5 ms
record_access   sustained Khipu 14 ms  Python 862 ms  Node 29 ms  C 5.8 ms  Rust 12 ms
struct_access   cold      Khipu 6.0 ms  Python 33 ms  Node 25 ms  C 2.7 ms  Rust 3.7 ms
struct_access   sustained Khipu 12 ms  Python 202 ms  Node 29 ms  C 5.3 ms  Rust 12 ms
parallel        cold      Khipu 13 ms  Python 151 ms  Node 47 ms  C 3.0 ms  Rust 3.5 ms
parallel        sustained Khipu 58 ms  Python 388 ms  Node 76 ms  C 22 ms  Rust 22 ms
empty           cold      Khipu 5.2 ms  Python 15 ms  Node 24 ms  C 2.4 ms  Rust 2.8 ms
```

`strings` 52 → 30 ms in the full suite (52.7 → 29.8 ms interleaved), 1.8×. Node takes 41 ms in the same run and 37 ms in the quieter run before, so Khipu is now 1.2 to 1.4× faster than Node on `strings`, where it was 1.4× slower. No other row moved beyond what the load explains, and the interleaved comparison above, which runs both binaries under the same load, has nothing else outside its range.

Empty-program start-up reads 5.2 ms here and 5.1 ms in a first run under a load average of 11, against 4.5 ms in Before. Both binaries were run on the empty program interleaved, 21 runs each, three times under the same load: base 4.29, 5.34 and 4.74 ms, branch 4.33, 5.16 and 4.85 ms, medians. The two start the same and the difference is the machine. A slice adds nothing at start-up: the string code runs only when a loop compiles, and the five helpers are registered only when the JIT builds a module. On a quiet machine start-up is under the 5 ms target, as it was on main.

Against Node, sustained: faster on 18 of 18. `strings` was the last one behind.

## What was kept

Slices 1 and 3: a string that a loop builds only to measure is built in a native buffer the kernel owns, from literals and numbers formatted as the interpreter formats them, and carries its character count so `len` is a register read. `strings` 52.7 → 29.8 ms interleaved (1.8×), nothing else slower beyond its spread. Three new `unsafe` blocks, so CONTRIBUTING.md's count goes from 23 to 26.

## What was rejected, and why

- Three rewrites of number formatting in the kernel's helper (a stack buffer, `i64`'s `Display`, a digit-pair table): none faster, two slower.

## What is left

- Number formatting is the largest cost in `strings`, over half the loop. The interpreter's per-digit write is the fastest of the ways tried.
- A string still never crosses a kernel boundary. A loop variable or global holding a string, a string passed to or returned from a function, and a string read by anything but `len` keep the loop on the bytecode. Taking any of them means turning the buffer into an `Rc<String>` at the boundary (or the `Rc<String>` into a buffer), which no benchmark needs yet.
- Interpolating a bool or a string into a kernel's template is not lowered. Both are a literal append away, and no benchmark has them.
