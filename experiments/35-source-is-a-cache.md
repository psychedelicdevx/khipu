# Experiment 35: the source is a cache

## Context

"The source is a cache" in Experimental phase 6 of ROADMAP.md:

> throw away the body of a function and let the compiler write it again from its types, contracts and examples; if it can, the body was never the program. Closest prior work: Synquid writes functions from refinement types, and a long line of synthesis from examples; no language treats the bodies of its own library as something that can be deleted. Experiment: delete the body of every function in `src/prelude.kp`, one at a time, search for a minute with the rest of the library as building blocks, and judge the result by random comparison with the original, which the search never sees; the thesis needs 20% back. Known failures: contracts that say too little, so that the shortest function that satisfies them is not the one meant, and search that grows out of reach after a few calls

A Khipu function can already stand without its body: `khipu check` reads a signature with clauses, and `khipu test` lists it as not written yet. A `?` stands for a missing expression, and the checker says which type belongs there. What is missing is something that writes the body.

**The verdict: no.** From what the prelude says today the search writes back 9 of the 72 functions that can be judged, where 15 were needed, and two of the nine only by another door to the same code. The main finding is what it wrote instead: **for 59 functions there is a body that passes every clause and is wrong.** `list_max` may be `items.first()`, `list_sorted` may be `items.reversed()`. The contracts say too little, and the search was out of reach for only four. With one more example each, chosen against the wrong body, 15 come back, with up to three 31, and with up to seven 37, which is where this search ends.

Nothing was added to `khipu`. The search is a program of its own, in this experiment's folder.

The sections from "Hypothesis" to "What is run" are the protocol, committed before any search ran. "Settled on the practice set" was added with the program, before it saw any of the 72.

## Hypothesis, written before any search

What is written about a function besides its body is enough to write the body again, for a good part of the library.

**Threshold.** At least 20% of the chosen functions are recovered from what `src/prelude.kp` says today: the signature, `costs` and `example`. The prelude has no `requires` and no `ensures`. With 72 functions that is 15.

## The functions

`choose.py` picks them from the text of `src/prelude.kp`. A function is chosen when

1. it has a parameter and a declared result,
2. it reaches nothing outside: no `uses`, and no random numbers,
3. each parameter is made of `number`, `bool`, `string`, `list`, a type parameter and functions of these, and the result of these, `bytes` or `any`,
4. it does not give one answer for every random input. `Auth.verify` says `false` or stops for all of them.

That leaves **72 of 185**. The other 113 cannot be judged by random comparison. They take or return a record, a struct or a socket, or they reach outside. Since the roadmap says *every* function, the share of all 185 is given next to the share of the 72. For 20% of all it would take 37.

They are copied as ordinary functions, as in [Experiment 18](18-found-laws.md), with the same names: `string#len` is `string_len(text)`. 63 come from there with the clauses of [Experiment 30](30-crash-writes-the-fix.md), seven from the held-out set of Experiment 30, and `list_sort_by` and `auth_equal` are new.

**What a body is here.** Most bodies in the prelude are one call of a function in Rust, such as `return upper#(self)`. The search may not call those: a name with `#` is not Khipu, and writing `upper#(self)` again would say nothing. So the question is harder than getting the old text back. It is whether the function can be written from the *other* functions of the library.

## What the search may use

- The parameters, and `0`, `1`, `2`, `""`, `" "`, `true`, `false`, `none`, `[]`. No constant is taken from an example.
- The operators `+ - * / %`, `== != < <=`, `&& || !`, `??`, indexing a list, `[a]` and `[a, b]`, `"${a}"`, and calling a parameter that is a function.
- The chosen functions themselves, and the pure ones that take `bytes` or no parameter, such as `Math.pi()`. Not those that take or return `any`. Not `pop` and `remove`, since they change their argument and nothing written says that a function may. So `list_pop` and `list_remove` cannot come back.
- A block whose `costs` in the prelude is more than the deleted function's own `costs` is left out, and so is a loop when it says `costs 1`.
- Around these, the shapes
  - `if c { return a } return b`, when the examples take both branches,
  - `let out = a; for item in list { out = b } return out`, also with `if c` around the assignment,
  - the same with `out.push(b)` on an empty list,
  - `for item in list { if c { return a } } return b`,

  where `list` may be `range(n)`. There is no `match`: `??` and `if` cover what it could do here.

