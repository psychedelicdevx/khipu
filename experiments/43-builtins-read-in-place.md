# Experiment 43 — a built-in reads its arguments in place

**Verdict: yes, on all four lines. The change is in `src/`.**

| | Asked for | Found, two runs |
|---|---|---|
| the 73 of 84 cases that copy without need, small argument, median | at least 1.2× faster | **1.55×** and **1.61×** |
| the same, large argument | at least 1.2× faster | **1.40×** and **1.44×** |
| one of four text programs | at least 1.05× faster | `page` **1.37×** and 1.35×, `slugs` 1.33× and 1.34×, `table` 1.16× and 1.14×; `words` 1.00× and 0.99× |
| slower beyond its spread in both runs | none | none of 84 cases at two sizes, 7 programs of experiment 28 and 20 of the suite |
| calls that answer or charge differently | none of 10,000 | none of 24,000, nor of 2,000 programs |

- **Most of the gain is in calls that look at little.** `text.starts_with(part)` copied the whole text to compare its start, and `list.slice(1, 5)` the whole list to take four items. These no longer depend on the size of what they are given.
- **`text[i]` made a list of all characters** to give back one. It now walks to the one it is asked for, 25× faster at the end of 64 KB, and `tokens`, which reads a text by index, is 6.3× faster. It still grows with the index, for ASCII too.
- **Making many small strings costs what it did.** `split`, `chars` and `lines` of a long text spend their time in the two blocks of each part, so `words` gains nothing.

## Context

Experiment 41 put a string in one block and found, on the way, that a built-in such as `split`, `lower` or `replace` copies each string argument before it reads it. `expect_text` in `src/value.rs` gives back a `String` of its own, and most built-ins need only a look. `items` in `src/stdlib.rs` does the same to a list: `xs.contains(3)` first makes a second list, and `xs.sum()` a third.

Other copies are of results. `upper` makes the new text, and `Value::str` copies it into another block. `File.read` reads a file and then copies all of it.

Each is small and none is hard to take away. This experiment asks how many there are, what they cost, and what is left when they are gone.

What a call charges is the count of work that `khipu test` compares with a function's `costs`. It is not a measure of time, and it stays as it is, also where the work behind it is gone.

`Json.parse`, `Json.stringify`, `to_json` and `from_json` are left to another experiment.

## Hypothesis and thresholds, written before anything was measured

A built-in that reads its arguments where they are, makes its result once and gives it over makes fewer allocations and takes less time, by more than the noise, and programs that work with text gain with it.

**The audit.** `audit.rs` calls every built-in and library function on strings, lists, bytes and records on a small argument, 16 characters or 8 items, and a large one, 65,536 characters or 10,000 items. It counts the allocations of one call and takes its time. Beside them stands the least: a string or a list that is made costs two allocations, the block with the counts and the block with the contents, and a call that answers with a number or a bool costs none. A built-in *copies without need* if on `main` it makes more allocations than that, on either size. The room a list grows through when its length cannot be known is not counted as need.

The change is **kept** if all of these hold:

1. **Built-ins.** Over the built-ins that copy without need on `main`, the median is at least **1.2×** faster on the small argument, and at least **1.2×** on the large.
2. **Programs.** At least one of these four is at least **1.05×** faster: `words` from experiment 28, `table` (reads lines of comma-separated values and adds them up by group), `page` (escapes rows for HTML and joins them), `slugs` (titles to lower case, with characters replaced, split and joined). None of them indexes into text or slices it, so a call that was quadratic cannot carry the line.
3. **Nothing slower.** No program of the suite in `benchmarks/`, none of the eight of experiment 28, and no case of the audit is slower beyond its spread: the median is above the slowest run of `main`, in two runs of the comparison.
4. **Nothing different.** At least 10,000 generated calls give the same result, the same message and the same charge in both builds.

Beside this, every call whose time grows faster than its input is reported with a program that shows it. One is known: `text[i]`. `tokens`, which walks a text by its index, is measured for it and does not count for the second line.

