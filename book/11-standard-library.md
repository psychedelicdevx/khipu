# 11. The standard library tour

Chapter 5 covered the methods on strings, lists and numbers. This chapter covers the named groups of functions: `Math`, `File`, `Path`, `Process`, `input`, `Json` and `Http`. Most of the standard library is written in Khipu itself, in `src/prelude.kp`, with fast Rust underneath. `khipu api` prints all of it without the bodies, each function's signature with its contracts and examples, and `khipu api Json` prints one group. [The Standard Library Reference](../reference/stdlib/README.md) has a page for each group with every function, an example of it, and what it does with a value it cannot use.

## Math

`Math` has numeric functions. `Math.pi()` and `Math.e()` are functions, so they need parentheses:

```js
print(Math.sqrt(16), Math.pow(2, 8), Math.abs(-3))
print(Math.floor(-1.5), Math.ceil(1.2), Math.round(2.5))
print(Math.min(3, 2), Math.max(3, 2))
print(Math.pi(), Math.e())
print(Math.sin(0), Math.cos(0), Math.tan(0), Math.atan2(0, 1))
print(Math.log(Math.e()), Math.exp(0))
```

```text
4 256 3
-2 2 3
2 3
3.141592653589793 2.718281828459045
0 1 0 0
1 1
```

`Math.random()` gives a number from 0 up to but not including 1. `Math.random_int(low, high)` gives a whole number between the two, both included:

```js
let roll = Math.random_int(1, 6)
print(roll >= 1 && roll <= 6)
let r = Math.random()
print(r >= 0 && r < 1)
```

```text
true
true
```

A program that needs the same random numbers again, for a test or a game that can be replayed, makes its own source with a seed. It gives the same numbers on every machine:

```js
let random = Random.seed(2024)
let deck = ["ace", "king", "queen", "jack"]
random.shuffle(deck)
let again = ["ace", "king", "queen", "jack"]
Random.seed(2024).shuffle(again)
print(deck == again, random.int(1, 6) <= 6)
```

```text
true true
```

## Money and very large numbers

A `number` holds the nearest binary fraction, so `0.1 + 0.2` is not quite 0.3. For money there is `Decimal`, which keeps every digit and rounds only where it is told to, and how:

```js
let price = Decimal.of(19.99)
let tax = price.multiply(Decimal.of(0.075)).round(2, "half_up")
let total = price.add(tax)
print(tax.to_string(), total.format(2), 0.1 + 0.2)
print(Decimal.of(100).divide(Decimal.of(3), 2, "down").to_string())
```

```text
1.5 21.49 0.30000000000000004
33.33
```

`BigInt` holds whole numbers of any size, where a `number` is exact only up to `Number.max_whole()`:

```js
print(BigInt.of(2).power(100).to_string())
print(Number.max_whole(), (255).to_base(16), Number.parse("ff", 16))
```

```text
1267650600228229401496703205376
9007199254740991 ff 255
```

Both are structs with methods in place of operators: `a.add(b)`, `a.multiply(b)`, `a.compare(b)`. To show a plain number to people there is `(1234567.891).format_with({ places: 2, group: "," })`, which gives `1,234,567.89`, and `(0.256).percent(1)`, which gives `25.6%`.

## Regex

`contains`, `split` and `replace` look for a fixed text. When you only know what the text looks like, describe it with a pattern. `Regex.compile` reads the pattern once and gives a value to search with:

```js
let order = Regex.compile("(\\w+) x(\\d+)")
let line = "tea x2, bread x10"

print(order.matches(line))
for found in order.find_all(line) {
    print(found.groups[1], found.groups[2], "at", found.start)
}
print(order.replace(line, "$2 $1"))
```

```output
true
tea 2 at 0
bread 10 at 8
2 tea, 10 bread
```

`\w+` is one or more letters or digits, `\d+` one or more digits, and the parentheses remember what they matched. In a string every `\` is written twice. `find` gives the first `Match` or `none`, `split` cuts the text at each match, and `replace_with` calls a function to decide what goes in. A mistake in a pattern is found by `khipu check`, before the program runs.

The time a search takes grows only with the length of the text, whatever the pattern, so a form or a search field on a server cannot be used to make it hang. [The reference](../reference/stdlib/regex.md) has the whole syntax.

## File

Files are read and written as text. Paths are relative to where you run the program:

```js
File.write("notes.txt", "first line\n")
File.append("notes.txt", "second line\n")

print(File.exists("notes.txt"))
print(File.read("notes.txt"))
for line in File.lines("notes.txt") {
    print(line.upper())
}

File.delete("notes.txt")
print(File.exists("notes.txt"))
```

```text
true
first line
second line

FIRST LINE
SECOND LINE
false
```

`File.read_bytes(path)` and `File.write_bytes(path, data)` do the same with `bytes` (described under Http below), for files that are not text. `File.list("folder")` gives the names inside a folder. A file that cannot be read stops the program with an error that says why and points at the line that tried:

```text
error[K801]: cannot read nope.txt: it does not exist
 --> t.kp:6
  |
6 | File.read("nope.txt")
  | ^^^^^^^^^^^^^^^^^^^^^
```

### Folders and paths

`Path` puts paths together and takes them apart, and `File` makes folders, copies, moves and searches. This program gathers the notes of a year into one file:

```js
File.make_folder("notes/2026")
File.write("notes/2026/july.md", "Swam in the lake.\n")
File.write("notes/2026/june.md", "Planted beans.\n")
File.write("notes/2026/bill.pdf", "")

let year = ""
for path in File.find("notes/**/*.md") {
    year = year + "# ${Path.stem(path)}\n" + File.read(path)
}
File.replace("notes/year.md", year)
print(File.read("notes/year.md"))
print(File.info("notes/year.md").size, "bytes in", Path.parent("notes/year.md"))
```

```output
# july
Swam in the lake.
# june
Planted beans.

