# Experiment 42 — JSON is read straight into values and written straight out of them

**Verdict: yes, for parsing and for writing. The change is in `src/`.**

| | Asked for | Parsing | Writing |
|---|---|---|---|
| time, median of five documents | at least 1.5× less | **1.55×** | **1.74×** |
| bytes held above the result, median | at least 40% fewer | **−93%** | **−99.97%** |
| a document that takes more time beyond its spread, or more memory | none | none | none |
| `/json`, `/hello` and the suite, beyond the spread | not worse | not worse | not worse |
| generated documents that give another answer | none of 10,000 | none of 16,000 | none of 12,000 |

- **Records gain most.** A list of records is read 2.4× faster and written 3.6× faster, nested ones 2.8× and 4.6×, and the `json` program of experiment 28 runs 2.75× faster. Records with the same names now share one copy of them.
- **Parsing passes by little.** The median is the document of numbers, and in the round before the last it was 1.52×. Long strings gain nothing in time, and a request body of 200 bytes is read 1.24× faster and holds 4% less.
- **No new dependency and no `unsafe`.** `serde_json` still does strings, long numbers and the text of every error.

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

## Machine and commands

| | |
|---|---|
| dates | 2026-12-23 and 2026-12-24 |
| base | `main` at 04e5589 |
| cpu, os | Apple M5, macOS 27.2 |

```
E=experiments/42-json-without-a-tree
python3 $E/documents.py documents
python3 $E/generate.py generated.txt 8000 1        # and with seed 2
cp $E/calls.rs examples/ && cargo build --release --example calls
calls read generated.txt                           # and compare the output with that of main
calls made 9 12000
calls peak documents/records.json ...
python3 $E/measure.py documents 7 base,new,again documents
python3 $E/measure.py programs 5 base,new experiments/28-eight-byte-values/json.kp
python3 $E/measure.py pages 5 base,new
python3 $E/measure.py suite 5 base,new,again
```

`base` is `main`, `new` is this change, and `again` is a copy of `base`, to show what the machine does by itself. The builds take turns, and each round starts with another one. Other work ran on the machine between the measurements but not during them; the load before it can still be seen in some ranges.

## What was built

`src/http/json.rs`, which is now all of `Json`: about 370 lines, no `unsafe`, no new dependency.

**The reader** walks the text once and keeps two stacks, one for names and one for values. When a list or an object closes, its part of the stack becomes the finished value, in one allocation of exactly the right size. A record's names are compared with those of the last eight kinds of record it has met. If they are the same in the same order, the new record gets the same shape, and nothing is allocated for its names. Otherwise they are sorted once, and the order is kept for the next.

**The writer** walks the values and puts the text at the end of one buffer. The order in which a shape's names are written is worked out once for each shape.

**What is still `serde_json`'s.** Strings, in both directions. Numbers with an exponent or more than fifteen digits; up to fifteen, digits and power of ten are both exact as floats, so one division gives the nearest one. The text of every number written. And everything unusual: when the reader meets something it does not accept, or a name given twice, it gives up, and the text is read through the tree as before. When the writer meets something that cannot be written, `to_json` walks the value again and says what. So there is one place where errors are worded, and no second copy of its rules.

`Database` uses the same two functions for its JSON columns and parameters. `from_json` and `to_json` stay, for the cases above and for `Jwt`, `Session` and `Log`, which look into the tree or add to it.

## Results

Seven runs each, milliseconds, median and range. `body` is 80,000 calls, the others 12 to 60.

| Parsing | `main` | without the tree | | bytes above the result, `main` | without the tree | |
|---|---|---|---|---|---|---|
| `records` | 147.2 (142.4 to 153.5) | 61.4 (61.0 to 67.3) | **2.40×** | 7,960,168 | 524,584 | −93% |
| `deep` | 162.4 (159.6 to 171.6) | 58.1 (56.5 to 62.9) | **2.80×** | 22,189,848 | 14,432 | −99.9% |
| `strings` | 22.6 (22.1 to 23.4) | 21.5 (21.1 to 22.1) | 1.05× | 12,427 | 8,448 | −32% |
| `numbers` | 96.5 (95.7 to 97.3) | 62.5 (61.6 to 63.4) | **1.55×** | 4,955,336 | 45,712 | −99% |
| `body` | 85.7 (84.7 to 91.7) | 69.3 (64.6 to 72.3) | 1.24× | 641 | 616 | −4% |
| median | | | **1.55×** | | | **−93%** |

