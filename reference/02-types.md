# 2. Types

Khipu has values at run time and types at check time. Every value has one of a fixed set of kinds (`src/value.rs`). Before any code runs, the type checker (`src/checker.rs`) reads the whole program and rejects it if the types it can see do not fit. Where it cannot see a type, it uses `any` and lets the program run; a wrong value is then caught by the operation that uses it, at run time.

## Values

| Kind | Written | What it is |
|---|---|---|
| number | `3`, `2.5` | a 64-bit IEEE 754 float; there is no integer kind |
| bool | `true`, `false` | |
| string | `"text"` | immutable Unicode text |
| none | `none` | the absence of a value |
| bytes | `"hi".to_bytes()` | an immutable byte string |
| list | `[1, 2]` | an ordered, growable sequence |
| map | `["ana": 31]` | values found by their keys, in the order the keys were added |
| set | `Set.from([1, 2])` | items held once each, in the order they were added |
| record | `{ name: "ana" }` | named fields fixed when the record is made |
| function | `fn(x) { ... }` | a function or a built-in |
| struct | `Point { x: 1 }` | an instance of a declared struct |
| struct type | `Point` | the struct itself, which holds its static methods |
| enum | `Shape.Circle(2)` | a variant of a declared enum, with its values |
| enum type | `Shape` | the enum itself |
| channel | `channel()` | a queue between tasks |

The names in the first column are the ones run-time errors use, as in `cannot use '+' on bool and bool`.

Lists, maps, sets, records and struct instances are shared by reference: binding one to a second name, passing it to a function or putting it in a list does not copy it, and a change through one name is seen through every other. Numbers, bools, strings, bytes and `none` cannot be changed in place, so sharing them is never visible. (Values sent over a channel are the exception; they are copied, as Tasks and channels describes.)

```js
struct Point {
    x: number
}

let a = [1]
let b = a
push(b, 2)
let r = { n: 1 }
let s = r
s.n = 2
let p = Point { x: 1 }
let q = p
q.x = 5
let t = "ab"
let u = t
u = u + "c"
print(a, r, p, t, u)
```

```output
[1, 2] {n: 2} Point { x: 5 } ab abc
```

A record has exactly the fields it was created with. Setting one of them changes it; setting any other name is a run-time error:

```js
let user: any = { name: "ana" }
user.age = 30
```

```error
error[K205]: record has no field 'age', fields can only be added when the record is created
 --> main.kp:2
  |
2 | user.age = 30
  |      ^^^
```

## How values print

`print` writes its arguments separated by one space and ends the line. String interpolation turns a value into text the same way.

- A string prints as its text. Inside a list, record, struct or enum it prints in double quotes, escaped the way Rust's `{:?}` escapes a string: `\n`, `\r`, `\t`, `\"` and `\\` as shown, `\0` for the zero character, every other control or non-printable character, and every combining mark such as U+0301, as `\u{...}` with its hexadecimal code, such as `\u{1}` and `\u{301}`, and everything else, including `'` and other non-ASCII letters, as itself.
- `none` prints `none`, and bools print `true` and `false`.
- A list prints as `[a, b]`, a map as `[key: value]` and `[:]` when it is empty, a set as `Set.from([a, b])`, a record as `{name: value}` in the order its fields were written, a struct as `Name { field: value }`, an enum value as `Enum.Variant` or `Enum.Variant(a, b)`.
- A function prints as `<fn name>`, where an anonymous function is `<fn anonymous>`; a struct type as `<struct Name>`, an enum type as `<enum Name>`, a channel as `<channel>`, and bytes as `<n bytes>`.
- A list, map, record or struct that contains itself prints `...` where it would repeat, and so does anything nested more than 200 levels deep.

```js
struct Point {
    x: number
}

enum Shape {
    Dot,
    Circle(number, string)
}

fn named() {
}

