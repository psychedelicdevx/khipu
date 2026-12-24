# Experiment 58 — text built once

## Context

[Experiment 51](51-every-typed-function-native.md) looked for the places where ordinary programs make a value without need. Three were large enough to name, with what would be saved at most if their cost were gone:

| | where | what is made without need | at most |
|---|---|---|---|
| 1 | `Html.escape`, in `page` | five calls of `replace` in a row, each of which makes a new string, also when it finds nothing | 25% of `page`, and 6.5% for counting its arguments |
| 2 | `"<td>" + x + "</td>"`, in `page` | the first `+` copies the constant, and that copy and then its result grow; the same text as a template is made once, with room for all of it | 14% of `page` |
| 3 | `split` and `lines`, in `table` | a string for every part | 36% of `table` |

The first two are to be built. The third is measured first, and built only if it takes fewer than 80 lines, since [experiment 41](41-string-in-one-block.md) has already refused one other form of a string.

`Html.escape` is what keeps a page from running what a visitor typed into it. It must not become wrong in any case, however rare.

## Hypothesis and thresholds, written before anything was measured

Text that is built once, and not copied when nothing changes in it, makes programs that write pages faster.

1. `page` is at least **1.25×** faster, and one other of the eight programs of experiment 51 at least **1.1×**.
2. None of the eight and none of the suite in `benchmarks/` is slower than **1.02×**.
3. Results, errors and their lines are equal to `main` for at least **2,000** generated programs that mix chains of `+` with texts, numbers, lists, calls that fail and calls that change a variable, also in the arms of a `match`, inside templates and in calls on the right of a `+`.
4. `Html.escape` gives the same as the five calls of `replace` for **100,000** random texts. Each of the five characters has a test in every position, also between characters of two, three and four bytes.
5. Building a text by appending to it stays linear.

What I expect: `page` passes. The second program is open, since `slugs` and `handler` use neither of the two much, and `table` depends on the third place.
