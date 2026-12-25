# 1. Lexical structure

A Khipu program is a UTF-8 text file. The lexer (`src/lexer.rs`) turns it into a list of tokens, each tagged with the line it starts on, and the parser (`src/parser.rs`) reads those tokens. This chapter describes the tokens and the few places where the parser decides what a token means.

## Characters and whitespace

The lexer reads the source one Unicode character at a time. Space, tab (`\t`) and carriage return (`\r`) separate tokens and are otherwise ignored, so files with `\r\n` line endings behave exactly like files with `\n`. A line feed (`\n`) is not whitespace: it is a token of its own, the end of a line, and the parser uses it to end statements (see [Lines](#lines)).

Every other character that does not start a token is an error, reported on its line. This includes other Unicode whitespace such as the no-break space, the semicolon, single quotes and backticks, and the characters `#`, `@` and `$` outside a string:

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

`//` starts a comment that runs to the end of the line. The line feed that ends it is still a token, so such a comment never joins two lines.

`/*` starts a comment that runs to the matching `*/`. It can stand between any two tokens and hold several lines, and the line feeds inside it are not tokens. Comments of this kind nest: every `/*` inside one needs its own `*/`, so a part of a program that already has such comments can be taken out with one more pair around it. Nothing else inside is looked at, not even `//` or quotes. A file that ends first is the error `comment is never closed`, on the line where the outermost one started.

Inside a string, `//` and `/*` are text.

```js
// a whole-line comment
let greeting = "// not a comment" // a comment after code
/* taken out for now:
print(greeting) /* twice */
print(greeting)
*/
print(greeting, 1 /* one */ + 1)
```

```output
// not a comment 2
```

```js
let a = 1
/* the rest /* is */ gone
print(a)
```

```error
error[K102]: comment is never closed
 --> main.kp:2
  |
2 | /* the rest /* is */ gone
  | ^^^^^^^^^^^^^^^^^^^^^^^^^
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
| `\|>` | the [pipe](03-expressions.md#the-pipe): the value on its left goes into the call on its right |
| `..` | a [range](03-expressions.md#ranges) without its end, also in a pattern, where it is the rest of a list too; `..=`, three characters, is one with its end |
| `<<` `>>` | [move the bits of a whole number](03-expressions.md#bit-operations); the second also closes two types, as in `list<list<number>>` |
| `+=` `-=` `*=` `/=` `%=` `&=` `\|=` `^=`, and `<<=` `>>=` of three characters | [change a variable, an item or a field](04-statements.md#updating-in-place) |

| One character | Meaning |
|---|---|
| `+` `-` `*` `/` `%` | arithmetic; `-` is also negation |
| `&` `\|` `^` `~` | [bits](03-expressions.md#bit-operations): and, or, exclusive or, not; `\|` also stands between two patterns in an arm of `match` |
| `<` `>` | comparison; also the brackets of type parameters, as in `list<number>` and `fn first<T>(...)` |
| `!` | not |
| `=` | binding and assignment |
| `?` | after a type, makes it optional: `number?`; where an expression goes, a [hole](03-expressions.md#holes) |
| `(` `)` `[` `]` `{` `}` | grouping, calls, lists, indexing, blocks, records |
| `,` `:` `.` | separators, annotations, fields and methods |

## Numbers

```ebnf
number   = digits [ "." [ digits ] ] [ ( "e" | "E" ) [ "+" | "-" ] digits ]
         | "0x" hex { [ "_" ] hex } | "0o" octal { [ "_" ] octal } | "0b" bit { [ "_" ] bit } ;
digits   = digit { [ "_" ] digit } ;
```

A number is written in decimal, with a fraction and a power of ten if needed, or as a whole number in hexadecimal (`0xff`), octal (`0o17`) or binary (`0b1010`). `1e-9` is 1 divided by 1 000 000 000. An underscore between two digits means nothing and makes long numbers easier to read: `1_000_000`, `0xffff_0000`. The digits `a` to `f` may be small or capital; `x`, `o` and `b` are small.

Every number in Khipu is a 64-bit float, however it is written; there is no separate integer literal. A whole number above 2^53, which is `9007199254740992`, is rounded to the nearest one a float can hold.

- Leading zeros are allowed and do not mean octal: `007` is `7`.
- A trailing dot is allowed: `1.` is `1`.
- A number ends before the `..` of a [range](03-expressions.md#ranges): `0..10` is `0`, `..` and `10`.
- A leading dot is not part of a number: `.5` is the token `.` followed by `5`, an error wherever it appears.
- There are no negative literals: `-5` is negation applied to `5`.
- Because the dot belongs to the number, a method cannot be called on a bare number literal. Write `(2).pow(3)`, not `2.pow(3)`.

```js
print(007, 1., 2.50, (2).pow(3), -5)
print(1_000_000, 0xff, 0o17, 0b1010, 2.5e3, 1e-3)
```

```output
7 1 2.5 8 -5
1000000 255 15 10 2500 0.001
```

A number starts with an ASCII digit and takes every letter, digit, dot and underscore that follows, so a mistake is reported for the whole of it, with the reason when there is one to give:

| Written | Error |
|---|---|
| `1.2.3`, `5px`, `0XFF` | `'5px' is not a valid number` |
| `1__0`, `1_`, `0x_f` | `'1_' is not a valid number, '_' can only stand between two digits` |
| `0x`, `1e` | `'0x' is not a valid number, it needs a digit after '0x'`, `'1e' is not a valid number, it needs a digit at the end` |
| `0b12`, `0o8`, `0xfg` | `'0b12' is not a valid number, '2' is not a binary digit` |
| `1e999`, and more than 128 bits after `0x`, `0o` or `0b` | `'1e999' is not a valid number, it is too large` |
| `2.pow(3)` | `'2.pow' is not a valid number, write (2).pow` |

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
let flags = 0b12
```

```error
error[K101]: '0b12' is not a valid number, '2' is not a binary digit
 --> main.kp:1
  |
1 | let flags = 0b12
  |             ^^^^
```

How numbers print is described in [Types](02-types.md#numbers).

## Strings

```ebnf
string    = '"' { character | escape | interpolation } '"'
          | '''"""''' { character | escape | interpolation } '''"""'''
          | 'r"' { character } '"' | '''r"""''' { character } '''"""''' ;
escape    = "\" ( "n" | "r" | "t" | "0" | '"' | "\" | "$" | "u{" hex { hex } "}" ) ;
interpolation = "${" code "}" ;
```

A string is written between double quotes. It must end on the line it starts on: a line feed or the end of the file before the closing quote is the error `string is never closed`, on the line where the string started. For more than one line there is [text between three quotes](#text-over-several-lines). There are no single-quoted or backtick strings.

These escapes exist, and any other character after a backslash is the error `unknown escape '\<character>'`:

| Escape | Character |
|---|---|
| `\n` | line feed |
| `\r` | carriage return |
| `\t` | tab |
| `\0` | the character with the number 0 |
| `\u{1f600}` | the character with this Unicode number, in hexadecimal |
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

The number in `\u{...}` must belong to a character: `\u{d800}`, half of a surrogate pair, and everything above `\u{10ffff}` are errors, as in `'\u{d800}' is not a character`. `\u` without braces around hexadecimal digits is `unknown escape '\u', write it like \u{1f600}`.

```js
print("caf\u{e9}", "\u{1f600}".len(), "a\0b\r\n".len())
```

```output
café 1 5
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

### Text over several lines

Three double quotes start text that may go over several lines. The text itself starts on the next line and ends before the line of the closing quotes, so it has no line feed at its start or its end. The spaces and tabs in front of the closing quotes are taken off the front of every line, which lets the text be indented with the code around it. `khipu fmt` moves all of these lines together, to one level deeper than the line with the opening quotes.

```js
fn letter(name: string) -> string {
    return """
        Dear ${name},
          this is "indented" by two.

        Bye
        """
}
print(letter("Ada"))
```

```output
Dear Ada,
  this is "indented" by two.

Bye
```

- Escapes and `${...}` work as in any string. One or two quotes in a row are text; for three, write `\"""`.
- Every line must start with exactly the spaces and tabs that stand before the closing quotes. An empty line, or one with only spaces and tabs, may have fewer. Any other line is the error `this line should start with the same spaces or tabs as the closing """`.
- After the opening quotes only spaces and tabs may follow on the line, or the whole string ends there: `"""say "hi" twice"""` is a string on one line. Otherwise it is the error `text over several lines starts on the line after """`.
- Before the closing quotes only spaces and tabs may stand on the line, or it is the error `the """ that ends text over several lines needs a line of its own`. For text that ends with a line feed, leave an empty line before them.
- A line that ends with `\r\n` in the file ends with `\n` in the text, so a program means the same however its lines end.

```js
let text = """
    one
  two
    """
```

```error
error[K101]: this line should start with the same spaces or tabs as the closing """
 --> main.kp:3
  |
3 |   two
  |   ^^^
```

### Raw text

An `r` right before the opening quote, or before three of them, makes raw text: a backslash and `${` are ordinary characters in it. That keeps patterns and Windows paths readable. A quote cannot be written in `r"..."`; use `r"""..."""` for that.

```js
print(r"\d+\.\d{2} ${x}", r"""a "b" \c""")
```

```output
\d+\.\d{2} ${x} a "b" \c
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
- Every token of the expression, and every error in it, is reported on the line of the `${`.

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

These seventeen words are reserved. They are never names, so they cannot be used for a variable, a parameter, a field after `.`, or a key in a record literal written without quotes:

```
break  continue  else  enum  false  fn  for  if  import
in  let  match  none  return  struct  true  while
```

```js
let in = 1
```

```error
error[K103]: expected a name, got 'in'
 --> main.kp:1
  |
1 | let in = 1
  |     ^^
```

A record key can still be any of these words if it is written as a string, and then it is read with an index:

```js
let options = { "in": 1, "two words": 2 }
print(options["in"], options["two words"])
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
| `from` | after the names of an `import` | the file they come from |
| `select` | at the start of a statement, followed by `{` | waiting on several channels |
| `receive` | at the start of a `select` arm | the channel an arm waits on |
| `requires` `ensures` `example` | after a function's signature, before its body | contract clauses |
| `costs` | in the same place, followed by a number or a name | [how the work grows](05-functions-and-contracts.md#costs) |
| `uses` | in the same place | [what the function uses](05-functions-and-contracts.md#uses) |
| `self` | as the first parameter of a method | the value the method was called on |
| `_` | as a `match` pattern | matches anything, binds nothing |
| `number` `bool` `string` `any` `list` `record` `bytes` `channel` `map` `set` | in a type | the built-in types |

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

Lines are counted from 1, and a line ends at each line feed. Every token carries the line it starts on, and an error is reported on the line of the token the parser had just read when it found the problem, which is the line of the unexpected token or the line where a missing token was expected. Code inside `${...}` takes the line of the `${`.

The parser counts one level of nesting for each block and for each expression it starts to read: the expression of a statement, every parenthesised expression, every argument, list item, record value and index, and for each type, so `list<list<number>>` is three. An expression inside `${...}` starts at the level of its string. `let x = (((1)))` uses four levels. More than 200 levels at once is the error `the code is nested more than 200 levels deep`, on the line being read.

An operator, a unary `-` or `!`, a call, an index, a field and an `else if` do not count towards those 200, but they do make the expression or the `if` they belong to one level higher, and what is inside it adds its own height. The limit there is 6000, with the same words: `the code is nested more than 6000 levels deep`. A sum of 5000 numbers is read, and one of 7000 is not.
