# 1. Lexical structure

A Khipu program is a UTF-8 text file. The lexer (`src/lexer.rs`) turns it into a list of tokens, each tagged with the line it starts on, and the parser (`src/parser.rs`) reads those tokens. This chapter describes the tokens and the few places where the parser decides what a token means.

## Characters and whitespace

The lexer reads the source one Unicode character at a time. Space, tab (`\t`) and carriage return (`\r`) separate tokens and are otherwise ignored, so files with `\r\n` line endings behave exactly like files with `\n`. A line feed (`\n`) is not whitespace: it is a token of its own, the end of a line, and the parser uses it to end statements (see [Lines](#lines)).

Every other character that does not start a token is an error, reported on its line. This includes other Unicode whitespace such as the no-break space, the semicolon, single quotes and backticks, and the characters `&`, `|`, `#`, `@`, `^`, `~` and `$` outside a string:

```js
let total = 1; print(total)
```

```error
error[K101]: unexpected character ';'
 --> main.kp:1
  |
1 | let total = 1; print(total)
  |              ^
```

## Comments

`//` starts a comment that runs to the end of the line. The line feed that ends it is still a token, so a comment never joins two lines. There are no block comments: `/*` is the operators `/` and `*`. Inside a string, `//` is text.

```js
// a whole-line comment
let greeting = "// not a comment" // a comment after code
print(greeting)
```

```output
// not a comment
```

A first line that starts with `#!` is a comment too, so that a file can be started by its own name where the system knows such lines:

```js
#!/usr/bin/env khipu
print("started by name")
```

After `chmod +x hello`, `./hello one two` runs the file `hello` with two arguments. Anywhere else `#` is the error `unexpected character '#'`.

## Tokens

A token is one of: a number, a string, a name, a keyword, an operator or punctuation, or the end of a line. The lexer always takes the longest operator it can: `==` is one token, never two `=`.

| Two characters | Meaning |
|---|---|
| `==` `!=` `<=` `>=` | comparison |
| `&&` `\|\|` | logical and, or |
| `??` | fall back when the left side is `none` |
| `?.` | read a field or call a method unless the value is `none` |
| `->` | the return type of a function |
| `=>` | an arm of `match` or `select` |
| `..` | a [range](03-expressions.md#ranges) without its end; `..=`, three characters, is one with it |

| One character | Meaning |
|---|---|
| `+` `-` `*` `/` `%` | arithmetic; `-` is also negation |
| `<` `>` | comparison; also the brackets of type parameters, as in `list<number>` and `fn first<T>(...)` |
| `!` | not |
| `=` | binding and assignment |
| `?` | after a type, makes it optional: `number?`; where an expression goes, a [hole](03-expressions.md#holes) |
| `(` `)` `[` `]` `{` `}` | grouping, calls, lists, indexing, blocks, records |
| `,` `:` `.` | separators, annotations, fields and methods |

A single `&` or `|` is not an operator; it is an unexpected character.

## Numbers

```ebnf
number = digit { digit | "." } ;     (* a "." followed by another one is not part of it *)
digit  = "0" … "9" ;
```

A number literal starts with an ASCII digit and takes every digit and dot that follows, up to the `..` of a [range](03-expressions.md#ranges). The text is then read as a 64-bit floating point number, and if it is not one (two dots, for example) the program is rejected with `'<text>' is not a valid number`. Every number in Khipu is a 64-bit float; there is no separate integer literal.

- Leading zeros are allowed: `007` is `7`.
- A trailing dot is allowed: `1.` is `1`.
- A leading dot is not part of a number: `.5` is the token `.` followed by `5`, an error wherever it appears.
- There is no exponent, hexadecimal, binary or underscore form: `1e3` is the number `1` followed by the name `e3`.
- There are no negative literals: `-5` is negation applied to `5`.
- Because the dot belongs to the number, a method cannot be called on a bare number literal: `2.pow(3)` reads as the number `2.` followed by the name `pow`. Write `(2).pow(3)`.

```js
print(007, 1., 2.50, (2).pow(3), -5)
```

```output
7 1 2.5 8 -5
```

```js
print(1.2.3)
```

```error
error[K101]: '1.2.3' is not a valid number
 --> main.kp:1
  |
1 | print(1.2.3)
  |       ^^^^^
```

```js
print(1e3)
```

```error
error[K103]: expected ',' or ')', got 'e3'
 --> main.kp:1
  |
1 | print(1e3)
  |        ^^
```

How numbers print is described in [Types](02-types.md#numbers).

## Strings

```ebnf
string    = '"' { character | escape | interpolation } '"' ;
escape    = "\" ( "n" | "t" | '"' | "\" | "$" ) ;
interpolation = "${" code "}" ;
```

A string is written between double quotes. It must end on the line it starts on: a line feed or the end of the file before the closing quote is the error `string is never closed`, on the line where the string started. There are no single-quoted, backtick or multi-line strings; write `\n` for a line break inside a string.

Five escapes exist, and any other character after a backslash is the error `unknown escape '\<character>'`:

| Escape | Character |
|---|---|
| `\n` | line feed |
| `\t` | tab |
| `\"` | double quote |
| `\\` | backslash |
| `\$` | dollar sign, so `\${` is the text `${` |

A `$` that is not followed by `{` is ordinary text and needs no escape.

```js
print("tab:\tquote:\" backslash:\\ dollar:$5 literal:\${x}")
```

```output
tab:	quote:" backslash:\ dollar:$5 literal:${x}
```

```js
print("\q")
```

```error
error[K101]: unknown escape '\q'
 --> main.kp:1
  |
1 | print("\q")
  |        ^^
```

```js
let note = "first line
second line"
```

```error
error[K102]: string is never closed
 --> main.kp:1
  |
1 | let note = "first line
  | ^^^^^^^^^^^^^^^^^^^^^^
```

### Interpolation

`${` inside a string starts an expression that runs to the matching `}`. The string becomes a template: when it is evaluated, each expression is evaluated in order and its value is turned into text the way `print` shows it, and the pieces are joined. A string with no `${` is a plain string literal.

```js
let count = 3
let items = [1, "two"]
print("count ${count}, doubled ${count * 2}, items ${items}, nothing ${none}, a record ${{ name: "ana" }}")
```

```output
count 3, doubled 6, items [1, "two"], nothing none, a record {name: "ana"}
```

The rules for what may go between `${` and `}`:

- The lexer finds the end by counting braces: each `{` opens one more level and each `}` closes one. A string inside the expression is skipped whole, with its own escapes and templates, so braces and quotes inside it do not count: `"${"}"}"` is the text `}`.
- The expression must end on the same line; a line feed or the end of the file first is the error `'${' is never closed`.
- The text between the braces is lexed and parsed again as exactly one expression. An empty `${}` is the error `unexpected end of input`, and anything left after the expression is `unexpected <token> inside ${...}`.
- Escapes are not processed in the expression text before it is lexed; a string inside the expression has its own escapes.
- Every token of the expression, and every error in it, is reported on the line of the string.

```js
print("${1 2}")
```

```error
error[K103]: unexpected '2' inside ${...}
 --> main.kp:1
  |
1 | print("${1 2}")
  |            ^
```

```js
let name = "ana"
print("hello ${name")
```

```error
error[K102]: '${' is never closed
 --> main.kp:2
  |
2 | print("hello ${name")
  |              ^^
```

## Names

```ebnf
name = ( letter | "_" ) { letter | digit | "_" } ;
```

A name starts with a Unicode letter or an underscore and continues with Unicode letters, Unicode numerals and underscores. Names are case-sensitive. `café`, `Été`, `_count` and `total_2` are names. A name cannot start with a decimal digit: an ASCII digit starts a number, and a digit of another script, such as `٣`, is an unexpected character. `#` is never part of a name in a program (the built-in library uses it for names a program cannot write).

A name that starts with an uppercase letter has one extra meaning: followed by `{` in most expressions, it starts a struct literal (see Structs and enums). The underscore alone is an ordinary name in `let _ = ...`, but in a `match` pattern it is the wildcard.

```js
let café = 1
let _count = 2
let total_2 = café + _count
print(total_2)
```

```output
3
```

## Keywords

These eighteen words are reserved. They are never names, so they cannot be used for a variable, a parameter, a field after `.`, or a key in a record literal written without quotes:

```
break  continue  else  enum  false  fn  for  from  if
import  in  let  match  none  return  struct  true  while
```

```js
let from = 1
```

```error
error[K103]: expected a name, got 'from'
 --> main.kp:1
  |
1 | let from = 1
  |     ^^^^
```

A record key can still be any of these words if it is written as a string, and then it is read with an index:

```js
let options = { "from": 1, "two words": 2 }
print(options["from"], options["two words"])
```

```output
1 2
```

### Words with a meaning only in one place

Some words mean something only where the parser looks for them and are ordinary names everywhere else:

| Word | Special where | Meaning |
|---|---|---|
| `test` | at the start of a statement, followed by a string | a test block |
| `before`, `after` | at the start of a statement, followed by `{` | what runs around each test |
| `fails` | after the name of a test | [the error the test must stop with](05-functions-and-contracts.md#tests-that-must-fail) |
| `select` | at the start of a statement, followed by `{` | waiting on several channels |
| `receive` | at the start of a `select` arm | the channel an arm waits on |
| `requires` `ensures` `example` | after a function's signature, before its body | contract clauses |
| `costs` | in the same place, followed by a number or a name | [how the work grows](05-functions-and-contracts.md#costs) |
| `uses` | in the same place | [what the function uses](05-functions-and-contracts.md#uses) |
| `self` | as the first parameter of a method | the value the method was called on |
| `_` | as a `match` pattern | matches anything, binds nothing |
| `number` `bool` `string` `any` `list` `record` `bytes` `channel` | in a type | the built-in types |

```js
let test = 1
let select = 2
let number = 3
print(test, select, number)
```

```output
1 2 3
```

## Lines

The end of a line ends a statement. Two statements on one line are an error, and so is a semicolon:

```js
let x = 1 let y = 2
```

```error
error[K103]: unexpected 'let'
 --> main.kp:1
  |
1 | let x = 1 let y = 2
  |           ^^^
```

An expression cannot continue onto the next line, because a line feed is not skipped inside an expression, not even inside parentheses. A binary operator at the end of a line is an error, an operator at the start of the next line begins a new statement, and so does a `.` that starts a method chain on a new line:

```js
let total = 1 +
    2
```

```error
error[K103]: unexpected end of line
 --> main.kp:1
  |
1 | let total = 1 +
  |                ^
```

```js
let items = [1, 2]
let count = items
    .len()
```

```error
error[K103]: unexpected '.'
 --> main.kp:3
  |
3 |     .len()
  |     ^
```

A line feed is skipped in these places, so they may be split across lines:

- between the arguments of a call and the items of a list, before and after each comma, including a trailing comma;
- between the fields of a record or struct literal, and between the names of `import { ... }`;
- between the statements of a block, and between the fields and methods of a `struct`, the variants of an `enum`, and the arms of `match` and `select`;
- before each `uses`, `requires`, `ensures`, `costs` and `example` clause of a function, and between the last clause and the body, which a declaration with clauses [may leave out](05-functions-and-contracts.md#functions-without-a-body). A function without clauses must open its body on the line of its signature: `fn f()` followed by `{` on the next line is the error `expected '{', got end of line`.

```js
let point = {
    x: 1,
    y: 2,
}
print(
    point.x,
    point.y,
)
```

```output
1 2
```

`else` must be on the same line as the `}` that closes the `if` block; on the next line it starts a new statement, which is an error:

```js
if true {
    print("yes")
}
else {
    print("no")
}
```

```error
error[K103]: unexpected 'else'
 --> main.kp:4
  |
4 | else {
  | ^^^^
```

A line that starts with `-` is a statement of its own, the negation of what follows. It is not an error, and it does not subtract from the line before:

```js
let x = 5
-2
print(x)
```

```output
5
```

### Line numbers

Lines are counted from 1, and a line ends at each line feed. Every token carries the line it starts on, and an error is reported on the line of the token the parser had just read when it found the problem, which is the line of the unexpected token or the line where a missing token was expected. Code inside `${...}` takes the line of its string.

The parser counts one level of nesting for each block and for each expression it starts to read: the expression of a statement, every parenthesised expression, every argument, list item, record value and index, and for each type, so `list<list<number>>` is three. An expression inside `${...}` starts at the level of its string. `let x = (((1)))` uses four levels. More than 200 levels at once is the error `the code is nested more than 200 levels deep`, on the line being read.

An operator, a unary `-` or `!`, a call, an index, a field and an `else if` do not count towards those 200, but they do make the expression or the `if` they belong to one level higher, and what is inside it adds its own height. The limit there is 6000, with the same words: `the code is nested more than 6000 levels deep`. A sum of 5000 numbers is read, and one of 7000 is not.
