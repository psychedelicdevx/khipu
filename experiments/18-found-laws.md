# Experiment 18: laws found by testing

## Context

"Laws the compiler finds for you" in the Experimental section of ROADMAP.md:

> for every function, test candidate laws over random inputs, commutativity `f(a, b) == f(b, a)`, idempotence `f(f(x)) == f(x)`, involution `f(f(x)) == x`, linearity `f(k * x) == k * f(x)`, order independence `f(reverse(xs)) == f(xs)`, and propose the ones that hold as `ensures` contracts the fuzzer then guards, so an edit that breaks a law fails a test.

Khipu already has the second half. `khipu test` calls every function that has a `requires` or an `ensures` with a hundred random inputs. What is missing is the discovery. The item's hard line stays: a law found by testing is a conjecture, good for a contract or a test, never a licence to optimize. Nothing here touches the optimizer.

**The verdict: no.** The laws are mostly true, 73 of 77 (95%, 80% needed), but they catch 20 of 63 deliberate breakages (32%, half needed). `khipu laws` was written for the experiment and is not kept.

The next four sections are the protocol, committed before any discovery ran.

## Hypothesis, written before anything was run

For the functions of the standard library and of `examples/`, laws that hold on random inputs are mostly really true, and laws written back into the source as contracts catch ordinary mistakes.

It holds if both of these do:

1. **At least 80% of the proposed laws are really true.** Every proposed law is judged by hand. A law is real when it holds for every input of the declared types that the function accepts, with every number finite, as Khipu computes it. A law that is true of real numbers and broken by floating-point rounding counts as false.
2. **The proposed laws catch at least half of the breakages.** One deliberate mistake per function, 63 in all, in `18-found-laws/broken.kp`. A breakage is caught when `khipu test`, on the library with that one function broken and every proposed law pasted in, fails a law of that function. A function with no law counts as not caught. The laws must all pass on the unbroken library.

## Catalogue, fixed before anything was run

`f` is the function, the parameters not named are held fixed, and a law is tried for each parameter, or pair of parameters, whose types allow it.

From the roadmap: commutative `f(a, b) == f(b, a)`; associative `f(f(a, b), c) == f(a, f(b, c))`; idempotent `f(f(x)) == f(x)`; involution `f(f(x)) == x`; linear `f(k * x) == k * f(x)`, for a number or a list of numbers; order independent `f(xs.reversed()) == f(xs)`.

About one result, so they never call the function twice: identity `f(x) == x`; `f(x) >= 0`; `f(x) >= x` and `f(x) <= x` for numbers; `f(x).len()` equal to, at most or at least `x.len()` for strings and lists; `xs.contains(f(xs))` for a function that returns an item, and `none` or an item for one that returns `T?`.

The share caught by the six roadmap laws alone is reported next to the whole catalogue.

## Trivial laws, fixed before anything was run

- An input counts only when the law says something about it: `a != b`, `f(x) != x`, `xs.reversed() != xs`, `k != 1`. A law is proposed after 1000 such inputs, or at least 100 when 10,000 tries do not give more.
- A function that returned the same value for every input gets no laws.
- Identity removes every other law of that parameter. Equal length removes at most and at least. Commutativity removes the laws of the second parameter that the first has as well.

## Inputs, fixed before anything was run

The generator of `khipu test`, which makes numbers that are whole or quarters up to 1000 and strings of twelve characters. Rounding and case rules are known to break laws that such inputs keep, so discovery adds tenths, numbers near 1e15, `ß` and `İ`. The thresholds are judged with these added; the generator as it is gets its own row.

## What was built

A command, `khipu laws file.kp`, in commit e79fd20, which the history of this repository keeps: 414 lines in `src/property/laws.rs` and small changes to `src/property.rs` and `src/main.rs`. A later commit takes it out again. For each function it writes every candidate law as Khipu source, drops the ones that do not type-check, and hands the rest to the code behind `khipu test`. What it prints is therefore exactly what it tried:

```js
fn point_plus_is_commutative(self: Point, other: Point) -> bool
    requires self != other
    ensures result
{
    return other.plus(self) == self.plus(other)
}
```

