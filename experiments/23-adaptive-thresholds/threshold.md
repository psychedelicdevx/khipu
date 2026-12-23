Written before the first measurement, 2026-12-23.

- Four numbers fixed by hand are swept: the calls before a function compiles (64), the worker threads (one for each core), the tasks a fixed amount of work is cut into, and the smallest number of new objects before a collection (32,768).
- The measure is energy times time for the whole process, the energy as the operating system accounts it to the process (`ri_energy_nj` of `proc_pid_rusage`). `powermetrics` needs an administrator and is not used.
- The best value of a workload is the one with the lowest median. Values whose range overlaps the best one's count as equally good, so a workload has a band of best values.
- A controller has something to find for a number only if two workloads have bands more than 2 times apart, with no value in both, AND the best single fixed value costs one of them more than 1.1 times its own best. The first half is the roadmap's threshold. The second keeps a difference nobody would notice from counting.
- If no number passes, the answer is no and no controller is built. If one does, a controller has to beat every fixed value on the workloads run together.