What I expect: the first line passes by far on the large argument and less clearly on the small, where a call spends its time in the allocator for the result. The second passes on `page`.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at 7c3e072 |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/43-builtins-read-in-place
cp $E/audit.rs $E/same.rs examples/ && cargo build --release --example audit --example same
python3 $E/measure.py audit 7 audit-main,audit-again,audit-new 16:8 65536:10000
python3 $E/measure.py programs 9 main,again,new experiments/28-eight-byte-values/words.kp $E/table.kp $E/page.kp $E/slugs.kp $E/tokens.kp
python3 $E/measure.py suite 7 main,again,new
python3 $E/growth.py 3 main,new
./same-main 12000 1000 1 > a && ./same-new 12000 1000 1 > b && cmp a b
rustc --edition 2024 -C opt-level=3 -C codegen-units=1 $E/ascii.rs && ./ascii
```

`again` is a copy of `main`, which shows how far two equal builds lie apart. The median of its ratios over the 73 cases was between 0.99 and 1.03, but single cases of the audit went from 0.77 to 1.23, so less than about 1.05× in one row means nothing, and in a large case that copies memory less than 1.25×. The builds take turns and one round before the first is not counted. Other work shared the machine between the runs but was kept off it by a lock while they ran. The sizes of `table`, `page` and `tokens` were raised once, before two builds were compared, so that each takes about 150 ms.

A first build was measured before this one. In it `contains` and `index_of` on numbers still compared each through the general path and gained 1.16× on 10,000, and `sorted` on numbers was 5% and 12% slower than `main` with the same work, by how the compiler had laid out the comparison. Numbers are now compared as numbers, and one `#[inline]` brought `sorted` back. `json` of experiment 28 was at 0.94× in it, with `main` against itself at 0.97×; it did not repeat. Its other results were close to those below.

## The audit

Allocations of one call and nanoseconds, first of the two runs. *Least* is what the result itself takes. Large is 65,536 characters or 10,000 items.

Small, 16 characters or 8 items:

| | Least | `main` | now | `main`, ns | now, ns | |
|---|---|---|---|---|---|---|
| `starts_with` | 0 | 2 | 0 | 33.7 | 4.9 | 6.9× |
| `contains`, text | 0 | 1 | 0 | 43.0 | 34.5 | 1.25× |
| `upper` | 2 | 4 | 2 | 54.4 | 29.9 | 1.8× |
| `trim` | 2 | 3 | 2 | 39.6 | 29.2 | 1.4× |
| `replace`, found | 2 | 6 | 2 | 75.2 | 29.9 | 2.5× |
| `replace`, the text grows | 2 | 7 | 4 | 118.6 | 80.4 | 1.5× |
| `slice`, text | 2 | 6 | 2 | 122.8 | 32.5 | 3.8× |
| `text[i]` | 2 | 6 | 2 | 118.2 | 38.0 | 3.1× |
| `split` by a comma | 6 | 8 | 6 | 127.6 | 96.4 | 1.3× |
| `chars` | 34 | 37 | 36 | 517.8 | 521.7 | 1.0× |
| `Math.sqrt` where it is not compiled | 0 | 1 | 0 | 16.9 | 3.5 | 4.8× |
| `sum` | 0 | 3 | 0 | 84.7 | 5.4 | 16× |
| `contains`, numbers | 0 | 1 | 0 | 50.2 | 6.4 | 7.8× |
| `concat`, numbers | 2 | 5 | 2 | 130.2 | 36.4 | 3.6× |
| `join`, strings | 2 | 14 | 6 | 301.7 | 166.5 | 1.8× |
| a list of records as text | 2 | 71 | 7 | 1,710 | 667 | 2.6× |
| `Html.escape`, nothing to escape | 2 | 30 | 10 | 673 | 404 | 1.7× |

Large:

| | Least | `main` | now | `main`, µs | now, µs | |
|---|---|---|---|---|---|---|
| `starts_with` | 0 | 2 | 0 | 0.96 | 0.005 | 176× |
| `contains`, text, not there | 0 | 1 | 0 | 1.75 | 1.74 | 1.0× |
| `upper` | 2 | 4 | 2 | 4.14 | 1.75 | 2.4× |
| `upper`, not ASCII | 2 | 4 | 2 | 65.5 | 63.0 | 1.0× |
| `replace`, found | 2 | 6 | 2 | 3.21 | 0.89 | 3.6× |
| `slice`, text, first 8 | 2 | 6 | 2 | 24.1 | 0.034 | 717× |
| `slice`, text, last 8 | 2 | 6 | 2 | 24.2 | 2.89 | 8.4× |
| `text[i]`, last | 2 | 6 | 2 | 23.6 | 0.94 | 25× |
| `split` by a comma | 5,046 | 5,058 | 5,056 | 83.5 | 81.2 | 1.0× |
| `chars` | 131,074 | 131,077 | 131,076 | 1,595 | 1,612 | 1.0× |
| `slice`, strings, 4 of 10,000 | 2 | 3 | 2 | 27.4 | 0.043 | 636× |
| `contains`, strings, the first | 0 | 1 | 0 | 30.1 | 0.011 | 2,807× |
| `contains`, strings, not there | 0 | 1 | 0 | 49.7 | 41.7 | 1.2× |
| `contains`, numbers, not there | 0 | 1 | 0 | 37.2 | 2.4 | 16× |
| `sum` | 0 | 14 | 0 | 47.1 | 4.9 | 9.6× |
| `concat`, numbers | 2 | 5 | 2 | 51.2 | 1.9 | 27× |
| `sorted`, numbers | 2 | 4 | 4 | 319 | 299 | 1.07× |
| `sorted`, strings | 2 | 3 | 3 | 648 | 636 | 1.02× |
| `join`, strings | 2 | 10,006 | 17 | 251 | 58.7 | 4.3× |
| a list of records as text | 2 | 80,007 | 17 | 2,019 | 627 | 3.2× |
| `bytes(list)` | 2 | 13 | 2 | 31.1 | 23.7 | 1.3× |

