# Experiment 17: complexity is a contract

## Context

From the Experimental section of ROADMAP.md:

> Complexity is a contract: `costs n * log(n)` next to `requires` and `ensures`. The function declares its complexity class in terms of its arguments; `khipu test` runs the `example` blocks at several sizes, fits the measured times, and fails the test when the fit is a worse class than the contract, so an accidental quadratic is a failing test, not a production incident.

`khipu test` already makes random arguments for functions with contracts and runs each call in the interpreter with a budget, which counts loop turns and calls to give other tasks their turn. That count is there for free, and it is the same on every run. So there are two things to try: the times the roadmap asks for, and the count.

## Hypothesis, written before any measurement

A function that says `costs n`, `costs n * log(n)` or `costs n * n` can be held to it by `khipu test`, which runs it at several sizes and looks at how the cost grows.

**Threshold.** For `map`, `filter` and `sorted` of the standard library, over 100 runs on this machine while other programs run: the right class is reported as broken in under 1% of the runs, and the class below the right one (`sorted` declared as `n`) is reported as broken in the other 99%. A way of measuring that misses either half is not built.

**Two ways of measuring.** Wall time, as the roadmap describes; and a count of work, loop turns and calls in the interpreter plus the items and bytes the built-in functions touch, with native code off.

**Two rules, both fixed in advance and both applied to both measurements.**

1. *Share.* Divide the cost at each size by the promised class at that size. Over the last three doublings the share may not have grown by more than 10%, unless it is levelling off, which means the last doubling added less than 0.6 of the average one.
2. *Fit.* Fit `a + b * class(n)` for each class by least squares on the relative error, and report the class with the smallest error. This is the roadmap's sentence.

Sizes double from 16 to 4096, or until a run has done half a million units of work. Time takes the smallest of seven interleaved repeats, each at least 0.1 ms long. Each function gets three lists: mixed, sorted, and all the same; the worst of the three counts.

Beside the three functions there are others that keep their class, for false alarms, and others that are deliberately in the wrong one, for misses.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23, 04:10 to 05:15 |
| branch | `experiment-17` from `main` (0376066) |
| cpu | Apple M5 |
| os | macOS 27.2.1 |

The side project `experiments/17-complexity-contract/` holds the functions (`functions.txt`) and the program that runs them. `count` or `time`, the kind of function, the number of runs, the largest size:

```
cd experiments/17-complexity-contract && cargo build --release
./target/release/complexity count library 100 4096
FIRST=5000 SHUFFLED=1 ./target/release/complexity count all 100 4096
./target/release/complexity time library 100 65536
```

`FIRST` is the first seed, `SHUFFLED` takes shuffled lists in place of the arithmetic sequence of the first runs, and `POINTS` prints every measured point.

*Busy* means that other builds and measurements ran at the same time, with a load average from 2 to 10. Until 04:30 such runs were kept on the efficiency cores, and after that they ran at low priority on all cores. *Quiet* means that no other experiment ran, with a load average around 3 from the rest of the system. The machine was never overloaded, so a harder kind of busy was not tried.

## What was built to measure

- `charge(units)` in `src/value.rs` adds to a counter. The helpers that copy a list or a string for a built-in function, the comparisons of a sort, `==`, a string that is copied because something else still holds it, and the search for a field in a record call it.
- `Interpreter::work_of` runs a call with native code off and returns the loop turns, the calls and the charged units together.

Counting every bytecode instruction as well was tried with a one-line patch. It made the verdicts worse, not better: five instructions around each cheap turn dilute the comparisons of a sort. `sort_by` was named `n` in 5 runs of 5 by the fit, and `xs.map(f).sorted()` declared as `n` passed. It was not kept.

## Results of the two ways, with the rules set in advance

100 runs of each function. *False* counts the runs in which the right class was reported as broken. *Caught* counts the runs in which `sorted` declared as `n` was reported as broken.

| measured | largest size | rule | map, false | filter, false | sorted, false | sorted as `n`, caught |
|---|---|---|---|---|---|---|
| **count, busy** | 4096 | fit | 0 | 0 | 0 | **100** |
| count, busy | 4096 | share | 0 | 0 | 0 | 86 |
| time, quiet | 4096 | fit | 0 | 1 | 0 | 93 |
| time, busy | 4096 | fit | 21 | 26 | 3 | 88 |
| time, quiet | 4096 | share | 0 | 0 | 0 | 0 |
| time, busy | 4096 | share | 3 | 2 | 0 | 0 |
| time, quiet | 65536 | fit | 0 | 0 | 0 | 100 |
| time, busy | 65536 | fit | 0 | 0 | 0 | 100 |

The count with the fit meets the threshold. The same seeds give the same numbers in another process, whether the machine is busy or not.

