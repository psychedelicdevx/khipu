# 8. Tasks and channels

A task is a function running at the same time as the rest of the program. Tasks share nothing: every value given to a task or sent over a channel is copied. This chapter rests on `src/task.rs` (channels, `pack` and `unpack`, the workers and deadlock detection), the `select` statement in `src/parser.rs`, the built-ins `spawn`, `channel`, `send`, `receive`, `close` and `select#` in `src/value.rs` and `src/checker.rs`, and the time slices in `src/vm.rs`.

## The built-ins

| Call | Does | Checker type |
|---|---|---|
| `channel()` | makes a new, empty, open channel | `fn() -> channel` |
| `spawn(f, args...)` | starts a task that calls `f(args...)`, and returns `none` at once | `any` |
| `send(ch, value)` | copies `value` onto the end of the channel's queue and gives `true`; never waits; on a websocket or a stream of events, `false` when the other side has gone | `fn(channel, any) -> bool` |
| `receive(ch)` | takes the oldest value from the queue, waiting until there is one | `fn(channel) -> any` |
| `close(ch)` | closes the channel | `any` |

A channel's queue has no limit. Channels, like built-in functions, are not copied: a channel sent over a channel, given to a task, or captured by a function a task runs, is the same channel.

| Case | Error |
|---|---|
| `channel` with arguments | `channel expects 0 arguments, got 1` |
| `spawn` with nothing | `spawn needs a function to run` |
| `spawn` with something other than a function | `spawn needs a function, got number` |
| `spawn` with a built-in function | `spawn needs a function written in Khipu, got the built-in 'print'` |
| `send` with other than two arguments | `send expects 2 arguments, got 1` |
| `send` or `receive` on something other than a channel | `argument 1 of 'send' should be channel, got number` from the checker; `send needs a channel, got number` or `receive needs a channel, got number` at run time |
| `send` on a closed channel | `cannot send on a closed channel` |
| `close` with no arguments | `close expects a channel, or a websocket and an optional code and reason` |
| `close` on something other than a channel | `close needs a channel or a websocket, got number` |
| `close` on a channel with more arguments | `close on a channel takes no code or reason` |

`close` also takes a code and a reason when it closes a websocket; see [the book's chapter on the web](../book/13-the-web.md).

```js
let results = channel()

fn square(n: number) {
    send(results, n * n)
}

for n in range(1, 11) {
    spawn(square, n)
}

let total = 0
for _ in range(10) {
    total = total + receive(results)
}
print(total)
```

```output
385
```

## Running tasks

The program's top level runs on its own thread. Spawned tasks run on a pool of worker threads, one per core the system reports (four when it reports none), started at the first `spawn`. A task goes to an idle worker, or waits in a queue until a worker is free. Each worker runs many tasks, taking turns: a task gives up its turn when it waits on a channel or sleeps, after every 10000 function calls or backward jumps of a loop that the virtual machine runs, and when a loop running as native code has kept another task waiting for some milliseconds. A task that calculates for long therefore holds up neither the tasks that wait beside it nor a new task that runs another function. A new task of the same function waits, as in any queue, until a worker has finished one of them, and so does every new task when each worker already has four that calculate. Of two tasks of one worker that both run long loops with loops or calls inside them, the second may wait until the first has finished its loop. The order in which tasks run, and so the order of their output and of the values they send, is not fixed.

A task's loops are compiled to native code like any other loop (see [the book's chapter on performance](../book/14-performance.md)), each worker compiling its own copy, and give the same results as the virtual machine:

```js
fn count(limit: number) -> number {
    let total = 0
    let i = 0
    while i < limit {
        total = total + i % 7
        i = i + 1
    }
    return total
}

let ch = channel()
spawn(fn() {
    send(ch, count(3000000))
})
print(receive(ch) == count(3000000))
```

```output
true
```

 A task's calls nest up to the same limit as any other (see [Recursion](05-functions-and-contracts.md#recursion)).

When the checker can see the function's type, it checks the arguments of `spawn` as it checks a call, on the line of the `spawn`: `two expects 2 arguments, got 1`, `argument 1 of 'two' should be number, got string`. Otherwise a wrong number of arguments is an error in the task. `requires` clauses are checked as usual when the task starts.

## What is copied

`spawn` copies the function and its arguments, and `send` copies its value, at the moment of the call. The copy is deep:

- numbers, bools, `none`, strings and bytes are copied as they are;
- lists, records, struct instances and enum values are copied with everything they hold;
- a function is copied with the variables it captured and with a copy of the global variables of its module that it uses, itself or through what it calls, as they are at that moment; the other globals cost nothing;
- struct types and enum types are copied, so a copied instance keeps its methods, and compares equal to the original;
- built-in functions and channels are not copied: the copy refers to the same one.

Within one copy, a value reached twice is copied once and stays shared in the copy, so a list holding the same list twice still does so on the other side; but the copy shares nothing with the original. Nothing is refused: every value can be sent.

```js
let ch = channel()
let a = [1]
let pair = [a, a]
send(ch, pair)
let got = receive(ch)
push(got[0], 2)
print(got, pair)
```

```output
[[1, 2], [1, 2]] [[1], [1]]
```

Because the function is copied with the globals, a task works on its own copy of them: a change it makes is not seen by the program, and a change the program makes after the `spawn` is not seen by the task.

```js
let ch = channel()
let count = 0
let log = []

fn bump() {
    count = count + 1
    send(ch, [count, len(log)])
}

spawn(bump)
push(log, "after spawn")
print(receive(ch), count)
```

```output
[1, 0] 0
```

## `close`

Closing a channel marks it closed and wakes everything waiting on it. Closing it again does nothing. A closed channel still gives the values queued before it was closed; once they are gone, `receive` returns `none` at once, every time.

