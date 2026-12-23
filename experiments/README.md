# Experiments

Each file is the write-up of one item from the [Experimental section of the roadmap](../ROADMAP.md#experimental): the context, what was built, the numbers, and what was left out. The numbers are taken the way [docs/benchmarks.md](../docs/benchmarks.md) describes, and the honest ones include the runs that lost.

| File | Roadmap item | Outcome |
|---|---|---|
| [1-flat-structs.md](1-flat-structs.md) | Flat typed structs, first slice: structs inside a kernel | 20× on struct-heavy loops; merged |
| [1b-structs-across-calls-and-lists.md](1b-structs-across-calls-and-lists.md) | Flat typed structs, second slice: structs across calls, lists of numbers | `list_index` 5.6× faster than Python, 1.8× than Node; merged |
| [2-typed-aot.md](2-typed-aot.md) | Whole-program typed AOT, first pass: lists, globals and records in native code | 4 to 22× on `calls`, `lists`, `sieve`, `globals`, `records`, `record_access`; faster than Node on 14 of 18; strings and typed-first-call measured and not kept |
| [3-matrix-and-closures.md](3-matrix-and-closures.md) | Whole-program typed AOT, second pass: lists of lists and escaping closures in native code | `matrix` 13× and `closures` 5.7× faster; faster than Node on 16 of 18; lists built inside a kernel measured and not built |
| [4-kernels-inside-tasks.md](4-kernels-inside-tasks.md) | Whole-program typed AOT, third pass: loops inside spawned tasks compile to kernels | `parallel` 4.5× faster; faster than Node on 17 of 18; function kernels in tasks left off, since the benchmark's loop compiles without them and a task's deep recursion is tested to take turns |
| [5-strings-without-the-allocator.md](5-strings-without-the-allocator.md) | Whole-program typed AOT, fourth pass: strings without the allocator | `strings` 3.7× faster with no allocation per iteration; still behind Node 1.4×, so faster on 17 of 18; `Rc<str>`, a small-string optimization and a per-iteration arena measured and not built |
| [6-strings-in-native-code.md](6-strings-in-native-code.md) | Whole-program typed AOT, fifth pass: strings in native code | `strings` 1.8× faster (53 → 30 ms), ahead of Node's 37 to 41 ms; faster than Node on 18 of 18; three rewrites of number formatting measured and not kept |
| [7-flat-typed-structs.md](7-flat-typed-structs.md) | Flat typed structs, third slice: the interpreter's field path and loops over lists of structs | new `struct_list` benchmark 146.6 → 6.7 ms (21.8×), ahead of Node; interpreted `struct_access` 1.5× faster; an opcode with no shape check and a column-wise layout measured and not kept |
| [10-regions.md](10-regions.md) | Memory is a compile-time problem | no: 37% of the HTTP server's values and 51% of the benchmarks' (native code off) stay in the frame that made them, where the thesis needed 80%; tracking and counts cost a few percent at most, the allocator 14 to 28% where values are made; nothing built |
| [11-loop-decides-layout.md](11-loop-decides-layout.md) | The loop decides the layout | No: `struct_list` 1.53× from columns and four workers together, against a threshold of 3×; the layout alone is 1.00× on the other two and 0.49× here; not built |
| [12-speculative-parallelism.md](12-speculative-parallelism.md) | Speculative parallelism | Not enough: 6.8×, 6.3× and 4.31× on eight workers with no speculation cost, against a threshold of 5×; a split costs 16 µs and pays from about 20 µs of work; not built |
| [13-start-in-the-future.md](13-start-in-the-future.md) | Start every core in the future: how far ahead a line predicts the loop variables | No: 14% of the loop time in `benchmarks/cpu` (19% by native time) is in loops a line gets right, against the 50% asked for; sums of a counter are parabolas, so even `loop` fails; nothing built |
| [14-trace-grammar.md](14-trace-grammar.md) | The program is what it did: Sequitur over the instruction trace | The number holds (twenty rules cover over 99.8% of every trace, 90% asked for) but the rules are the loops the source already names, and a cut at loop headers covers 100% with less code; not worth building |

A new experiment gets the next number, a file here, and a box in the roadmap it will tick or leave open.
