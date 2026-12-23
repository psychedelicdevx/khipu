# Experiment 30: the crash writes the fix

## Context

"The crash writes the fix" in Experimental phase 6 of ROADMAP.md:

> when a program fails, rewind its recording, try thousands of small edits of the source against it, and print the edit with which the run, the contracts and the tests all pass. It is shown and never applied. Closest prior work: GenProg, and Itzal, which searches for patches of uncaught exceptions in production (Durieux and others).

Khipu has most of the parts. `khipu test` runs every `example` and `test`, calls functions with contracts on random inputs and measures `costs`. A program can be parsed, checked and run in microseconds inside one process, with a budget that stops endless loops. What is missing is the search, and nobody knows whether its first answer is any good.

**The verdict: yes, by the threshold.** The first suggestion is the right one for 38 of the 63 breakages, where 20 were needed. The slowest first suggestion took 4.5 seconds, the median one 10 milliseconds. It holds only because the reference had more to say about these functions than their own `example` lines: with those alone it is 16. And right means that the function does the right thing, not that the edit is one to keep: 12 of the 38 are `end * 1` where a person would write `end`. On 24 other functions it is 14.

Nothing was added to `khipu`. The search is a program of its own, in this experiment's folder.

The sections up to "The held-out set" are the protocol, committed before any search ran.

## Hypothesis, written before any search

When a function fails something its programmer wrote down, a search over small edits of its source finds the right one and puts it first, although it can judge an edit only by what is written: the types, `requires`, `ensures`, `costs`, `example` and tests, and the call that failed.

**Threshold.** For the 63 breakages of [Experiment 18](18-found-laws.md), the first suggestion is the right one for at least 20, in under ten seconds each.

## What the search may see

- The broken function, from `18-found-laws/broken.kp`.
- What this repository already says about the function, in `30-crash-writes-the-fix/written.kp`. The 63 functions of Experiment 18 were copied without their examples, so with that file alone nothing fails and no search could start. The clauses are the `example` and `costs` lines of the same function in `src/prelude.kp`. The tests are every value of a call that its own section of `reference/stdlib/` gives, plus every single call with a plain value that `src/stdlib/tests.rs` checks. They were copied, with the function's name changed, and nothing was added.
- The names and the number of arguments of the standard library's methods.

It never sees `18-found-laws/library.kp`. A second program compares its suggestions with the originals afterwards.

An error that the reference promises, such as `sqrt needs a number of 0 or more`, is not in the file, because a Khipu test cannot say that a call must fail.

These functions read nothing outside, so a recording of a run holds nothing but the call. The failing example is the recorded run here, and rewinding is only calling it again. What `khipu --record` would add for a program with input is not measured.

## Which breakages can start a search

`khipu test` on each broken function with its written clauses and tests, before any search. All 63 originals pass theirs.

- **48 of 63 fail something.** 33 of them fail one of the clauses of the prelude, the other 15 only a test from the reference or `src/stdlib/tests.rs`. One of the 33, `list_sorted`, fails only its `costs`.
- **15 fail nothing**, so no search can start: `string_starts_with`, `string_ends_with`, `string_to_bytes`, `bytes_from`, `number_sqrt`, `number_ceil`, `number_round`, `number_abs`, `list_contains`, `list_max`, `math_sin`, `math_tan`, `math_log`, `math_exp`, `json_parse`. They stay in the 63 and count as not repaired.

None stops with an error; every failure is a wrong value or a cost.

## The edits, fixed before any search

I had read `broken.kp` before writing this list, and the write-up of Experiment 18 with it. The list is meant to be the ordinary one of mutation testing and template repair, and no entry was put in or left out for one of the 63. The held-out set below is the check on that.

An edit is one of these at one place in the body, never in the signature, the clauses or a type:

1. **Operator.** A comparison becomes another comparison, an arithmetic operator another arithmetic operator, `&&` becomes `||` and the reverse.
2. **Constant.** A number becomes one higher, one lower or its negative; `true` becomes `false` and the reverse.
3. **Variable.** A parameter or local variable becomes another one in scope.
4. **Swap.** Two arguments of a call change places, or the value a method is called on and an argument, or the two sides of an operator.
5. **Method.** A method becomes another method of the standard library with as many arguments, a function of `Math` another function of `Math`.
6. **Part.** An expression becomes one of its own parts: `a + b` becomes `a`, `f(x)` becomes `x`, `x.m(y)` becomes `x`.
7. **One more or less.** `e` becomes `e + 1`, `e - 1`, `-e` or `!e`.
8. **Another call.** `e` becomes `e.m()`, for a method without arguments.
9. **Condition.** The condition of an `if` or `while` is negated, or an `if` is replaced by its body or by its `else`.
10. **Statement.** A statement is removed, or changes places with the next one.
11. **Guard.** `if c { return r }` is put at the start, where `c` compares a parameter with 0, with `none`, or with another parameter, or asks whether it is empty or true, and `r` is a parameter, `0`, `1`, `-1`, `""`, `[]`, `none`, `true` or `false`.

