# 9. Contracts

A contract is what a function says about itself: what it needs, what it promises, and a few examples of it working. Khipu checks the first two while the program runs, and runs the examples on demand.

## requires and ensures

Contract lines go between the signature and the opening brace of the body:

```js
fn divide(a: number, b: number) -> number
    requires b != 0
    ensures Math.abs(result * b - a) < 0.001
    example divide(10, 2) == 5
{
    return a / b
}

print(divide(10, 2))
```

```text
5
```

`requires` is checked on every call, before the body runs. `ensures` is checked on every return, and inside it `result` is the value being returned. A function can have several of each.

`ensures result * b == a` would promise too much here. Numbers are rounded, so `1 / 161 * 161` is `0.9999999999999999`, and the program would stop at a division that is right.

A broken `requires` blames the caller, and names the rule and the values:

If `divide` is called with `b` equal to 0, the program stops there:

```text
error[K501]: divide requires b != 0 (a = 3, b = 0)
 --> shop.kp:12
   |
12 | print(divide(total, count))
   |       ^^^^^^^^^^^^^^^^^^^^
```

A broken `ensures` blames the function, pointing at its body: `bad ensures result > 100, but it returned 1`.

That makes a contract more useful than a comment: when someone changes a function and the new version breaks what its callers rely on, the program stops at the exact call and says which promise failed.

## example

An `example` line is an expression that must be true. It does not run in a normal program run, so it costs nothing. `khipu test` evaluates every example and reports the ones that fail.

```js
fn clamp01(x: number) -> number
    ensures result >= 0 && result <= 1
    example clamp01(5) == 1
    example clamp01(-2) == 0
    example clamp01(0.25) == 0.25
{
    if x < 0 {
        return 0
    }
    if x > 1 {
        return 1
    }
    return x
}

print(clamp01(0.5))
```

```text
0.5
```

Run `khipu test file.kp` to see:

```text
file.kp
  ✓ clamp01: clamp01(5) == 1
  ✓ clamp01: clamp01(-2) == 0
  ✓ clamp01: clamp01(0.25) == 0.25

3 passed, 0 failed
```

`khipu test --json file.kp` prints the same results as one line of JSON per test, for an editor or a script to read.

A failing example shows what it expected:

```text
  ✗ d: d(10) == 11
error[K503]: expected 11, got 10
```

## Holes

A `?` stands for an expression you have not written yet. The rest of the file is still checked, and `khipu check` tells you what belongs there:

```js
fn shipping(weight: number, express: bool) -> number
    requires weight > 0
    ensures result >= 5
{
    if express {
        return 20 + weight
    }
    return ?
}

print(shipping(2, true))
```

```text
hole: this should be number
 --> shipping.kp:8
  |
8 |     return ?
  |            ^
  = shipping requires weight > 0
  = shipping ensures result >= 5
  = in scope: weight: number
```

The program above prints `22`, since that call never reaches the hole. One that does stops with `reached a '?'`, and a test that does is listed as waiting for it.

## Random calls

Examples check the inputs you thought of. For a function with `requires` or `ensures`, `khipu test` also makes up a thousand inputs of the right types and checks that the contract holds:

```js
fn largest(numbers: list<number>) -> number
    requires numbers.len() > 0
    ensures numbers.contains(result)
{
    let best = 0
    for n in numbers {
        if n > best {
            best = n
        }
    }
    return best
}

print(largest([3, 8, 5]))
```

This works for `[3, 8, 5]`, but the test finds a list where it does not, and shrinks it to the smallest one:

```text
  ✗ largest: largest([-1])
error[K502]: largest ensures numbers.contains(result), but it returned 0
```

`best` should start at `numbers[0]`, not at 0. Paste the call into an `example` to keep it checked: `example largest([-1]) == -1`.

A function that writes files, uses the network, prints or changes a global is never called this way. It is listed with the reason, as in `- save: no random calls, it uses File`.

A call that never ends is a failure too, with the loop it was in. A function that is only slow for large inputs is listed as `- count_up: calls run too long to test`, with one such call. Then nothing is known about it: a smaller bound in its `requires`, such as `n < 1000`, lets `khipu test` finish.

## Two functions that undo each other

A program that stores or sends something has a pair of functions: one writes a text, the other reads it. Nothing makes the two agree, but two small functions with a contract let `khipu test` look for a value on which they do not:

