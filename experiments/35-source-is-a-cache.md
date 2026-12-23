# Experiment 35: the source is a cache

## Context

"The source is a cache" in Experimental phase 6 of ROADMAP.md:

> throw away the body of a function and let the compiler write it again from its types, contracts and examples; if it can, the body was never the program. Closest prior work: Synquid writes functions from refinement types, and a long line of synthesis from examples; no language treats the bodies of its own library as something that can be deleted. Experiment: delete the body of every function in `src/prelude.kp`, one at a time, search for a minute with the rest of the library as building blocks, and judge the result by random comparison with the original, which the search never sees; the thesis needs 20% back. Known failures: contracts that say too little, so that the shortest function that satisfies them is not the one meant, and search that grows out of reach after a few calls

A Khipu function can already stand without its body: `khipu check` reads a signature with clauses, and `khipu test` lists it as not written yet. A `?` stands for a missing expression, and the checker says which type belongs there. What is missing is something that writes the body.

The sections up to "Results" are the protocol, committed before any search ran.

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
