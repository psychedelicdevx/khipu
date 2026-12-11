# Khipu Internals

These chapters describe how the Rust implementation under `src/` works, for someone who wants to change it or review a change to it. Each chapter names the files it rests on, quotes the code it explains in `excerpt` blocks that `python3 scripts/check-docs.py` checks against the source, and ends with what a reviewer of a change to that part should check. The rules a program sees are in [The Khipu Language Reference](../reference/README.md); these chapters are about the machinery behind them.

Every `js` block is a complete program, and a block followed by an `output` or `error` block prints exactly that, as in the reference.

1. [The scheduler, tasks and channels](scheduler.md): `spawn` and what it copies, the workers, the `World` and its counts, waiting and waking, `select`, deadlock, errors in tasks, the end of the program, loops inside tasks

The chapter on the bytecode compiler, the JIT and native kernels is still to be written.
