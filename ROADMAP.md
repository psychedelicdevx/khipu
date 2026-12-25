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
| 14. Everyday language | `█░░░░░░░░░` 1 / 9 |
| 15. A wider library | `███████░░░` 8 / 12 |
| 16. Tools | `█████░░░░░` 5 / 11 |
| 17. Khipu at scale | `░░░░░░░░░░` 0 / 7 |
| 18. Security tools | `░░░░░░░░░░` 0 / 7 |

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

## Phase 14: Everyday language

What a program in another language takes for granted and Khipu still lacks.

- [x] Numbers and text as people write them: `1_000_000`, `0xff`, `0b1010`, `1e-9`, `\u{1f600}`, `\r`, text over several lines, and `+=`, `-=`, `*=`, `/=`, `%=`
- [x] Bit operations on whole numbers
- [x] Patterns that look inside: nested variants, structs, records and lists, several patterns in one arm, a condition on an arm, ranges, and `let` that takes a value apart
- [ ] Errors a program can catch and go on from, with their code, message and line, also around tasks and requests, and code that runs on the way out
- [x] Parameters with a default, arguments by name, `|>`, and names for types
- [x] `for index, value in list`, ranges with a step and an end that counts, and loops over text and the fields of a record
- [x] Structs and enums with type parameters
- [ ] Interfaces: what a type must be able to do, checked before the program runs
- [ ] `Map` and `Set`: keys that are not known in advance, in constant time, in the order they were added

---

## Phase 15: A wider library

- [x] `Time`: now, dates, calendars, time zones, durations, formatting and parsing, `sleep`, timers, and a `select` that gives up after a while
- [ ] `Regex`: matching in linear time, groups, replacing and splitting
- [x] `Hash`, `Base64`, `Hex`, `Url` and `Uuid`
- [ ] `Csv` and `Toml`, read and written, with errors that name the line
- [x] Folders, paths and what is known about a file; temporary files; watching for changes
- [ ] Running other programs, with input, output and an exit code
- [x] `Net`: TCP and UDP, client and server, with TLS
- [x] `Mail`: a message with attachments, sent over SMTP
- [x] `Mysql`, with the same calls as `Postgres` and `Sqlite`, and migrations for all three
- [x] Forms and uploads, server-sent events, CORS and a folder of files in one call for `Http`
- [x] More for lists, text, numbers and random values with a seed
- [ ] `Zip`, `Gzip` and `Tar`

---

## Phase 16: Tools

- [x] `khipu --help`, `khipu --version`, `khipu new`, and suggestions for a mistyped command
- [x] `khipu build`: one executable file with the program inside
- [x] `khipu watch`: run or test again when a file changes
- [ ] A debugger: breakpoints, steps, calls and variables, in the terminal and in editors
- [ ] `khipu test` by name, in parallel, with coverage; `khipu bench` for a program's own benchmarks
- [ ] `khipu profile`: where the time and the memory of a program go
- [ ] `khipu lint` and `khipu doc`
- [ ] References, symbols, signatures, quick fixes and inlay hints in editors
- [x] A prompt with history, completion and several lines
- [ ] Packages with versions, a lock file and checked contents
- [x] Twenty programs people would really write, each with tests

---

## Phase 17: Khipu at scale

What a backend with many servers, many people and much traffic needs. Each item is done when it is measured, not when it is written.

- [ ] Recording that stays on in production: the last minutes of every server kept in bounded memory, secrets left out, at most 5% of the throughput, and `khipu replay` of one failed request out of millions
- [ ] One request followed through several services, in the logs and as OpenTelemetry traces, and replayed across them
- [ ] A new version without a lost request: the old process finishes what it has while the new one takes over the port
- [ ] Jobs that survive a crash and are shared by many servers: queues, retries, schedules and one leader, on Postgres and Redis
- [ ] Programs of 500,000 lines: checked again in under a second after an edit, by keeping what did not change
- [ ] HTTP/2 and gRPC, as server and as client
- [ ] The same backend in Go, TypeScript, Python and Khipu, with code size, speed, memory and mistakes caught, for anybody to run again

---

## Phase 18: Security tools

What people need who test, watch and defend systems they are responsible for.

