# Experiment 30: the crash writes the fix

## Context

"The crash writes the fix" in Experimental phase 6 of ROADMAP.md:

> when a program fails, rewind its recording, try thousands of small edits of the source against it, and print the edit with which the run, the contracts and the tests all pass. It is shown and never applied. Closest prior work: GenProg, and Itzal, which searches for patches of uncaught exceptions in production (Durieux and others).

Khipu has most of the parts. `khipu test` runs every `example` and `test`, calls functions with contracts on random inputs and measures `costs`. A program can be parsed, checked and run in microseconds inside one process, with a budget that stops endless loops. What is missing is the search, and nobody knows whether its first answer is any good.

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

They are the 24 functions of `held-out-library.kp`: the seven list functions `src/prelude.kp` writes in Khipu, and every pure, typed function of `examples/`, the book and the reference that stands on its own and has a value printed or tested next to it, less those that are one operator or a copy of another. `held-out-broken.kp` has one mistake in each, written by hand without trying it against the search, and `held-out-written.kp` what is said about them. All 24 originals pass theirs. Where a page prints a value and the function has no clause of its own, the value is written as an `example`. Some mistakes are ones I expect no edit of the list to repair, such as a missing space inside a string.
