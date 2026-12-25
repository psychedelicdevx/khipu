# 10. Error codes

Every error in a program has a code, printed as `error[K201]: ...` and given as `code` in [JSON](09-errors.md#as-json). The message may be worded better in a later version; the code keeps its meaning, and a code that is no longer used is not given to something else. A tool should act on the code, not on the words.

`khipu explain K201` prints the section below for one code, and `khipu explain` lists them all. Each section has a program that is wrong and the same program put right.

The first digit says what kind of error it is: 1 the text of the program, 2 names, 3 types, 4 values, 5 contracts and tests, 6 tasks, 7 modules, 8 files and the system, 9 servers, databases and the rest of the network. Most errors of the groups 2 and 3 are found before the program runs, and the same ones are found while it runs where a value has the type `any`. `error:` without a code is a command that could not be carried out, such as a file that is not there.

## The text of the program

### K101: a character, number or escape that Khipu does not have

The program holds something that is not a token of the language: a sign or a quote from another language, a number that is not written as one, such as `1.2.3`, `1__0` or `0b12`, an unknown `\` escape, or [text over several lines](01-lexical-structure.md#text-over-several-lines) whose lines do not start like its last one.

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

Right:

```js
let total = 1
print(total)
```

### K102: something is opened and never closed

A bracket, a brace, a string or a declaration has no end, so the file stops in the middle of it.

```js
fn double(n: number) -> number {
    return n * 2
```

```error
error[K102]: expected '}', got end of input
 --> main.kp:2
  |
2 |     return n * 2
  |                 ^
```

Right:

```js
fn double(n: number) -> number {
    return n * 2
}
```

### K103: a word or sign in the wrong place

The parser needed something else here. The message says what it needed and what it found.

```js
let total 5
```

```error
error[K103]: expected '=', got '5'
 --> main.kp:1
  |
1 | let total 5
  |           ^
```

Right:

```js
let total = 5
```

### K104: something that is not a pattern

An arm of a `match` starts with a pattern: a value to compare with, a range, a variant, fields in `{ }`, items in `[ ]`, a name or `_`. A `let` and a `for` take only names, fields and items, because a value that does not fit has nowhere to go.

```js
let n = 3
let size = match n {
    (1) => "one"
    _ => "other"
}
```

```error
error[K104]: expected a pattern, got '('
 --> main.kp:3
  |
3 |     (1) => "one"
  |     ^
```

Right:

```js
let n = 3
let size = match n {
    3 => "three"
    _ => "other"
}
```

### K105: a statement where it cannot stand

`return` belongs in a function, `break` and `continue` in a loop, and `test`, `before`, `after`, `example` and `type` at the top level.

```js
let n = 3
if n > 2 {
    break
}
```

```error
error[K105]: 'break' can only be used inside a loop
 --> main.kp:3
  |
3 |     break
  |     ^^^^^
```

Right:

```js
for n in range(5) {
    if n > 2 {
        break
    }
}
```

### K106: the same name twice in one list

Parameters, fields, methods and variants each need their own name, and the keys of a map literal are each written once.

```js
struct Point {
    x: number,
    x: number
}
```

```error
error[K106]: field 'x' is listed twice
 --> main.kp:3
  |
3 |     x: number
  |     ^
```

Right:

```js
struct Point {
    x: number,
    y: number
}
```

### K107: something that cannot be assigned to

Only a name, an item such as `xs[0]` or a field such as `p.x` can stand to the left of `=`, `+=` and the like. To compare, use `==`.

```js
let a = 1
a + 1 = 2
```

```error
error[K107]: only a name, a list item or a field can be assigned to
 --> main.kp:2
  |
2 | a + 1 = 2
  | ^^^^^^^^^
```

Right:

```js
let a = 1
a = a + 1
```

### K108: a struct or type name that starts with a small letter

A capital letter is how `Point { x: 1 }` is told apart from a block. Names given with `type` follow the same rule.

```js
struct point {
    x: number
}
```

```error
error[K108]: struct names start with a capital letter, so 'point' cannot be one
 --> main.kp:1
  |
1 | struct point {
  |        ^^^^^
```

Right:

```js
struct Point {
    x: number
}
```

### K109: code nested too deeply

Expressions, blocks and types can be nested 200 levels deep, and one expression can be a chain of close to 6000 operators, calls or fields, as one `if` can of `else if`. Only generated code gets there: give the inner parts names, or build the value in a loop.

### K110: a wrong arm in a select

Every arm of a `select` starts with `receive(channel)`, with or without a name for the value.

```js
let jobs = channel()
select {
    jobs => print("a job")
}
```

```error
error[K110]: expected receive(channel) at the start of a select arm, got 'jobs'
 --> main.kp:3
  |
3 |     jobs => print("a job")
  |     ^^^^
```

Right:

```js
let jobs = channel()
spawn(fn() {
    send(jobs, 1)
})
select {
    job = receive(jobs) => print(job)
}
```

### K111: a default or a named argument in the wrong place

Parameters with a default come last, and so do arguments with a name. A default can use only the parameters before its own, and the default of a struct's field is a plain value.

```js
fn connect(port: number = 5432, host: string) {
    print(host, port)
}
```

```error
error[K111]: 'host' needs a default, because 'port' before it has one
 --> main.kp:1
  |
1 | fn connect(port: number = 5432, host: string) {
  |                                 ^^^^
```

Right:

```js
fn connect(host: string, port: number = 5432) {
    print(host, port)
}
```

## Names

### K201: a name that is not defined

No `let`, `fn`, parameter or import in reach has this name: it is misspelled, defined inside another block, or never given its first value with `let`.

```js
total = 5
print(total)
```

```error
error[K201]: 'total' is not defined, use 'let total = ...' first
 --> main.kp:1
  |
1 | total = 5
  | ^^^^^
```

Right:

```js
let total = 5
print(total)
```

### K202: a name used before its line

At the top level a program runs from the top down, so a value exists only after its `let`. Functions can be called from anywhere.

```js
print(limit)
let limit = 10
```

```error
error[K202]: 'limit' is not defined until line 2
 --> main.kp:1
  |
1 | print(limit)
  |       ^^^^^
```

Right:

```js
let limit = 10
print(limit)
```

### K203: a type that does not exist

A type is `number`, `string`, `bool`, `none`, `any`, `bytes`, `record`, `channel`, `list<...>`, a function type, or the name of a struct or enum in this file or [imported in braces](07-modules-and-packages.md#types-from-another-file) from another.

```js
fn half(n: int) -> int {
    return n / 2
}
```

```error
error[K203]: unknown type 'int'
 --> main.kp:1
  |
1 | fn half(n: int) -> int {
  |            ^^^
```

Right:

```js
fn half(n: number) -> number {
    return n / 2
}
```

### K204: a field and a method with one name

`value.name` could mean either of them.

```js
struct Box {
    size: number,

    fn size(self) -> number {
        return 1
    }
}
```

```error
error[K204]: Box has both a field and a method called 'size'
 --> main.kp:1
  |
1 | struct Box {
  | ^^^^^^^^^^^^
```

Right:

```js
struct Box {
    side: number,

    fn size(self) -> number {
        return self.side * self.side
    }
}
```

### K205: a field that is not there

The struct or record has no field with this name. A record gets all its fields when it is created.

```js
struct Point {
    x: number,
    y: number
}
let p = Point { x: 1, y: 2 }
print(p.z)
```

```error
error[K205]: Point has no field 'z'
 --> main.kp:6
  |
6 | print(p.z)
  |         ^
```

Right:

```js
struct Point {
    x: number,
    y: number
}
let p = Point { x: 1, y: 2 }
print(p.y)
```

### K206: a method that is not there

`khipu api string` lists the methods of strings, and `khipu api list` and `khipu api number` those of lists and numbers.

```js
print("abc".reverse_all())
```

```error
error[K206]: string has no method 'reverse_all'
 --> main.kp:1
  |
1 | print("abc".reverse_all())
  |             ^^^^^^^^^^^
```

Right:

```js
print("abc".upper())
```

### K207: a variant that is not there

The enum does not list this variant.

```js
enum Light {
    Red,
    Green
}
let now = Light.Blue
```

```error
error[K207]: Light has no variant 'Blue'
 --> main.kp:5
  |
5 | let now = Light.Blue
  |                 ^^^^
```

Right:

```js
enum Light {
    Red,
    Green
}
let now = Light.Green
```

### K208: a method used the wrong way

A method with `self` is called on a value, one without `self` on the struct, and both need `(...)`.

```js
struct Point {
    x: number,

    fn origin() -> Point {
        return Point { x: 0 }
    }
}
let p = Point { x: 1 }
print(p.origin())
```

```error
error[K208]: Point.origin has no 'self', call it as Point.origin(...)
 --> main.kp:9
  |
9 | print(p.origin())
  | ^^^^^^^^^^^^^^^^^
```

Right:

```js
struct Point {
    x: number,

    fn origin() -> Point {
        return Point { x: 0 }
    }
}
print(Point.origin())
```

### K209: reading from a value that might be none

A value of a type such as `string?` can be `none`, which has no fields and no items. `?.` gives `none` instead of an error, and `??` a value to use in its place.

```js
struct User {
    name: string
}
fn greet(user: User?) -> string {
    return user.name
}
```

```error
error[K209]: cannot read field 'name' of a value that might be none, use '?.name'
 --> main.kp:5
  |
5 |     return user.name
  |                 ^^^^
```

Right:

```js
struct User {
    name: string
}
fn greet(user: User?) -> string {
    return user?.name ?? "stranger"
}
```

A check that leaves works as well: after `if user == none { return "stranger" }`, `user.name` is fine. [When a check counts](02-types.md#after-a-check-for-none) is in the page on types.

### K210: reading or setting a field of something without fields

Only structs and records have fields.

```js
let n = 5
print(n.size)
```

```error
error[K210]: cannot read field 'size' of number
 --> main.kp:2
  |
2 | print(n.size)
  |         ^^^^
```

Right:

```js
let box = { size: 5 }
print(box.size)
```

### K211: a field left out

A struct is created with all its fields, except those whose type ends in `?`.

```js
struct Point {
    x: number,
    y: number
}
let p = Point { x: 1 }
```

```error
error[K211]: Point is missing field 'y'
 --> main.kp:5
  |
5 | let p = Point { x: 1 }
  | ^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
struct Point {
    x: number,
    y: number
}
let p = Point { x: 1, y: 0 }
```

### K212: a function that uses something its signature does not say

A function that reads a file, or calls one that does, says so with [`uses`](05-functions-and-contracts.md#uses). This is checked in a file where at least one function has a `uses`.

```js
fn load(path: string) -> string uses File {
    return File.read(path)
}

fn count(path: string) -> number {
    return load(path).lines().len()
}
```

```error
error[K212]: 'load' uses File, so the signature of count should say 'uses File'
 --> main.kp:6
  |
6 |     return load(path).lines().len()
  |            ^^^^
```

Right:

```js
fn load(path: string) -> string uses File {
    return File.read(path)
}

fn count(path: string) -> number uses File {
    return load(path).lines().len()
}
```

### K213: a `uses` of something that does not exist

The things a function can use are `File`, `Http`, `Process`, `Database`, `Redis`, `Time` and `Net`; `uses none` says that it uses none of them.

```js
fn load(path: string) -> string uses Files {
    return File.read(path)
}
```

```error
error[K213]: unknown effect 'Files', a function can use File, Http, Process, Database, Redis, Time, Net or none
 --> main.kp:1
  |
1 | fn load(path: string) -> string uses Files {
  |                                      ^^^^^
```

Right:

```js
fn load(path: string) -> string uses File {
    return File.read(path)
}
```

### K214: an argument whose name does not fit

An argument by name has the name of a parameter that has no value yet, and every parameter without a default gets one. Built-in functions such as `print` have no names for their parameters.

```js
fn connect(host: string, port: number = 5432) {
    print(host, port)
}
connect("db", prot: 1)
```

```error
error[K214]: connect has no parameter 'prot'
 --> main.kp:4
  |
4 | connect("db", prot: 1)
  |               ^^^^
```

Right:

```js
fn connect(host: string, port: number = 5432) {
    print(host, port)
}
connect("db", port: 1)
```

## Types

### K301: a value of another type than its name says

A name, once it has a type, keeps it.

```js
let count: number = "5"
```

```error
error[K301]: 'count' should be number, got string
 --> main.kp:1
  |
1 | let count: number = "5"
  |     ^^^^^
```

Right:

```js
let count: number = "5".to_number() ?? 0
```

### K302: an argument of the wrong type

The parameter's type is in the function's signature; `khipu api` prints those of the standard library.

```js
fn half(n: number) -> number {
    return n / 2
}
print(half("8"))
```

```error
error[K302]: argument 1 of 'half' should be number, got string
 --> main.kp:4
  |
4 | print(half("8"))
  |       ^^^^
```

Right:

```js
fn half(n: number) -> number {
    return n / 2
}
print(half(8))
```

### K303: a function that does not return what it says

A `return` gives another type, or some way through the function has no `return`.

```js
fn sign(n: number) -> string {
    if n < 0 {
        return "minus"
    }
}
```

```error
error[K303]: 'sign' should return string, but can reach the end without returning
 --> main.kp:3
  |
3 |         return "minus"
  |         ^^^^^^^^^^^^^^
```

Right:

```js
fn sign(n: number) -> string {
    if n < 0 {
        return "minus"
    }
    return "plus"
}
```

### K304: the wrong number of arguments

A call gives a value for every parameter without a default.

```js
fn area(width: number, height: number) -> number {
    return width * height
}
print(area(3))
```

```error
error[K304]: area expects 2 arguments, got 1
 --> main.kp:4
  |
4 | print(area(3))
  | ^^^^^^^^^^^^^^
```

Right:

```js
fn area(width: number, height: number) -> number {
    return width * height
}
print(area(3, 1))
```

### K305: an operator on types it does not take

Arithmetic is for numbers, `+` also joins two strings, and `==` compares values of one type. To put a value inside a string, write `"${value}"`.

```js
let age = 30
print("age: " + age)
```

```error
error[K305]: cannot use '+' on string and number, use "${...}" to put values inside a string
 --> main.kp:2
  |
2 | print("age: " + age)
  |               ^
```

Right:

```js
let age = 30
print("age: ${age}")
```

### K306: a condition that is not true or false

`if`, `while`, `&&`, `||`, `!`, `requires` and `ensures` need a `bool`. A number or a string does not count as one.

```js
let names = ["ana"]
if len(names) {
    print("some")
}
```

```error
error[K306]: if needs true or false, got number
 --> main.kp:2
  |
2 | if len(names) {
  | ^^^^^^^^^^^^^^^
```

Right:

```js
let names = ["ana"]
if len(names) > 0 {
    print("some")
}
```

### K307: a loop over something that has no items

`for` goes through a list or a string. `0..n` is the list of numbers below `n`, and `keys(record)` the list of a record's field names. With two names, `for name, value in record` goes through the fields too.

```js
let ages = { ana: 30, ben: 25 }
for name in ages {
    print(name)
}
```

```error
error[K307]: for needs a list or a string, got record, try 'for key in keys(record)'
 --> main.kp:2
  |
2 | for name in ages {
  | ^^^^^^^^^^^^^^^^^^
```

Right:

```js
let ages = { ana: 30, ben: 25 }
for name in keys(ages) {
    print(name)
}
```

### K308: an index of the wrong kind

Lists, strings and bytes take a whole number, records a string, maps a key of their own type, and nothing else has items. An item of a string cannot be assigned. The keys of maps and the items of sets are numbers, strings, bools and enum variants, and `NaN` is not one of them ([Maps](stdlib/maps.md#keys)).

```js
let xs = [10, 20]
print(xs["0"])
```

```error
error[K308]: index must be a number, got string
 --> main.kp:2
  |
2 | print(xs["0"])
  | ^^^^^^^^^^^^^^
```

Right:

```js
let xs = [10, 20]
print(xs[0])
```

### K309: calling something that is not a function

The value before `(` is not a function, often because a `let` took over the function's name.

```js
let size = 3
print(size())
```

```error
error[K309]: number is not a function
 --> main.kp:2
  |
2 | print(size())
  | ^^^^^^^^^^^^^
```

Right:

```js
let size = 3
print(size)
```

### K310: an item of another type than the list holds

A `list<number>` holds only numbers.

```js
let xs = [1, 2]
xs[0] = "one"
```

```error
error[K310]: cannot put string into list<number>
 --> main.kp:2
  |
2 | xs[0] = "one"
  | ^^^^^^^^^^^^^
```

Right:

```js
let xs = [1, 2]
xs[0] = 1
```

### K311: a pattern that does not fit the value

A pattern is of the type the `match` is on, and names as many values as the variant holds. A `let` that takes a list apart names as many items as the list has, or ends with `..`.

```js
enum Shape {
    Circle(number),
    Rect(number, number)
}
let shape = Shape.Rect(2, 3)
let area = match shape {
    Shape.Circle(r) => r * r * 3
    Shape.Rect(w) => w
}
```

```error
error[K311]: Shape.Rect holds 2 values, but the pattern names 1
 --> main.kp:8
  |
8 |     Shape.Rect(w) => w
  |     ^^^^^^^^^^^^^^^^^^
```

Right:

```js
enum Shape {
    Circle(number),
    Rect(number, number)
}
let shape = Shape.Rect(2, 3)
let area = match shape {
    Shape.Circle(r) => r * r * 3
    Shape.Rect(w, h) => w * h
}
```

### K312: a match that leaves values out

A `match` has an arm for every variant, for both `true` and `false`, or a `_` arm for the rest.

```js
enum Light {
    Red,
    Green
}
let now = Light.Green
let go = match now {
    Light.Red => false
}
```

```error
error[K312]: match on Light is missing Light.Green
 --> main.kp:6
  |
6 | let go = match now {
  | ^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
enum Light {
    Red,
    Green
}
let now = Light.Green
let go = match now {
    Light.Red => false
    Light.Green => true
}
```

### K313: a variant without the values it holds

A variant that holds values is written with them.

```js
enum Shape {
    Circle(number)
}
let shape = Shape.Circle
```

```error
error[K313]: Shape.Circle holds 1 value, write Shape.Circle(...)
 --> main.kp:4
  |
4 | let shape = Shape.Circle
  | ^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
enum Shape {
    Circle(number)
}
let shape = Shape.Circle(2)
```

## Values

### K314: a cost that is not made of sizes

`costs` takes numbers, parameters that are numbers, the `len` of lists and strings, and `log`, added and multiplied.

```js
fn total(xs: list<number>) -> number
    costs xs
{
    return xs.sum()
}
```

```error
error[K314]: costs needs a number, got list<number>
 --> main.kp:2
  |
2 |     costs xs
  |     ^^^^^^^^
```

Right:

```js
fn total(xs: list<number>) -> number
    costs len(xs)
{
    return xs.sum()
}
```

### K315: a range that cannot be counted

A range goes from one whole number to another, by a whole number other than 0. `xs[a..b]` needs numbers too.

```js
let last = "10"
for n in 0..last {
    print(n)
}
```

```error
error[K315]: a range needs numbers, got string
 --> main.kp:2
  |
2 | for n in 0..last {
  | ^^^^^^^^^^^^^^^^^^
```

Right:

```js
let last = 10
for n in 0..last {
    print(n)
}
```

### K316: an arm that can never run

The arms are tried in order, so an arm after others that take all its values is never reached. It is often in the wrong place.

```js
let n = 7
let size = match n {
    0..100 => "small"
    7 => "seven"
    _ => "big"
}
```

```error
error[K316]: this arm can never be reached, the arms above it take every value it matches
 --> main.kp:4
  |
4 |     7 => "seven"
  |     ^^^^^^^^^^^^
```

Right:

```js
let n = 7
let size = match n {
    7 => "seven"
    0..100 => "small"
    _ => "big"
}
```

An `if let` or `while let` whose pattern always fits is the same mistake: `this pattern takes every value, so there is nothing to test, use a plain 'let'`.

### K317: the wrong number of types

A struct or enum with type parameters takes one type for each, in the order of its declaration. Without any, as in `Pair`, each is `any`.

```js
struct Pair<A, B> {
    a: A
    b: B
}
fn total(p: Pair<number>) -> number {
    return p.a + p.b
}
```

```error
error[K317]: 'Pair<A, B>' expects 2 types, got 1
 --> main.kp:5
  |
5 | fn total(p: Pair<number>) -> number {
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
struct Pair<A, B> {
    a: A
    b: B
}
fn total(p: Pair<number, number>) -> number {
    return p.a + p.b
}
```

### K401: an index outside the list, or a key the map does not have

The first item is at 0, so the last is at the length minus 1. For a key that may be missing, `m.get(key)` gives `none` where `m[key]` stops.

```js
let xs = [10, 20]
print(xs[2])
```

```error
error[K401]: index 2 is out of range, the length is 2
 --> main.kp:2
  |
2 | print(xs[2])
  | ^^^^^^^^^^^^
```

Right:

```js
let xs = [10, 20]
print(xs[len(xs) - 1])
```

### K402: a value that a built-in function cannot take

The type or the value of an argument is not one the function can work with. A [bit operation](03-expressions.md#bit-operations) on a fraction, or on or into a number too large for it, is this error too.

```js
print((-4).sqrt())
```

```error
error[K402]: sqrt needs a number of 0 or more, got -4
 --> main.kp:1
  |
1 | print((-4).sqrt())
  | ^^^^^^^^^^^^^^^^^^
```

Right:

```js
print((4).sqrt())
```

### K403: too much recursion

A function called itself, directly or through others, without an end. It needs a case that returns without the call.

```js
fn count(n: number) -> number {
    return 1 + count(n - 1)
}
print(count(3))
```

```error
error[K403]: too much recursion: more than 10000 calls deep
 --> main.kp:2
  |
2 |     return 1 + count(n - 1)
  |     ^^^^^^^^^^^^^^^^^^^^^^^
  = in count(n = -9995), called on line 2, after 9997 more calls to count from line 2
  = in count(n = 3), called on line 4
```

Right:

```js
fn count(n: number) -> number {
    if n == 0 {
        return 0
    }
    return 1 + count(n - 1)
}
print(count(3))
```

### K404: a value nested too deeply

Comparing a value or writing it as JSON goes through everything inside it. Nested this deep, it most likely contains itself.

```js
let loop: any = { next: none }
loop.next = loop
print(Json.stringify(loop))
```

```error
error[K404]: cannot write values nested more than 200 levels deep as JSON, does one contain itself?
 --> main.kp:3
  |
3 | print(Json.stringify(loop))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
let last: any = { next: none }
let first = { next: last }
print(Json.stringify(first))
```

### K405: text that is not JSON, or a value JSON cannot hold

JSON has strings, numbers, `true`, `false`, `null`, lists and objects with names in double quotes. A function or a channel has no form in it, nor has a map whose keys are not strings.

```js
print(Json.parse("{name: 1}"))
```

```error
error[K405]: invalid JSON: key must be a string at line 1 column 2
 --> main.kp:1
  |
1 | print(Json.parse("{name: 1}"))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
print(Json.parse("{\"name\": 1}"))
```

### K406: text that is not in its format

The text is not CSV, or a value has no form in it. The message ends with the place: the line and the field.

```js
print(Csv.parse("name,price\n\"tea,2", ","))
```

```error
error[K406]: invalid CSV: a quote that is never closed at line 2, field 1
 --> main.kp:1
  |
1 | print(Csv.parse("name,price\n\"tea,2", ","))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
print(Csv.parse("name,price\n\"tea\",2", ","))
```

### K407: a regular expression that is wrong

`Regex.compile` cannot read the pattern, or a replacement or `Match.group` names a group the pattern does not have. The message says at which character of the pattern it stopped and shows the pattern from there. [The syntax](stdlib/regex.md#the-syntax) is on the page of `Regex`.

```js
print(Regex.compile("[a-z").matches("abc"))
```

```error
error[K407]: wrong pattern at character 1, '[a-z': this '[' is never closed, write \[ for the character
 --> main.kp:1
  |
1 | print(Regex.compile("[a-z").matches("abc"))
  |                      ^^^^
```

Right:

```js
print(Regex.compile("[a-z]").matches("abc"))
```

## Contracts and tests

### K501: a call that breaks a requires

The caller gave a value the function does not accept, so the error is at the call. The message shows the values of the parameters.

```js
fn divide(a: number, b: number) -> number
    requires b != 0
{
    return a / b
}
print(divide(6, 0))
```

```error
error[K501]: divide requires b != 0 (a = 6, b = 0)
 --> main.kp:6
  |
6 | print(divide(6, 0))
  | ^^^^^^^^^^^^^^^^^^^
```

Right:

```js
fn divide(a: number, b: number) -> number
    requires b != 0
{
    return a / b
}
print(divide(6, 2))
```

### K502: a result that breaks an ensures

The function returned something it promised not to. The mistake is in the function, not at the call.

```js
fn distance(a: number, b: number) -> number
    ensures result >= 0
{
    return a - b
}
print(distance(2, 5))
```

```error
error[K502]: distance ensures result >= 0, but it returned -3
 --> main.kp:4
  |
4 |     return a - b
  |     ^^^^^^^^^^^^
  = with result = -3
  = in distance(a = 2, b = 5), called on line 6
```

Right:

```js
fn distance(a: number, b: number) -> number
    ensures result >= 0
{
    return (a - b).abs()
}
print(distance(2, 5))
```

### K503: an assertion that is not true

`assert(condition, message)` stops when the condition is false, and `assert_eq(actual, expected)` when the two differ.

```js
assert_eq(2 + 2, 5)
```

```error
error[K503]: expected 5, got 4
 --> main.kp:1
  |
1 | assert_eq(2 + 2, 5)
  | ^^^^^^^^^^^^^^^^^^^
```

Right:

```js
assert_eq(2 + 2, 4)
```

### K504: code that is not written yet

The program reached a [hole](03-expressions.md#holes), or called a [function without a body](05-functions-and-contracts.md#functions-without-a-body). `khipu check` says what a hole needs.

```js
fn double(n: number) -> number {
    return n * ?
}
print(double(4))
```

```error
error[K504]: reached a '?', which stands for code that is not written yet
 --> main.kp:2
  |
2 |     return n * ?
  |                ^
  = in double(n = 4), called on line 4
```

Right:

```js
fn double(n: number) -> number {
    return n * 2
}
print(double(4))
```

### K505: work that grows faster than its cost

`khipu test` ran the function on larger and larger arguments, and the work grew faster than `costs` says. The message names the growth it saw. Either the function does more than it should, often a `contains`, a `sum` or a string copied inside a loop, or the promise is wrong.

```js
fn share_of_each(xs: list<number>) -> number
    costs len(xs)
{
    let total = 0
    for x in xs {
        total = total + x / xs.sum()
    }
    return total
}

test "share_of_each" {
    assert_eq(share_of_each([2, 2]), 1)
}
```

```error
error[K505]: share_of_each costs len(xs), but 8 times len(xs) took 63 times the work, like len(xs) * len(xs)
 --> main.kp:2
  |
2 |     costs len(xs)
  |     ^^^^^^^^^^^^^
```

Right:

```js
fn share_of_each(xs: list<number>) -> number
    costs len(xs)
{
    let whole = xs.sum()
    let total = 0
    for x in xs {
        total = total + x / whole
    }
    return total
}

test "share_of_each" {
    assert_eq(share_of_each([2, 2]), 1)
}
```

### K506: a call that does not end

`khipu test` called the function with small random arguments, and the call had not ended after 100 times the work of any call that did. The error is at the loop or call where it was, with the values it had there. Most often a loop does not move on in one of its cases.

```js
fn words(text: string) -> number
    ensures result >= 0
{
    let count = 0
    let at = 0
    while at < text.len() {
        if text[at] == " " {
            count = count + 1
        } else {
            at = at + 1
        }
    }
    return count + 1
}

test "words" {
    assert_eq(words("one"), 1)
}
```

```error
error[K506]: words had not ended after 100 times the work of any call that did
 --> main.kp:6
  |
6 |     while at < text.len() {
  |     ^^^^^^^^^^^^^^^^^^^^^^^
  = with count = 1004996, at = 0
  = in words(text = " ")
```

Right:

```js
fn words(text: string) -> number
    ensures result >= 0
{
    let count = 0
    let at = 0
    while at < text.len() {
        if text[at] == " " {
            count = count + 1
        }
        at = at + 1
    }
    return count + 1
}

test "words" {
    assert_eq(words("one"), 1)
}
```

### K507: a test that should have failed

The test says with `fails` that its body stops with an error, and the body ended without one. Either the function under test accepts what it should refuse, or the test never reaches the call.

```js
fn withdraw(balance: number, amount: number) -> number {
    return balance - amount
}

test "nobody takes more than there is" fails "requires amount <= balance" {
    withdraw(50, 80)
}
```

```error
error[K507]: the test should fail with "requires amount <= balance", but it ended without an error
 --> main.kp:5
  |
5 | test "nobody takes more than there is" fails "requires amount <= balance" {
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
fn withdraw(balance: number, amount: number) -> number
    requires amount <= balance
{
    return balance - amount
}

test "nobody takes more than there is" fails "requires amount <= balance" {
    withdraw(50, 80)
}
```

### K508: a snapshot that differs

`assert_snapshot` compares a value with a file written by an earlier `khipu test --update`, and the two differ, or there is no such file yet. When the new value is the right one, `khipu test --update` keeps it. The same code stands for one name used for two different values, and for `assert_snapshot` in a program that `khipu test` did not start.

```js
test "the page" {
    assert_snapshot("page", "<h1>Khipu</h1>")
}
```

```error
error[K508]: there is no snapshot 'page' yet; khipu test --update writes snapshots/main/page.txt
 --> main.kp:2
  |
2 |     assert_snapshot("page", "<h1>Khipu</h1>")
  |                      ^^^^
```

Right, for a text as short as this one:

```js
test "the page" {
    assert_eq("<h1>" + "Khipu" + "</h1>", "<h1>Khipu</h1>")
}
```

## Tasks

### K601: a deadlock

Every task waits for a value that no task is left to send.

```js
let results = channel()
print(receive(results))
```

```error
error[K601]: deadlock: every task is waiting on a channel that will never get a value
 --> main.kp:2
  |
2 | print(receive(results))
  | ^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
let results = channel()
spawn(fn() {
    send(results, 42)
})
print(receive(results))
```

### K602: a channel that cannot be used this way

The channel is closed, or `close` was given a code or a reason that is not allowed. A connection of [`Net`](stdlib/net.md) that two tasks read from at once has this code too.

```js
let results = channel()
close(results)
send(results, 1)
```

```error
error[K602]: cannot send on a closed channel
 --> main.kp:3
  |
3 | send(results, 1)
  | ^^^^^^^^^^^^^^^^
```

Right:

```js
let results = channel()
spawn(fn() {
    send(results, 1)
    close(results)
})
print(receive(results))
```

## Modules and packages

### K701: a file to import that is not there

The path is looked up from the folder of the file with the `import`.

```js
import shapes from "no_such_file.kp"
```

```error
error[K701]: cannot find no_such_file.kp
 --> main.kp:1
  |
1 | import shapes from "no_such_file.kp"
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```text
import shapes from "shapes.kp"
```

### K702: files that import each other

A file cannot be read while it is itself waiting for the file it imports. Move what both need into a third file.

```js
import main from "main.kp"
```

```error
error[K702]: main.kp is part of an import loop
 --> main.kp:1
  |
1 | import main from "main.kp"
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```text
import shared from "shared.kp"
```

### K703: a name the imported file does not have

Only names defined at the top level of the other file can be imported. A name used as a type is looked for before the program starts, any other when the `import` runs. The first block here is the file `area.kp`:

```js area.kp
let width = 3
let height = 4
```

```js
import { depth } from "area.kp"
```

```error
error[K703]: area.kp has no 'depth'
 --> main.kp:1
  |
1 | import { depth } from "area.kp"
  |          ^^^^^
```

Right:

```js
import { height } from "area.kp"
print(height)
```

### K704: a package that cannot be imported

A path without `.kp` is the name of a package, which `khipu add` puts into `khipu.json`. The package is not installed, or its own `khipu.json` or main file is wrong.

```js
import money from "money"
```

```error
error[K704]: package 'money' is not installed; add it with: khipu add money <git url>
 --> main.kp:1
  |
1 | import money from "money"
  |        ^^^^^
```

Right:

```text
import money from "money.kp"
```

## Files and the system

### K801: a file that cannot be read or written

The message ends with the reason. `File.exists` tells whether a file is there.

```js
print(File.read("no_such_file.txt"))
```

```error
error[K801]: cannot read no_such_file.txt: it does not exist
 --> main.kp:1
  |
1 | print(File.read("no_such_file.txt"))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
if File.exists("no_such_file.txt") {
    print(File.read("no_such_file.txt"))
}
```

### K802: something the playground does not have

A page in a browser has no files, no network and no tasks. The program runs with `khipu` on a computer.

### K803: the computer's clock, time zones or random numbers are not usable

The clock is set to a time before 1970, the system has no files with time zones, `TZ` names none, or the operating system gave no random bytes. Set the clock, install the zones (the package is often called `tzdata`), or correct `TZ`; the program itself is not at fault.

### K804: something the program was not given

`khipu --allow` starts a program with a list of what it may reach, and the program tried something else. The message names what it tried in the form `--allow` takes, so a program that should reach it is started with that added. Here the file `main.kp` is started with `khipu --allow net=example.com main.kp`, and holds:

```text
print(File.read("notes.txt"))
```

```text
error[K804]: the program was not given file=notes.txt, --allow gives net=example.com
```

Right: `khipu --allow net=example.com,file=notes.txt main.kp`. [What a program may reach](09-errors.md#what-a-program-may-reach) describes the list.

## Servers, databases and the network

### K901: another computer that did not answer

The address is wrong, nothing listens there, or the connection broke. For mail it is also a server that refuses to be used. The message ends with the reason.

```text
print(Http.get("http://localhost:1/").body)
```

```text
error[K901]: cannot reach http://localhost:1/: io: Connection refused (os error 61)
 --> main.kp:1
  |
1 | print(Http.get("http://localhost:1/").body)
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```text
print(Http.get("https://example.com/").body)
```

### K902: a server that cannot start

The port is not a number from 1 to 65535, another program has it, or the certificate cannot be read. `Net.listen` takes port 0 as well, for any free one.

```js
fn handle(request: Request) -> Response {
    return Response.text("hello")
}
Http.serve(0, handle)
```

```error
error[K902]: Http.serve needs a port from 1 to 65535, got 0
 --> main.kp:4
  |
4 | Http.serve(0, handle)
  | ^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
fn handle(request: Request) -> Response {
    return Response.text("hello")
}
Http.serve(8080, handle)
```

### K903: an answer that cannot be sent

A handler returns a `Response` with a status from 100 to 599 and headers without line breaks. The browser gets status 500, and the server writes the error to its log with the code and goes on.

Right:

```js
fn handle(request: Request) -> Response {
    return Response.error(404, "no such page")
}
Http.serve(8080, handle)
```

### K904: a websocket that cannot be opened or used

The address does not start with `ws://` or `wss://`, the other side did not accept, or the socket is closed.

```js
let socket = Http.websocket("http://localhost/")
```

```error
error[K904]: Http.websocket needs a ws:// or wss:// address, got http://localhost/
 --> main.kp:1
  |
1 | let socket = Http.websocket("http://localhost/")
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```text
let socket = Http.websocket("wss://example.com/chat")
```

### K905: a database address that is wrong

A URL is `postgres://user:password@host/name` or `redis://host`, and SQLite takes a file path or `:memory:`.

```js
let db = Postgres.connect("mysql://localhost/shop")
```

```error
error[K905]: a database URL should start with postgres://, got 'mysql'
 --> main.kp:1
  |
1 | let db = Postgres.connect("mysql://localhost/shop")
  |                            ^^^^^
```

Right:

```js
let db = Sqlite.connect(":memory:")
```

### K906: a query or command the database refused

The message carries the database's own words. Values go in as `$1`, `$2` and a list, never into the text of the query.

```js
let db = Sqlite.connect(":memory:")
print(db.query("select * from users", []))
```

```error
error[K906]: sqlite error: no such table: users
 --> main.kp:2
  |
2 | print(db.query("select * from users", []))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
let db = Sqlite.connect(":memory:")
db.execute("create table users (name text)", [])
print(db.query("select * from users", []))
```

### K907: a transaction or connection used the wrong way

A transaction belongs to the task that started it, cannot start inside another, and is over after a commit or a rollback.

```js
let db = Sqlite.connect(":memory:")
db.transaction(fn(tx: Database) {
    tx.execute("commit", [])
})
```

```error
error[K907]: the transaction had already ended, by a commit or rollback run inside it
 --> main.kp:2
  |
2 | db.transaction(fn(tx: Database) {
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
let db = Sqlite.connect(":memory:")
db.transaction(fn(tx: Database) {
    tx.execute("create table users (name text)", [])
})
```

### K925: a migration that cannot be applied

Each file runs in a transaction that `Migrate.run` begins and commits. A file that was applied stays as it is, and what comes next goes into a new file with a higher number.

```js
File.write("001_users.sql", "create table users (name text); commit")
let db = Sqlite.connect(":memory:")
Migrate.run(db, ".")
```

```error
error[K925]: migration 001_users.sql: it ended the transaction it runs in; leave out begin, commit and rollback
 --> main.kp:3
  |
3 | Migrate.run(db, ".")
  | ^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
File.write("001_users.sql", "create table users (name text)")
let db = Sqlite.connect(":memory:")
Migrate.run(db, ".")
```

### K908: a cookie, session, token or password that is not accepted

The message names the rule: a key that is too short, a token without an expiry, a cookie name with a space.

```js
print(Jwt.sign({ user: 1 }, { hs256: "short" }))
```

```error
error[K908]: an hs256 secret should be at least 32 bytes, got 5, make one with Auth.token(32)
 --> main.kp:1
  |
1 | print(Jwt.sign({ user: 1 }, { hs256: "short" }))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
let key = { hs256: Auth.token(32) }
let token = Jwt.sign({ user: 1, exp: Process.now() + 60 }, key)
```

### K909: a name that metrics or the log cannot use

A metric's name is letters, digits, `_` and `:`, it keeps its kind, and a counter only goes up.

```js
Metrics.counter("page views", {})
```

```error
error[K909]: metric 'page views' should be letters, digits, underscores and colons, not starting with a digit
 --> main.kp:1
  |
1 | Metrics.counter("page views", {})
  |                  ^^^^^^^^^^
```

Right:

```js
Metrics.counter("page_views", {})
```

### K920: a request that is not what the handler asked for

The client sent something else than the handler reads. In a handler this is not a fault of the program: the client gets the message with a status from 400 to 499, and nothing goes to the log. Only a handler that took longer than the `timeout` of its [route](stdlib/http.md#route) is in the log too, and its client gets a 504.

```js
let request = Request { method: "POST", path: "/", query: "", query_params: {}, headers: { "content-type": "application/json" }, body: "{}", bytes: bytes([]) }
print(request.form().get("name"))
```

```error
error[K920]: the request does not hold a form, its content type is 'application/json'
 --> main.kp:2
  |
2 | print(request.form().get("name"))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Right:

```js
let request = Request { method: "POST", path: "/", query: "", query_params: {}, headers: { "content-type": "application/x-www-form-urlencoded" }, body: "name=Ada", bytes: bytes([]) }
print(request.form().get("name"))
```

## Khipu itself

### K000: a mistake in Khipu

`internal error` means that Khipu broke one of its own rules. The program may be right; please report it with the program that shows it.
