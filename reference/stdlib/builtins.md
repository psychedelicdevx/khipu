# Built-in functions

These are called by name, with nothing before them. `keys` is on the page about [records](records.md), the functions for tasks on the page about [tasks and channels](channels.md), and `input` with [`Process`](process.md).

## print

```text
fn print(values: any...)
```

Writes its arguments on one line of standard output, with a space between them. A string is written as it is; inside a list or a record it is written with quotes. With no arguments it writes an empty line.

```js
print("total:", 3, true, none)
print(["a", 1], { name: "Ada" })
```

```output
total: 3 true none
["a", 1] {name: "Ada"}
```

It accepts every value and never fails.

## len

```text
fn len(value: string | list | map | set | record | bytes) -> number
```

The number of characters in a string, items in a list or a set, keys in a map, fields in a record or bytes in `bytes`. A character is a Unicode code point, so an accented letter counts once and an emoji made of several code points counts for each.

```js
print(len("héllo"), len([1, 2, 3]), len({ a: 1 }), len("héllo".to_bytes()))
```

```output
5 3 1 6
```

| Case | Error |
|---|---|
| any other value | `len needs a list, a map, a set, a string, bytes or a record, got number` |

## push

```text
fn push(list: list<T>, item: T)
```

Adds an item to the end of the list it is given, which is changed, and gives `none`. `items.push(item)` does the same.

```js
let names = ["Ada"]
push(names, "Grace")
print(names)
```

```output
["Ada", "Grace"]
```

| Case | Error |
|---|---|
| something other than a list | `push needs a list, got number` |

A `for` loop over a list that is pushed to while it runs visits the new items too, so a loop that pushes on every turn never ends.

## range

```text
fn range(end: number) -> list<number>
fn range(start: number, end: number) -> list<number>
```

A list of the whole numbers from `start`, or from 0, up to but not including `end`. When `end` is not above `start` the list is empty; `range` never counts down.

```js
print(range(4), range(2, 5), range(5, 2))
```

```output
[0, 1, 2, 3] [2, 3, 4] []
```

| Case | Error |
|---|---|
| a number that is not whole | `range needs whole numbers` |
| no arguments, more than two, or one that is not a number | `range expects one or two numbers: range(end) or range(start, end)` |

Only the two ends are kept, so `for i in range(1000000000)` takes no more memory than `range(10)`. The numbers are stored one by one once the list is changed, as by `push`.

## assert

```text
fn assert(condition: bool)
fn assert(condition: bool, message: string)
```

Does nothing when the condition is `true`. When it is `false` it stops the program, or fails the test it is in, with the message.

```js
let stock = 0
assert(stock >= 0)
assert(stock > 0, "nothing left to sell")
```

```error
error[K503]: assertion failed: nothing left to sell
 --> main.kp:3
  |
3 | assert(stock > 0, "nothing left to sell")
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

| Case | Error |
|---|---|
| `false` | `assertion failed`, or `assertion failed: ` and the message |
| something other than a bool | `assert needs a bool, got number` |

## assert_eq

```text
fn assert_eq(actual: any, expected: any)
```

Stops the program, or fails the test, unless the two are equal, and shows both. Lists, records and structs are equal when what they hold is.

```js
assert_eq([1, 2].map(fn(n: number) -> number { return n * 2 }), [2, 4])
assert_eq("a,b".split(",").len(), 3)
```

```error
error[K503]: expected 3, got 2
 --> main.kp:2
  |
2 | assert_eq("a,b".split(",").len(), 3)
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

When the two together take more than a line, the message says only where they part first and in how many more places they do:

```js
let was = { name: "Ada Lovelace", address: { street: "12 St James's Square", city: "London" }, age: 36 }
let is = { name: "Ada Lovelace", address: { street: "12 St James's Square", city: "Paris" }, age: 37 }
assert_eq(is, was)
```

```error
error[K503]: expected "London", got "Paris" from character 1 at address.city, and 1 more place
 --> main.kp:3
  |
3 | assert_eq(is, was)
  | ^^^^^^^^^^^^^^^^^^
```

Two texts of several lines are compared line by line, `-` for what was expected and `+` for what came:

```js
assert_eq("one\ntwo\nthree", "one\n2\nthree")
```

```error
error[K503]: expected "2", got "two" on line 2 of the text
    one
  - 2
  + two
    three
 --> main.kp:1
  |
1 | assert_eq("one\ntwo\nthree", "one\n2\nthree")
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

## assert_snapshot

```text
fn assert_snapshot(name: string, value: any) uses File
```

Fails the test unless the value is what the file `snapshots/<tested file>/<name>.txt` holds. `khipu test --update` writes the file ([Snapshots](../05-functions-and-contracts.md#snapshots)).

```text
test "a report" {
    assert_snapshot("report", { total: 12, lines: ["tea 4", "bread 8"] })
}
```

| Case | Error |
|---|---|
| no file yet | `there is no snapshot '<name>' yet; khipu test --update writes <path>` |
| another value | `snapshot '<name>' differs: ` and where, as `assert_eq` says it |
| outside `khipu test` | `assert_snapshot needs khipu test, which knows where snapshots are` |
| a name with a `/` in it, or another character that is not allowed | `'name' should be up to 100 letters, digits, spaces, '-', '_' and '.', got "<name>"` |