**Why a function of its own and not an `ensures` on `plus`.** An `ensures` is checked on every return, so one that calls its own function never ends. `ensures result == add(b, a)` on `add` stops at the first call with `too much recursion: more than 10000 calls deep`. A `test` block does not recurse, but it holds fixed inputs only. A function that returns whether the law holds, with `ensures result`, has neither problem: `khipu test` calls it with new random inputs like any other contract. Its `requires` lines are the function's own, then the one that makes an input count.

## How it was measured

`18-found-laws/library.kp` has the 63 functions of `src/prelude.kp` that take at least one parameter, return something, reach nothing outside and have only parameter types the generator can make. Each is an ordinary function: one that calls a native calls the method instead, and one written in Khipu has its body copied. `broken.kp` has the same 63 with one mistake each.

Left out, because the generator cannot make their arguments or `khipu test` refuses to call them: everything that takes a function (`map`, `filter`, `reduce`, `find`, `any`, `all`, `count`, `sort_by`), `bytes`, a record or `any`; the random functions; `Auth`, `Response` and the rest that reaches outside; and `push` and `insert`, which return nothing.

```
git checkout e79fd20 -- src && cargo build --release
./target/release/khipu laws experiments/18-found-laws/library.kp
python3 experiments/18-found-laws/check.py ./target/release/khipu
KHIPU_PLAIN_INPUTS=1 python3 experiments/18-found-laws/check.py ./target/release/khipu
```

`check.py` checks that all laws pass on the unbroken library, then runs `khipu test` 63 times, each on one broken function with its laws. The other laws are left out of those runs because no library function calls another. It also checks that random calls can tell each breakage from the original at all. Finding the laws of the 63 functions takes 9 seconds of one core at low priority.

**The runs.** The first, which decides, was made at 1f994a4. It had a fault: `khipu test` also tries the constants written in the function it calls, and for a law those are in the function the law calls, where it did not look. So `html_escape` never saw a `<`. The second run, at e79fd20, looks there too. The third is the second without the added tenths, large numbers, `ß` and `İ`. The second and third do not change the verdict and are not used for it.

| Run | Laws, library and examples | Really true | Breakages caught | By the six roadmap laws alone |
|---|---|---|---|---|
| **1, decides** | **73 + 4** | **73 of 77, 95%** | **20 of 63, 32%** | 6 |
| 2, constants of called functions | 72 + 4 | 74 of 76, 97% | 20 of 63, 32% | 6 |
| 3, the generator as it is, with those constants | 75 + 7 | 72 of 82, 88% | 21 of 63, 33% | 7 |

## The laws, judged by hand

Run 1. The two `number` and `Math` versions of a function are two functions here, and are listed together.

| Function | Laws | True |
|---|---|---|
| `string.len` | at least 0 | yes |
| `string.upper`, `string.lower` | idempotent; no shorter | yes, all 4; also tried on every character from U+0080 to U+1FFFF |
| `string.trim` | idempotent; no longer | yes |
| `string.lines` | not more lines than characters | yes |
| `string.chars` | as many as the length | yes |
| `string.replace` | associative in text and new | **no** |
| `string.to_string` | changes nothing | yes |
| `floor`, both | idempotent; at most `x` | yes, all 4 |
| `ceil`, both | idempotent; at least `x` | yes, all 4 |
| `round`, both | idempotent | yes, both |
| `abs`, both | idempotent; at least `x`; at least 0 | yes, all 6 |
| `min`, both | commutative; associative; idempotent; at most the first | yes, all 8 |
| `max`, both | commutative; associative; idempotent; at least the first | yes, all 8 |
| `number.clamp` | commutative in value and low; associative in each of the three pairs; idempotent in value and in high; at most high | yes, all 7; also tried on every combination of -2 to 2 |
| `list.len` | ignores order; at least 0 | yes |
| `list.is_empty` | ignores order | yes |
| `list.first`, `list.last` | picks an item | yes, both |
| `list.contains` | ignores order | yes |
| `list.concat` | associative; no shorter than either | yes, all 3 |
| `list.reversed` | undoes itself; keeps the length | yes |
| `list.sorted` | idempotent; ignores order; keeps the length | yes |
| `list.join` | no fewer characters than items | **no** |
| `list.min`, `list.max` | ignores order; picks an item | yes, all 4 |
| `Math.exp` | at least `x`; at least 0 | yes |
| `Html.escape` | changes nothing | **no** |
| `match_path` | commutative | **no** |
| `examples/shapes.kp` `Point.plus` | commutative | yes |
| `examples/testing.kp` `add`, `greet` | commutative; no shorter than the name | yes, both |
| `examples/types.kp` `label` | no shorter than the title | yes |