`Math.random` and `Math.random_int` are left out. The type checker throws away what does not fit. The search tries every single edit, then every pair in the order of the list, until nothing is left or its time is over. One edit that lands on the text of another is tried once.

**These functions are kind to edit 5 and 8.** Most of the 63 are one call of the library method with the same name, and the search may write that name. A program's own function has no ready-made answer in the library. The held-out set has such functions.

## Which edits pass

An edit passes when the program parses and type-checks, every example and test holds, a hundred random calls keep the contracts when there are any, and every `costs` is kept, as `khipu test` judges each of them. A call may take 20,000 loop turns.

## How suggestions are ranked, fixed before any search

In this order:

1. Those that still use every parameter come before those that do not.
2. Fewer edits.
3. Fewer tokens inserted and removed, compared with the broken function.
4. The place of the kind of edit in the list above; for a pair, of its first edit and then its second.
5. The place in the source, earlier first.

Suggestions that gave the same results as a better one on 60 random inputs are not shown again, so the first three are three different behaviours.

## What counts as right

A suggestion is right when it agrees with the original in `library.kp` on every edge case and on at least 10,000 random inputs. Agreeing means the same result and the same arguments afterwards, since `pop` and `remove` change their list, or an error from both. `NaN` agrees with `NaN`. The inputs must first tell every one of the 63 breakages from its original.

The time counts from the broken source to the printed suggestion, everything included, on one core. The search is stopped at nine seconds.

**What decides:** the first suggestion, with all of `written.kp`. The same with the clauses alone, the first three, and any place in the list are reported next to it and do not decide.

**If the first is wrong.** For every function where the right edit was found but not put first, the search may ask: it shows a call on which its first suggestion and the next one differ, and gets the answer of the original, as a programmer would give it. How many answers it takes says what was missing from the file. This does not count towards the threshold.

## The held-out set

At least 15 further breakages of other functions, whose examples, contracts and tests come from this repository in the same way. They are written after the list of edits, the ranking and the program are committed, and nothing is changed after they have run. No threshold; the share is compared with that of the 63.

They are the 24 functions of `held-out-library.kp`: the seven list functions with a function argument that `src/prelude.kp` writes in Khipu, and 17 pure, typed functions of `examples/`, the book and the reference that stand on their own and have a value printed or tested next to them. The functions were chosen before the mistakes were written. `held-out-broken.kp` has one mistake in each, written by hand without trying it against the search, and `held-out-written.kp` what is said about them. All 24 originals pass theirs. Where a page prints a value and the function has no clause of its own, the value is written as an `example`. Some mistakes are ones I expect no edit of the list to repair, such as a missing space inside a string.

## What was built

`30-crash-writes-the-fix/` is a Rust program that uses the `khipu` crate as a library: `src/edits.rs` makes the edits on the syntax tree, `src/show.rs` prints a tree as source, `src/inputs.rs` makes inputs, and `src/main.rs` searches and judges. An edited function is printed, parsed, checked and defined again in one interpreter, and its tests run there with a budget. So what was tried is exactly the text that is shown. One edit takes about 30 microseconds, and a function gets 5,000 to 240,000.

```
cd experiments/30-crash-writes-the-fix && cargo build --release
R=target/release/repair
B=../18-found-laws
$R search written.kp $B/broken.kp > all.jsonl
$R search written.kp $B/broken.kp clauses > clauses.jsonl
$R search held-out-written.kp held-out-broken.kp > held.jsonl
$R judge written.kp $B/broken.kp $B/library.kp all.jsonl > all-judged.jsonl
$R judge written.kp $B/broken.kp $B/library.kp clauses.jsonl > clauses-judged.jsonl
$R judge held-out-written.kp held-out-broken.kp held-out-library.kp held.jsonl > held-judged.jsonl
python3 table.py all-judged.jsonl clauses-judged.jsonl held-judged.jsonl
```

