# Experiment 45: two functions that undo each other

## Context

[Experiment 38](38-forwards-backwards.md) tried to make a reader from a writer. It worked on the writers it was developed on and on none of six others. What it left behind was the part that judged the readers, which was worth more than the readers:

- does `read(write(x))` give `x`, for values `x` made up from the type?
- take a text the writer made and change it a little. Is it refused, or read as something the writer agrees with?

This works for readers written by hand, so for every program that stores or sends something. `khipu test` already makes up values for functions that have a contract, and shrinks a failure to the smallest call. So the first question is whether anything is missing.

The sections up to "Results" were committed before anything was measured.

## Hypothesis

A contract written today, `ensures read(result) == x` on the writer and one more function for the changed text, finds most faults in a pair, and what it misses it misses because of the values it is given and not because the language cannot say it.

## What is promised about a changed text

A reader may take more than one spelling of a value. `[1, 2]` and `[1,2]` are the same JSON. So "a changed text must be refused" is wrong, and so is "what was read must be written as the changed text". There are two promises, and the author of a pair picks one:

- **It settles.** The reader refuses the text, or gives a value `y` that the writer accepts and that comes back: `read(write(y)) == y`. The text may be another spelling of `y`. What this catches: a reader that stops with an error where it should refuse, one that makes values the writer was never meant to write, and values the first half did not think of. What it cannot catch: a reader that takes too much, as long as what it makes of it is an ordinary value. A hex reader that takes `!` for `0` keeps this promise.
- **One spelling.** The reader refuses the text, or gives a `y` with `write(y)` equal to the changed text, letter for letter. This is right for a format with one way to write each value, and it catches the hex reader. It is wrong for JSON.

Nothing in between is tried. Whether `[ 2]` instead of `[12]` is a fault or a spelling depends on the format, and a tool that guessed would be wrong in one direction or the other.

In the measurement a pair gets the second promise if the right pair keeps it, and the first one otherwise. That is what an author would do: start with the strict one, and loosen it when it shows a spelling that is meant.

## The pairs

Fourteen, in `45-round-trip/pairs/`, one file each.

**Known**, used to find out what is missing: the eight writers of Experiment 38 with the readers it has by hand: JSON, base64, hex, query strings, URLs, cookies, dates, headers. URLs and dates carry the `requires` that Experiment 38 found missing.

**Held out**, written after the last change to `khipu` and run once:

- three writers that Experiment 38 held out, each with a reader by hand: the text of `--allow` (`src/allow.rs`), the argon2 text of a password (`src/auth.rs`), and `Set-Cookie` (`src/cookie.rs`);
- three readers of the library, which are Rust, written in Khipu line for line, since a fault can only be put into Khipu: base64 and the percent escapes of a query (`src/encoding.rs`), and the `Cookie` header (`src/cookie.rs`). These three take more than their writers make, on purpose.

The library's own pairs that a Khipu program can call are checked as they are, without faults: `Json.stringify` and `Json.parse`, a number and a string to text and back, bytes to a string and back, `split` and `join`.

## The faults

One at a time, at every place in the pair's functions and tables where one fits. Types and the `requires` are left alone. The rule:

1. a number `n` becomes `n + 1`
2. `<` and `<=` change places, so do `>` and `>=`, and `==` and `!=`
3. `+` and `-` between two values change places, so do `*` and `/`, and `%` becomes `*`
4. `&&` and `||` change places
5. a string loses its first character, and an empty string becomes `"x"`
6. a statement of one line that is an assignment, a call or a `return` is taken out
7. `true` and `false` change places, and a `!` in front of a value is taken out

Of a pair with more than 60 such faults, 60 are taken, evenly spread over the list in the order of the source.

A fault counts if

- `khipu check` accepts the broken file, since otherwise the checker has found it, and
- it changes something. Every fault that was missed is judged by a second program with a generator of its own: the broken pair writes 3,000 values and reads 3,000 changed texts, and if every answer is the one of the right pair the fault does not count. Stopping with an error or never ending is another answer.

A fault is **found** when `khipu test` exits with an error.

A fault that changes both sides alike, a wrong letter in a table they share, or that makes the writer write another format which the reader still takes, cannot be found by comparing the two. Such faults count as missed.

## Threshold

All of these:

1. At least 80% of the faults that count are found, over the fourteen pairs together, and over the six held out alone.
2. No false alarm: each right pair passes with 100 different seeds. If one fails, the two functions are looked at by hand. If they really disagree it is a find, it is reported, and the pair is mended before the faults go in. If they do not, it is a false alarm and the threshold is missed.
3. `khipu test` takes under one second for each pair, the whole process.

## Which form wins

Tried in this order, and the first that meets the threshold is the result:

1. `ensures read(result) == x` on the writer, `khipu` as it is.
2. The same and one more function in plain Khipu, which changes the text, `khipu` as it is.
3. Either of them with better values from `khipu test`.
4. A new form in the language. Only if the third misses the threshold or cannot say something that is needed.
