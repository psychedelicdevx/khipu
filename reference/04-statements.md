# 4. Statements

A program is a sequence of statements, run top to bottom. This chapter covers the statements that bind names and change values, the control flow statements, and scope. It rests on the statement parser in `src/parser.rs`, the checker's statement rules in `src/checker.rs`, and how `src/compiler.rs` and `src/vm.rs` run them. Function declarations and `test` are in Functions and contracts, `struct` and `enum` in Structs and enums, `import` in Modules and packages, `select` in Tasks and channels.

## Grammar

```ebnf
program   = { statement newline } ;
block     = "{" { statement newline } "}" ;
statement = "let" ( name [ ":" type ] | pattern ) "=" expression
          | target ( "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" ) expression
          | "if" test block [ "else" ( block | "if" ... ) ]
          | "while" test block
          | "for" ( name [ "," name ] | pattern ) "in" expression block
          | "break" | "continue"
          | "return" [ expression ]
          | "fn" name function | "struct" ... | "enum" ... | "import" ...
          | "test" string block | "before" block | "after" block | "select" "{" ... "}"
          | expression ;
test      = expression | "let" pattern "=" expression ;
target    = name | postfix "[" expression "]" | postfix "." name ;
```

The parts left out here, and the exact place of every line end, are in [Grammar](11-grammar.md).