let items: list = ["a\nb", "say \"hi\"", 1, none, { k: "v" }]
push(items, items)
print("text", items)
print(Point { x: 1 }, Point, Shape.Dot, Shape.Circle(2, "red"), Shape)
print(named, fn() {
}, print, channel(), "hi".to_bytes())
```

```output
text ["a\nb", "say \"hi\"", 1, none, {k: "v"}, ...]
Point { x: 1 } <struct Point> Shape.Dot Shape.Circle(2, "red") <enum Shape>
<fn named> <fn anonymous> <fn print> <channel> <2 bytes>
```

### Numbers

A number that is whole and smaller than 10<sup>15</sup> in size prints as an integer with no decimal point. Any other number prints in the shortest decimal form that reads back as the same float, never in exponent notation. Negative zero prints `-0`; the results of `0 / 0` and of overflow print `NaN`, `inf` and `-inf`. Division by zero is not an error.

```js
print(3, 2.50, 0.1 + 0.2, 1 / 3, 1000000 * 1000000000 * 10, -0, 0 / 0, 1 / 0, -1 / 0)
```

```output
3 2.5 0.30000000000000004 0.3333333333333333 10000000000000000 -0 NaN inf -inf
```

Arithmetic follows IEEE 754: `%` is the remainder with the sign of the left side, so `-5 % 3` is `-2`; `NaN` is not equal to itself; `-0 == 0` is `true`.

```js
print(-5 % 3, 5.5 % 2, 0 / 0 == 0 / 0, -0 == 0)
```

```output
-2 1.5 false true
```

## Equality

`==` and `!=` compare by value, deeply:

- numbers, bools, strings and bytes by content;
- lists item by item, so they are equal when they have the same length and equal items in order;
- maps when they have the same keys with equal values, and sets when they have the same items, in any order;
- records field by field, in any order, with the same set of names;
- struct instances when they have the same struct name and equal fields, enum values when they have the same enum name, the same variant and equal values;
- channels only when they are the same channel;
- `none` equals only `none`, and comparing anything with `none` is allowed and gives `false`.

Comparing two values of different kinds directly is an error, not `false`. The checker rejects it when it can see both types; otherwise the comparison fails when it runs. Functions can never be compared directly: the checker rejects `f == g` when it can see that both are functions, and otherwise it fails at run time.

The error is only for the two values compared directly. Inside lists, records, struct instances and enum values, a pair of items that cannot be compared counts as not equal, so `[1] == ["a"]`, `[f] == [f]` for a function `f`, and `{ a: 1 } == { a: "1" }` are all `false`. The checker accepts any two lists whatever their item types, and it looks through `?`, so a `number?` may be compared with a `number`.

```js
print({ a: 1, b: 2 } == { b: 2, a: 1 }, [1, 2] == [1, 2], [1] == [1, 2], none == 0)
```

```output
true true false false
```

```js
fn f() {
}

let maybe: number? = 1
print([1] == ["a"], [f] == [f], { a: 1 } == { a: "1" }, maybe == 1)
```

```output
false false false true
```

```js
print(1 == "1")
```

```error
error[K305]: cannot use '==' on number and string
 --> main.kp:1
  |
1 | print(1 == "1")
  |         ^^
```

```js
fn a() {
}

fn b() {
}

print(a == b)
```

```error
error[K305]: cannot use '==' on function and function
 --> main.kp:7
  |
7 | print(a == b)
  |         ^^
```

Comparing two values that contain themselves stops after 200 levels with `cannot compare values nested more than 200 levels deep, does one contain itself?`. A value compared with itself is always equal, without looking inside.

## Static types

```ebnf
type     = base [ "?" ] ;
base     = "number" | "bool" | "string" | "any" | "record" | "bytes" | "channel" | "none"
         | ( "list" | "set" ) [ "<" type ">" ]
         | "map" [ "<" type "," type ">" ]
         | "fn" "(" [ type { "," type } ] ")" [ "->" type ]
         | name [ "<" type { "," type } ">" ] ;