- [ ] A scope the program cannot leave: `--allow` takes networks, hosts and ports, holds after names are looked up and after redirects, and a report says what was asked and what was refused
- [ ] Evidence: a recording with a chain of hashes and a signature, so that a finding can be replayed and nobody can change it afterwards
- [ ] Bytes as people read them: patterns over bits and bytes, both byte orders, and readers for PCAP, ELF, Mach-O, PE and X.509
- [ ] Thousands of connections at once with a limit per host, TLS details of the other side, DNS records and raw HTTP requests as written
- [ ] Detection: rules over logs that keep running, Sigma rules, Syslog and JSON events, and reports as SARIF, HTML and Markdown
- [ ] Fuzzing of a function and of a server by `khipu test`, led by coverage, with the smallest input that fails
- [ ] An outside review of `--allow`, TLS, `Auth`, `Jwt` and the package manager, with its report in `docs/`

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
  - Experiment 55 (experiments/55-four-faults-of-the-interpreter.md, 2026-12-24): four faults of the interpreter that Experiment 51 found, mended on their own: comparing strings counted references, a record's field was compared by name after its shape had matched, a loop refused by native code gathered its variables at every start, and a method such as `text.len()` was a call that made a call. Eight ordinary programs are 1.19× faster in the median, `page`, `slugs` and `table` 1.35 to 1.39×, and nothing in the suite is slower. A fifth change, remembering a struct's methods and fields at each place, gave 1% at most and was left out.
  - Experiment 51 (experiments/51-every-typed-function-native.md, 2026-12-24): no for the design that was built. Cranelift code over the interpreter's own slots covers seven eighths of the instructions of `handler` and gives it 1.09 to 1.15×, and the median of eight programs 0.99 to 1.03×, where 1.5× was asked. The next design has to leave out reference counts where a value is only read, inline the helpers, and make calls between Khipu functions without the bytecode. Two estimates of what that could give in the median: 1.46× (one round of samples) and 1.70× (by hand). `inventory` and `tree`, which call small functions and read fields, would gain about 2×.
  - Experiment 59 (experiments/59-small-functions-inline.md, 2026-12-24): small functions put inline by hand make three of six programs 1.4 to 4.1 times faster. In native code a small kernel now goes into the one that calls it, and a loop that then calls nothing holds its globals in registers: calls 1.8 times, closures 4.3 times, globals 1.25 times, nothing slower. That is two of six programs where three were asked. The same on the bytecode gave only inventory, 1.26 times for 344 lines, and slowed words and tree by 2 to 3%, so it is not built in. What is left for inventory is native code that can hold a record with a string in it.
  - Experiment 63 (experiments/63-read-in-place.md, 2026-12-24): yes, and only just. An item, a field or a local that is only compared or indexed is read where it lies. `words` is 1.43 times faster, `inventory` 1.13, the median of eight programs 1.046 where 1.04 was asked, and nothing is slower beyond the spread. The largest count left is the function that is called, 55% of the counts in `tree`.
  - Experiment 60 (experiments/60-room-for-one-more.md, 2026-12-24): no by its thresholds, three of six missed, but merged, since one slow endpoint no longer takes the server down. When all handlers calculate or wait and a request has waited 5 ms, more start, up to 256 or `max_handlers`, and a request that finds none for 30 s gets a 503. Beside 20 to 100 requests that calculate a small one takes 7 ms where it got no answer in 4 s. The price: 39 MB a minute after a burst where it was 9, 108 where it was 21 with `Http.get`, nearly all of it pages the system's allocator keeps, and up to 2.7% processor time with 256 connections. Left: smaller buffers in the HTTP client, fewer threads at the start.
  - Experiment 49 (experiments/49-own-allocator.md, 2026-12-24): no. An allocator of our own, with lists of free blocks for each thread, makes the median of eight programs 1.16 times faster on macOS where 1.25 was asked, and programs that make text 1.14 to 1.59 times. It is 1,039 lines with 47 `unsafe` blocks for one system, so it stays out. `mimalloc` was as good in the first comparison and works on Linux too, but it is a crate written in C and took twice the memory on the server. That is the open question.
  - Experiment 66 (experiments/66-mimalloc.md, 2026-12-25): no. With `mimalloc` for all blocks the median of eight programs is up to 1.28 times faster on macOS, but a server takes 17 MB at rest where it takes 7.5. Free memory given back at once cures the time after a burst and not the rest, and giving it only small blocks does the opposite. None of eight builds holds all four thresholds, so no crate comes in. Not measured: Linux.
- [ ] Flat typed structs: a struct instance is plain memory with field offsets known at compile time, one load per field, no shape check; lists of structs can be laid out column-wise
  - Experiment 7 (experiments/7-flat-typed-structs.md, 2026-12-10) added the `struct_list` benchmark, two thousand particles in a list moved for N steps, and got a field instruction that trusts its cached offset when the shape pointer matches and reads a local's field where it lies (interpreted `struct_access` 254 → 171 ms), and loops over a list of structs, whose fields the boundary copies into a flat table, one load or store per field at an offset known when the loop compiles, and writes back after (`struct_list` 147 → 6.7 ms interleaved, and 6.9 ms against Node's 24 ms in the full-suite run after). Not done: outside a kernel an instance is still a vector of values behind a shape check, since the checker does not prove a receiver's struct (an opcode without the check measured at most 3%, not built); a list of structs as a function parameter, grown or shrunk in a kernel, or used other than by its items' fields; column-wise layout (measured, no gain on a loop that reads every field).
  - Experiment 37 (experiments/37-record-in-one-block.md, 2026-12-23): no. With the fields in the same block as the header, three programs that keep records and structs would take 18% less memory as the median, where 25% was asked for, and `tree` would run 1.09× faster, where 1.15× was. A record never grows, so the layout itself would be simple, but it needs a counted pointer written with `unsafe`. Worth more, and to be tried apart: building a struct instance with one vector instead of two (1.24× on `points`), and smaller tables in the collector, which seem to hold about four times what one block would save.
- [x] 8-byte values: NaN-boxing or a tagged word instead of the 16-byte `Rc`/`RefCell` enum, with `UnsafeCell` where the compiler proves there is no aliasing
  - Experiment 28 (experiments/28-eight-byte-values.md, 2026-12-23) measured the ceiling before building it: no. A value padded to 32 bytes is 2% slower on eight programs that stay on the bytecode, where 20% was asked for; a model of the interpreter runs 1.19× faster NaN-boxed, just under the 1.20× asked for, and a 16-byte word with the same code gets nearly all of that; memory would fall by 16% against 25%; dropping the borrow flag gives 1%. Not done: an 8-byte `Value` in Khipu itself
  - Experiment 40 (experiments/40-workers-share-what-never-changes.md, 2026-12-24): no, workers share nothing yet. Sharing could save 78 and 86% of what a server's table costs, but an atomic count is up to 9% slower elsewhere, and a safe kind of value that never changes is a second form in about 20 files. Built instead: a copy keeps shared the text, bytes and field names that were shared, and `Http.serve` packs once for all workers. A server with 10,000 products takes 20% less memory above idle and one with 10,000 records 67% less, and their first answers come in half the time or less. Still open: an option for the number of workers
