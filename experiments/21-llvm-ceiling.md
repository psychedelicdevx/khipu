# Experiment 21 — the ceiling of an LLVM backend

## Threshold, written before measuring

The roadmap gives this item no number. The rule set beforehand: the kernels of the seven benchmarks in `benchmarks/cpu` are compiled by Cranelift and by clang at -O2 and -O3 from the same kernel IR, with the same checks and the same results. The gain of a benchmark is the time inside its kernels with Cranelift divided by the time with clang, compilation excluded. If the median gain over the seven is under 1.3× at both levels, a second backend is not justified. The other benchmarks that run in kernels are reported but do not count towards the median.
