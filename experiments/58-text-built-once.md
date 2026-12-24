# Experiment 58 — text built once

**Verdict: yes for pages, not shown for a second program. `page` is 2.8× faster in both runs, where 1.25× was asked for. `slugs` and `handler` came to 1.14× and 1.10× in the first run and to 1.07× both in the second, so the 1.1× asked of one other program does not hold up. A text that grows by several parts a turn, `out = out + a + b`, was copied every turn and is now appended to in place: 320,000 turns take 10 ms where they took 4.5 s. Nothing is slower beyond the noise. The change is in `src/`. One thing differs from `main` on purpose: the message of `Html.escape` for a value that is not text.**

## Context

[Experiment 51](51-every-typed-function-native.md) looked for the places where ordinary programs make a value without need. Three were large enough to name, with what would be saved at most if their cost were gone:

| | where | what is made without need | at most |
|---|---|---|---|
| 1 | `Html.escape`, in `page` | five calls of `replace` in a row, each of which makes a new string, also when it finds nothing | 25% of `page`, and 6.5% for counting its arguments |
| 2 | `"<td>" + x + "</td>"`, in `page` | the first `+` copies the constant, and that copy and then its result grow; the same text as a template is made once, with room for all of it | 14% of `page` |
| 3 | `split` and `lines`, in `table` | a string for every part | 36% of `table` |

The first two are to be built. The third is measured first, and built only if it takes fewer than 80 lines, since [experiment 41](41-string-in-one-block.md) has already refused one other form of a string.

`Html.escape` is what keeps a page from running what a visitor typed into it. It must not become wrong in any case, however rare.

## Hypothesis and thresholds, written before anything was measured

Text that is built once, and not copied when nothing changes in it, makes programs that write pages faster.

1. `page` is at least **1.25×** faster, and one other of the eight programs of experiment 51 at least **1.1×**.
2. None of the eight and none of the suite in `benchmarks/` is slower than **1.02×**.
3. Results, errors and their lines are equal to `main` for at least **2,000** generated programs that mix chains of `+` with texts, numbers, lists, calls that fail and calls that change a variable, also in the arms of a `match`, inside templates and in calls on the right of a `+`.
4. `Html.escape` gives the same as the five calls of `replace` for **100,000** random texts. Each of the five characters has a test in every position, also between characters of two, three and four bytes.
5. Building a text by appending to it stays linear.

What I expect: `page` passes. The second program is open, since `slugs` and `handler` use neither of the two much, and `table` depends on the third place.

## What was found before building

**`out = out + a + b` was not in place.** The plan said that appending in place had to stay as it is. For `out = out + a` it was. With a second part the first `+` found the text in the variable and on the stack, so it had two owners and was copied, once a turn. A loop that builds a page from three parts a line was quadratic. So the change has to make this linear, not only keep it so.

**`Html.escape` is the only function of the library written as a row of text built-ins.** Every other function that takes text apart or puts it together, such as the headers, cookies, tokens and patterns of paths, is written in Rust already. The library has nothing of its own for CSV or for the parts of a URL.

**`split` and `lines`: the ceiling.** `split.rs` cuts the lines of `table` and the titles of `slugs`, nanoseconds for one part, the median of 15 rounds:

| | lines of `table` | titles of `slugs` |
|---|---|---|
| look for the separator as `split` does | 5.1 | 3.8 |
| look for it byte by byte | 1.9 | 1.8 |
| the same as the first, and make a string of each part | 32.4 | 34.2 |

A faster search saves 3 ns for each of the 1.4 million parts of `table`, about 4% of its time. The other 27 ns are the two blocks of memory a string takes and gives back. There are three ways to save those:

- a part that points into its line. It would be a second form of a string, which every place that reads one would have to know, far more than 80 lines, and one short part would keep its whole line alive;
- a string in one block, which experiment 41 built and refused: 1.08× at most;
- blocks that are quicker to get. That is experiment 49, an allocator of our own, and it helps every string and not only these.

So nothing was built for `split`.

## What was built

**`Html.escape` is a built-in.** It goes over the bytes once and copies what lies between two of the five characters. All five are one byte and never part of a longer character, so a byte is enough to find them. A text with none of them is given back as it is, without a copy. `trim` and `replace` do the same now when they change nothing, which is where `slugs` gains.

