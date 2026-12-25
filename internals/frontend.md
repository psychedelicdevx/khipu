# 2. From source to a checked program

This chapter describes how Khipu turns the text of a file into a syntax tree the checker has accepted: how the lexer cuts the text into tokens and remembers where they were, how the parser builds the tree and what it rewrites on the way, how the checker works out types and goes on after a mistake, and how an error becomes the message a user sees. It rests on `src/lexer.rs`, `src/parser.rs`, `src/checker.rs`, `src/error.rs` and `src/codes.rs`, with the order of the stages in `src/interpreter/mod.rs`, the loading of modules in `src/vm.rs` and the use of positions in `src/names.rs` and `src/edit.rs`. The rules a program sees are in the reference: [lexical structure](../reference/01-lexical-structure.md), [types](../reference/02-types.md), [expressions](../reference/03-expressions.md), [statements](../reference/04-statements.md), [functions and contracts](../reference/05-functions-and-contracts.md), [structs and enums](../reference/06-structs-and-enums.md), [modules](../reference/07-modules-and-packages.md), [errors](../reference/09-errors.md) and [error codes](../reference/10-error-codes.md). This chapter is about the machinery behind them, and ends with what to check when that machinery changes.

## The pieces

```text
 source text
     |  scan             src/lexer.rs     stops at the first error      Stage::Syntax
     v
 tokens with lines, and spans
     |  parse_program    src/parser.rs    stops at the first error      Stage::Syntax
     v
 Block: a Vec of (line, Stmt)             (+ an Index, for the editing commands)
     |  Checker::check   src/checker.rs   notes an error and goes on    Stage::Type
     v
 the same Block, accepted
     |  compile_script   src/compiler.rs                                Stage::Compile
     v
 bytecode
```

`Interpreter::execute` in `src/interpreter/mod.rs` runs the last two stages and then the program; `Interpreter::check_and_compile` runs them without the program, for `khipu check`. The caller has parsed the text already, with `Parser::parse`. The checker does not annotate the tree or make a new one: it answers yes or no, and the compiler reads the tree the parser made.

These structures carry the state.

