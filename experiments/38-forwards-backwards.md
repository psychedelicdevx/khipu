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

## What was built

`38-forwards-backwards/` is a program of its own, 3,700 lines, which uses the `khipu` crate to parse and run. Nothing in `src/` changed. Running candidates in one interpreter, and the two Cargo files, come from Experiment 30.

It does three things.

1. **Reads the writer as a grammar.** It runs the writer on an unknown value and keeps the text as pieces: constants, whole strings, numbers, entries of a table, alternatives with their tests, loops with their separator, calls to itself.
2. **Writes a reader for that grammar**, in Khipu. Free text ends at the first thing that can follow it. Alternatives are tried in order, each guarded by what it can start with.
3. **Solves for the value.** Every number that went through arithmetic is kept in an interval. Each digit or table entry read narrows it, because it can only rise as the number rises within what is left. When one number remains, that is the answer. The bytes of a base64 group are treated as one number, and so are the seconds of a date.

`read_x` writes its answer again and gives `none` if the text differs. `alone_x` is the same parser without that step.

`run.sh` runs all of it: `check`, `bisect`, `fixed`, `speed`, `deep`, `today`.

## The eight

The inverter was changed while I ran it on these eight, until all eight gave a reader. The numbers are from one run after it was committed. "Another value" means that the changed text happens to be what the writer makes from some other value, and the reader gave that value.

| Writer | Derived in | Values read back | Changed texts: refused / another value / wrong | Wrong without writing again | Inverse |
|---|---|---|---|---|---|
| `write_hex` | 6 ms | 10,000 of 10,000 | 8,542 / 1,458 / 0 | 0 | yes |
| `write_query` | 13 ms | 10,000 | 5,480 / 4,520 / 0 | 0 | yes |
| `write_cookies` | under 1 ms | 10,000 | 5,064 / 4,936 / 0 | 0 | yes |
| `write_headers` | 1 ms | 10,000 | 6,086 / 3,914 / 0 | 0 | yes |
| `write_base64` | 48 ms | 10,000 | 8,521 / 1,479 / 0 | 0 | yes |
| `write_json` | 31 ms | 10,000 | 7,255 / 2,745 / 0 | 0 | not by point 4 |
| `write_date` | 83 ms | 9,446 | 9,635 / 365 / 0 | 3 | no |
| `write_url` | 27 ms | 9,691 | 4,155 / 5,845 / 0 | 0 | no |

**The threshold is met: five of eight, where three were asked for.**

- **`write_json`** passes everything but point 4. It is the only writer that needed the rule for recursion. `write_token` of the held-out set recurses too, but got no reader, so it cannot vouch for it.
- **`write_date`** has two failures. Seconds above 2^52 are refused, since the search starts from an interval that wide. And for `-0`, which its `requires` lets through, it writes `Thu, 01 Jan 1970 0-0:0-0:0-0 GMT`, so two equal values have two texts. With an upper bound in the `requires` and `-0` made `0` (`fixed.py`), all 10,000 are read back. That does not count. The calendar arithmetic itself, the part I doubted, was undone by narrowing alone.
- **`write_url`** has no reader, see below.

Which rules each needed:

| Rule | Eight | Held out |
|---|---|---|
| a loop with or without a separator | all but date | allow, password hash |
| alternatives | query, json, base64, url, date | allow, password hash, Set-Cookie |
| entry of a table | hex, query, base64, json, url, date | password hash, Set-Cookie |
| narrowing | hex, query, base64, json, url, date | password hash |
| a string from its bytes | query, json, url | |
| what is left after a loop by threes | base64 | password hash |
| variant of an enum | json | allow, Set-Cookie |
| recursion | json | |

Where the parts of a number are even steps, as in hex, narrowing divides instead of searching. With that turned off (`bisect`), hex, base64, query and JSON give the same results, so it is a shortcut and not another rule.

## Today's tests

`today.kp` has 26 tests. 16 pass, among them all that apply. The other 10 ask for more than an inverse: spaces in JSON (4), `+` and broken escapes in a query (3), quotes and stray spaces in a cookie header (1), extra spaces around a header's value (1), and lines without a carriage return (1).

Word for word, only base64 and dates pass every test they have. So a derived reader could stand in for two of the six hand-written ones that have tests, not for five. Real readers accept what other people's writers make, and that is not in the writer.

## The held-out set

The rule gave these six. They were written after the inverter was committed and it was run on them once, unchanged.

| Writer | From | Reader | Values read back | Why not |
|---|---|---|---|---|
| `write_allow` | `allow.rs`, the text of `--allow` | in 14 ms | 7,108 of 10,000 | commits to `serve` before trying `serve=80`; and two values share a text |
| `write_password_hash` | `auth.rs`, the argon2 text | in 222 ms | 9,583 | takes the first two of three last characters for a complete ending |
| `write_set_cookie` | `cookie.rs`, `Set-Cookie` | none | | the date needs to know that seconds are not negative, and that is only read from a `requires` about a plain parameter, not about a field |
| `write_diff` | `edit.rs`, a unified diff | none | | loses the lines far from a change, and counts lines |
| `write_reply` | `http/response.rs`, a whole response | none | | drops some headers, and a flag set in the loop decides a later line |
| `write_token` | `jwt.rs`, a signed token | none | | builds a list with `push`, then base64 of JSON |

**None of six is an inverse.** Neither of the two wrong readers gave a wrong value: in 20,000 changed texts every answer was right or `none`. They refuse too much.