```js
fn two(n: number) -> string {
    if n < 10 {
        return "0${n}"
    }
    return "${n}"
}

fn write_time(minutes: number) -> string
    requires minutes >= 0 && minutes < 1440 && minutes == minutes.floor()
{
    return two((minutes / 60).floor()) + ":" + two(minutes % 60)
}

fn read_time(text: string) -> number?
    example read_time("07:05") == 425
{
    let parts = text.split(":")
    if parts.len() != 2 {
        return none
    }
    let hours = parts[0].to_number()
    let minutes = parts[1].to_number()
    if hours == none || minutes == none {
        return none
    }
    return (hours ?? 0) * 60 + (minutes ?? 0)
}

fn comes_back(minutes: number) -> bool
    requires minutes >= 0 && minutes < 1440 && minutes == minutes.floor()
    ensures result
{
    return read_time(write_time(minutes)) == minutes
}

fn changed(text: string, at: number, cut: bool, put: string) -> string {
    let start = at.abs().floor() % (text.len() + 1)
    let end = start
    if cut {
        end = start + 1
    }
    return text.slice(0, start) + put + text.slice(end, text.len())
}

fn settles(minutes: number, at: number, cut: bool, put: string) -> bool
    requires minutes >= 0 && minutes < 1440 && minutes == minutes.floor()
    ensures result
{
    let text = changed(write_time(minutes), at, cut, put)
    let back = read_time(text)
    return back == none || read_time(write_time(back ?? minutes)) == back
}
```

```error
error[K501]: write_time requires minutes >= 0 && minutes < 1440 && minutes == minutes.floor() (minutes = 42000)
  --> main.kp:51
   |
51 |     return back == none || read_time(write_time(back ?? minutes)) == back
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   = with text = "700:00", back = 42000
   = in settles(minutes = 0, at = 0, cut = false, put = "7")
```

`comes_back` says that a time that was written is read as the same time. It has the `requires` of the writer, since only those times are meant to be written. It could be an `ensures read_time(result) == minutes` on `write_time` itself, but then the program would read every time it ever writes.

`settles` is about texts the writer did not make, such as a file that somebody edited. `changed` takes a written time and puts something in at one place, or takes a letter out, and `khipu test` makes up the place and the letters. The reader may refuse the result with `none`. If it gives a time, that must be one that the writer accepts and that comes back. Here it is not:

```text
  ✓ comes_back: 1000 random calls
  ✗ settles: settles(0, 0, false, "7")
```

A `7` in front of `00:00` makes `700:00`, and `read_time` says that this is minute 42000. It never asks whether there is such an hour. `7:05` for `07:05` is no failure: the reader takes another spelling of the same time, and it should be free to.

Some formats have only one way to write each value. For those, ask for more, and let the last line of `settles` be `return back == none || write_time(back ?? minutes) == text`. Then `7:05` is a failure too.

Three things to know:

- Both functions have to be in the file you test, since `khipu test` does not call a function that uses an import.
- The reader has to refuse with `none`. One that stops with an error, as `Json.parse` does, fails `settles` at the first text it cannot read.
- What both sides get wrong in the same way still comes back. Keep an `example` or two with the text written out.

## What a function costs

A function can be right and still be too slow. `costs` says how its work grows with its arguments, and `khipu test` holds it to that:

```js
fn unique(names: list<string>) -> list<string>
    costs len(names)
{
    let seen: list<string> = []
    for name in names {
        if !seen.contains(name) {
            seen.push(name)
        }
    }
    return seen
}

print(unique(["ana", "ben", "ana"]))
```

With three names nobody notices, but `contains` looks through the whole list on every turn. The test calls `unique` with 16 names, then 32, up to 4096, and counts the work:

```text
  ✗ unique: costs len(names)
error[K505]: unique costs len(names), but 8 times len(names) took 62 times the work, like len(names) * len(names)
```

Sorting first, so that equal names stand side by side, brings it down to `costs len(names) * log(len(names))`:

```js
fn unique(names: list<string>) -> list<string>
    costs len(names) * log(len(names))
{
    let seen: list<string> = []
    let last = ""
    for name in names.sorted() {
        if seen.len() == 0 || name != last {
            seen.push(name)
        }
        last = name
    }
    return seen
}

print(unique(["ana", "ben", "ana"]))
```