- [ ] Ownership instead of refcounting: escape analysis in the kernel lowering puts values that never leave a function on the stack or a per-call arena; only escaping values pay for `Rc` and the cycle collector
- [x] LLVM backend for `khipu build --release`: inlining, loop-invariant motion and SIMD that Cranelift does not do; Cranelift stays for the JIT and the web
  - Experiment 21 (experiments/21-llvm-ceiling.md, 2026-12-23): no. The same kernels through clang with every check kept gain a median 1.29× at -O2 and 1.27× at -O3, under the threshold of 1.3×, and SIMD gives nothing. Three changes to the Cranelift lowering bring the gap to 1.12×. Next would be inlining small functions: `closures` (6.4×) and `calls` (2.0×) are where clang still leads most.
- [ ] Interpreter polish last: register VM, unchecked indexing, direct tag dispatch (capped at about 1.5× and only worth it once the items above make the interpreter the cold path)
  - Experiment 58 (experiments/58-text-built-once.md, 2026-12-24): Html.escape goes over the text once and a chain of + that is certain to be text is built once, which makes page 2.8 times faster; slugs and handler gain 1.07 to 1.14 times, so a second program at 1.1 times is not shown. x = x + a + b appends in place: 320,000 turns take 10 ms where they took 4.5 s. Still copied every turn: a variable captured by an inner function, and a chain in which an operand assigns to the variable.
  - Experiment 56 (experiments/56-text-by-index.md, 2026-12-24): yes. `len(text)`, `text[i]` and `text.slice(a, b)` no longer start over on every turn: each thread remembers how many characters the last four texts have and where every 64th begins, held by a weak reference so that it cannot outlive the text. A loop over 80,000 letters is 34 times faster, 25 with accents, and linear up to 1,000,000; a scanner over 200 KB is 30 times faster and can now keep `costs len(text)`. More than four long texts read in turn are as slow as before.

### Experimental phase 2: Hypotheses

Could work, could fail. Each starts with a two-to-three-day experiment; the thesis is only claimed if the numbers hold.

- [x] Memory is a compile-time problem: infer regions (frame, loop, task) for every allocation and free them with a pointer reset, so the hot path has no refcounts and no collector; escaping values are promoted at the `pack` boundary. Experiment: count `Rc` traffic and allocations per benchmark tagged by whether the value escaped its frame; the thesis stands if over 80% never escape. Known failure: a long loop allocating into a region that frees only at exit
  - Experiment 10 (experiments/10-regions.md, 2026-12-23) counted every value against its frame, its loop turn and its task: 37% stay in their frame on the HTTP server and 51% on the benchmarks with native code off, under the 80% the thesis needed, so no regions were built. Every value of a request died with it, so a region per request or per caller's loop turn would be a new hypothesis. Not done: inferring lifetimes in the compiler, and a server that keeps values between requests.
- [x] The test suite is the warm-up: record every observed type, shape, arity and loop kind while `khipu test` runs, then compile the whole program ahead of time specialized to that profile, with guards and bytecode fallback, so there is no JIT and no warm-up. Experiment: dump the profile from the examples' tests, run the examples, count the sites that see a type the profile never saw; under 5% misses is a thesis. Known failure: tests that exercise other types than production, so every guard misses
  - Experiment 9 (experiments/9-tests-as-warm-up.md, 2026-12-23): no. 100% of the examples' executions are at sites the tests never reached or with types they never saw, and 11.6% in the standard library, the only code with a test per function; the threshold was 5%. Parameters with a concrete declared type never missed, and the checker knows those without a profile.
- [x] The loop decides the layout: when the kernel IR sees a loop touching two fields of a struct list with no cross-iteration dependency, choose struct-of-arrays for that list and split the iterations across workers, without the programmer writing SIMD or tasks. Experiment: hand-convert `record_access` and `struct_access` to struct-of-arrays and a four-worker split in Khipu itself; under 3× means the analysis is not worth building. Known failures: lists that escape to row-wise code and transpose on every crossing, short loops that lose to commit cost, print order
  - Experiment 11 (experiments/11-loop-decides-layout.md, 2026-12-23): no. The three loops converted by hand to columns and four workers give `struct_list` 1.53×, under the 3× threshold, so the analysis is not built. The layout alone gains nothing on `record_access` and `struct_access` and halves the speed of `struct_list`, all of it bounds checks; the workers alone give 3.3 to 3.6×. Not done: SIMD, which is what columns would need.
  - Experiment 22 (experiments/22-bounds-once.md, 2026-12-23) checks the lists of an innermost loop once, before the first turn, and then runs a copy of the loop without those checks, or the old loop if the check fails: `scale_add` 2.46×, `columns` 2.46×, `rows` 2.21×, `largest` 1.46×, `dot` 1.10×, `matrix` 1.08×. It covers `for` over a range, `xs[i + c]` (4.40×) and `while` loops that count up (1.36×). A loop that reads a struct held in a variable compiles too (91 → 10.5 ms). Not done: indexes from an outer loop, the column of a list of lists, loops that count down, and WebAssembly, whose kernels have no lists.
