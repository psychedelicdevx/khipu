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

## Verdict

**Yes, all four thresholds hold.** A function with contracts takes 0.98 to 1.05 times as long as with the same tests written as `if`, where 1.25 was allowed. Against `main` the five functions without a loop are 9 to 64 times faster, with the start of the process taken off. 3,000 random programs gave the same output, error text and exit code in every way of running them. What a contract says about an index does not make code faster, and nothing was built for it.

Two things did not get better. A loop that writes to a list and calls a function with a contract stays on the bytecode, 22 times slower than its twin. And a tiny function with a contract, called from a loop that native code refuses for another reason, is 1.14 times slower than before.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23, 23:30 to 00:05 |
| base | `main` at faa4962 |
| cpu | Apple M5, 4 performance and 6 efficiency cores |
| build | `cargo build --release` |

```
E=experiments/44-contracts-in-native-code
python3 $E/measure.py 7 new number:30000000 number_if:30000000 recursion:32 recursion_if:32 ...
python3 $E/measure.py 11 main,main2,new cpu/fib:32 cpu/loop:30000000 functions/calls:3000000 ...
python3 $E/compare.py 3000 1000 main new
```

The number after a program is its rounds. All programs and builds of one command take turns, after one round that is not counted. `main2` is a copy of `main`. Tables give the median in milliseconds with the range in brackets, and "inside" is the median less that of an empty program.

## Against the same tests as `if`

| Program | Contracts | As `if` | Ratio, inside |
|---|---|---|---|
| `number`, two contracts on a division | 50.4 (47.7–53.5) | 48.3 (46.8–51.5) | 1.05× |
| `recursion`, `fib` with two contracts | 20.8 (19.9–21.4) | 20.5 (19.4–21.4) | 1.02× |
| `inner_loop`, a greatest common divisor | 65.3 (57.1–66.6) | 65.2 (56.6–69.5) | 1.00× |
| `list`, an item of a list | 58.2 (56.3–63.7) | 59.2 (56.6–62.0) | 0.98× |
| `helper`, a `requires` that calls a function | 91.9 (90.8–98.6) | 91.8 (90.4–93.3) | 1.00× |
| `struct`, fields of a parameter | 50.6 (48.5–55.1) | 49.8 (47.5–57.8) | 1.02× |
| `walk`, a `requires` that walks 2,000 items | 78.7 (72.9–107.3) | 78.1 (72.7–92.6) | 1.01× |

The ranges overlap in every row, so no difference was found.

## Against `main`

With fewer rounds, since `main` runs these on the bytecode.

| Program | `main` | New | Whole | Inside |
|---|---|---|---|---|
| `struct`, 3,000,000 | 431.3 (411–443) | 9.7 (8.7–10.0) | 45× | 64× |
| `number`, 3,000,000 | 146.0 (145–181) | 8.3 (7.9–9.2) | 18× | 27× |
| `helper`, 3,000,000 | 240.5 (236–291) | 13.3 (12.7–13.6) | 18× | 23× |
| `list`, 3,000,000 | 167.0 (162–182) | 10.1 (9.5–10.5) | 16× | 23× |
| `recursion`, `fib(27)` | 23.0 (22.6–24.4) | 5.1 (4.8–5.8) | 4.5× | 9.2× |
| `inner_loop`, 100,000 | 22.3 (21.3–23.9) | 6.5 (5.5–6.8) | 3.4× | 5.4× |
| `walk`, 100,000 | 92.6 (84–128) | 73.7 (71–97) | 1.26× | 1.26× |

`inner_loop` and `walk` gain less because their loops were already native. A contract that walks a list costs what the walk costs, native or not.

## What has no contract

| Program | `main` | `main2` | New |
|---|---|---|---|
| `fib` | 19.73 (19.2–21.3) | 20.03 (19.3–21.3) | 19.72 (19.3–21.5) |
| `loop` | 24.61 (21.8–25.5) | 24.69 (23.1–25.4) | 24.25 (23.2–25.2) |
| `calls` | 6.10 (5.7–7.2) | 5.88 (5.5–7.8) | 6.02 (5.7–6.9) |
| `list_index` | 7.09 (6.9–7.7) | 7.06 (6.8–8.4) | 7.19 (6.9–7.6) |
| `records` | 5.87 (5.7–6.8) | 5.89 (5.6–7.4) | 5.83 (5.7–6.9) |

All within 2.5% of either copy of `main`, where 5% counts as nothing.

## What stayed behind, and what got slower

