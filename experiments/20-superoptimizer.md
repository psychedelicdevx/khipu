# Experiment 20 — the compiler that searches for its own output

## Threshold, written before measuring

From the roadmap: random search of 10 million candidates per block over the five numeric benchmark kernels; a thesis only if any block beats the Cranelift output. The five are fixed here as `fib_iterative`, `loop`, `nested_loops`, `matrix` and `mandelbrot`, the benchmarks in `benchmarks/cpu` whose inner loop is number arithmetic; `fib` is a call and `sieve` a store of bools. A block beats the Cranelift output if the candidate gives the same bits on every test input and its measured time is lower by more than the spread of the runs. A lower instruction count or a lower estimated cost does not count.