- [ ] Adaptive thresholds instead of magic constants: the 64 calls before a function compiles, the size of a task chunk and when an idle worker is woken are today fixed numbers chosen by hand. Replace them with a feedback controller that measures energy × delay (joules times seconds, from `powermetrics` on macOS and RAPL on Linux) and moves each knob toward the minimum while the program runs. Experiment: sweep each constant by hand across `parallel`, `sieve` and the HTTP examples and record energy × delay; if the best value differs by more than 2× between workloads, a controller has something to find, and the thesis needs it to beat every fixed value on the mixed run. Known failures: a controller that oscillates, one that tunes itself to the benchmark and not the user's program, and measurement noise bigger than the gains
  - Experiment 23 (experiments/23-adaptive-thresholds.md, 2026-12-23) swept four numbers by energy × time. The calls before compiling and the number of tasks have no value that suits every workload, the worker threads and the collector's minimum do not pass the rule. No controller was built: one task for every 800,000 turns fits all three sizes of work, and the only program that wants another compile threshold wants cheaper calls into native code. The compile threshold went from 64 to 1,024 calls, which costs nothing measured and takes a program with 300 functions from 40 to 15 ms. Not done: the controller, the mixed run, and the HTTP server.
  - Experiment 26 made the call into native code cheaper: the loss per call to a tiny function fell from about 25 ns to 4–6 ns, and up to 200 functions called in turn are now faster compiled than not. Left: 300 of them, and functions that take a list or a struct or write a global. Next would be several small functions in one page.
- [x] The profiler steers the search: a loop that runs the suite under a sampling profiler, takes the hottest function in the runtime, tries a rewrite of it, and keeps the rewrite only if the suite still passes and the benchmark gains more than its run-to-run spread, then goes again until a budget of attempts or a target is reached. The proposer sees the profile, the function and the rules of the repository; the judge, `scripts/bench.py`, the benchmark programs and the tests, is out of its reach, so a change to the measurement is not a result. Why Khipu: the suite, its spreads and the correctness gate exist, so the loop is only the loop. Experiment: one night on the six benchmarks where Khipu trails Node, logging every attempt with its number, kept or reverted; a thesis if the kept changes add up to 1.3× on any of the six without a loss elsewhere, and a result worth keeping either way if the log names a hot spot nobody had looked at. Known failures: a benchmark too noisy to judge small gains, a proposer that finds the same three rewrites every night, and gains that vanish once the typed native tier changes what is hot
  - Experiment 27 (experiments/27-what-a-request-costs.md, 2026-12-23): yes, on the HTTP server, since Khipu no longer trails Node on any benchmark of the suite. Six of eight attempts were kept and take the CPU time of a request from 30.0 to 21.5 µs on `/hello` (1.40×) and from 32.3 to 22.2 µs on `/json` (1.46×), with no loss elsewhere; requests per second rise by 1.12× on `/json` and within the spread on `/hello`. The largest gain on `/hello` was a job queue that woke two workers for each job. Each attempt was chosen and judged by hand; the loop that runs by itself for a night is not built. Next: keep twenty workers but let fewer of them be awake, worth up to about 1.2× more.

### Experimental phase 3: Only a mad engineer would try

Each is less insane in Khipu than anywhere else, and each has been tried in research and never shipped.

- [x] The compiler that searches for its own output: a stochastic superoptimizer (STOKE-style) as the backend for hot kernel blocks, verified against the interpreter on thousands of inputs and proven with an SMT solver, with results cached by block hash so the compiler gets faster the longer you own it. Experiment: random search of 10 million candidates per block over the five numeric benchmark kernels; a thesis only if any block beats the Cranelift output. Known failures: floating-point edge cases that agree on a million inputs and disagree on one, compile times in minutes before the cache warms
  - Experiment 20 (experiments/20-superoptimizer.md, 2026-12-23): the threshold is met, four blocks of five beat Cranelift and `matrix` by 1.38×, but every find is a rule the lowering lacked, so the search is a way to find rules and not a backend. z3 proves the comparisons and conversions and gives no answer on products written in two ways.
- [x] The program runs before it is written: execute everything up to the first I/O call at compile time and ship only the residue, every constant folded and every struct already built; then the Futamura projections, a Khipu interpreter written in Khipu fed to the same evaluator yields a compiler for free. Experiment: stop the interpreter at the first `Http`, `input` or file call, snapshot the globals, emit a program that starts from the snapshot, and measure how much of the HTTP server examples' start-up collapses; stage two is worth a month only if start-up drops to microseconds and the residue is smaller than the source. Known failures: deciding what to unfold is the whole field of partial evaluation; input-dependent loop bounds
  - Experiment 16 (experiments/16-snapshot-start.md, 2026-12-23) measured stage one: no. Start-up inside the process falls from 1,695 to 159 µs, against a limit of 100, and the snapshot is 4.5 to 16 times larger than the source of the server examples. 90% of start-up is parsing, checking and compiling the standard library, so preparing the library alone is the better next step.
  - Experiment 25 (experiments/25-library-compiled-once.md, 2026-12-23) followed from experiment 16: yes. A start parses only the library functions the program names, threads share them, and a test checks the library's bodies instead of every start. Start-up inside the process falls from 1,907 to 136 µs for an empty program and from 1,951 to 543 for the HTTP server, and the first task of a worker costs 92 µs more than the next one instead of 1,656. A program that uses most of the library gains 1.7×. Next: what the process loads before `main`, which is most of the 2 ms that are left.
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

