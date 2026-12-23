# Experiment 17: complexity is a contract

## Hypothesis, written before any measurement

A function that says `costs n`, `costs n * log(n)` or `costs n * n` can be held to it by `khipu test`, which runs it at several sizes and looks at how the cost grows.

**Threshold.** For `map`, `filter` and `sorted` of the standard library, over 100 runs on this machine while other programs run: the right class is reported as broken in under 1% of the runs, and the class below the right one (`sorted` declared as `n`) is reported as broken in the other 99%. A way of measuring that misses either half is not built.

**Two ways of measuring.** Wall time, as the roadmap describes; and a count of work, loop turns and calls in the interpreter plus the items and bytes the built-in functions touch, with native code off.

**Two rules, both fixed in advance and both applied to both measurements.**

1. *Share.* Divide the cost at each size by the promised class at that size. Over the last three doublings the share may not have grown by more than 10%, unless it is levelling off, which means the last doubling added less than 0.6 of the average one.
2. *Fit.* Fit `a + b * class(n)` for each class by least squares on the relative error, and report the class with the smallest error. This is the roadmap's sentence.

Sizes double from 16 to 4096, or until a run has done half a million units of work. Time takes the smallest of seven interleaved repeats, each at least 0.1 ms long. Each function gets three lists: mixed, sorted, and all the same; the worst of the three counts.

Beside the three functions there are others that keep their class, for false alarms, and others that are deliberately in the wrong one, for misses.
