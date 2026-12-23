# Khipu Internals

These chapters describe how the Rust implementation under `src/` works, for someone who wants to change it or review a change to it. Each chapter names the files it rests on, quotes the code it explains in `excerpt` blocks that `python3 scripts/check-docs.py` checks against the source, and ends with what a reviewer of a change to that part should check. The rules a program sees are in [The Khipu Language Reference](../reference/README.md); these chapters are about the machinery behind them.

Every `js` block is a complete program, and a block followed by an `output` or `error` block prints exactly that, as in the reference.

1. [The scheduler, tasks and channels](scheduler.md): `spawn` and what it copies, the workers, the `World` and its counts, waiting and waking, `select`, deadlock, errors in tasks, the end of the program, loops inside tasks
2. [From source to a checked program](frontend.md): tokens and positions, how the parser builds the tree and what it rewrites, types and inference, going on after a mistake, modules, how an error becomes a message with a code
3. [Bytecode and the virtual machine](vm.md): the instructions and how they are fused, slots, globals and cells, loops, `match`, contracts, calls and methods, depth and time, the lines and calls of an error
4. [Values and garbage collection](memory.md): how each kind of value is held, lists of numbers, record shapes, comparing and printing, reference counts, how cycles are found and freed
5. [Native code](jit.md): which functions and loops qualify, how the Cranelift IR is built, crossing the boundary, the three faults, why the unsafe code is sound, WebAssembly
