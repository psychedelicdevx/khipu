# Experiment 38: write it forwards, run it backwards

## Context

"Write it forwards, run it backwards" in Experimental phase 6 of ROADMAP.md:

> from the function that writes a format, the compiler makes the one that reads it. Closest prior work: PINS inverted 14 programs with templates found half by hand (Srivastava and others, 2011), Hu and D'Antoni invert list functions by symbolic transducers (2017), and Prolog and miniKanren run relations both ways.

A program that stores or sends something writes each format twice: once out and once in. The two must agree, and nothing checks that they do. The writer already says what the format is. If the reader could be made from it, the second half would never be written, and a writer that has no reader would be found out.

The sections up to "The held-out set" were committed before the inverter existed.

## Hypothesis

A writer in plain Khipu can be read as a grammar: text that is always the same, parts that depend on the input, loops as repetition, branches as alternatives. Run on a text, that grammar gives back what each part must have been, and solving for the input gives the value.

**Threshold.** For at least three of the eight writers the derived reader is an inverse, as defined below.

## The eight writers

`38-forwards-backwards/writers.kp`, written as I would write them in a program, before the inverter existed. I had an outline of the method in mind while writing them, so they are not blind. No writer was changed to suit it.

| Writer | From | Written with |
|---|---|---|
| `write_json` | an enum of six variants | `match`, recursion, `map` and `join`, escapes in a loop |
| `write_base64` | bytes | a `while` loop over three bytes at a time, sums and divisions, two endings with `=` |
| `write_hex` | bytes | a loop over positions, two digits from a table |
| `write_url` | a struct with optional parts and lists | templates, `if`, two loops, the query writer |
| `write_query` | a list of pairs | `map` and `join`, percent escapes byte by byte |
| `write_cookies` | a list of pairs, the `Cookie` header | `map` and `join`, a `requires` |
| `write_date` | seconds since 1970, to `Sun, 06 Nov 1994 08:49:37 GMT` | twelve lines of calendar arithmetic, tables of names, a `requires` |
| `write_headers` | a list of pairs | a loop, a `requires` |

The `requires` are what `src/cookie.rs` and `src/http/response.rs` refuse to write today. There is no URL writer in `src/`, so `write_url` has none.

## What counts as an inverse

All of these, for the writer as it was committed:

1. A reader is derived within a minute, without anything said about the writer but its source.
2. For 10,000 generated values that keep the writer's `requires`, `reader(writer(x)) == x`. The values are made from the type alone: half of them with short plain words in every string, half with characters taken from everywhere, the writer's own text included. Numbers are finite, and whole where a `requires` asks for it.
3. For 10,000 changed texts, where one character of a real output was replaced, removed or put in, the reader gives `none`, or stops with an error, or gives a value that the writer turns into exactly the changed text. Anything else is a wrong value.
4. No rule of the inverter was needed by this writer alone. The rules each writer needs are counted over the eight and the held-out ones.
5. The reader passes those tests of today's hand-written reader that apply. `today.kp` has them, copied from `src/`, `reference/` and the book. A test applies when its text is what the writer makes from the expected value, or when it expects a refusal.

The item says "must pass the tests the hand-written ones have today", and some of those tests ask for more than an inverse: `[1, 2]` with a space, `+` for a space, a header line without a carriage return. A reader made from the writer has never seen these, and point 3 asks that it refuses them. How many writers pass every test word for word is reported next to the result.

A reader may write its answer again and compare it with the text before giving it. That makes point 3 true by construction, so the readers are also run without it, to see how many wrong values the parser would have given alone.

When two values have the same text no reader exists. Such a writer counts as not inverted. If the inverter can show the two values, that is reported, and the writer with the missing `requires` added is tried as well. It does not count.

**Speed.** The derived reader against one written by hand in Khipu, on the same texts, as a median of several runs with the range. No threshold.

## What I expect to be inverted

The class: a writer whose text is made from left to right out of constants, whole strings, numbers, entries of a table and other writers of this class, in loops over a list, a string or bytes, one or a fixed number of items at a time, with branches whose test is an equation or can be checked once the value is known, and arithmetic where each part of the text narrows down the number. Everything the input holds must reach the text.

Out of it: a writer that sorts, counts or drops what it is given, one where a later part of the text decides what an earlier one means, compression, a checksum over the whole.

- Inverted: `write_hex`, `write_query`, `write_cookies`, `write_headers`, `write_base64`, `write_json`.
- Not inverted: `write_url`. Its host may hold a `:` or a `/`, so two values share a text. I expect the inverter to show them.
- Doubtful: `write_date`. Nothing in the calendar arithmetic can be undone step by step. It works only if narrowing an interval is enough.

## The held-out set

At least four writers, written after the inverter is frozen and not changed after it has run on them. The rule: go through `src/*.rs` and the folders in it in alphabetical order of the path. In each file take the first function that makes text in a format some other program reads, unless the format is one of the eight or its input has no Khipu type. Write it in Khipu with the same format and the same checks. Stop at six files. The files whose text I have already read, `cookie.rs`, `encoding.rs` and `log.rs`, are not skipped, since the rule picks the function and not I.
