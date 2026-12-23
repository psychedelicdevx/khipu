# Khipu Roadmap

The smart adapt to the world. The fool tries to change it. This is the fool's notebook.

| Phase | Progress |
|---|---|
| 0. Foundations | `██████████` 12 / 12 |
| 1. Core language | `██████████` 10 / 10 |
| 2. Speed | `██████████` 7 / 7 |
| 3. Types | `██████████` 7 / 7 |
| 4. Benchmarks | `██████████` 8 / 8 |
| 5. Tooling | `██████████` 8 / 8 |
| 6. Concurrency | `██████████` 5 / 5 |
| 7. Ecosystem | `██████████` 6 / 6 |
| 8. Performance and final audit | `██████████` 18 / 18 |
| 9. HTTP without limits | `██████████` 23 / 24 |
| 10. Cleanup | `██████████` 10 / 10 |
| 11. Documentation | `██████████` 5 / 5 |
| 12. Batteries for a backend | `██████████` 9 / 9 |
| 13. Read by other programs | `██████████` 12 / 12 |

**Next up:** A 24-hour soak test under load with memory flat at the end, written down in docs/audit.md (half done: 16 hours 39 minutes on 2026-11-28 on a machine that was not idle, 8.7 billion requests, memory lower at the end than at the start but peaking at 1.48 GB, which was issue #32 and is fixed, an hour now peaks at 35.7 MB; the full run on an idle machine is still owed)

The bets that may never land are in the [Experimental](#experimental) section at the end. They are not counted above.

---

## Phase 0: Foundations ✅

- [x] Lexer: numbers and math operators
- [x] Parser with correct precedence (`2 + 3 * 4` is 14)
- [x] Calculator REPL
- [x] Variables (`let`) and `print`
- [x] Running `.kp` files (`khipu main.kp`)
- [x] `//` comments
- [x] Errors with line numbers
- [x] Booleans, comparisons, `&&` `||` `!`, `%`
- [x] `if` / `else if` / `else`
- [x] `while` loops and reassignment
- [x] Block scope (`let` inside `{ }` stays inside)
- [x] No truthiness, no coercion (`if 1` and `1 + true` are errors)

## Phase 1: Core language ✅

- [x] Strings, joining with `+`, escapes like `\n`
- [x] String interpolation: `"total: ${price + tax}"`
- [x] Functions: `fn`, parameters, `return`
- [x] Recursion and closures
- [x] `print` becomes a real built-in function
- [x] Lists: `[1, 2, 3]`, indexing, `len`
- [x] Records (objects): `{ name: "Ada", age: 36 }`
- [x] `for item in list` loops, `break` and `continue`
- [x] `none` instead of `null` and `undefined`
- [x] Modules: `import` other `.kp` files

## Phase 2: Speed ✅

- [x] Benchmark suite, with timings shown in the README
- [x] Resolve variables to slots before running
- [x] Skip scopes for blocks that declare nothing
- [x] Strings that are cheap to share
- [x] Bytecode compiler
- [x] Virtual machine that runs the bytecode
- [x] Faster than Python on every benchmark

## Phase 3: Types (the C# feel) ✅

- [x] Type annotations: `let age: number = 36`
- [x] A type checker that runs before the program does
- [x] Type inference for `let`
- [x] Typed function signatures
- [x] Structs / classes with methods
- [x] Enums with values, and `match`
- [x] Generics: `List<T>`

## Phase 4: Benchmarks ✅

- [x] Median of 20+ runs with spread, instead of best of 5
- [x] Separate cold-start and sustained (long-running) results
- [x] Peak memory for every benchmark
- [x] CPU set: iterative Fibonacci, nested loops, prime sieve, matrix multiply, Mandelbrot
- [x] Microbenchmarks: calls, local and global variables, record and struct access
- [x] C and Rust reference versions of every benchmark
- [x] Interleaved runs with raw results saved in `benchmarks/results`
- [x] docs/benchmarks.md: methodology, and every result, including where Khipu loses

## Phase 5: Tooling ✅

- [x] VS Code syntax highlighting
- [x] `.kp` file icon (KP, Go style)
- [x] Error messages that show the line and point at the problem
- [x] `khipu fmt`: one canonical formatting
- [x] `khipu test`: built-in test blocks
- [x] Language server: errors as you type, autocomplete, hover
- [x] Web playground (Khipu running in the browser via WASM)
- [x] Tree-sitter grammar (Zed, Neovim, GitHub)

## Phase 6: Concurrency (Khipu's signature) ✅

- [x] `spawn` lightweight tasks
- [x] Channels: `send` and `receive`
- [x] Tasks running on all CPU cores
- [x] `select` across several channels
- [x] No shared mutable state, so no data races

## Phase 7: Ecosystem ✅

- [x] Standard library: math, strings, lists
- [x] Files and the terminal
- [x] HTTP: fetch and a small server
- [x] Contracts: `requires`, `ensures`, `example`
- [x] Package manager
- [x] Compile Khipu to WASM for the web

## Phase 8: Performance and final audit ✅

Everything the benchmarks found, fixed and proven, then a full independent review of the project.

Memory
- [x] Lazy `range()` that never builds a list
- [x] Garbage collector that frees cycles
- [x] Peak memory below Python and Node on every benchmark

Speed
- [x] Faster function calls, so `fib` and `fib_iterative` beat Python
- [x] Beat Python on every sustained benchmark
- [x] Native compilation (Cranelift)
- [x] Compile Khipu straight to WebAssembly instructions, not only bundle the interpreter
- [x] Competitive with Node on the benchmark suite (as of 2026-12-08: faster on 18 of 18, strings 1.2 to 1.4× faster; see docs/audit.md and experiments/6-strings-in-native-code.md)
- [x] Start-up stays under 5 ms
- [x] Work stealing, so a busy core hands tasks to idle ones
- [x] Tasks also take turns inside deep recursion, not only in loops

Robustness
- [x] Fuzzing the lexer, parser, checker and VM finds no crash
- [x] Every error message tested, with line numbers
- [x] No `unsafe` code, or every use justified and tested

Final audit
- [x] Every roadmap item re-checked against the code and tests
- [x] Full benchmark rerun, with README and docs/benchmarks.md matching the new results
- [x] Every example and doc snippet runs as written
- [x] Independent review of the whole repo, with every finding fixed or written down

## Phase 9: HTTP without limits

Today `Http.serve` answers one request at a time on one thread. A backend should be bounded by the machine, not by the language.

Throughput
- [x] Every request is a task: accepted connections are handed to the scheduler and handled on every core, with the handler's globals copied once per worker, not per request
- [x] Keep-alive and pipelining, so a connection serves many requests without reconnecting
- [x] Zero-copy request parsing: headers and body are slices of the read buffer until the program asks for a string
  (the parser gives byte ranges into the read buffer, the buffer moves to the worker with the request, and each `Request` field is made from its range the first time the program reads it; a field read is one copy into an owned `string` or `bytes`, since those values own their data)
- [x] Responses written in one syscall, with bodies that stream (`Response.stream`) when they do not fit in memory
- [x] Throughput benchmark with `wrk` against Node, Go and Rust on the same box, in docs/benchmarks.md, for a hello route, a JSON route and a route that reads a file

Robustness
- [x] Limits on by default: header size, body size, request count per connection, and a slow-client timeout, each changeable from the program
- [x] Backpressure: when every worker is busy, new connections wait in the kernel's queue instead of in memory, and the server never grows without bound
  (connections and sockets wait in the event loop; when every handler worker is busy and the queue of parsed requests, twice the workers, is full, the loop stops reading and accepting until one frees; past `max_connections` open connections, 10,000 by default, it stops accepting; a WebSocket whose handler has 64 messages waiting is not read until it catches up; in each case the wait is in the kernel's buffers)
- [x] A handler that throws answers 500 and the server keeps running; the error is printed with its line like any other
- [x] Graceful shutdown: in-flight requests finish, new ones are refused, `Process.exit` waits for both
- [x] HTTPS serving with a certificate and key from files, using the TLS the client already has
- [x] Fuzzed: malformed requests, truncated bodies, invalid UTF-8 in headers and a client that sends one byte a second never crash or hang the server
- [x] Non-blocking IO: connections and open sockets wait in one event loop (`kqueue` on macOS, `epoll` on Linux) and only a request that is being handled holds a worker, so ten thousand idle connections cost memory, not workers, and the starvation limit above goes away
- [x] A native kernel that fails after writing to a list raises the error from the recorded site instead of rerunning the function in the interpreter, so a handler that survives the error never sees the write applied twice

Interface
- [x] `Request` gives method, path, query parameters, headers and body; `Response` sets status, headers and body, with `from_json`, `text`, `html` and `file` helpers
- [x] Routing in the standard library: match on method and path with parameters, written in Khipu in `src/prelude.kp`
- [x] WebSockets: upgrade a request, then `send` and `receive` on it like a channel
- [x] A `bytes` value: binary request bodies, `Response.file` for non-text files, and binary WebSocket frames in both directions, without going through a string
- [x] WebSocket subprotocols and compression: `Sec-WebSocket-Protocol` negotiated from a list the program gives, and `permessage-deflate` when the client offers it
- [x] A WebSocket client: `Http.websocket(url)` returns a socket that works with `send` and `receive` like the server side, over TLS when the URL is `wss`
- [x] `close(socket)` closes a WebSocket with a code and reason from the program, and `select` can wait on sockets alongside channels
- [ ] A 24-hour soak test under load with memory flat at the end, written down in docs/audit.md (half done: 16 hours 39 minutes on 2026-11-28 on a machine that was not idle, 8.7 billion requests, memory lower at the end than at the start but peaking at 1.48 GB, which was issue #32 and is fixed, an hour now peaks at 35.7 MB; the full run on an idle machine is still owed)
- [x] The WebSocket client at parity with the server: pings and a timeout on a silent server so a socket to a dead peer does not wait forever, `permessage-deflate` when the server accepts it, and the protocol the server chose readable from the program
- [x] `bytes` as a full value: `data[i]` for one byte, `bytes([..])` from a list of numbers, `File.read_bytes` and `File.write_bytes`, and binary bodies from `Http.get` and `Http.request`
- [x] `close(channel)` on a plain channel: `receive` drains what is queued and then gives `none`, `select` sees it like a closed socket, and `send` after `close` is an error with its line

## Phase 10: Cleanup ✅

Before the documentation is written, the code it describes is made small. Every item here removes something or merges two things into one; none adds a feature.

- [x] One home per kind of file: experiments under `experiments/`, the audit and the benchmark report under `docs/`, the community files under `.github/`, and nothing at the root but the README, the roadmap, the contributing guide, the licence and the Cargo files
- [x] Dead code: every function, variant and `pub` item in `src/` has a caller or a test, and the rest is gone
- [x] One of each: duplicated helpers merged so each job has one function (encoding in `src/web.rs` and `src/http.rs`, number formatting, error construction, request parsing)
- [x] Files by concern: `src/interpreter.rs` and `src/http.rs` split so a file is one thing, with tests beside the code they test
- [x] Dependencies: every crate in `Cargo.toml` justified in a line in CONTRIBUTING.md, `cargo audit` clean, and nothing kept for one call that a few lines could do
- [x] Error messages in one voice and shape across the parser, checker, VM and HTTP, each one tested (voice written in CONTRIBUTING.md; the parser found-to-got family cut and the ten uppercase starts decided, the other families kept because they already name the value and what was wrong, the server's own stderr diagnostics left as they are, exact-text tests added at every cut; the count and the remaining deployment-only messages are in docs/audit.md)
- [x] Every `unsafe` block in `src/jit.rs`, `src/native.rs` and `src/wasm.rs` states the invariant it relies on, and the ones that can go are gone
- [x] Clippy at `pedantic` reviewed: fixed, or allowed in one place with the reason next to it
- [x] `src/prelude.kp` without dead or duplicated functions, every function with an `example`
- [x] The pre-commit hook and the test suite timed and written down in CONTRIBUTING.md, with the slow tests named

---

## Phase 11: Documentation ✅

Written once the language has settled and the code is clean.

- [x] The Khipu Book: teaches the language
- [x] Khipu Language Reference: exactly how everything behaves
- [x] Standard Library Reference: every API, with examples
- [x] Khipu Internals: the Rust implementation, compiler, VM, garbage collector and scheduler
- [x] Documentation site that hosts all four: https://psychedelicdevx.github.io/khipu/, built by `scripts/build-site.py` and published from `main`

---

## Phase 12: Batteries for a backend ✅

Khipu has no package ecosystem and will not have one for years, so a backend can only be built in it if the standard library already holds the pieces. The line is the one Go drew: protocols and primitives that every backend needs, nothing that is an opinion. A wire protocol yes, an ORM no; password hashing and signed cookies yes, an identity provider no. Each item ships as a module of the standard library with an `example` on every function, a page in the reference, and a test against the real thing in CI.

- [x] `Postgres`: the wire protocol, connect with TLS, parameterised queries with rows as records and the column types mapped to Khipu's, transactions, a connection pool shared by the server's workers; tested in CI against a Postgres service
- [x] `Sqlite`: open a file or memory database, the same query and transaction API as `Postgres` so a program can start on one and move to the other; the dependency justified in CONTRIBUTING.md like every other
- [x] `Redis`: the RESP protocol, strings, hashes, lists, expiry and publish-subscribe, over the same pooled connection type; tested in CI against a Redis service
- [x] `Log`: structured logging as one JSON object per line on stderr with a level, a timestamp and fields, a request id minted by the server and carried through every log line of that request, and the server's own diagnostics moved onto it
- [x] `Metrics`: counters, gauges and histograms that are safe across workers, request count, latency and in-flight per route recorded by the server on its own, and a `/metrics` endpoint in the Prometheus text format from one call
- [x] Cookies and sessions: parse and set cookies with every attribute, and sessions in a signed and encrypted cookie with key rotation, built on the HMAC and AEAD already in the tree
- [x] Auth primitives: password hashing with a memory-hard function and a constant-time check, random tokens, JSON Web Tokens signed and verified with HMAC and ECDSA, and a bearer-token check a route can ask for in one line
- [x] Rate limiting: a token bucket per key shared across the workers answering 429 with `Retry-After`, and the same bucket kept in Redis so several machines share one limit
- [x] An example backend under `examples/` that uses every module above, runs in CI against the services, is soaked like the HTTP server was, and gets a chapter in the book

---

## Phase 13: Read by other programs ✅

A program that writes Khipu, an editor, a commit hook or a script, works from what `khipu` prints. Each item makes that output something it can act on in one step, without guessing at prose or running the program again, or makes a mistake show up before the program is run at all.

- [x] A run-time error inside a function lists the calls that led to it, innermost first, with each parameter's value and the line of the call, a recursion folded into one line
- [x] `khipu check` reads, checks and compiles a file without running it, and `--json` prints every error, failure and test result as one line of JSON with its kind, place, line text and calls
- [x] `khipu api` prints the standard library, or a program's own file, as signatures with their contracts and examples and without bodies, whole or one name at a time
- [x] Contracts as property tests: `khipu test` calls every function that has `requires` or `ensures` with random inputs of its parameter types, keeps the ones that pass `requires`, checks `ensures`, and shrinks a failure to the smallest input that still fails, printed as a call that can be pasted into an `example`
- [x] Typed holes: `?` where an expression is missing type-checks, and `khipu check` reports each hole with the type expected there, the names in scope that have that type, and the contracts that apply, instead of stopping at the first error
- [x] A function with a signature and contracts but no body type-checks, and `khipu test` lists it as unimplemented instead of failing, so a file of specs is a list of work that can be checked
- [x] Numbered error codes, stable across releases, in the text and the JSON, with `khipu explain <code>` printing a wrong and a right example for each; and a suggested edit in the JSON where a message already names the fix
- [x] The locals of the failing frame in the calls of a run-time error, which needs the compiler to record which slots are live at each instruction
- [x] Effects in the signature: `fn sync() uses Http, File`, a function without `uses` checked to call nothing that does I/O once one in its file has it, and `khipu run --allow net=<host>,file=<folder>` refusing at run time what the program was not given
- [x] Record and replay: `khipu run --record` writes every input the program takes, the clock, random numbers, files, the network and the order tasks ran in, and `khipu replay` runs it again exactly, so a failure seen once can be run again
- [x] Structural edits: `khipu rename`, `khipu move` and `khipu extract` change a program by its syntax tree with a diff in `--json`, and the language server gets rename and go-to-definition from the same code
- [x] `khipu check`, `test`, `run`, `api` and the edits served over the Model Context Protocol by one command, as the language server serves editors

---

## Experimental

Always the last section. Nothing here is promised. Each phase builds on the one before it, and each item is a bet with the measurement that confirms or kills it. The hypothesis is written first; it becomes a thesis only once the experiment says so. A ticked box here means the question was answered, and the line under it says which way.

### Experimental phase 1: Near C on typed code

The stable path. Khipu already checks types; the bet is that the interpreter should rarely run.

- [ ] Whole-program typed AOT: extend the kernel IR from numbers and bools to records, structs, lists, strings and closures, so every function whose types the checker proves compiles to native code, with bytecode only for what stays dynamic
  - Experiment 2 (experiments/2-typed-aot.md, 2026-11-28) got lists of numbers and bools with `push` and `for item in list`, number and bool globals, records read behind a field check and returned, and loops around all of them. Not done: strings (measured allocation-bound, not built), closures that escape, lists made inside a kernel and lists of lists, records as parameters, and compiling on proof instead of heat (measured, no gain, reverted).
  - Experiment 3 (experiments/3-matrix-and-closures.md, 2026-12-06) got loops that read lists of lists of numbers through a row table the boundary holds borrowed (`matrix` 111 → 8.6 ms) and loops that call an escaping closure held in a local, guarded on its prototype, with its captured cells buffered like globals (`closures` 114 → 20 ms); faster than Node on 16 of 18. Not done: lists built inside a kernel (measured under the spread, not built), lists of lists as parameters or written to, closures called outside a loop, strings and records as parameters.
  - Experiment 4 (experiments/4-kernels-inside-tasks.md, 2026-12-08) carried loop sources, function source and struct layouts across the pack boundary so a loop inside a spawned task compiles to a kernel as one in the main program does, with only a budgeted run keeping every loop on the bytecode (`parallel` 314 → 70 ms); faster than Node on 17 of 18. Not done: function kernels inside tasks (a deep recursion in a task is tested to take turns), and strings.
  - Experiment 5 (experiments/5-strings-without-the-allocator.md, 2026-12-08) took the allocator out of `strings` in the interpreter: a template and the strings joined to it build once, in place on the stack, into the buffer of the last string that died unshared, and a builtin reads a local argument without cloning it (`strings` 194 → 53 ms, no allocation per iteration); still faster than Node on 17 of 18. Not done: `Rc<str>` (measured, makes `s = s + x` quadratic), a small-string optimization (does not fit a 16-byte `Value`), a per-iteration arena (measured, nothing left for it to free), and strings in native code, which is what the last 1.4× to Node would take.
  - Experiment 6 (experiments/6-strings-in-native-code.md, 2026-12-08) let a loop kernel hold a string it builds and measures as a native buffer, appending literals and numbers formatted as the interpreter formats them, with its character count carried beside it so `len` is a register read (`strings` 53 → 30 ms, Node 37 to 41 ms); faster than Node on 18 of 18. Not done: a string crossing the kernel boundary (a loop variable, a global, an argument or a return value), a string read by anything but `len`, bools and strings interpolated in a kernel, and faster number formatting (three rewrites measured, none faster).
- [ ] Flat typed structs: a struct instance is plain memory with field offsets known at compile time, one load per field, no shape check; lists of structs can be laid out column-wise
  - Experiment 7 (experiments/7-flat-typed-structs.md, 2026-12-10) added the `struct_list` benchmark, two thousand particles in a list moved for N steps, and got a field instruction that trusts its cached offset when the shape pointer matches and reads a local's field where it lies (interpreted `struct_access` 254 → 171 ms), and loops over a list of structs, whose fields the boundary copies into a flat table, one load or store per field at an offset known when the loop compiles, and writes back after (`struct_list` 147 → 6.7 ms interleaved, and 6.9 ms against Node's 24 ms in the full-suite run after). Not done: outside a kernel an instance is still a vector of values behind a shape check, since the checker does not prove a receiver's struct (an opcode without the check measured at most 3%, not built); a list of structs as a function parameter, grown or shrunk in a kernel, or used other than by its items' fields; column-wise layout (measured, no gain on a loop that reads every field).
- [ ] 8-byte values: NaN-boxing or a tagged word instead of the 16-byte `Rc`/`RefCell` enum, with `UnsafeCell` where the compiler proves there is no aliasing
- [ ] Ownership instead of refcounting: escape analysis in the kernel lowering puts values that never leave a function on the stack or a per-call arena; only escaping values pay for `Rc` and the cycle collector
- [x] LLVM backend for `khipu build --release`: inlining, loop-invariant motion and SIMD that Cranelift does not do; Cranelift stays for the JIT and the web
  - Experiment 21 (experiments/21-llvm-ceiling.md, 2026-12-23): no. The same kernels through clang with every check kept gain a median 1.29× at -O2 and 1.27× at -O3, under the threshold of 1.3×, and SIMD gives nothing. Three changes to the Cranelift lowering bring the gap to 1.12×. Next would be inlining small functions: `closures` (6.4×) and `calls` (2.0×) are where clang still leads most.
- [ ] Interpreter polish last: register VM, unchecked indexing, direct tag dispatch (capped at about 1.5× and only worth it once the items above make the interpreter the cold path)

### Experimental phase 2: Hypotheses

Could work, could fail. Each starts with a two-to-three-day experiment; the thesis is only claimed if the numbers hold.

- [x] Memory is a compile-time problem: infer regions (frame, loop, task) for every allocation and free them with a pointer reset, so the hot path has no refcounts and no collector; escaping values are promoted at the `pack` boundary. Experiment: count `Rc` traffic and allocations per benchmark tagged by whether the value escaped its frame; the thesis stands if over 80% never escape. Known failure: a long loop allocating into a region that frees only at exit
  - Experiment 10 (experiments/10-regions.md, 2026-12-23) counted every value against its frame, its loop turn and its task: 37% stay in their frame on the HTTP server and 51% on the benchmarks with native code off, under the 80% the thesis needed, so no regions were built. Every value of a request died with it, so a region per request or per caller's loop turn would be a new hypothesis. Not done: inferring lifetimes in the compiler, and a server that keeps values between requests.
- [x] The test suite is the warm-up: record every observed type, shape, arity and loop kind while `khipu test` runs, then compile the whole program ahead of time specialized to that profile, with guards and bytecode fallback, so there is no JIT and no warm-up. Experiment: dump the profile from the examples' tests, run the examples, count the sites that see a type the profile never saw; under 5% misses is a thesis. Known failure: tests that exercise other types than production, so every guard misses
  - Experiment 9 (experiments/9-tests-as-warm-up.md, 2026-12-23): no. 100% of the examples' executions are at sites the tests never reached or with types they never saw, and 11.6% in the standard library, the only code with a test per function; the threshold was 5%. Parameters with a concrete declared type never missed, and the checker knows those without a profile.
- [x] The loop decides the layout: when the kernel IR sees a loop touching two fields of a struct list with no cross-iteration dependency, choose struct-of-arrays for that list and split the iterations across workers, without the programmer writing SIMD or tasks. Experiment: hand-convert `record_access` and `struct_access` to struct-of-arrays and a four-worker split in Khipu itself; under 3× means the analysis is not worth building. Known failures: lists that escape to row-wise code and transpose on every crossing, short loops that lose to commit cost, print order
  - Experiment 11 (experiments/11-loop-decides-layout.md, 2026-12-23): no. The three loops converted by hand to columns and four workers give `struct_list` 1.53×, under the 3× threshold, so the analysis is not built. The layout alone gains nothing on `record_access` and `struct_access` and halves the speed of `struct_list`, all of it bounds checks; the workers alone give 3.3 to 3.6×. Not done: SIMD, which is what columns would need.
- [ ] Adaptive thresholds instead of magic constants: the 64 calls before a function compiles, the size of a task chunk and when an idle worker is woken are today fixed numbers chosen by hand. Replace them with a feedback controller that measures energy × delay (joules times seconds, from `powermetrics` on macOS and RAPL on Linux) and moves each knob toward the minimum while the program runs. Experiment: sweep each constant by hand across `parallel`, `sieve` and the HTTP examples and record energy × delay; if the best value differs by more than 2× between workloads, a controller has something to find, and the thesis needs it to beat every fixed value on the mixed run. Known failures: a controller that oscillates, one that tunes itself to the benchmark and not the user's program, and measurement noise bigger than the gains
  - Experiment 23 (experiments/23-adaptive-thresholds.md, 2026-12-23) swept four numbers by energy × time. The calls before compiling and the number of tasks have no value that suits every workload, the worker threads and the collector's minimum do not pass the rule. No controller was built: one task for every 800,000 turns fits all three sizes of work, and the only program that wants another compile threshold wants cheaper calls into native code. The compile threshold went from 64 to 1,024 calls, which costs nothing measured and takes a program with 300 functions from 40 to 15 ms. Not done: the controller, the mixed run, and the HTTP server.
  - Experiment 26 made the call into native code cheaper: the loss per call to a tiny function fell from about 25 ns to 4–6 ns, and up to 200 functions called in turn are now faster compiled than not. Left: 300 of them, and functions that take a list or a struct or write a global. Next would be several small functions in one page.
- [ ] The profiler steers the search: a loop that runs the suite under a sampling profiler, takes the hottest function in the runtime, tries a rewrite of it, and keeps the rewrite only if the suite still passes and the benchmark gains more than its run-to-run spread, then goes again until a budget of attempts or a target is reached. The proposer sees the profile, the function and the rules of the repository; the judge, `scripts/bench.py`, the benchmark programs and the tests, is out of its reach, so a change to the measurement is not a result. Why Khipu: the suite, its spreads and the correctness gate exist, so the loop is only the loop. Experiment: one night on the six benchmarks where Khipu trails Node, logging every attempt with its number, kept or reverted; a thesis if the kept changes add up to 1.3× on any of the six without a loss elsewhere, and a result worth keeping either way if the log names a hot spot nobody had looked at. Known failures: a benchmark too noisy to judge small gains, a proposer that finds the same three rewrites every night, and gains that vanish once the typed native tier changes what is hot

### Experimental phase 3: Only a mad engineer would try

Each is less insane in Khipu than anywhere else, and each has been tried in research and never shipped.

- [x] The compiler that searches for its own output: a stochastic superoptimizer (STOKE-style) as the backend for hot kernel blocks, verified against the interpreter on thousands of inputs and proven with an SMT solver, with results cached by block hash so the compiler gets faster the longer you own it. Experiment: random search of 10 million candidates per block over the five numeric benchmark kernels; a thesis only if any block beats the Cranelift output. Known failures: floating-point edge cases that agree on a million inputs and disagree on one, compile times in minutes before the cache warms
  - Experiment 20 (experiments/20-superoptimizer.md, 2026-12-23): the threshold is met, four blocks of five beat Cranelift and `matrix` by 1.38×, but every find is a rule the lowering lacked, so the search is a way to find rules and not a backend. z3 proves the comparisons and conversions and gives no answer on products written in two ways.
- [x] The program runs before it is written: execute everything up to the first I/O call at compile time and ship only the residue, every constant folded and every struct already built; then the Futamura projections, a Khipu interpreter written in Khipu fed to the same evaluator yields a compiler for free. Experiment: stop the interpreter at the first `Http`, `input` or file call, snapshot the globals, emit a program that starts from the snapshot, and measure how much of the HTTP server examples' start-up collapses; stage two is worth a month only if start-up drops to microseconds and the residue is smaller than the source. Known failures: deciding what to unfold is the whole field of partial evaluation; input-dependent loop bounds
  - Experiment 16 (experiments/16-snapshot-start.md, 2026-12-23) measured stage one: no. Start-up inside the process falls from 1,695 to 159 µs, against a limit of 100, and the snapshot is 4.5 to 16 times larger than the source of the server examples. 90% of start-up is parsing, checking and compiling the standard library, so preparing the library alone is the better next step.
- [ ] Speculative parallelism: run the iterations of a plain `for` loop on every core with private copies via `pack`, commit in order, roll back on conflict, with `print` buffered so output stays in iteration order. Experiment: write the records and struct benchmark loops as chunked tasks by hand to measure the ceiling with zero speculation cost; under 2× on eight cores kills it, 5× or more earns a conflict detector for list indices only. Known failures: loops that append to one list conflict on every iteration, memory doubles while copies are alive, and a missed aliasing path is a silent wrong answer, the worst failure a language can have
  - Experiment 12 (experiments/12-speculative-parallelism.md, 2026-12-23): not enough. The ceiling on eight workers with no speculation cost is `record_access` 6.8×, `struct_access` 6.3× and `struct_list` 4.31× (5.09× when it runs for over a second), between the 2× that kills it and the 5× that earns a conflict detector, so nothing is built. A split costs 16 µs on four workers and a copied struct about 240 steps of the loop. Not done: threads sharing a list of numbers with no copies.

### Experimental phase 4: Insanity

Never tried, because the failure margin is far higher than anything above. Each one sounds insane, is insane, and would work insane.

- [x] The GPU is the scheduler: run the bytecode VM itself on the GPU, one GPU thread per Khipu task, with the `pack` graph as the flat memory a GPU wants and channels as atomic queues in device memory. Ten thousand `spawn`s become ten thousand hardware threads instead of eight workers taking turns. Why Khipu: tasks share no mutable state, so the only thing the GPU memory model cannot do is the one thing the language already forbids. Experiment: a cut-down VM in WGSL that runs only numbers, bools, lists and channels; `spawn` 100 000 tasks that each do 1 000 iterations and compare against the thread pool. Under 10× kills it, since the transfer and divergence costs only grow from there. Known failures: divergent control flow serializes a warp to one task at a time, double precision runs at a fraction of single, strings and records have no home on the device, and any host call from a task stalls everything
  - Experiment 15 (experiments/15-gpu-scheduler.md, 2026-12-23) ran Khipu's own bytecode in a WGSL VM, one GPU thread a task, with software `f64`, lists, channels and `spawn` on the device: 100,000 tasks of 1,000 iterations 2,859 → 73 ms (39×), every answer identical. Most of that is `pack` copying all globals on each `spawn`; a trial `pack` that copies only what a task reaches takes the thread pool to 314 ms and the GPU's lead to 4.4×, under the threshold. Next: fix `pack`, then measure again. Not done: strings, records and structs on the device, sorting the queue by function, Linux.
  - Experiment 24 (experiments/24-spawn-what-it-reaches.md, 2026-12-23) gives a task only the globals its functions reach, followed through the values themselves: 100,000 tasks 3,237 → 292 ms. A task waiting to start takes 7.1× less memory, a started one 3.9×, under the 5× set in advance. Code passed from task to task is no longer copied at each step, and a compiled function is checked against the globals it runs with, which corrects a wrong answer. Next: native loops over ranges, and Experiment 15 measured again.
- [x] Start every core in the future: a sequential loop runs on all cores at once, each core starting at an iteration the runtime has not reached yet, with its starting variables predicted from the first iterations (counters are linear, sums are linear, most induction variables are a line). When the real execution arrives at that iteration, the prediction is checked; if it was right the whole chunk is already done, if it was wrong the chunk is thrown away. Why Khipu: the kernel IR already knows every variable a loop reads and writes, so the predictor knows exactly which values it must guess and the check is a comparison of a few f64s. Experiment: log the loop variables at every iteration of the benchmark loops and measure, offline, how many iterations ahead a linear predictor is still right; `loop` and `sieve` should be predictable forever, `mandelbrot` for zero iterations. A thesis only if over half of the loop time in the suite sits in predictable loops. Known failures: anything that accumulates floating-point error breaks the equality check, a loop that writes to a list is predictable only if the writes are too, and the wasted energy of wrong guesses on a laptop
  - Experiment 13 (experiments/13-start-in-the-future.md, 2026-12-23): no. A line is right for 14% of the loop time in `benchmarks/cpu` (19% by native time), not over half. Counters and list lengths are lines, sums are not: `loop` is predictable for zero iterations. Splitting whole-number sums across cores needs no prediction and would cover all of that loop time.
- [x] Data lives inside the instructions: globals, struct field offsets and constants are not loaded from memory but baked into the machine code as immediates, and assigning to a global patches every instruction that used it, in place, while the program runs. A read of a global is zero loads; the price moves to writes, which become code patches with an instruction-cache flush. Why Khipu: globals are already tracked by a generation counter that invalidates native code on assignment, so the list of code sites that depend on each global exists, and the language has no pointers to globals that could bypass the patch. Experiment: patch only numeric globals in the Cranelift output and run `globals` and `record_access`; the thesis needs a read-heavy win over 2× with the write-heavy case no more than 20% slower. Known failures: W^X memory policies on macOS and most Linux hardening make writable code a fight with the operating system, a write-heavy loop flushes the instruction cache on every assignment and runs 100× slower, patching while another thread executes the same instruction is undefined in every architecture manual, and a patch that lands one byte off is a crash with no useful message
  - Experiment 19 (experiments/19-data-in-instructions.md, 2026-12-23): no. Native code already holds almost everything in registers, constants put in by hand give 0.71× on `record_access` and no gain on `globals`, and patching makes a write-heavy loop 151× slower where 20% was the limit. Treating a never-reassigned global as a constant gains at most 2% on programs written for it, so it was not built either.

### Experimental phase 5: New era

Ideas with no shipped or published equivalent that we know of. The closest prior work is named so the claim can be checked, and each would be new if it works at all.

- [x] The program is what it did: compile the grammar of the execution trace. Run the program once in the interpreter, record the dynamic instruction stream, and compress it with a grammar inference algorithm (Sequitur, Re-Pair). Every repeated structure becomes a grammar rule, whether it is a loop, a function, or a sequence that crosses three function boundaries and no static compiler would ever see as one unit. Emit native code per rule, with a guard where the recorded trace diverged. The compiled program's shape comes from what the program actually did, not from how it was written. Closest prior work: Larus's whole-program paths (1999) compressed traces with Sequitur for profiling only; trace JITs compile one loop at a time. Experiment: record the trace of the five numeric benchmarks, run Sequitur, and count how much of the trace the top twenty rules cover; over 90% means the grammar is a compilable program. Known failures: traces are gigabytes for a second of execution, a different input gives a different grammar, and a rule that only repeats because of the input's accident guards and bails everywhere
  - Experiment 14 (experiments/14-trace-grammar.md, 2026-12-23): the top twenty rules cover over 99.8% of all five traces, so the threshold is passed, but the rules are loop iterations the parser already names and the native tier already compiles. No rule crosses functions in a way inlining would not. Not worth building on these programs.
- [x] Entropy-budgeted compilation: measure the information content of every site. Observe each call site, field access, loop and parameter while the tests run and compute the Shannon entropy of what passed through it, in bits. Zero bits is a constant and gets folded, a struct field with zero bits is removed from the struct, one bit gets two specialized versions, three bits get eight, and above a budget the site stays generic. Specialization is spent exactly where information is scarce, which is where it pays, and the same number decides memory layout and code layout. Closest prior work: inline caches with a fixed megamorphic threshold, constant propagation; nobody uses entropy as the budget or applies it to layout. Experiment: instrument the VM to record a histogram per site over the examples' tests and print the entropy table; the thesis needs most sites under two bits and the hot ones under one. Known failures: tests with low entropy and production with high, so every specialization misses; entropy estimated from few samples is wrong in the direction that specializes too much
  - Experiment 8 (experiments/8-entropy-per-site.md, 2026-12-23): the threshold is met, every site under two bits of type and every hot benchmark site under one, but 4,122 of 4,162 sites saw exactly one type, so a budget has nothing to choose between. Counted by value 15% of the hot benchmark sites are under one bit, and 11 of 14 sites constant under the tests were not constant in the programs. Not built.
- [x] Complexity is a contract: `costs n * log(n)` next to `requires` and `ensures`. The function declares its complexity class in terms of its arguments; `khipu test` runs the `example` blocks at several sizes, fits the measured times, and fails the test when the fit is a worse class than the contract, so an accidental quadratic is a failing test, not a production incident. The compiler uses the declared class too: a function that costs `1` can be called inside a loop kernel, one that costs `n` cannot be hoisted. Closest prior work: Goldsmith's empirical computational complexity (2007) as a standalone profiler, resource-aware ML as a static analysis; no language has it as a contract the test runner checks. Experiment: add the fit to `khipu test` for the standard library's sort, map and filter and see whether it distinguishes `n`, `n * log(n)` and `n * n` reliably on a laptop with other programs running; the thesis needs under 1% false failures across 100 runs. Known failures: timing noise at small sizes, cache effects that look like a class change, constants that hide a class for every size the tests can afford
  - Experiment 17 (experiments/17-complexity-contract.md, 2026-12-23) added `costs` next to `requires` and `ensures`, with amounts such as `len(xs) * log(len(xs))`. `khipu test` runs the function on arguments of size 16 to 4096 and counts loop turns, calls and the items and bytes built-in functions touch, so the answer is the same on every run (0 false alarms in 300 runs of `map`, `filter` and `sorted`, `sorted` as `n` caught 100 of 100; wall time at the same sizes had up to 26 false alarms in 100). The list methods of the standard library declare their costs. Not done: the compiler does not use the class, since a test does not prove it; a class hidden behind a large constant is not seen; time, memory and waiting are not counted.
- [x] Laws the compiler finds for you: for every function, test candidate laws over random inputs, commutativity `f(a, b) == f(b, a)`, idempotence `f(f(x)) == f(x)`, involution `f(f(x)) == x`, linearity `f(k * x) == k * f(x)`, order independence `f(reverse(xs)) == f(xs)`, and propose the ones that hold as `ensures` contracts the fuzzer then guards, so an edit that breaks a law fails a test. Closest prior work: QuickSpec discovers equational laws for Haskell functions; no language turns the laws into contracts in the source. One hard line: a law found by testing is a conjecture, safe as a contract or a test, never on its own a licence to optimize; a fold is parallelized on a discovered associativity only when the programmer confirms it or the checker proves it, because one counterexample at the millionth input is a silently wrong program. Experiment: run the discovery over `src/prelude.kp` and `examples/`, count the real laws it finds and the false ones, then break one law per standard-library function on purpose and count how many the generated contracts catch. Known failures: laws that hold for every random input and fail on the structured one, numeric laws broken by floating-point rounding, and a flood of trivial laws nobody wants in their source
  - Experiment 18 (experiments/18-found-laws.md, 2026-12-23): no. 95% of the proposed laws are true, but they catch 20 of 63 breakages (32%, half needed), so `khipu laws` was not kept. Comparing a function with its earlier version on random inputs told all 63 apart, and is the better next step.