47 bytes in notes
```

`File.replace` writes the file in one step, so nobody ever reads half of it. For something you need only while the program runs, `File.temporary()` and `File.temporary_folder()` give a path that is gone when the program ends.

Two functions give a channel, so a task can wait for them as for any other: `File.watch("notes")` says what is created, changed and deleted in a folder, and `File.follow("server.log", 0)` gives the lines of a file and then each new one as it is written. [The reference](../reference/stdlib/file.md) has them all.

## Process and input

`Process.args()` is the list of command-line arguments after the file name, `Process.env(name)` reads an environment variable (or gives `none`), `Process.now()` gives the time as whole seconds since 1970 in UTC, the Unix time a token's expiry is written in, and `Process.exit(code)` ends the program.

`input(prompt)` prints the prompt and reads a line from the terminal. It gives `none` when there is no more input, for instance when the input is closed, so you handle that with `??`:

```js
let name = input("Your name? ") ?? "stranger"
print("hello", name, "you passed", Process.args())
print(Process.env("A_VARIABLE_THAT_IS_NOT_SET"))
```

Run as `khipu greet.kp one two` with nothing typed (the prompt is printed, then the program carries on):

```text
Your name? hello stranger you passed ["one", "two"]
none
```

(With the terminal closed, as in the checker that runs this book, the list is empty: `[]`.) A program that wants to stop early does it with `Process.exit(1)`, and the number is the exit code your shell sees.

## Time

`Time.now()` is the present moment in UTC, with a field for everything a calendar and a clock show, from `year` to `millisecond`, and `unix`, the seconds since 1970. `Time.date(year, month, day)` is the start of a day, and the methods go on from there:

```js
let party = Time.date(2026, 12, 24).with_time(18, 30, 0)
print(party.format("EEEE, d MMMM yyyy 'at' HH:mm"))
print(party.add_days(7).format("d.M.yyyy"), party.start_of_week().format("d.M.yyyy"))
print(party.days_since(Time.date(2026, 1, 1)), "days into the year, week", party.week())
```

```text
Thursday, 24 December 2026 at 18:30
31.12.2026 21.12.2026
357 days into the year, week 52
```

The letters of a pattern are in the [reference](../reference/stdlib/time.md#format). Letters that are only text go between single quotes, and a letter without a meaning is an error, so a `YYYY` or `DD` from another language is found at once.

A month after the 31st of January is the last day of February, since there is no 31st. Every method that adds months or years does that, so count from the first date and not from the last result:

```js
let first = Time.date(2026, 1, 31)
for n in range(4) {
    print("rent is due on", first.add_months(n).format("d MMMM"))
}
```

```text
rent is due on 31 January
rent is due on 28 February
rent is due on 31 March
rent is due on 30 April
```

### Time zones

Keep times in UTC and turn them into somebody's own only to show them. `in_zone` shows the same moment on another clock, `local()` on the one of the computer the program runs on. `with_zone` is for the other direction: it takes what the clock shows as being the time there.

```js
let call = Time.date(2026, 7, 1).with_time(18, 30, 0).with_zone("Asia/Tokyo")
print(call.iso())
print("in Zurich it is", call.in_zone("Europe/Zurich").format("HH:mm z"))
```

```text
2026-07-01T18:30:00+09:00
in Zurich it is 11:30 CEST
```

`add_days(1)` is the same time tomorrow even when the clocks are changed in between, and `add(24 * 3600)` is exactly 24 hours later. In that night the two differ by an hour.

### Reading times

`Time.parse` reads the forms programs exchange, those that `iso()` and `http()` write, and `Time.parse_as` reads a pattern. What a person types may be wrong, so both give `none` for text that is no time, and `??` says what is meant then, here today:

```js
let today = Time.date(2026, 12, 20)

fn days_left(text: string) -> number {
    let due = Time.parse_as(text, "d.M.yyyy") ?? today
    return due.days_since(today)
}

print(days_left("24.12.2026"), "days left")
print(days_left("30.2.2026"), "days left")
```

```text
4 days left
0 days left
```

### How long something takes

`Time.sleep(seconds)` waits, and `Time.after` and `Time.every` are timers for a `select` (chapter 10). `Time.measure` says how many seconds a function took, and `Time.duration` writes such a number for people:

```js
let took = Time.measure(fn() -> number {
    return range(1000000).sum()
})
print(took < 5)
print(Time.duration(7500), Time.duration(0.0125), Time.parse_duration("1h 30m"))
```

```text
true
2h 5m 12.5ms 5400
```

## Json

`Json.parse` turns text into lists, records, numbers, strings, bools and `none` (for `null`). Its result has type `any`, so its fields can be read directly. `Json.stringify` goes the other way, writing fields in alphabetical order:

```js
let data = Json.parse("{\"name\": \"Ada\", \"scores\": [3, 5], \"spouse\": null}")
print(data.name, data.scores[1], data.spouse)
print(Json.stringify({ n: 1, tags: ["a", "b"], ok: true }))
```

```text
Ada 5 none
{"n":1,"ok":true,"tags":["a","b"]}
```

## Hashes, encodings and ids

`Hash.sha256(data)` gives a fingerprint of a string or of bytes as hexadecimal text, and `Hash.file("sha256", path)` that of a file of any size. `Hash.hmac` needs a key as well, so it proves who made it: this is how a payment service signs what it sends you. Compare such a signature with `Auth.equal`, never with `==`.

`Base64` and `Hex` write bytes as plain text and read them back, `Url` takes a web address apart and puts one together, and `Uuid` makes ids. Reading gives `none` when the text is not in the format, so a bad value from outside is an ordinary case and not a crash:

```js
print(Hash.sha256("tea").slice(0, 12), Hex.encode("tea"), Base64.encode("tea"))

let link = Url.parse("https://khipu.dev/search?q=tea&q=cake")
print(link?.host, Url.parse_query(link?.query ?? ""))
print("https://khipu.dev/items/${Url.encode("tea & cake")}")
print(Uuid.v7().len(), Uuid.parse("not an id"))
```

```text
a9f74d1ec36e 746561 dGVh
khipu.dev [["q", "tea"], ["q", "cake"]]
https://khipu.dev/items/tea%20%26%20cake
36 none
```

`Uuid.v4()` is random; `Uuid.v7()` starts with the time, so ids sort in the order they were made, which a database likes. The reference has the rest: [Hash](../reference/stdlib/hash.md), [Base64 and Hex](../reference/stdlib/encoding.md), [Url](../reference/stdlib/url.md) and [Uuid](../reference/stdlib/uuid.md).

## Csv

A table from a spreadsheet arrives as CSV. `Csv.parse_records(text, ",")` takes the first row as names and gives a record for each row below it; every field is a string until you ask for a number:

```js
let text = "name,price\ntea,2.50\n\"cake, large\",4\n"
for item in Csv.parse_records(text, ",") {
    print(item.name, item.price.to_number())
}
```

```text
tea 2.5
cake, large 4
```

`Csv.each_record(path, ",", handle)` does the same with a file and holds only a small piece of it at a time, and `Csv.stringify_records(records, ",")` writes one. A mistake in the text is an error with its line and field. More is in the [reference](../reference/stdlib/csv.md).

## Http

`Http.serve(port, handler)` runs a small web server on `localhost`. The handler is a function from a `Request` to a `Response`. A request has `method`, `path`, `query`, `headers` and `body`, and a `json()` method. `Response` has constructors for the common cases: `Response.text`, `Response.html`, `Response.from_json`, `Response.redirect(location)` and `Response.error(status, message)`:

```js
fn handle(request: Request) -> Response {
    if request.path == "/hello" {
        return Response.from_json({ message: "hello", path: request.path })
    }
    return Response.error(404, "nothing at ${request.path}")
}