### Experimental phase 6: Heresy

Each item breaks a rule that runtimes take for granted: a collector frees only what is dead, a core runs one program at a time, a crash is the end, the source is the program. Some of the parts have been built in research, and the closest work is named; none of them ships in a language that we know of.

- [x] The garbage collector frees what is still needed: the heap is a cache. When memory runs short, drop a live value that can be computed again, keep the call that made it, and compute it when someone touches it. Closest prior work: Spark recomputes lost partitions from their lineage, and training of neural networks drops activations and computes them again; no collector of a general language does it that we found. Experiment: run each benchmark and the example backend, take the heap at its largest, and count the bytes that a pure call with inputs still alive could make again, and what that call cost; then run the suite with a tenth of its memory. The thesis needs every program to finish with the right answer at under 3× the time. Known failures: a value whose inputs were changed since, a chain where one touch computes thousands of dropped values, and programs whose memory is input from outside, which nothing can compute again
  - Experiment 33 (experiments/33-collector-frees-the-living.md, 2026-12-23): no. A tenth of the memory needs nine tenths of the heap to be computable again, and after paying for the records that holds for one real program of eight, `matrix`; `sieve`, `lists` and `struct_list` are at 0%, the servers between 0.4 and 16%. A list filled by a loop has no call that made it, a record is about as large as a small value, and even a program written to suit the idea stops at 86%. Chains are rare: depth 2 reaches nearly everything. What the count found instead is that each server worker holds its own copy of data that never changes, 94% of the values in one server, and that up to 43% of a heap is unused room in list buffers.
  - Experiment 41 (experiments/41-string-in-one-block.md, 2026-12-23), on two things experiment 33 counted: no. A string in one block instead of two takes 9% less memory as the median of six programs, where 15% was asked for, and makes none of nine programs 1.1× faster; appends stay linear. Lists were not built: the unused end of a large buffer was never touched and takes no memory, and the rest is 8.7% of the heap. A template that asks for 8 bytes a part instead of 24 saves 11%, but makes a program that keeps longer parts 1.29× slower.
  - Experiment 43 (experiments/43-builtins-read-in-place.md, 2026-12-23): yes. Experiment 41 saw that built-ins copy each argument before they read it. An audit found it in 73 of 84 calls, and without the copies they are 1.55× faster on small arguments and 1.40× on large ones as the median, where 1.2× was asked for. `page` runs 1.37× faster, `slugs` 1.33× and `table` 1.16×; `words` gains nothing, since `split` spends its time making the parts. `starts_with`, `list.slice` and `list.contains` no longer copy everything to look at a little, and `text[i]` walks to its character instead of listing all of them, 25× faster at the end of 64 KB. 24,000 generated calls give the same results, messages and charges. Left: `text[i]` and `len(text)` still grow with the text, which a test for ASCII does not change, and `==` on two records takes the square of their fields
  - Experiment 42 (experiments/42-json-without-a-tree.md, 2026-12-24): yes. Experiment 41 saw that JSON goes through a tree of its own in both directions. Without it, parsing is 1.55× and writing 1.74× faster as the median of five documents, where 1.5× was asked for, and they hold 93% and 99.97% fewer bytes above the result. A list of records is read 2.4× and written 3.6× faster, since records with the same names share them, and the `json` program runs 2.75× faster. Long strings gain no time, and a body of 200 bytes is read 1.24× faster. 16,000 generated documents and 12,000 values give the same results, messages and charges.
- [x] Two programs in one stream of instructions: weave the native code of two unrelated tasks into one function, so that one uses the units of the core that the other leaves idle. Experiment 22 measured `dot` at about 2.9 instructions a cycle, waiting for one addition at a time, on a core that can do several more. Closest prior work: Software Thread Integration (Dean and So, North Carolina State University) for embedded and VLIW processors, and hyperthreading, which does it in hardware and which Apple's cores do not have. Experiment: weave two copies of `dot`, then `dot` with `scale_add`, by hand in the kernel IR; the thesis needs 1.6× the work of one core in the same time. Known failures: running out of registers, loops of different lengths, a slow task holding back a fast one, and a processor that already looks far enough ahead to leave nothing idle
  - Experiment 29 (experiments/29-two-programs-one-stream.md, 2026-12-23): no. Two copies of `dot` gain 1.79×, but `dot` with `scale_add` 1.27×, since a weave can gain no more than (A + B) / max(A, B). Two loops must wait on chains of about the same length and run for about as long, which two unrelated tasks have no reason to do. Copies of one function spawned many times do, and `parallel`'s loop woven with itself gains 1.95×; that would be a thesis of its own.
  - Experiment 31 (experiments/31-weave-copies.md, 2026-12-23): yes, for copies of one function when more tasks wait than there are workers. A worker runs the same loop of two or four tasks in one kernel, and 40 tasks of `parallel`'s loop end 1.95× sooner, 80 tasks 2.51×. `parallel` in the suite has 8 tasks for 10 workers and stays at 1.01×. Only a plain `while` over numbers and bools is woven; `for` would be the next step
