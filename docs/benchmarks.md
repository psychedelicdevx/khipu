# Khipu Benchmarks

How fast Khipu is, measured honestly against Python, Node, C and Rust, including where it loses.

## What is measured

Every benchmark in `benchmarks/` is written five times: Khipu, Python, JavaScript (Node), C and Rust. Each version uses the same algorithm, the same inputs and prints the same answer. `benchmarks/suite.json` lists them with two input sizes:

- **Cold start** uses a small input, where start-up time matters. This is what a short script feels like.
- **Sustained** uses an input large enough that start-up is a small share of the time, and gives Node's JIT time to warm up. This is what a long-running program feels like.

| Group | Benchmarks |
|---|---|
| CPU | recursive and iterative Fibonacci, a plain loop, nested loops, prime sieve, matrix multiplication, Mandelbrot |
| Functions | call overhead, closures, local variables, global variables, record field access, struct field access |
| Collections | building and summing a list, creating records |
| Strings | interpolation, joining and measuring strings |
| Start-up | an empty program |

## Method

- **Median, not best.** Cold runs take the median of 21 runs, sustained runs the median of 5. The fastest and slowest runs are reported next to each median as the spread.
- **Start-up is included** in every time, because that is what a user waits for. The empty-program benchmark shows how much of each time is start-up alone.
- **Peak memory** is the highest resident memory of the process, read from the operating system for every run.
- **Interleaved order.** Each round runs the languages in a shuffled order, so heat or background activity drifting during a run does not favour one language.
- **One warm-up run per program is discarded.** macOS checks every newly built executable the first time it launches, which would otherwise add tens of milliseconds to one run.
- **Absolute times drift.** Long runs heat the machine and it may slow down; interleaving keeps the comparison fair, but expect a few percent of variation between full runs.
- **Answers are checked.** A benchmark only reports times if all five languages print the same answer on every run.
- **Compilation is not timed.** C is built with `clang -O2 -ffp-contract=off` (no fused multiply-add, so floating-point results match the other languages exactly) and Rust with `rustc -C opt-level=3`. Khipu runs its release build, which includes compiling to bytecode at start-up.
- **Parallel uses each language's own way to use every core.** The work is split into 8 independent pieces: Khipu uses `spawn` and a channel, Python a `ProcessPoolExecutor` (separate processes, since threads share one interpreter lock), Node `worker_threads`, C `pthread`, and Rust scoped threads. Start-up of the workers is part of the time.
- **Fair, not identical.** C and Rust use native integers where the answer is a whole number; Khipu, Python and Node use their normal number types. C and Rust stand in for the hardware's limit rather than as a like-for-like competitor.

Run it yourself:

```bash
python3 scripts/bench.py
```

`--quick` runs fewer samples, `--only fib,loop` picks benchmarks, `--cold-only` skips the long runs and `--no-write` leaves the files untouched.

## Results

### Environment

| | |
|---|---|
| date | 2026-12-09T01:05:30 |
| khipu | d5fee5d |
| cpu | Apple M5 |
| os | macOS-27.2.1-arm64-arm-64bit-Mach-O |
| python | Python 3.15.2 |
| node | v25.9.0 |
| c | Apple clang version 21.0.0 (clang-2100.3.34.2) |
| rust | rustc 1.100.0 (0ef1bc386 2026-11-09) |

### Start-up

An empty program, median of 21 runs: Khipu 4.1 ms · Python 12 ms · Node 20 ms · C 1.9 ms · Rust 2.1 ms.

### Sustained

Median of 5 runs, with the fastest and slowest run in brackets.