**A body must use every parameter.** The programmer named them for a reason, and without this rule the answer to `"abc".contains("b") == true` is `return true`.

Results that are the same on every example, with the same parameters used, are kept once. The order is by size, the number of names, constants, operators and calls; for a loop, how much larger its parts are than the smallest ones. The first body that passes is the answer.

A body passes when it parses and type-checks, every example holds, and `requires`, `ensures` and `costs` hold as `khipu test` judges them.

## The budget

One minute of one core for each function, everything included, and at most a million results kept. The curves below use 15 seconds.

## What counts as recovered

The first body that passes agrees with the deleted one on every edge case and on at least 10,000 random inputs. Inputs and comparison are those of Experiment 30: the same result and the same arguments afterwards, or an error from both.

## The traps

- **Recovering itself.** The search may not call the library function with the deleted name, on any type. For `string.len` that takes away `list.len`, `bytes.len` and the built-in `len`, for `number.abs` also `Math.abs`. This is stricter than needed, since `text.chars().len()` would be a fair way to write `string.len`. For `to_string` it also takes away `"${a}"`, which is `to_string` in another spelling.
- **Another door to the same room.** A body can still reach the same Rust code under another name. I read every recovered body for that and give the count without them.
- **Listing the examples.** `if n == 4 { return 2 }` passes and says nothing. No constant comes from the examples, so only 0, 1 and 2 could be listed, and the judge would show it.
- **A judge that sees nothing.** Each original must give at least two different answers on the judge's inputs. The number of random inputs that give a value is reported.
- **A property that no input shows.** `Auth.equal` takes the same time wherever two strings differ. If `a == b` comes back, it counts as recovered by the rule and is not what was meant.
- **Fitting the program to the functions.** I know the 72 and have read their bodies. The program is written and timed on `practice.kp`, a dozen small functions that are in neither set, and frozen by a commit before it sees any of the 72. If it has to be mended after that, this page says so.

## What is run

1. **Today's clauses.** The 72 with what `src/prelude.kp` says. This decides.
2. **Everything written.** The same with the values that the reference and `src/stdlib/tests.rs` give, collected in Experiment 30 in `written.kp`.
3. **More examples, at random.** For the functions whose first answer in run 1 was wrong: 1, 4 and 16 more values of the original at random inputs. A function that was recovered stays recovered, since a body that passed before the right one with more examples would have passed with fewer. One for which nothing was found stays that way for the same reason.
4. **More examples, well chosen.** Again for the wrong ones: the original answers the first input on which the found body differs from it, the search runs again, and so on up to ten times. This tells contracts that say too little from a search that does not reach.
5. **Another body.** For each of the 72, run 1 again, now looking for a body that passes and differs from the original on some input. This is what a check in the tool would do, and it knows the real body.
6. **Held out.** Runs 1 and 2 on the 17 functions of Experiment 30's held-out set that are not in the prelude. They come from `examples/`, the book and the reference, and were chosen for that experiment. Five of them have an `ensures`. The share is compared with that of the 72.

For each function the write-up says recovered, wrong with a call that shows it, or nothing found, with the time and the number of candidates.

## Settled on the practice set

`practice.kp` has 13 functions, with bodies in `practice-bodies.kp`. The program was written and corrected on them alone. What they settled:

- **Size.** A call through a module, such as `Math.sin(x)`, counts one more than a method, since it names the module too. A loop of size 1 comes after the expressions of size 3. Counted by its parts alone a loop came first nearly always, and `n * 3` was written as a loop.
- **Memory.** The results kept are limited to 200 MB as counted by the program, 50 MB for each kind of loop, and one result to about 5 KB. This is less than the million results allowed above. When the limit is reached the search goes on, but builds only on what it has kept. The first versions had no such limits, and a loop with `out = out + out` filled the memory.
- **Inputs from promises.** For a function with an `ensures`, eight random inputs that meet its `requires` join the examples, and the `ensures` must hold there. No function of the 72 has one.
- **An example is used twice**: as a quick test of each result, when its text calls the function once, and as it is written, when a body has passed the quick test.
- **Another body** (run 5) is one that differs from the original on one of 500 random inputs. A body that differs only elsewhere is taken for the same.