- [x] The server dreams: at night, with little traffic, a server replays the requests it recorded during the day against changed versions of itself, keeps a change only if every answer is the same and the work is less, and wakes up as the best one. Closest prior work: genetic improvement of software, Fixing Bugs in Your Sleep (Haraldsson and others, 2017), and patches tested on a copy of production traffic (Durieux and others, 2016), both for repair and not for speed. Experiment: record a day of the example backend with `khipu --record`, one night of changes, then the next day's traffic. The thesis needs 1.2× less processor time for each request and not one different answer. Known failures: a change that is right for yesterday and wrong for tomorrow, a night spent on changes smaller than the noise, and recordings that hold private data
  - Experiment 52 (experiments/52-server-dreams.md, 2026-12-24): no. With only its calls to the outside left and constant answers, the example backend takes 1.14× less processor time for a request, where 1.2× was asked, and 1.04× at most on a day with passwords, so no search was written and wrong changes were not counted. Bytecode is 9 to 12% of a request. A recording holds neither the answers nor the queries, so a replay does not notice a changed server that answers something else. Worth doing instead: the request log, 12 to 18% of a request, with lines written together and made without JSON values in between; then JSON written straight from the values, 4 to 8%
  - Experiment 53 (experiments/53-cheap-request-log.md, 2026-12-24): the line of `Log.requests` costs 16.7% of a request with one connection and 17.6% with 16. Making it without JSON values saves 0.7 µs of 26, since 3.3 of its 4.4 µs are the system call, and writing the lines of waiting threads together saves no more. Holding lines for 1 ms brings it to 4.3 and 2.6%, but a killed server then loses about the last millisecond or two of request lines, so that is a decision and nothing is merged.
  - Experiment 53 (experiments/53-cheap-request-log.md, 2026-12-24): a request's log line cost 18% of its processor time, nearly all of it one system call. No way of writing each line at once came under 14%. A busy server now holds these lines for about a millisecond: 4.2% with one connection and 4.9% with 16, against a threshold of 5%. SIGTERM, SIGINT and Process.exit lose none, kill -9 up to a few dozen on a busy server, and the program's own Log lines are never held.
- [x] Write it forwards, run it backwards: from the function that writes a format, the compiler makes the one that reads it. Closest prior work: PINS inverted 14 programs with templates found half by hand (Srivastava and others, 2011), Hu and D'Antoni invert list functions by symbolic transducers (2017), and Prolog and miniKanren run relations both ways. Experiment: eight writers in Khipu, for JSON, base64, hex, URLs, query strings, cookies, dates and HTTP headers, whose readers must pass the tests the hand-written ones have today; the thesis needs three of eight. Known failures: writers that throw information away, a reader that is right and takes exponential time, and input that no writer would produce, which a reader has to refuse
  - Experiment 38 (experiments/38-forwards-backwards.md, 2026-12-23): the threshold is met and nothing is built. Hex, query strings, cookies, headers and base64 give a reader that is an inverse on 10,000 values and 10,000 changed texts, five of eight where three were asked. JSON reads everything back but needs a rule no other writer vouches for, dates fail on seconds above 2^52 and on -0, and a URL's host may hold a `/`, so two values share a text. No derived reader gave a wrong value. Of six held-out writers none is inverted: two readers refuse valid text, four writers give no reader. Today's tests pass word for word only for base64 and dates, since real readers accept more than one writer makes. Worth doing instead: a check in `khipu test` that a pair of functions is a round trip, with changed texts, and perhaps a warning when free text can hold what ends it
  - Experiment 45 (experiments/45-round-trip.md, 2026-12-24): the check that a pair of functions is a round trip needs no new syntax. One function says `read(write(x)) == x`, another changes the written text and says that it is refused or settles, and `khipu test` finds 532 of 633 faults in fourteen pairs, 238 of 284 in the six held out, with no false alarm in 100 seeds and at most 0.31 s a pair. Before, it found 47%: it made up no bytes, skipped JSON over a variable named `number`, and took constants only from the function itself. Built: better values and 1,000 calls instead of 100, and a section in the book. Found on the way: numbers with 16 or 17 digits did not come back from JSON, and the book's first contract was wrong by rounding. Not found: what both sides get wrong alike, a reader that takes too much, and loops that never end, which `khipu test` could report
  - Experiment 45, follow-up (experiments/45-round-trip.md, 2026-12-24): `khipu test` no longer says that a function held when it gave up on calls that ran too long. A call with small arguments that has not ended after 100 times the work of any call that did is a failure, K506, with the loop it is in; other functions it gives up on are listed as not tested. 11 of 13 faults that never end are reported, no honest function is, 23 slow ones among them, and `khipu test` takes 1.09 times as long. A first rule without the limit on arguments took a large prime for an endless loop.
- [x] The crash writes the fix: when a program fails, rewind its recording, try thousands of small edits of the source against it, and print the edit with which the run, the contracts and the tests all pass. It is shown and never applied. Closest prior work: GenProg, and Itzal, which searches for patches of uncaught exceptions in production (Durieux and others). Experiment: the 63 breakages written for Experiment 18; the thesis needs the first suggestion to be the right one for 20 of them, in under ten seconds each. Known failures: an edit that hides the error instead of mending it, tests too weak to tell, and faults that are far from where the program stopped
  - Experiment 30 (experiments/30-crash-writes-the-fix.md, 2026-12-23): the threshold is met. The right edit comes first for 38 of the 63 breakages where 20 were asked for, at most 4.5 seconds each, and for 14 of 24 held-out ones. It depends on the tests: 15 of the 63 fail nothing, and with only the prelude's `example` lines it is 16. Open before it becomes `khipu test --fix`: a ranking that never prefers an edit that does nothing, showing how many other edits pass and the call that tells them apart, programs where the failing function is not the broken one, and replaying a recording for each edit.