A cost is made of numbers, number parameters, `len(...)` and `log(...)`, added and multiplied. `costs 1` says that the size of the arguments makes no difference. Because the test counts work instead of timing it, the answer is the same on a busy laptop and in a build.

## Contracts first

A function with contract lines can leave out its body until you are ready to write it:

```js
fn discount(price: number, percent: number) -> number
    requires percent >= 0 && percent <= 100
    ensures result <= price
    example discount(200, 10) == 180
```

`khipu check` already checks the types in it, and `khipu test` lists it as work to do rather than as a failure:

```text
shop.kp
  ○ discount is unimplemented
  ○ discount: discount(200, 10) == 180, which needs discount

0 passed, 0 failed, 1 unimplemented
```

Write the body, and the example starts to count. A program that calls the function before then stops with `discount has no body yet`.

## What a function uses

A contract says what a function gives back. `uses` says what it reaches on the way: `File`, `Http`, `Process`, `Database`, `Redis` or `Time`.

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

Once one function in a file has a `uses`, the checker holds every other one to it: if `longest` read a file, or called `load`, it would be an error until its signature said so. That keeps the part of a program that computes apart from the part that touches the world, and the part that computes is the one that is easy to test. `uses none` is for a file where nothing should touch it at all.

`uses` tells a reader. To hold a program to it, start it with a list: `khipu --allow file=notes.txt main.kp` can reach that one file and nothing else, whatever its signatures say, and `khipu --allow none main.kp` nothing at all.

## test blocks

For anything bigger than a one-liner, write a `test` block. It has a name and a body, and uses `assert` and `assert_eq`:

```js
fn add(a: number, b: number) -> number {
    return a + b
}

test "adds numbers" {
    assert_eq(add(2, 3), 5)
    assert(add(-1, 1) == 0, "should cancel out")
}

test "adds fractions" {
    assert_eq(add(0.5, 0.25), 0.75)
}
```

`assert_eq(actual, expected)` fails with `expected 2, got 1` on the line of the assertion, and `assert(condition, message)` fails with your message. A normal run of the file checks every `test` block but runs none, so tests can live right beside the code they check. `khipu test file.kp` runs them, counts passes and failures, and exits with an error if any failed, so it works as a step in a commit hook or a build.

A test can also check that something is refused. Write `fails` after its name, with a piece of the error message that must come:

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

The test passes because the call stops with that error. It fails if the call goes through, or if some other error comes first, and then that error is shown. The first error ends the test, so each refused call gets a test of its own.

Tests that change something shared can start fresh each time. `before { ... }` runs before every test of the file, and `after { ... }` after it, even if it failed:

```js
let basket: list<string> = []

before {
    basket = ["tea"]
}

test "adds" {
    push(basket, "bread")
    assert_eq(basket, ["tea", "bread"])
}

test "starts with tea" {
    assert_eq(basket, ["tea"])
}
```

A value too long to write into a test, such as a page of HTML, can be kept in a file instead. `assert_snapshot("page", render(order))` compares it with `snapshots/<your file>/page.txt`, and `khipu test --update` writes that file. Read it once, commit it, and from then on every change to the page shows up as a failing test with the lines that differ.

As a program grows, `khipu test` without a file tests all of it, `khipu test --only basket` only the tests with that word in their name, and `khipu test --slowest` says which ones take the time. If a test fails only now and then, `khipu test --record tapes` runs it again until it does and keeps a recording that `khipu replay` repeats exactly.

## Exercises

1. Write `sqrt_of(x: number) -> number` that `requires x >= 0` and `ensures result * result` is close to `x` (compare with a small tolerance, written as `Math.abs(result * result - x) < 0.001`), and prints `sqrt_of(16)`.
2. Add two `example` lines to a function `double(n)` and run `khipu test`.
3. Write a `test` block for a function `is_even(n)` that checks `4` and `7`.

### Solutions

```js
fn sqrt_of(x: number) -> number
    requires x >= 0
    ensures Math.abs(result * result - x) < 0.001
{
    return Math.sqrt(x)
}

print(sqrt_of(16))
```

```js
fn double(n: number) -> number
    example double(2) == 4
    example double(0) == 0
{
    return n * 2
}

print(double(21))
```

```js
fn is_even(n: number) -> bool {
    return n % 2 == 0
}

test "is_even" {
    assert(is_even(4), "4 is even")
    assert(!is_even(7), "7 is odd")
}
```