```

| Type | Holds |
|---|---|
| `number`, `bool`, `string`, `bytes`, `channel` | a value of that kind |
| `none` | only `none` |
| `list<T>` | a list whose items are `T`; `list` alone is `list<any>` |
| `map<K, V>` | a map from keys `K` to values `V`; `map` alone is `map<any, any>` |
| `set<T>` | a set whose items are `T`; `set` alone is `set<any>` |
| `record` | any record; the checker does not track a record's fields |
| `fn(A, B) -> R` | a function taking `A` and `B` and returning `R`; without `-> R` it returns `none` |
| `T?` | a `T` or `none` |
| a struct or enum name | an instance of that struct, a value of that enum |
| `Pair<A, B>` | an instance of a struct, or a value of an enum, with type parameters; `Pair` alone is `Pair<any, any>` (see [Type parameters](06-structs-and-enums.md#type-parameters)) |
| a type parameter `T` | whatever the call binds `T` to (see [Generics](#generics)) |
| `any` | anything; the checker accepts every use of it |

`none?` is `none` and `any?` is `any`. `T??` is not a type: `??` is one token, and the parser stops at it. A name that is not a type parameter, struct or enum is the error `unknown type '<name>'`, and a token that cannot start a type is `expected a type, got <token>`, as in `let x: 5 = 1`, which is `expected a type, got '5'`.

```js
let point: Point = 1
```

```error
error[K203]: unknown type 'Point'
 --> main.kp:1
  |
1 | let point: Point = 1
  |            ^^^^^
```

Annotations are checked only by the checker. Nothing checks them again at run time, so a value that reaches an annotated name through `any` is not converted or rejected there:

```js
fn twice(n: number) -> number {
    return n
}

let hidden: any = "text"
print(twice(hidden))
```

```output
text
```

## When the checker runs

The checker reads the whole file before the first statement runs, including code that never runs and the bodies of `test` blocks and `example` clauses, which a plain run checks but does not run (see [Tests](05-functions-and-contracts.md#tests)). Struct and enum declarations in a block are known to the checker everywhere in that block. Every name bound at the top level of the file is known inside function bodies from the start of the file, since a function runs only when it is called; code outside every function may use a name only after the statement that binds it, as [Statements](04-statements.md#scope) shows.

```js
print("never printed")
if false {
    let x: number = "a"
}
```

```error
error[K301]: 'x' should be number, got string
 --> main.kp:3
  |
3 |     let x: number = "a"
  |         ^
```

A name that is bound nowhere is a check-time error, even in code that never runs:

```js
if false {
    print(undefined_name)
}
print("ran")
```

```error
error[K201]: 'undefined_name' is not defined
 --> main.kp:2
  |
2 |     print(undefined_name)
  |           ^^^^^^^^^^^^^^
```

## Inference

A name bound by `let` without an annotation gets the type of its value. Assigning a value of another type to it later is an error:

```js
let count = 0
count = "zero"
```

```error
error[K301]: 'count' should be number, got string
 --> main.kp:2
  |
2 | count = "zero"
  | ^^^^^
```

The rules for the type of a value:

- A literal has its own type; a template string is `string`.
- `let x = none` gives `x` the type `any`, not `none`, so it can be assigned anything later.
- A list literal whose items all have the same type `T` is `list<T>`. A list with items of different types, an empty list, and a list of `none`s are `list<any>`.
- A map literal is `map<K, V>` when its keys all have the type `K` and its values all have the type `V`, with `any` in place of either where they differ. `[:]` is `map<any, any>`. Where a map type is expected, a literal whose entries all fit it has that type.
- A record literal is `record`, and reading any field of a `record` gives `any`.
- A function's or method's parameters without an annotation are `any`. Its result without `-> T` is the type every `return` in its body gives, when they all give the same type and the body always ends in a `return` ([Results](#results)), and `any` otherwise. For a function bound with `fn` or `let name = fn`, code the checker reads before that statement, such as a function body above it, sees the result as `any`, and the same holds for a method and its `struct` statement.
- A call has the result type of the function; a call of an `any` value is `any`.
- `a ?? b` where `a` is `T?` and `b` fits `T` is `T`; where `a` is `T?` and `b` does not fit `T` it is `any`, with no error; where `a` is `none` it is the type of `b`; where `a` is `any` it is `any`; where `a` is any other type it is the type of `a`.

```js
let mixed = [1, "a"]
mixed[0] = true
let empty = []
push(empty, 1)
push(empty, "b")
let nothing = none
nothing = 5
print(mixed, empty, nothing)
```

```output
[true, "a"] [1, "b"] 5
```

```js
let numbers = [1, 2]
push(numbers, "three")
```

```error
error[K302]: argument 2 of 'push' should be number, got string
 --> main.kp:2
  |