| Program | `main` | New | |
|---|---|---|---|
| `write`, 3,000,000 | 166.0 (163–180) | 153.2 (152–160) | its loop is refused; `write_if` takes 9.8 (9.4–10.1) |
| `door`, 3,000,000 | 77.1 (73–108) | 87.1 (84–89) | 1.14× slower inside; `door_if` takes 86.1 in `main` |
| `late`, 3,000,000 | 69.1 (67–76) | 89.7 (86–94) | fails at the last turn, 1.32× slower inside |
| `deep`, once | under 10 | about 210 | fails 8,997 calls deep |

- **`write`** is `xs[at] = capped(xs[at] + 1, 500)` in a loop. In the second turn `capped` could fail after the first turn's write.
- **`door`** has a loop with a `print` in a branch never taken, so the loop is bytecode and the function is native. Entering native code costs about 28 ns a call, and the contract and the division on the bytecode cost 24. The same function without a contract has always paid this, as `door_if` shows. A function that does a little more wins.
- **`late`** runs three million turns natively, fails, and runs them again to word the error. An index out of range does the same.
- **`deep`** is that cost at its worst. The bytecode runs the outermost call again, which tries the next one in native code, which fails, and so on for each of the 8,997 calls. The time grows with the square of the depth, which cannot pass 10,000. Too much recursion and an index error inside a recursion already behave so. An error ends the run, so it is paid once.

## Errors

| 3,000 random programs, seeds 1000 to 3999 | |
|---|---|
| ran to the end | 1,920 |
| failed a `requires` | 671 |
| failed an `ensures` | 403 |
| failed with an index out of range | 6 |
| different from `main`, or from the same program on the bytecode | **0** |

The one difference that was allowed, fewer lines after an index error that follows a write, did not come up. It can: a function that is compiled now, with a contract that is checked before it writes, gets the shorter report of an index error that a function without a contract gets.

To see that the programs test what they should, 400 of them ran on a build that prints what it compiles. In 151 a loop was native together with a function that has a contract, in 76 more only the function was, and 88 of these 227 went on to fail a contract.

The first version of the comparison reported a difference between `main` and itself. The marker that keeps a program on the bytecode was in the line shown under an error, and made the underline longer. The length of the underline is now left out.

## What was built

- **`Stmt::BrokenContract`** in `src/kernel.rs`: the call to `contract#` lowers to it and its message is dropped. In `src/jit.rs` it stores a fourth kind of fault and leaves by the way every fault leaves. There is no new `unsafe`.
- **`checks_after_writing`**: goes through a finished group and refuses it if any contract can be reached after a write to a list, in an earlier turn of a loop or inside a call as well. So the fault never meets a kernel that has written, and the bytecode can always run the call again.
- **Blocks that `ensures` makes**: `if true { ... }` lowers to the statements in it, and what comes after a statement that always leaves is not lowered.
- **`costs`** needed nothing. It is not in the body, never kept a function out of native code, and is counted by a run that is always on the bytecode.
- **The browser** is as before. The pages `khipu web` makes keep functions with contracts on the bytecode.

Still refused, as they are outside a contract: conditions that call a method such as `xs.len()` or `Math.abs`, that use text, or that make a list; an `ensures` on a function that returns a record, or on one that returns nothing.

## A contract that makes code faster

`list` has `requires at >= 0 && at < len(xs)` and then reads `xs[at]`, which checks that `at` is whole, not negative and less than the length.

| `list`, 30,000,000 | First | Second |
|---|---|---|
| all of the check | 65.7 (64.1–68.6) | 67.5 (63.2–70.8) |
| no check | 60.4 (57.1–65.6) | 60.8 (57.5–64.7) |
| all of the check | 64.3 (60.3–66.1) | 62.9 (59.9–70.5) |
| only that `at` is whole | 65.9 (61.0–67.3) | 65.0 (60.5–67.3) |

These are throwaway builds without optimization of the compiler itself, which does not change the code it makes. Taking the whole check away gives 1.10 and 1.11×, above the 5% that was asked. But the contract does not say that `at` is whole, and `at = 0.5` passes it. What the contract does prove is the other two comparisons, and leaving those out gives nothing, 0.97×. So nothing was built. It would come back into question if the compiler knew which numbers are whole, which experiment 36 also asks for.

## What comes next

**The loop that writes.** `write` is the ordinary shape of a program that fills a list, and it is 22 times slower than it could be. The kernel would have to stop at the start of the turn that failed, rather than at the start of the loop: keep the loop's variables and the buffer of globals as they were when the turn began, note whether this turn has written, and on a broken contract hand the interpreter the loop at that turn. A `while` loop can already be entered at any turn, since all of its state is in variables. A `for` needs a way to start its bytecode in the middle of a range. That touches `Code::Loop`, the layout of `for` in the compiler and the exit of every kernel, so it is an experiment of its own, and it would give index errors their full report as well.

A smaller step is a loop over a list of structs. Its writes go to a table that is thrown away when a kernel gives up, so they need not count as writes at all.
