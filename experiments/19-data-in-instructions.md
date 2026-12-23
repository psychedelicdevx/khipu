# Experiment 19: data lives inside the instructions

## Context

An item of Experimental phase 4 in ROADMAP.md:

> Data lives inside the instructions: globals, struct field offsets and constants are not loaded from memory but baked into the machine code as immediates, and assigning to a global patches every instruction that used it, in place, while the program runs. A read of a global is zero loads; the price moves to writes, which become code patches with an instruction-cache flush.

Native code already keeps most of what a loop uses in registers. A loop's own variables, global or local, are read once when the loop is entered and written back when it ends, and a record's fields are taken apart the same way. Only a global that a *function* names stays in memory: the boundary copies it into a buffer of 16 slots, and each read in the kernel is two loads, one for the address of the buffer and one for the value ([internals/jit.md](../internals/jit.md#crossing-the-boundary)).

So the first question is how many loads are left to remove, and what removing them would be worth.

## Threshold, written before measuring Khipu

The roadmap's: patch only numeric globals and run `globals` and `record_access`; the thesis needs a read-heavy win over 2× on both, with the write-heavy case no more than 20% slower.

The order of work follows from it. The ceiling is measured first, with the values put into the code by hand. If the ceiling is under 2×, patching cannot reach it and is not built. The cheaper relative, a global treated as a constant while nobody assigns it, is kept only if a benchmark in the suite gains more than its spread and none loses more than its spread.

The threshold and the programs were committed before the first Khipu timing. The cost of a patch, which does not involve Khipu, had been measured once by then.

## Machine and commands

| | |
|---|---|
| date | 2026-12-23 |
| base | `main` at 0376066, release build |
| cpu | Apple M5 |
| os | macOS, Darwin 27.2.0 |
| Cranelift | 0.138.0 |

Runs are interleaved, in alternating order, after one unrecorded round. Each number is the median of 11 runs of the whole process, with the range, while nothing else heavy ran on the machine. An empty program takes about 4.7 ms of each.

```
P=experiments/19-data-in-instructions
python3 $P/compare.py 11 base=khipu-base,hand=khipu-base@$P/by-hand benchmarks/functions/record_access.kp:100000000 $P/read_one.kp $P/read_many.kp $P/read_modulus.kp
python3 $P/compare.py 11 base=khipu-base,register=khipu-base@$P/limit-kept benchmarks/functions/globals.kp:100000000 benchmarks/functions/record_access.kp:100000000
clang -O2 -o patch_cost $P/patch_cost.c && ./patch_cost
```

`by-hand` holds the same programs with every value that never changes written as a literal. `limit-kept` does the same but leaves the loop's limit `N` a variable, and in `globals` the call is written out so that the counter stays in a register.

## What was built

**A probe**, about 110 lines on top of `main`, not committed. An environment variable read when a kernel is compiled chooses what it does:

- `count` adds one to a field of the context at every read of a global or captured variable in native code, and prints the total at the end.
- `globals` replaces every such read with the value the global had when the kernel was compiled. This is wrong for a global the kernel writes, on purpose: it shows what the loads cost and nothing else.
- `vars` does the same for the variables of a loop that the loop never assigns, the fields of records included. This is right only for a loop that is always entered with the same values.
- `asm` prints the machine code, `time` the time each compilation took, and `off` keeps everything on the bytecode.

With the variable unset the probe takes as long as the base binary (73.5 against 72.9 ms on `record_access`, and equal on the other three programs of the first table).

**A separate C program**, `patch_cost.c`, which writes five small loops into memory mapped with `MAP_JIT` and patches one the way a real implementation would: `pthread_jit_write_protect_np(0)`, the store, `pthread_jit_write_protect_np(1)`, `sys_icache_invalidate`. Khipu's own memory protection was not touched.

## How many loads are left

Reads of a global or captured variable inside native code, `N` = 1,000 (20 for `fib`):

| Program | Reads |
|---|---|
| `closures` | 2,000 |
| `globals` | 1,000 |
| the other 18 benchmarks with a `.kp` file, `record_access` among them | 0 |
| 14 programs in `examples/` that run without a server or a network | 0 |

Two benchmarks have any, and in both the variable read is one that is written on every turn. None of these programs reads, from native code, a global that stays the same. In `record_access` the two fields and `N` are in registers, and Cranelift has already moved `point.x * point.y` out of the loop:

```text
block2:  fcmp d3, d1
         b.mi block4
block4:  fmov d0, #1
         fadd d3, d3, d0
         fadd d2, d2, d28
         b    block2
```

There is no load in it to remove.

## The ceiling

A hundred million turns, 20 million for `read_modulus`. `read_one`, `read_many` and `read_modulus` were written for this experiment, to give the idea what the suite does not: a function whose loop reads one, four and two globals that never change.

| Program | base | values as literals | |
|---|---|---|---|
| `record_access` | 72.9 ms (72.1–74.7) | 102.1 ms (101.2–104.2) | 0.71× |
| `read_one` | 67.2 ms (66.4–68.2) | 65.9 ms (65.0–66.1) | 1.02× |
| `read_many` | 73.1 ms (72.5–75.8) | 71.3 ms (70.6–72.6) | 1.02× |
| `read_modulus` | 141.4 ms (140.4–150.5) | 142.4 ms (141.6–148.8) | 0.99× |

The probe's `globals` and `vars` together, which do the same inside the compiler, gave 102.0, 65.9, 71.5 and 142.5 ms, so the literals in the source are not being treated in some other way.

For `globals` the value changes on every turn, so no literal is right. Two bounds were taken:

| `globals` | median | range | |
|---|---|---|---|
| base | 116.1 ms | 102.2–124.9 | |
| the read replaced by a constant, the write kept (wrong answer) | 124.5 ms | 119.2–150.4 | 0.93×, ranges overlap |
| no call, no load and no store, the counter in a register | 69.4 ms | 65.8–72.3 | 1.67× |

The second row is what patching could remove from a read. The third also removes the call, which patching would not, and it is still under 2×.

### Why it is not faster

- **The load is not what the loop waits for.** The address is known early and the value is in the first-level cache, so the processor has it before the addition that needs it. What the loop waits for is the previous addition. `patch_cost` shows it without Khipu: a turn takes 0.562 ns with the value in a register, 0.574 ns with two loads and 0.549 ns with an immediate.
- **An immediate is not free, and often not an immediate.** AArch64 has no instruction that puts any 64-bit number in a floating-point register. Cranelift uses `fmov` for the few values that fit, builds a value whose low 32 bits are zero in an integer register and moves it across, and *loads* every other value from a pool beside the code. In `read_many` the four `ldr d3, [x1]` became four `ldr d3, [const(3)]`: a load each, before and after. "Zero loads" would need up to four integer moves and a transfer.
- **A constant goes back into the loop.** A value in a register was computed before the loop. Cranelift makes a constant again where it is used, so in `record_access` the limit became `movz`, `movk`, `fmov` on every turn, with one more register copy of the counter. Keeping `N` a variable and writing only the fields as literals gives 69.8 (68.2–71.0) against 68.7 (67.7–71.7) ms.
- **Little folds.** The hope for a known value is that later work disappears. `read_modulus` was written for that: `%` tests its right side for being whole, small and not zero, converts it to an integer and divides. With a constant the two loads are gone and Cranelift moves the tests and the conversion out of the loop, but it does not fold them (its rules for constants leave out comparisons and conversions of floating-point numbers), so it does not see that the divisor is a constant and the `sdiv` stays. The turn still waits for the multiplication, the division and the two conversions, and takes as long as before.

## What a patch costs

From `patch_cost`, medians of 11:

| | |
|---|---|
| store to memory | 0.50 (0.49–0.53) ns |
| write protection off and on | 22.0 (21.5–22.8) ns |
| instruction cache flush of 16 bytes | 104.2 (61.2–115.3) ns |
| patch an immediate, all of it | 111.3 (99.1–138.4) ns |
| patch a value in the literal pool, which needs no flush | 23.2 (23.0–23.5) ns |

| One write, then one read through a call | |
|---|---|
| memory, two loads | 0.703 (0.702–0.735) ns |
| patched immediate | 106.2 (98.0–118.4) ns |
| patched literal | 30.5 (29.2–30.9) ns |

A patched immediate makes the write-heavy case 151× slower, and a patched literal, which is still a load to read, 43×. The first run of the program, an hour earlier, gave 119.6 ns against 0.651, 184×, and 44×. The three sums agree, so the patched code did read each new value.

`globals` writes its counter once a turn and a turn takes about 1.1 ns, so a patch on each write would make it roughly a hundred times slower. That is arithmetic from the two measurements, not a run. The limit was 20%.

Even that is the cheapest case: one thread and one place to patch. A double needs up to four `movz` and `movk`, and another thread can run between two of them and see half of each value. The architecture allows only a few instructions to be changed while another core may be executing them, and these are not among them. Tasks run on several threads, so each patch would also need every other worker to stop.

## The cheaper relative

A global that has never been reassigned could be compiled as a constant and the code thrown away when it is assigned. No code is patched. Its best case is what the probe measured: `read_one` 1.02×, `read_many` 1.02×, `read_modulus` 0.99×, on programs written to favour it, before paying for any guard. In the suite there is nothing for it to act on, since the only two programs with a read write the variable too.

Extending it to the variables of a loop that the loop does not assign gives it something to do in most of the suite. Sustained sizes, the probe with and without `globals` and `vars`:

| Program | loads and registers | constants | |
|---|---|---|---|
| `fib` | 19.6 ms (19.1–20.4) | 19.6 ms (19.2–20.0) | 1.00× |
| `fib_iterative` | 16.5 ms (15.7–18.1) | 18.6 ms (17.9–19.7) | 0.89× |
| `loop` | 24.0 ms (22.1–24.2) | 29.7 ms (29.3–29.9) | 0.81× |
| `nested_loops` | 8.1 ms (7.6–8.4) | 8.2 ms (7.7–8.3) | 0.99× |
| `sieve` | 16.4 ms (16.0–16.7) | 16.2 ms (15.7–16.8) | 1.01× |
| `matrix` | | wrong answer | not a timing |
| `mandelbrot` | 6.3 ms (6.1–6.5) | 6.4 ms (6.2–6.6) | 0.98× |
| `lists` | 13.4 ms (13.2–15.2) | 13.5 ms (13.4–15.1) | 0.99× |
| `list_index` | 13.7 ms (13.5–14.0) | 13.7 ms (13.6–13.9) | 1.00× |
| `records` | 7.0 ms (6.8–7.3) | 7.0 ms (6.6–7.4) | 1.00× |
| `struct_list` | 6.4 ms (6.2–7.4) | 6.4 ms (6.0–7.3) | 0.99× |
| `strings` | 27.9 ms (26.5–29.1) | 27.8 ms (26.8–29.8) | 1.00× |
| `calls` | 8.4 ms (7.4–9.2) | 8.2 ms (7.6–9.0) | 1.03× |
| `locals` | 12.1 ms (11.9–12.2) | 12.1 ms (11.8–12.3) | 1.00× |
| `record_access` | 12.1 ms (11.7–16.9) | 14.9 ms (14.6–16.1) | 0.81× |
| `struct_access` | 11.3 ms (11.1–11.7) | 11.3 ms (11.2–11.6) | 1.00× |
| `parallel` | 51.7 ms (50.5–56.2) | 51.1 ms (50.3–54.5) | 1.01× |
| `empty` | 4.7 ms (4.5–5.0) | 4.6 ms (4.2–4.9) | 1.03× |

`globals` and `closures` are left out, since a constant there gives a wrong answer by construction. `matrix` gives a wrong answer too, 3375000 for 68596875: the loops inside its function `make` are entered twice with different arguments, and the probe has no guard. Every other program printed the same as without the probe.

Nothing gains more than its spread. `loop` loses a fifth, with ranges that do not touch. `record_access` reads 0.81× with ranges that overlap because of one slow run of the base; at ten times the size, in the table of the ceiling, they are far apart. `fib_iterative` reads 0.89× with ranges that just overlap. The reason is the one above.

A guard would cost something as well. Compiling took 0.32 ms for `read_many` and 0.41 ms for the two kernels of `globals`, so an assignment that throws code away costs as much as several hundred thousand stores, and after 2,000 compilations in a process nothing is compiled any more. In `write_heavy`, whose bytecode loop assigns a global and then calls a compiled function that reads it, a million times, a turn takes about 72 ns today (77.2 ms in all, 76.2–77.7). One compilation for each assignment would be thousands of times that; giving up on a global after its first reassignment would bring it down to one compilation wasted for each function.

By the rule above it is not built.

## If someone builds it later

The generation counter is not a sufficient guard. It belongs to a thread, while a task has its own copy of the globals, and today it moves only when a function or a built-in is replaced. The place for a check is `load_globals`, which already looks at every global on every entry and could compare the bits there; nothing else can change a global while a kernel runs, except the kernel's own group, and lowering sees those writes.

A program with the cases that must keep working was run on the base binary and on the bytecode alone, with the same output: a constant reassigned between two calls to a number, `NaN` and `-0.0` (`1 / zero` must turn from `inf` to `-inf`, so a comparison with `==` is wrong), twenty changes in a row, a number that becomes a string, a callee that changes the global in the middle of a loop, and four tasks that each change their own copy while the main thread changes its. It checks today's behaviour only, since there is no new version to check.

## Verdict

No. The read-heavy win over 2× is not there to be had: with every value already in the instructions, `record_access` is 0.71× and `globals` without its load does not differ from the base by more than its spread. A write costs about 110 ns where a store costs half a nanosecond. Neither patching nor the constant version was built, and `src/` is unchanged.

## What this does not show

- One processor. A core that cannot hide a load behind the work before it, or a machine with an instruction that takes a 64-bit immediate, may see more.
- Numbers and bools only. The bytecode reads a global through a borrow, a tag and a clone, and a constant there might be worth something; that is another experiment.
- A loop whose whole body folds away once a value is known, such as `if DEBUG { ... }` on a global bool, was not measured. None of the programs counted above has one in native code.
- The numbers were taken on a machine with other small background load.

## What would come next

- In `write_heavy` the bytecode alone is faster than calling the compiled function, 62.5 ms (61.7–64.0) against 77.2. Crossing the boundary costs more than the one addition behind it. A function that small, called from bytecode, may be better left there.
- `globals` spends its time on the call, not on the load. Putting small callees into the loop is worth up to 1.67× there, and on `calls` and `closures` too, perhaps.
- A constant that Cranelift makes again on every turn costs `record_access` 40% when the limit is a literal. Holding a loop's literals in variables set before the loop could win that back in programs that write `while i < 100000000`; whether Cranelift would keep them there was not tried.