Http.serve(8080, handle)
```

`Http.serve` never returns, so a program that serves is stopped with Ctrl-C, which lets requests already being answered finish. Handlers run on every core at once, and when all of them are busy with something slow, more start, up to 256 (fewer when the program holds large values, since each has its own copy), so one slow page does not hold up the others; a connection that is waiting for its next request, or a WebSocket waiting for its next message, waits in one event loop instead of holding a thread, so ten thousand idle connections cost memory, not workers. The calls on the other side are `Http.get(url)`, `Http.post(url, body)`, `Http.post_json(url, value)` and `Http.request(method, url, body, headers)`, over `http://` or `https://`. Each gives a `Response` with `status`, `body`, `headers`, an `ok()` that is true for 2xx statuses, and `json()`. The body is there twice: `body` as text, with invalid UTF-8 replaced, and `bytes` exactly as it arrived, so a download of an image can be written to disk with `File.write_bytes("logo.png", reply.bytes ?? bytes([]))` untouched. (`bytes` is typed `bytes?` because a `Response` the program builds itself may leave it out.)

```js
let reply = Http.get("http://localhost:8080/hello")
print(reply.status, reply.ok(), reply.json().message)

let missing = Http.get("http://localhost:8080/other")
print(missing.status, missing.body)
```

```text
200 true hello
404 nothing at /other
```

Run the server in one terminal and the client in another. `examples/web` in the repository has a bigger pair: a notes server and a client that posts to it.

Bodies are not always text. `bytes` holds binary data: `"text".to_bytes()` makes it from a string and `bytes([104, 105])` from a list of whole numbers 0 to 255, `data[i]` reads one byte as a number, `len()` and `slice(start, end)` count and cut it by byte, and `to_string()` gives the text back, or `none` if the bytes are not valid UTF-8:

```js
let data = "héllo".to_bytes()
print(data.len(), data.slice(0, 3).to_string(), data.slice(0, 2).to_string(), data)
print(data[0], data[1], bytes([104, 105]).to_string())
```

```text
6 hé none <6 bytes>
104 195 hi
```

An index past the end is the same error a list gives, and a number outside 0 to 255, or not whole, is an error that names it and its index.

A request carries its body both ways, as `body` (the text, with invalid UTF-8 replaced) and as `bytes`. A `Response` body can be a string or `bytes`, and `Response.file` reads the file as bytes, so images and archives are served untouched:

```js
fn handle(request: Request) -> Response {
    if request.path == "/logo.png" {
        return Response.file("logo.png")
    }
    return Response { status: 200, body: request.bytes, headers: { "content-type": "application/octet-stream" } }
}

Http.serve(8080, handle)
```

`request.ip` is the address of the client that opened the connection, such as `127.0.0.1` or `2001:db8::1`, without the port. Behind a reverse proxy that address is the proxy's, and the client's is in the `x-forwarded-for` header the proxy adds; since any client can send that header too, the server reads it only from proxies it is told to trust, with `Http.serve_with(port, handler, { trusted_proxies: ["127.0.0.1"] })`. A request from one of them gets, as `request.ip`, the nearest address in `x-forwarded-for` that is not a trusted proxy, read from the right, so whatever a client wrote at the left is passed over. `Http.serve_tls` takes no options, so a server that terminates TLS itself reads only the peer's address; put the proxy in front of `Http.serve_with` instead. (`ip` is typed `string?` because a `Request` the program builds itself may leave it out.)

### WebSockets

A handler that sees `request.is_websocket()` can return `Response.websocket(chat)`. The server answers the upgrade and runs `chat(socket)` as a task of its own, where `socket` is a channel: `send` writes a message, a string as text or `bytes` as binary, and `receive` waits for the next one and gives `none` once the other side has gone. `send` gives `true`, or `false` when the other side has gone, so a task that sends to a visitor who has left can stop by itself and disturbs nobody. `select` waits on sockets and channels together, and `close(socket, code, reason)` ends the conversation with a code and reason of the program's choosing (`close(socket)` sends 1000, a normal close). Returning from `chat` closes with 1000 too, and an error closes with 1011. On a plain channel `close(ch)` takes no code: it ends the channel the way chapter 10 describes, and `receive` gives `none` once the queue is empty, just as it does for a socket whose peer has gone:

```js
let news = channel()

fn chat(socket: channel) {
    while true {
        select {
            message = receive(socket) => {
                if message == none {
                    return
                }
                if message == "bye" {
                    close(socket, 4000, "see you")
                    return
                }
                send(socket, "heard ${message}")
            }
            item = receive(news) => send(socket, "news: ${item}")
        }
    }
}

fn handle(request: Request) -> Response {
    if request.is_websocket() {
        return Response.websocket(chat)
    }
    return Response.text("connect with a WebSocket")
}

Http.serve(8080, handle)
```

A socket waiting for a message costs memory, not a thread, so a server can hold thousands of them.

A client may ask for one of several subprotocols, and the program says which it speaks: `request.protocol(["chat.v2", "chat.v1"])` gives the first of the program's list that the client offered, or `none`, and `Response.websocket_with(chat, { protocol: chosen })` answers with it. When the client offers `permessage-deflate`, as browsers do, the server accepts it and compresses messages of 64 bytes or more; nothing in the program changes:

```js
fn chat(socket: channel, protocol: string?) {
    send(socket, "speaking ${protocol ?? "plain"}")
    let message = receive(socket)
    while message != none {
        send(socket, "echo: ${message}")
        message = receive(socket)
    }
}

fn handle(request: Request) -> Response {
    let protocol = request.protocol(["chat.v2", "chat.v1"])
    return Response.websocket_with(fn(socket: channel) {
        chat(socket, protocol)
    }, { protocol: protocol })
}

Http.serve(8080, handle)
```

`Http.websocket(url)` is the other side: it connects to a `ws://` or `wss://` address and gives a socket that works the same way, with `send`, `receive`, `select` and `close`. `Http.websocket_with(url, options)` can list `protocols` to offer and add a `certificate` file to trust, for a server whose certificate is self-signed. `socket.protocol()` gives the protocol the server chose, or `none`, and works on the server's side of a socket too:

```js
let socket = Http.websocket_with("ws://localhost:8080/", { protocols: ["chat.v1"] })
print(socket.protocol())
print(receive(socket))
send(socket, "hello")
print(receive(socket))
close(socket)
```

