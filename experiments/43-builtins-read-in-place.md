# Experiment 43 — a built-in reads its arguments in place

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
