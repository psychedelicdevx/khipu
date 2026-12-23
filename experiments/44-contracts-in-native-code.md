# Experiment 44 — a contract does not keep a function out of native code

## Context

`requires` and `ensures` are checked on every call. The parser writes them into the body as `if` statements whose `else` calls the built-in `contract#`, which fails with a message. Native code has no way to call that built-in, so it refuses the function, and with it every loop that calls the function.

Experiment 36 looked for the most expensive check in Khipu and found this. Three million calls of a small function take 149 ms with two contracts, 7.0 ms without them, and 7.6 ms with the same two tests written as `if`. So nearly all of the price of a contract is the native code it prevents. A language that asks for contracts should not make them cost twenty times as much as an `if`.

## How it could work

An index out of range already leaves native code early. If the kernel has written nothing, its answer is thrown away and the bytecode runs the same call or loop from the start, meets the same problem and words the error. A failed contract can leave the same way, and then its message, with the value of every parameter and the list of calls, comes from the bytecode as it does today.

If the kernel has already written into a list, running it again would write twice. Today an index error is then raised from native code, with the line of the statement but without the calls inside the kernel and without the values of local variables. For a contract that is not good enough: its message holds values, a broken `requires` is reported on the line of the caller, and native code knows neither. So a group of functions in which a contract could be checked after a write to a list is refused, as every function with a contract is today. A write to a global variable, a captured variable or a loop's own variables does not count, since those are held in a buffer that is thrown away.

## Hypothesis and thresholds, written before anything was measured

Each program in the folder has a twin that makes the same tests with `if`. All of the following have to hold.

1. **Speed.** `number`, `recursion`, `inner_loop`, `list`, `helper`, `struct` and `walk` take at most 1.25 times as long as their twins, with the time of an empty program taken off both.
2. **The loop is compiled.** A test in the compiler's own tests shows it for a loop that calls a function with both kinds of contract, and shows what is refused.
3. **Nothing else moves.** `fib`, `calls`, `loop`, `list_index` and `records` of the benchmark suite, none of which has a contract, take the same time as with `main`. The machine is in use while this is measured, so `main` runs beside a copy of itself, and a difference below 5% counts as none. `write`, whose loop is refused, is not slower than with `main` by the same measure.
4. **Errors are the same.** At least 2,000 generated programs, with contracts that hold, fail at once, fail after many calls, fail in nested calls, in recursion, in tasks, and after writes to lists, records and globals. For every one, output, error text and exit code are those of `main`, and those of the same program kept off native code, by a line in every function and loop that prints in a branch never taken. One difference is allowed, since it is how native code treats a function without a contract today: an index out of range after a write to a list, which may lose the lines that begin with `=`.

Expected: about 1.1 times the twin for `number`, and no difference that can be measured where the function does more than two operations. What is given up is `write`, which stays where it is, many times slower than its twin.

**Contracts that make code faster.** `requires at >= 0 && at < len(xs)` says part of what the check of `xs[at]` asks. The ceiling is measured first: `list` with the check of its index removed by hand. If that is less than 5% faster than with it, nothing is built.