Every search ran once. The edits, the ranking and the program were not changed after the first one, except that the judge now also counts how many of its random inputs give a value. The sentence above that says how the 24 functions were chosen was corrected afterwards; the functions are the same.

## Results

| | The 63, everything written (decides) | The 63, `example` and `costs` only | The 24 held out |
|---|---|---|---|
| Fail something, so a search can start | 48 | 33 | 23 |
| Some edit passes everything | 45 | 32 | 22 |
| **The right one first** | **38** | 16 | 14 |
| The right one in the first three | 42 | 26 | 19 |
| The right one anywhere among those that pass | 44 | 30 | 20 |
| Edits tried, median and most | 22,012 and 243,246 | 29,468 and 243,636 | 29,468 and 168,138 |
| Edits that pass, median and most | 66 and 1,553 | 153 and 1,646 | 55 and 514 |
| Time to the first suggestion, median and most | 10 ms and 4.5 s | 10 ms and 0.4 s | 16 ms and 6.4 s |
| Time for the whole search, median and most | 0.6 s and 9.1 s | 1.0 s and 9.1 s | 1.1 s and 6.4 s |

The times were taken at low priority on a machine that was doing other work, so they are upper bounds. Two of the 48 searches, `list_reversed` and `match_path`, ran out of time in the middle of the pairs. For 39 of the 45 with a suggestion the first one is a single edit, found within 0.1 seconds. The other six needed a pair.

Of the 38, 7 came from another operator, 10 from another method, 6 from taking a part, 4 from a swap, 6 from single edits of the other kinds and 5 from a pair. `list_sorted`, which dropped equal items, was repaired by its `costs` alone: every test passed, and the edit that takes away the slow `contains` is also the one that keeps the duplicates.

**Is the judge right?** It told all 63 and all 24 breakages from their originals. Where the original stops with an error for many inputs, as `slice` does for a fraction, those count as inputs too; among the 38 the fewest random inputs that gave a value were 3,848 of 10,000, for `repeat`. `again.py` asks the same question in another way: `khipu test`, with its own random inputs, compares each first suggestion with the original as text. It agrees with the judge on 40 of 45. Four are calls where both stop with the same error, which it counts as a failure. The fifth is `match_path`, where its hundred calls do not reach the difference that the judge found. For the 15 held-out functions it can call, those without a function argument, it agrees on all.

## What the 38 are worth

**Twelve are right and nobody would keep them.** The rule "fewest tokens changed" likes `end + 1` to become `end * 1` better than `end`, since one token changes instead of two. By my own reading, made after the run:

| Function | First suggestion | A person would write |
|---|---|---|
| `string_slice`, `list_slice`, `string_repeat`, `list_len` | `end * 1` for `end + 1` | `end` |
| `string_to_string` | `return text` put above the wrong `return` | `return text` alone |
| `string_chars` | `text.len() - -1` for `text.len() - 1` | `text.chars()` |
| `list_sum` | `(1).min(-items.len())` | `items.sum()` |
| `list_min` | the wrong loop stays, and `items.min()` is returned after it | `items.min()` |
| `number_floor`, `string_trim`, `math_sqrt`, `math_abs` | the same kind | |

They do point at the line and at what is wrong with it. The other 26 read like a fix.

**Twelve wrote the library's own answer.** `math_floor` became `Math.floor(x)` by trying the other functions of `Math`. That is a real repair of a real mistake, but it is only there because these functions are copies of library methods. Without those twelve it is 26, still over the threshold. Without either group it is 17, which is not. The held-out set is the better guide to a program's own functions: 14 of 24, or 14 of the 23 that failed something, against 38 of 48.

**The tests carried it.** The `example` lines alone give 16 of 63. The reference had been written to show the odd cases, such as an empty string or `floor` of a negative number, and those are what tells one edit from another.

## The wrong ones that passed everything

These are first suggestions, or the breakage's only ones, with a call that shows the difference.