On the practice set the first body was right for four of the 13, wrong for eight, and `unreachable`, which returns two strings that no constant gives, used its whole minute on 200 million candidates.

## Results

Six runs with the program of the commit "frozen here", on 23 and 24 December 2026. Every original passes everything written about it, and gives different answers on the judge's inputs. For 63 of the 72 all 10,000 random inputs that were compared give a value. The other nine stop with an error for many inputs, which is compared too; `list_remove` has the fewest with a value, 1,387.

| run | functions | right | wrong | nothing found |
|---|---:|---:|---:|---:|
| 1. today's clauses | 72 | **9 (12.5%)** | 59 | 4 |
| 2. everything written | 72 | 16 (22%) | 39 | 17 |
| 6. held out, `example` and `ensures` | 17 | 7 (41%) | 5 | 5 |
| 6. held out, everything written | 17 | 9 (53%) | 5 | 3 |

**15 were needed and 9 came back.** Of all 185 functions that is 5%. More time could not change the answer: with the four functions for which nothing was found it would be 13.

In run 1 a body was found after 2 ms in the median and 6.2 seconds at most. The searches that ran the whole minute tried 3.4 million candidates a second. The 72 searches took 252 seconds together, 240 of them for the four that found nothing.

### Which ones came back

- **Five take a function**: `list_map`, `list_filter`, `list_reduce`, `list_find`, `list_count`. There are eight such functions among the 72, and four of the other 64 came back. In `fn list_map<T, U>(items: list<T>, f: fn(T) -> U) -> list<U>` the only way to get a `U` is to call `f` on an item, so the signature says nearly everything.
- `list_is_empty` is `items == []`, and `string_to_string` is `return text`, the first candidate of all.
- `number_to_string` and `bool_to_string` came back as `[n].join("")`. That is another door to the same room: `join` writes each item as `to_string` does. **Without them it is 7.**

No recovered body lists the examples.

### 59 bodies that pass everything and are wrong

This is the main finding. For 59 of the 63 others the search did not run out of reach. It found a body that parses, type-checks, passes every clause the prelude has for the function, and does something else, half of them within 2 ms. Each function has one `example` with one call in it, and that is little to go by:

| function | its example | passes too |
|---|---|---|
| `list_max` | `list_max([3, 1]) == 3` | `items.first()` |
| `list_min` | `list_min([3, 1]) == 1` | `items.last()` |
| `list_sorted` | `list_sorted([2, 1])[0] == 1` | `items.reversed()` |
| `list_all` | `list_all([1, 2], fn(v) { return v > 0 }) == true` | `items.any(check)` |
| `string_starts_with` | `string_starts_with("abc", "ab") == true` | `text.contains(part)` |
| `auth_equal` | `auth_equal("abc", "abc") == true` | `a.contains(b)` |
| `number_round` | `number_round(2.5) == 3` | `n.ceil()` |

By my reading 18 of the 59 are mistakes that a person could make: those seven, `string_ends_with`, `string_repeat`, `string_replace`, `math_round`, `list_first`, `list_any`, `list_pop`, `list_remove`, `list_slice` and the two `abs`, which are `-n`. The others are noise, like `n.to_string().len()` for `ceil`. All 59 are in the table at the end, each with a call that shows it.

With everything that the reference and the tests say, seven more came back: `string_len`, `string_is_empty`, `string_chars`, `number_min`, `number_clamp`, `list_first`, `list_all`. For 13 others the wrong body fell and no other came. That is 22%, above the threshold, but the threshold was set for what the source says.

### What one more example buys

Runs 3 and 4 were run on the 59 wrong ones, all of them. The nine right ones are counted in every column.

