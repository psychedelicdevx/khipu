# Experiment 18: laws found by testing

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