```text
chat.v1
speaking chat.v1
echo: hello
```

The client offers `permessage-deflate` and compresses messages of 64 bytes or more when the server accepts it, as Khipu's server does. It also watches the connection: after 30 seconds without hearing anything it sends a ping, and if 30 more pass with no answer, the socket is closed and the `receive` (or `select`) waiting on it stops the program with an error saying the server timed out, so a socket to a machine that has vanished does not wait forever. `ping_interval` and `ping_timeout` in the options change the two periods, in seconds: `Http.websocket_with(url, { ping_interval: 5, ping_timeout: 2 })`.

`Html.escape(text)` turns `&`, `<`, `>`, `"` and `'` into their entities, so that a string from a client can be put into a page with `Response.html` without becoming markup; a name like `<script>` comes out as `&lt;script&gt;` and is shown, not run.

## Net

Not everything speaks HTTP. `Net.connect(host, port)` opens a plain TCP connection, and `Net.listen(port)` waits for them. `serve` calls a function with each connection, in a task of its own:

```js
fn greet(client: Connection) uses Net {
    client.write("Who is there?\n")
    let name = client.read_line()
    if name != none {
        client.write("Hello, ${name}!\n")
    }
}

let server = Net.listen(0)
spawn(fn() { server.serve(greet) })

let connection = Net.connect("localhost", server.port)
print(connection.read_line())
connection.write("Ada\n")
print(connection.read_line())
print(connection.read_line())
```

```output
Who is there?
Hello, Ada!
none
```

Port 0 means any free port. When `greet` returns its connection closes, so the third `read_line` gives `none`. It gives `none` as well when nothing comes for 30 seconds, or when a line is longer than 64 KB; `connection.problem()` then says what happened. The other side of a connection can do what it likes, so none of it is an error that stops your program.

`Net.connect_tls` and `Net.listen_tls` are the same with encryption, `Net.connect_unix` and `Net.listen_unix` use a file on the same computer instead of a port, and `Net.udp` sends and receives single messages. The [page on Net](../reference/stdlib/net.md) has them all.

Two programs in the repository are worth reading here. `examples/net/store.kp` keeps values by key: one task owns the record, and the connections ask it over a channel. `examples/net/chat.kp` is a chat: every line a member types goes to all the others. Start it with `khipu examples/net/chat.kp` and join from two other terminals with `nc localhost 8080`.

## Mail

A `Mail` is a message, and `Smtp` a server that sends it:

```js
let mail = Mail {
    sender: "Shop <shop@example.com>",
    to: ["ada@example.com"],
    subject: "Your order",
    text: "It is on its way.",
    html: "<p>It is <b>on its way</b>.</p>",
    attachments: [Attachment { name: "bill.txt", data: "Total: 12", kind: "text/plain" }],
}

let url = Process.env("SMTP_URL")
if url != none {
    for delivery in Smtp.connect(url ?? "").send(mail) {
        print(delivery.address, delivery.accepted, delivery.answer)
    }
}
```

The URL looks like `smtp://user:password@smtp.example.com`. The connection is encrypted before the password goes out, and a server that cannot do that is an error. `send` gives one answer for each address, since a server may take the message for one person and refuse another. `mail.source()` gives the message as it is sent, which is what a test can look at.

A line break in a subject or an address stops the program, so nobody can add a recipient by typing one into a form.

## Postgres

`Postgres.connect(url)` gives a `Database` for a URL like `postgres://user:password@host:5432/name`. A `Database` has four calls: `query(sql, params)` gives a list of rows, each a record keyed by column name; `execute(sql, params)` gives the number of rows the statement touched; `one(sql, params)` gives the single row and stops the program if there are none or several; and `transaction(body)` runs a function inside a transaction. Values go in as `$1`, `$2` and so on, never spliced into the SQL text, so a name with a quote in it is only a name:

```js
fn add_note(db: Database, body: string) -> number {
    return db.execute("insert into notes (body) values ($1)", [body])
}

fn recent(db: Database, count: number) -> list<record> {
    return db.query("select id, body from notes order by id desc limit $1", [count])
}

let url = Process.env("DATABASE_URL")
if url != none {
    let db = Postgres.connect(url ?? "")
    add_note(db, "it's a note")
    for note in recent(db, 10) {
        print(note.id, note.body)
    }
}
```

Columns arrive as Khipu values: `text`, `varchar`, `char` and `name` as strings; `smallint`, `integer`, `bigint`, `real`, `double precision` and `numeric` as numbers, which are 64-bit floats, so a `bigint` past 2^53 or a `numeric` with more digits than a float holds comes back rounded; `boolean` as a bool; `bytea` as bytes; `timestamp`, `timestamptz`, `date` and `uuid` as their text, such as `2026-12-06 18:22:33+00`; `json` and `jsonb` already parsed; arrays of any of these as lists; and `NULL` as `none`. Parameters go the other way with the same mapping, and a record becomes JSON. Any other column type stops the program with an error that names the column and says to cast it, as in `select starts::text`, so a program never gets a string it did not expect.

`transaction` begins, calls `body` with a `Database` that runs everything on one connection, and commits when `body` returns. If anything in `body` stops with an error, the transaction is rolled back and the error carries on as it would have without one:

```js
fn transfer(db: Database, payer: number, payee: number, amount: number) -> any {
    return db.transaction(fn(inside: Database) -> any {
        inside.execute("update accounts set balance = balance - $1 where id = $2", [amount, payer])
        return inside.execute("update accounts set balance = balance + $1 where id = $2", [amount, payee])
    })
}
```

Connections come from a pool, one per URL for the whole process and shared by every worker of `Http.serve`. Each call borrows a connection, holds its handler's thread while the database answers, and gives it back; a connection whose socket fails is closed rather than given back, and a transaction keeps its connection until it ends. The pool opens at most 20 connections per URL, and a handler that would need a 21st waits for one to come free, and stops with an error saying so after 30 seconds. Two callers get the error at once: a handler that asks for another connection inside a transaction, where twenty of them would wait for each other, and a task, since the tasks beside it on its thread would wait with it. Since a connection is shared, something that lives on one, such as a temporary table or a `set` without `local`, belongs inside a `transaction`. `close()` closes the idle connections; a later call opens new ones.

Connections use TLS unless the URL ends in `?sslmode=disable`, and the server's certificate must be signed by a well-known authority or by the one named in `sslrootcert=/path/to/root.crt`. Khipu signs in with SCRAM-SHA-256, the default since Postgres 14, and refuses servers that ask for no password, a password in clear text, or MD5, with an error that says which.

## Mysql

