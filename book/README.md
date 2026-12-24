# The Khipu Book

A tour of Khipu for someone who knows a little JavaScript. Each chapter teaches one part of the language with examples you can run, and ends with a few exercises and their solutions.

Every `js` code block in this book is a complete program. `python3 scripts/check-docs.py` runs all of them, so the examples shown here run as written.

1. [Getting started](01-getting-started.md): install, run a file, errors and `khipu check`, the prompt, `khipu fmt`
2. [Values and variables](02-values-and-variables.md): numbers, strings, bools, `none`, `let`, scope
3. [Control flow](03-control-flow.md): `if`, `while`, `for`, `range`, `break`, `continue`
4. [Functions](04-functions.md): declarations, closures, functions as values
5. [Lists and records](05-lists-and-records.md): literals, mutation, equality, methods
6. [Types](06-types.md): annotations, inference, optional types, generics
7. [Structs and enums](07-structs-and-enums.md): methods, variants, `match`
8. [Modules](08-modules.md): splitting a program across files
9. [Contracts](09-contracts.md): `requires`, `ensures`, `costs`, `example`, `test`
10. [Tasks and channels](10-tasks-and-channels.md): `spawn`, `send`, `receive`, `select`
11. [The standard library tour](11-standard-library.md): `Math`, `File`, `Process`, `input`, `Json`, `Http`, `Postgres`
12. [Packages](12-packages.md): `khipu init`, `khipu add`, `khipu.json`, `khipu.lock`
13. [The web](13-the-web.md): `khipu web` and the playground
14. [Performance](14-performance.md): what runs natively, and why
15. [A whole backend](15-a-whole-backend.md): the example service, route by route: users, sessions, tokens, limits, logs, metrics

When you have read a few chapters, read [the programs](../examples/programs/README.md): whole ones with their tests, among them a spreadsheet, a chess program, a ray tracer, a small Lisp and a chat.

If you want exact rules rather than a tour, [The Khipu Language Reference](../reference/README.md) states how everything behaves, [A tour of Khipu](../docs/tour.md) is the short reference and [The Standard Library Reference](../reference/stdlib/README.md) has every library function with an example. [Khipu Internals](../internals/README.md) describes how the implementation works.
