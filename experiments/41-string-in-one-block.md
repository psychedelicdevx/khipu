# Experiment 41 — a string is one block of memory, and a finished list gives back its unused room

## Context

Experiment 33 counted what the heap of a program is made of and found two kinds of waste it did not follow up:

- **A string is two blocks.** `Value::Str` is an `Rc<String>`: a block with two counts, a pointer, a length and a capacity, and a second block with the text. One block instead of two would save about a fifth of the bytes of the values in three of four servers.
- **A list keeps the room it grew into.** A buffer doubles when it is full, so up to half of it is empty. In `lists`, `matrix`, `sieve` and `orders` that was 24 to 43% of the heap.

Experiment 5 weighed `Rc<str>` for speed and did not build it: it cannot grow, so `s = s + x` would copy the whole string each time, 155 times slower at 80,000 appends. It also makes a pointer of two words, which does not fit in a `Value` of 16 bytes beside its tag.

The question: what do programs with many strings gain in memory and time from one block, and what does a list gain from giving back its room?

Records and structs are left alone.

## Hypothesis and thresholds, written before anything was measured

One block saves an allocation and at least 16 bytes for every string, and a string being appended to can keep room at its end in the same block. A list can give back its room when a collection finds it.

The programs are in `experiments/41-string-in-one-block`, written for this, but for `words` and `json`, which come from experiment 28.

| Group | Programs |
|---|---|
| keep strings | `lines`, `readings`, `orders`, `people`, `names`, and `examples/web/server.kp` with 20,000 notes posted |
| make strings and drop them | `words`, `json`, `slugs`, `append` |
| keep lists | `groups`, `tags`, `filtered`, `one_list` |

**Strings are kept in one block** if all of these hold:

1. The peak memory of the six programs that keep strings, less that of an empty program, falls by at least **15%** as the median.
2. At least **two** of the nine string programs that run to an end take at least **1.1×** less time.
3. No program of the suite in `benchmarks/`, no string program here and neither page of `benchmarks/http/server.kp` is slower beyond its spread: the two ranges do not overlap, or the median is more than 3% worse in two runs of the comparison.
4. `append`, a string built from 1,000,000 appends, stays linear: twice the appends take at most 2.5 times as long.

**Lists give back their room** if all of these hold:

1. The peak memory of the four programs that keep lists, less that of an empty program, falls by at least **15%** as the median.
2. The third line above, with the list programs in place of the string programs.

The two are judged separately. Before either is built, its ceiling is taken: the bytes by the sizes the allocator really gives, and for strings the time of a model outside Khipu. What cannot pass by its ceiling is not built.

What I expect: strings pass on memory, and on time in programs that make many strings through built-ins. Lists do not pass, since the unused end of a large buffer was never touched and so takes no memory, and small lists have little of it.
