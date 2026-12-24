# Log

`Log` writes lines for a machine to read: each is one JSON object on standard error. Inside a request handler every line also has the `request` it belongs to.

## debug, info, warn, error

```text
fn Log.debug(message: string, fields: record)
fn Log.info(message: string, fields: record)
fn Log.warn(message: string, fields: record)
fn Log.error(message: string, fields: record)
```

Write a line at that level with the time in UTC, the message and the fields. `{}` is for no fields. `Log.error` only writes: it does not stop the program.

```js
Log.info("order placed", { id: 7, items: ["tea", "cake"] })
Log.debug("not written unless the level is debug", {})
Log.warn("stock is low", { left: 2 })
```

```text
{"time":"2026-12-07T09:30:45.007Z","level":"info","message":"order placed","id":7,"items":["tea","cake"]}
{"time":"2026-12-07T09:30:45.007Z","level":"warn","message":"stock is low","left":2}
```

| Case | Error |
|---|---|
| a field called `time`, `level`, `message` or `request` | `field 'time' is one Log writes itself, so give it another name` |
| a field that JSON cannot hold | `field 'f' cannot be logged: a function cannot be written as JSON` |

Both are checked for a line below the level too, so a mistake in a `debug` line does not wait for the day it is turned on.

## level

```text
fn Log.level(name: string)
```

Sets the lowest level that is written: `"debug"`, `"info"`, `"warn"` or `"error"`. It is `info` until set, and holds for the whole program, tasks and handlers included.

```js
Log.level("error")
Log.info("dropped", {})
print("done")
```

```output
done
```

| Case | Error |
|---|---|
| another name | `Log.level needs debug, info, warn or error, got 'loud'` |

## requests

```text
fn Log.requests(on: bool)
```

Turns on, or off again, an `info` line for every request the server answers, with its `method`, `path`, `status` and the `ms` the handler took. It is off until turned on.

```js
fn handle(request: Request) -> Response {
    return Response.text("hello")
}

Log.requests(true)
Http.serve(8080, handle)
```

```text
{"time":"2026-12-07T09:30:45.007Z","level":"info","message":"served a request","request":"4aa18ed66b2bc3f7","method":"GET","path":"/","status":200,"ms":0.21}
```

With `Log.level` above `info` these lines are not written.

A server that is busy holds these lines for about a millisecond and writes them together, which costs a small part of writing each alone. Only the lines of `Log.requests` are held, and only while they come less than about a millisecond apart. They are written at once when standard error is a terminal. A line that is held is written before anything the program logs or prints after it, so the order stays the same.

What is there after the end depends on how the server ends:

| The server ends by | Lines of `Log.requests` lost |
|---|---|
| `Process.exit`, SIGTERM or SIGINT | none |
| a run-time error in a task | at most those of the answers being sent at that moment |
| SIGKILL (`kill -9`), SIGHUP, or a crash of Khipu itself | those of the last millisecond or two, a few dozen when it answers 100,000 requests a second |

The lines of `Log.debug`, `Log.info`, `Log.warn` and `Log.error` are never held: each is written when the call returns, so a kill does not take it along.