The rest of `examples/` gives nothing. Most of its functions have no types, so no input can be made for them. `examples/backend` and `examples/web` were not run, since looking for laws first runs the file and these open databases and serve pages. `is_prime`, `area`, `price_with_tax`, `divide` and `average` have no law of the catalogue that survives.

### The false ones, and why they survived

- `replace` in text and new: `"aab"` with `"ab"` replaced by `"b"` and then by `"x"` gives `x`, and the other grouping gives `ab`. A random text almost never contains the random part to replace, so the law was tried a thousand times on inputs where nothing happened. This is the roadmap's law that fails only on a structured input. It is still there in run 2.
- `join`: two empty strings joined by an empty string have length 0. A type parameter is always tried as a number, and no number prints as nothing. Also still there in run 2.
- `Html.escape` changes nothing, and `match_path` is commutative: the fault of run 1. With the constants of the called function both are gone, and `Html.escape` gets a true law instead, no shorter.

Run 3 has ten false laws. `replace` and `join` are there, and eight more survive because the generator makes only quarters and has no letter that changes length: `upper` and `lower` keep the length (`"ß".upper()` is `SS`); `replace` never shortens; `sum` is linear (`3 * [0.1, 0.3]`); `sum` ignores order (`[0.1, 0.2, 0.3]`); `average` ignores order; and `add` and `Point.plus` are associative. Five of the eight are rounding, so the added tenths and large numbers are what keeps rounding out.

"Every number finite" matters as well: `(-2).pow(0.5)` is `NaN`, and with it `min` is not commutative.

## The breakages

| | Functions |
|---|---|
| Caught | 20 |
| Has laws, and the broken version obeys them all | 15 |
| Has no law | 28 |

Caught: `string.lines`, `string.chars`, `string.replace`, `string.to_string`, `floor`, `ceil`, `abs`, `min` and `max` in both versions, `clamp`, `list.len`, `list.contains`, `list.sorted`, `list.min`, `list.max`. `string.replace` is caught by its false law.

- **28 functions have no law, so at most 35 breakages could be caught.** That is just over half, before any law is asked to notice anything. Some raise an error on random inputs, such as `slice`, `repeat`, `remove`, `sqrt` and `log`. Some return a bool or an optional number, about which the catalogue says little: `starts_with`, `index_of`, `to_number`. Some are only themselves: `sin`, `atan2`, `split`.
- **A true law can be too weak.** `upper` that raises only the first letter is still idempotent. `reversed` that returns the list as it was still undoes itself and keeps its length. `first` that returns the last item still picks an item. `concat` in the wrong order is still associative.
- **The six laws the roadmap names catch 6 of 63.** The plain bounds, lengths and "picks an item" do most of the work.

## Verdict

Not confirmed. The first threshold holds and the second does not: 20 of 63, where 32 were needed. `khipu laws` is not kept, and the branch leaves `src/` as it was.

## What this does not show

- The breakages and the catalogue have one author. The breakages were committed before any law was found, but not by someone who had never seen the catalogue.
- One mistake per function is a small sample. Another author's 63 would give another number, though never more than 35 with these laws.
- The library is made of small, general functions, where algebraic laws are most likely. A program's own functions would probably have fewer: the 5 typed example files gave 4 laws.
- The judging is by argument, with a search over small inputs where that was cheap. It is not a proof.

## What was not done

- Laws between two functions, such as `text.split(s).join(s) == text`, which is what QuickSpec looks for. They would reach functions that have no law alone. The number of candidates grows with the square of the library.
- `requires` lines proposed for functions that raise on random inputs.
- One-line `ensures` for the laws about one result. A body that assigns to its parameter changes what such a line means, so it would have to be tried in that form first.

## What would come next

The same run points at something simpler. `check.py` first asks whether random calls can tell each broken function from the original, by comparing the two results directly. With the constants of called functions they can for 63 of 63, against 20 for the laws. For "did this edit change what the function does", the old version of the function is a better judge than any law found from it, and it needs no catalogue and has no false laws. It cannot tell a mistake from a change that was meant, so it would be a report for a person to read, not a contract. A `khipu test` that compares a file with an earlier version of itself would be an experiment of its own.