`Mysql.connect(url)` gives the same `Database` for MySQL or MariaDB, from a URL like `mysql://user:password@host:3306/name`. Values are written `$1`, `$2` here too, so a query moves between the databases as long as its SQL does:

```js
let url = Process.env("MYSQL_URL")
if url != none {
    let shop = Mysql.connect(url ?? "")
    shop.execute("create table if not exists items (id int auto_increment primary key, name varchar(80), sold boolean)", [])
    let id = shop.transaction(fn(inside: Database) -> any {
        inside.execute("insert into items (name, sold) values ($1, $2)", ["tea", false])
        return inside.one("select last_insert_id() as id", []).id
    })
    print(shop.one("select name, sold from items where id = $1", [id]))
}
```

A `boolean` column comes back as a bool, dates and times as their text, and `json` parsed. Two things differ from Postgres. MySQL has no `returning`, so the number of a new row is asked for inside the same transaction, as above. And MySQL commits a transaction by itself when it meets `create`, `alter` or `drop`, and gives one up at some errors, such as a deadlock; the next statement then stops with an error, so nothing after that point is saved on its own.

## Sqlite

`Sqlite.connect(path)` opens the database in a file, creating the file if it is not there, and gives the same `Database` that `Postgres.connect` gives, so `query`, `execute`, `one` and `transaction` behave the same and a program moves from one to the other by changing the line that connects. The path `":memory:"` gives a database that lives in memory, a new and empty one for each call, which suits tests and small tools. SQLite's `file:` URIs are refused, so the path is always a plain path or `":memory:"`. This is the program from the Postgres section with only that line changed, and a table made first:

```js
fn add_note(db: Database, body: string) -> number {
    return db.execute("insert into notes (body) values ($1)", [body])
}

fn recent(db: Database, count: number) -> list<record> {
    return db.query("select id, body from notes order by id desc limit $1", [count])
}

let db = Sqlite.connect(":memory:")
db.execute("create table notes (id integer primary key, body text)", [])
add_note(db, "it's a note")
for note in recent(db, 10) {
    print(note.id, note.body)
}
```

Parameters are written `$1`, `$2` and so on, as for Postgres, and `$1` is always the first item of the list wherever it appears in the SQL, so `select $2, $1` swaps them and a number may be used twice. SQLite's own `?` and `:name` are refused with an error that says how parameters are written, so SQL written here runs on Postgres too, and a list with more or fewer items than the SQL has parameters is an error rather than a `NULL`.

Columns arrive as Khipu values: integers and reals both as numbers, so an integer past 2^53 comes back rounded; text as strings; blobs as bytes; and `NULL` as `none`. SQLite has no boolean type, so a bool parameter is stored as 1 or 0 and comes back as a number, unless the column was declared `boolean` or `bool`, in which case 1 and 0 come back as `true` and `false` and any other number stops the program with an error naming the column. A list or a record parameter is stored as JSON text, which SQLite's `json_extract` can read, and comes back as that text for `Json.parse`; dates and times are the text that was stored. A function or a channel as a parameter is an error naming the parameter, as it is for Postgres.

`transaction` works as it does for Postgres: it commits when `body` returns, and rolls back if anything in `body` stops with an error, a failed statement included, with that error carrying on. It begins with `begin immediate`, so the transaction takes the right to write when it starts and two transactions never find out halfway through that one of them has to give way.

A file database has a pool of connections like a Postgres URL, up to 20 per path, shared by every worker of `Http.serve`. Only one connection writes to a file at a time; another that wants to write waits up to five seconds for it and then stops with `sqlite error: database is locked`. A memory database has a single connection, because a second one would be a second, empty database, so handlers take turns with it, and a query on `db` from inside one of its own transactions stops with an error saying the connection is in use; use the `Database` the transaction hands to `body`. `close()` closes the idle connections, which for a memory database ends it: a later call starts on an empty one.

## Migrate

The tables of a program change with the program, and every database it runs on has to follow. `Migrate.run(db, folder)` does that from a folder of numbered files, one for each change:

```text
migrations/001_users.sql
migrations/002_notes.sql
migrations/003_age_of_users.sql
```

Each file holds SQL, such as `alter table users add column age integer`. Call it when the program starts, before the first query. It applies the files this database has not seen, in order, and gives their names:

```js
File.write("001_users.sql", "create table users (id integer primary key, name text)")
let db = Sqlite.connect("app.db")
for name in Migrate.run(db, ".") {
    print("applied", name)
}
```

```output
applied 001_users.sql
```

What was applied is kept in the database, in a table called `khipu_migrations`, so the next start applies nothing, and ten servers starting together apply each file once. A file that was applied must stay as it is: if one is changed or gone, `Migrate.run` stops the program, because the database no longer matches the folder. To change something again, write the next file. `Migrate.status(db, folder)` says of every file whether it is applied, without changing anything.

## Redis