**A chain of `+` that is certain to be text is built like a template.** The compiler knows no types. It looks for the first operand that is a string literal or a template, since from there on every `+` either joins text or fails. The operands still run from left to right, and each is checked before the next one runs. A template later in the chain runs its parts before its `+` can fail, so that `+` is left as it was and the building starts after it.

**`x = x + a + b` joins the parts first and then appends to `x` in place.** This needs no literal in the chain: whether it is text is seen when it runs, and numbers are added as before. A local is read where it lies, unless one of the operands assigns to it. A global can be changed by any call among the operands, so it is read first and kept.

In a first version a local was read first as well. Sums of numbers written this way took 1.6× as many cycles, so it was changed. They now carry out 4% fewer instructions than before when the parts are fields, and 6% more when all are plain locals. The first version also had the work with text inside the loop of the interpreter, which gave `words` and `inventory` 1.5% more instructions though they use none of it. It is in functions of its own now, and they carry out as many as before.

## Results

Milliseconds with start-up, the median of nine rounds and the range. `again` is a copy of `main`. A ratio above 1 is faster than `main`.

| | `main` | again | now | again | now |
|---|---|---|---|---|---|
| page | 109.3 (107.0 to 111.4) | 110.6 (106.1 to 116.9) | 38.4 (37.1 to 39.8) | 0.99× | **2.84×** |
| slugs | 79.3 (75.7 to 82.4) | 76.7 (73.6 to 80.1) | 69.8 (66.7 to 73.1) | 1.03× | 1.14× |
| table | 116.5 (112.0 to 120.7) | 115.1 (109.5 to 119.2) | 117.7 (105.9 to 122.2) | 1.01× | 0.99× |
| words | 171.7 (169.6 to 174.9) | 171.6 (170.1 to 175.8) | 175.3 (172.6 to 180.1) | 1.00× | 0.98× |
| json | 79.4 (77.6 to 82.6) | 78.8 (77.0 to 80.0) | 78.9 (77.0 to 81.5) | 1.01× | 1.01× |
| inventory | 183.8 (181.9 to 185.4) | 182.9 (181.1 to 189.9) | 182.8 (180.2 to 186.0) | 1.01× | 1.01× |
| tree | 188.1 (186.3 to 194.5) | 189.6 (187.4 to 193.0) | 188.6 (186.9 to 193.9) | 0.99× | 1.00× |
| handler | 103.2 (101.6 to 104.6) | 101.9 (99.6 to 105.1) | 94.1 (92.7 to 96.2) | 1.01× | 1.10× |

The same again after the branch had been joined with `main` at 96758c2, both built anew:

| | `main` | again | now | again | now |
|---|---|---|---|---|---|
| page | 109.3 (107.3 to 117.4) | 110.9 (104.5 to 116.3) | 39.0 (37.0 to 39.6) | 0.98× | 2.80× |
| slugs | 74.2 (72.7 to 80.7) | 76.5 (69.4 to 81.7) | 69.2 (66.8 to 73.7) | 0.97× | 1.07× |
| table | 109.3 (105.1 to 113.0) | 108.7 (105.9 to 115.6) | 109.4 (105.3 to 112.0) | 1.01× | 1.00× |
| words | 174.5 (172.3 to 177.2) | 174.2 (171.5 to 182.0) | 171.7 (169.6 to 175.7) | 1.00× | 1.02× |
| json | 78.1 (76.8 to 81.7) | 78.8 (74.4 to 82.3) | 79.2 (77.2 to 81.5) | 0.99× | 0.99× |
| inventory | 183.5 (180.9 to 222.5) | 181.2 (180.4 to 200.0) | 182.8 (180.0 to 186.2) | 1.01× | 1.00× |
| tree | 186.2 (185.0 to 192.1) | 185.9 (184.4 to 187.6) | 189.0 (185.5 to 194.3) | 1.00× | 0.99× |
| handler | 102.5 (100.9 to 103.8) | 102.9 (100.8 to 104.7) | 95.8 (94.3 to 97.8) | 1.00× | 1.07× |

So `page` is settled. `slugs` and `handler` are faster in both runs, but only the first run reaches 1.1×. Counting agrees with something between: `slugs` carries out 9% fewer instructions and `handler` 7% fewer. The second half of the first threshold is taken as missed.