2 | push(numbers, "three")
  | ^^^^
```

Setting an item of a typed list has its own message:

```js
let numbers = [1, 2]
numbers[0] = "one"
```

```error
error[K310]: cannot put string into list<number>
 --> main.kp:2
  |
2 | numbers[0] = "one"
  | ^^^^^^^^^^^^^^^^^^
```

## What fits where

A value of type `A` fits where `B` is expected when:

- either is `any`;
- they are the same type; a type parameter is the same only as itself (see [Generics](#generics));
- `B` is `T?` and `A` is `none`, `T`, or `S?` where `S` fits `T`;
- both are the same struct and their types fit each other both ways, as for lists, or both are the same enum and each type of `A` fits that of `B`;
- both are lists and their item types fit each other both ways, so `list<number>` and `list<string>` do not mix, but `list<any>` mixes with every list; maps and sets follow the same rule for their keys, values and items;
- both are functions with the same number of parameters, where each expected parameter type fits the actual one and the actual result fits the expected result.

`T?` does not fit where `T` is expected. The message then ends with `(it might be none, use ?? to give a fallback)`:

```js
fn find() -> number? {
    return 4
}

let n: number = find()
```

```error
error[K301]: 'n' should be number, got number? (it might be none, use ?? to give a fallback)
 --> main.kp:5
  |
5 | let n: number = find()
  |     ^
```

A function type without `->` returns `none`, so a function that returns a number does not fit it, while a function whose result is `any` does:

```js
let shout: fn(string) = fn(text: string) {
    print(text)
}
shout("hi")
let twice: fn(number) -> number = fn(n: number) -> number {
    return n * 2
}
print(twice(4))
```

```output
hi
8
```

```js
let f: fn(number) = fn(x: number) -> number {
    return x
}
```

```error
error[K301]: 'f' should be fn(number) -> none, got fn(number) -> number
 --> main.kp:2
  |
2 |     return x
  |     ^^^^^^^^
```

A function without `-> T` is compared by the result its returns give:

```js
let f: fn() -> number = fn() {
    return "s"
}
```

```error
error[K301]: 'f' should be fn() -> number, got fn() -> string
 --> main.kp:2
  |
2 |     return "s"
  |     ^^^^^^^^^^
```

In both examples the error is reported on line 2, not on the `let`: when the value is a function written over several lines, the checker reports a mismatch on the last line of that function it checked.

## Optional types

A value of type `T?` must be handled before it is used as a `T`. Until [a check](#after-a-check-for-none) has ruled `none` out, the checker rejects every direct use:

| Use of a `T?` | Error |
|---|---|
| `x.field` | `cannot read field 'field' of a value that might be none, use '?.field'` |
| `x[i]` | `cannot index into a value that might be none` |
| `x + 1` and every other operator except `==` and `!=` | `cannot use '+' on number? and number` |
| passing it where `T` is expected | `argument 1 of 'f' should be number, got number? (it might be none, use ?? to give a fallback)` |

`x ?? fallback` gives `x` unless it is `none`, and `fallback` otherwise. `x?.field` gives `none` when `x` is `none` and the field otherwise, and `x?.method()` calls a method in the same way. Its type is `T?` when `x` is optional and the field is `T`; the field's own type when `x` is a struct that is not optional; and `any` when `x` is a `record`, `any`, `none` or a type parameter. Comparing a `T?` with `==` or `!=` needs no handling. A field read on a value of type `none` is `cannot read field 'name' of none, use '?.name' if it might be none`.

```js
struct Point {
    x: number
}

let maybe: number? = none
let either = maybe ?? "text"
either = true
let point = Point { x: 1 }
let x: number = point?.x
print(either, x, maybe == 1)
```

```output
true 1 false
```

```js
fn find(id: number) -> record? {
    if id == 1 {
        return { name: "ana" }
    }
    return none
}