| Function | Suggestion | Passes because | Wrong on |
|---|---|---|---|
| `number_max` | `if other < -n { return other }` | the only test is `max(3, 2)` | `max(0, 1)` gives 0 |
| `math_min` | `Math.max(-a, b)` | the only test is `min(3, 2)` | `min(0, 1)` gives 1 |
| `number_to_string` | `n.abs().to_string()` | no test has a negative number | `-1` gives `"1"` |
| `string_contains` | `!text.starts_with(part) \|\| text.ends_with(part)` | no test asks for `false` | `"".contains(" ")` gives `true` |
| `bool_to_string` | `true` is repaired, `false` still gives `"no"` | no test has `false` | `false` |
| `match_path` | `want.len() < got.len()` where `!=` belongs | the only path that does not fit is longer than its pattern | `"/"` against `""` stops with an index error |
| `list_reversed` | `out[kept] = kept` | in `[1, 2]` the items are nearly their own positions | `[1]` stops with an index error |
| `largest` (held out) | `if n.abs() > best` | the list of negative numbers has one item | `[-1, -2]` gives -2 |
| `list_any` (held out) | `if !check(item) { return true }` | both tests expect `true` | `[0]` with `v > 1` gives `true` |
| `safe_div` (held out) | `if a == 1 { return none }` | the only test that divides by 0 divides 1 | `0 / 0` gives `NaN` |
| `unique` (held out) | `name != names.last()` | the test has one name twice | `["b", "a", "b"]` gives `["a"]` |

The known failure of the roadmap, an edit that hides the error instead of mending it, is all of these.

Nothing passed at all for `number_pow`, `list_remove` and `html_escape`. Their fixes are another method with more arguments, a call where there was an index, and a call moved over four others. None of these is in the list of edits. `list_count` and `describe` of the held-out set had suggestions and no right one among them, and `greet`, whose space is missing inside a string, had none.

## What would have to be written

**One more value, usually.** Where the right edit was found but not put first, the search asked for the value of a call on which its first two suggestions differ. Of the 63 there are six: four needed one answer, `list_reversed` two, `string_contains` three. Of the held-out six, five needed one and `list_any` three. The questions are ordinary ones, such as `number_to_string(-4)` or `math_min(-7, 5)`.

What was missing is nearly always one of four things: a call that should give `false`, a negative number, a list whose items are not in order and not their own positions, and a second call that takes the other branch. A function with one `example` has one side of each.

**The 15 that failed nothing** need a failing call first. As an afterthought, not part of the protocol, each got one: the first call of the judge that tells it from its original, as a user might report it (`one_more.py`). Two of them, `number_sqrt` and `bytes_from`, should stop with an error, which a Khipu test cannot say. Of the other 13 the right one was first for 4, in the first three for 8 and anywhere for 12. So one reported call is enough to start, and too little to be believed.

**A contract helps less than a value.** Contracts were rare here, so this is a remark and not a measurement: `ensures numbers.contains(result)` on `largest` let `n.abs() > best` through, as the laws of Experiment 18 let most breakages through.

## How it would be shown

Under a failing test, never applied:

```text
  ✗ string_index_of: string_index_of("héllo", "z")
    expected none, got 0
    one edit makes every test pass:
      1 | return text.index_of(part) ?? 0
        | return text.index_of(part)
    14 other edits pass as well. The next one differs here:
      should string_index_of("A", "a") give none, or 0?
```

The last two lines matter as much as the edit. The number of edits that pass says how much the tests know, and the question is the test that is missing. Without them a wrong suggestion looks exactly like a right one: 7 of the 45 were wrong, and with the `example` lines alone it was 16 of 32.

It was not built into `khipu`. It passes the threshold but is not small: 1,600 lines with the judge, of which 600 make the edits and print a syntax tree as source. Before it is, two things should change, and each needs a new held-out set:

- **Ranking.** An operation that changes nothing, such as `* 1`, `- -1` or `if` around code that gives the same without it, should never come before the text without it.
- **What it shows.** The edit alone should not be printed without the number of others and the question.

## What this does not show

- One person wrote the list of edits after reading the 63, and also the held-out mistakes. The protocol fixes the order, not the author's head. The first list has little that looks made for the 63, but the held-out result is lower.
- All functions are small and each is known to be the broken one. A failing test in a real program names a function that may only have been called by the broken one, and the search would have to try them all.
- No breakage in the 63 stopped with an error. In the held-out set `first_or` and `last_or` did, and both were repaired first.
- The recording was not used. These functions read nothing, so a recorded run is one call. For a program that reads files or answers requests the search would have to replay the run for every edit, and an edit that asks for other input than the recording has cannot be judged by it.
- Every breakage has one mistake. Two in one function would need at least a pair.
- "Right" is agreement on random inputs and edge cases, not a proof. `Math.sin(x) / Math.cos(x)` for `tan`, found in the afterthought, counts as wrong because of its last digit.
