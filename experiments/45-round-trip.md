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

## Results

**The threshold is met by the third form, and nothing is added to the language.** Plain contracts with better values from `khipu test` find 532 of 633 faults, 84%, over the fourteen pairs, and 238 of 284, 84%, over the six held out alone. No right pair fails with any of 100 seeds. The slowest pair takes 0.31 s.

What an author writes is two small functions beside the pair, and a third that changes a text, shown in [the book](../book/09-contracts.md#two-functions-that-undo-each-other): one that says `read(write(x)) == x`, and one that takes a value, a place and a string, changes the text there, and says what the reader may make of it.

### The forms

Found on the eight known pairs, 349 faults:

| `khipu test` | contract | found | |
|---|---|---|---|
| as it was | `ensures read(result) == x` | 156 | 45% |
| as it was | with changed texts | 166 | 48% |
| makes up bytes, and a variable may be named `number` | with changed texts | 277 | 79% |
| and takes constants from every function that is called | with changed texts | 282 | 81% |
| and numbers up to the bounds in a `requires` | with changed texts | 286 | 82% |
| and lists from items a `requires` has let in | with changed texts | 291 | 83% |
| and 1,000 calls instead of 100 | with changed texts | 294 | 84% |
| the same, all of it | `ensures read(result) == x` | 276 | 79% |
| the same, all of it | both halves as functions of their own | 293 | 84% |

The language could say all of it from the start. Three pairs of eight were not called at all: base64 and hex because no bytes were made, JSON because a local variable named `number` was taken for the library's `number`. That was a bug.

The first half alone stays under 80%, so the changed texts are needed. They add 18 faults on the known pairs, most of them in cookies and headers.

An `ensures` on the writer runs the reader on every call of the real program. As functions of their own the two halves cost nothing outside `khipu test` and find as much, so the book shows that.

Not every step helped every pair. With constants from all functions called, dates went from 37 to 36 and headers from 31 to 30, since there are more constants to choose from and the calls are different ones.

### The pairs

With changed texts. "As it was" is `khipu test` before this experiment on the same contracts; it made 100 calls.

| Pair | promise | as it was | found | missed | time of `khipu test` |
|---|---|---|---|---|---|
| json | settles | 0 | 39 | 12 | 33 ms |
| base64 | settles | 0 | 50 | 3 | 26 ms |
| hex | one spelling | 0 | 27 | 1 | 27 ms |
| query | settles | 40 | 42 | 8 | 87 ms |
| url | settles | 41 | 41 | 7 | 307 ms |
| cookies | one spelling | 17 | 21 | 7 | 89 ms |
| date | settles | 37 | 42 | 12 | 35 ms |
| headers | one spelling | 31 | 32 | 5 | 84 ms |
| **known** | | **166** | **294** | **55** | |
| allow | settles | 38 | 42 | 5 | 55 ms |
| password | settles | 0 | 45 | 6 | 168 ms |
| set_cookie | settles | 38 | 44 | 9 | 244 ms |
| library_base64 | settles | 0 | 48 | 6 | 35 ms |
| library_query | settles | 35 | 36 | 15 | 137 ms |
| library_cookies | settles | 17 | 23 | 5 | 99 ms |
| **held out** | | **128** | **238** | **46** | |

Times are medians of nine runs of the whole process. A second round gave the same within 5 ms, and no single run took longer than 312 ms. With 100 calls the same pairs took 6 to 31 ms, so the thousand calls cost 4 to 10 times as much, and buy 3 faults here. They are kept for the reader of a changed text: with 100 calls the example in the book missed its fault under 3 of 9 names of the function, with 1,000 under none.

The held-out column was measured once, with one exception. `library_cookies` failed with all 100 seeds, which the rule above calls a find: the library's `Cookie` reader takes names and values that its writer refuses, such as `é=` or `a=a a`. It does so on purpose, since the header comes from elsewhere. The copy was given the writer's rule and run again, as the plan says. The 41 of 41 faults "found" before that mean nothing, since the right pair failed too, and are not counted. Without this pair the held-out ones are at 215 of 256, 84%.

Three held-out writers also got a `requires` that Experiment 38 had shown to be missing or that the format needs: no comma in a grant, no name twice in a query or a `Cookie` header, no date after the year 9999.

### What is missed

The 101 missed faults, sorted by reading them:

| Kind | |
|---|---|
| The reader takes more than before, or reads a text its own writer never makes in another way | 44 |
| In a table or a rule that the writer, the reader or the `requires` share, so both sides change alike | 35 |
| A loop that never ends | 13 |
| The value that would show it is not made | 6 |
| The writer writes another spelling, which the reader takes | 3 |

The first kind is the price of "it settles". Most are a `return none` that is gone or a `||` that became `&&`. An `example` with a text that must be refused finds them, and nothing else can, since only the author knows that it must be refused. The same goes for the second kind: `Thu` spelled `hu` on both sides is a round trip.

The third kind could be found. `khipu test` gives up on a function after ten calls that run too long and still lists it as passed, since it cannot tell a loop that never ends from slow work. It was left as it is, because the held-out pairs were already written when this showed.

Of the six values not made, four are in the `\u00..` escapes of JSON: no control character except those the program itself names is ever tried.

### What it found that nobody had put there

In code that Experiment 38 had tested with 10,000 values and texts:

- the URL reader takes a scheme and a host that the writer refuses, `é://`;
- the date reader takes `00:00:-1`, and years such as 71970;
- the headers reader takes a line end inside a value.

In Khipu:

- `Json.parse(Json.stringify(83 / 9)) == 83 / 9` is false. The number comes back one step away. It happens for 3,977 of 39,601 fractions `n / d` with both under 200. `stringify` writes the right digits and `to_number()` reads them back, so the fault was in how `Json.parse` reads a number. It has been fixed since, apart from this experiment, and the contract in `library.kp` and all of the changed texts below hold now.
- `khipu test` refused to call a function with a local variable named `number`, `string` or `list`. Fixed.
- `ensures result * b == a`, the first contract in the book, the tour and `examples/contracts.kp`, is wrong: `1 / 161 * 161` is `0.9999999999999999`. A hundred calls did not show it and a thousand do. The three now allow for rounding.
- `khipu fmt` takes a clause that starts with `(` for a call: `requires (a ?? 0) > 0` becomes `requires(a ?? 0) > 0` and loses its indentation. It still means the same. It has been mended since, apart from this experiment.

The library's other pairs hold: a string through JSON, a number and a string to text and back, bytes to a string and back, `split` and `join`. Of 2,000 changed JSON texts, 1,039 are read as a value that comes back, 926 are refused, and 35 do not come back, all of them with a number of many digits such as `234306664276406827`, for the reason above. `Json.parse` stops the program where a reader by hand gives `none`, so the second half cannot be written as a contract about it; that check is a script.

## What is built

In `src/property.rs`, all of it in how values are made. No new word, clause or message.

- `bytes` are made up and shrunk.
- Constants are taken from everything a function calls, and strings are made from the letters of those constants too.
- A number in a `requires` is a bound, and numbers of every size up to it are tried.
- After a call was refused, parts of the calls that were let in are used again.
- Up to 1,000 calls instead of 100, fewer when they take long.

Every contract in the examples, the book, the reference and the experiments, 39 programs, was run before and after. The answers are the same but for `ensures result * b == a`, and for one function that was not called before because it takes bytes.

## Why no new form

A clause such as `undoes read` would have been the smallest. It could say the first half in one line instead of a function of six. It could not say the second, because there are two promises and the author has to pick, and picking is the part that needs thought. With a word for the choice, a word for texts that must be refused and a way to say when `none` is right, it would be a small language about readers. The functions are 22 lines in the book's example, can be read by anybody who can read Khipu, and are changed where a format needs something else. The numbers do not ask for more either: none of the five kinds of miss is one that a new form would find.

## What this does not show

- The faults are small and single, put in by rule. Real mistakes are often a case nobody thought of, and those show only if the values reach it.
- I wrote the pairs, the readers by hand among them, and the changes to `khipu test` were chosen by what the known pairs missed. The held-out pairs were written afterwards, but by the same hand.
- 84% is an average: `library_query` is at 71%, and dates and JSON at 78% and 76%. All three readers take much that their writers never make.
- A user with a contract that was wrong in one call of a thousand will now see it fail.

## How to run it

```sh
cd experiments/45-round-trip
python3 check.py <khipu> right ensures+changed known held
python3 check.py <khipu> faults ensures+changed known held
python3 check.py <khipu> time ensures+changed known held
<khipu> test library.kp
python3 library.py <khipu>
python3 others.py <khipu before> <khipu after>
```

## Follow-up: calls that do not end

The parts up to "What came out" were committed before anything was measured.

13 of the 101 missed faults make a loop that never ends. `khipu test` stops a call after 200,000 turns, tries nine more such calls, gives up, and lists the function as passed. That line is wrong whatever the reason: nothing is known about the calls that were stopped.

Whether a call ends cannot be decided, so the question is how much evidence is asked for before a function is called wrong. The rule to test:

1. The smallest call that was stopped is made smaller, as a failure is, for as long as it is still stopped after 200,000 turns.
2. What is left is a call whose every smaller neighbour ends. It is run again and may do 100 times the work of the largest call that ended, those neighbours among them. Work is turns, calls and what built-in functions go through, the measure `costs` uses.
3. If it still has not ended, it is reported as a failure, at the line where it was. If it ends, it was slow, and the function held in the calls that ended.
4. If no call ended at all, or if step 1 runs out of tries, or if `khipu test` gave up after ten such calls, the function is listed as not tested, with the call, and counts neither as passed nor as failed.

A function that is only slow grows from one argument to the next. Doubling with every step, like a naive `fib`, it is at most twice the neighbour's work, and the rule asks for 100 times. **What the rule gets wrong by design:** a function that does nothing for one argument and more than 100 times a small piece of work for the next, for example `if deep { ...a million turns... }`. If one is met in the repository, the rule fails.

### Threshold

1. At least 10 of the 13 faults that never end are reported as failures.
2. No honest function is reported: every contract in the examples, the book, the reference, the documentation and the experiments; every function with a contract in the library; the fourteen right pairs with 100 seeds each; and the twelve slow functions in `45-round-trip/slow.kp`, written for this and before the rule was built, which double, multiply or loop up to a large argument, and all end. A function that is reported and really does not end is a find.
3. `khipu test` over all those programs takes at most 1.1 times as long as before.

### What came out

**The first form of the rule failed.** It found 11 of the 13, and called `is_prime(770583929)` in `slow.kp` endless. That number is prime, so trial division takes 770 million turns, while every smaller neighbour has a divisor and ends at once. A loop up to a number does not grow from one argument to the next. It also took four times as long on the slow functions, since most of the time went into shrinking calls that take 200,000 turns each.

Two things were changed. The threshold was not.

- **Small arguments only.** A call is reported only if its numbers, letters and items add up to at most 1000 when it is as small as it gets. Otherwise the function is listed as not tested.
- **Shrinking stops each call after 10,000 turns instead of 200,000.** The last run gets at least 2,000,000 turns, 100 times what any neighbour was allowed, and more if a random call that ended took more.

Also new is a bound on what built-in functions copy, 200 MB for a call. Without it a broken writer that appends to its text for ever took 11 s for ten calls. It takes 1 s now.

| Asked | Result |
|---|---|
| At least 10 of the 13 faults | 11, each with the loop it is in |
| No honest function reported | none: the 42 other programs with contracts in the examples, the book, the reference, the documentation and the experiments; the fourteen right pairs with 100 seeds each; the twelve functions of `slow.kp` |
| At most 1.1 times as long | 1.09 times: 3.98 s before and 4.34 s after for all 59 programs, the slow ones and the pairs among them; 1.03 times without `slow.kp` and `slow-held-out.kp` (sums of the processor time of each program, medians of five rounds, before and after in turn) |

The two that are not reported are in `library_query`: the loop hangs only on a `+`, which the writer never writes and no changed text happened to contain. No call ran too long, so no rule could have seen it.

Since `slow.kp` had shaped the rule, eleven more slow functions were written for `slow-held-out.kp` and run once the rule was fixed: sums of two primes, perfect numbers, mirrored texts, a knapsack, partitions, edit distance, subtraction instead of division, powers of a number, a nested recursion, the longest walk to one, and a root in steps of 0.001. None is reported. The contract of one of them was wrong, broke with a hundred calls as well, and was mended.

15 of those 23 slow functions were `✓` before and are now listed as `calls run too long to test`. No function outside the two files changed its answer. The library has no `requires` or `ensures`, only `costs`, which are measured in another way, so it says nothing here.

All 633 faults were run again: 546 are found, 86%, where it was 532. The three beyond the 11 never end either, in `json.kp:164`, `query.kp:52` and `url.kp:84`. In the table above they stand under readers that take more, where reading them had put them.

**Still wrong by design:** a function that does little for most small arguments and more than 2,000,000 turns for one of them is reported, although it ends. The message says what was seen, that the call had not ended after 100 times the work of any call that did, and not that it never will.

```sh
python3 endless.py <khipu>
python3 others.py <khipu before> <khipu after>
python3 others.py <khipu before> <khipu after> 5
```