- [x] The second request is a difference from the first: keep the run of one request and, for the next, run only the instructions whose inputs changed. Closest prior work: Orochi runs groups of recorded requests together and each equal instruction once, to audit a server afterwards (Tan and others, 2017), and self-adjusting computation; not for answering requests as they come. Experiment: trace the examples' servers over recorded requests and count the instructions with equal inputs between one request and the next, before anything is built; the thesis needs 90% of them equal, and then half the processor time for each request. Known failures: keeping the old run costs more than running again, shared state that changes between requests, and one request that sees another's data, which must never happen
  - Experiment 32 (experiments/32-request-as-difference.md, 2026-12-23): no. Against the last request of the same route 93 to 99.9% of the instructions have equal inputs in seven mixes of ten, 73 and 78% where shared state or a path parameter changes, and 40% where a parameter decides what a page shows. But bytecode is 8 to 20% of the processor time of an ordinary request, so skipping the whole handler for free gives 1.1× on `/hello` and 1.2 to 1.3× on `/json`, where 2× was asked. Only a heavy page asked for again unchanged passes both, and comparing each instruction, at 3.1 ns against 7.1 to run it, leaves 1.7× of its 2.9×. Nothing built. Worth trying instead: `Response.file` keeping small files and asking only whether they changed, an estimated 67 → 27 µs on `/file` with 32 connections.
  - Experiment 34 (experiments/34-served-file-read-once.md, 2026-12-23): what experiment 32 found worth having instead is built. `Response.file` keeps files of at most 64 KB, up to 768 KB a thread, and asks the system at every request whether the file is the same: 69.7 → 24.3 µs with 32 connections, 2.87× where 1.8× was asked, and 3.04× with 128. A file is kept only if it was read three seconds after its last change, and for a second at most, so a change the system does not report is wrong no longer than that. Open: with `--allow file=...` the gain is 1.52×, since following the path on every request costs 78 of the 102 µs
  - Experiment 46 (experiments/46-cheap-allow.md, 2026-12-24), from experiment 34: no, twice. A list for `--allow file=...` makes a small file 1.7 to 3.9× dearer, since every folder of the path is followed and a relative path asks for the program's own folder each time. Two builds that let the system refuse links instead each gave a file that `main` refuses: one when the folder a server runs in was replaced, one when a folder renamed only in case was exchanged with another. Nothing outside the given folder was reached in either case, but the check stays as it is. A program that names its files by their whole path pays the least.
- [x] The Neural Engine runs the program: turn a function with branches and loops into operations on tensors and run it for thousands of tasks at once on the part of an Apple chip that is idle in most programs. Closest prior work: Tracr compiles small programs into transformers, and the engine has been used directly for numerical work; neither runs a general language. Experiment: the same 100,000 tasks as Experiment 15, against the thread pool and the GPU, counting joules; the thesis needs every answer right and a third of the thread pool's energy. Known failures: the engine calculates in 16-bit floats, so whole numbers above 2048 have to be split into parts, loops of unknown length do not fit a fixed graph, and starting the engine may cost more than the work
  - Experiment 54 (experiments/54-neural-engine.md, 2026-12-24): yes by the threshold, and nothing is built. The loop of `crunch` for 100,000 tasks gives every answer right on the Neural Engine for 464 mJ of the whole machine against 6,416 on the thread pool, about 14 times less where 3 were asked. Without the start of a program the GPU needs 25 mJ, one core with 32 tasks side by side 117, and the engine 224. One of the 55 loops in `benchmarks/` and `examples/` fits. The pool is what is expensive: of 18 µs of processor time a task 7 are the loop, and four workers finish `small.kp` in 0.17 s where ten need 0.28. Next: experiment 57, wake fewer workers and let one take up to 32 waiting tasks at once (ceiling 3.8 times).
  - Experiment 57 (experiments/57-fewer-workers.md, 2026-12-24): no by its thresholds. While tasks are short, one sleeping worker looks at the queue every 100 µs instead of a wake-up for every `spawn`. 100,000 small tasks run 2.2 to 2.6 times faster for half the energy, where 2.5 times and a third were asked, a handler that starts four tasks answers 1.3 to 1.6 times as many requests, and one that starts a single task 5 to 13% fewer. It stays out of `main`. On the way it found that a task blocked in a built-in could hold back a new one for ever, which is fixed.
- [x] The unsafe twin: one core runs the program with every check removed, and the other cores run the same stretches with all checks, a little behind. Nothing leaves the program until its stretch is checked, and a failed check throws the fast run away. A serial program then gains from many cores. Closest prior work: Speck runs security checks behind a speculating process in this way (Nightingale and others, 2008). Experiment: time the bytecode programs of the suite with the checks compiled out, which is the ceiling, then copy the state with `fork` at intervals and check the stretches on four cores; the thesis needs 2× on one serial program. Known failures: checks that cost too little to be worth removing, copies of a large heap, and a run without checks that damages its own memory before anyone notices, so the twin has to live in a process of its own
  - Experiment 36 (experiments/36-unsafe-twin.md, 2026-12-23): no. Builds with every check removed are the ceiling, and no program reaches 2×: `list_index` 1.64× and `fib` 1.58× without start-up, median 1.01× over the suite, 1.15× over eight bytecode programs and 1.19× with native code off. So the checkers were not modelled and nothing was built. More useful: a function with `requires` or `ensures` never becomes native code, which costs a small one 21×; the depth counter costs `fib` 1.60× and could be proven away where nothing is recursive; and one store per turn costs `scale_add` 1.26× and could move out of the loop
  - Experiment 44 (experiments/44-contracts-in-native-code.md, 2026-12-24), from experiment 36: yes. A failed contract leaves native code as an index out of range does, and the bytecode words the error, so a function with contracts and the loops that call it are compiled. They take 0.98 to 1.05× the time of the same tests written as `if`, and small functions are 9 to 64× faster than before. 3,000 random programs give the same output, errors and exit codes. A loop that writes to a list and calls a function with a contract stays on the bytecode, 22× slower than it could be; stopping a kernel at the start of the turn that failed would cover it
