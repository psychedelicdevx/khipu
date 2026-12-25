# 5. Functions and contracts

Functions are values. A function can state what it needs from its caller (`requires`), what it promises in return (`ensures`), what it costs as its arguments grow (`costs`), and examples of its use (`example`); `test` blocks hold further checks. The parser (`function` in `src/parser.rs`) turns each contract clause into ordinary code at the start or end of the body, the checker types the function (`src/checker.rs`), the VM runs it (`src/vm.rs`), and `khipu test` (`test_files` in `src/main.rs`) runs the examples and tests.

## Declarations

```ebnf
declaration = "fn" name function ;
function    = [ "<" name { "," name } ">" ] "(" [ param { "," param } ] ")" [ "->" type ]
              ( { clause } block | clause { clause } ) ;
param       = name [ ":" type ] [ "=" expression ] ;
clause      = ( "requires" | "ensures" | "example" ) expression | "costs" amount ;
```

`fn name(...) { ... }` binds `name` to a new function, like `let name = fn(...) { ... }`; the name is bound when the statement runs (see [Scope](04-statements.md#scope)). Parameters without a type are `any`, and a function without `-> type` returns, to the checker, the type its returns give, or `any` ([Inference](02-types.md#inference)). Type parameters in `<...>` are described in [Generics](02-types.md#generics).

The parameter list may not be split across lines, and a function without clauses must open its body on the line of its signature. Two parameters with the same name are the error `parameter 'a' is listed twice`.

## Function values

`fn(...) { ... }` without a name is an expression that makes a function. A function value bound by `let` or given as a record field takes that name for printing and for the message about a wrong number of arguments; otherwise it prints as `<fn anonymous>`. Contract messages are different: they use the name only of a function declared with `fn name` and of a method, and say `this function` for every other function, even one bound by `let`.

```js
let square = fn(n: number) -> number {
    return n * n
}
let tools = { cube: fn(n: number) -> number {
    return n * n * n
} }
print(square(3), tools.cube(2), square, fn() {
})
```

```output
9 8 <fn square> <fn anonymous>
```

A call gives an argument to every parameter without a [default](#defaults), by place or by name; see [Calls](03-expressions.md#calls). Arguments are passed by value, which for lists, records and structs means the function gets the same object as the caller, not a copy (see [Values](02-types.md#values)). A function returns `none` when it ends without `return`.

A function may take and return functions, and the checker checks them against `fn(...) -> ...` types:

```js
fn twice(f: fn(number) -> number, x: number) -> number {
    return f(f(x))
}

print(twice(fn(n: number) -> number {
    return n + 1
}, 0))
```

```output
2
```

### Defaults

A parameter can have a default value, which it takes when the call leaves it out:

```js
fn connect(host: string, port: number = 5432, name: string = "${host}-${port}") -> string {
    return "${host}:${port} as ${name}"
}
print(connect("db"))
print(connect("db", 1))
print(connect("db", name: "main"))
```

```output
db:5432 as db-5432
db:1 as db-1
db:5432 as main
```

- The default is evaluated at each call that needs it, so `items: list<number> = []` is a new list every time.
- It can use the parameters before its own: `the default of 'a' can only use the parameters before it, not 'b'`.
- It has to fit the type of its parameter: `'port' should be number, got string`.
- Every parameter after one with a default needs one too: `'b' needs a default, because 'a' before it has one`.
- `requires` sees the default like any other value.
- The type of the function, `fn(string, number, string) -> string` here, does not say which parameters have a default. When the checker knows a function only by such a type, as it does for a parameter or a value in a list, it asks for every argument and takes none by name.
- For a function imported from another file, the names and the number of the arguments are checked when the call runs.

## Closures

A function can use the variables of the functions around it. It keeps the variable itself, not a copy of its value: an assignment made after the function was created is visible to it, and an assignment it makes is visible outside. Each call of the outer function makes new variables, so each closure it returns has its own.

```js
fn counter() -> fn() -> number {
    let count = 0
    return fn() -> number {
        count = count + 1
        return count
    }
}

let next = counter()
next()
let x = 1
let get = fn() -> number {
    return x
}
x = 2
print(next(), counter()(), get())
```

```output
2 1 2
```

## Recursion

A function may call itself, directly or through others. Calls nested inside one another are limited: in code the virtual machine runs, up to 9999 may be in progress at once and the 10000th stops the program, while a function compiled to native code (see [the book's chapter on performance](../book/14-performance.md)) allows 10000 and stops at the 10001st. Either way the message is `too much recursion: more than 10000 calls deep`, reported on the line of the call that went too deep.

```js
fn factorial(n: number) -> number {
    if n <= 1 {
        return 1
    }
    return n * factorial(n - 1)
}

print(factorial(10))
```

```output
3628800
```

```js
fn forever(n: number) -> number {
    return forever(n + 1)
}

forever(0)
```

```error
error[K403]: too much recursion: more than 10000 calls deep
 --> main.kp:2
  |
2 |     return forever(n + 1)
  |     ^^^^^^^^^^^^^^^^^^^^^
  = in forever(n = 9998), called on line 2, after 9997 more calls to forever from line 2
  = in forever(n = 0), called on line 5
```

## Contracts

Clauses are written after the signature and before the body, in any order and any number, on their own lines or several on one line. Each clause is an expression that must be a bool. Line breaks before each clause and between the last clause and the body are allowed. As in an `if` condition, a struct literal in a clause must be wrapped in parentheses, as in `requires p != (Point { x: 0 })`.

### `requires`

Each `requires` is checked when the function is called, before its body runs, in the order written, with the parameters bound. If one is `false` the program stops with:

```
<name> requires <condition> (<param> = <value>, ...)
```

where `<name>` is the name after `fn` for a declared function or method, and `this function` for every other function, `<condition>` is the clause's text with its tokens re-spaced the way `khipu fmt` writes them, and every parameter is listed with its value as `print` shows it inside a list, so a string appears in quotes. A value longer than 60 characters is cut there and ends in `...`. The error points at the line of the call, not at the clause.

```js
fn divide(a: number, b: number) -> number
    requires b != 0
{
    return a / b
}

print(divide(6, 3))
print(divide(1, 0))
```

```error
error[K501]: divide requires b != 0 (a = 1, b = 0)
 --> main.kp:8
  |
8 | print(divide(1, 0))
  | ^^^^^^^^^^^^^^^^^^^
```

```js
let divide = fn(a: number, b: number) -> number
    requires b != 0
{
    return a / b
}

divide(1, 0)
```

```error
error[K501]: this function requires b != 0 (a = 1, b = 0)
 --> main.kp:7
  |
7 | divide(1, 0)
  | ^^^^^^^^^^^^
```

```js
fn greet(name: string, times: number)
    requires name.len()>0&&times>=1
{
    print(name)
}

greet("", 2)
```

```error
error[K501]: greet requires name.len() > 0 && times >= 1 (name = "", times = 2)
 --> main.kp:7
  |
7 | greet("", 2)
  | ^^^^^^^^^^^^
```

A clause that is not a bool is an error naming the clause, `requires needs true or false, got number` for `requires n` on a number, or `ensures needs true or false, got <kind>`. The checker reports it before the program runs when it can see the clause's type; otherwise it is reported at run time, on the clause's line.

### `ensures`

Each `ensures` is checked when the function returns, with the parameters still bound and the returned value bound to the name `result`. If one is `false` the program stops with `<name> ensures <condition>, but it returned <value>`, with the value shown as in a `requires` failure, on the line of the `return`. A function without a declared result type is also checked when it reaches the end of its body, with `result` being `none`, and the error then points at the last statement of the body, or at the line of the body's `{` when the body is empty.

```js
fn absolute(n: number) -> number
    ensures result >= 0
{
    if n < 0 {
        return -n
    }
    return n
}

print(absolute(-3), absolute(2))
```

```output
3 2
```

```js
fn halve(n: number) -> number
    ensures result * 2 == n
{
    return n - 1
}

print(halve(4))
```

```error
error[K502]: halve ensures result * 2 == n, but it returned 3
 --> main.kp:4
  |
4 |     return n - 1
  |     ^^^^^^^^^^^^
  = with result = 3
  = in halve(n = 4), called on line 7
```

The parser adds the check to every `return` written in the function's body, in the blocks of its `if`, `else`, `while` and `for` statements, and in the block arms of every `match` in them, wherever the `match` stands:

```js
fn sign(n: number) -> number
    ensures result != 0
{
    let s = 1
    s = match n {
        0 => {
            return 0
        }
        _ => 1
    }
    return s
}

print(sign(1))
print(sign(0))
```

```error
error[K502]: sign ensures result != 0, but it returned 0
 --> main.kp:7
  |
7 |             return 0
  |             ^^^^^^^^
  = with s = 1, result = 0
  = in sign(n = 0), called on line 15
```

### `example`

`example call == expected` records a check that `khipu test` runs; a plain run of the program skips it. An example of the form `a == b` checks with `assert_eq(a, b)`, so a failure says `expected <b>, got <a>`; any other example checks with `assert`, and a failure says `assertion failed: <text>`. Each example is a test named `<function>: <text>`, placed right after the function's declaration. Examples may be written on any function that is not inside a block: a function declared at the top level, a method, a `let f = fn ...` and an anonymous function at the top level, where the test is named `this function: <text>`. On a function inside a function, an `if`, a loop or any other block they are the error `examples can only be written on top-level functions and methods`, as a [test](#tests) there is.

```js
fn double(n: number) -> number
    example double(2) == 4
    example double(1) > 0
{
    return n * 2
}

print(double(5))
```

```output
10
main.kp
  ✓ double: double(2) == 4
  ✓ double: double(1) > 0

2 passed, 0 failed
```

### `uses`

`uses` says what a function reaches outside the program, so a caller can tell from the signature. It comes after the result type, on the same line or among the other clauses, at most once, and lists one or more of these, or says `none`:

| `uses` | What it covers |
|---|---|
| `File` | every function of `File`, and `Response.file` |
| `Http` | every function of `Http` except `Http.router`, `Http.cors`, `Http.secure` and `Http.files`, which covers `File`, and the methods of `HttpClient` |
| `Process` | every function of `Process`, and `input` |
| `Database` | `Postgres`, `Mysql`, `Sqlite`, `Migrate` and the methods of `Database` |
| `Redis` | `Redis.connect` and the methods of `Redis` |
| `Net` | `Net`, the methods of what it gives, and `Smtp` |
| `Time` | the functions of `Time` that read the clock, wait or look up a time zone: `now`, `clock`, `measure`, `sleep`, `after`, `every`, `local`, `in_zone`, `with_zone` |

```js
fn load(path: string) -> list<string> uses File {
    return File.read(path).lines()
}

fn longest(lines: list<string>) -> number {
    let sizes = lines.map(fn(line: string) -> number { return line.len() })
    return sizes.max() ?? 0
}

File.write("notes.txt", "one\nthree\n")
print(longest(load("notes.txt")))
File.delete("notes.txt")
```

```output
5
```

A file where no function has a `uses` is not checked for it. As soon as one has, every function in the file declared with a name, and every method, must say all it uses, and one without a `uses` must use nothing in the table. So a signature without `uses` in such a file is a promise too:

```js
fn load(path: string) -> string uses File {
    return File.read(path)
}

fn count(path: string) -> number {
    return load(path).len()
}
```

```error
error[K212]: 'load' uses File, so the signature of count should say 'uses File'
 --> main.kp:6
  |
6 |     return load(path).len()
  |            ^^^^
```

What counts:

- calling a function, or only naming it, as in `paths.map(load)`, counts as using what its signature says;
- a function written inside another counts for the one around it, whether or not it is ever called;
- code outside every function, a function without a name written there, such as a handler given to `Http.serve`, and the body of a `test` or an `example` may use anything;
- a `uses` that lists more than the function needs is not an error.

What does not count: `print`, `Log` and `Metrics`, which only tell someone what the program does, so one can be added anywhere to look into a problem; tasks and channels; the clock and random numbers of `Auth`, `Jwt`, `Session` and `Math`; and `Limit`, even when its counts are shared through Redis.

The checker sees only what it knows the type of. A function or a method of a struct imported from another file, a parameter that is a function, and a method of a value of type `any` are not followed, so what they use is not reported. `uses` is for the reader; what a program may really reach is set when it is started, with [`--allow`](09-errors.md#what-a-program-may-reach).

### `costs`

`costs` says how the work of a call grows with its arguments. `khipu test` [measures it](#measured-costs); a plain run of the program does not, so it costs nothing there. A function has at most one.

```ebnf
amount = number | place | "len" "(" place ")" | place "." "len" "(" ")" | "log" "(" amount ")"
       | amount "+" amount | amount "*" amount | "(" amount ")" ;
place  = param { "." field } ;
```

A place names a parameter, or a field of a parameter that is a struct. On its own it must be a number and stands for its value; in `len` it must be a list, a string or `bytes`. `log` is the logarithm to base 2, at least 1, and exists only in this clause. There is no division, subtraction or other function. Numbers in the amount say that something does not depend on the arguments, as in `costs 1`; `costs 2 * len(xs)` promises the same as `costs len(xs)`, since only the growth is measured.

```js
fn common(a: list<number>, b: list<number>) -> list<number>
    costs len(a) * len(b)
{
    return a.filter(fn(x: number) -> bool { return b.contains(x) })
}

print(common([1, 2, 3], [2, 3, 4]))
```

```output
[2, 3]
```

A `costs` that is anything else, or a place of the wrong type, is an error before the program runs:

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

`costs` is a word of its own only here, when a number or a name follows it. `costs = 2` and `costs(2)` after a [function without a body](#functions-without-a-body) are the statements they look like, so an amount cannot begin with `(`: write `costs n * (m + 1)`. Like an example, it can be written only on a function that is not inside a block.

### Functions without a body

A function declared with `fn name` at the top level, or a method of a struct there, may leave out its body when it has at least one clause. Its signature and clauses are checked like any other function's, with `result` having the declared result type, so a file of such functions says what is to be written and can be checked before any of it is. Calling one checks its `requires` clauses and then stops with `<name> has no body yet`, on the line of the call:

```js
fn half(n: number) -> number
    requires n > 0
    ensures result * 2 == n

print(half(4))
```

```error
error[K504]: half has no body yet
 --> main.kp:5
  |
5 | print(half(4))
  | ^^^^^^^^^^^^^^
```

`khipu test` lists each of them as unimplemented, and a test or example that stops because it called one is listed with the function it needs. Neither is a failure:

```js
fn half(n: number) -> number
    requires n > 0
    example half(4) == 2

fn double(n: number) -> number
    example double(2) == 4
{
    return n * 2
}
```

```output
main.kp
  ○ half is unimplemented
  ○ half: half(4) == 2, which needs half
  ✓ double: double(2) == 4

1 passed, 0 failed, 1 unimplemented
```

A `{` after the last clause, on the same line or a later one, always opens the body. A function value, a function inside a block and a function without clauses still need a body: `expected '{'`, followed by what was found.

The docs checker runs a block with an `example` or a `test` through `khipu test`, which first runs the file's other statements, so `10` is printed before the results; see [Tests](#tests).

### Random calls

After a file's tests, `khipu test` calls every top-level function and method that has a `requires` or an `ensures` with random arguments of its parameter types, until 1000 calls have met its `requires` or 10,000 have been tried. A function whose calls take long gets fewer, but at least 100. A call that does not meet the function's own `requires` is not counted. Any other error is a failure: a broken `ensures`, and also an index out of range or a broken `requires` of another function, since the function's own `requires` let the call in.

```js
fn last(items: list<number>) -> number
    requires items.len() >= 0
{
    return items[items.len() - 1]
}
print(last([1, 2]))

test "last" {
    assert_eq(last([1, 2]), 2)
}
```

```error
error[K401]: index -1 is out of range, the length is 0
 --> main.kp:4
  |
4 |     return items[items.len() - 1]
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  = in last(items = [])
```

A failure is made as small as it can be, numbers towards 0, strings and lists shorter, and is listed as the call itself, here `✗ last: last([])`, which can be pasted into an `example`. A function that held is listed as `✓ last: 1000 random calls`. Both count in the totals. The arguments depend only on the function's name and code, so the same file gives the same calls every time.

Numbers are mostly small and whole, and some are quarters. Others come from the program: a number written in the function, or in anything of the file it calls or names, is tried with its neighbours, and a number in its `requires` as a bound, so `requires seconds < 4000000000` gets numbers of every size up to there. Strings are the strings written in those places, whole, or up to 11 letters, some of them taken from those strings. Bytes, lists, optionals, and the structs and enums of the file are made from their parts, and a type parameter stands for `number`. When the `requires` refuses some calls, the items of lists it let in are used again, so that `requires names.all(is_name)` also gets lists of several names.

A call is stopped after 200,000 turns of loops and calls. The smallest one that was stopped is made smaller for as long as it still takes more than 10,000, and what is left is given 100 times the turns of any call that ended, and at least 2,000,000. If it has not ended then, and its arguments are small, it is a failure, [K506](10-error-codes.md#k506-a-call-that-does-not-end). If it ends it was only slow, and the function is judged by the calls that ended. When the arguments cannot be made small, or after ten calls that were stopped, `khipu test` gives up on the function and lists it with one of them, as in `- count_up: calls run too long to test, such as count_up(657645307)`. That line counts neither as passed nor as failed.

A small call that does need more than 2,000,000 turns where all smaller ones need a hundredth of that is reported too, although it would end. Arguments are small when their numbers, letters and items add up to at most 1000.

A function is not called when random arguments could do harm or could not be made, and is listed with the reason, as in `- save: no random calls, it uses File`:

- it, or anything of the file it may call, uses a part of the standard library other than `len`, `push`, `range`, `keys`, `assert`, `assert_eq`, `bytes`, `Json`, `Math` without its random functions, and the methods of values; or uses an imported name;
- it changes a global, or uses one that the program changes;
- a parameter has no type, or one that cannot be made up: `any`, `list` without an item type, `record`, `channel` or a function;
- no call met its `requires`, or every call ran too long.

### Measured costs

Last, `khipu test` measures every top-level function and method that has a `costs`. It calls the function with arguments of size 16, 32 and so on up to 4096, counts the work of each call, and fails when the work grows faster than the amount.

```js
fn unique(xs: list<number>) -> list<number>
    costs len(xs)
{
    let seen: list<number> = []
    for x in xs {
        if !seen.contains(x) {
            seen.push(x)
        }
    }
    return seen
}

test "unique" {
    assert_eq(unique([1, 2, 1]), [1, 2])
}
```

```error
error[K505]: unique costs len(xs), but 8 times len(xs) took 62 times the work, like len(xs) * len(xs)
 --> main.kp:2
  |
2 |     costs len(xs)
  |     ^^^^^^^^^^^^^
```

The work is a count, not a time, so the same file gives the same answer on every machine, however busy. It is the number of loop turns and calls the function makes, itself or in what it calls, plus the items and bytes the built-in functions go through, copy or compare. The checks of `requires` and `ensures` count too, since they run on every call.

The work at all the sizes is then fitted with a constant, never below 0, plus a multiple of the amount, and with one plus a multiple of each class that grows faster, from `log(n)` to `n * n * n * log(n)`. The cost fails when three things hold: the work grew at least half again as much as the amount; the work for each unit of the amount was higher at each of the three largest sizes than at any of the three smallest; and one of those classes fits with less than half the squared error of the amount. The message names the best of them. It also fails when a call makes ten million turns and the amount says it should have finished well before.

What grows:

- every place the amount names, all together, and each of them alone when there are several;
- then the lists and strings it does not name, and then the numbers, while those it names stay small. So `costs len(xs)` promises that no other parameter matters, and `costs 1` that none does. Lists and strings in a struct count, its numbers do not.

Lists and strings are tried in mixed order, in order, in reverse and with every item the same. When only one of the last three fails, the message ends with it, as in `, on items in order`. A parameter that is a function gets one that does no work of its own.

`len(text)`, `text[i]` and `text.slice(a, b)` count the characters of a string they have to pass. The positions of the last four strings are remembered, so a loop over the positions of a string costs its length, not its square, while a single `len(text)` or `text[len(text) - 1]` still costs the length: it does not keep `costs 1`.

A function that kept its cost is listed as `✓ total: costs len(xs), up to a size of 4096`. One that cannot be called with random arguments [cannot be measured](#random-calls) either, and neither can one whose calls fail or are refused by `requires` before four sizes are done; both are listed with the reason, as in `- save: costs not measured, it uses File`.

What the count does not see: how long a turn takes, memory and its caches, waiting, and a class that shows only on inputs larger than these or of another kind, such as the one bad order of a sort. A sort at the end of a function that already does twenty turns or more for each item is not seen either. A function that keeps its cost can still be slow.

## `assert` and `assert_eq`

`assert(condition)` and `assert(condition, message)` do nothing when the condition is `true`. When it is `false` the program stops with `assertion failed` or `assertion failed: <message>`. A condition that is not a bool is `assert needs a bool, got <kind>`.

`assert_eq(actual, expected)` compares with `==` and stops with `expected <expected>, got <actual>` when they differ, showing strings in double quotes. Two values that cannot be compared, being of different kinds or both functions, count as different, so `assert_eq(1, "1")` stops with `expected "1", got 1`. Only values nested more than 200 levels deep stop with the comparison's own error.

```js
assert_eq("a", "b")
```

```error
error[K503]: expected "b", got "a"
 --> main.kp:1
  |
1 | assert_eq("a", "b")
  | ^^^^^^^^^^^^^^^^^^^
```

## Tests

```ebnf
test = "test" string [ "fails" string ] block
     | ( "before" | "after" ) block ;
```

A `test "name" { ... }` statement belongs at the top level of a file. Inside any block, a function, a loop, an `if`, a `match` arm or another test, it is the error `tests can only be written at the top level`. A plain run of the program checks every test and example but runs none.

`khipu test file.kp ...` runs each file in a process of its own, in four steps. First it runs every statement of the file that is not a test, in order, except that `Http.serve` and `Http.serve_tls` there do not start a server: each writes `not serving http on port <port>: khipu test does not start servers` to standard error and returns, so a file that ends by serving is tested like any other. A call inside a test starts its server as usual. Then it runs each test and example in the order they appear, each as a function with no parameters, so a test sees the file's globals and its `let`s are its own. Then it tries the contracts with [random calls](#random-calls), and last it [measures the costs](#measured-costs). A test is not a function to the parser, though: `return` in a test is the error `'return' can only be used inside a function`. A plain run checks the bodies of tests and examples with the rest of the file, so a type error in one stops the program before it starts; under `khipu test` it is one failed test. A failing test does not stop the others. For each file it prints the file's path, then `  ✓ <name>` or `  ✗ <name>` for each test on standard output, with the error of each failed test on standard error, and at the end `<passed> passed, <failed> failed`, followed by `, <n> unimplemented` when the files have [functions without a body](#functions-without-a-body). It exits with status 1 when any test failed. A file that cannot be read prints `could not read <path>: <reason>` and exits with status 1 at once. [Choosing what to test](#choosing-what-to-test) has the flags, and what runs when no file is named. If the file does not parse or a statement outside the tests fails, the file counts as one failure and none of its tests run.

```js
let base = 10

fn add(a: number, b: number) -> number {
    return a + b
}

test "adds to the base" {
    assert_eq(add(base, 1), 11)
}

test "keeps its own names" {
    let base = 1
    assert(base == 1, "a test's let is its own")
}
```

```output
main.kp
  ✓ adds to the base
  ✓ keeps its own names

2 passed, 0 failed
```

```js
test "one is more than two" {
    assert(1 > 2, "one is not more than two")
}
```

```error
error[K503]: assertion failed: one is not more than two
 --> main.kp:2
  |
2 |     assert(1 > 2, "one is not more than two")
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

```js
fn outer() {
    test "inside" {
    }
}
```

```error
error[K105]: tests can only be written at the top level
 --> main.kp:2
  |
2 |     test "inside" {
  |     ^^^^^^^^^^^^^^^
```

### Before and after each test

`before { ... }` at the top level of a file runs before each of its `test` blocks, and `after { ... }` after each, also when the test failed. What they share with the tests are the file's globals, so a `before` that gives them new values starts every test from the same place:

```js
let stock: list<string> = []

before {
    stock = ["pear", "fig"]
}

after {
    print("left:", stock)
}

test "one is taken" {
    stock.pop()
    assert_eq(stock.len(), 1)
}

test "one is added" {
    push(stock, "plum")
    assert_eq(stock.len(), 3)
}
```

```output
main.kp
left: ["pear"]
  ✓ one is taken
left: ["pear", "fig", "plum"]
  ✓ one is added

2 passed, 0 failed
```

An error in either fails the test, whatever its `fails` says, and after an error in `before` the test itself does not run, but `after` does. Several of a kind run in the order they are written. Examples and [random calls](#random-calls) have neither. `before` and `after` are ordinary names everywhere else. What needs no tidying up needs neither: a function that returns a new value, called on the first line of each test, does the same and says more.

### Snapshots

`assert_snapshot(name, value)` compares a value with a file that holds what it was, for texts too long to write into a test: a page, a report, a big record. `khipu test --update` writes the files, and the ones that changed, and names each; without it, a value that differs or has no file yet fails the test ([K508](10-error-codes.md#k508-a-snapshot-that-differs)).

```text
fn page(title: string) -> string {
    return "<html>\n<h1>${title}</h1>\n</html>"
}

test "the page" {
    assert_snapshot("page", page("Khipu"))
}
```

The file is `snapshots/<name of the test's file>/<name>.txt` beside the tested file, here `snapshots/main/page.txt`. It belongs with the program's source: a change shows there as a diff like any other. A string is written as it is, with a newline after it. Any other value is written as `print` shows it, except that a record's fields are in the order of the alphabet, bytes are whole, in Base64, and what does not fit in 80 characters has a line for each item. A name is up to 100 letters, digits, spaces, `-`, `_` and `.`, and one name stands for one value in a file. Reading and writing the file is a use of `File`, so `--allow` has to give it.

### Choosing what to test

| Words after `khipu test` | What they do |
|---|---|
| files | tests these files; the setup of each runs, with or without tests in it |
| folders | tests every `.kp` file inside that has a test, an example or a contract |
| nothing | the same for the whole project: the nearest folder above with a `khipu.json`, or the current folder. Folders whose name starts with a dot, `target` and `node_modules` are passed over |
| `--only <text>` | runs only the tests, examples and functions whose name has the text in it, capitals included. A file without one does not run at all. With none anywhere, it is an error |
| `--jobs <number>` | how many files are tested at once, as many as the machine has cores if left out. `--jobs 1` is for files that share a port, a database or a file |
| `--slowest` | lists the ten slowest tests, with the time each took |
| `--update` | writes the [snapshots](#snapshots) that are new or differ |
| `--record <folder>` | runs each failed test again until it fails again, and records that run ([Recording a run](09-errors.md#recording-a-run)) |
| `--allow <list>` | what the files may reach ([What a program may reach](09-errors.md#what-a-program-may-reach)) |

Files are tested at the same time, each in a process of its own, but what they print comes file after file, in the order they were named or, in a folder, of their paths. Only a file tested alone can read from standard input. A file whose process ends before its last test, by `Process.exit` or a crash, counts as one failure: `error: main.kp: the tests ended early, with status 0`.

### Tests that must fail

`fails` and a string after a test's name turn the test around: it passes when its body stops with an error whose message has that text in it, and fails when the body ends without one or stops with another. The text is compared as it is, capitals included, with the message alone, the part after `error[<code>]: `, so a piece of it is enough:

```js
fn withdraw(balance: number, amount: number) -> number
    requires amount > 0 && amount <= balance
{
    return balance - amount
}

test "nobody takes more than there is" fails "requires amount > 0 && amount <= balance" {
    withdraw(50, 80)
}

test "a list has an end" fails "out of range" {
    let xs = [1, 2]
    print(xs[2])
}
```

```output
main.kp
  ✓ nobody takes more than there is
  ✓ a list has an end
  ✓ withdraw: 1000 random calls

3 passed, 0 failed
```

When another error comes, that error is shown as it always is, with its own code and line, and a last line says what the test wanted:

```js
fn half(n: number) -> number
    requires n % 2 == 0
{
    return n / 2
}

test "an odd number has no half" fails "requires n % 2 == 0" {
    let numbers = [2, 4]
    half(numbers[2])
}
```

```error
error[K401]: index 2 is out of range, the length is 2
 --> main.kp:9
  |
9 |     half(numbers[2])
  |     ^^^^^^^^^^^^^^^^
  = with numbers = [2, 4]
  = the test should fail with "requires n % 2 == 0"
```

When none comes, the error is `the test should fail with "<text>", but it ended without an error`, at the line of the `test`. Only an error of the running test counts. One that is found before it runs, such as a name that does not exist or a value of the wrong type, is a mistake in the test and fails it whatever the text says, and a test that reaches a function without a body is still one that [needs it](#functions-without-a-body).

The body stops at its first error, so nothing after the failing call runs: write one such test for each call. The string is a plain one, without `${...}`, and an empty one is the error `expected part of an error after 'fails', got ""`, since it would accept every error. A failing test does not make errors something a program can catch: `fails` belongs to `test` alone.

### Tests that spawn tasks

A test is over when the tasks it spawned are. After its last line `khipu test` waits for each of them to finish or to wait on a channel, for up to one second after the last one that did, with up to 50 milliseconds more while a task of an earlier test still runs and may answer, and an error in one fails the test like an error of its own, also while the test itself is still running or waiting on a channel. With `fails`, that error can be the one the test must stop with. A test that spawns nothing is not waited for.

```js
fn add_one(value: any) {
    print(value + 1)
}

test "adds one" {
    spawn(add_one, "a")
}
```

```error
error[K305]: in a spawned task: cannot use '+' on string and number, use "${...}" to put values inside a string
 --> main.kp:2
  |
2 |     print(value + 1)
  |                 ^
  = in add_one(value = "a")
```

A task that is still there after that does not fail the test, since nothing went wrong in it so far. It is named on standard error, in the words a program [ends with](08-tasks-and-channels.md#when-the-program-ends):

```text
warning: the test 'counts' ended while 1 task was still waiting on a channel: worker
warning: the test 'loops' ended while 1 task was still running: work
```

A function whose task was still running after a test's second is waited for only 50 milliseconds by the later tests of the file, unless they spawn another one too, so fifty tests with a task that never ends take about three and a half seconds and not fifty.

Such a task goes on until all files are tested, and if it fails later, the test of the same file that runs then fails with its error, or the file itself after its last test. A failure after that, while another file is tested, is not shown, and what still runs at the end is stopped. A task that serves with `Http.serve` is neither waited for nor named. When the test has failed, the tasks it left are not named either.