11 of the 84 cases had nothing to take away on either size: `len`, `first`, `last`, `push` with `pop`, `insert` with `remove`, `keys`, `match_path`, `bytes.slice`, `bytes.to_string` and `reversed` on strings. The last was still 1.2× faster, since it is copied in order once.

Of the 73, these still make more than the least:

- **`split`, `lines` and `chars`** grow the list of parts, since its length is not known. Counting first would be a second pass to save about ten allocations in thousands.
- **`join` and values shown as text** grow one buffer.
- **`sorted` and `sort_by`** need room to sort in.
- **`print`** makes a string of each value and joins them. The system call takes 0.7 µs whatever is saved before it, so it was left.
- **`map`, `filter`, `find` and the others that take a function** are written in Khipu. They make one or two small blocks a call, and what they cost is the calls.

## What was changed

- **`expect_text` lends the text**, and `items` in `src/stdlib.rs` the list. This is most of it: the compiler then pointed at every caller. The few places that do need one, such as the address a WebSocket thread keeps, now say so.
- **A finished `String` is handed over** with `Value::text` instead of copied with `Value::str`. `replace` and `join` give back the room they did not use, as the copy did. Without that, `keep`, which keeps such results, took 4% more memory; with it, 29.3 MB against 29.4.
- **Lists of numbers are read as numbers** in `sum`, `min`, `max`, `contains`, `index_of`, `slice`, `concat` and `reversed`.
- **`text[i]` and `text.slice`** walk to the character. The length is counted only for a position from the end, or for a message.
- **A list, record, struct or enum value shows its parts straight into the text** it is part of, where each level made a string of every part and joined them.

There is no new `unsafe`. It is 73 lines more, not fewer, without the tests.

**The charge** is the same in every call, also where the work is gone: `list.slice` charges the whole list and reads four items. So `costs` in the library still hold. That kept one thing out. Sorting numbers as numbers makes the same comparisons as today up to 500,000 of them, and other ones above, because the sort of the standard library takes its room by the bytes of an item. The charge counts comparisons, so `sorted` still sorts values.

`same.rs` makes the calls: 55 built-ins in 60 shapes of arguments, with empty and long text, text of several bytes a character, matches that overlap, negative, fractional and infinite numbers, lists in all four forms and lists that hold themselves, and one argument in 14 of any type at all. It prints the result, its form, the charge and the arguments after the call, and about 7,500 of the 26,000 end in an error. `Cookie.set` and `Log.level` only ever failed there; the tests of the repository cover them. The charges and the edges are pinned by a test in `src/stdlib/tests.rs` as well.

## Programs

Milliseconds, first of the two runs, start-up included:

| | `main` | `main` again | now | | second run |
|---|---|---|---|---|---|
| `words` | 196.0 (190.9–205.2) | 1.00× | 196.7 (190.9–212.5) | 1.00× | 0.99× |
| `table` | 169.2 (164.9–171.9) | 1.01× | 146.2 (143.0–169.2) | **1.16×** | 1.14× |
| `page` | 203.7 (200.1–208.2) | 1.01× | 148.1 (145.8–151.6) | **1.37×** | 1.35× |
| `slugs` | 143.8 (132.3–328.6) | 1.01× | 108.0 (100.6–187.3) | **1.33×** | 1.34× |
| `tokens`, not counted | 159.1 (157.5–165.4) | 1.00× | 25.3 (24.8–26.1) | 6.3× | 6.6× |