`page` gains far more than the 39% experiment 51 gave as the most. That was the share of making and freeing text. The five searches through every text were another 20%, and they are gone too. Counted instead of timed, `page` carries out 1,050 million instructions where it took 3,020, `slugs` 1,830 for 2,010 and `handler` 2,210 for 2,390.

A text that grows by several parts a turn, in milliseconds:

| | turns | `main` | now |
|---|---|---|---|
| `out = out + a + b` | 160,000 | 697 (696 to 708) | 7 (7 to 7) |
| | 320,000 | 4,456 (4,367 to 4,984) | 10 (10 to 11) |
| `out = out + a + ","` | 160,000 | 816 (749 to 842) | 7 (7 to 7) |
| | 320,000 | 4,835 (4,518 to 4,889) | 10 (10 to 11) |
| `out = out + "<li>" + same(a) + "</li>"` | 160,000 | 4,330 (4,274 to 4,355) | 8 (8 to 9) |
| | 320,000 | 20,824 (one run) | 14 (one run) |

The suite, nine rounds:

| | `main` | again | now | again | now |
|---|---|---|---|---|---|
| fib | 19.1 (18.5 to 19.4) | 19.1 (18.8 to 21.0) | 19.0 (18.9 to 19.5) | 1.00× | 1.01× |
| fib_iterative | 13.5 (13.2 to 14.5) | 13.5 (13.3 to 13.6) | 13.5 (13.3 to 13.8) | 1.00× | 1.00× |
| loop | 22.3 (21.5 to 23.5) | 22.5 (21.5 to 22.9) | 22.3 (20.9 to 23.0) | 0.99× | 1.00× |
| nested_loops | 5.9 (5.7 to 6.2) | 6.0 (5.9 to 6.1) | 6.1 (5.8 to 6.2) | 0.98× | 0.97× |
| sieve | 15.1 (14.9 to 15.5) | 15.1 (14.9 to 15.5) | 15.3 (15.0 to 15.5) | 1.00× | 0.99× |
| matrix | 6.6 (6.4 to 6.7) | 6.6 (6.3 to 6.8) | 6.5 (6.3 to 6.8) | 1.00× | 1.00× |
| mandelbrot | 4.7 (4.6 to 5.0) | 4.8 (4.4 to 5.0) | 4.8 (4.7 to 5.1) | 1.00× | 0.99× |
| lists | 12.3 (12.2 to 12.5) | 12.3 (12.0 to 12.5) | 12.4 (12.2 to 12.5) | 1.00× | 1.00× |
| list_index | 6.8 (6.7 to 7.0) | 6.8 (6.6 to 6.8) | 6.8 (6.6 to 6.9) | 1.01× | 1.01× |
| records | 5.6 (5.5 to 5.8) | 5.6 (5.4 to 5.7) | 5.6 (5.3 to 5.8) | 1.00× | 0.99× |
| struct_list | 4.8 (4.6 to 4.9) | 4.7 (4.6 to 4.9) | 4.8 (4.5 to 5.0) | 1.02× | 1.00× |
| strings | 24.9 (24.1 to 25.7) | 25.1 (24.5 to 25.7) | 25.1 (24.8 to 26.0) | 0.99× | 0.99× |
| calls | 5.6 (5.2 to 6.1) | 5.7 (5.3 to 6.6) | 5.6 (5.4 to 6.0) | 0.98× | 1.00× |
| closures | 18.2 (18.0 to 18.6) | 18.3 (17.9 to 18.7) | 18.3 (18.1 to 18.6) | 1.00× | 1.00× |
| locals | 9.9 (9.8 to 10.0) | 9.8 (9.2 to 10.1) | 9.8 (9.1 to 9.9) | 1.01× | 1.01× |
| globals | 8.0 (7.2 to 14.6) | 8.0 (7.5 to 9.1) | 7.8 (7.4 to 9.0) | 1.01× | 1.04× |
| record_access | 9.7 (9.1 to 10.0) | 9.7 (9.5 to 10.2) | 9.8 (9.5 to 10.0) | 1.00× | 0.99× |
| struct_access | 9.0 (8.9 to 9.2) | 9.1 (8.9 to 9.6) | 9.0 (8.8 to 9.4) | 0.99× | 1.00× |
| parallel | 43.7 (42.3 to 44.4) | 44.0 (41.9 to 44.3) | 43.8 (42.6 to 44.4) | 0.99× | 1.00× |
| empty | 2.7 (2.5 to 2.8) | 2.6 (2.5 to 2.8) | 2.7 (2.5 to 2.8) | 1.02× | 1.00× |
| **median** | | | | 1.00× | 1.00× |