| Writing | `main` | without the tree | | bytes above the result, `main` | without the tree | |
|---|---|---|---|---|---|---|
| `records` | 105.8 (104.6 to 113.1) | 29.6 (29.2 to 29.7) | **3.57×** | 17,597,466 | 24,704 | −99.9% |
| `deep` | 125.0 (122.7 to 128.0) | 27.0 (26.0 to 27.4) | **4.64×** | 26,576,384 | 8,312 | −99.97% |
| `strings` | 47.7 (47.5 to 48.5) | 48.5 (48.1 to 48.9) | 0.98× | 2,141,338 | 0 | −100% |
| `numbers` | 118.6 (117.3 to 119.0) | 105.9 (105.8 to 106.6) | 1.12× | 6,561,792 | 0 | −100% |
| `body` | 62.0 (59.2 to 66.5) | 35.6 (34.7 to 38.0) | **1.74×** | 1,597 | 160 | −90% |
| median | | | **1.74×** | | | **−99.97%** |

The copy of `main` was between 0.96× and 1.01× in both tables.

What is kept after parsing also got smaller where records repeat: `records` holds 9.0 MB instead of 15.6, `deep` 3.8 instead of 9.9. The whole program that parses `records` peaks at 29.9 MB instead of 58.2, and the one that writes it at 20.1 instead of 57.8.

| Whole programs and pages | `main` | without the tree | |
|---|---|---|---|
| `json` of experiment 28, ms, five runs | 217.2 (215.6 to 220.3) | 79.0 (76.1 to 80.1) | **2.75×** |
| `/hello`, µs a request | 6.18 (6.12 to 6.27) | 6.15 (6.10 to 6.28) | 1.01× |
| `/json`, µs a request | 6.39 (6.36 to 6.48) | 6.48 (6.33 to 6.61) | 0.99× |

`/json` answers with a small record, and writing it is a small part of a request.

The 20 programs of the suite are between 0.98× and 1.03×, and every range overlaps that of `main`; the copy of `main` was between 0.96× and 1.04×.

**The same answers.** 16,000 generated documents, of which 4,912 are refused, and 12,000 generated values, of which 466 cannot be written, give the same output in both builds: values, order of the fields, texts, messages and charges. The tests of `src/http/json/tests.rs` repeat this on 6,000 of each against the way through the tree, and read back every n / d from 1 to 199.

## Rounds that lost

| Round | Parsing, median | Writing, median | What was wrong |
|---|---|---|---|
| 1. own scan of strings, `serde_json` for every number that is not short and whole | 1.21× | 1.66× | `strings` at 0.41×: a loop that looks at one byte at a time, where `serde_json` looks at eight |
| 2. strings by `serde_json`, short fractions by a division | 1.40× | 1.76× | no line under `main` any more, and still not 1.5× |
| 3. names, numbers and commas looked at once each | 1.49× | 1.79× | just short, on a machine that was not quiet |
| 4. up to fifteen digits instead of nineteen | 1.52× | 1.72× | time passes, but `body` holds 1,939 bytes at its peak where `main` holds 1,740 |
| 5. names are pieces of the text | 1.55× | 1.74× | nothing; this is the one that is kept |

Round 4 is owed to two changes of `main` in between. Experiment 43 took away the copy of the source, so the small document had less to win. And a number of 16 or 17 digits is now read exactly, for which nineteen digits and one division do not suffice; fifteen do.

Round 5 stores a name as the piece of the text between its quotes, 16 bytes instead of 24, and turns `\u0061` into `a` only when a record of a new kind is met or a name has a backslash in it. With the two lists that hold open names and values made a little smaller, `body` is at 1,715 bytes.

## What was found on the way

- **`Json.parse` did not give back every number that `Json.stringify` wrote.** 83 / 9 came back as 9.22222222222222, and of 960 decimals made at random 48 were off in the last place. `main` has since been changed, and both builds measured here read exactly.
- **Whole numbers from 9e15 on are written with a fraction**, `9000000000000000.0`, and 1e16 as `1e+16`. Both are valid JSON and read back as the same number, so it was kept.
- **`-0` is read as −0 and written as `0`.** Kept.
- **Messages say "a enum" and "a bytes"** when such a value cannot be written. Kept.

## What it costs

- **A wrong text is read twice**, once until the mistake and once through the tree, and so is a text with a name given twice. What that costs was not timed; it can be no more than one walk by the new reader on top of what `main` does.
- **A function that reads fields of a parsed list may be charged less** than before, since records of one kind now share their shape and the field is found where it was found last. The calls to `Json` charge what they did.
- **When a value cannot be written**, the walk before the failure happens twice.
- **About 350 lines more**, and a second reader of JSON beside that of `serde_json`. The tests hold the two together.

## Not done

- **The pages of the example backend** need Postgres and Redis, and there is no Redis on this machine. Their bodies are about the size of `body`.
- **A visitor of `serde`** would need the crate named under `[dependencies]`. It was not built, so nothing is known about its speed here.
- **Long strings** gain nothing in time in either direction: reading and writing them is `serde_json`'s loop in both builds.
- **Kinds of records are forgotten between calls.** To keep them would save a small body its sorting, and would be a table that lives as long as the program.
