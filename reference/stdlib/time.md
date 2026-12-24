# Time

`Time` is the clock and the calendar: what time it is, waiting for a while, and measuring how long something takes. Everything that reads the clock or waits is `uses Time`.

A `Time` is one moment. It holds what a calendar and a clock show then, down to the millisecond, for the years 1 to 9999 in the calendar used today, also for the time before that calendar was introduced.

| Field | Holds |
|---|---|
| `unix` | the seconds since the start of 1970 in UTC, with up to three decimals; the same number `Process.now` gives, and what a token's `exp` is written in |
| `year` | 1 to 9999 |
| `month`, `day` | 1 to 12, 1 to 31 |
| `hour`, `minute`, `second` | 0 to 23, 0 to 59, 0 to 59 |
| `millisecond` | 0 to 999 |

## now

```text
fn Time.now() -> Time uses Time
```

The moment the call is made, as the computer's clock has it, in UTC. That clock can be set, and then jumps; to measure how long something took, use `Time.clock`.

```js
let now = Time.now()
print(now.year > 2025, now.unix > 1700000000)
```

```output
true true
```

## at

```text
fn Time.at(unix: number) -> Time
```

The moment that many seconds after the start of 1970, in UTC. A negative number is before it.

```js
let t = Time.at(1798126200)
print(t.year, t.month, t.day, t.hour, t.minute)
print(Time.at(-1).year)
```

```output
2026 12 24 15 30
1969
```

| Case | Error |
|---|---|
| a moment outside the years 1 to 9999 | `a Time needs a year from 1 to 9999, and 1000000000000 seconds from 1970 are outside them` |

## sleep

```text
fn Time.sleep(seconds: number) uses Time
```

Waits that many seconds, which may be a fraction, and goes on. A task that sleeps gives its worker to the other tasks, so ten thousand of them can sleep at once. The top level and a request handler just wait.

```js
let done = channel()
for n in [3, 1, 2] {
    spawn(fn() {
        Time.sleep(n / 10)
        send(done, n)
    })
}
print(receive(done), receive(done), receive(done))
```

```output
1 2 3
```

| Case | Error |
|---|---|
| less than 0 or more than 10000000000 seconds | `Time.sleep needs 0 to 10000000000 seconds, got -1` |

The same table holds for `Time.after`. A task still asleep when the program ends is stopped, with a [warning](../08-tasks-and-channels.md#when-the-program-ends) that it was still running.

## after

```text
fn Time.after(seconds: number) -> channel uses Time
```

A channel that gets one value, the number 1, after that many seconds, and is then closed. In a `select` it is the arm that gives up:

```js
let answers = channel()
select {
    answer = receive(answers) => print("got", answer)
    receive(Time.after(0.1)) => print("no answer in time")
}
```

```output
no answer in time
```

Written inside the `select`, the time starts anew each time the `select` runs. To give a whole loop one limit, make the channel before the loop: once the time is over the closed channel is always ready, so its arm runs whenever no earlier arm can.

## every

```text
fn Time.every(seconds: number) -> channel uses Time
```

A channel that gets a value every so many seconds, the number of the beat, counted from 1. `close` stops it, and so does nobody holding the channel any more.

```js
let beat = Time.every(0.05)
for _ in range(3) {
    print("beat", receive(beat))
}
close(beat)
```

```output
beat 1
beat 2
beat 3
```

The beats keep to the time of the call and do not drift. When the program is slower than they are, one beat waits in the channel and those after it are left out, so the numbers have a gap.

| Case | Error |
|---|---|
| less than 0.001 or more than 10000000000 seconds | `Time.every needs 0.001 to 10000000000 seconds, got 0` |
| `send` on it, or on `Time.after` | `a timer cannot be sent values` |

## clock

```text
fn Time.clock() -> number uses Time
```

The seconds since some moment early in the program, as a fraction. It only ever goes forward, whatever happens to the computer's clock, so the difference of two calls is how long the time between them was.

```js
let started = Time.clock()
Time.sleep(0.05)
let took = Time.clock() - started
print(took >= 0.05)
```

```output
true
```

## measure

```text
fn Time.measure(work: fn() -> any) -> number uses Time
```

Calls the function and gives the seconds it took. What the function returns is dropped.

```js
let took = Time.measure(fn() -> number {
    return range(100000).sum()
})
print(took > 0, took < 5)
```

```output
true true
```