| values of the original added for each function | 0 | 1 | 2 | 3 | 4 | 7 | 16 |
|---|---:|---:|---:|---:|---:|---:|---:|
| at random inputs | 9 | 10 | | | 28 | | 30 |
| at the first input where the found body is wrong | 9 | 15 | 23 | 31 | 34 | 37 | |

- **One well-chosen example for each function reaches the 20%, and three reach 43%.** A single random one adds next to nothing, four give 39%, and with twelve more hardly anything is added: what is still wrong then differs in cases that random inputs seldom meet. `auth_equal` was still `b.contains(a)` after 16.
- After at most eight rounds nothing was wrong any more. 28 of the 59 were right, for 29 no body was found within 15 seconds, and for two, `number_sqrt` and `Math.sqrt`, the answer was `n.pow(1 / 2)`. It differs only where the original stops with an error, and an example cannot say that a call must fail.
- So with good examples half of the 72 come back, 37, and the other half is out of reach: `sin`, `cos`, `tan`, `atan2`, `log`, `exp` and `pow`, which the library can say in other words but not to the last bit (`Math.sin(x) / Math.cos(x)` misses `Math.tan(4)` by one unit in the last place), `list_pop` and `list_remove`, which the protocol excludes, and longer programs such as `json_parse`, `match_path`, `string_trim` and `string_slice`.
- **`auth_equal` came back as `a == b`**, as the traps said. It gives the right answer for every input and lets an attacker measure how much of a secret is right. The judge counts it, and no example can object.
- Some of the 28 are bodies that nobody would write: `string_ends_with` is `text.repeat(2).contains(part + text)`, `number_min` is `n.clamp(n, other)`. They are right.

### A mistake in the program, found afterwards

With 16 random examples nothing was found for `string_len`, although the body found with four is right. A loop's parts are compared in 16 sample situations. With 16 examples or more, each gave one situation, always with its first item and the same first value of `out`. That value was often 0, so `out + 1` could not be told from `1 - out`, and only one of the two was kept. The program in the folder now takes different items and values. Runs 1 and 3 were repeated with it. Run 1 gives the same 72 bodies, so the verdict is not touched. In run 3 `string_len` and `list_max` are right after 16 random examples, which makes 32 instead of 30, and the counts after 1 and 4 stay the same. Run 2 was not repeated to the end; its functions have eight examples at most, which give at least two situations each.

The numbers above are those of the frozen program, except where it says otherwise. The largest result kept, 5 KB, was suspected first. With 100 KB nothing more was recovered, in a run that was stopped after 52 of the 59 functions.

### Held out

| function | today | body | everything written | body |
|---|---|---|---|---|
| `divide` | right | `a / b` | right | the same |
| `average` | right | `numbers.sum() / numbers.len()` | right | the same |
| `clamp01` | right | `x.clamp(0, 1)` | right | the same |
| `largest` | wrong | `let out: number = 0 for each in numbers { out = each } return out` | right | `let out: number = 0 for each in numbers.sorted() { out = each } return out` |
| `unique` | nothing |  | wrong | `names.slice(0, 2)` |
| `first_or` | right | `let out: T = fallback for each in items.reversed() { out = each } return out` | right | the same |
| `last_or` | right | `let out: T = fallback for each in items { out = each } return out` | right | the same |
| `safe_div` | wrong | `[a].index_of(b)` | right | `(a / b).to_string().to_number()` |
| `sum_list` | right | `items.sum()` | right | the same |
| `count_long` | wrong | `let out: number = 2 for each in words { out = out } return out` | wrong | the same |
| `absolute` | right | `n.abs()` | right | the same |
| `common` | nothing |  | wrong | `let out: list<number> = b for each in a { out = [2, each] } return out` |
| `describe` | nothing |  | nothing |  |
| `longest` | wrong | `let out: number = 0 for each in lines { out = each.len() } return out` | wrong | the same |
| `greet` | nothing |  | nothing |  |
| `is_even` | wrong | `n == n` | wrong | `2 == n.sqrt()` |
| `shout` | nothing |  | nothing |  |

