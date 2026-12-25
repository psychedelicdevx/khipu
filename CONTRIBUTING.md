# Contributing

Khipu is a laboratory as much as a language, so there are two kinds of contribution and both are welcome.

**Make the language better.** Bugs, error messages, standard library gaps, editor support, documentation. Open an issue first if the change is bigger than a fix, so nobody builds the same thing twice.

**Run an experiment.** The [Experimental section of the roadmap](ROADMAP.md#experimental) lists bets with the measurement that confirms or kills each one. Pick one, run its experiment, and report the numbers in an issue whether they are good or bad. A dead idea with a clear number is as valuable as a live one. To propose a new bet, write it the same way: the hypothesis, why Khipu is the place to try it, the experiment that decides it in days rather than months, the number that kills it, and the closest prior work you know of.

## Development

You need [Rust](https://rustup.rs). Build and run the tests:

```bash
cargo build --release
cargo test
```

The same checks run as a pre-commit hook locally and as GitHub Actions on every push and pull request. Turn the hook on once after cloning, so a commit fails before it reaches CI:

```bash
git config core.hooksPath .githooks
```

Each commit then syncs the roadmap progress and runs `cargo fmt --check`, `cargo clippy`, `cargo test`, `khipu fmt --check` on every `.kp` file and `khipu test`. If any of them fail, the commit is stopped.

`cargo audit` runs in CI only, because it needs the advisory database; run it locally before adding or changing a crate.

`cargo test` checks the WebAssembly backend by running the emitted module in `node`, when it is installed, and includes a short fuzz run: `tests/fuzz.rs` mutates the examples and benchmarks into thousands of broken programs and checks that lexing, parsing, formatting, checking and running them never crashes or hangs. For a longer run:

```bash
KHIPU_FUZZ=100000 cargo test --release --test fuzz -- --ignored
```

Every user-facing error message has a test that checks its wording and the line it points at. `unsafe` appears at 29 sites, each with one comment saying why it holds: seven blocks in `src/jit.rs` (growing a list through the handle the boundary holds borrowed, reaching and freeing the string buffer a loop kernel builds in, reading a literal the kernel leaked, turning a compiled function pointer into the callable we declared, and two test calls), three in `src/native.rs` (calling compiled code, the wasm import declaration and its use), nine system calls in `src/poll.rs` (`kqueue`, `epoll`, `close` and `poll`), three in `src/line.rs` (reading and setting the terminal's mode and asking for its size), and the seven `#[unsafe(no_mangle)]` exports in `src/wasm.rs`. The list handle and the global buffer are described in `experiments/2-typed-aot.md`: the boundary holds the list borrowed mutably for the call and checks the buffer against the types the code was compiled for, so both stay. The JIT and WebAssembly tests compare every compiled function with the interpreter, and the playground build exercises the exports.

## Time to commit

Measured on 2026-11-28 on an Apple M5 with 10 cores, macOS 27.2 arm64, rustc 1.100.0, Python 3.15.2; the per-test times came from `cargo +nightly test -- -Z unstable-options --report-time` (nightly 1.97). The pre-commit hook took 43.80, 43.75 and 43.98 seconds in three end-to-end runs, so a commit costs about 44 seconds once everything is built.

| Step | Wall time |
|---|---|
| roadmap sync | 0.04 s |
| `cargo fmt --check` | 0.16 s |
| `cargo clippy --all-targets -D warnings` | 0.55 s |
| `cargo test` | 10.35 s |
| `cargo build --release` | 31.54 s |
| `khipu fmt --check` on examples and benchmarks | 0.14 s |
| `khipu test examples/testing.kp` | 0.01 s |
| `scripts/check-docs.py` | 1.07 s |

`cargo test` alone takes about 10 seconds: the library binary 2.62 s for 202 tests, `tests/fuzz.rs` 1.44 s, `tests/native_memory.rs` 1.35 s, `tests/http_fuzz.rs` 1.31 s, `tests/wasm_kernels.rs` 0.13 s, and the binary and doc-test targets 0.00 s. The five slowest individual tests in the report-time run were `http::tests::a_slow_handler_does_not_delay_the_others` 2.112 s, `malformed_requests_never_crash_or_hang_the_server` 1.275 s, `http::tests::the_websocket_client_compresses_and_answers_pings_kept_alive` 1.216 s, `mutated_programs_never_crash` 1.004 s and `http::tests::keep_alive_reuses_a_connection_and_pipelining_is_answered_in_order` 0.966 s. The release build dominates the hook; the two tests that bind fixed ports can lose a race with another process, in which case rerun the commit rather than changing the test.

## Releases

Pushing a tag such as `v0.2.0`, equal to the version in `Cargo.toml`, starts `.github/workflows/release.yml`. It builds `khipu` with the web runtime for macOS and Linux, on ARM and x86-64, tries each one, and publishes them with their SHA-256 sums and `install.sh` as a GitHub release. The builds can only read the repository; a last job that runs no code from it attaches the files to a draft and then publishes it. `install.sh` picks the file for the computer it runs on, compares the sum and puts `khipu` in `~/.local/bin`, or in `KHIPU_INSTALL`; `sh install.sh v0.2.0` takes that version instead of the latest.

There is none for Windows, where Khipu does not compile yet. Found by reading the source, not by compiling it there, these are the places:

- `src/poll.rs` has an event loop for `kqueue` and one for `epoll`, and waits on single sockets with `poll`. Windows needs a third, on `WSAPoll` or completion ports, and another way to read the processor time of the process than `getrusage`.
- `src/http/server.rs`, `src/http/websocket.rs` and `src/http/tls.rs` name sockets by `RawFd`, which is `RawSocket` there.
- `khipu watch` stops a program with the `kill` command; without it the program is ended at once and a server does not finish its requests.
- `path:` packages are symbolic links and are refused outside Unix; `src/kept.rs` is left out there already, so served files are read anew each time.
- Many tests use Unix permissions, links, sockets or shells.

## Dependencies

Each crate in `Cargo.toml` and why a few lines of our own would not do:

| Crate | Used for |
|---|---|
| `serde_json` | JSON parsing and serialising for `Http` and `Json` |
| `rustls` | TLS for the HTTP server and client, with its default provider, `aws-lc-rs`, for the cryptography and the post-quantum key exchange |
| `ring` | Hashing, HMAC, signatures, encryption and random bytes for `Hash`, `Uuid`, `Jwt`, `Auth`, sessions, rate limits, request ids and WebSocket masks |
| `aws-lc-rs` | RSA encryption of the password when `Mysql` signs in without TLS, which `ring` cannot do; it comes with `rustls`, so naming it adds no crate |
| `signal-hook` | Graceful shutdown on SIGINT/SIGTERM |
| `cranelift-codegen` | Native code generation |
| `cranelift-frontend` | Cranelift IR builder |
| `cranelift-jit` | JIT memory management |
| `cranelift-module` | Cranelift module handling |
| `cranelift-native` | Host target detection for Cranelift |
| `ureq` | HTTP client (`Http.get`/`post`); stays because it handles HTTP/1.1, TLS, redirects and streaming that would be hundreds of lines to reimplement |
| `libc` | Raw system calls in the event loop and process handling |
| `flate2` | gzip/deflate for HTTP compression |
| `webpki-roots` | Trusted root certificates for the HTTP client |
| `rusqlite` | SQLite for `Sqlite`; a file format and query engine are not something to rewrite, and this is the maintained binding. The `bundled` feature compiles SQLite's own C source into the binary, so no machine that builds khipu needs a system library and every build runs the same SQLite version; default features are off and only the statement cache and declared column types are turned on |
| `argon2` | Argon2id for `Auth.hash`; the box asks for a memory-hard function, and `ring` has none: its PBKDF2 costs time but almost no memory, so an attacker with a GPU runs thousands of guesses side by side, where each Argon2id guess needs its own 19 MiB. It is the RustCrypto implementation, pure Rust, with the PHC string format from its `password-hash`; default features are off and only `alloc` and `password-hash` are on, which brings eleven small RustCrypto crates (`blake2`, `digest`, `base64ct`, `phc` and their helpers) none with a build script; `getrandom` is off, since the salt comes from `ring` like every other secret here |
| `ctutils` | The constant-time comparison behind `Auth.equal`; it comes with `argon2`, which compares hashes with it, so naming it adds no crate, and a comparison written here would rest on the optimiser not adding a branch, which `ctutils` does not; default features are off |

## Code

- The code explains itself. Comments are for `unsafe` blocks and for the rare place where the reason cannot be seen from the code.
- Add a test for every new user-facing error message, checking its wording and the line it points at.
- An error starts with a lowercase word and ends without a period.
- It names the value that was wrong and the line it happened on.
- A mismatch reads `expected X, got Y` when it is about the source, as the parser's are, and `'name' should be X, got Y` when it is about a value with a name, as the checker's are; a reason that is not a mismatch names what is missing in the same voice. A new message needs an error code: the test `every_message_in_the_source_has_a_code` fails for a text it can see until a pattern in `src/codes.rs` matches it, and a new code needs a section in `reference/10-error-codes.md`. A code never changes its meaning.
- Every snippet in the README, `docs/`, `book/`, `reference/` and `internals/` is run by `scripts/check-docs.py`, so an example that stops working fails the commit. Write examples as complete programs. It also checks that `reference/stdlib/` has the signature of every library function, so a new or changed one needs its page changed in the same commit.
- `reference/11-grammar.md` has the whole syntax, and `scripts/check-grammar.py` compares its rules with the parser on every program in the repository and on 200 damaged copies. Changing the syntax means changing that page too; `python3 scripts/check-grammar.py 30000 7` looks harder.
- Benchmarks are rerun with `python3 scripts/bench.py`, which rewrites the tables in the README and docs/benchmarks.md. Do not edit those tables by hand.

## Project layout

| Path | What's there |
|---|---|
| `src/lexer.rs` | Turns source text into tokens |
| `src/error.rs` | Errors that show the line and point at the problem, the calls that led to a run-time error, the stage that found it, and the same error as one line of JSON for `--json` |
| `src/cost.rs`, `src/property/costs.rs` | What a `costs` clause can say and when work outgrows it; running a function at growing sizes for `khipu test` |
| `src/suite.rs` | `khipu test`: its words, a process for each file and their output in order, running one file's tests, and recording the ones that failed |
| `src/snapshot.rs`, `src/differ.rs` | `assert_snapshot` and its files; where two values part, for it and `assert_eq` |
| `src/property.rs` | The random calls of `khipu test`: which functions are safe to call, making up arguments of a type, and shrinking a failure to the smallest call that still fails |
| `src/names.rs` | What every name in a project means: the scopes of a file, its imports, and who owns a field, from the positions the parser and checker note down |
| `src/edit.rs` | `khipu rename`, `move` and `extract`, their diffs, and the check that no name changed its meaning |
| `src/mcp.rs` | `khipu mcp`: the tools, their arguments, and the process each call runs in |
| `src/allow.rs` | What `--allow` gives a program; every place that opens a file, a connection or a port asks it first |
| `src/record.rs` | `khipu --record` and `khipu replay`: which built-ins are recorded, the file, and the order a replay keeps |
| `src/codes.rs` | The code of every error message, the edits suggested in JSON, and `khipu explain`, which prints from `reference/10-error-codes.md` |
| `src/api.rs` | `khipu api`: the outline of the standard library or a file, signatures with their contracts and examples and without bodies |
| `src/format.rs` | `khipu fmt`: one canonical layout, comments kept |
| `src/lsp.rs` | `khipu lsp`: the language server behind editor support |
| `src/parser.rs`, `src/parser/patterns.rs`, `src/parser/apart.rs` | Turns tokens into a syntax tree; patterns, and the `let`, `for` and `if let` that use them |
| `src/checker/patterns.rs`, `src/checker/cases.rs` | The types of patterns, and whether the arms of a `match` cover every value |
| `src/shape.rs` | Matches a value against a pattern that looks inside it |
| `src/checker.rs`, `src/checker/files.rs`, `src/checker/narrow.rs` | The static type checker, run before anything executes, the types it reads from imported files, and what a check for `none` rules out |
| `src/compiler.rs` | Turns the tree into bytecode, resolving every variable to a slot |
| `src/task.rs` | Tasks, channels and `select`: a scheduler with one worker per core |
| `src/files.rs`, `src/files/` | The natives behind `File` for folders, copies, moves, facts, searches, temporary files, pieces and following, and their tests |
| `src/changes.rs`, `src/changes/` | Watching files and folders: two pictures of a tree compared, taken again when `poll.rs` gives a notice or a moment has passed, and their tests |
| `src/process.rs`, `src/process/` | `Process`: facts about this process, and the tests of it and of `Path` |
| `src/ending.rs` | What happens when the program ends or gets a signal: removing temporary files |
| `src/feed.rs` | Channels that a thread of ours fills, and bytes cut into lines with a bound on how many wait |
| `src/time.rs`, `src/time/` | `Time`: the calendar computed by hand, the wall clock and the steady one, time zones from the system's files with the rule at their end (`zone.rs`), writing and reading times and durations (`text.rs`), and their tests |
| `src/timer.rs`, `src/timer/` | The one thread that fills the channels of `Time.sleep`, `Time.after` and `Time.every` when they are due, and its tests |
| `src/stdlib.rs`, `src/prelude.kp` | The standard library: fast built-ins in Rust, the rest in Khipu |
| `src/lists.rs`, `src/text.rs`, `src/number.rs`, `src/records.rs` | The Rust under the newer methods of lists, strings, numbers and records, and the seeded generator behind `Random`; `src/text/graphemes.txt` holds the ranges of Unicode 17 that keep a character in one piece, one letter for each class |
| `src/bigint.rs`, `src/decimal.rs` | `BigInt` and `Decimal`: limbs of nine decimal digits, so text goes in and out without a conversion, Karatsuba's multiplication and Knuth's division |
| `src/http.rs`, `src/http/` | HTTP native functions in the parent, `Json` (`json.rs`: a reader that makes values as it goes and a writer that walks them, with `serde_json` for strings, long numbers and the text of errors), request parsing (`request.rs`), the event loop (`server.rs`), the client (`client.rs`), WebSocket framing (`websocket.rs`), response writing (`response.rs`) and TLS (`tls.rs`); each concern keeps its own tests |
| `src/db.rs`, `src/db/` | The natives behind `Database` and `Redis` in the parent, with the backend each pool number belongs to, and the pools and transaction leases every backend shares (`pool.rs`), and `Migrate` (`migrate.rs`) |
| `src/postgres.rs`, `src/postgres/` | Protocol messages (`messages.rs`), the URL, TLS, SCRAM sign-in and queries (`connection.rs`), the type mapping (`types.rs`), and their tests |
| `src/mysql.rs`, `src/mysql/` | Packets (`messages.rs`), signing in, prepared statements and the state of a transaction (`connection.rs`), `$1` turned into `?` and the type mapping (`types.rs`) for `Mysql`, and their tests, which run against a real server when `KHIPU_MYSQL_URL` or `KHIPU_MARIADB_URL` is set |
| `src/sqlite.rs`, `src/sqlite/` | Opening a file or memory database, `$1` parameters bound by number, the type mapping and transactions for `Sqlite`, and their tests |
| `src/redis.rs`, `src/redis/` | The URL, RESP encoding and decoding, signing in and choosing a database, the reply mapping and the subscriber thread for `Redis`, and their tests |
| `src/log.rs`, `src/log/` | `Log`: one JSON object per line on stderr, the levels, the request id the server mints or takes from `x-request-id` and the thread-local that carries it into handlers and their tasks, and their tests |
| `src/metrics.rs`, `src/metrics/` | `Metrics`: counters and histograms kept in one shard per thread and merged when rendered, gauges in one shared map, the Prometheus text format, the server's per-route request metrics and the thread-local the router names its pattern in, and their tests |
| `src/cookie.rs`, `src/cookie/` | `Cookie`: reading the `cookie` header, writing a `set-cookie` line with its attributes and the HTTP date, refusing what RFC 6265 forbids, and their tests |
| `src/session.rs`, `src/session/` | `Session`: the process's keys, sealing a record with AES-256-GCM into the `session` cookie and opening it under any of the keys, and their tests |
| `src/auth.rs`, `src/auth/` | `Auth`: Argon2id password hashes in the PHC format and their check, random tokens, the constant-time comparison, the bearer check that reads the `authorization` header and gives `{}` on any failure, and their tests |
| `src/limit.rs`, `src/limit/` | `Limit`: the token bucket, the registry of buckets shared by every worker in sharded maps with a bound on how many it keeps, and their tests |
| `src/jwt.rs`, `src/jwt/` | `Jwt`: the key record that names the one algorithm, HS256 with `ring::hmac` and ES256 with `ring::signature`, P-256 keys read from PKCS#8, SPKI or the raw point without a parser, the claims checked on the way in and out, and their tests |
| `src/line.rs`, `src/line/` | The line editor: keys, history, search and drawing in a terminal. `Editor::read` gives one entry, and a `Helper` says what is still open, how to colour it and what completes it |
| `src/prompt.rs`, `src/prompt/` | The prompt in a terminal: the session, its commands, and the `Helper` for Khipu code |
| `src/interrupt.rs` | Ctrl-C at the prompt: the flag the VM, native code and waiting look at, set by a thread that waits for the signal |
| `src/digest.rs`, `src/digest/` | `Hash`: SHA-2, SHA-1 and HMAC with `ring`, whole, in pieces and over a file, and the ids of `Uuid`, and their tests |
| `src/encoding.rs`, `src/encoding/` | `Base64`, `Hex`, `Url` and the reading of an id, and their tests |
| `src/csv.rs`, `src/csv/` | `Csv`: reading rows from text or a file, writing them, and their tests |
| `src/pieces.rs` | Reading a file a piece at a time, cut where a row or a line ends, for `Csv` and `Json.each_line` |
| `src/package.rs` | The package manager: `khipu.json`, `khipu.lock` and git sources |
| `src/new.rs`, `src/new/` | `khipu new` and `khipu init`, and the programs a project starts with |
| `src/pack.rs` | What a program is made of, all it imports, as one block of bytes; and answering its imports and file reads from that block |
| `src/build.rs` | `khipu build`: putting that block behind a copy of Khipu, the header of a macOS executable and its signature |
| `src/watch.rs` | `khipu watch`: the files a program is made of, looked at ten times a second, and the process that is stopped and started again |
| `src/web.rs`, `build.rs` | `khipu web`: one self-contained HTML page per program |
| `src/vm.rs` | Runs the bytecode: one tight loop, calls without native recursion |
| `src/kernel.rs` | Finds functions that work only with numbers and bools, and lowers them to a small typed IR |
| `src/jit.rs`, `src/native.rs` | Compiles that IR to machine code with Cranelift, and switches hot functions over to it |
| `src/wasmgen.rs` | Compiles the same IR to WebAssembly instructions for `khipu web` pages |
| `src/value.rs` | Runtime values, operators and built-in functions; records are a shape plus values, and field reads cache the shape they saw last |
| `src/map.rs` | Maps and sets: a hash table that keeps the order keys were added in, and the built-in functions behind them |
| `src/gc.rs` | The cycle collector: reference counting frees most values, this frees the cycles |
| `src/interpreter/` | Ties it together in `mod.rs`; the tests live beside the parser, checker, VM, tasks, native tier, HTTP, standard library and interpreter itself, with shared helpers in `src/testing.rs` |
| `src/lib.rs` | The library the `khipu` command and the playground share |
| `src/wasm.rs` | Browser entry points: run, check and format |
| `src/cli.rs` | The table of commands with their options and words, from which help, usage lines, hints and completion scripts are made; a new command is an entry here and an arm in `src/main.rs` |
| `src/main.rs` | The `khipu` command: run a file, `fmt`, `test`, `lsp`, or the plain prompt when input is not a terminal |
| `benchmarks/` | The same programs in Khipu, Python, JavaScript, C and Rust |
| `book/` | The Khipu Book, a chapter-by-chapter tutorial whose examples `scripts/check-docs.py` runs |
| `reference/`, `reference/stdlib/` | The language reference and the standard library reference, checked the same way |
| `examples/` | Example Khipu programs |
| `editors/vscode/` | VS Code extension |
| `editors/tree-sitter-khipu/` | Tree-sitter grammar and highlight queries |
| `playground/` | The browser playground |
| `scripts/` | Repository tooling: the roadmap sync, the benchmark runner, the doc checker |
| `docs/` | The tour, tooling, the audit (`docs/audit.md`) and the benchmark report (`docs/benchmarks.md`), the last written by `scripts/bench.py` |
| `experiments/` | One write-up per experiment from the roadmap's Experimental section: context, what was built, the numbers, what was left |
| `.github/` | CI, templates, the code of conduct, the security policy and the privacy note |

## Pull requests

Small and focused beats large. Open an issue first for anything beyond a fix. The pull request template asks for a test, a check that the examples still run, and the experiment numbers when the change is an experimental item. Pull requests need CI green on Linux and macOS before they merge.

## Licence

By contributing you agree that your contribution is licensed under the [MIT Licence](LICENSE), like the rest of the project.
