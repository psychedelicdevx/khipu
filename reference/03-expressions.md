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
comparison = bitor { ( "<" | "<=" | ">" | ">=" ) bitor } ;
bitor      = bitxor { "|" bitxor } ;
bitxor     = bitand { "^" bitand } ;
bitand     = shift { "&" shift } ;
shift      = term { ( "<<" | ">>" ) term } ;
term       = factor { ( "+" | "-" ) factor } ;
factor     = unary { ( "*" | "/" | "%" ) unary } ;
unary      = ( "-" | "!" | "~" ) unary | postfix ;
postfix    = primary { "(" [ arguments ] ")" | "[" ( expression | slice ) "]" | "." name | "?." name } ;
primary    = number | string | "true" | "false" | "none" | name
           | "[" [ items ] "]" | "[" ( ":" | entries ) "]" | "{" [ fields ] "}" | Name "{" [ fields ] "}"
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
| 7 | `\|` | left |
| 8 | `^` | left |
| 9 | `&` | left |
| 10 | `<<` `>>` | left |
| 11 | `+` `-` | left |
| 12 | `*` `/` `%` | left |
| 13 | unary `-` `!` `~` | right |
| 14 | call `()`, index `[]`, field `.`, optional field `?.` | left |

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

A map literal is `[` entries separated by commas `]`, where each entry is `key: value`, and `[:]` is an empty map. Both sides are expressions, evaluated from left to right, so a name before the `:` is a variable and not the text of a key. A number, string or bool written twice as a key is the error `key "a" is listed twice`; for keys known only when the program runs the later value counts. What can be a key is in [Maps](stdlib/maps.md#keys).

```js
let name = "ann"
let ages = [name: 31, "bo": 20 + 5]
print(ages, [:])
```

```output
["ann": 31, "bo": 25] [:]
```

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

## Bit operations

These take whole numbers and work on their binary digits:

| Operator | Result |
|---|---|
| `a & b` | the bits that are set in both |
| `a \| b` | the bits that are set in at least one |
| `a ^ b` | the bits that are set in exactly one |
| `~a` | every bit turned round, which is `-a - 1` |
| `a << n` | the bits moved `n` places up, which is `a` times 2 to the power `n` |
| `a >> n` | the bits moved `n` places down, which is `a` divided by 2 to the power `n` and rounded down |

They bind tighter than comparison, unlike in C and JavaScript, so `flags & 4 == 4` asks what it seems to ask.

```js
let flags = 0b0101
flags |= 0b1000
print(flags, flags & 4 == 4, flags ^ 0b0001, ~flags, 1 << 10, -7 >> 1)
print((0xff8800 >> 8) & 0xff)
```

```output
13 true 12 -14 1024 -4
136
```

A number is a 64-bit float, and the whole numbers it holds without gaps have 53 bits and a sign. Bit operations use all of them: both sides and the result go from `-9007199254740992`, which is -2^53, to `9007199254740991`, and a negative number behaves as if it had set bits without end above it. Nothing is cut to 32 bits, because that would change a large number without a word. A program that wants 32 bits says so with `& 0xffffffff`, which also makes a negative number positive:

```js
fn next(seed: number) -> number {
    let x = seed
    x ^= (x << 13) & 0xffffffff
    x ^= x >> 17
    x ^= (x << 5) & 0xffffffff
    return x
}
print(next(1), next(next(1)), ~0 & 0xffffffff)
```

```output
270369 67634689 4294967295
```

What does not fit is an error, never a wrong number:

| Code | Error |
|---|---|
| `1.5 & 1` | `'&' needs whole numbers, got 1.5` |
| `(2).pow(60) \| 1` | `'\|' needs numbers from -9007199254740992 to 9007199254740991, got 1152921504606846976` |
| `1 << 54` | `'<<' shifts by 0 to 53 places, got 54` |
| `3 << 52` | `3 << 52 does not fit, '<<' gives numbers from -9007199254740992 to 9007199254740991` |
| `true & false` | `cannot use '&' on bool and bool` |

```js
print(3 << 52)
```

```error
error[K402]: 3 << 52 does not fit, '<<' gives numbers from -9007199254740992 to 9007199254740991
 --> main.kp:1
  |
1 | print(3 << 52)
  |       ^^^^^^^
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

`value?.name(args)` is `none` when `value` is `none`, without working out the arguments, and the call otherwise. When the type of `value` is `T?`, the result may be `none` too.

```js
fn first_word(text: string) -> string? {
    return text.split(" ").first()
}

print(first_word("one two")?.upper())
```

```output
ONE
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
| map | a key | the value of that key |

There are no negative indices. The errors:

| Case | Error |
|---|---|
| an index outside the range, including any negative one | `index -1 is out of range, the length is 5` |
| a number with a fraction | `index must be a whole number, got 1.5` |
| not a number, on a list, string or bytes | `index must be a number, got string` |
| not a string, on a record | `record fields are named with strings, got number` |
| a name the record does not have | `record has no field 'b'` |
| a key the map does not have | `the map has no key "b"` |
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
arm     = pattern [ "if" expression ] "=>" ( block | expression | "return" ... | "break" | "continue" ) ;
```

`match` evaluates its value once and tries the arms in order. The first arm whose pattern matches runs, and the others are skipped. Arms are separated by line breaks or commas.

| Pattern | Matches |
|---|---|
| `_` | anything, binding nothing |
| any other name, one that does not start with an uppercase letter, such as `n` or `_x` | anything, binding the value to that name inside the arm; it is a new name, not a comparison with an existing variable |
| a number, `-` number, string, `true`, `false`, `none` | a value equal to it; a value of another kind simply does not match |
| `1..10`, `1..=10` | a number from the first up to the last, without the last or with it; `1.5` is inside `1..10` |
| `Enum.Variant`, `Variant(p, q)` | an enum variant whose values match the patterns `p` and `q`, described in [Structs and enums](06-structs-and-enums.md#variant-patterns) |
| `Point { x, y: p }` | a `Point` whose field `y` matches `p`; `x` alone is short for `x: x` and binds the field to its name |
| `{ kind: "move", to }` | a record or a struct instance that has these fields, with values that match |
| `[]`, `[p, q]` | a list of exactly these items |
| `[p, ..rest]`, `[p, .., q]` | a list with at least these items; `rest` is a new list of the ones between, and `..` alone leaves them out |
| `p \| q` | what `p` or `q` matches; both sides bind the same names |

Patterns stand inside patterns, as deep as the value goes. Fields that a pattern does not name may hold anything. No name may be bound twice in one pattern.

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

```js
enum Shape {
    Circle(number)
    Rect(number, number)
}

fn read(value) -> string {
    return match value {
        Circle(0) | Rect(0, _) | Rect(_, 0) => "nothing to see"
        Circle(r) => "a circle of ${r}"
        { kind: "move", to: { x, y } } => "to ${x}, ${y}"
        [] => "an empty list"
        [first, ..rest] => "${first}, then ${rest.len()} more"
        0..18 => "a child"
        18..=120 => "an adult"
        _ => "something else"
    }
}

print(read(Shape.Rect(3, 0)), read(Shape.Circle(2)), sep(), read({ kind: "move", to: { x: 1, y: 2 } }))
print(read([7, 8, 9]), sep(), read(17.5), sep(), read(120), sep(), read("?"))

fn sep() -> string {
    return "/"
}
```

```output
nothing to see a circle of 2 / to 1, 2
7, then 2 more / a child / an adult / something else
```

### A condition on an arm

`pattern if condition => ...` runs the arm only when the pattern matches and the condition is `true`. The condition sees the names the pattern binds. When it is `false`, the next arms are tried.

```js
fn size(n: number) -> string {
    return match n {
        n if n < 0 => "negative"
        0 => "zero"
        n if n % 2 == 0 => "even"
        _ => "odd"
    }
}
print(size(-3), size(0), size(4), size(5))
```

```output
negative zero even odd
```

### Leaving from an arm

`return`, `break` and `continue` may follow `=>` without braces. Such an arm gives no value, so it does not count for the type of the `match`:

```js
fn double(n: number?) -> number {
    let known = match n { none => return 0, n => n }
    return known * 2
}
print(double(none), double(4))
```

```output
0 8
```

After an arm that takes `none`, a name in a later arm has the type without the `?`, as `n` does here.

### Every value has an arm

The checker requires the arms to cover every value of the type, at every depth. An arm with a condition does not count, since the condition may be false. What is left out is named on the `match` line: `match on Shape is missing Shape.Rect`, `match on list<number> is missing []`, `match on Door is missing Door { open: false }`. Numbers and strings have too many values to list, so there it is `match on number needs a '_' arm for the other values`, and on a bool `match on bool needs both true and false, or a '_' arm`.

An arm that can never run, because the arms above it take all its values, is an [error](10-error-codes.md#k316-an-arm-that-can-never-run) too. A `_` arm after arms that already cover everything is allowed.

The work the checker puts into this is limited. A `match` whose patterns make more than some hundred thousand combinations is `match on <type> needs a '_' arm for the rest, its patterns have too many cases to check one by one`; with a `_` or a name as its last arm it is accepted.

A pattern of another kind than the value's known type is an error on the arm's line, such as `this match is on string, but the pattern is a number`, or `the value here is number, but the pattern is a list` for a pattern inside another. When the value's type is `any` the checker cannot tell, and a value that no arm matches stops the program with `no match arm for <value>`:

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