print(find(1)?.name, find(2)?.name, find(2)?.name ?? "nobody")
```

```output
ana none nobody
```

```js
let user: record? = none
print(user.name)
```

```error
error[K209]: cannot read field 'name' of a value that might be none, use '?.name'
 --> main.kp:2
  |
2 | print(user.name)
  |            ^^^^
```

### After a check for `none`

Where a check has ruled `none` out, a variable of type `T?` has the type `T`. The check is `x != none` or `x == none`, either way round, alone or inside `!`, `&&` and `||`.

| Written | `x` is a `T` |
|---|---|
| `if x != none { ... }` | in the block |
| `if x == none { ... } else { ... }` | in the `else` block |
| `if x == none { return }` | in the rest of the block the `if` is in |
| `x != none && ...`, `x == none \|\| ...` | to the right of the operator |
| `while x != none { ... }` | in the body, until it assigns `x` |
| `while x == none { ... }` | after the loop, if it is one at every `break` too |
| `requires x != none` | in the function |
| `assert(x != none)` | after it |
| `x = value`, where the value is a `T` | after it |

With `&&`, everything it joins holds in the block of the `if`; with `||`, everything it joins is ruled out in the `else` and after a block that leaves. So `if a == none || b == none { return }` settles both, and `if a == none && b == none { return }` neither.

A block leaves when it has a `return`, `break`, `continue` or `Process.exit(...)` of its own, a `?`, a `while true` without a `break`, or an `if` with an `else` or a `match` of which every branch leaves. When a block does not leave, the variable is a `T` after the `if` only if it is one at the end of both branches, as in `if x == none { x = 1 }`.

```js
struct User {
    name: string
    boss: User?
}

fn top(user: User?) -> string {
    if user == none {
        return "nobody"
    }
    let at = user
    while at.boss != none {
        let boss = at.boss
        if boss == none {
            break
        }
        at = boss
    }
    return at.name
}

let ada = User { name: "Ada", boss: none }
print(top(User { name: "Alan", boss: ada }), top(none))
```

```output
Ada nobody
```

The variable is a `T?` again:

- after an assignment of a value that is a `T?`, `none` or `any`. When a turn of a loop can end that way, it is a `T?` from the start of the loop;
- in a function written after the check, unless the variable is never assigned after its `let`. The function may run later, when the variable has changed. In the methods of a struct it is always a `T?`.

It stays a `T?` whatever is checked:

- when another function assigns the variable: a function or a task made inside the one that declares it, or, for a variable of the file, any function in the file. Such a function can run between the check and the use;
- when the check is in a function and the variable is from outside it and is assigned anywhere after its `let`;
- for a field or an item, such as `at.boss` above, since the same record can be changed through another name.

In all three, put the value in a variable of its own and check that one, as `boss` does above.

```js
let best: number? = 3

fn reset() {
    best = none
}

if best != none {
    reset()
    print(best + 1)
}
```

```error
error[K305]: cannot use '+' on number? and number
 --> main.kp:9
  |
9 |     print(best + 1)
  |                ^
```

## Names for types

```ebnf
typename = "type" Name "=" type ;
```

`type` gives a type a name. The name means the same type, so a value of one fits the other; errors, `khipu holes` and editors show the name.

```js
type Handler = fn(string) -> string
type Routes = list<Handler>

fn first(routes: Routes) -> Handler? {
    if routes.len() == 0 {
        return none
    }
    return routes[0]
}
let missing: Handler = fn(path) { return "nothing at " + path }
let handler = first([]) ?? missing
print(handler("/"))
```

```output
nothing at /
```

It stands at the top level of a file, before or after the lines that use it, starts with a capital letter and has no type parameters. Other files import it like a struct: `import { Handler } from "routes.kp"`. The name is not a value:

| Case | Error |
|---|---|
| `print(Handler)` | `'Handler' is a type, not a value` |
| `type A = list<A>` | `the type 'A' is made of itself` |
| `type handler = number` | `type names start with a capital letter, so 'handler' cannot be one` |
| `type A = number` inside a block | `a type name can only be written at the top level of a file` |

## Results

A function with a declared result type must return a value that fits it on every `return`; a bare `return` returns `none`. If the result is anything but `any`, `none` or optional, the function must also end in a `return`. The checker decides this from the shape of the body alone: the body ends in `return`, or in `if true { ... }` without `else` whose block ends in a `return`, or in an `if` with an `else` whose branches both end in a `return`, or in a `match` statement whose arms are all blocks that end in a `return`, or in a `while true` loop with no `break` of its own.

```js
fn sign(n: number) -> string {
    if n < 0 {
        return "negative"
    } else {
        return "not negative"
    }
}