```js
let ch = channel()
send(ch, 1)
close(ch)
print(receive(ch), receive(ch), receive(ch))
send(ch, 2)
```

```error
error[K602]: cannot send on a closed channel
 --> main.kp:5
  |
5 | send(ch, 2)
  | ^^^^^^^^^^^
```

(`1 none none` has been printed to standard output by then.)

## `select`

```ebnf
select = "select" "{" arm { [ "," ] arm } [ "," ] "}" ;
arm    = [ name "=" ] "receive" "(" expression ")" "=>" ( block | statement ) ;
```

`select` waits on several channels at once and runs one arm. `select` is a contextual word: it starts a select statement only when `{` follows, and is an ordinary name anywhere else. Each arm names one channel; arms may be separated by line breaks or commas.

When it runs, `select` evaluates every arm's channel expression, in order, and then looks at the channels in the order of the arms. The first arm whose channel has a queued value, or is closed, is chosen: it takes the value (`none` from a closed, empty channel), binds it to the arm's name if there is one, and runs the arm's body. If no channel is ready, it waits until one of them gets a value or is closed, and then chooses again in arm order: if several became ready, the earliest arm wins, and if the value that woke it has already been taken by another task, it waits again.

- There is no fairness: when several channels are ready, the earliest arm always wins, so a channel that is always ready can keep later arms from ever running.
- There is no default arm: `select` always waits for a channel. To give up after a while, let one arm receive from [`Time.after`](stdlib/time.md#after), a channel that gets a value when the time is over.
- The arm's name is bound only inside its body.
- The same channel may appear in more than one arm; the first of them is the one chosen.

| Case | Error |
|---|---|
| an arm that does not start with `receive` | `expected receive(channel) at the start of a select arm, got 'print'` |
| no arms | `select needs at least one receive(channel) arm` |
| an arm's expression that is not a channel | `select can only receive from a channel, got number`, on the `select` line |

```js
let a = channel()
let b = channel()
send(a, "a1")
send(b, "b1")
send(a, "a2")

for _ in range(3) {
    select {
        x = receive(a) => print("a", x)
        y = receive(b) => print("b", y)
    }
}
```

```output
a a1
a a2
b b1
```

```js
let answers = channel()
spawn(fn() {
    Time.sleep(5)
    send(answers, "late")
})
select {
    answer = receive(answers) => print(answer)
    receive(Time.after(0.1)) => print("gave up")
}
```

```output
gave up
```

## Deadlock

When the program's top level waits on a channel, in `receive` or `select`, and every task that has been started and not finished is also waiting on a channel, nothing can ever send again. The program then stops with

```text
error[K601]: deadlock: every task is waiting on a channel that will never get a value
```

pointing at the line where the top level waits. Only the top level reports a deadlock. Tasks waiting forever while the top level is still running are not an error; they are stopped with the program when it ends, with the warning described in [When the program ends](#when-the-program-ends). Waiting on a websocket's channel is not counted as a deadlock, because the other side may still send, and neither is waiting for time to pass, with `Time.sleep`, `Time.after` or `Time.every`.

In a server the request handlers take the place of the top level. A handler that waits for a value is told of a deadlock only when the server runs as many handlers as it may, `max_handlers`, and all of them and every task are waiting, since any of them, or the next request, could send it. The error then belongs to that request, which is answered with status 500.

```js
let a = channel()
let b = channel()
spawn(fn() {
    receive(b)
    send(a, 1)
})
receive(a)
```

```error
error[K601]: deadlock: every task is waiting on a channel that will never get a value
 --> main.kp:7
  |
7 | receive(a)
  | ^^^^^^^^^^
```

## Errors in tasks

The whole program, the bodies of spawned functions included, is checked before it runs, so a type error in a task's function stops the program before any task starts. An error while a task runs stops the whole program at once with exit status 1, whatever the top level is doing, and adds `in a spawned task: ` to the message:

```js
let done = channel()

fn work(item: any) {
    print(1 + item)
}

spawn(work, "x")
receive(done)
```

```error
error[K305]: in a spawned task: cannot use '+' on number and string, use "${...}" to put values inside a string
 --> main.kp:4
  |
4 |     print(1 + item)
  |             ^
  = in work(item = "x")
```

When the error has no line, as for a wrong number of arguments to a spawned function whose type the checker cannot see, such as an `any` value or a record field, it is shown as line 0, without the source line.

Under `khipu test` the error fails the test that spawned the task, and the other tests [still run](05-functions-and-contracts.md#tests-that-spawn-tasks).

## When the program ends

The program ends when its top level finishes or stops with an error. Tasks still running or waiting at that moment are stopped: their remaining output never appears, and an error they would have hit is not reported. To wait for a task, receive from a channel it sends to when it is done. An error that stops the top level does the same: tasks are stopped, not waited for.

When the top level finishes without an error while tasks started with `spawn` are waiting on a channel, in `receive` or `select`, the program prints a warning on standard error naming the function each of them runs, in the order they were spawned, and still exits with status 0:

```text
warning: the program ended while 1 task was still waiting on a channel: waiter
```

or `2 tasks were` and a list such as `waiter, anonymous`. Before deciding, the program waits up to 50 milliseconds for every spawned task to either finish or wait on a channel, so a task that has not started yet gets to run up to its `receive`, and the report is the same on every run when the remaining tasks all end up waiting. A task that is still working after those 50 milliseconds is stopped, and a second warning names it:

```text
warning: the program ended while 1 task was still running: work
```

A task that sleeps, or waits on a timer among other channels, counts as still running. A task waiting on a websocket's channel or a subscription, and the tasks that answer a server's requests, are not reported.