| Benchmark | Khipu | Python | Node | C | Rust | vs Python | vs Node |
|---|---|---|---|---|---|---|---|
| fib | 19 ms (19–20) | 127 ms (124–145) | 30 ms (29–31) | 4.8 ms (5–5) | 5.2 ms (5–11) | **6.6× faster** | **1.6× faster** |
| fib_iterative | 16 ms (16–33) | 406 ms (401–410) | 38 ms (38–40) | 8.3 ms (8–12) | 9.8 ms (9–10) | **24.8× faster** | **2.3× faster** |
| loop | 24 ms (23–46) | 2061 ms (1935–2779) | 132 ms (131–141) | 2.1 ms (2–6) | 2.6 ms (2–3) | **86.6× faster** | **5.6× faster** |
| nested_loops | 9.3 ms (9–10) | 219 ms (211–232) | 23 ms (22–48) | 3.8 ms (3–4) | 3.9 ms (4–4) | **23.6× faster** | **2.5× faster** |
| sieve | 18 ms (17–19) | 431 ms (424–467) | 46 ms (45–46) | 4.4 ms (4–5) | 4.7 ms (4–5) | **24.6× faster** | **2.6× faster** |
| matrix | 9.2 ms (9–18) | 239 ms (227–263) | 24 ms (24–26) | 2.8 ms (2–4) | 4.1 ms (4–5) | **26.1× faster** | **2.7× faster** |
| mandelbrot | 6.8 ms (6–16) | 226 ms (218–228) | 24 ms (22–40) | 3.4 ms (3–7) | 3.5 ms (3–6) | **33.0× faster** | **3.5× faster** |
| lists | 14 ms (14–14) | 260 ms (257–262) | 64 ms (62–82) | 4.2 ms (4–5) | 5.1 ms (5–13) | **18.6× faster** | **4.6× faster** |
| list_index | 14 ms (13–29) | 74 ms (73–83) | 22 ms (22–24) | 2.5 ms (2–3) | 2.4 ms (2–6) | **5.4× faster** | **1.6× faster** |
| records | 7.1 ms (7–7) | 317 ms (309–339) | 24 ms (23–24) | 2.0 ms (2–2) | 2.1 ms (2–3) | **44.7× faster** | **3.3× faster** |
| strings | 27 ms (27–27) | 270 ms (264–273) | 37 ms (36–38) | 79 ms (79–85) | 105 ms (105–111) | **9.9× faster** | **1.4× faster** |
| calls | 18 ms (14–18) | 185 ms (180–186) | 30 ms (30–58) | 1.9 ms (2–2) | 2.2 ms (2–2) | **10.2× faster** | **1.7× faster** |
| closures | 20 ms (19–20) | 224 ms (223–234) | 25 ms (24–43) | 4.3 ms (4–13) | 3.6 ms (3–4) | **11.4× faster** | **1.3× faster** |
| locals | 11 ms (10–12) | 258 ms (256–286) | 57 ms (56–57) | 1.8 ms (2–3) | 2.3 ms (2–2) | **24.0× faster** | **5.3× faster** |
| globals | 10 ms (9–27) | 310 ms (307–323) | 24 ms (23–26) | 4.3 ms (4–5) | 9.9 ms (10–15) | **30.0× faster** | **2.4× faster** |
| record_access | 11 ms (11–12) | 799 ms (781–829) | 25 ms (24–27) | 4.7 ms (4–10) | 10 ms (10–10) | **70.2× faster** | **2.2× faster** |
| struct_access | 10 ms (10–16) | 183 ms (181–190) | 24 ms (23–25) | 4.3 ms (4–8) | 9.9 ms (10–10) | **17.6× faster** | **2.3× faster** |
| parallel | 50 ms (47–55) | 305 ms (303–315) | 58 ms (56–64) | 19 ms (18–20) | 19 ms (18–20) | **6.1× faster** | **1.2× faster** |

### Cold start

Small inputs where start-up time matters. Median of 21 runs.

| Benchmark | Khipu | Python | Node | C | Rust | vs Python | vs Node |
|---|---|---|---|---|---|---|---|
| fib | 5.6 ms (5–8) | 22 ms (21–46) | 21 ms (19–34) | 2.3 ms (2–4) | 2.5 ms (2–3) | **3.9× faster** | **3.7× faster** |
| fib_iterative | 5.7 ms (5–8) | 51 ms (50–54) | 21 ms (20–48) | 2.6 ms (2–3) | 2.8 ms (3–9) | **8.8× faster** | **3.7× faster** |
| loop | 6.3 ms (6–7) | 209 ms (201–230) | 31 ms (29–32) | 2.0 ms (2–2) | 2.2 ms (2–3) | **33.0× faster** | **4.8× faster** |
| nested_loops | 4.6 ms (4–10) | 16 ms (15–21) | 20 ms (19–24) | 1.9 ms (2–3) | 2.2 ms (2–3) | **3.5× faster** | **4.3× faster** |
| sieve | 5.1 ms (5–6) | 24 ms (23–28) | 22 ms (21–45) | 2.0 ms (2–3) | 2.1 ms (2–3) | **4.7× faster** | **4.3× faster** |
| matrix | 4.9 ms (4–5) | 16 ms (16–36) | 20 ms (19–26) | 1.9 ms (2–3) | 2.1 ms (2–3) | **3.2× faster** | **4.1× faster** |
| mandelbrot | 4.6 ms (4–5) | 23 ms (22–27) | 20 ms (19–36) | 2.0 ms (2–5) | 2.1 ms (2–3) | **5.1× faster** | **4.5× faster** |
| lists | 5.5 ms (5–6) | 36 ms (35–59) | 24 ms (23–26) | 2.3 ms (2–6) | 2.7 ms (2–3) | **6.5× faster** | **4.3× faster** |
| list_index | 5.4 ms (5–13) | 18 ms (17–33) | 20 ms (19–24) | 2.0 ms (2–3) | 2.1 ms (2–3) | **3.2× faster** | **3.7× faster** |
| records | 4.8 ms (4–7) | 41 ms (40–44) | 22 ms (20–42) | 1.9 ms (2–2) | 2.1 ms (2–6) | **8.5× faster** | **4.5× faster** |
| strings | 6.5 ms (6–13) | 37 ms (36–47) | 22 ms (22–24) | 9.6 ms (9–10) | 9.9 ms (9–12) | **5.7× faster** | **3.4× faster** |
| calls | 5.8 ms (5–11) | 29 ms (28–42) | 20 ms (20–42) | 1.9 ms (2–5) | 2.0 ms (2–3) | **4.9× faster** | **3.5× faster** |
| closures | 5.9 ms (6–6) | 32 ms (31–59) | 20 ms (19–23) | 2.2 ms (2–2) | 2.2 ms (2–2) | **5.4× faster** | **3.5× faster** |
| locals | 4.9 ms (5–13) | 36 ms (35–38) | 23 ms (22–37) | 1.9 ms (2–2) | 2.2 ms (2–2) | **7.2× faster** | **4.7× faster** |
| globals | 5.6 ms (5–6) | 71 ms (70–101) | 20 ms (20–23) | 2.3 ms (2–3) | 3.6 ms (3–4) | **12.8× faster** | **3.6× faster** |
| record_access | 5.0 ms (5–8) | 92 ms (88–100) | 21 ms (20–41) | 2.2 ms (2–3) | 2.9 ms (3–4) | **18.4× faster** | **4.2× faster** |
| struct_access | 4.9 ms (4–5) | 29 ms (28–34) | 21 ms (20–41) | 2.1 ms (2–5) | 2.8 ms (2–3) | **5.9× faster** | **4.2× faster** |
| parallel | 10 ms (10–21) | 102 ms (101–105) | 40 ms (38–54) | 2.7 ms (2–3) | 3.0 ms (2–3) | **9.7× faster** | **3.8× faster** |