print(sign(-2))
```

```output
negative
```

```js
fn first(items: list<number>) -> number {
    while true {
        if len(items) > 0 {
            break
        }
        return 0
    }
}
```

```error
error[K303]: 'first' should return number, but can reach the end without returning
 --> main.kp:6
  |
6 |         return 0
  |         ^^^^^^^^
```

A function without a declared result, or with an optional one, returns `none` when it reaches the end.

## Generics

A function or method can name type parameters in angle brackets after its name: `fn first<T>(items: list<T>) -> T?`. At each call, the checker binds every parameter to the type of the first argument that mentions it, then checks the remaining arguments and the result with that binding. A parameter that no argument binds is `any`. An argument of type `any` binds the parameter to `any`, after which every later argument fits it.

```js
fn second<T>(a: T, b: T) -> T {
    return b
}

let hidden: any = "x"
print(second(hidden, 2), second(1, hidden))
```

```output
2 x
```

```js
fn first<T>(items: list<T>) -> T? {
    if items.len() == 0 {
        return none
    }
    return items[0]
}

let n: number = first([1, 2]) ?? 0
let s: string = first(["a"]) ?? ""
print(n, s)
```

```output
1 a
```

```js
fn pair<T>(a: T, b: T) -> list<T> {
    return [a, b]
}

print(pair(1, "x"))
```

```error
error[K302]: argument 2 of 'pair' should be number, got string
 --> main.kp:5
  |
5 | print(pair(1, "x"))
  |       ^^^^
```

Inside the function's body a type parameter is a type of its own: a value of type `T` fits only `T`, `T?` and `any`, and only a value of type `T` or `any` fits `T`.

```js
fn first<T>(items: list<T>) -> T {
    let s: string = items[0]
    return s
}
```

```error
error[K301]: 's' should be string, got T
 --> main.kp:2
  |
2 |     let s: string = items[0]
  |         ^
```

Operators, conditions, indexing, fields and calls on a value of type `T` are left to run time, as for `any`. The body is checked once, not once per binding, so an operation that does not work for every type is caught only when it runs:

```js
fn add<T>(a: T, b: T) -> T {
    return a + b
}

print(add(1, 2), add("a", "b"))
```

```output
3 ab
```

```js
fn add<T>(a: T, b: T) -> T {
    return a + b
}

print(add(true, false))
```

```error
error[K305]: cannot use '+' on bool and bool
 --> main.kp:2
  |
2 |     return a + b
  |              ^
  = in add(a = true, b = false), called on line 5
```

## Checks on bool and number operations

Conditions and the logical operators need a `bool`; Khipu has no truthiness. Arithmetic and ordering need numbers, and `+` also joins two strings. The checker reports each of these when it can see the type, and the same operation fails at run time with the same words when it could not:

| Code | Error |
|---|---|
| `if 1 { }` | `if needs true or false, got number` (also `while`, `requires` and `ensures`) |
| `!1` | `'!' needs true or false, got number` |
| `1 && true` | `'&&' needs true or false, got number` (also `\|\|`) |
| `-"a"` | `'-' needs a number, got string` |
| `"a" + 1` | `cannot use '+' on string and number, use "${...}" to put values inside a string` |
| `true < 1` | `cannot use '<' on bool and number` |
| `5(1)` | `number is not a function` |
| `for k in { a: 1 } { }` | `for needs a list or a string, got record, try 'for key in keys(record)'` |
| `for i, x in 5 { }` | `for needs a list, a string or a record, got number` |
| `0.."a"` | `a range needs numbers, got string` |

```js
if 1 {
    print("one")
}
```

```error
error[K306]: if needs true or false, got number
 --> main.kp:1
  |
1 | if 1 {
  | ^^^^^^
```