`Redis.connect(url)` gives a client for a URL like `redis://:password@host:6379/0`, or `rediss://` for TLS. When the URL has a password the client signs in with `AUTH`, as `user:password@` for a Redis 6 user, and when it ends in a database number it picks that database with `SELECT`. Each command is a method named after the Redis one: `get`, `set`, `del`, `incr`, `expire`, `ttl` and `exists` for strings; `hget`, `hset`, `hgetall` and `hdel` for hashes; `lpush`, `rpush`, `lpop`, `rpop`, `lrange` and `llen` for lists; and `publish` and `subscribe` for messages:

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    cache.set_for("greeting", "hello", 60)
    print(cache.get("greeting"), cache.ttl("greeting"))
    print(cache.incr("visits"))

    cache.hset("user:1", "name", "Ada")
    cache.hset("user:1", "born", 1815)
    let user = cache.hgetall("user:1")
    print(user.name, user.born)

    cache.rpush("jobs", "resize")
    cache.rpush("jobs", "upload")
    print(cache.lrange("jobs", 0, -1), cache.lpop("jobs"))

    let news = cache.subscribe(["news"])
    cache.publish("news", "the cache is up")
    let message = receive(news)
    print(message.channel, message.message)
    close(news)
}
```

Values go in as strings or numbers, and bytes as they are; a list, a record or anything else stops the program with an error naming the argument, since Redis stores only strings. Replies come back the way Redis sends them: a string as a string, or as bytes when it is not valid UTF-8; a count as a number; a missing key as `none`; and several replies as a list. So `get` on a number that was `set` gives back its text, `"1815"`, and `hgetall` gives a record whose values are strings. `set` keeps a key until it is deleted, `set_for(key, value, seconds)` keeps it that many seconds, and `expire` sets the time on a key that exists, giving `false` when it does not. `ttl` gives the seconds left, `-1` for a key that never expires and `-2` for one that is not there. `command(name, args)` runs anything else, such as `cache.command("MGET", ["a", "b"])` or `cache.command("CLIENT ID", [])`, and gives back the reply mapped the same way. When Redis answers with an error, the program stops with it, as `redis error WRONGTYPE: Operation against a key holding the wrong kind of value`.

`subscribe(channels)` gives a channel that receives one record per message, with the Redis `channel` it came on and the `message`. It works with `receive` and `select` like a WebSocket, so a task can wait on messages and its own channels at once. A subscribed connection can run nothing else, so it is a connection of its own, outside the pool's 20; `close(news)` hangs it up, after which `receive` gives `none`.

Connections come from a pool, one per URL, the same pool `Database` uses: up to 20, shared by every worker, a handler that would need a 21st waiting for it up to 30 seconds, and a connection that loses the server closed rather than given back. `close()` closes the idle ones.

## Log

`Log.info(message, fields)` writes one line to stderr: a JSON object with the `time` in UTC to the millisecond, the `level`, the `message`, and every field of the record after them, written the way `Json.stringify` writes values. `Log.debug`, `Log.warn` and `Log.error` are the same at their levels, and `Log.level(name)` sets the lowest level that is written, `info` until it is changed, so `Log.debug` lines are not written until `Log.level("debug")` turns them on, though their message and fields are checked either way. A field named `time`, `level`, `message` or `request`, the names a line writes itself, stops the program with an error naming it, and so does a function or a channel as a field value, since JSON cannot hold one.

Inside a request handler every line also carries `request`, the id of that request. The server takes it from the request's `x-request-id` header when the client sent one made of letters, digits and dashes, at most 64 characters, and otherwise makes up sixteen hex digits; the handler sees it as `request.id`, the response sends it back in its own `x-request-id` header, and the lines written by functions the handler calls and by tasks it spawns carry it too, so one search finds everything a request did:

```js
fn load(user: string) -> record {
    Log.debug("loading", { user: user })
    return { name: user }
}

fn handle(request: Request) -> Response {
    let params = request.query_params
    let name = "guest"
    if keys(params).contains("user") {
        name = params.user
    }
    let user = load(name)
    Log.info("greeted", { user: user.name, path: request.path })
    return Response.text("hello ${user.name}")
}

Log.requests(true)
Http.serve(8080, handle)
```

A request to `/hello?user=ada` writes:

```text
{"time":"2026-12-07T09:30:45.007Z","level":"info","message":"greeted","request":"4aa18ed66b2bc3f7","user":"ada","path":"/hello"}
{"time":"2026-12-07T09:30:45.007Z","level":"info","message":"served a request","request":"4aa18ed66b2bc3f7","method":"GET","path":"/hello","status":200,"ms":0.21}
```

The second line is there because of `Log.requests(true)`, which adds one `info` line per request with its method, path, status and the milliseconds the handler took; it is off by default because it costs a few percent of the processor time of a request. A busy server holds these lines for about a millisecond and writes them together. They are all written when the program ends or is stopped with SIGTERM or SIGINT, but `kill -9` loses those of the last millisecond or two; the lines your program writes with `Log.info` and the others are never held. A streamed response whose producer stopped with an error is logged with status 500, though the client had already been sent the 200 and a body cut short, and a WebSocket upgrade is logged with status 101 when the handshake is done, so its `ms` is the handshake and not the life of the socket. The server's own errors are lines too: a handler that stopped with an error is an `error` line whose message starts `in a request handler:` and whose `line` field says where, and the response is a 500. Lines from different workers never mix, since each is written whole.

## Metrics

`Metrics.counter(name, labels)` adds one to a counter, `Metrics.add(name, labels, amount)` adds more than one, `Metrics.gauge(name, labels, value)` sets a gauge to a value, and `Metrics.observe(name, labels, value)` records a value in a histogram. The labels are a record of strings, `{}` for none, and each different set of them is a series of its own, so a label should take a few values, such as a shop or a status, and never one per user or per request. A histogram counts each value in the first bucket it fits under, with Prometheus's buckets for seconds, 0.005 to 10, unless `Metrics.buckets(name, bounds)` gave others before its first value. `Metrics.render()` gives everything in the Prometheus text format, and `Metrics.expose(path)` makes the running server answer a `GET` of that path with it, before the handler runs, so the program needs no route for it; it is called once, with one path.

The server records three metrics of its own for every request: `http_requests_total`, counted by `method`, `route` and `status`; `http_request_duration_seconds`, a histogram of the handler's time by `method` and `route`; and `http_requests_in_flight`, the requests being handled now. The `route` is the pattern of the `Http.router` route that matched, such as `/shops/:shop/checkout`, never the path itself, so `/shops/north/checkout` and `/shops/south/checkout` are one series; a request no route matched, or one served by a handler that is not a router, is `other`, and so is a method other than the nine HTTP defines. `Metrics.requests(false)` turns the server's own recording off; it is on by default, since it costs about one percent of a server's throughput:

```js
fn checkout(request: Request, params: list<list<string>>) -> Response {
    Metrics.counter("orders_total", { shop: params[0][1] })
    Metrics.observe("basket_items", {}, 3)
    return Response.text("thanks")
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Metrics.buckets("basket_items", [1, 5, 10])
Metrics.expose("/metrics")
Http.serve(8080, Http.router([
    Route { method: "POST", pattern: "/shops/:shop/checkout", handler: checkout },
], missing))
```

After one `POST` to `/shops/north/checkout`, a `GET` of `/metrics` answers with `text/plain; version=0.0.4`:

```text
# TYPE basket_items histogram
basket_items_bucket{le="1"} 0
basket_items_bucket{le="5"} 1
basket_items_bucket{le="10"} 1
basket_items_bucket{le="+Inf"} 1
basket_items_sum 3
basket_items_count 1
# TYPE http_request_duration_seconds histogram
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="0.005"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="0.01"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="0.025"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="0.05"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="0.1"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="0.25"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="0.5"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="1"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="2.5"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="5"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="10"} 1
http_request_duration_seconds_bucket{method="POST",route="/shops/:shop/checkout",le="+Inf"} 1
http_request_duration_seconds_sum{method="POST",route="/shops/:shop/checkout"} 0.000193792
http_request_duration_seconds_count{method="POST",route="/shops/:shop/checkout"} 1
# TYPE http_requests_in_flight gauge
http_requests_in_flight 0
# TYPE http_requests_total counter
http_requests_total{method="POST",route="/shops/:shop/checkout",status="200"} 1
# TYPE orders_total counter
orders_total{shop="north"} 1
```

A name is letters, digits, underscores and colons, and a label name letters, digits and underscores, neither starting with a digit and a label not with two underscores; anything else stops the program with an error naming it, and so does a label value that is not a string, a counter given a negative amount, a histogram with a label called `le`, which the format uses for the bucket, one of the server's three names, though `Metrics.buckets` may set the buckets of `http_request_duration_seconds` before the first request, and a metric used as two kinds, as in `metric 'orders_total' is a counter, so it cannot be used as a gauge`. Values are numbers like any other Khipu number, and counters and histograms recorded by many workers at once lose nothing, since each worker keeps its own and `render` adds them up.

## Cookies and sessions

`Cookie.parse(request)` gives the request's cookies as a record of name to value, `{}` when it sent none; when a name comes twice the first wins, as browsers send the most specific cookie first, and values are given as they came, with no percent-decoding, since the cookie standard, RFC 6265, has none. `Cookie.set(response, name, value, options)` gives the response back with one more `set-cookie` header, so several calls set several cookies, and `Cookie.delete(response, name, options)` sets one that expires at once. It takes the options the cookie was set with, since a browser deletes a cookie only when the name, path and domain match, and ignores a `Secure` deletion sent over plain HTTP; a `max_age` or `expires` among them is replaced. The options are a record of any of `path`, `domain`, `max_age` in seconds, `expires` as a Unix time, `secure`, `http_only` and `same_site`, one of `"strict"`, `"lax"` and `"none"`, and what is left out takes the safe default: `path` `/`, `secure` and `http_only` true, `same_site` `"lax"`. A browser sends a secure cookie only over HTTPS, or to `localhost`, so a program served over plain HTTP on another host says `secure: false`. A name or value with a character the standard forbids, such as a space, a `;`, a `,` or a quote, stops the program with an error naming the cookie, since a browser would cut the value short where it is, and so does `same_site: "none"` without `secure`, which browsers reject, or an option that is not one of the seven.

A session is a record kept in a cookie called `session`, encrypted and signed so that the client can neither read it nor change it. `Session.keys(keys)` gives the keys, each 32 random bytes in base64, which `Session.key()` makes; `Session.write(response, session, options)` seals the record with the first key and sets the cookie with the `Cookie` defaults and the options, and `max_age` is one day unless the options say otherwise; `Session.read(request)` gives the record back, or `{}` when there is no session, it was sealed with a key that is no longer given, it was changed, or its time is up; and `Session.clear(response, options)` deletes it, given the options it was written with. The time is sealed inside the cookie, so a client that keeps a cookie longer than its `max_age` gets `{}` all the same. A login, a page that needs it and a logout:

```js
Session.keys([Process.env("SESSION_KEY") ?? Session.key()])