Three notes on the rule. `format.rs` comes before `http/` and makes Khipu source from Khipu source; I left it out because it is 300 lines and throws the old spacing away, so it is one more certain "no". `write_token` is given its signature, because Khipu has no way to compute one in plain code. `write_diff` does not join changes that are close together, as `edit.rs` does.

**Afterwards**, and not counted: both wrong readers had one cause. An alternative was taken as soon as it could be read, without asking whether what follows can follow it. Six lines that ask it bring `write_password_hash` to 10,000 of 10,000 and `write_allow` to 9,886, whose rest have a comma inside a name. The eight give the same numbers as before. A second change, meant for `Set-Cookie`, did not give it a reader. The other three need things the method does not have: values carried through a loop, lists built with `push`, ranges that start elsewhere than at 0.

## Speed

300 texts per writer, nine rounds, the variants in turn, microseconds per text as the median with the range. The laptop was in use, but the ranges are narrow.

| Reader | Derived | Without writing again | By hand | Derived against by hand |
|---|---|---|---|---|
| JSON | 16.8 (16.1 to 37.3) | 14.8 (14.5 to 22.3) | 6.4 (6.3 to 6.5) | 2.6× slower |
| base64 | 9.1 (9.0 to 9.1) | 6.4 (6.4 to 6.6) | 3.1 (3.1 to 3.2) | 2.9× |
| hex | 6.9 (6.9 to 7.0) | 4.5 (4.4 to 4.5) | 2.5 (2.4 to 2.5) | 2.8× |
| query | 19.2 (19.1 to 19.4) | 14.0 (13.9 to 14.3) | 7.3 (7.3 to 7.4) | 2.6× |
| URL | 44.2 (44.1 to 44.5) | 34.4 (34.2 to 36.2) | 15.8 (15.6 to 15.9) | 2.8× |
| cookies | 13.2 (13.0 to 13.5) | 9.4 (9.2 to 9.6) | 4.0 (3.9 to 4.0) | 3.3× |
| date | 140.1 (139.8 to 143.2) | 139.4 (137.0 to 144.6) | 1.8 (1.8 to 1.8) | 77× |
| headers | 15.3 (14.6 to 19.0) | 12.5 (12.3 to 14.1) | 2.9 (2.9 to 3.5) | 5.3× |

The date is slow because it searches for the number of seconds, running the calendar arithmetic at each step.

The known failure of a right reader that takes exponential time did not appear. The time per character stays the same from 3,000 to 65,000 characters of wide JSON (1.1 to 1.3 µs), from 10 to 80 levels of nested objects (1.1 to 1.2 µs), and from 2,000 to 26,000 characters of queries, cookies and headers. An early version took quadratic time on cookies and headers, because `slice` on a list copies the whole list first in Khipu.

The held-out writers were not timed, since none had a right reader when it was run.

## Two values with one text

| Writer | Two values | Found by |
|---|---|---|
| `write_url` | host `a/b` with path `[]`, and host `a` with path `["b"]`; the same with `:` and a port | the search, 15 times in 10,000 |
| `write_diff` | any two files that differ only away from the change | the search, 1,987 times |
| `write_date` | the other way round: `0` and `-0` are equal and have two texts | the failed round trips |
| `write_allow` | `net` for the host `a,env`, and `net=a` with all of `env` | me, while writing it |
| `write_reply` | with and without a `connection` header of its own | me |

With `requires` added that keeps the scheme and the host to plain characters, `write_url` reads back all 10,000 values and gives no wrong one. That does not count.

The search found two of the four writers that lose something. It makes random values and small changes to them, and a comma followed by the word `env` does not come up.

**`write_allow` is a real bug in Khipu.** `khipu mcp` passes its `--allow` to the programs it starts as text, after following links in the paths. Started with `--allow file=link`, where `link` leads to a folder named `data,env`, it passes `file=.../data,env`, and the program it runs may read every environment variable. I tried it: `Process.env("HOME")` is refused by `khipu --allow file=link` and allowed through `khipu mcp`. It takes a folder with such a name, so it is unlikely by accident.

`write_json` writes `NaN` and `inf` for numbers that JSON has no text for. The values made here are finite, so this was seen by reading and not by the search.

## What is worth having

- **The inverter: no.** It met the threshold on writers it was developed on, and made no right reader for six others. Where it works, it makes a reader that is 2.6 to 5 times slower than one by hand and accepts only the exact text of its own writer, which is right for a private format and wrong for JSON, cookies and headers from elsewhere.
- **A check that two functions are a round trip: yes, and it needs none of this.** The part that judged the readers is small: make values that keep the `requires`, write, read, compare, then change one character and ask that the answer is none or writes that same text. `khipu test` already makes such values for contracts, and a program can say the first half today as an `ensures`. What is missing is the changed text, and a short way to name the pair. It works for readers written by hand and for any writer, including the six above.
- **A warning that a writer loses information: only as part of that check.** Two values with one text show up as a failed round trip. Without a reader it takes luck, as `write_allow` shows. The grammar could do better: it knows that `host` ends at the first `/`, `:`, `?` or `#`, and that no `requires` keeps those out. I would try that before anything else here, as a warning on templates with free text in the middle.

## What this does not show

- I wrote the writers, the inverter and the readers by hand. The eight were written with the method in outline, and the inverter was mended on them.
- The five that count are small, and four of them are a list or bytes with one loop.
- "Inverse" is 10,000 random values and as many changed texts, not a proof. The values are short.
- No length prefixes, checksums, sorting or compression were tried. The method has nothing for them.
