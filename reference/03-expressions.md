# 3. Expressions

An expression computes a value. This chapter gives the grammar the parser accepts (`src/parser.rs`), how the compiler and virtual machine evaluate each form (`src/compiler.rs`, `src/vm.rs`, `src/value.rs`), and the errors each can raise. What the type checker accepts is in [Types](02-types.md); structs, enums and their patterns are in Structs and enums.

## Grammar and precedence

```ebnf
expression = spread { "|>" postfix } ;
spread     = coalesce [ ( ".." | "..=" ) coalesce [ "by" coalesce ] ] ;
coalesce   = or { "??" or } ;
or         = and { "||" and } ;
and        = equality { "&&" equality } ;
equality   = comparison { ( "==" | "!=" ) comparison } ;
comparison = term { ( "<" | "<=" | ">" | ">=" ) term } ;
term       = factor { ( "+" | "-" ) factor } ;
factor     = unary { ( "*" | "/" | "%" ) unary } ;
unary      = ( "-" | "!" ) unary | postfix ;
postfix    = primary { "(" [ arguments ] ")" | "[" ( expression | slice ) "]" | "." name | "?." name } ;
primary    = number | string | "true" | "false" | "none" | name
           | "[" [ items ] "]" | "{" [ fields ] "}" | Name "{" [ fields ] "}"
           | "fn" function | "match" match | "(" expression ")" ;
```

From loosest to tightest:

| Level | Operators | Grouping |
|---|---|---|
| 0 | `\|>` | left |
| 1 | `..` `..=` | none |
| 2 | `??` | left |
| 3 | `\|\|` | left |
| 4 | `&&` | left |
| 5 | `==` `!=` | left |
| 6 | `<` `<=` `>` `>=` | left |
| 7 | `+` `-` | left |
| 8 | `*` `/` `%` | left |
| 9 | unary `-` `!` | right |
| 10 | call `()`, index `[]`, field `.`, optional field `?.` | left |

Every binary operator groups to the left, so `10 - 4 - 3` is `3`. The pipe is the loosest. A range comes next, so `0..n + 1` ends at `n + 1`. `??` follows, so `maybe ?? false || true` is `maybe ?? (false || true)` and `none ?? 1 + 2` is `3`. Unary operators bind tighter than every binary one, so `!true == false` is `(!true) == false` and `-2 * 3` is `(-2) * 3`.

```js
print(2 + 3 * 4, (2 + 3) * 4, 10 - 4 - 3, 2 * -3, !true == false, none ?? 1 + 2)
```

```output
14 20 3 -6 true 3
```

Comparisons do not chain. `1 < 2 < 3` compares `true` with `3`, which is an error:

```js
print(1 < 2 < 3)
```

```error
error[K305]: cannot use '<' on bool and number
 --> main.kp:1
  |
1 | print(1 < 2 < 3)
  |         ^
```

Operands are evaluated left to right, and the arguments of a call left to right. A callee that is a plain name and not a local variable is looked up after the arguments have been evaluated; a local or captured variable, any other callee expression, and the target of a method call are evaluated before them. Here `later` is a global bound after the call runs:

```js
fn call() {
    later(print("arguments first"))
}
call()
let later = 1
```

```error
error[K201]: 'later' is not defined
 --> main.kp:2
  |
2 |     later(print("arguments first"))
  |     ^^^^^
  = in call(), called on line 4
```

(`arguments first` has been printed to standard output by then.)

## Literals

Numbers and strings are described in [Lexical structure](01-lexical-structure.md); `true`, `false` and `none` are the two bools and the absent value.

A list literal is `[` items separated by commas `]`, with an optional trailing comma. Each evaluation makes a new list.

A record literal is `{` fields `}`, where each field is `name: value` and the name is a name or a string. The fields keep the order they are written in. A name used twice is the error `field '<name>' is listed twice`. A record literal at the start of a statement is a record, not a block: `{ a: 1 }` on its own line builds a record and throws it away.