### Peak memory

Highest resident memory of any sustained run (cold run for start-up).

| Benchmark | Khipu | Python | Node | C | Rust |
|---|---|---|---|---|---|
| fib | 8.5 MiB | 12.9 MiB | 52.0 MiB | 1.6 MiB | 1.8 MiB |
| fib_iterative | 8.9 MiB | 12.9 MiB | 53.2 MiB | 1.6 MiB | 1.8 MiB |
| loop | 8.4 MiB | 12.9 MiB | 54.5 MiB | 1.6 MiB | 1.8 MiB |
| nested_loops | 8.7 MiB | 12.8 MiB | 52.2 MiB | 1.6 MiB | 1.8 MiB |
| sieve | 13.1 MiB | 35.8 MiB | 79.9 MiB | 4.5 MiB | 4.7 MiB |
| matrix | 9.7 MiB | 13.5 MiB | 55.2 MiB | 1.9 MiB | 2.2 MiB |
| mandelbrot | 8.7 MiB | 12.9 MiB | 53.9 MiB | 1.6 MiB | 1.8 MiB |
| lists | 32.8 MiB | 129.8 MiB | 226.2 MiB | 26.6 MiB | 26.8 MiB |
| list_index | 8.7 MiB | 12.9 MiB | 52.4 MiB | 1.6 MiB | 1.8 MiB |
| records | 8.7 MiB | 12.9 MiB | 55.0 MiB | 1.6 MiB | 1.8 MiB |
| strings | 8.6 MiB | 12.9 MiB | 60.6 MiB | 1.6 MiB | 1.9 MiB |
| calls | 8.7 MiB | 12.8 MiB | 54.1 MiB | 1.6 MiB | 1.8 MiB |
| closures | 8.7 MiB | 12.9 MiB | 52.5 MiB | 1.6 MiB | 1.8 MiB |
| locals | 8.7 MiB | 12.9 MiB | 53.9 MiB | 1.6 MiB | 1.8 MiB |
| globals | 8.5 MiB | 12.9 MiB | 52.4 MiB | 1.6 MiB | 1.8 MiB |
| record_access | 8.4 MiB | 12.9 MiB | 52.4 MiB | 1.6 MiB | 1.8 MiB |
| struct_access | 8.4 MiB | 12.9 MiB | 52.4 MiB | 1.6 MiB | 1.8 MiB |
| parallel | 38.1 MiB | 22.4 MiB | 129.2 MiB | 1.8 MiB | 1.9 MiB |
| empty | 6.9 MiB | 12.8 MiB | 48.3 MiB | 1.6 MiB | 1.8 MiB |

Raw samples for every run are in [`benchmarks/results/latest.json`](../benchmarks/results/latest.json).
## HTTP

Khipu, Node (built-in `http`), Go (`net/http`) and Rust (`std` only, one thread per connection),
same three routes (`/hello`, `/json`, `/file`), same box, same `wrk` command:
`wrk -t4 -c100 -d30s URL/ROUTE`. Requests/sec. Khipu, Node and Go keep connections alive; Rust-std closes each one.
Generated by `scripts/bench-http.sh`, not edited by hand.

| server | /hello | /json | /file |
|---|---|---|---|
| khipu | 142713.32 | 137716.43 | 94406.98 |
| node | 121101.03 | 115441.24 | 120659.27 |
| go | 131427.12 | 129797.50 | 131653.54 |
| rust-std | 31415.06 | 28610.75 | 31021.24 |
