# The Khipu Language Reference

This reference says exactly how Khipu behaves: what each piece of syntax means, which programs are rejected and with what message, and what every expression evaluates to, including the edge cases. Every rule is taken from the implementation (the lexer, parser, type checker, compiler and virtual machine under `src/`) or from a test that pins it, so a reader can check how the language behaves without reading the Rust. It is not a tutorial, which is what [The Khipu Book](../book/README.md) is for, and it does not list the standard library method by method, which is what [The Standard Library Reference](stdlib/README.md) does.

Every `js` block is a complete program. A block followed by an `output` block prints exactly that; a block followed by an `error` block stops with exactly that message on stderr. `python3 scripts/check-docs.py` runs all of them against the release binary, so the reference stays true as the language changes.

1. [Lexical structure](01-lexical-structure.md): characters, tokens, literals, string interpolation, comments, keywords, names, lines
2. [Types](02-types.md): the values, the static types, annotations, inference, optional types, generics, what the checker accepts
3. [Expressions](03-expressions.md): operators and precedence, calls, fields, indexing, literals, `match`
4. [Statements](04-statements.md): `let`, assignment, `if`, `while`, `for`, `break`, `continue`, `return`, scope
5. [Functions and contracts](05-functions-and-contracts.md): declarations, closures, methods, `requires`, `ensures`, `costs`, `example`, `test`
6. [Structs and enums](06-structs-and-enums.md): declarations, literals, methods, variants, patterns
7. [Modules and packages](07-modules-and-packages.md): `import`, files, `khipu.json`, `khipu.lock`
8. [Tasks and channels](08-tasks-and-channels.md): `spawn`, `send`, `receive`, `select`, `close`, deadlock
9. [Errors](09-errors.md): how errors are reported, the calls that led to one, errors as JSON, which line they point at, and every way a program stops
10. [Error codes](10-error-codes.md): what each code means, with a wrong and a right program
11. [Grammar](11-grammar.md): every rule of the syntax on one page
