# Experiment 54 — the Neural Engine runs the program

## Context

"The Neural Engine runs the program" in ROADMAP.md:

> Turn a function with branches and loops into operations on tensors and run it for thousands of tasks at once on the part of an Apple chip that is idle in most programs. [...] Experiment: the same 100,000 tasks as Experiment 15, against the thread pool and the GPU, counting joules; the thesis needs every answer right and a third of the thread pool's energy. Known failures: the engine calculates in 16-bit floats, so whole numbers above 2048 have to be split into parts, loops of unknown length do not fit a fixed graph, and starting the engine may cost more than the work

Since [Experiment 15](15-gpu-scheduler.md) the thread pool has changed twice. [Experiment 24](24-spawn-what-it-reaches.md) made a `spawn` cheap, and since [Experiment 31](31-weave-copies.md) a worker runs up to four copies of one loop in one kernel. The pool to beat is the one of `main` at 565348c.

## Hypothesis

Written and committed before anything was measured.

100,000 tasks that each run `crunch`, 1,000 turns of `total = (total + i * seed) % 1000003`, give the same 100,000 answers on the Neural Engine as on the thread pool, for at most a third of the energy.

- **The program** is [small.kp](31-weave-copies/small.kp) of Experiment 31: one `spawn` and one `send` a task.
- **The engine's side** is a model written by hand, which is the most that a translator could reach. It has to calculate `total` after every turn. Replacing the loop by a formula for its sum, or leaving the `%` to the end, is not allowed, since the thread pool does neither. `i * seed` may be kept as a running sum, which an ordinary compiler does as well.
- **The deciding row** compares two whole processes: `khipu run small.kp`, and a program that loads the finished model, writes the 100,000 seeds, runs the model and adds up the answers. Turning the model file into the engine's own format happens once on each machine and is given on its own.
- **Beside it, not deciding:** the same 100,000 answers from 100 tasks of 1,000 seeds each, which nearly removes the cost of `spawn`, against the engine with its model already loaded.

### How energy is read

The engine works outside the process, so the energy the system books to the process is not enough. The chip's own counters for the processor, the engine and the memory can be opened without a password, but on macOS 27.2 they stand still for a program without special rights. So the power of the whole machine is read from its sensor (`PSTR` of the system management controller), which needs no password and leaves nothing out. One side runs again and again for several seconds, the machine rests before and after, and the energy of one run is the mean power above rest, times the time, divided by the runs. For the thread pool the energy that the system books to the process is read as well, as a check of the method.

### The order, and where it ends

1. The work has to run on the engine, shown by more than a setting.
2. All 100,000 answers have to be right.
3. The deciding row has to be at most one third.
4. The loops of `benchmarks/`, `examples/` and the programs of the experiments are counted: how many could be written this way at all.

The first clear no among 1 to 3 ends the experiment. If all three hold, a small translator from the kernel's intermediate code is written outside `src/` and tried on at least three loops.
