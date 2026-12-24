# 14. Performance

Khipu runs your program on a bytecode interpreter, and compiles the parts that it can prove are plain arithmetic to machine code while the program runs. You do not ask for this and nothing about the program changes. This chapter says which code gets the fast path, so you can write for it when speed matters.

## What qualifies

A function is compiled when every value it touches is one the compiler can lay out exactly:

- numbers and bools, with arithmetic, comparisons, `&&` `||` `!`, `let`, assignment, `if`, `while`, `for`, `break`, `continue` and `return`;
- lists of numbers and lists of bools that come in from outside: indexing, assigning by index, `len`, `push` and `for item in list`;
- structs whose fields are numbers or bools, built, read and written inside the function and passed to and returned from other functions that qualify;
- records whose fields are numbers or bools, built or passed in, read but not written, and returned;
- global variables that hold numbers or bools, read and written;
- calls to other functions that qualify, itself included, including functions that return nothing;
- `requires` and `ensures` whose conditions use only the things above.

These all qualify:

```js
fn fib(n: number) -> number {
    if n < 2 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}

fn collatz_steps(start: number) -> number {
    let n = start
    let steps = 0
    while n != 1 {
        if n % 2 == 0 {
            n = n / 2
        } else {
            n = 3 * n + 1
        }
        steps = steps + 1
    }
    return steps
}

let moves = 0

fn step(x: number, y: number) {
    moves = moves + 1
    return { x: x + 1, y: y * 2 }
}

let total = 0
for i in range(1000) {
    let p = step(i, 1)
    total = total + p.x + p.y
}

print(fib(30))
print(collatz_steps(27))
print(total)
print(moves)
```

```text
832040
111
502500
1000
```

The compiler ([Cranelift](https://cranelift.dev)) runs the 1,024th time such a function is called, or on the first call if the function contains a loop. From then on the call runs natively: `fib(32)` goes from 165 ms to 24 ms. Writing out every parameter and return type does not make a function compile sooner: compiling costs about 60 microseconds a function, which a function called a handful of times never earns back.

## Loops too

A `while` or `for` loop is compiled the first time it is reached, wherever it appears, even at the top level of a program, when its variables hold numbers, bools, lists of numbers or bools, or records of numbers and bools. Number and bool variables go in and their final values come back out; lists and records are used in place:

```js
let total = 0
for i in range(1000000) {
    total = total + i % 7
}
print(total)

let limit = 100
let flags = []
for i in range(limit) {
    push(flags, true)
}
let primes = 0
for n in range(2, limit) {
    if flags[n] {
        primes = primes + 1
        let m = n * n
        while m < limit {
            flags[m] = false
            m = m + n
        }
    }
}
print(primes)
```

```text
2999997
25
```

`loop` in the benchmark suite goes from 341 ms to 26 ms this way, `mandelbrot` from 78 ms to 7 ms, and `sieve` from 190 ms to 20 ms.

## What does not qualify, and why

Enums, lists of strings or records, a list made inside the function, writing a field of a record, `print`, calls to functions that do not qualify, and most uses of strings and closures all stay on the bytecode. A function that does that is not wrong or slow in an absolute sense, it is simply interpreted. Compare:

```js
fn sum_list(items: list<number>) -> number {
    let total = 0
    for item in items {
        total = total + item
    }
    return total
}

fn count_long(words: list<string>) -> number {
    let count = 0
    for word in words {
        if word.len() > 3 {
            count = count + 1
        }
    }
    return count
}

print(sum_list([1, 2, 3, 4]))
print(count_long(["a", "tree", "house"]))
```

```text
10
2
```

`sum_list` qualifies; `count_long` reads strings, so it runs on the interpreter. Both give the right answer, and both are fine for small inputs.

The reason is that native code is only safe where the compiler knows the exact shape of every value. Numbers and bools have one. A list of numbers or bools is a block of memory the compiled code can index directly, and a list of lists is read through a table of its rows. A list of instances of one struct whose fields hold numbers and bools is copied into a table, one row per instance, when the loop starts, and the fields the loop wrote are copied back when it ends. The fields of a record, or of one struct instance held in a variable, are checked against the shape the code was compiled for each time it is entered. Strings have one narrow case: a loop that builds a string from literals and numbers and only asks for its `len` keeps it in a native buffer. A string that comes into the loop, like each `word` in `count_long`, keeps the loop on the interpreter. A closure kept in a variable and called in a loop is compiled too, with the numbers and bools it captured loaded before the loop and stored back after; a closure that captured anything else stays on the bytecode.

A contract costs about what the same test written as an `if` costs, with one exception. A broken contract is reported by the bytecode, which runs the call or the loop again to word the message, and that is only possible when nothing was written into a list before it. So an `ensures` on a function that writes to a list, and a loop that writes to a list and calls a function with a contract, stay on the bytecode. Writes to global variables do not matter here.

## Falling back

Nothing about the program changes when native code applies, and nothing breaks when it cannot:

- Arguments or variables of another type fall back to the bytecode, and so does a record that has lost a field, or whose field now holds another kind of value, since the code was compiled.
- Too much recursion is still an error on the right line, `too much recursion: more than 10000 calls deep`.
- A native loop with a fractional or infinite bound falls back, so `range needs whole numbers` is reported on the right line.
- A list index out of range, or a bound like that, after native code has already written into or pushed onto a list does not fall back, since running the function again would write twice: the error comes from the native code, with the same message and line the bytecode would give, and the globals and loop variables it changed keep the values they had at that point.
- Reassigning a global function, or defining your own `range`, `len` or `push`, throws the native code that used it away.

## Tasks

Loops inside spawned tasks are compiled to native code like any other, each worker compiling its own copy. Tasks still take turns, every 10000 calls or backward jumps of the bytecode they run, and in native code a few milliseconds after another task has begun to wait.

## Practical advice

- Put hot work in small functions over numbers, bools, number lists and records of numbers. Keep strings and printing outside of them.
- `range` counts on demand, and a list of nothing but numbers or bools is stored compactly, so large numeric lists are cheaper than they look.
- In the browser, the same functions are compiled to WebAssembly when the page is built.
- Measure before you worry. A sustained run on the benchmark suite beats Python on all 18 benchmarks and Node on 14 of 18; strings, closures, lists of lists and the thread pool are where it is still slower than Node. The numbers and method are in `docs/benchmarks.md`.

## Exercises

1. Write a function `is_prime(n: number) -> bool` that qualifies for native code, and count the primes below 100.
2. Does a function that calls `print` qualify? What would you change to keep the arithmetic fast?
3. Why does `count_long` above not qualify, and what would you pass instead to use native code?

### Solutions

```js
fn is_prime(n: number) -> bool {
    if n < 2 {
        return false
    }
    let d = 2
    while d * d <= n {
        if n % d == 0 {
            return false
        }
        d = d + 1
    }
    return true
}

let count = 0
for n in range(100) {
    if is_prime(n) {
        count = count + 1
    }
}
print(count)
```

No: `print` is not a number or bool operation. Return the number from the function and print it outside.

It reads strings. Work out the lengths where the words are made and pass a `list<number>` of them: counting the ones above 3 in that list qualifies.