The seven other programs of experiment 28 and the 20 of the suite lie between 0.94× and 1.05×, but for `globals`, 0.84× in one run and 1.02× in the other. It calls no built-in in its loop, and `main` against itself was at 0.90× there. In the audit `bytes.slice`, whose code did not change, did the same: 0.65× and 0.92×, with `main` against itself at 0.77× and 0.85×. `find` and `any` on 10,000 items were at 0.97× to 0.99× in both, inside the spread of `main`; they are written in Khipu and were not touched. No case and no program was beyond its spread in both runs.

## What grows faster than its input

`growth.py` runs a loop of N calls on a text or list of N, at three sizes, each twice the one before. Milliseconds, and what the last doubling multiplied the time by:

| | N at first | `main` | | now | |
|---|---|---|---|---|---|
| walk `text[i]`, ASCII | 10,000 | 42 / 152 / 599 | 3.9 | 2.7 / 4.9 / 14.7 | 3.0 |
| walk `text[i]`, not ASCII | 10,000 | 42 / 155 / 614 | 4.0 | 2.4 / 5.0 / 15.4 | 3.1 |
| walk `text.slice(i, i + 1)` | 10,000 | 43 / 152 / 599 | 3.9 | 3.2 / 6.1 / 17.5 | 2.9 |
| `text[0]` | 10,000 | 39 / 148 / 597 | 4.0 | 1.2 / 1.4 / 2.3 | 1.7 |
| `text.starts_with(...)` | 40,000 | 25 / 63 / 343 | 5.4 | 2.6 / 4.5 / 8.0 | 1.8 |
| `list.slice(0, 1)` | 5,000 | 67 / 260 / 1,052 | 4.1 | 2.3 / 2.6 / 4.4 | 1.7 |
| `list.contains(first)` | 5,000 | 68 / 253 / 1,092 | 4.3 | 1.9 / 2.4 / 3.7 | 1.5 |
| `len(text)` | 40,000 | 48 / 189 / 770 | 4.1 | 49 / 192 / 758 | 3.9 |
| `list.remove(0)` | 40,000 | 174 / 700 / 2,913 | 4.2 | 187 / 814 / 2,876 | 3.5 |
| `a == b`, 20 times, records of N fields | 1,000 | 16 / 39 / 187 | 4.8 | 16 / 40 / 192 | 4.8 |

- **`text[i]` was O(n) for all text**, ASCII or not, and took the same time for the first character as for the last. Now it is O(i), and a walk by index is still quadratic, 40 times cheaper at 40,000 characters.
- **`len(text)`** counts the characters each time. A program that writes `while i < len(text)` pays it on every turn.
- **`list.remove(0)`** moves every item that follows. That is what a list is, and the reference says so with its `costs`.
- **Comparing two records looks up each field by name**, so a record of N fields costs N². It is the only one here where a single call grows faster than its input. Records with thousands of fields come from JSON. Not changed: `==` is not a built-in. Comparing the names at the same place first would make it linear for two records made in the same order.

**A cheap test for ASCII does not remove it.** Nanoseconds for one character of a text of 65,540, walking to it, testing the whole text first, or testing the text up to it (`ascii.rs`):

| | Index | Walk | Test all | Test up to it |
|---|---|---|---|---|
| ASCII | 15 | 13 | 496 | 1 |
| | 1,000 | 18 | 376 | 8 |
| | 10,000 | 157 | 348 | 54 |
| | 60,000 | 812 | 324 | 304 |
| not ASCII, from the third character | 1,000 | 44 | 47 | 42 |
| | 60,000 | 859 | 851 | 848 |

This ran once, and *test all*, which does not depend on the index, went from 784 down to 324 during it, so only the large differences count. The test reads the text too. Testing all of it is slower than walking for most positions. Testing only up to the character is up to three times faster than walking and grows the same way. It would be five lines more in a call that is now under 1 µs for 64 KB, so it was left out.

## What this does not show

- One machine, and one allocator. The gain is mostly allocations not made, so another allocator gives other numbers.
- The four programs were written for this experiment, or for one like it.
- The database, Redis and the HTTP client read their arguments in place too. They were tested by the repository's tests and not timed.

## What would come next

- A string that knows whether it is ASCII, or how many characters it has, would make `text[i]`, `text.slice` and `len(text)` cost the same everywhere in it. It needs a place in the string for that, which is the block experiment 41 tried and did not keep.
- `==` on records with the same names in the same order.
