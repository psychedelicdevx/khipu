# 10. Tasks and channels

Khipu runs lightweight tasks on every core of your machine. Tasks never share values. They talk through channels, and everything sent over a channel is copied, so two tasks cannot race on the same data.

## spawn, channel, send, receive

`channel()` makes a channel. `spawn(f, args...)` starts a task running `f` with those arguments. `send(ch, value)` puts a value on a channel, and `receive(ch)` waits for one:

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

```text
385
```

Ten tasks run `square` in whatever order the cores get to them. The main program waits at `receive` until ten answers have arrived. The sum does not depend on the order, but the order of arrival does, so do not rely on it.

Tasks are cheap: fifty thousand can be waiting at once in about 300 MB. A long-running task gives the others a turn as it calls functions and goes round loops on the bytecode. A loop compiled to native code, described [below](#loops-in-tasks-run-natively), runs to its end before the task gives up its turn.

## Values are copied

A task receives its own copy of the values it is given, and a value sent over a channel is copied too. A task changing a list cannot affect the original:

```js
let log = []
let done = channel()

fn work() {
    push(log, "from the task")
    send(done, log)
}

spawn(work)
let seen = receive(done)
print(seen, log)
```

```text
["from the task"] []
```

The task's `log` and the main program's `log` are different lists. If you want an answer back, send it.

## Workers and a job queue

A common shape is a few workers all taking jobs from one channel and answering on another:

```js
let jobs = channel()
let results = channel()

fn worker() {
    while true {
        let n = receive(jobs)
        if n == none {
            return
        }
        send(results, n * n)
    }
}

for _ in range(3) {
    spawn(worker)
}

for n in range(1, 7) {
    send(jobs, n)
}
close(jobs)

let answers = []
for _ in range(6) {
    push(answers, receive(results))
}
print(answers.sorted())
```

```text
[1, 4, 9, 16, 25, 36]
```

The answers come back in any order, so the program sorts them before printing. `close(jobs)`, described [below](#closing-a-channel), tells the workers there are no more jobs: `receive` then gives `none` and each worker returns. The program ends when the main program ends, whatever its tasks are doing, so without the `close` the workers would be stopped while still waiting for jobs, and Khipu would print a warning naming them, such as `warning: the program ended while 3 tasks were still waiting on a channel: worker, worker, worker`.

## select

`select` waits on several channels at once and runs one arm. It looks at the channels in the order of the arms and takes the first one that has a value queued, or is closed; if none has, it waits until one does and looks again in the same order. So when several channels have values, the earliest arm always wins, not the channel whose value arrived first. An arm can bind the value (`name = receive(ch) => ...`) or ignore it:

```js
let numbers = channel()
let words = channel()

fn speak() {
    send(words, "hello")
}

spawn(speak)

select {
    n = receive(numbers) => print("a number", n)
    w = receive(words) => print("a word", w)
}
```

```text
a word hello
```

Here only `words` ever receives something, so that is the arm that runs. A worker that wants to be told when to stop uses a second channel for it:

```js
let jobs = channel()
let quit = channel()
let finished = channel()

fn worker() {
    while true {
        select {
            job = receive(jobs) => print("working on", job)
            receive(quit) => {
                send(finished, true)
                return
            }
        }
    }
}

spawn(worker)
send(jobs, "the report")
send(quit, true)
receive(finished)
print("worker stopped")
```

```text
working on the report
worker stopped
```

## Waiting for a while

`Time.sleep(seconds)` makes a task wait. It holds no worker while it does, so thousands can sleep at once. `Time.after(seconds)` gives a channel that gets a value when the time is over, which is how a `select` gives up:

```js
let answers = channel()

fn slow() {
    Time.sleep(3)
    send(answers, 42)
}

spawn(slow)

select {
    n = receive(answers) => print("the answer is", n)
    receive(Time.after(0.2)) => print("no answer after 0.2 seconds")
}
```

```text
no answer after 0.2 seconds
```

(The program ends here with `slow` still asleep, so Khipu warns that a task was still running.) Something that has to happen again and again takes its turns from `Time.every(seconds)`, a channel that gets the numbers 1, 2, 3 and so on, one for each beat:

```js
let beat = Time.every(0.1)
for _ in range(3) {
    print("checked, time number", receive(beat))
}
close(beat)
```

```text
checked, time number 1
checked, time number 2
checked, time number 3
```

If a turn takes longer than the beat, the beats that nobody took are left out instead of piling up. Chapter 11 has the rest of `Time`.

## Closing a channel

`close(ch)` says nothing more will be sent. `receive` still gives what was already queued, then `none` from then on, so a worker can loop until the channel runs dry instead of needing a second channel to be told to stop. `select` sees a closed channel the same way and runs its arm with `none`. Sending on a closed channel is an error that points at the `send`:

```js
let jobs = channel()
let totals = channel()

fn worker() {
    let total = 0
    let job = receive(jobs)
    while job != none {
        total = total + job
        job = receive(jobs)
    }
    send(totals, total)
}

spawn(worker)
for n in range(1, 5) {
    send(jobs, n)
}
close(jobs)
print(receive(totals), receive(jobs))
```

```text
10 none
```

## Deadlock detection

If every task is waiting on a channel that nothing will ever send to, a JavaScript program just hangs. Khipu stops and points at the line that waits:

```text
error[K601]: deadlock: every task is waiting on a channel that will never get a value
 --> t.kp:4
  |
4 | let y = receive(ch)
  | ^^^^^^^^^^^^^^^^^^^
```

That was a program that sent one value on `ch` but received two. The error means no task could ever make progress, which almost always means a `send` is missing or a `receive` is one too many.

## Errors in tasks

An error in a spawned task stops the whole program at once, with exit status 1, whatever the main program is doing at that moment. The message starts with `in a spawned task: ` and points at the line in the task's function:

```js
fn add_one(value: any) {
    let n = value + 1
}

spawn(add_one, "a")
receive(channel())
```

```error
error[K305]: in a spawned task: cannot use '+' on string and number, use "${...}" to put values inside a string
 --> main.kp:2
  |
2 |     let n = value + 1
  |                   ^
  = in add_one(value = "a")
```

Here the main program is waiting in `receive` when the task fails, and it is stopped there.

There is no way to catch it in the main program, and the other tasks are stopped too. Errors the checker can see, such as a wrong type in a task's function, stop the program before any task starts.

In a `test` block (chapter 9) the error fails that test and the next ones still run. `khipu test` waits up to a second after the last line of a test for the tasks it spawned, so an error in a task that nobody receives from is found too, and it names the tasks that are not done by then.

## Loops in tasks run natively

A loop inside a spawned task is compiled to machine code like any other loop (chapter 14), so a task that crunches numbers runs as fast as the same loop in the main program. A long loop does not hold up the others: when another task of the same worker can go on, or a new task with another function is waiting, the loop stops for a moment after a few milliseconds and lets it run. A loop that receives, sends or sleeps stays on the bytecode and takes turns as before. A task's functions are not compiled as whole functions, so a task deep in recursion still gives the others a turn.

## Exercises

1. Spawn three tasks that each send their own number (1, 2, 3) to a channel, receive all three in the main program, and print the sum.
2. Why does the main program in the "values are copied" sample print an empty `log` at the end?
3. Write a program with two channels where only one is ever sent to, and use `select` to receive from whichever one has a value.

### Solutions

```js
let ch = channel()

fn announce(n: number) {
    send(ch, n)
}

for n in range(1, 4) {
    spawn(announce, n)
}

let sum = 0
for _ in range(3) {
    sum = sum + receive(ch)
}
print(sum)
```

The task got its own copy of `log`; its `push` changed that copy, and only the copy was sent back.

```js
let left = channel()
let right = channel()

fn speak() {
    send(right, "right side")
}

spawn(speak)

select {
    v = receive(left) => print("left", v)
    v = receive(right) => print("right", v)
}
```
