# Net

Connections over TCP, TLS, UDP and Unix sockets, for a protocol the library has no part for. For the web there is [Http](http.md). Everything here is `uses Net`.

The other side of a connection may close it, fall silent or send nonsense at any time, and none of that stops the program. A `read` then gives `none` and a `write` gives `false`, and [`problem`](#problem) says why. Only `Net.connect` and its relatives stop with an error, when there is nobody to talk to.

A task that waits for a connection does not hold up the others: ten thousand of them can wait at once.

With [`--allow`](../09-errors.md#what-a-program-may-reach), connecting and sending need `net=<host>:<port>`, listening needs `serve=<port>`, and a Unix socket needs `file=<path>`.

## Net.connect

```text
fn Net.connect(host: string, port: number) -> Connection uses Net
```

A connection to a program that listens on that host and port. The host is a name or an address. Trying takes at most 10 seconds.

```js
let server = Net.listen(0)
spawn(fn() {
    server.serve(fn(client: Connection) uses Net {
        client.write("hello, ${client.read_line()}\n")
    })
})

let connection = Net.connect("localhost", server.port)
connection.write("Ada\n")
print(connection.read_line())
```

```output
hello, Ada
```

| Case | Error |
|---|---|
| nothing listens there | `cannot reach localhost:9000: Connection refused (os error 61)` |
| a port that is not one | `Net.connect needs a port from 1 to 65535, got 0` |

## Net.connect_tls, Net.connect_tls_with, start_tls

```text
fn Net.connect_tls(host: string, port: number) -> Connection uses Net
fn Net.connect_tls_with(host: string, port: number, options: record) -> Connection uses Net
fn Connection.start_tls(self, host: string, options: record) uses Net
```

`connect_tls` is `connect`, encrypted, with a server that has to prove it is that host. It trusts the certificates every system trusts. The one option is `certificate`, the path of a PEM file to trust instead, for a server with a certificate of its own.

`start_tls` turns encryption on in a connection that began without it, for protocols that agree on that first, as mail does. Anything the server sent before that and the program did not read is an error, since someone in between could have put it there.

```js
fn day(host: string) -> string? uses Net {
    let connection = Net.connect_tls(host, 443)
    let end = bytes([13, 10]).to_string()
    connection.write("HEAD / HTTP/1.1${end}host: ${host}${end}connection: close${end}${end}")
    return connection.read_line()
}
```

| Case | Error |
|---|---|
| a certificate that is not trusted, or for another host | `cannot start TLS with localhost:9000: ` and the reason |
| another option | `'verify' should be an option TLS has, which is certificate` |

## Net.connect_unix

```text
fn Net.connect_unix(path: string) -> Connection uses Net
```

A connection to a program on the same computer that listens on a file, as Postgres, Redis and Docker can.

| Case | Error |
|---|---|
| nothing listens there | `cannot reach app.sock: No such file or directory (os error 2)` |

## read, read_line, read_exact

```text
fn Connection.read(self) -> bytes? uses Net
fn Connection.read_line(self) -> string? uses Net
fn Connection.read_exact(self, count: number) -> bytes? uses Net
```

`read` waits for something to come and gives what is there, at most 64 KB. `read_line` gives the text up to the next line end, without it; `\n` ends a line, and a carriage return before it is left out too. The last line needs no end. `read_exact` gives that many bytes.

All three give `none` when the other side has closed the connection, and when something went wrong. What came before a `none` is not lost: the next read starts there.

```js
let server = Net.listen(0)
spawn(fn() {
    let client: any = server.accept()
    client.write(bytes([3]))
    client.write("onetwo\nlast")
    client.close()
})

let connection = Net.connect("localhost", server.port)
print(connection.read_exact(1), connection.read_exact(3))
print(connection.read_line(), connection.read_line(), connection.read_line())
```

```output
<1 bytes> <3 bytes>
two last none
```

| Case | What happens |
|---|---|
| nothing comes within the time limit | `none`; `problem` is `nothing more came from localhost:9000 within 30 s` |
| a line longer than 64 KB, or what `max_line` says | `none`; `problem` is `localhost:9000 sent a line longer than 65536 bytes` |
| a line that is not UTF-8 | `none`; `problem` is `localhost:9000 sent a line that is not UTF-8`, and the line is skipped |
| the connection closes before `count` bytes | `none`; `problem` is `localhost:9000 closed the connection after 3 of 8 bytes` |
| two tasks read from one connection at once | the error `another task is already reading from localhost:9000` |

## write

```text
fn Connection.write(self, data: any) -> bool uses Net
```

Sends a string or bytes, and waits until the system has taken all of it. It gives `false` when the connection is closed, or when the other side takes nothing more within the time limit, which also closes it. `true` does not mean that the other side has read it.

One task may write while another reads. Two tasks that write at once each get their text out whole.

| Case | Error |
|---|---|
| neither a string nor bytes | `'data' should be a string or bytes, got number` |

## timeout, max_line

```text
fn Connection.timeout(self, seconds: number?) uses Net
fn Connection.max_line(self, count: number) uses Net
```

`timeout` sets how long one read or write may take, 30 seconds unless it is called; `none` waits for good. The time is for the whole call, so a client that sends a letter every few seconds does not keep `read_line` waiting. `max_line` sets the longest line `read_line` takes, in bytes.

| Case | Error |
|---|---|
| no time at all | `'seconds' should be a number above 0 or none, got 0` |
| a length that is not a whole number from 1 | `'count' should be a whole number of 1 or more, got 0` |

## problem

```text
fn Connection.problem(self) -> string? uses Net
```

Why the last read gave `none` or a write `false`, or `none` when the other side closed the connection as it should.

```js
let server = Net.listen(0)
let connection = Net.connect("localhost", server.port)
connection.timeout(0.1)
print(connection.read_line())
print((connection.problem() ?? "").starts_with("nothing more came"))
```

```output
none
true
```

## Connection.close

```text
fn Connection.close(self) uses Net
```

Ends the connection for both sides. A read that waits on it gives `none`. A connection that nothing refers to any more closes by itself, and so does the one of a handler that returns.

## Net.listen, Net.listen_tls, Net.listen_unix

```text
fn Net.listen(port: number) -> Listener uses Net
fn Net.listen_tls(port: number, cert_path: string, key_path: string) -> Listener uses Net
fn Net.listen_unix(path: string) -> Listener uses Net
```

Listens on that port of `127.0.0.1`, so only programs on the same computer reach it, as with [`Http.serve`](http.md). Port 0 takes any free one, and the `port` field says which. `listen_tls` takes the paths of a certificate and its key in PEM. `listen_unix` listens on a file, which it makes, and removes when the listener closes; one left behind by a program that died is replaced.

| Case | Error |
|---|---|
| another program has the port | `cannot listen on port 9000: Address already in use (os error 48)` |
| the path is a file, or in use | `cannot listen on app.sock: Address already in use (os error 48)` |

## serve

```text
fn Listener.serve(self, handler: fn(Connection)) uses Net
```

Calls the handler with every connection, each in a task of its own, until the listener is closed or the program is asked to stop. When a handler returns, its connection closes. An error in a handler is printed and ends that connection only.

```js
fn shout(client: Connection) uses Net {
    let line = client.read_line()
    while line != none {
        client.write("${(line ?? "").upper()}\n")
        line = client.read_line()
    }
}

Net.listen(8080).serve(shout)
```

Ctrl-C or a `TERM` signal stops it: no new connection is taken, every read in a handler gives `none`, and `serve` returns when the handlers have, or after 10 seconds. A second Ctrl-C ends the program at once.

At most 10,000 connections are open at once for one listener; further ones wait until another closes. The program raises the number of files the system lets it open as far as it may, up to 10,240.

`khipu test` does not start servers that a program starts at its top level. It prints `not serving on port 8080: khipu test does not start servers` and goes on. A test may start one of its own.

## accept

```text
fn Listener.accept(self) -> Connection? uses Net
```

The next connection, for a program that wants to decide itself what to do with it, or `none` when the listener is closed or the program is asked to stop. The checker does not know that a value is there after a comparison with `none`, so a variable that is to be used as a connection is declared `any`:

```js
let server = Net.listen(0)
let connection = Net.connect("localhost", server.port)
let client: any = server.accept()
if client != none {
    client.write("one at a time\n")
}
print(connection.read_line())
```

```output
one at a time
```

## Listener.close

```text
fn Listener.close(self) uses Net
```

Takes no more connections. Those that are open stay open.

## Net.udp

```text
fn Net.udp(port: number) -> Udp uses Net
fn Udp.send_to(self, host: string, port: number, data: any) -> bool uses Net
fn Udp.receive_from(self) -> Datagram? uses Net
fn Udp.timeout(self, seconds: number?) uses Net
fn Udp.close(self) uses Net
```

Single messages without a connection. They may get lost or arrive in another order; one that arrives is whole. `Net.udp(port)` receives on that port of `127.0.0.1`. `Net.udp(0)` takes any free port and can send to other computers.

`receive_from` waits for a message and gives a `Datagram` with its `data`, and the `host` and `port` to answer to. It gives `none` after the time limit, 30 seconds for `Net.udp(0)` and no limit for a port that was named, and when the socket is closed. `send_to` gives `false` when the host is not known or the system refuses.

```js
let clock = Net.udp(0)
spawn(fn() {
    let asked: any = clock.receive_from()
    while asked != none {
        clock.send_to(asked.host, asked.port, "12:00")
        asked = clock.receive_from()
    }
})

let client = Net.udp(0)
client.send_to("127.0.0.1", clock.port, "time?")
let answer: any = client.receive_from()
print(answer.data.to_string())
```

```output
12:00
```

| Case | Error |
|---|---|
| more than 65,507 bytes, or more than the system sends at once | `cannot send 70000 bytes in one datagram: it can hold 65507` |

## Net.resolve

```text
fn Net.resolve(host: string) -> list<string> uses Net
```

The addresses of a host, or an empty list when it has none.

```js
print(Net.resolve("localhost").contains("127.0.0.1"))
```

```output
true
```