The share is higher than for the 72, 41% against 12.5%, and that is no sign that the method is better than it looks. These are functions of users, and the library already holds most of them: `sum_list` is `items.sum()`. The five with an `ensures` had four recovered with today's clauses and all five with everything written, against 3 and 4 of the other 12. An `ensures` brings eight random inputs with it. `unique` and `common` have no `example`, so there was nothing to search with. `greet`, `shout` and `describe` hold texts that the search has no way to know.

## What it means

**The claim does not hold for this library.** A body is a cache only if the rest says what it computes. Here the rest says it for one function in eight, and mostly where the type does the work. What is written next to a body is a sample of what it does, for a reader who already guesses the rest from the name. The search has no names, and shows how much of the meaning was in them.

With up to three examples chosen against the wrong bodies, it holds for four functions in ten. But someone had to answer them, and here it was the deleted body. The other half stays out of reach of a small search, and there the body is the program. `auth_equal` shows a third kind, where the body is right for a reason that no clause can state.

### Is anything worth having in the tool?

Run 5 asked for a body that passes and differs from the real one. It found one for **68 of the 72**, in 4 ms in the median, for 57 of them in under 100 ms. That includes all nine that had been recovered: `list_find` may as well return the last match, and `list_filter` may be `items.slice(0, items.count(keep))`.

- **Not as a warning.** It would appear at nearly every function, so it says nothing about any one of them.
- **Perhaps as an answer to a question about one function**: "your examples also allow `text.contains(part)`; `string_starts_with("ab", "b")` tells them apart". The line can be pasted as the next `example`. It needs no trust in the search, since the body in the file gives the answer. Run 4 shows what such lines are worth: up to three of them bring back 22 more functions, where one at random brings back one.
- 36 of the 68 are expressions of at most three names and calls, with no loop. A check that tries only those would be a small part of this program, which has about 2,200 lines. Nobody has asked for it, and it is not built.

### What would be worth doing instead

1. **A second `example` in the prelude** for the 18 functions above, where the one line allows a body that a person could write by mistake. The table at the end has the call for each. For `repeat`, `pop` and `remove` it has to be a `test`, since an `example` cannot say that a call fails or what is left in the list. This is the part I would do.
2. **`khipu test` could say which `example` lines are weak**, by trying bodies of at most three names and calls when asked about one function. Only worth it if someone wants it after the first point.
3. Not a larger search. For 59 functions the first answer was wrong, and a faster search finds the wrong answer sooner.

## What it does not show

- The search is a small one. A better one, with constants from the examples, two loops or a larger budget, would find more in the second half. It would not help run 1, where the first answer was wrong for 59.
- "First" depends on the order. Another order of the same candidates would have other luck. A loop or a module function was made a little dearer on the practice set, before the 72 were seen.
- 113 of the 185 functions were not tried, since random comparison cannot judge them.
- The functions were copied out of the prelude under names such as `list_len`. The search did not use the names.
- Agreement on 10,000 random inputs is not a proof.
- The times are from a machine that ran other jobs at the same time.

## All 72

"Today" is run 1, "everything written" run 2, "chosen examples" run 4.