- `Tokens` is a `Vec<(Token, usize)>`, each token with the line it starts on. Beside it, `scan` returns one `Span` per token, its start and end in the file, and `scan_all` the spans of the comments too, which no token shows.
- `Block` is a `Vec<(usize, Stmt)>`. A statement has a line. An expression has none, with the exceptions listed in [Lines in the tree](#lines-in-the-tree).
- `Type` is one enum for what is written after a `:` and what the checker works out.
- `Checker` holds the scopes, the declared structs and enums, the functions it is inside of, and what it found: `more`, the errors; `holes`; `names`, every name with its type; and `owners`, the type in front of each `.name`.
- `Error` is a line and a message, with an optional `file`, `column`, `stage` and list of `calls`.

The standard library is `src/prelude.kp`, and a program gets only the part of it that it names. `src/library.rs` cuts the file into its functions and structs without parsing them. `Checker::check` first walks the program for every name in it, with `mentions`, and takes the pieces with those names and the ones those pieces name in turn. A method counts by its last part, so `.len` anywhere brings `list#len`, `string#len` and `bytes#len`. A program with a hole gets everything, since the list of names that fit it covers the library.

A piece is parsed the first time anything in the process needs it, and every thread shares the tree. `Checker::learn` puts its signatures into `scopes[0]` and does not check its body: a test does that once for the whole library. The trees wait in `Checker::library`, and `Interpreter::execute` compiles and defines them before the program. A program may declare a name of the library, `push` for example. `Globals::keep_for_library` then renames the slot of the original to `#push` and gives `push` a slot of its own. Code of the library looks for the name with the `#` first, so its `push` stays the one it was written with, and the program gets its own.

The library is read with `lex_prelude`, the one difference being that a name may then contain `#`. The parser and the library use such names for what a program must not reach, `list#push` or `contract#`, and no program can collide with one because the ordinary lexer refuses the character.

## The lexer

`scan_tokens` walks the text as a `Vec<char>` with one loop: comments first, then two-character signs, then single ones, then strings, numbers and words. Two-character signs are tried first so that `==` is not two `=`. `<<` and `>>` are such signs, so `parse_type` splits a `>>` where it needs only one `>`, as at the end of `list<list<number>>`. A number takes every letter, digit, dot and underscore that follows, and `read_number` then says what is wrong with the whole of it. A line feed is a token, `Newline`, since it ends a statement; spaces, tabs and carriage returns are skipped.

### Positions

Positions count characters, not bytes. The `Vec<char>` makes that so for the lexer, and everything after it that uses a position works on a `Vec<char>` too. The span of a token is not recorded where the token is pushed. It is recorded at the top of the next turn of the loop:

```excerpt src/lexer.rs
        if tokens.len() > spans.len() {
            spans.push((start, pos));
        }
        start = pos;
```

If the turn that just ended pushed a token, there is one span too few, and the token is what lies between that turn's `start` and the `pos` it ended on. A branch that adds a kind of token therefore needs no code for its span, as long as it pushes at most one token per turn. The same three lines stand once more after the loop for the last token.

`Parser::prepare` turns each span into a column and a width with the list of line starts, and keeps them in `Parser::columns`. They are used for errors and for holes. The spans themselves are kept only by `Parser::indexed`, described in [The index](#the-index). A parser made with `Parser::new` from tokens alone, as for the library, has neither, and its errors have a line and no column.

`src/format.rs` calls `scan_all` and writes the tokens up to each `Newline` as one line, with the comments put back between them by their positions. Text and comments that hold line feeds stay whole: the lines of a text move to one level deeper than the line it starts on, together with its closing quotes, so that the text stays the same, and those of a comment move as far as its start did.

### Strings and interpolation

`lex_string` reads a string in any of its forms and gives a `Str`, or a `Template` when it met a `${`. For text over several lines it notes where each line starts in the file and in the parts; when the closing quotes are found and with them the margin, `remove_margin` checks every line and takes the margin off. A template is a list of `StringPart`s, `Text` with its escapes already replaced and `Code` with the characters between `${` and `}` untouched, how far from the start of the string they begin and on which of its lines. To find the matching `}` the lexer counts braces, and when it meets a `"` it calls itself to skip the string inside, whose own token it throws away. So the lexer knows where an embedded expression ends, and nothing else about it.

The parser does the rest. `Parser::template` hands each `Code` to `embedded`, which scans it again and gives the tokens to a parser of their own:

```excerpt src/parser.rs
        let (tokens, spans) = scan(code).map_err(|error| Error::new(line, error.message))?;
        let tokens = tokens.into_iter().map(|(token, _)| (token, line)).collect();

        let mut parser = Parser::new(tokens);
        parser.line = line;
```

Several things follow from this being a second parser.

- Every token takes the line of the string, since its own count starts again at 1.
- It has no `columns`, so an error inside `${...}` has no column and its carets are found from the message. A hole there has its whole line underlined for the same reason.
- It must read exactly one expression. Whatever is left is `unexpected <token> inside ${...}`.
- It starts at the nesting level and the block depth of the outer parser, so the limit of 200 counts through `${...}`. Its loop and function depth and `no_struct` start afresh. `lex_string` has the same limit for strings inside strings, since it calls itself before the parser sees anything.
- The expression, its height, the index's mentions and the `examples` are taken from it.

`embedded` adds the place where the code begins to the spans of the inner tokens, and that is how a name inside a string can be renamed. An expression on a later line than its string is wrapped in `Expr::Line`, so that an error in it names that line.

## The parser

The parser is written by hand, one function for each rule, with `pos` as the index of the next token. `peek` looks at that token, `advance` takes it and sets `self.line` to its line, and `expect` takes it and fails if it is another one. Code that has already looked at a token often steps over it with `self.pos += 1`, which leaves `self.line` as it was.

### Precedence

Each level of precedence is a function that reads the next tighter level, then loops while it sees one of its own signs:

```text
expression -> coalesce -> or -> and -> equality -> comparison -> bits -> term -> factor -> unary -> call -> primary
```

```excerpt src/parser.rs
    fn or(&mut self) -> Result<Expr, Error> {
        let mut left = self.and()?;
        while self.peek() == Some(&Token::OrOr) {
            self.pos += 1;
            let right = self.operand(Self::and)?;
            left = Expr::Binary(Box::new(left), Op::Or, Box::new(right));
        }
        Ok(left)
    }
```

The loop makes every binary operator group to the left: what has been read becomes the left side of the next one. `operand` reads the right side and counts the operator towards the height described under [Nesting](#nesting). `unary` collects the signs first and wraps them around the operand from the last to the first, so it groups to the right. `bits` reads the four levels of `|`, `^`, `&` and the shifts in one function, which is told the loosest one it may take, so that an expression without them costs one call and not four. A new operator goes into the function of its level, and a new level is one more function in the chain. The table the user sees is in [Grammar and precedence](../reference/03-expressions.md#grammar-and-precedence).

None of these functions skips a `Newline`, and that is the whole of the rule that an expression ends with its line. The places where a line may be broken are the ones that call `skip_newlines`: `items`, `record`, `struct_literal`, the lists of a declaration, and the clauses of a function.

`Name {` could begin a struct literal or a block, as in `if Ready { ... }`. `no_struct` settles it. `restricted_expression` sets it for the condition of `if` and `while`, the list of `for`, the value of `match` and the contract clauses, and `primary` then reads the name alone. `free_expression` clears it again for what stands in parentheses, in a list, in an index, in an argument or in a field's value, since a `{` there cannot be the block. Both put the old value back afterwards, and so does `statements`, which clears it for a body inside the condition.

### Nesting

`deeper` counts one level for each block, each `expression` and each type, and fails past `MAX_NESTING`, 200. That bounds the parser's own recursion. A chain of operators, signs, calls, fields or `else if`s is read by a loop and does not count there, but it makes a tree as tall as the chain is long, and the checker and the compiler walk that tree by recursion. So the parser also keeps `height`, the height of what it is building. `taller` adds one for each link and fails past `MAX_HEIGHT`, 6000, and `beside` measures a part on its own and keeps the larger of the two, so items next to each other do not add up. The limit has to hold on the 16 MB stack of a task, where an `import` parses and checks a file; `main` has 256 MB. This is also why `Checker::expression` only hands on to `member`, `operation`, `call` and `other`: the stack frame of a single function with every case was several times larger.

### Lines in the tree

A statement's line is the line of its first token, taken in `statements_inner`. The checker and the compiler keep a current `line` and set it at each statement, so an error inside an expression is reported on the statement's line without the expression knowing it. Four things carry a place of their own:

- `Expr::Line(line, inner)` wraps an argument, an item or a field's value that starts on another line than the bracket that opened the list. `element` adds it, and only then. It leaves out functions and `match`, whose statements and arms have lines already.
- `Arm` has the line its pattern starts on.
- `Expr::Hole` has its line and column, since each hole is reported at its exact place.
- `Field`, `OptionalField`, `SetField`, `Pattern::Variant` and `PatternField` have the position of the member's name, which is 0 unless the tree was made for editing.

A pass that looks at the shape of an expression has to see through `Expr::Line`. In the checker, `hole_at` and `label` do, and `placed` uses it to put a wrong argument's error on the argument's own line.

### What the parser rewrites

Several forms have no node of their own. The parser turns them into the ones that exist, so the later stages need no case for them.

- A `let` that takes a value apart becomes one `let` for the whole value, under a name containing `#`, and one for each name in the pattern, which reads a field, an item or a `slice` of it. For a list the first `let` goes through the native `items#`, which checks the length. The parser hands the extra statements to the block through `before`. A `for` with a pattern has the same `let`s at the start of its body. This is in `src/parser/apart.rs`.
- `if let` becomes a `match` of two arms, and `while let` a `while true` around one, whose second arm is a `break`. For a name alone the first arm is `none`.
- `select { ... }` becomes a block, written as `if true { ... }`, that calls `select#` with a list of the channels, keeps the answer under a name containing `#`, and picks the arm with a chain of `if`s on its first item.
- `x += e` becomes `x = x + e`, and so do the other updates. Where working out the target twice could be seen, as in `xs[next()] += 1`, `updated` first puts its parts into names that contain `#`, inside `if true { ... }`. `s += a + "x"` becomes `s + a + "x"`, grouped to the left, so that the compiler finds the way that appends to `s` in place.
- `~x` becomes a binary `BitNot` of `x` and `-1`, so that the later stages see one kind of bit operation.
- `requires c` becomes `if c { } else { contract#(message) }` at the start of the body. The message is a template with the text of the clause and each parameter's value.
- `ensures c` replaces each `return e` with a block, again `if true { ... }`, that binds `result`, tests every clause and returns `result`. `with_ensures` and `expr_with_ensures` find the `return`s, including those in the arms of a `match` that is part of an expression. They do not go into a nested function, whose `return` is its own.
- `example e` becomes a `Stmt::Test` placed after the statement it belongs to, with `assert_eq` when the clause is a comparison with `==` and `assert` otherwise. The parser collects them in `examples` until it is back outside every function.
- `costs a` is the clause that is not rewritten, because it does not run. `Amount::read` turns the expression into an `Amount`, or refuses it, and the function keeps it in its `costs` field for the checker and `khipu test`.
- A top-level function or method that has clauses and no `{` gets the body `unwritten` makes: a `let result#` of the declared type bound to a failing call, and a `return` of it.
- A `?` as a whole statement in a function becomes `return ?`.

`if true { ... }` with no `else` is the only block statement there is, and that is why `always_returns` in the checker has a case for it. The checker also reads some of these shapes back: `clause` tells whether an `if` came from `requires` or `ensures`, so that a wrong condition is reported as `requires needs true or false` and not as `if`, and `gives_back` recognises the block `ensures` makes. A change to one of the shapes has to be made in both places.

`uses` is the exception. It stays on `Expr::Function` as a list, the checker reads it, and it is gone from the bytecode.

### When parsing fails

The parser does not recover. Every function returns `Result`, every call ends in `?`, and the first error ends the parse, so a file with a syntax error gives exactly one error and is not checked. The only thing left to decide is where the error points, and `Parser::error` decides it from the words of the message:

```excerpt src/parser.rs
        let named = |at: usize| {
            self.tokens
                .get(at)
                .filter(|(token, line)| *line == self.line && message.contains(&token.to_string()))
                .and(self.columns.get(at).copied())
        };
```

It tries the token just taken, then the next one, and uses the first whose `Display` text is in the message. `expected ')', got 'x'` after `advance` names the token taken; `unexpected 'let'` after `peek` names the one ahead. So the wording of a message is part of how it is placed: a message that means a token should contain `{token}`. When neither token is named, the error has no column and [the carets are guessed](#from-an-error-to-a-message).

## The index

The tree keeps lines and no columns, which is enough to run a program and not enough to edit one. `Parser::indexed` reads the file the same way as `parse` and gives back an `Index` beside the tree. It holds a `Mention` for each name, with its position and its `Role`, and a `Statement` for each statement, with its start and end and a number for the block it is in, 0 for the top level. Among the mentions stand `Enter` and `Leave` for each scope. `mention` records the token just taken, and returns at once when there are no spans, so running a program costs nothing more.

The mentions are in the order in which names come to mean something, which is not always the order of the text. In `let x = x + 1` the second `x` is the outer one, so the declaration has to come after the value:

```excerpt src/parser.rs
                let calls_itself = annotation.is_none() && matches!(value, Expr::Function { .. });
                if noted < self.index.mentions.len() && !calls_itself {
                    self.index.mentions[noted..].rotate_left(1);
                }
```

A function bound without an annotation can call itself, so there the name stays first. The checker makes the same distinction in `predeclare`, and the two must agree. `for x in list` and a `select` arm move the name behind the list or the channel in the same way, by setting `pos` back for one call of `mention`.

`File::read` in `src/names.rs` parses a file with the index, checks it, and joins the two. `resolve` walks the mentions with a stack of scopes and finds the declaration each name belongs to. For the name after a dot it needs the type of the value before it, which only the checker knows; the checker has left it in `owners` under the position the parser put in the tree. A member whose owner is `any` is `Unknown`. `Project::follow` then goes through imports from file to file.

`src/edit.rs` makes `rename`, `move` and `extract` from that. An edit is made on a copy in memory, the result is parsed and checked again, and for a rename the meaning of every mention before and after is compared, so an edit that would change what some other name means is refused and nothing is written. A member that is `Unknown` is left as it is and named in a warning.

Because the mentions inside `${...}` carry positions in the file, `khipu rename Point.x across` also changes `"at ${"x = ${p.x}"}"`, a use in a string inside a string.

## Types

`Type` is defined in `src/parser.rs` because the parser makes the first ones. `parse_type` gives `Number`, `List(..)`, `Function(..)` and so on, and for any other name `Named(name, types)` with the types in its angle brackets, since it does not know what the name is. `Checker::resolve` replaces each `Named` with one of three: `Param` if the name is a type parameter of a function, struct or enum being checked, `Struct` or `Enum` if one is declared, and otherwise the error `unknown type`. No `Named` should be left in a type the checker compares.

A few of the variants need a word.

- `Any` is both the type written `any` and the answer when the checker does not know. Nothing tells the two apart.
- `StructDef` and `EnumDef` are the types of the names themselves, `Point` in `Point.origin()`. They cannot be written.
- `Record` has no fields in it. Reading a field of one gives `Any`.
- `Optional` is never put around `None`, `Any` or another `Optional`; `parse_type` drops the `?` there.

### What fits

`assignable(actual, expected)` is the one rule for whether a value fits a place, and `Checker::expect` turns a no into the caller's message, adding the advice about `??` when the value would fit if it were not optional. Its first arm is what makes unchecked code possible:

```excerpt src/checker.rs
        (Type::Any, _) | (_, Type::Any) => true,
        (Type::None, Type::Optional(_)) => true,
        (Type::Optional(actual), Type::Optional(expected)) => assignable(actual, expected),
        (actual, Type::Optional(expected)) => assignable(actual, expected),
        (Type::List(actual), Type::List(expected)) => {
            assignable(actual, expected) && assignable(expected, actual)
        }
```

`Any` fits everywhere in both directions, so it is not the top of an order, and "fits" cannot be chained: `string` fits `any` and `any` fits `number`. List items must fit both ways, because a list is shared and can be written through either name. That also holds for a list literal, whose type is worked out from its items alone, so `[1, 2]` does not fit `list<number?>`. `comparable` is the looser rule for `==` and for literal patterns.

### Inference

`expression` returns the type of an expression from its parts, and `declare` stores what `let` got in the innermost scope. There are no type variables that a later line could fill in, so a name's type is settled at its `let`. `widen` turns `None` into `Any` there, or a name bound to `none` could never hold anything else.

A function's result without an annotation is worked out in `function_inner`: each `return` leaves its type in `Function::returned`, and if the body always returns and all of them are equal, that is the result; otherwise it is `Any`. This is known only once the body has been checked. `predeclare` has given the name a signature before that, with `Any` for the result, and `Stmt::Let` replaces it afterwards. The same call can therefore be checked differently above and below the function:

```js
fn above() {
    return early() + "a"
}

fn early() {
    return 1
}

fn below() {
    return early() + "a"
}
```

```error
error[K305]: cannot use '+' on number and string, use "${...}" to put values inside a string
  --> main.kp:10
   |
10 |     return early() + "a"
   |                    ^
```

### Generics

A type parameter lives in two forms. Inside the function's own body it is `Type::Param`, a type equal only to itself; `generics` is the stack of parameter lists that are in force, and `resolve` looks there first. The body is checked once with those. `loosen` turns a bare `Param` into `Any` before an operator is checked, and conditions, fields, indexes and calls accept a `Param` where they accept `Any`.

At a call, `check_args` keeps `bindings`, a map from parameter to type, and goes through the arguments from left to right. `unify` walks the declared type and the argument's type side by side:

```excerpt src/checker.rs
        (Type::Param(name), actual) => {
            if let Some(bound) = bindings.get(name) {
                let bound = bound.clone();
                assignable(actual, &bound)
            } else {
                bindings.insert(name.clone(), widen(actual.clone()));
                true
            }
        }
```

The first argument that mentions a parameter decides it, and is never looked at again. Two arguments are not joined into a common type, so `same(1, "a")` with `fn same<T>(a: T, b: T)` fails with `should be number, got string`. A `none` decides for `Any`, as it does in a `let`. `substitute` then puts the bindings into the result type, with `Any` for a parameter nothing bound.

A generic function used as a value, not called, has no call to bind its parameters. `erase` replaces each `Param` that is not in force with `Any`, and `expression` does that for every variable and most fields. `call` takes the type of a named callee from `variable` directly, without `erase`, or no generic call would ever bind anything.

Methods on lists, strings, numbers and the other built-in kinds are ordinary generic functions in the library under names such as `list#push`. `call` finds one by the kind of the value, unifies the first parameter with the value's type, and checks the remaining arguments with what that bound.

### Optional types after a check

The scopes map a name to its declared type and never change it. What a check has ruled out is kept beside them, in `Flow` of `src/checker/narrow.rs`: `known` is the set of variables, each a scope's depth and a name, that hold no `none` at the statement being checked. `Checker::known` answers with the inner type for these, and an assignment is still checked against the declared one. In a `match`, the names of the arms after one that takes `none` without a condition have the inner type too, and each arm starts with what was known before the `match`.

`suppose` adds to the set what a condition says when it holds or when it fails, and each statement that branches puts the set together again:

- `if` checks each block with its own copy. Afterwards it keeps the copy of the block that does not leave, or what both copies have in common.
- `while` and `for` go through `turns`. The body also runs after its own end, so what held before the loop must hold there and at every `continue`. The body is checked as if it did; when a variable turns out to be lost, what that pass noted is taken back, and the body is checked again without it. `lost` remembers these for each loop, so a loop inside others is not checked twice as often for each of them. After the loop the set holds what is true both when the condition fails and at every `break`.
- `&&`, `||` and `??` check the right side with what the left says, and keep nothing that the right side added, since it may not run.
- `match` starts every arm from the same set, and keeps what all arms that do not leave have in common.
- A function body starts with the variables of the set that are never assigned again, and what it learns ends with it.

None of this follows calls. A variable that a call could change must never enter the set, and `Frame` decides that when a function's body is entered. It holds the names assigned anywhere in the body, and those a function inside it assigns without having made them, which it finds with the walk the compiler uses for captured names. The function that declares a variable may narrow it if no function inside assigns it; any other may only if nothing does. Both sets go by name, so two variables of one name in a function can keep each other optional, but never the other way round.

What handles an optional without a check is `??`, whose result is the inner type when the fallback fits it, and `?.`, whose result is optional again. The library is written around these: `Limit.check` gives `none` or a response, so that `Limit.check(...) ?? answer(request)` is the whole test, as [the audit](../docs/audit.md) notes under "Rate limiting". A `match` arm that binds a name gives it the type of the whole value, also after a `none` arm.

## Checking a block

`block` goes over a block's statements several times before it checks them.

1. At the top level, it puts every name that will be declared into `later`, with its line.
2. It gives every struct and enum an empty entry, so that their fields can refer to each other in any order.
3. It fills in the fields, methods and variants with `register_struct` and `register_enum`.
4. At the top level, `predeclare` declares every function that has no annotation on its `let`, with its signature.
5. It checks each statement, taking its names out of `later` as it reaches them.

`later` is what makes a name used too early an error in top-level code and not in a function. `variable` looks in the local scopes first. For a global still in `later`, it fails with `is not defined until line N` when `functions` is empty; inside a function it answers with the signature if there is one and `Any` if not, since the function may be called after the line has run.

### Whether a `match` covers everything

`src/checker/cases.rs` answers two questions about the arms of a `match`: whether an arm can still be reached after those above it, and which values no arm takes. Each pattern becomes a `Space`, and the arms a table with one row for each and one column for each value still to look at. `escapes` looks for a value that no row takes. It splits the first column by the forms the value can have (`Head`): the variants of an enum, `true` and `false`, the lengths of a list up to the longest one a pattern names, or the pieces between the ends of the ranges. For each form it keeps the rows that allow it, puts the inner values in new columns, and goes on.

For the first question the types are taken as unknown, so an arm is an error only if the arms above it take its values whatever the type is; a last `_` that is not needed is allowed.

The table can grow exponentially, and the checker runs on programs of strangers. Every row is counted with its length before it is made, in one counter for all arms of the `match`, and past `LIMIT` the checker gives up: it asks for a `_` arm, or takes the arm for reachable.

### Going on after a mistake

Unlike the parser, the checker finds as many errors as it can. Inside a statement the first error still ends the work, with `?`. The loop over the statements catches it:

```excerpt src/checker.rs
            self.wanted = None;
            if let Err(error) = self.statement(stmt) {
                self.note(error);
                self.recover(stmt);
            }
```

`note` adds the error to `more` unless the same message is there for the same line. `recover` is there so that one mistake is not reported again wherever the name is used: the name a failed `let` would have declared gets its written type, or `Any`, which fits everything. A function keeps the signature it was given earlier.

A function's body is a block, so errors inside it are noted there and the statement that holds the function goes on. The unit is the innermost statement, and the second error in one statement is not seen until the first is fixed.

```js
let a: number = "one"
let b = a + 1
fn half(n: number) -> number {
    let c = missing + gone
    return "x"
}
print(half(b))
```

```error
error[K301]: 'a' should be number, got string
 --> main.kp:1
  |
1 | let a: number = "one"
  |     ^
```

A run shows the first error only, because `check` returns `more.remove(0)` and leaves the others in `more`. `khipu check` prints the returned one and then `more`, and the language server does the same:

```text
error[K301]: 'a' should be number, got string
 --> main.kp:1
error[K201]: 'missing' is not defined
 --> main.kp:4
error[K303]: 'half' should return number, got string
 --> main.kp:5
```

(The source lines are left out here.) Line 2 is not reported, because `a` kept its written type. `gone` is not reported either, because the statement it is in had already failed at `missing`.

Two things about the order and the reach of this are easy to miss. The errors are in the order they were found, and signatures are read before statements, so an unknown type in a function on line 12 comes before a wrong `let` on line 1. And a wrong struct or enum declaration ends the check of its block: `register_struct` is called with `?`, outside the loop that catches. The audit gives the reason under "Typed holes": everything that uses the struct would be reported too.

When a check fails, `check` puts back the globals, structs and enums as they were before it. The prompt uses one checker for all its lines, and a line that was refused must not leave names behind.

### Holes

A `?` is `Expr::Hole`. The checker gives it the type `Any`, so nothing around it is wrong, and the compiler compiles it to a failing call. To say what belongs there, the checker passes a type down as well as up. Before checking an expression whose place asks for a type, the caller sets `self.wanted`, mostly through `wanting`. `expression` begins with `self.wanted.take()` and passes it on, and the arm for `Expr::Hole` in `other` hands what it got, or `Any`, to `hole`.

Taking it, and not only reading it, is what keeps the answer honest: the first expression that looks gets it, and a place inside that says nothing means `any` and not the type of some place further out. `wanted` is a hint. Apart from holes it changes no type, and nothing is rejected because of it.

`given_back` is the same hint for the block `ensures` makes. There a `return ?` has become `let result = ?`, which asks for nothing, so `gives_back` recognises the block by its first and last statements and the next `let` without an annotation takes the function's declared result. A `let` of a function clears it, so that it does not reach a `let` inside that function.

`hole` records the place, the type and the names in scope that fit, from `fitting`. The contracts are added later: `function_inner` adds those of the function around it once the body is checked, and `hold` adds the `requires` of a function the hole is an argument of. A hole in an `ensures` clause is in the tree once for each `return`, so a hole with a column that has been seen is not added again. Holes are not errors and do not make `check` fail.

### `uses`

`says_what_it_uses` looks for one `uses` anywhere in the file, and only then is `strict` set and anything reported. The audit gives the reason under "What a function uses": otherwise every program with a function that reads a file would be an error. Each mention of a name that has a `uses` is kept in the innermost `Function`, whether it is called there or only passed on. `account` compares them with what the function says when its body ends and hands them to the function around it.

## What is left to run time

The checker rejects what it can see is wrong and lets through what it cannot see. These all pass the checker today:

- Whatever has the type `Any`: the fields of a record, a parameter without an annotation, what `receive` gives, everything imported except structs and enums. `field`, `call_value`, `binary` and `condition` all let it pass, and the operation fails when it runs.
- The operations on a type parameter, since the body is checked once and not for each binding.
- Most functions written in Rust. `Checker::new` gives every native the type `Any`, and types only the few it lists by hand, such as `len` and `send`. `range("a")` and `assert()` pass the checker. The functions of the library are typed by their declarations in `src/prelude.kp`.
- A global read in a function before its line has run.
- `a ?? b` where `b` does not fit the inner type of `a`. The result is `Any`, not an error.
- Values: an index out of range, a failed contract, too much recursion.
- An annotation is never tested again when the program runs, so a value that came through `any` keeps the wrong type until something uses it.

## Modules

An import runs when the program reaches it. The parser makes a `Stmt::Import` with the path as text, the checker declares a module name as `Record` and each name in braces as its type or as `Any`, and the compiler emits `Code::Import`. The file is read when that instruction runs. `load_module` in `src/vm.rs` finds it, looks in `modules` for a finished one under its full path and in `loading` for an unfinished one, which is an import loop, and otherwise runs it:

```excerpt src/vm.rs
        let mut module = Box::new(Module {
            interpreter: Interpreter::with_modules(
                self.files.beside(&file),
                Rc::clone(&self.modules),
                Rc::clone(&self.loading),
            ),
            program,
            file: file.clone(),
        });
        self.loading.borrow_mut().push(file);
        let result = module.interpreter.run(&module.program);
        self.loaded(module, result)
```

That is the whole pipeline again with a new `Interpreter`: its own checker, its own globals and its own copy of what it uses of the library. Only the two tables are shared, and the outlines described below. So a mistake in a module is found after the importing file has been checked and has begun to run, and only its first error is shown.

In a task the module can come to a channel that has nothing for it yet. `loaded` then keeps the `Module` in the VM of the importer and passes the same answer on, so the task is put aside with its module, and `Code::Import` runs again when the task is woken and goes on with the module it finds there. Its file stays in `loading` until then.

The checker looks into an imported file for its types alone. `Files` in `src/checker/files.rs` finds the file, as `load_module` does through the same functions, and makes an `Outline` of its top-level `struct`, `enum` and `import { ... }` statements with a checker of its own, which goes through `types` and no further: no statement is checked, so a mistake in a body does not reach the importer. An outline is kept for as long as the program runs, and one that is still being made is an import loop. The parsed file is kept too, with its text, until `load_module` takes it, so that a file is parsed once; if the text has changed since, or no name of the file was imported in braces, `load_module` parses it itself.

A `Name` says which type is meant: its text, and in `home` the file that declares it, or nothing for the file being checked and for the library. `renamed` moves a type across: what a file declares gets that file as its home on the way out, and loses it again on the way into the same file. So two structs with one name in two files are different types that print alike, and `apart` adds the files to a message where that would confuse. A name `types` cannot give a type to is `Any`, as every imported name once was, and the reason is kept in `missing` until something uses it as a type. That way a program that ran before still runs.

`khipu check` on the importing file therefore reports only what its own types need from the module; for the rest the module has to be named on the command line too.

The error keeps two things on its way out. `load_module` sets `file` if it is not set, so the innermost module wins when imports are nested, and the VM passes an error that has a `file` through as it is, without the importer's line. And `found_by` keeps a stage that is already there, so a module's syntax error stays `syntax`. An error about the import itself, such as a file that is not there, has no `file` and gets the line of the `import`.

`src/names.rs` goes further. It does open the imported files, each parsed and checked on its own, to say which declaration a name belongs to. For a member of a value whose struct was imported, the `home` of its type says which file to open.

## From an error to a message

An `Error` starts as a line and a text. Everything else is added by someone it passes.

- `found_by` marks the stage at the boundary of each: `scan_with`, `parse_program`, `Checker::note`, `Interpreter::check` and the two callers of the compiler. The first one stays. An error with no stage is a runtime error.
- `at` sets the column, in the parser and for holes.
- `file` comes from `load_module`, and `calls` from the VM.

`Error::report` then writes it as text or, with `--json`, as an object. Both take the line of source from the file named in `file`, read again from the disk, or from the program's own text. Both get the carets from `span`: the `column` if there is one, and otherwise `underline`, which looks for the word quoted in the message, first after `got '` and then after the first `'`, and marks its first appearance on the line. The checker's errors have no column, so for them the first quoted word in a message is what gets underlined, and it can be an earlier use of the same word than the one at fault.

### Codes

A code such as `K301` is not given where the error is made. `codes::code` finds it from the finished message, in the table `CODES`, where each row has a code, the kind of error it is for, and patterns in which `*` stands for any text and a leading `~` for a function's name.

The first row that fits wins, so the order of the table matters. Messages that hold text from the program, a failed assertion or contract, stand near the top and are matched at their start, so the program's words do not decide the code. The general patterns, such as `* needs *`, stand at the end. A row can be limited to one kind of error: `expected *, got *` is K503 from a running `assert_eq` and K103 from the parser.

The audit gives the reason for the table under "Error codes": several hundred places make messages, most of them natives that return a `String`, and every one would have had to pass a code along. The price is that a changed word can change a code or lose it. `every_message_in_the_source_has_a_code` reads the messages out of the source and fails for one that no pattern fits.

`codes::edit` works the same way from the message and the line, and gives a change for five mistakes when there is only one place on the line it could mean. What a code means is written once, in [Error codes](../reference/10-error-codes.md), which is built into the binary for `khipu explain`.

## Reviewing a change to the front end

- **Only strings cross a line.** Every other token starts and ends on one line, and its line number is the one it starts on. `columns` cuts the mark under an error off at the end of the first line.
- **One turn of the lexer's loop pushes at most one token.** A second one in the same turn would shift every span after it, and with them the columns, the holes and the edits.
- **Positions are characters.** Counting bytes anywhere is right until the first letter outside ASCII.
- **A parser message that means a token contains its `Display` text.** Without it the error has no column. A message from the checker is underlined at its first quoted word, so that word should be the one at fault.
- **A new or changed message has a code.** Look for an earlier row in `CODES` that also fits it, and give a new code its section in the reference.
- **A new expression is added to every walk of the tree.** Most matches over `Expr` name each variant and will not compile without it. `expr_with_ensures` ends in `other => other`: an expression that can hold a `match` with a `return` in it, and is not listed there, lets that `return` past the `ensures`.
- **A rewritten form keeps its shape.** `clause`, `gives_back`, `contract_text`, `unwritten_functions` and `always_returns` recognise what the parser made by looking at it.
- **Every new recursion is bounded.** A rule that calls itself goes through `deeper`, and one that adds a link in a loop calls `taller`. A larger stack frame in the checker or the compiler lowers what a task's stack can hold, so try a chain of 6000 in a file imported by a task, with a release build.
- **A new place for a name has a mention with the right role.** It goes in after what is read before the name exists, and each `Enter` has its `Leave`. A new kind of member also needs its position in the tree and a call of `owned`, or a rename will take its owner for unknown.
- **What the checker allows, the VM checks.** A new case that returns `Any`, or accepts it, needs the test at run time, with the same words.
- **`wanted` is set right before the expression it is for.** Set earlier, it reaches another one. It must stay a hint, since many places do not set it.
- **A check that goes on after an error declares what the failed statement would have.** Otherwise one mistake is reported at every use of the name. `scopes`, `functions` and `generics` are popped on the way out also when the inside failed, as `scoped` and `function` do, since the next statement is checked with the same checker.
- **`check` still returns the first error and leaves the others in `more`.** The prompt, a run and the playground show the one; `khipu check` and the language server show them all.
- **The library passes too, and only a test says so.** A start does not check the bodies in `src/prelude.kp`. `the_library_checks_and_its_signatures_say_its_types` in `src/library/tests.rs` does, and it fails when a function without a written return type gives back something the signature does not say.
- **A new way to name something is seen by `mentions`.** It lists every kind of statement and expression, so a new one does not compile until it is placed there. A name it misses is `not defined` in a program that uses it.

The tests that pin this behaviour are beside the code: `src/lexer.rs` for tokens; `src/checker/tests.rs` (`every_wrong_statement_is_reported_and_none_because_of_another`, `a_hole_knows_the_type_its_place_needs`, `a_type_parameter_fits_only_itself_inside_its_function`, `keeps_what_only_run_time_can_decide`); `src/codes/tests.rs` (`every_message_in_the_source_has_a_code`, `an_edit_takes_the_error_away`); `src/interpreter/tests.rs` (`every_parser_message_has_the_exact_wording_and_line`, `a_parse_error_points_at_the_token_it_names`, `reports_every_error_with_its_line`); `src/vm/tests.rs` (`reports_module_mistakes`); `src/edit/tests.rs` (`every_name_in_the_examples_can_be_renamed_and_renamed_back`); and `tests/cli.rs` (`check_lists_every_error_and_every_hole`). `tests/fuzz.rs` runs changed copies of real programs through every stage and fails if one of them panics.