Time does not meet it at the sizes set in advance. The sizes up to 65536 were tried afterwards, because at 4096 a call still spends a large part of its time on starting, about 15 µs, and with them the roadmap's own method passes on these three functions too. What speaks against it then is the rest of the table below: `xs[xs.len() - 1]`, declared `1`, was reported in 9 runs of 10, a quadratic function takes seconds at that size (`insertion_sort` finished one run in the time given to ten), and a verdict near the edge changes from one run to the next.

## The rule had to change

The fit names a class for any set of points, also when none fits. A function whose work is a small number that depends on what is in the list, such as `if xs[xs.len() - 1] % 2 == 0 { return xs[1].abs().abs() }`, has points like 3, 5, 3, 3, 5, and the fit gave it a growing class in 13 runs of 20. In a test runner that is a false alarm. So the rule in `khipu test` is not one of the two above, and it was chosen after seeing results:

1. A first change asked that the better class have less than a quarter of the squared error. It missed `sorted` declared as `n` in 15 runs of 100, below the threshold, and was dropped.
2. The next asked that the work for each unit of the promise be higher at each of the three largest sizes than at any of the three smallest, that the work grow at least 1.5 times as much as promised, and that another class fit better. (A bound of 15% on the error in place of the first condition was dropped at once: it missed `100 * n + n * n`.) It met the threshold with 99 of 100, but missed `sorted` on the one list the feature's own test uses. The reason was a negative constant: `15 * n - 140` follows `n * log(n)` closely between 16 and 4096.
3. The last keeps the second, does not let the constant go below 0, since no function does less than nothing, and asks for less than half the squared error. This is `outgrown` in `src/cost.rs`.

Choosing a rule by its results can fit it to those results. So the numbers below are from seeds that no earlier run used (5000 to 5099), on shuffled lists. The functions marked *new* still helped to choose between the second rule and the last. Only those marked *newest*, written together with the last rule and before it was run on them, are a test it could not have been fitted to.

## Results of the final rule

By count, busy, 100 runs each. The library functions: 0 false of 100 for `map`, `filter` and `sorted`, and 100 of 100 caught for `sorted` as `n`.

Functions that keep their class, 100 runs of each:

| group | functions | false alarms, final rule | false alarms, fit |
|---|---|---|---|
| first | 13: `reduce`, `sort_by`, `contains`, `reversed`, `join`, binary search, merge sort, insertion sort and others | 0 of 1300 | 0 of 1300 |
| added for the rule | jitter | 5 of 100 | 44 of 100 |
| added for the rule | keeps the first 1000 different items, then only copies | 100 of 100 | 100 of 100 |
| added for the rule | 3 others | 0 of 300 | 12 of 300 |
| new | 7: digits of a number, halvings, collatz of each item, closest pair and others | 0 of 700 | 38 of 700 |
| newest | 4: a merge, longest run, a climb up a heap, a choice of three | 2 of 400 | 19 of 400 |

Functions declared in a class below their own, 100 runs of each:

| group | functions | missed |
|---|---|---|
| first | `contains` in a loop, a template that grows, nested loops, `concat` in a loop, `first` in a loop, a queue taken from the front, `text[i]` in a loop, a sort that is not needed, a sort in a loop, quicksort with the first item as pivot, a search that slices, and 3 others | 0 of 1400 |
| first, 20 turns of work for each item | then a quadratic part | 0 of 100 |
| first, 300 turns of work for each item | then a quadratic part | 0 of 100 |
| first, 300 turns of work for each item | then nested loops over a hundredth of the items | **100 of 100** |
| first, 20 or 300 turns of work for each item | then a sort | **200 of 200** |
| new | 7: `insert` at 0, `index_of` in a loop, `slice(0, i).sum()`, `join` on every turn, a sort for the median and others | 0 of 700 |
| newest | 4: `remove(0)`, `count` for each item, a binary search for each item, a sort on every turn | 0 of 400 |

Three things follow from the tables.

- **A constant can hide a class.** With 300 turns for each item, the part of the sort that grows is about 3% of the work at 4096, and none of the rules saw it. With 20 turns the work for each item rises by 1.3 over all the sizes, less than the rule asks. Larger sizes help little, since `log(n)` grows by one for each doubling.
- **A constant can also fake one.** The function that keeps the first 1000 different items is linear, and quadratic up to 1000 items. It is reported on every run. Declaring it honestly, as `costs 1000 * len(xs)`, does not help, since constants are not measured.
- **Jitter is still an alarm sometimes**, 5% for a function made to provoke it. Because `khipu test` always makes the same lists, such a function passes always or fails always; it does not fail one build in twenty.

## What was built in the language

```js
fn unique(xs: list<number>) -> list<number>
    costs len(xs)
{
    let seen: list<number> = []
    for x in xs {
        if !seen.contains(x) {
            seen.push(x)
        }
    }
    return seen
}
```