| function | today | first body that passes | the call that tells it apart | ms | tried | everything written | chosen examples |
|---|---|---|---|---:|---:|---|---|
| `string_len` | wrong | `let out: number = 1 for each in text.lines() { out = out + 2 } return out` | `string_len("") is 0, gives 1` | 5 | 11,546 | right | right after 1 |
| `string_is_empty` | wrong | `text.contains(text)` | `string_is_empty(" ") is false, gives true` | 1 | 138 | right | right after 1 |
| `string_upper` | nothing |  |  | 60,000 | 267,415,310 | nothing |  |
| `string_lower` | nothing |  |  | 60,002 | 198,816,169 | nothing |  |
| `string_trim` | wrong | `text[1]` | `string_trim("") is "", gives error: index 1 is out of range, the length is 0` | 1 | 505 | wrong | nothing after 3 |
| `string_split` | wrong | `[text, separator]` | `string_split("", "") is [], gives ["", ""]` | 1 | 625 | nothing | nothing after 2 |
| `string_lines` | wrong | `text.split(text)` | `string_lines(" ") is [" "], gives ["", ""]` | 1 | 123 | wrong | nothing after 8 |
| `string_chars` | wrong | `text.split(text)` | `string_chars(" ") is [" "], gives ["", ""]` | 1 | 123 | right | right after 1 |
| `string_contains` | wrong | `text != part` | `string_contains("", "") is true, gives false` | 1 | 564 | wrong | right after 3 |
| `string_starts_with` | wrong | `text.contains(part)` | `string_starts_with("ab", "b") is false, gives true` | 1 | 183 | wrong | right after 4 |
| `string_ends_with` | wrong | `text.contains(part)` | `string_ends_with("ab", "a") is false, gives true` | 1 | 183 | wrong | right after 6 |
| `string_replace` | wrong | `text.split(old).join(new)` | `string_replace("ab", "", " ") is "ab", gives "a b"` | 3 | 12,277 | wrong | right after 4 |
| `string_index_of` | wrong | `part.split(text).len()` | `string_index_of("", " ") is none, gives 1` | 2 | 1,631 | wrong | nothing after 6 |
| `string_slice` | wrong | `text[start] + text[end.sqrt().ceil()]` | `string_slice("", 0, 0) is "", gives error: index 0 is out of range, the length is 0` | 6,161 | 22,599,368 | nothing | nothing after 1 |
| `string_repeat` | wrong | `let out: string = "" for each in range(count) { out = text + out } return out` | `string_repeat("", -1) is error: repeat needs a count of 0 or more, got -1, gives ""` | 10 | 18,222 | wrong | nothing after 4 |
| `string_to_number` | wrong | `text.is_empty().to_string().len().pow(2) / 2` | `string_to_number("") is none, gives 8` | 353 | 960,000 | nothing | nothing after 1 |
| `string_to_bytes` | wrong | `bytes([0, text.len()])` | `string_to_bytes("") is <0 bytes>, gives <2 bytes>` | 2 | 4,400 | nothing | nothing after 1 |
| `bytes_from` | wrong | `" ".repeat(values.len()).to_bytes()` | bytes_from([0]) is the byte 0, gives the byte 32 | 4 | 4,326 | nothing | nothing after 1 |
| `string_to_string` | **right** | `text` |  | 1 | 1 | right |  |
| `number_to_string` | **right** | `[n].join("")` |  | 1 | 1,413 | right |  |
| `number_sqrt` | wrong | `n.min(2)` | `number_sqrt(-1) is error: sqrt needs a number of 0 or more, got -1, gives -1` | 1 | 230 | wrong | only an error differs |
| `number_floor` | wrong | `n.sqrt().ceil()` | `number_floor(-1) is -1, gives error: sqrt needs a number of 0 or more, got -1` | 2 | 202 | wrong | right after 3 |
| `number_ceil` | wrong | `n.to_string().len()` | `number_ceil(0) is 0, gives 1` | 2 | 90 | wrong | right after 3 |
| `number_round` | wrong | `n.ceil()` | `number_round(-0.5) is -1, gives -0` | 2 | 45 | wrong | nothing after 8 |
| `number_abs` | wrong | `-n` | `number_abs(1) is 1, gives -1` | 1 | 74 | wrong | right after 1 |
| `number_pow` | wrong | `n + (exponent + exponent)` | `number_pow(0, 0) is 1, gives 0` | 3 | 13,998 | nothing | nothing after 2 |
| `number_min` | wrong | `other % n` | `number_min(0, 0) is 0, gives NaN` | 1 | 520 | right | right after 3 |
| `number_max` | wrong | `let out: number = n for each in range(other) { out = out } return out` | `number_max(0, 1) is 1, gives 0` | 1 | 758 | wrong | right after 4 |
| `number_clamp` | wrong | `let out: number = high for each in [n, low] { out = out } return out` | `number_clamp(0, 0, 1) is 0, gives 1` | 2 | 5,209 | right | right after 2 |
| `bool_to_string` | **right** | `[value].join("")` |  | 1 | 996 | right |  |
| `list_len` | wrong | `Math.log(items.join("").to_number() ?? 0).sqrt().ceil()` | `list_len([]) is 0, gives error: log needs a number above 0, got 0` | 2,740 | 11,354,903 | wrong | nothing after 2 |
| `list_is_empty` | **right** | `items == []` |  | 3 | 375 | right |  |
| `list_pop` | wrong | `items.last()` | list_pop([0]) leaves [], this leaves [0] | 3 | 68 | nothing | nothing after 1 |
| `list_remove` | wrong | `items[index]` | list_remove([0], 0) leaves [], this leaves [0] | 4 | 611 | nothing | nothing after 1 |
| `list_first` | wrong | `items[0]` | `list_first([]) is none, gives error: index 0 is out of range, the length is 0` | 3 | 435 | right | right after 1 |
| `list_last` | wrong | `items[1]` | `list_last([]) is none, gives error: index 1 is out of range, the length is 0` | 3 | 436 | wrong | right after 2 |
| `list_contains` | wrong | `items.last() == item` | `list_contains([2, 1], 2) is true, gives false` | 4 | 2,230 | wrong | right after 2 |
| `list_index_of` | wrong | `let out: number? = "${item}".len() for each in items { out = out } return out` | `list_index_of([], 0) is none, gives 1` | 5 | 3,144 | wrong | right after 3 |
| `list_slice` | wrong | `let out: list<T> = [] for each in range(end - start) { out.push(items[each]) } return out` | `list_slice([], 0, 1) is [], gives error: index 0 is out of range, the length is 0` | 264 | 1,000,455 | nothing | nothing after 2 |
| `list_concat` | wrong | `let out: list<T> = other for each in items { out = [each, each] } return out` | `list_concat([0], []) is [0], gives [0, 0]` | 18 | 3,330 | nothing | nothing after 2 |
| `list_reversed` | wrong | `let out: list<T> = items for each in items { out = [each] } return out` | `list_reversed([1, 1]) is [1, 1], gives [1]` | 6 | 638 | wrong | nothing after 1 |
| `list_sorted` | wrong | `items.reversed()` | `list_sorted([1, 2]) is [1, 2], gives [2, 1]` | 3 | 72 | wrong | nothing after 1 |
| `list_join` | wrong | `"${items.first()}" + (separator + "${items.last()}")` | `list_join([], "") is "", gives "nonenone"` | 1,823 | 7,814,752 | nothing | nothing after 1 |
| `list_sum` | wrong | `items.concat(items).len()` | `list_sum([0]) is 0, gives 2` | 4 | 1,212 | wrong | right after 1 |
| `list_min` | wrong | `items.last()` | `list_min([1, 2]) is 1, gives 2` | 3 | 63 | wrong | right after 5 |
| `list_max` | wrong | `items.first()` | `list_max([1, 2]) is 2, gives 1` | 3 | 60 | wrong | right after 7 |
| `list_map` | **right** | `let out: list<U> = [] for each in items { out.push(f(each)) } return out` |  | 8 | 3,106 | right |  |
| `list_filter` | **right** | `let out: list<T> = [] for each in items { if keep(each) { out.push(each) } } return out` |  | 13 | 16,227 | right |  |
| `list_reduce` | **right** | `let out: A = start for each in items { out = f(out, each) } return out` |  | 12 | 15,700 | right |  |
| `list_find` | **right** | `items.filter(matches).first()` |  | 5 | 1,578 | right |  |
| `list_any` | wrong | `!items.all(check)` | `list_any([0], fn(v: number) -> bool { return v > 1 }) is false, gives true` | 5 | 2,431 | wrong | right after 3 |
| `list_all` | wrong | `items.any(check)` | `list_all([], fn(v: number) -> bool { return v > 1 }) is true, gives false` | 4 | 368 | right | right after 2 |
| `list_count` | **right** | `items.filter(check).len()` |  | 6 | 1,495 | right |  |
| `list_sort_by` | wrong | `let out: list<T> = key(items[0]) for each in items { out = [each] } return out` | `list_sort_by([], fn(v: number) -> number { return v * 2 }) is [], gives error: index 0 is out of range, the length is 0` | 91 | 316,845 | nothing | nothing after 1 |
| `math_sqrt` | wrong | `Math.log(x).ceil()` | `math_sqrt(0) is 0, gives error: log needs a number above 0, got 0` | 1 | 1,039 | wrong | only an error differs |
| `math_pow` | wrong | `x + (exponent + exponent)` | `math_pow(0, 0) is 1, gives 0` | 4 | 13,998 | wrong | nothing after 1 |
| `math_abs` | wrong | `-x` | `math_abs(1) is 1, gives -1` | 1 | 74 | wrong | right after 2 |
| `math_floor` | wrong | `x.sqrt().ceil()` | `math_floor(-1) is -1, gives error: sqrt needs a number of 0 or more, got -1` | 1 | 202 | wrong | right after 2 |
| `math_ceil` | wrong | `x.to_string().len()` | `math_ceil(0) is 0, gives 1` | 1 | 90 | wrong | right after 2 |
| `math_round` | wrong | `x.ceil()` | `math_round(-0.5) is -1, gives -0` | 1 | 45 | wrong | nothing after 7 |
| `math_min` | wrong | `b % a` | `math_min(0, 0) is 0, gives NaN` | 1 | 520 | wrong | right after 2 |
| `math_max` | wrong | `let out: number = a for each in range(b) { out = out } return out` | `math_max(0, 1) is 1, gives 0` | 1 | 758 | wrong | right after 3 |
| `math_sin` | wrong | `x` | `math_sin(1) is 0.8414709848078965, gives 1` | 1 | 1 | wrong | nothing after 2 |
| `math_cos` | wrong | `x.to_string().len()` | `math_cos(1) is 0.5403023058681398, gives 1` | 1 | 94 | wrong | nothing after 1 |
| `math_tan` | wrong | `x` | `math_tan(1) is 1.557407724654902, gives 1` | 1 | 1 | wrong | nothing after 2 |
| `math_atan2` | wrong | `y.pow(x)` | `math_atan2(0, 0) is 0, gives 1` | 2 | 250 | wrong | nothing after 1 |
| `math_log` | wrong | `(0).pow(x)` | `math_log(0) is error: log needs a number above 0, got 0, gives 1` | 2 | 230 | wrong | nothing after 1 |
| `math_exp` | wrong | `x.to_string().len()` | `math_exp(1) is 2.718281828459045, gives 1` | 1 | 94 | wrong | nothing after 3 |
| `json_parse` | nothing |  |  | 60,000 | 184,132,685 | nothing |  |
| `html_escape` | nothing |  |  | 60,004 | 155,200,840 | nothing |  |
| `auth_equal` | wrong | `a.contains(b)` | `auth_equal(" ", "") is false, gives true` | 1 | 183 | wrong | right after 3 |
| `match_path` | wrong | `let out: list<list<string>>? = none for each in path.chars() { out = [[pattern, each]] } return out` | `match_path("", "") is [], gives none` | 34 | 97,172 | nothing | nothing after 1 |

## How to run it

`src/` of Khipu is unchanged. `Cargo.toml` takes `khipu` from this repository and needs nothing that is not already in its lock file.

```
cd experiments/35-source-is-a-cache
python3 choose.py /tmp/rewrite
cargo build --release
R=$PWD/target/release/rewrite
cd /tmp/rewrite
$R check written.kp bodies.kp
$R search written.kp clauses > found.jsonl
$R judge written.kp bodies.kp clauses found.jsonl > today.jsonl
$R random written.kp bodies.kp clauses today.jsonl > random.jsonl
$R chosen written.kp bodies.kp clauses today.jsonl > chosen.jsonl
$R another written.kp bodies.kp clauses today.jsonl > another.jsonl
```

Without `clauses` the search uses everything written. Names after it search only those functions. `held-out-written.kp` and `held-out-bodies.kp` take the same commands, and `table.py` prints any of the results.