Each statement ends at the end of its line, at the `}` that closes its block, or at the end of the file; see [Lines](01-lexical-structure.md#lines). An expression on its own line is a statement: it is evaluated and its value is thrown away, so `{ a: 1 }` alone builds a record and `-2` alone negates a number.

## `let`

`let name = value` evaluates `value` and binds it to a new name in the current scope. With an annotation, `let name: type = value`, the checker requires the value to fit the type and gives the name that type; without one, the name gets the value's type, as [Types](02-types.md#inference) describes.

A `let` may reuse a name that already exists in the same scope. It makes a new binding, which may have a different type; code after it sees the new one.

```js
let a = 1
let a = "now a string"
print(a)
```

```output
now a string
```

### Taking a value apart

A `let` with a [pattern](03-expressions.md#match) of fields or items binds each name in it to that part of the value:

```js
struct Point {
    x: number
    y: number
}
let { name, at: { x } } = { name: "home", at: Point { x: 3, y: 4 } }
let Point { x: left, y } = Point { x: 1, y: 2 }
let [first, _, ..rest] = [1, 2, 3, 4]
print(name, x, left, y, first, rest)
```

```output
home 3 1 2 1 [3, 4]
```

- `{ name }` is short for `{ name: name }`. A field that is missing is the same error as reading it with `.name`.
- `[a, b]` needs a list of exactly two items and `[a, ..]` one of at least one, checked when the `let` runs: `the pattern takes 2 items apart, but the list has 3`. Anything else than a list is `cannot take <kind> apart as a list`.
- With a struct's name the checker requires a value of that struct.
- `rest` is a new list; changing it does not change the list it came from.
- Only names, `_`, fields and items may stand in the pattern. For one that may not fit, such as `Some(x)` or `{ kind: "a" }`, there is `if let` or `match`.

## Assignment

`name = value` changes the value bound to an existing name, in the nearest scope that has it. The checker requires the new value to fit the name's type. A name that no scope has is found by the checker, before anything runs:

```js
print("first")
total = 5
```

```error
error[K201]: 'total' is not defined, use 'let total = ...' first
 --> main.kp:2
  |
2 | total = 5
  | ^^^^^
```

`target[index] = value` sets one item of a list, or one field of a record by name. `target.name = value` sets a field of a record or a struct instance. The target is evaluated first, then the index, then the value. An index must already exist: assignment never grows a list or adds a field.

| Case | Error |
|---|---|
| an index outside the list | `index 2 is out of range, the length is 2` |
| a field the record does not have | `record has no field 'age', fields can only be added when the record is created` |
| a field the struct does not have | `<Struct> has no field '<name>'` |
| an index with a fraction, or not a number, on a list | `index must be a whole number, got 0.5`, `index must be a number, got string` |
| an index that is not a string, on a record | `record fields are named with strings, got number` |
| setting an item of a string | `strings can't be changed in place` |
| setting an item of a number, bool, `none` or any other kind | `cannot index into number` |
| setting a field on anything else | `cannot set field 'a' on none` |
| a value of the wrong type for a typed list or struct field, found by the checker | `cannot put string into list<number>`, `'Point.x' should be number, got string` |
| anything else on the left of `=` | `only a name, a list item or a field can be assigned to` |

```js
let items = [1, 2]
items[1] = 20
let user = { name: "ana" }
user["name"] = "bea"
user.name = user.name + "!"
print(items, user)
```

```output
[1, 20] {name: "bea!"}
```

```js
let items = [1, 2]
items[2] = 3
```

```error
error[K401]: index 2 is out of range, the length is 2
 --> main.kp:2
  |
2 | items[2] = 3
  | ^^^^^^^^^^^^
```

```js
let word = "cat"
word[0] = "b"
```

```error
error[K308]: strings can't be changed in place
 --> main.kp:2
  |
2 | word[0] = "b"
  | ^^^^^^^^^^^^^
```

```js
1 + 2 = 3
```

```error
error[K107]: only a name, a list item or a field can be assigned to
 --> main.kp:1
  |
1 | 1 + 2 = 3
  | ^^^^^^^^^
```

### Updating in place

`target += value` gives the target what `target + value` is, and `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`, `<<=` and `>>=` do the same with their operator. The targets are those of `=`, and the value on the right is worked out whole before the operator is applied: `n *= 2 + 3` is `n = n * (2 + 3)`. `+=` also joins text.

The target is evaluated once, before the value. `items[next()] += 1` calls `next` once, and `make().count += 1` calls `make` once.

```js
let total = 10
total += 5
total %= 4
let names = "ana"
names += ", bea"
let stock = { apples: 3, prices: [2, 4] }
stock.apples -= 1
stock.prices[1] *= 10
print(total, names, stock)
```

```output
3 ana, bea {apples: 2, prices: [2, 40]}
```

What the operator refuses, the update refuses with the same words:

```js
let count = 1
count += "2"
```

```error
error[K305]: cannot use '+' on number and string, use "${...}" to put values inside a string
 --> main.kp:2
  |
2 | count += "2"
  |       ^
```

There is no `++` and no `--`; write `n += 1`.

## `if`

`if condition { ... }` runs the block when the condition is `true` and skips it when it is `false`. `else { ... }` runs otherwise, and `else if` chains another test. The condition must be a bool: the checker rejects one whose type it can see, and a non-bool reaching it at run time is `if needs true or false, got <kind>`. `else` must be on the line of the `}` before it.

```js
let n = 0
if n > 0 {
    print("positive")
} else if n < 0 {
    print("negative")
} else {
    print("zero")
}
```

```output
zero
```

### `if let`

`if let pattern = value { ... }` runs the block when the value matches the [pattern](03-expressions.md#match), with the names it binds. A name alone fits every value but `none`, and has the type without the `?` in the block. `else` runs when the pattern does not fit, and both kinds of `if` may stand in one chain.

```js
enum Reply {
    Text(string)
    Empty
}

fn show(reply: Reply, name: string?) -> string {
    if let Text(words) = reply {
        return words
    } else if let known = name {
        return "nothing from ${known}"
    }
    return "nothing"
}
print(show(Reply.Text("hi"), none), show(Reply.Empty, "Ana"), show(Reply.Empty, none))
```

```output
hi nothing from Ana nothing
```

A pattern that fits every value of the type is the error `this pattern takes every value, so there is nothing to test, use a plain 'let'`.

## `while`

`while condition { ... }` tests the condition, runs the block if it is `true`, and repeats. The condition must be a bool, with the message `while needs true or false, got <kind>`.

`while let pattern = value { ... }` evaluates the value before each pass and runs the block as long as it fits, as `if let` does:

```js
let left = [1, 2, 3]
while let [first, ..rest] = left {
    print(first, rest)
    left = rest
}
```

```output
1 [2, 3]
2 [3]
3 []
```

## `for`

`for name in value { ... }` runs the block once for each item of a list or a set, each key of a map or each character of a string, with `name` bound to it in a new scope for each pass.

- A list is evaluated once, then read by position on each pass, so items pushed during the loop are visited, and items removed are not. The loop ends when the position reaches the list's current length.
- A string is split into its characters when the loop starts; changing the variable that held it does not change the loop.
- `start..end` counts from `start` up to `end - 1`, `start..=end` up to `end`, and `start..end by step` in steps, down when `step` is negative. [Ranges](03-expressions.md#ranges) has the rules. The ends and the step are evaluated once, before the first pass, and no list is made.
- `range(end)` is `0..end`, and `range(start, end)` is `start..end`. Any other count or kind of arguments is `range expects one or two numbers: range(end) or range(start, end)`.
- The keys of a map and the items of a set are taken when the loop starts, in the order they were added. What the body adds is not visited, and what it removes still is.
- Assigning to the loop name changes only that name, not the list.
- The loop name does not exist after the loop. A name of the same spelling outside the loop is untouched.
- A record is the error `for needs a list or a string, got record, try 'for key in keys(record)'`, and any other value `for needs a list or a string, got <kind>`.

```js
let items = [1, 2, 3]
for item in items {
    if item == 1 {
        push(items, 4)
    }
    print(item)
}
let letter = "outer"
for letter in "hé" {
    print(letter)
}
print(letter, range(2, 5), range(3, 1))
```

```output
1
2
3
4
h
é
outer [2, 3, 4] []
```

`for a, b in value { ... }` gives two names on each pass:

| `value` | `a` | `b` |
|---|---|---|
| a list | the position, from 0 | the item |
| a string | the position, from 0 | the character |
| a record | the name of the field, a string | its value |

The fields come in the order they were written, with the values they had when the loop started. Anything else is the error `for needs a list, a string or a record, got <kind>`.

```js
for i, name in ["ana", "ben"] {
    print(i, name)
}
for field, value in { x: 3, y: 4 } {
    print(field, value)
}
for n in 10..=0 by -5 {
    print(n)
}
```

```output
0 ana
1 ben
x 3
y 4
10
5
0
```

In place of the name there may be a pattern of fields or items, which takes each item apart as [`let`](#taking-a-value-apart) does:

```js
for { name, sizes: [first, ..] } in [{ name: "a", sizes: [1, 2] }, { name: "b", sizes: [3] }] {
    print(name, first)
}
```

```output
a 1
b 3
```

Each pass has its own binding of the loop name, so a function made in the loop keeps the value of its own pass:

```js
let makers = []
for i in [1, 2, 3] {
    push(makers, fn() {
        return i
    })
}
print(makers[0](), makers[2]())
```

```output
1 3
```

## `break` and `continue`

`break` leaves the innermost loop at once. `continue` skips the rest of the block and goes to the next pass of the innermost loop: the next item of a `for`, or the test of a `while`. Both apply only to the loop they are written in, so a function body inside a loop starts with no loop around it. Either one outside a loop is the error `'break' can only be used inside a loop`, found before the program starts.

```js
let n = 0
while true {
    n = n + 1
    if n == 2 {
        continue
    }
    if n > 3 {
        break
    }
    print(n)
}
```

```output
1
3
```

```js
while true {
    fn stop() {
        break
    }
}
```

```error
error[K105]: 'break' can only be used inside a loop
 --> main.kp:3
  |
3 |         break
  |         ^^^^^
```

## `return`

`return value` ends the function it is written in and gives `value` to the caller; `return` alone gives `none`, and so does reaching the end of the body. `return` outside a function is the error `'return' can only be used inside a function`. What the checker requires of a function's returns is in [Types](02-types.md#results).

## Scope

Every block, the body of `if`, `else`, `while` and `for` as well as a function's body, starts a new scope. A name bound with `let` in a block exists from its `let` to the end of that block. A `let` inside a block may reuse a name from an outer scope; it hides the outer one until the block ends and does not change it.

```js
let a = 1
if true {
    let a = "inner"
    print(a)
}
print(a)
```

```output
inner
1
```

```js
if true {
    let b = 1
}
print(b)
```

```error
error[K201]: 'b' is not defined
 --> main.kp:4
  |
4 | print(b)
  |       ^
```

Names bound by `let` and `fn` at the top level of a file, outside every block, are global. A global is looked up when the code that uses it runs, so a function may use a global that is bound after the function is declared, as long as it is called after the binding has run:

```js
fn show() {
    print(later)
}

let later = "bound after show"
show()
```

```output
bound after show
```

A `fn` declaration binds its name when the statement runs, like `let`. The checker rejects code outside every function that uses a global above the statement that binds it; a function body may use it, and the call fails at run time only if it runs before the binding has:

```js
print(twice(2))
fn twice(n: number) -> number {
    return n * 2
}
```

```error
error[K202]: 'twice' is not defined until line 2
 --> main.kp:1
  |
1 | print(twice(2))
  |       ^^^^^
```

Inside a function, a name that is not a parameter or a local of that function refers to the enclosing function's variable of that name, or to a global. Functions keep the variables they refer to, as Functions and contracts describes.