fn login(request: Request, params: list<list<string>>) -> Response {
    let form = request.json()
    if form.password != "open sesame" {
        return Response.error(401, "wrong password")
    }
    let welcome = Cookie.set(Response.text("welcome"), "theme", "dark", { http_only: false, max_age: 365 * 86400 })
    return Session.write(welcome, { user: form.user }, { max_age: 7 * 86400 })
}

fn me(request: Request, params: list<list<string>>) -> Response {
    let session = Session.read(request)
    if !keys(session).contains("user") {
        return Response.error(401, "log in first")
    }
    let cookies = Cookie.parse(request)
    let theme = "light"
    if keys(cookies).contains("theme") {
        theme = cookies.theme
    }
    return Response.text("hello ${session.user}, in ${theme}")
}

fn logout(request: Request, params: list<list<string>>) -> Response {
    return Session.clear(Response.text("bye"), {})
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Http.serve(8080, Http.router([
    Route { method: "POST", pattern: "/login", handler: login },
    Route { method: "GET", pattern: "/me", handler: me },
    Route { method: "POST", pattern: "/logout", handler: logout },
], missing))
```

A `POST` of `{"user": "ada", "password": "open sesame"}` to `/login` answers with two cookies:

```text
set-cookie: theme=dark; Path=/; Max-Age=31536000; Secure; SameSite=Lax
set-cookie: session=9ZR9h9tc9sYsrj5xcZKz1tfvwjRWqxulg-cZkkM29S3vwMDWlGorZso4tTuSTl6ODQyRr2Al; Path=/; Max-Age=604800; Secure; HttpOnly; SameSite=Lax
```

and a `GET` of `/me` that sends them back answers `hello ada, in dark`. A key made by `Session.key()` when the program starts, as here when `SESSION_KEY` is not set, logs everyone out at every restart, so a real program keeps its key in its configuration. To change the key, put the new one first and keep the old one second, `Session.keys([new, old])`: sessions are written with the new key from then on and those written with the old one still read, and once they have all been written again or expired, at most `max_age` later, the old key can go. A session sealed with a key that is no longer given reads as `{}`, the same as no session. The record is written as JSON, so a function or a channel in it stops the program with an error naming the field, and a browser keeps no cookie over 4 KB, so a session that would be bigger is an error saying how big; a session holds an id and a few small fields, and anything larger belongs in a database under that id.

## Auth and JWT

`Auth.hash(password)` turns a password into a string to store, and `Auth.verify(password, hash)` says whether a password is the one it was made from. The hash is Argon2id, which needs 19 MiB of memory and two passes for every guess, so a stolen table of hashes cannot be tried on a graphics card thousands of guesses at a time; each hash takes about 10 milliseconds and has its own random salt, so the same password hashes differently every time. The string is in the PHC format, `$argon2id$v=19$m=19456,t=2,p=1$` followed by the salt and the hash, and `Auth.verify` reads the cost from it, so hashes made with a higher cost later still verify beside the old ones. A wrong password gives `false`; a string that is not such a hash stops the program with an error saying what one looks like, and so does one asking for more than 64 MiB, 16 passes or 8 lanes, since checking it would hold up the server. `Auth.token(bytes)` gives that many random bytes, from 16 to 64, as base64url without padding, the form for a session id, a password reset link or a secret, and `Auth.equal(a, b)` compares two strings in time that does not depend on where they differ, for comparing a secret a client sent with the program's own; strings of different lengths are simply not equal.

A JSON Web Token is a record of claims signed so that whoever holds the key can check that the program issued it and nobody changed it. `Jwt.sign(claims, key)` gives the token and `Jwt.verify(token, key)` gives the claims back, or stops the program with an error saying what failed: the signature, the expiry, the shape of the token. The key is a record that names one algorithm: `{ hs256: secret }` signs and verifies with HMAC-SHA256 and a secret of at least 32 bytes, which `Auth.token(32)` makes, and `{ es256: key }` with ECDSA on P-256, where one service signs with the private key and others verify with the public one. `Jwt.keypair()` makes a pair, `{ private, public }`, both in base64 to keep in configuration; a PEM private key in PKCS#8 and a PEM public key from `openssl` are taken as well. A token whose header names another algorithm than the key is refused, so a token with `alg` `none`, or one signed with HMAC using the public key as the secret, never verifies. Every token needs an expiry: `claims.exp` is a Unix time in seconds, as `Process.now()` gives it, and `Jwt.sign` stops the program without one. `Jwt.verify` refuses a token whose `exp` has passed or whose `nbf` has not yet come, allowing 60 seconds either way for clocks that disagree. A `kid` in the key is written into the token's header and, when verifying, must match.

`Auth.bearer(request, key)` reads the request's `authorization: Bearer <token>` header, with `Bearer` in any case and one or more spaces before the token, verifies the token and gives its claims, or `{}` when the header is missing, is not a bearer token, or the token does not verify, the same way `Session.read` gives `{}` when there is no session. Since a failure is the client's and not the program's, it does not stop the program, which would answer 500; `Response.unauthorized()` answers 401 with `www-authenticate: Bearer`, which tells a client it needs a token. The reason a token was refused is written as a `debug` line by `Log`, so `Log.level("debug")` shows it. A login that checks a hashed password and hands out a token, and a page that needs it:

```js
let key = { hs256: Process.env("JWT_SECRET") ?? Auth.token(32) }
let stored = Auth.hash("open sesame")

fn login(request: Request, params: list<list<string>>) -> Response {
    let form = request.json()
    if form.user != "ada" || !Auth.verify(form.password, stored) {
        return Response.error(401, "wrong user or password")
    }
    let token = Jwt.sign({ sub: form.user, exp: Process.now() + 3600 }, key)
    return Response.from_json({ token: token })
}

fn me(request: Request, params: list<list<string>>) -> Response {
    let user = Auth.bearer(request, key)
    if user == {} {
        return Response.unauthorized()
    }
    return Response.text("hello ${user.sub}")
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Http.serve(8080, Http.router([
    Route { method: "POST", pattern: "/login", handler: login },
    Route { method: "GET", pattern: "/me", handler: me },
], missing))
```

A `POST` of `{"user": "ada", "password": "open sesame"}` to `/login` answers `{"token":"eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9..."}`, and a `GET` of `/me` with `authorization: Bearer` and that token answers `hello ada`; without it, or with a token changed anywhere or an hour old, it answers 401. A real program keeps its users' hashes in a database, not in a variable, and its secret in its configuration: a secret made by `Auth.token(32)` when the program starts, as here when `JWT_SECRET` is not set, ends every token at every restart. A token cannot be taken back before it expires, so keep its `exp` short and keep anything that must be revocable, such as a refresh token, in a database.

## Rate limiting

`Limit.check(request, name, rate, burst)` keeps a token bucket for each client address: the bucket holds up to `burst` tokens and fills at `rate` tokens a second, each request takes one, and a request that finds it empty is refused. It gives `none` when the request may go on, and otherwise a 429 `Response` with `retry-after` set to the whole seconds until a token is back, `x-ratelimit-limit` and `x-ratelimit-remaining`, and a short text body, so a route is one line with `??`, which runs its right side only when the left is `none`:

```js
fn hello(request: Request, params: list<list<string>>) -> Response {
    return Limit.check(request, "api", 10, 20) ?? Response.text("hello")
}

fn login(request: Request, params: list<list<string>>) -> Response {
    return Limit.check(request, "login", 0.1, 5) ?? Response.text("checking the password")
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Http.serve(8080, Http.router([
    Route { method: "GET", pattern: "/hello", handler: hello },
    Route { method: "POST", pattern: "/login", handler: login },
], missing))
```

Here a client may call `/hello` twenty times at once and then ten times a second, and may try five passwords at once and then one every ten seconds; the two names are separate buckets, so using one up leaves the other. The key is `request.ip`, with an IPv6 address taken as its whole `/64`, since one machine is usually given that many; behind a proxy, `request.ip` is the client's only when the proxy is in `trusted_proxies` (see `Http` above), and otherwise every request shares the proxy's bucket.

`Limit.allow(name, key, rate, burst)` is the bucket underneath, for a key that is not an address, such as a user name, so that one account cannot be guessed at from many addresses. A key longer than 128 bytes is kept as its SHA-256, so a long key costs no more memory than a short one. The burst, and the time to refill it at the rate, may each be at most 10,000,000,000 seconds' worth, about 317 years, and anything further is an error. It gives `{ allowed, remaining, retry_after, limit }`: `remaining` is the whole tokens left after this one, `retry_after` is 0 when allowed, and `limit` is `burst`. `Limit.headers(result)` turns it into the `x-ratelimit-limit` and `x-ratelimit-remaining` headers, for a response that should tell the client where it stands:

```js
let result = Limit.allow("reset", "ada@example.com", 0.01, 3)
if result.allowed {
    let reply = Response { status: 200, body: "sent", headers: Limit.headers(result) }
    print(reply.headers["x-ratelimit-remaining"])
}
```

```text
2
```

The buckets live in the server process, shared by every worker, so the limit holds for the whole server rather than per core. A bucket that has filled up again is the same as no bucket and is forgotten, and the server keeps at most 131,072 at once: when that many clients are mid-limit, the ones nearest to full are forgotten first. Several servers behind a load balancer each keep their own buckets, so a client gets the limit once per server. To share one limit between them, keep the buckets in Redis:

```js
let url = Process.env("REDIS_URL")
if url != none {
    Limit.shared(Redis.connect(url ?? ""))
}
```

From then on every bucket of the process is a Redis hash under `limit:name:key`, updated by one script that reads Redis's own clock, so the servers' clocks do not need to agree, and that expires the key once the bucket would be full again. If Redis cannot be reached, every request is refused with a 429 and `retry-after: 1` until it answers, and one `Log.error` line says so when it starts, not one per request, with at most one such line or its `info` counterpart a second when Redis comes and goes; `Limit.shared_with(redis, { fail_open: true })` allows every request instead, for a limit that is there to save work rather than to stop password guessing. A limit's name is a word without `:`, so that a Redis key names one bucket.

## Exercises

1. Print a random whole number from 1 to 100.
2. Write three lines to a file, read them back with `File.lines`, print how many there are, and delete the file.
3. Parse `[1, 2, 3]` with `Json.parse` and print the sum of the items. (The result is `any`, so use `.sum()` on it.)

### Solutions

```js
print(Math.random_int(1, 100))
```

```js
File.write("three.txt", "a\nb\nc\n")
let lines = File.lines("three.txt")
print(lines.len())
File.delete("three.txt")
```

```js
let items = Json.parse("[1, 2, 3]")
print(items.sum())
```
