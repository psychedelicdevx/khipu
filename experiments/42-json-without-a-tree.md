# Experiment 42 — JSON is read straight into values and written straight out of them

## Context

Experiment 41 looked at where the memory of programs with many strings goes and saw something beside strings: `Json.parse` makes the whole document twice. `serde_json` first reads the text into a tree of its own, where an object is a B-tree of names, each name a string of its own, and `from_json` in `src/http.rs` then walks that tree and makes the Khipu values. `Json.stringify` is the same in the other direction: `to_json` copies every value and every name into such a tree, and the tree is then written out as text.

On the way three more copies are made. `Json.parse` copies its source before it reads it. Each string is copied from the tree into the value. Each record gets its own copy of its names, so a list of 2,000 records with five fields holds 10,000 names, though there are five.

A value that is made as the text is read needs none of this.

What may not change is what a program sees. A record read from JSON has its fields in alphabetical order, because the tree's B-tree puts them so, and `reference/stdlib/json.md` promises it. A name given twice counts once, with its last value. Numbers are read as `serde_json` reads them, which is not always the nearest float, and written as it writes them. The errors carry its words with a line and a column. And both calls charge for their work, which `costs` contracts count.

**What is already there.** `serde_json` can hand the parts of a document to a visitor as it reads them, but a visitor implements a trait of the crate `serde`, or `serde_core`. That crate is in `Cargo.lock`, below `serde_json`, and not in `Cargo.toml`, and `serde_json` does not pass the trait on. Naming it would be a new line under `[dependencies]`, which this experiment does not allow itself. So the walk over the text, which is brackets, commas, names and blanks, is Khipu's own, and everything with a rule in it is still asked of `serde_json`, a piece at a time: a number that is not a short whole one, a string with a backslash, and, for a text that is wrong in any way, the whole text again for the exact error.

## Hypothesis and thresholds, written before anything was measured

Without the tree, both calls take much less time, and the only memory they need is that of the result.

Five documents of different kinds, written by `documents.py`:

| Document | What it is |
|---|---|
| `records` | a list of 20,000 records with five short fields, one of them a list |
| `deep` | 400 records nested 100 levels deep |
| `strings` | 500 strings of about 4 KB, one in five with characters that need a backslash, one in five not ASCII |
| `numbers` | 200 lists of 1,000 numbers, half whole and half with a fraction |
| `body` | one request body of about 200 bytes with a nested record |

The change is **kept** if all of these hold, for parsing and for writing each on its own:

1. **Time.** A Khipu program that makes the call many times takes at least **1.5× less** time, as the median of the five documents.
2. **Memory.** The most bytes the call holds at once, above what was there before it and above the finished value, falls by at least **40%**, as the median of the five. Counted by an allocator that counts, so exactly. For both builds the finished value is the smaller of the two, so that a build does not look better by leaving unused room in its result.
3. **No document is worse.** None of the five takes more time beyond its spread, or more memory, in either direction.
4. **Nothing else is worse.** `/json` and `/hello` of `benchmarks/http/server.kp` do not serve fewer requests, and no benchmark of `benchmarks/suite.json` is slower, beyond the spread: the ranges do not overlap, or the median is more than 3% worse in two runs of the comparison.
5. **Nothing a program can see changes.** On at least 10,000 generated documents each way, valid and broken, the build and `main` give the same values in the same order, the same text, the same errors and the same charge.

If only one direction passes, only that one is kept.

What I expect: writing gains more than parsing, since the values have to be allocated either way. Long strings gain least in time, since copying bytes is cheap. The body is the risk: with so little text, anything prepared before the first byte costs more than it saves.
