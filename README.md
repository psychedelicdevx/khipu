<p align="center">
  <img src="editors/vscode/icons/khipu.svg" width="120" alt="Khipu logo">
</p>

<h1 align="center">Khipu</h1>

<p align="center">
  <strong>The smart adapt to the world. The fool tries to change it.</strong>
</p>

<p align="center">
  <a href="https://github.com/psychedelicdevx/khipu/actions/workflows/ci.yml"><img src="https://github.com/psychedelicdevx/khipu/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/written%20in-Rust-B7410E?logo=rust&logoColor=white" alt="Written in Rust">
  <img src="https://img.shields.io/badge/status-early%20development-FB923C" alt="Status: early development">
  <img src="https://img.shields.io/badge/files-.kp-E8A23A" alt="File extension: .kp">
  <img src="https://img.shields.io/badge/license-MIT-3B82F6" alt="MIT licence">
</p>

---

Every tool you trust was a fool's idea first. The smart see the world as it is and fit themselves to it. The fool decides the world is wrong, tries to fix it, fails in front of everyone, and tries again. That is the only way anything new has ever been made, and it is what this repository is for.

Khipu is a programming language and a laboratory. The language is typed, runs on every core, compiles to native code and WebAssembly, and is written in Rust. The laboratory is the [Experimental section of the roadmap](ROADMAP.md#experimental): ideas that should not work, each written down with the experiment that will prove it or kill it. Shaw wrote that all progress depends on the unreasonable man. Here we try to be unreasonable on purpose, and to measure it.

In daily use, Khipu keeps the feel of JavaScript and drops the parts people complain about: no silent type coercion, no truthiness, no `null` *and* `undefined`. Static types catch mistakes before anything runs, and lightweight tasks with channels give safe parallelism across every CPU core.

The name comes from the **khipu**, the knotted cords the Inca used to record numbers and data: many strings working side by side, which is the idea behind Khipu's concurrency.

## Performance

On sustained runs Khipu beats Python on 18 of 18 benchmarks and Node on 18 of 18, and uses less memory than both on every one. Start-up, an empty program (median of 21 runs): Khipu 4.1 ms · Python 12 ms · Node 20 ms · C 1.9 ms · Rust 2.1 ms. The tables, spreads, memory use and the method are in [docs/benchmarks.md](docs/benchmarks.md).

## A taste

Types that are checked before anything runs, a contract on the function, and work spread over every core with nothing shared:

```js
let results = channel()

fn square(n: number) -> number
    ensures result >= 0
{
    return n * n
}

fn work(n: number) {
    send(results, square(n))
}

for n in range(1, 11) {
    spawn(work, n)
}

let total = 0
for _ in range(10) {
    total = total + receive(results)
}
print(total)
```

## Getting started

To try Khipu without installing anything, open the [playground](https://psychedelicdevx.github.io/khipu/playground/): it runs in your browser.

To install it you need [Rust](https://rustup.rs).

```bash
git clone https://github.com/psychedelicdevx/khipu.git
cd khipu
cargo install --path .
```

From the first release on there will be ready-made files for macOS and Linux, and `curl -fsSL https://github.com/psychedelicdevx/khipu/releases/latest/download/install.sh | sh` puts the right one in `~/.local/bin`.

Run a file:

```bash
khipu examples/primes.kp
```

Start a project of your own, a program or a web server, each with its first test:

```bash
khipu new shop
khipu new --server api
cd api && khipu test main.kp && khipu run
```

Check a file without running it, or see the standard library's signatures, contracts and examples:

```bash
khipu check examples/primes.kp
khipu api Json
khipu explain K201
```

`khipu --help` lists every command, and `khipu completions zsh` prints a script for [completion in your shell](docs/tooling.md#the-command-line).

Run it again whenever one of its files changes:

```bash
khipu watch test examples/testing.kp
```

Turn a program into one file that runs on a computer without Khipu:

```bash
khipu build examples/primes.kp -o primes
./primes
```

The other programs in `examples/` are one feature each, [`examples/programs/`](examples/programs/README.md) has whole ones with their tests, from a spreadsheet to a chat, and `examples/backend/main.kp` is a whole service, users to metrics, that [chapter 15 of the book](book/15-a-whole-backend.md) walks route by route.

New to the language? [The Khipu Book](book/README.md) teaches it chapter by chapter, with examples that run.

## Documentation

All of it is online at [psychedelicdevx.github.io/khipu](https://psychedelicdevx.github.io/khipu/).

- [The Khipu Book](book/README.md): the language, chapter by chapter, with examples that run
- [The Khipu Language Reference](reference/README.md): exactly how everything behaves, every rule from the implementation, every example run, with the whole [grammar](reference/11-grammar.md) on one page
- [The Standard Library Reference](reference/stdlib/README.md): every function, with an example and what it does on bad input
- [Khipu Internals](internals/README.md): how the implementation works, for reviewing a change to it: the scheduler, the front end, the VM, the garbage collector and native code
- [A tour of Khipu](docs/tour.md): the short reference: contracts, the standard library, tasks, packages, and where Khipu is strict
- [Tooling](docs/tooling.md): editor support, `khipu check`, `khipu api` and JSON output for other programs, native code, `khipu web` and the playground
- [docs/benchmarks.md](docs/benchmarks.md): every measurement and how it was taken
- [ROADMAP.md](ROADMAP.md): what is done, what is next, and the experiments
- [docs/audit.md](docs/audit.md): the Phase 8 audit and independent review

## Roadmap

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
| 14. Everyday language | `███████░░░` 6 / 9 |
| 15. A wider library | `███████░░░` 8 / 12 |
| 16. Tools | `█████░░░░░` 5 / 11 |
| 17. Khipu at scale | `░░░░░░░░░░` 0 / 7 |
| 18. Security tools | `░░░░░░░░░░` 0 / 7 |

**Next up:** A 24-hour soak test under load with memory flat at the end, written down in docs/audit.md (half done: 16 hours 39 minutes on 2026-11-28 on a machine that was not idle, 8.7 billion requests, memory lower at the end than at the start but peaking at 1.48 GB, which was issue #32 and is fixed, an hour now peaks at 35.7 MB; the full run on an idle machine is still owed)

The full list is in [ROADMAP.md](ROADMAP.md). The progress bars update themselves on every commit.

## Contributing, security, privacy

[CONTRIBUTING.md](CONTRIBUTING.md) explains how to work on the language and how to run or propose an experiment, and [CODE_OF_CONDUCT.md](.github/CODE_OF_CONDUCT.md) is short: argue with code, be kind to people. [SECURITY.md](.github/SECURITY.md) says how to report a vulnerability privately and what counts as one. [PRIVACY.md](.github/PRIVACY.md) is short: Khipu collects nothing.

## Licence

[MIT](LICENSE).
