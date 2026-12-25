# Tasks and channels

A task runs at the same time as the rest of the program, and a channel carries values between tasks. The rules (what is copied, when a task gives way, how a program that waits forever is found) are in [Tasks and channels](../08-tasks-and-channels.md); this page lists the functions.

## spawn

```text
fn spawn(function: fn, args: any...)
```

Starts a task that calls the function with the arguments, and goes on at once. What the function returns is dropped, so it sends its result over a channel. The program ends when its top level does, without waiting for tasks still running.

```js
let answers = channel()

fn double(n: number) {
    send(answers, n * 2)
}

spawn(double, 21)
print(receive(answers))
```

```output
42
```

| Case | Error |
|---|---|
| nothing given | `spawn needs a function to run` |
| something other than a function | `spawn needs a function, got number` |
| a built-in function | `spawn needs a function written in Khipu, got the built-in 'print'` |

## channel

```text
fn channel() -> channel
```

A new, open and empty channel. It holds any number of values, of any types.

```js
let jobs = channel()
send(jobs, "resize")
send(jobs, 2)
print(receive(jobs), receive(jobs))
```

```output
resize 2
```

## send

```text
fn send(channel: channel, value: any) -> bool
```

Puts a copy of the value at the end of the channel's queue and gives `true`. It never waits for a reader. On a websocket it sends a message: a string as text, or `bytes` as binary. On the channel of [`Response.events`](http.md#responseevents) it sends an event. There it gives `true` when the message was handed to the connection, and `false` when the other side has gone, which can happen at any time and is no error:

```text
while send(socket, receive(outbox)) {}
```

```js
let ch = channel()
let numbers = [1]
send(ch, numbers)
numbers.push(2)
print(receive(ch), numbers)
```

```output
[1] [1, 2]
```

| Case | Error |
|---|---|
| the program closed the channel | `cannot send on a closed channel` |
| the program closed the websocket | `cannot send on a closed websocket` |
| anything but a string or bytes on a websocket | `a websocket can only send a string or bytes, got number` |
| a channel made by `Redis.subscribe` | `a subscription cannot be sent values; publish on the Redis client` |

## receive

```text
fn receive(channel: channel) -> any
```

Takes the oldest value out of the queue, waiting until there is one. When the channel is closed and empty it gives `none`, so a loop can run until then. To wait on several channels at once, use [`select`](../08-tasks-and-channels.md).

```js
let ch = channel()
for n in range(3) {
    send(ch, n)
}
close(ch)
let n = receive(ch)
while n != none {
    print(n)
    n = receive(ch)
}
```

```output
0
1
2
```

| Case | Error |
|---|---|
| every task is waiting, so nothing can ever arrive | an error that starts with `deadlock: ` |

## close

```text
fn close(channel: channel)
fn close(socket: channel, code: number, reason: string)
```

Ends the channel: what is queued can still be received, and nothing more can be sent. Closing a closed channel does nothing. A websocket can be closed with a code and a reason the other side is told; without them the code is 1000, a normal close.

```js
let ch = channel()
send(ch, "last")
close(ch)
close(ch)
print(receive(ch), receive(ch))
```

```output
last none
```

| Case | Error |
|---|---|
| a code or reason for a channel that is not a websocket | `close on a channel takes no code or reason` |

## is_closed

```text
fn channel.is_closed(self: channel) -> bool
```

Whether the channel was closed, by the program or, for a [websocket](http.md#websocket-websocket_with) or a [stream of events](http.md#responseevents), because the other side has gone. A closed channel may still hold values to receive.

```js
let ch = channel()
send(ch, 1)
print(ch.is_closed())
close(ch)
print(ch.is_closed(), receive(ch), receive(ch))
```

```output
false
true 1 none
```

## protocol

```text
fn channel.protocol(self: channel) -> string?
```

The subprotocol a websocket agreed on when it opened. It is `none` when there is none, and for a channel that is not a websocket.

```js
print(channel().protocol())
```

```output
none
```