- [x] A program that cannot be killed: its tasks live on several processes or machines, each task a few kilobytes that can move in the middle of a loop, and when one machine dies the others carry on with its tasks. Written as an ordinary program, with no steps to declare. Closest prior work: Temporal and its kind replay a log of steps the programmer marks, Unison sends functions between machines, and GraalVM can store a continuation. Experiment: three processes on one laptop run `parallel` and a pipeline over channels while `kill -9` hits one of them every second for a minute; the thesis needs the right answer at under 1.5× the time. Known failures: an effect on the outside world done twice, a split network where two machines own one task, and tasks too large to copy often
  - Experiment 39 (experiments/39-cannot-be-killed.md, 2026-12-23): no. Three processes with a `kill -9` every second gave the right answer every time, and `parallel` took 1.05× and a task in the middle of a native loop 1.04×, but the pipeline took 1.63× and 4.7 GB at its full length, over the 1.5× threshold, though 0.72× at a third of it. The cost is not the size of a task but the messages that wait in channels without a limit, held three times. Holding back a sender whose channel is long was not tried. Worth having alone: saving a program to a file and continuing it, right after 185 random kills
  - Experiment 47 (experiments/47-save-and-continue.md, 2026-12-24): no by its threshold. `khipu --keep state.khs main.kp` saves a program every 5 s and continues it after a kill, with 2,185 random kills and none wrong, at most 1.01 times the time, and no cost without the option. It takes 2,415 lines where about 1,000 were allowed, and no version under 1,000 continues ordinary programs rightly. It is built to the end and kept out of `main` for its size.
  - Experiment 48 (experiments/48-loops-give-way.md, 2026-12-24), from experiment 39: yes for tasks. A native loop leaves or pauses when another task waits for its worker, and a new task with another function gets in beside long ones. With a long calculation on every worker the worst of 4,026 small requests took 16.8 ms, where the median was 0.4 to 1.0 s; the suite and the loops inside tasks run as fast as before, and 2,400 random programs give the same output and replay. No for handlers: when all of them calculate, a request still waits for a free thread, on the bytecode too. What would help is more threads while some are busy, which needs its own experiment because of the database pool and recorded runs.
- [x] The source is a cache: throw away the body of a function and let the compiler write it again from its types, contracts and examples; if it can, the body was never the program. Closest prior work: Synquid writes functions from refinement types, and a long line of synthesis from examples; no language treats the bodies of its own library as something that can be deleted. Experiment: delete the body of every function in `src/prelude.kp`, one at a time, search for a minute with the rest of the library as building blocks, and judge the result by random comparison with the original, which the search never sees; the thesis needs 20% back. Known failures: contracts that say too little, so that the shortest function that satisfies them is not the one meant, and search that grows out of reach after a few calls
  - Experiment 35 (experiments/35-source-is-a-cache.md, 2026-12-24): no. With the clauses of today 9 of the 72 functions that random comparison can judge come back, where 15 were needed, and five of the nine take a function, so that their type says nearly everything. The search was out of reach for only four: for 59 it found a body that passes every clause and is wrong, such as `items.first()` for `max` and `items.reversed()` for `sorted`. With everything the reference and the tests say it is 16, with up to three examples chosen against the wrong bodies 31, and 37 is where this search ends. Worth doing instead: a second `example` for the 18 functions whose one line allows a mistake that a person could make.

### Experimental phase 7: Khipu builds Khipu

A language is tried hardest by its own compiler. Each step is of use even when the next one is never taken.

- [ ] The tools around the language in the language: the checks of the documentation, the grammar and the regular expressions, the benchmark runner and the site builder are Python today. Each is written again in Khipu, gives the same output as the Python one on the whole repository, and replaces it. What the language lacks on the way goes on a list
- [ ] A second front half: the lexer, the parser and the type checker in Khipu, from the reference alone and not from the Rust source. Closest prior work: Go and Rust moved their compilers into themselves, and Csmith found hundreds of bugs by comparing C compilers with each other (Yang and others, 2011). Experiment: both halves read every program of the repository and 100,000 generated ones, right and wrong. The thesis needs the same tree or the same error code each time, every difference explained as a mistake in one of the two or in the reference, and at most ten times the time of the Rust one
- [ ] Khipu compiled by Khipu: the front half in Khipu makes the bytecode and the Rust one becomes the check on it. Only when the step before met its thresholds, `khipu check` still answers in under 50 ms for 5,000 lines, and a build from nothing needs no earlier binary that cannot be made again. The memory, the native code and the tasks stay in Rust, since they need what Khipu forbids