```js
let empty = []
let point = { x: 1, "y axis": 2, }
print(empty, point, [1, 2,][1], { a: 1 }.a)
```

```output
[] {x: 1, y axis: 2} 2 1
```

```js
print({ a: 1, a: 2 })
```

```error
error[K106]: field 'a' is listed twice
 --> main.kp:1
  |
1 | print({ a: 1, a: 2 })
  |               ^
```

A name starting with an uppercase letter and followed by `{` is a struct literal, except directly in the condition of `if` and `while`, the list of `for`, the value of `match`, and every `requires`, `ensures` and `example` clause, where `{` opens the block or the body. Wrap a struct literal there in parentheses:

```js
struct Point {
    x: number
}

let p = Point { x: 1 }
if p == (Point { x: 1 }) {
    print("same")
}
```

```output
same
```

```js
struct Point {
    x: number
}

let p = Point { x: 1 }
if p == Point { x: 1 } {
    print("same")
}
```

```error
error[K103]: unexpected ':'
 --> main.kp:6
  |
6 | if p == Point { x: 1 } {
  |                  ^
```

A string with `${...}` is a template, evaluated as described in [Lexical structure](01-lexical-structure.md#interpolation). `fn` starts a function value, described in Functions and contracts.

## Names

A name evaluates to the value it is bound to in the nearest enclosing scope (see Statements). A name that is bound nowhere is found by the checker, before anything runs:

```js
print(totl)
```

```error
error[K201]: 'totl' is not defined
 --> main.kp:1
  |
1 | print(totl)
  |       ^^^^
```

## Arithmetic

`+`, `-`, `*`, `/` and `%` take two numbers and follow IEEE 754, so dividing by zero gives `inf`, `-inf` or `NaN` (see [Types](02-types.md#numbers)). `+` also joins two strings. Unary `-` takes a number. Any other operands are an error, from the checker when it can see the types and when the operation runs otherwise, with the messages listed in [Types](02-types.md#checks-on-bool-and-number-operations).

```js
print(7 / 2, 7 % 2, "con" + "cat", 1 / 0)
```

```output
3.5 1 concat inf
```

## Comparison and equality

`<`, `<=`, `>` and `>=` take two numbers and give a bool; strings are not ordered with them. `==` and `!=` compare any two values of the same kind, deeply, as [Types](02-types.md#equality) describes.

## Logic

`!` takes a bool. `&&` and `||` take bools and short-circuit: the right side is evaluated only when the left does not decide the result. The check that a side is a bool is made only on a side that is evaluated, so with a right side of static type `any`, `false && x` is `false` whatever `x` holds, and `true && x` is an error when `x` is not a bool.

```js
fn loud() -> bool {
    print("evaluated")
    return true
}

let hidden: any = 1
print(false && loud(), true || loud(), false && hidden)
```

```output
false true false
```

```js
let hidden: any = 1
print(true && hidden)
```

```error
error[K306]: '&&' needs true or false, got number
 --> main.kp:2
  |
2 | print(true && hidden)
  |            ^^
```

## `??`

`a ?? b` evaluates `a`; if it is not `none` that is the result and `b` is not evaluated, otherwise the result is `b`. It tests for `none` only: `false ?? true` is `false`, `0 ?? 1` is `0`. It groups to the left, so `none ?? none ?? 3` is `3`.

```js
fn loud() -> number {
    print("evaluated")
    return 2
}

print(1 ?? loud(), false ?? true, none ?? none ?? 3)
```

```output
1 false 3
```

## Ranges

`a..b` is the list of the whole numbers from `a` up to but not including `b`, and `a..=b` the one that includes `b`. It is empty when `b` comes before `a`. `by` gives another step, which may be negative to count down:

```js
print(0..5, 0..=5, 0..10 by 3, 5..0 by -1, 5..0)
let week = 1..=7
print(week.contains(3), week.len(), week.map(fn(n: number) -> number {
    return n * n
}))
```

```output
[0, 1, 2, 3, 4] [0, 1, 2, 3, 4, 5] [0, 3, 6, 9] [5, 4, 3, 2, 1] []
true 7 [1, 4, 9, 16, 25, 36, 49]
```

`a..b` is what `range(a, b)` gives, and takes no more memory than its two ends until something changes it. A range with `by` outside a `for` is a list with all its numbers. In a [`for`](04-statements.md#for), neither is built. `by` is a name everywhere else.

| Case | Error |
|---|---|
| an end or a step that is not a number | `a range needs numbers, got string` |
| one with a fraction | `range needs whole numbers` |
| a step of 0 | `a range cannot go by 0` |
| more than 134,217,728 numbers with `by`, outside a `for` | `a range with 'by' would make a list larger than 1 GB` |

## The pipe

`value |> f` is `f(value)`, and `value |> f(2)` is `f(value, 2)`: the value becomes the first argument of the call on the right. What stands on the right is a name, a field, a function or a call of one of these. A line may start with `|>`, so a value can go through several functions from top to bottom:

```js
fn add(a: number, b: number) -> number {
    return a + b
}
fn doubled(n: number) -> number {
    return n * 2
}
let total = 1 + 2
    |> doubled
    |> add(10)
print(total, 5 |> add(b: 1))
```

```output
16 6
```

The value is evaluated before the other arguments. An error in a call is reported on the line of that call.

## Calls

`f(a, b)` evaluates `f`, then the arguments left to right, and calls the result. Calling something that is not a function is the error `<kind> is not a function`. Every parameter without a [default](05-functions-and-contracts.md#defaults) needs an argument, and there are no more arguments than parameters. A wrong count is `<name> expects <n> argument(s), got <m>`, with `at least` or `at most` before the number when the function has defaults, from the checker when the function's type is known and when the call runs otherwise.

An argument can be given by the name of its parameter, `f(a, port: 5433)`. Those come after the ones without a name, in any order, and are evaluated in the order they are written. It works for every function, method and static method written in Khipu, the standard library's included, but not for built-in functions and the values of an enum variant.

| Case | Error |
|---|---|
| a name the function does not have | `connect has no parameter 'prot'` |
| a parameter given twice | `connect gets 'port' twice` |
| a parameter without a default left out | `connect is missing 'host'` |
| a function that has no names | `print takes no arguments by name` |
| an argument without a name after one with a name | `the argument after 'port' needs a name too` |

```js
fn pair(a, b) {
    return [a, b]
}

print(pair(1))
```

```error
error[K304]: pair expects 2 arguments, got 1
 --> main.kp:5
  |
5 | print(pair(1))
  | ^^^^^^^^^^^^^^
```

A call evaluates to what the function returns, `none` when it returns nothing. `print` returns `none`.

### Method calls

`value.name(args)` is a method call, and what it calls depends on the kind of `value` when it runs:

| `value` is | `value.name(args)` calls |
|---|---|
| a struct instance | its method `name` with `self` bound to the instance; if there is no such method, a field `name` holding a function |
| a struct type | its static method `name` |
| an enum type | builds the variant `name` with `args` as its values |
| a record | the function in its field `name` |
| a number, bool, string, list, bytes or channel | the built-in method `name` for that kind, from `src/prelude.kp` |

A missing method is `<kind> has no method '<name>'`, as in `string has no method 'nope'`; for a struct, `<Struct> has no method '<name>'`. A built-in method called with the wrong number of arguments is `<kind>.<name> expects <n> argument(s), got <m>`. A method call on `none` is `cannot read field '<name>' of none, use '?.<name>' if it might be none`, and on a function or an enum value `cannot read field '<name>' of function` or `of enum`. A method can only be called, not read: `"abc".len` without parentheses is `cannot read field 'len' of string`.

```js
let tools = { add_one: fn(x: number) -> number {
    return x + 1
} }
print(tools.add_one(1), "abc".upper(), [3, 1, 2].sorted(), (2).pow(10))
```

```output
2 ABC [1, 2, 3] 1024
```

```js
print([1, 2].len(1))
```

```error
error[K304]: list.len expects 0 arguments, got 1
 --> main.kp:1
  |
1 | print([1, 2].len(1))
  | ^^^^^^^^^^^^^^^^^^^^
```

## Indexing

`target[index]` reads one item.

| `target` | `index` | Result |
|---|---|---|
| list | a whole number from `0` to length − 1 | the item |
| string | a whole number from `0` to length − 1 | the character at that position, as a one-character string; positions count Unicode characters, not bytes |
| bytes | a whole number from `0` to length − 1 | the byte, as a number from 0 to 255 |
| record | a string | the field with that name |

There are no negative indices. The errors:

| Case | Error |
|---|---|
| an index outside the range, including any negative one | `index -1 is out of range, the length is 5` |
| a number with a fraction | `index must be a whole number, got 1.5` |
| not a number, on a list, string or bytes | `index must be a number, got string` |
| not a string, on a record | `record fields are named with strings, got number` |
| a name the record does not have | `record has no field 'b'` |
| any other target | `cannot index into number` |

```js
let word = "héllo"
let options = { "two words": 2 }
print(word[1], word[0] + word[4], [10, 20][1], options["two words"])
```

```output
é ho 20 2
```

```js
let word = "héllo"
print(word[-1])
```

```error
error[K401]: index -1 is out of range, the length is 5
 --> main.kp:2
  |
2 | print(word[-1])
  | ^^^^^^^^^^^^^^^
```

```js
let items = [1, 2]
print(items[1.5])
```

```error
error[K308]: index must be a whole number, got 1.5
 --> main.kp:2
  |
2 | print(items[1.5])
  | ^^^^^^^^^^^^^^^^^
```

### Slices

`target[start..end]` is the part of a list, a string or bytes from `start` up to but not including `end`, the same as `target.slice(start, end)`. `target[start..=end]` includes the item at `end`. Without a start it begins at the first item, and `start..` goes to the last one. As in [`slice`](stdlib/lists.md#slice), a negative position counts from the end, and one out of range stops there. A slice is a copy and cannot be assigned to.

```js
let items = [10, 20, 30, 40]
print(items[1..3], items[1..=3], items[2..], items[..2], items[-2..])
print("héllo"[1..3])
```

```output
[20, 30] [20, 30, 40] [30, 40] [10, 20] [30, 40]
él
```

## Fields

`target.name` reads a field of a record or a struct instance, a static method of a struct type, or a variant without values of an enum type. On a record, a missing field is `record has no field '<name>'`; on a struct, `<Struct> has no field '<name>'`, or `'<name>' is a method of <Struct>, call it like value.<name>(...)` when it names a method. On `none` it is `cannot read field '<name>' of none, use '?.<name>' if it might be none`, and on any other kind `cannot read field '<name>' of list`.

`target?.name` is `none` when `target` is `none`, and `target.name` otherwise. It guards only its own step: in `r?.a.b` with `r` being `none`, `r?.a` is `none` and `.b` then fails. Write `r?.a?.b` to guard both.

```js
let missing: any = none
print(missing?.a, missing?.a?.b)
```

```output
none none
```

```js
let missing: any = none
print(missing?.a.b)
```

```error
error[K209]: cannot read field 'b' of none, use '?.b' if it might be none
 --> main.kp:2
  |
2 | print(missing?.a.b)
  |                  ^
```

## `match`

```ebnf
match   = "match" expression "{" { arm [ "," ] } "}" ;
arm     = pattern "=>" ( block | expression ) ;
pattern = "_" | name | number | "-" number | string | "true" | "false" | "none" | variant ;
```

`match` evaluates its value once and tries the arms in order. The first arm whose pattern matches runs, and the others are skipped. Arms are separated by line breaks or commas.

| Pattern | Matches |
|---|---|
| `_` | anything, binding nothing |
| any other name, one that does not start with an uppercase letter, such as `n` or `_x` | anything, binding the value to that name inside the arm; it is a new name, not a comparison with an existing variable |
| a number, `-` number, string, `true`, `false`, `none` | a value equal to it; a value of another kind simply does not match |
| `Enum.Variant`, `Variant(a, b)` | an enum variant, described in Structs and enums |

An arm whose body is an expression gives that expression's value; an arm whose body is a block gives `none`. `match` is an expression and may be used wherever an expression may, inside a call, an operator, a list or an index target among them; as a statement on its own its value is dropped.

```js
fn describe(n: number) -> string {
    return match n {
        0 => "zero"
        -1 => "minus one"
        other => "the number ${other}"
    }
}

let shown = match true {
    true => "yes", false => "no"
}
match 2 {
    2 => print("two")
    _ => print("other")
}
print(describe(0), describe(-1), describe(7), shown)
```

```output
two
zero minus one the number 7 yes
```

```js
let n = 3
print(1 + match n {
    0 => 0
    _ => 10
}, [match n % 2 { 0 => "even", _ => "odd" }])
```

```output
11 ["odd"]
```

The checker requires a `match` to cover every value: a `_` or name arm, both `true` and `false` on a bool, or every variant on an enum. Otherwise it is `match on number needs a '_' arm for the other values`, `match on bool needs both true and false, or a '_' arm`, or `match on <Enum> is missing <Enum>.<Variant>`, reported on the `match` line. A literal pattern of another kind than the value's known type is `this match is on string, but the pattern is a number`, on the arm's line. When the value's type is `any` the checker cannot tell, and a value that no arm matches stops the program with `no match arm for <value>`:

```js
let hidden: any = 7
let name = match hidden {
    1 => "one"
    "a" => "a"
}
```

```error
error[K312]: no match arm for 7
 --> main.kp:2
  |
2 | let name = match hidden {
  | ^^^^^^^^^^^^^^^^^^^^^^^^^
```

## Holes

A `?` where an expression goes is a hole: code that is not written yet. It fits any type, so the rest of the program is checked around it, and `khipu check` lists each hole with what belongs there:

```js
fn divide(a: number, b: number) -> number
    requires b != 0
    ensures result <= a
{
    if a == 0 {
        return 0
    }
    ?
}

print(divide(0, 4))
```

```output
0
```

```text
hole: this should be number
 --> main.kp:8
  |
8 |     ?
  |     ^
  = divide requires b != 0
  = divide ensures result <= a
  = in scope: a: number, b: number
```

- **The type** is the one the place asks for: a parameter, a field, a `let` with a type, an assignment, a declared return type, a condition, an operator or the other side of `==`. Items of a list and arms of a `match` take it from the list or `match`, or else from an earlier item or arm. Where any value would do, as in `let x = ?`, the line is `this can be any type`.
- **The contracts** are those of the function around the hole, and for a hole that is an argument, the `requires` of the function called.
- **The names in scope** are those with a type that fits, nearest first, and the fields of structs in scope written as `self.width`. Functions are listed only where a function is needed.

A `?` that is a whole statement inside a function stands for the rest of its body, as `return ?` does, so the function is not told that it can reach its end.

Holes are not errors: `khipu check` exits with status 0 when they are all it finds, and the program runs until it reaches one:

```js
fn area(width: number, height: number) -> number {
    return width * ?
}
print(area(2, 3))
```

```error
error[K504]: reached a '?', which stands for code that is not written yet
 --> main.kp:2
  |
2 |     return width * ?
  |                    ^
  = in area(width = 2, height = 3), called on line 4
```

`khipu test` lists a test that reached a hole as waiting for it, `○ area, which needs the '?' on line 2`, not as a failure.
