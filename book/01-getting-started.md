# 1. Getting started

Khipu looks like JavaScript with the sharp edges filed off. It has no `null` and `undefined` (just `none`), no truthiness, no silent conversion between types, and it checks types before your program runs. It also runs tasks on every core of your machine, which chapter 10 covers.

## Install

To try the first chapters without installing anything, use the [playground](https://psychedelicdevx.github.io/khipu/playground/), which runs Khipu in your browser. It has no files, tasks or servers; those need the installed command.

To install it you need [Rust](https://rustup.rs). Then:

```bash
git clone https://github.com/psychedelicdevx/khipu.git
cd khipu
cargo install --path .
```

Only `khipu web` (chapter 13) needs one more thing, the web runtime. Build it once and install again:

```bash
rustup target add wasm32-unknown-unknown
scripts/build-playground.sh
cargo install --path .
```

## Run a file

Khipu files end in `.kp`. Make a file called `hello.kp`:

```js
let name = "world"
print("hello, ${name}")
```

Run it:

```bash
khipu hello.kp
```

```text
hello, world
```

A line to try something needs no file: `khipu -e 'print(1 + 2)'` prints `3`.

`print` takes any number of values and writes them on one line, separated by spaces.

## Mistakes show where they happen

Errors name the problem and point at the line:

```text
error[K301]: 'total' should be number, got string
 --> shop.kp:2
  |
2 | let total: number = "free"
  |     ^^^^^
```

Many mistakes like this one are found before the first line runs, because Khipu checks the whole program first. Chapter 6 explains how. `khipu check shop.kp` does only that checking, without running anything, which is handy for a program that serves or waits for input.

A mistake found while the program runs, inside a function, also shows the calls that led to it, with the value each parameter had:

```text
error[K401]: index 5 is out of range, the length is 3
 --> shop.kp:2
  |
2 |     return prices[5]
  |     ^^^^^^^^^^^^^^^^
  = in last_price(prices = [1, 2, 3]), called on line 6
```

Another program can read the same errors as JSON: `khipu --json shop.kp` prints each one as a line of JSON instead.

## The prompt

Run `khipu` with no file to get an interactive prompt. Each line you type is run, and the value of an expression is printed back:

```text
> 1 + 2
= 3
> let x = 4
> x * 2
= 8
```

Variables stay defined from one line to the next, and `_` is the last value. A block can span several lines: the prompt waits until your brackets are closed. A mistake prints an error and leaves the prompt ready for the next line, and Ctrl-C stops a program that runs too long without losing what you defined.

The Up key brings back earlier lines, also those of last week, and Tab completes a name. Lines that start with a colon are commands for the prompt itself:

```text
> let words = ["two", "three"]
> :type words.map(len)
list<number>
> :doc words.join
fn list.join<T>(self: list<T>, separator: string) -> string
    example ["a", "b"].join(",") == "a,b"
```

`:load shop.kp` runs a file as if you had typed it, `:save shop.kp` writes what you typed to a new file, and `:help` lists the rest. The whole list is in [Tooling](../docs/tooling.md#the-prompt).

## Format your code

`khipu fmt` rewrites a file into the one standard layout: four-space indents, no semicolons, comments kept.

```bash
khipu fmt hello.kp
khipu fmt --check hello.kp
```

The second form changes nothing and exits with an error if the file is not already formatted, which is handy in a pre-commit hook. The code in this book is in `khipu fmt` style.

## Finding a command

`khipu --help` lists the commands, and `khipu help fmt` says what one of them does. A mistyped command is an error that names the one you may have meant.

## Comments

A comment starts with `//` and runs to the end of the line. A longer one stands between `/*` and `*/`, and putting those two around a piece of code takes it out for a while, even if it has comments of its own.

## Exercises

1. Write a program that prints `Khipu` followed by the number `2026` on one line, using `print` with two values.
2. Write a program using `${}` that prints `2 plus 3 is 5`, where the 5 is computed by the program.
3. Open the prompt, define `let r = 3`, and compute `r * r * 3.14159`. The answer is `28.27431`.

### Solutions

```js
print("Khipu", 2026)
```

```js
print("2 plus 3 is ${2 + 3}")
```

For the third, `r * r * 3.14159` gives `28.27431`. Numbers are ordinary floating point, as in JavaScript.