```
error[K505]: unique costs len(xs), but 8 times len(xs) took 62 times the work, like len(xs) * len(xs)
```

- **Syntax.** An amount is made of numbers, number parameters, `len(...)` of a list or string, and `log(...)`, added and multiplied. Fields of a struct work too, as in `costs len(self.items)`. There is no bare `n` unless a parameter has that name, so the clause always says what grows. `costs` is a clause only when a number or a name follows it, so programs that use it as a name still parse; the price is that an amount cannot start with a parenthesis.
- **What grows.** Everything the amount names together, then each alone, then the lists it does not name, then the numbers it does not name. Lists and strings are tried shuffled, in order, in reverse and all the same. Quicksort is caught by the second.
- **Where the arguments come from.** The machinery of the random calls, not the `example` blocks as the roadmap says: an example has one size and nothing says how to make it larger. A function that touches a file, the network or a global is not called, by the same check.
- **Errors.** K314 for an amount that is not one, K505 for work that outgrew it.
- **The standard library.** The 25 list methods of `src/prelude.kp` say what they cost, and `khipu test src/prelude.kp` and a unit test hold them to it.
- The checker, the formatter, `khipu api`, the tree-sitter grammar, the VS Code grammar, the site's highlighting, the reference, the book, the tour and the audit know the clause.

## What it costs a program that does not use it

Base and branch run in turn at the suite's sustained sizes, native code on, median and range of 11 runs (9 where marked *). `builtins` is made for this: it sorts 2000 numbers, sorts them by a key, and sorts and joins 2000 strings, 100 times.

| benchmark | base | with `charge` |
|---|---|---|
| empty | 4.4 ms (4.2 to 4.7) | 4.5 ms (4.3 to 4.7) |
| sieve | 17.2 ms (16.9 to 17.5) | 17.4 ms (17.2 to 18.0) |
| lists | 14.5 ms (14.2 to 15.1) | 14.4 ms (14.2 to 14.6) |
| strings | 26.7 ms (26.5 to 27.5) | 26.7 ms (26.6 to 27.2) |
| builtins | 44.4 ms (43.7 to 45.4) | 45.9 ms (45.3 to 47.0) |
| fib * | 20.9 ms (20.2 to 22.1) | 21.0 ms (20.6 to 22.1) |
| loop * | 24.8 ms (24.2 to 25.4) | 25.2 ms (24.3 to 29.3) |
| records * | 7.5 ms (7.0 to 7.7) | 7.6 ms (7.0 to 8.0) |
| struct_list * | 6.7 ms (6.5 to 7.0) | 6.8 ms (6.6 to 7.0) |

Every benchmark of the suite is within its spread, though most medians are up to 2% higher. `builtins` is 3% slower, and its two ranges only just touch, so counting does have a small price where a program does little but sort. The first version charged each comparison separately and made it 9% slower (44.5 to 48.7 ms); a sort now adds up its comparisons and charges them once. The runs marked * are from before that change, which touches only sorts and `==`; `loop` and `fib` ran at the size written in the file.

## What a count does not see

- How long a turn takes: memory, its caches, the allocator, the garbage collector. A loop over a list too large for the cache is slower for each item, and the count says it is not.
- Waiting, for a file, a socket or another task.
- A built-in function that goes through its input and does not call `charge`. The list methods are covered by the test on the standard library; for others nobody checks.
- Inputs of another kind than the four tried, and sizes above 4096.
- Fields that are numbers and are not named in the amount.

## Verdict

**Yes, by count.** With native code off and no clock, `n`, `n * log(n)` and `n * n` are told apart for `map`, `filter` and `sorted` with 0 false alarms in 300 runs and none missed in 100, on a machine that was doing other work. The roadmap's way, the time, had up to 26 false alarms in 100 at the sizes set in advance. It passes with lists up to 65536, but it is slower, reports constant functions, and does not give the same answer twice. The feature is built on the count.

What the verdict does not say: the rule in the feature is the third one tried, and its false alarms on functions made to provoke them are not 0. The threshold is about three library functions, and there it holds.

## Not done

- **The compiler does not use the class.** The second half of the roadmap item, a function that costs `1` called inside a loop kernel and one that costs `n` not hoisted, needs the class to be proven, and a test does not prove it.
- A cost for memory.
- Division and subtraction in an amount.
- Costs on functions given as arguments: a parameter that is a function is tried with one that does nothing.
- The other methods of the standard library, on strings, records and `bytes`, do not say what they cost.

## What would come next

- `xs.first()` and `xs.last()` cost `len(xs)`, because the built-in copies the list to look at one item, and so does `text[i]`. The clause made that visible; both can cost `1`, or close to it.
- A warning in the editor when a function that costs `len(xs)` is called in a loop over `xs`.