**Two programs are over 1.02 by the letter**, `nested_loops` here and `words` above, and both were looked at again without a clock, over 21 runs each. `words`, among the eight, took 1.021 times as long in the first run and 0.98 times in the second. Both builds carry out 4,088 million instructions, and the new one takes 1.1% more cycles. `nested_loops` took 6.1 ms for 5.9, and the copy of `main` 6.0; the instructions are the same 37.0 million and the cycles 11.0 for 10.9. It runs in native code, which was not touched.

## The same answers

`generate.py` writes programs full of chains of `+`. Their operands are texts, numbers, lists, records and `none`; calls that print, that fail, and that change the variable that is being added to; `match` with arms that bind names; blocks that assign; templates, and chains inside all of these. They assign to locals, globals and captured variables, also in tasks. `compare.py` runs each with two builds and compares what they print, their errors with the line, and the code they end with.

- **13 of 6,198 programs differ, all in one message.** `Html.escape` of a number was `number has no method 'replace'`, about a method the program never called. It is `escape needs a string, got number` now, at the same line, with code K402 for K206. So the third threshold is missed by the letter, and on purpose. The generator was not changed to avoid it.
- About a third of the programs run to their end, and the others end in some 40 kinds of errors.
- Two seeds, 6871 and 10852, multiply a text until the memory is gone, with both builds. They were left out.
- 1,700 programs of experiment 55's generator printed 325,000 lines, and none differs.

`Html.escape` was compared with the five `replace`s on 100,000 random texts, on all 11,111 texts of up to four characters out of ten, which are the five and others of one to four bytes, and with each of the five at each of 70 places between characters of each length. These are tests of the library, run with the others.

**Eleven wrong versions** were built, each with one fault put in:

| Fault | Found by the tests |
|---|---|
| a local is read late though an operand assigns to it | yes |
| a value that waits on the stack is not counted, in a chain | yes |
| the same in `x = x + a + b` | **only after they were mended** |
| the same for a global kept under the parts | **only after they were mended** |
| a template that comes second is run after the check instead of before | yes |
| a chain without a literal is taken for text | yes |
| a global is read after the operands | yes |
| an operand that is not text is left out without an error | yes |
| a shared text is appended to as if it had one owner | yes |
| `'` is not escaped | yes |
| a single character after the last escaped one is lost | yes |

The third and fourth got through because a `match` that looks one slot too low found the very value it was to bind. The tests now use arms that are chosen by a literal.

## Machine and commands

| | |
|---|---|
| date | 2026-12-24 |
| base | `main` at e227fe0 for the first run, the suite and 2,500 programs; at 96758c2 for the second run and 2,500 more; at 7fad918, where the branch now stands, for the last 1,198 |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/58-text-built-once
python3 experiments/55-four-faults-of-the-interpreter/measure.py programs 9 <khipu of main> <khipu of the branch>
python3 experiments/55-four-faults-of-the-interpreter/measure.py suite 9 <khipu of main> <khipu of the branch>
python3 $E/appends.py 3 <khipu of main> <khipu of the branch>
python3 $E/compare.py <khipu of main> <khipu of the branch> 1000 2500
rustc --edition 2024 -O -C codegen-units=1 -C panic=abort -o split $E/split.rs && ./split
```

A lock kept other work off the machine while times were taken.

## Limits

- `x = x + a + b` stays quadratic when `x` is captured by an inner function, or when one of the operands assigns to it, as `x = x + a` is for a captured variable.
- A chain with no literal and no template that is not assigned to its first operand, such as `a + b + c`, is compiled as before.
- A text built from a chain keeps a little room at its end, as one from a template does. How much memory this takes in a program that keeps many was not measured.
- `page` is the best case there is: little else than text that is escaped and joined.
