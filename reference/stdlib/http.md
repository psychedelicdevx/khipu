# Http

`Http` is both sides of the web: a client for calling other servers, and the server. A handler gets a [`Request`](#request) and gives a [`Response`](#response), and a client call gives a `Response` too. Everything in `Http` but `router` is `uses Http`. [The book](../../book/11-standard-library.md) builds up a server step by step.

## get, post, post_json, request

```text
fn Http.get(url: string) -> Response uses Http
fn Http.post(url: string, body: string) -> Response uses Http
fn Http.post_json(url: string, value: any) -> Response uses Http
fn Http.request(method: string, url: string, body: string, headers: record) -> Response uses Http
```

Send a request to an `http://` or `https://` address and wait for the reply. `post_json` writes the value as JSON and sets the content type. `request` is the general form, for `GET`, `HEAD`, `POST`, `PUT`, `PATCH` and `DELETE` in any case, with headers of the program's own; the body is sent only with `POST`, `PUT` and `PATCH`.

This server is what the examples that follow talk to:

```js
fn handle(request: Request) -> Response {
    if request.path == "/hello" {
        return Response.text("hello ${request.query_params.name}")
    }
    if request.path == "/double" {
        return Response.from_json({ result: request.json().number * 2 })
    }
    return Response.error(404, "nothing at ${request.path}")
}

Http.serve(8080, handle)
```

```js
let base = "http://localhost:8080"
print(Http.get(base + "/hello?name=Ada").body)
print(Http.post_json(base + "/double", { number: 21 }).json().result)
let reply = Http.request("DELETE", base + "/notes/1", "", { "x-reason": "old" })
print(reply.status, reply.ok(), reply.body)
```

```output
hello Ada
42
404 false nothing at /notes/1
```

Any status is an answer and not an error, 404 and 500 included, so check `ok()` or `status`. Redirects are followed.

A connection is kept for the next request to the same server, up to 4 seconds, whichever task makes it.

| Case | Error |
|---|---|
| no answer from the server | `cannot reach http://localhost:1/: io: Connection refused (os error 61)`, or another reason in its place |
| not a web address | `cannot reach nope: bad uri: nope is missing scheme` |
| no full reply within 30 seconds | `cannot reach http://localhost:8080/: timeout: global`, or `cannot read the reply from ...` when it had begun |
| a reply over 10 MB | `cannot read the reply from http://localhost:8080/big: the response body is larger than request limit: 10485760` |
| a method that is not one of the six | `unknown HTTP method 'BREW'` |
| a header name or value that HTTP does not allow | `cannot reach http://localhost:8080/: http: invalid HTTP header name` |
| a value that JSON cannot hold | the errors of [`Json.stringify`](json.md#stringify) |

## request_with

```text
fn Http.request_with(method: string, url: string, options: record) -> Response uses Http
```

As `request`, with options for one call. All of them may be left out:

| Option | Meaning | Default |
|---|---|---|
| `headers` | a record of headers to send | none |
| `body` | a string or `bytes`, with `POST`, `PUT` and `PATCH` | empty |
| `timeout` | seconds until the call is given up, redirects included | 30 |
| `max_body` | the most bytes the reply may have | 10485760 |
| `truncate` | `true` takes the first `max_body` bytes of a longer reply instead of an error | `false` |
| `redirects` | how many redirects are followed, 0 to 20; with 0 the redirect itself is the reply | 10 |

`reply.url` is the address that answered in the end. When a redirect leads to another host, `authorization` and `cookie` are not sent there, and `--allow` asks for each host on the way.

```js
fn handle(request: Request) -> Response {
    if request.path == "/old" {
        return Response.redirect("/new")
    }
    return Response.text("a long page")
}

Http.serve(8080, handle)
```

```js
let page = Http.request_with("GET", "http://localhost:8080/old", { timeout: 5, max_body: 6, truncate: true })
print(page.body, page.url)
print(Http.request_with("GET", "http://localhost:8080/old", { redirects: 0 }).status)
```

```output
a long http://localhost:8080/new
303
```

| Case | Error |
|---|---|
| a reply longer than `max_body`, without `truncate` | `the reply from http://localhost:8080/new has more than 6 bytes` |
| more redirects than `redirects` | `cannot reach http://localhost:8080/old: more than 2 redirects` |
| a body with another method | `'body' needs POST, PUT or PATCH, got GET` |
| an option that is not in the table | `Http.request_with has no option 'follow', the options are headers, body, timeout, max_body, truncate, redirects` |

## Url.join

```text
fn Url.join(base: string, link: string) -> string
```

The address that a link on the page `base` leads to, by the rules of RFC 3986. Space around the link is left out. Nothing is asked over the network, and nothing in the link is encoded or decoded.

```js
let page = "https://example.com/shop/list?page=2"
print(Url.join(page, "item/7"))
print(Url.join(page, "../about#us"))
print(Url.join(page, "//cdn.example.com/a.js"))
print(Url.join(page, "?page=3"))
```

```output
https://example.com/shop/item/7
https://example.com/about#us
https://cdn.example.com/a.js
https://example.com/shop/list?page=3
```

A base without a scheme is the error `Url.join needs a base with a scheme such as https://, got '/shop'`.

## client

```text
fn Http.client(options: record) -> HttpClient uses Http
fn HttpClient.request(self, method: string, url: string, body: string, headers: record) -> Response uses Http
fn HttpClient.get(self, url: string) -> Response uses Http
fn HttpClient.post(self, url: string, body: string) -> Response uses Http
fn HttpClient.post_json(self, url: string, value: any) -> Response uses Http
fn HttpClient.get_all(self, urls: list<string>) -> list<Response> uses Http
fn HttpClient.upload(self, url: string, fields: record, files: record) -> Response uses Http, File
fn HttpClient.download(self, url: string, path: string) -> Response uses Http, File
```

For more than one call to the same service: a client keeps a beginning of the address, headers and cookies, and its connections stay open, which saves the time to open one for each call. Make it once at the top of the program; tasks and handlers can share it. The options, all of which may be left out:

| Option | Means | Without it |
|---|---|---|
| `base` | the beginning of every address that does not begin with `http://` or `https://` | none |
| `headers` | headers to send with every call; ones given to `request` take their place | none |
| `timeout` | seconds until a call is given up | 30 |
| `retries` | how often to try again, at most 20 | 0 |
| `cookies` | whether to keep the cookies of the answers and send them back | `false` |

```js
fn handle(request: Request) -> Response {
    if request.path == "/form" {
        let form = request.form()
        return Response.text("${form.get("name")} sent ${form.files[0].file_name}, ${form.files[0].size} bytes")
    }
    return Response.text("${request.path} for ${request.headers.authorization}")
}

Http.serve(8080, handle)
```

```js
let api = Http.client({ base: "http://localhost:8080", headers: { authorization: "Bearer x" }, retries: 3 })
print(api.get("/users").body)
for reply in api.get_all(["/users/1", "/users/2"]) {
    print(reply.body)
}
File.write("note.txt", "hello")
print(api.upload("/form", { name: "Ada" }, { note: "note.txt" }).body)
print(api.download("/report", "report.txt").status, File.read("report.txt"))
```

```output
/users for Bearer x
/users/1 for Bearer x
/users/2 for Bearer x
Ada sent note.txt, 5 bytes
200 /report for Bearer x
```

- `get_all` asks for up to 8 addresses at the same time and gives the answers in the order of the addresses.
- `upload` sends a form with `POST`: `fields` holds text, numbers and bools, `files` the path of a file for each name. The files are read while they are sent.
- `download` writes the answer to a file while it comes, whatever its size, and gives a `Response` with an empty body. The file appears under its name only when it is whole. When the status is not 2xx no file is written and the body is in the `Response`. For `upload` and `download` the `timeout` is how long the other side may be silent, not how long the whole may take.
- `retries` counts for an answer 429, 502, 503 or 504 and for a server that cannot be reached. The first pause is about half a second and each one is twice as long as the one before, up to 30 seconds, unless the server says how long with `retry-after`; when it wants more than a minute, its answer is given to the program. `POST` and `PATCH` are tried again only after a 429 or a 503, since after another failure nobody knows whether the server did what was asked.
- The headers of a client go only to the address in `base`. A redirect to another server is followed without `authorization` and `cookie`.
- Cookies are kept in memory and follow the rules of a browser for domain, path, `secure` and expiry.

| Case | Error |
|---|---|
| an option that is not in the table | `Http.client has no option 'retry', the options are base, headers, timeout, retries, cookies` |
| a `base` that is no web address | `cannot reach example.com: bad uri: example.com is missing scheme` |
| more than 10 redirects | `cannot reach http://localhost:8080/: more than 10 redirects` |
| a file that cannot be read or written | `cannot read note.txt: ` or `cannot write report.txt: ` and the reason |

The errors of [`get`](#get-post-post_json-request) are the same here. An error in one address of `get_all` stops them all.

## events, events_with

```text
fn Http.events(url: string) -> channel uses Http
fn Http.events_with(method: string, url: string, body: string, headers: record) -> channel uses Http
```

Read an answer that comes as server-sent events, the way many services send news or a long answer bit by bit, and what [`Response.events`](#responseevents) sends. They wait for the answer to begin and give a channel. `receive` waits for the next event and gives `none` when the server is done, and [`close`](channels.md#close) hangs up.

An event is a record: `data` is its text, `event` its name, `"message"` when the server gave none, `id` its id or `none`, and `retry` the seconds the server asks a client to wait before it connects again, or `none`. A stream that breaks is not opened again by itself; the last `id` in a header `last-event-id` tells most servers where to go on.

```js
fn count(client: channel) {
    for n in range(3) {
        send(client, { id: "${n}", data: { count: n } })
    }
    close(client)
}

fn handle(request: Request) -> Response {
    let client = channel()
    spawn(count, client)
    return Response.events(client)
}

Http.serve(8080, handle)
```

```js
let events = Http.events("http://localhost:8080/")
let event = receive(events)
while event != none {
    print(event.id, event.data)
    event = receive(events)
}
```

```output
0 {"count":0}
1 {"count":1}
2 {"count":2}
```

| Case | Error |
|---|---|
| no server there | `cannot reach http://localhost:1/: ` and the reason |
| an answer with another status than 200 or another type | `http://localhost:8080/ did not answer with events: status 401, type 'text/plain': ` and the first 300 characters of the answer |
| the connection breaks | the `receive` that is waiting stops with `lost the connection to http://localhost:8080/: ` and the reason |
| `send` to the channel | `the events of a server can only be received` |

## websocket, websocket_with

```text
fn Http.websocket(url: string) -> channel uses Http
fn Http.websocket_with(url: string, options: record) -> channel uses Http
```

Connect to a `ws://` or `wss://` address and give a channel: `send` sends a message, `receive` waits for the next and gives `none` when the other side has gone, `send` gives `false` then, and [`close`](channels.md#close) hangs up. The options, all of which may be left out:

| Option | Means | Without it |
|---|---|---|
| `protocols` | the subprotocols to offer, best first; [`channel.protocol`](channels.md#protocol) tells which was chosen | none offered |
| `certificate` | the path of a certificate to trust as well, for a server that signed its own | only well-known authorities |
| `ping_interval` | seconds of silence before the client asks whether the server is there | 30 |
| `ping_timeout` | seconds to wait for the answer to that | 30 |

```js
fn echo(socket: channel) {
    let message = receive(socket)
    while message != none {
        send(socket, "echo: ${message}")
        message = receive(socket)
    }
}

fn handle(request: Request) -> Response {
    return Response.websocket(echo)
}

Http.serve(8080, handle)
```

```js
let socket = Http.websocket("ws://localhost:8080/")
send(socket, "hello")
print(receive(socket))
close(socket)
```

```output
echo: hello
```

| Case | Error |
|---|---|
| an address that is not `ws://` or `wss://` | `Http.websocket needs a ws:// or wss:// address, got http://localhost` |
| no server there | `cannot reach ws://localhost:1/: Connection refused (os error 61)` |
| the server answers without a websocket | `ws://localhost:8080/ did not accept the websocket: HTTP/1.1 404 Not Found` |
| a protocol with a space or another character it may not have | `a websocket protocol must be a token, got "a b"` |
| a time that is not above 0 | `the websocket option ping_interval must be a number of seconds above 0, got 0` |
| the server stops answering | the `receive` that is waiting stops with an error that says the websocket `timed out` |

## serve, serve_with

```text
fn Http.serve(port: number, handler: fn(Request) -> Response) uses Http
fn Http.serve_with(port: number, handler: fn(Request) -> Response, options: record) uses Http
```

Listen on a port and call the handler for every request. They never return: put them last, and stop the program with Ctrl-C, which lets requests being answered finish. Handlers run at the same time on several threads, each with its own copy of the program's variables, so a variable changed in one request is not seen reliably in the next; keep such state in a [database](database.md), in [Redis](redis.md) or in a task reached over a channel.

A server starts with two threads for each core, at least 4 and at most 64. When a request has waited 5 milliseconds and every thread has a handler that calculates or waits, more threads start, up to `max_handlers`, so a slow handler does not hold up the others. After 10 seconds in which fewer were needed, the later ones give back their copy of the program, and most of them end. Past `max_handlers` a request waits for a handler to finish, and after `wait_timeout` seconds it is answered 503 with `retry-after: 1` without a handler being called, and the [log](log.md) says how many were. Each thread keeps its own copy of the program's variables. Without `max_handlers` there are at most 256 handlers, and fewer when the copies for the later ones would take more than about 256 MB together.

```js
fn handle(request: Request) -> Response {
    return Response.text("you asked for ${request.path}")
}

Http.serve_with(8080, handle, { max_body: 1000000, trusted_proxies: ["127.0.0.1"] })
```

| Option | Means | Without it |
|---|---|---|
| `max_body` | the most bytes a request's body may have | 10485760 |
| `max_request_head` | the most bytes in the request line and all headers | 16384 |
| `max_header_line` | the most bytes in one header | 8192 |
| `max_headers` | the most headers | 100 |
| `max_requests` | the most requests on one connection before it is closed | no limit |
| `max_connections` | the most connections open at once; more wait to be accepted | 10000 |
| `max_handlers` | the most handlers that run at the same time, at least 1 | 256, or fewer as said above |
| `read_timeout` | seconds a client may take between two pieces of a request | 10 |
| `idle_timeout` | seconds a connection may stay open waiting for its next request | 5 |
| `request_timeout` | seconds a client may take to send a whole request | 30 |
| `wait_timeout` | seconds a request may wait for a handler before it is answered 503 | 30 |
| `trusted_proxies` | addresses of proxies whose `x-forwarded-for` header is believed for `request.ip` | none |

Up to 4096 connections may wait to be accepted, or as many as the system allows. macOS allows 128 (`kern.ipc.somaxconn`) and resets those beyond, so a burst of several hundred at the same moment can lose a few there; Linux allows 4096.

A number that is negative, or not whole where a count is wanted, is ignored and the usual value kept, and so is an option with a name that is not in the table.

A request that is malformed or over a limit is answered 400 without the handler being called, and so is one whose body comes in chunks (`transfer-encoding: chunked`). When the handler stops with an error, or gives something that is not a valid response, the client gets a 500 that says only `internal server error`, the reason goes to the [log](log.md), and the server carries on.

| Case | Error |
|---|---|
| a port that is not a whole number from 1 to 65535 | `Http.serve needs a port from 1 to 65535, got 0` |
| the port is taken, or not permitted | `cannot listen on port 8080: ` and the system's reason |
| `trusted_proxies` that is not a list | `'trusted_proxies' should be a list of addresses such as ["10.0.0.1"], got string` |
| something in it that is not an address | `'trusted_proxies' should hold addresses such as 10.0.0.1 or ::1, got 'proxy'` |

What the log says about a response that is not valid:

| The handler gave | Message |
|---|---|
| something else | `a handler must return a Response, got none` |
| a status outside 100 to 599 | `a response status must be from 100 to 599, got 42` |
| a body that is not a string or bytes | `a handler must return a Response with a string or bytes body` |
| a header with a line break in it | `header 'x-name' contains a line break` |
| a header name with a space or another character it may not have | `header 'x name' is not a valid header name` |

## serve_tls

```text
fn Http.serve_tls(port: number, cert_path: string, key_path: string, handler: fn(Request) -> Response) uses Http
```

As `serve`, over HTTPS, with a certificate and its private key from two PEM files. It takes no options; to set limits or trust a proxy, let the proxy handle TLS and use `serve_with` behind it.

```js
fn handle(request: Request) -> Response {
    return Response.text("private hello")
}

if File.exists("cert.pem") {
    Http.serve_tls(8443, "cert.pem", "key.pem", handle)
}
```

| Case | Error |
|---|---|
| a file that cannot be read | `cannot read certificate cert.pem: I/O error: No such file or directory (os error 2)`, or `cannot read key key.pem: ...` |
| a key that does not belong to the certificate | `cannot build TLS config: ` and the reason |

## files

```text
fn Http.files(folder: string) -> fn(Request) -> Response uses File
```

A handler that serves a folder. It fits as the last argument of [`router`](#router), so that everything without a route is looked for there, or as the whole handler.

```js
fn hello(request: Request, params: list<list<string>>) -> Response {
    return Response.text("hello")
}

let routes = [Route { method: "GET", pattern: "/hello", handler: hello }]
Http.serve(8080, Http.router(routes, Http.files("public")))
```

- `/style.css` is `public/style.css`, and a folder with a `/` at the end is the `index.html` in it. Without the `/` the browser is sent there with a 301. A folder without `index.html` is a 404; its content is never listed.
- Nothing outside the folder is served: a path with `..` in it is a 404, and so is a link that leads out. Files and folders whose name begins with a dot are a 404 as well, except `.well-known`.
- The type comes from the end of the name, with `application/octet-stream` for one that is not known.
- `etag` and `last-modified` go with every file, so a browser that has it already gets a 304 without a body. `cache-control` is `no-cache`: keep it, but ask each time.
- A request for a part of a file (`range`) gets that part with a 206. This is how a browser jumps inside a video.
- When the client takes it, `style.css.br` or `style.css.gz` beside `style.css` is sent in its place. Without them a text of 1 KB to 1 MB is compressed with gzip and kept in memory, at most 16 MB of them.
- A file over 1 MB is read in pieces while it is sent.
- `GET` and `HEAD` are answered, anything else is a 405.

A folder that is not there is the error `cannot read public: it does not exist`, which in a handler is a 500.

## router

```text
fn Http.router(routes: list<Route>, not_found: any) -> fn(Request) -> Response
```

Makes a handler out of a list of [routes](#route). The first route whose method and pattern both match is used, and its handler is called with the request and the parts of the path the pattern names. When none matches, `not_found` is called with the request alone.

```js
fn note(request: Request, params: list<list<string>>) -> Response {
    return Response.text("note ${params[0][1]}")
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Http.serve(8080, Http.router([
    Route { method: "GET", pattern: "/notes/:id", handler: note },
], missing))
```

```js
print(Http.get("http://localhost:8080/notes/7").body)
print(Http.post("http://localhost:8080/notes/7", "").status)
```

```output
note 7
404
```

A path that exists under another method is not told apart from one that does not exist: both go to `not_found`.

## Route

```text
struct Route {
    method: string,
    pattern: string,
    handler: any,
    max_body: number?,
    timeout: number?,
}
```

`method` is written in capitals, or is `"*"` for any. `handler` is a function of the request and the parameters, `fn(Request, list<list<string>>) -> Response`. It is not checked until a request reaches it, so a handler with the wrong number of parameters is a 500 then.

`max_body` and `timeout` may be left out. A body with more than `max_body` bytes is answered 413 without the handler being called; `max_body` of [`serve_with`](#serve-serve_with) holds for every route and comes first. A handler that takes longer than `timeout` seconds is stopped, the client gets a 504, and the [log](log.md) says so. It is stopped while it calculates in Khipu or waits for a channel, and [`Http.get`](#get-post-post_json-request) gives up when the time is over. A database query, or a loop over numbers alone that runs as native code, is not cut short: the 504 comes when it ends.

```js
fn save(request: Request, params: list<list<string>>) -> Response {
    return Response.text("${request.bytes.len()} bytes")
}

fn wait(request: Request, params: list<list<string>>) -> Response {
    receive(channel())
    return Response.no_content()
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Http.serve(8080, Http.router([
    Route { method: "POST", pattern: "/notes", handler: save, max_body: 5 },
    Route { method: "GET", pattern: "/wait", handler: wait, timeout: 0.1 },
], missing))
```

```js
print(Http.post("http://localhost:8080/notes", "hello").body)
print(Http.post("http://localhost:8080/notes", "hello again").body)
print(Http.get("http://localhost:8080/wait").status)
```

```output
5 bytes
the body may have at most 5 bytes, got 11
504
```

| Case | Error |
|---|---|
| a `max_body` that is negative or not whole | `'max_body' of a route should be a whole number from 0 up, got -1` |
| a `timeout` that is not above 0, or more than a day | `'timeout' of a route should be a number of seconds above 0 and up to 86400, got 0` |

## cors, secure

```text
fn Http.cors(handler: fn(Request) -> Response, options: record) -> fn(Request) -> Response
fn Http.secure(handler: fn(Request) -> Response, headers: record) -> fn(Request) -> Response
```

Each takes a handler and gives a handler that adds headers to every answer, errors as well. They go around a router, one around the other, and a function of your own that takes a handler and gives one fits between them.

```js
fn hello(request: Request) -> Response {
    return Response.text("hello")
}

let api = Http.cors(hello, { origins: ["https://app.example.com"] })
Http.serve(8080, Http.secure(api, { "x-frame-options": "SAMEORIGIN" }))
```

```js
let reply = Http.request("GET", "http://localhost:8080/", "", { origin: "https://app.example.com" })
print(reply.headers["access-control-allow-origin"], reply.headers["x-frame-options"])
```

```output
https://app.example.com SAMEORIGIN
```

`cors` lets pages from other origins read the answers, and answers the question a browser asks first (an `OPTIONS` request with `access-control-request-method`) with a 204, without calling the handler. A page from an origin that is not listed gets no such header, and its browser keeps the answer from it. This guards the visitors of other pages, not the server: programs that are no browsers can ask what they like.

| Option | Means | Without it |
|---|---|---|
| `origins` | the origins that may read, a list, or `"*"` for all | an error, it has to be said |
| `methods` | the methods they may use | GET, HEAD, POST, PUT, PATCH, DELETE |
| `headers` | the headers they may send | the ones the browser asks for |
| `exposes` | the headers of the answer they may see besides the usual few | none |
| `credentials` | whether cookies are sent along; not with `"*"` | `false` |
| `max_age` | seconds a browser may remember the permission | 600 |

`secure` adds these headers. What `headers` says takes the place of one, `none` leaves one out, and a header the handler set itself stays.

| Header | Value | Prevents |
|---|---|---|
| `x-content-type-options` | `nosniff` | that a browser takes a file for something else than its type |
| `x-frame-options` | `DENY` | that another page shows yours in a frame |
| `referrer-policy` | `strict-origin-when-cross-origin` | that other sites learn the path a visitor came from |
| `cross-origin-opener-policy` | `same-origin` | that a page that opened yours reaches into it |
| `strict-transport-security` | `max-age=31536000` | that a browser that came over https comes back without it |

A `content-security-policy` depends on the page, so it is not among them; add yours to `headers`.

| Case | Error |
|---|---|
| no `origins` | `Http.cors needs the option origins, a list of origins or "*"` |
| `"*"` with `credentials: true` | `Http.cors needs a list of origins to allow credentials, "*" is not enough` |
| something that is not an origin | `'origins' should hold origins such as https://example.com, got 'example.com'` |
| an option that is not in the table | `Http.cors has no option 'age', the options are origins, methods, headers, exposes, credentials, max_age` |

## match_path

```text
fn match_path(pattern: string, path: string) -> list<list<string>>?
```

What `router` uses to compare a path with a pattern. A piece of the pattern that starts with `:` matches any one piece of the path. The result is a list of `[name, value]` pairs in the order of the pattern, `[]` when it has no names, and `none` when the path does not match.

```js
print(match_path("/shops/:shop/items/:id", "/shops/north/items/7"))
print(match_path("/about", "/about"), match_path("/shops/:shop", "/shops/north/"))
```

```output
[["shop", "north"], ["id", "7"]]
[] none
```

The two must have the same number of pieces, so a slash at the end matters. A name matches an empty piece as well, and values are given as they came, with `%20` and the like not decoded.

## Request

```text
struct Request {
    method: string,
    path: string,
    query: string,
    query_params: record,
    headers: record,
    body: string,
    bytes: bytes,
    id: string?,
    ip: string?,
    params: list<list<string>>?,
}
```

| Field | Holds |
|---|---|
| `method` | `GET`, `POST` and so on |
| `path` | the path without the query, as sent, with `%20` and the like not decoded |
| `query` | what came after `?`, as sent |
| `query_params` | the same as a record, decoded; when a name comes twice the last one counts, and a name without `=` has the value `""` |
| `headers` | the headers, with their names in lower case |
| `body` | the body as text, with anything that is not UTF-8 replaced |
| `bytes` | the body as it came |
| `id` | the id that [`Log`](log.md) writes on each line of this request |
| `ip` | the client's address, without the port |
| `params` | the parts of the path that the route names; read them with `param` |

Reading a field of `query_params` or `headers` that the client did not send is an error, as for any field a record does not have. [`query_param`](#requestparam-requestparam_number-requestquery_param-requestquery_number) gives `none` instead, and for a header ask `keys(request.headers)` first.

A program can make a `Request` itself, as the examples on these pages do to try a handler without a server; `id`, `ip` and `params` may be left out.

## Request.json

```text
fn Request.json(self) -> any
```

The body as [`Json.parse`](json.md#parse) reads it, with the same errors. In a handler that goes no further, a client that sends something else than JSON gets a 400 with that message.

```js
fn total(request: Request) -> Response {
    return Response.text("${request.json().prices.sum()}")
}

let body = "{\"prices\": [2, 3]}"
print(total(Request { method: "POST", path: "/", query: "", query_params: {}, headers: {}, body: body, bytes: body.to_bytes() }).body)
```

```output
5
```

## Request.param, Request.param_number, Request.query_param, Request.query_number

```text
fn Request.param(self, name: string) -> string
fn Request.param_number(self, name: string) -> number
fn Request.query_param(self, name: string) -> string?
fn Request.query_number(self, name: string) -> number?
```

The parts of the path that the [route](#route)'s pattern names, and the parameters of the query, each as text or as a number. A parameter of the query that was not sent is `none`.

```js
fn page(request: Request, params: list<list<string>>) -> Response {
    let size = request.query_number("size") ?? 20
    return Response.text("page ${request.param_number("number")} of ${request.param("book")}, ${size} lines")
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Http.serve(8080, Http.router([
    Route { method: "GET", pattern: "/books/:book/:number", handler: page },
], missing))
```

```js
print(Http.get("http://localhost:8080/books/emma/3").body)
let wrong = Http.get("http://localhost:8080/books/emma/3?size=big")
print(wrong.status, wrong.body)
```

```output
page 3 of emma, 20 lines
400 the parameter 'size' should be a number, got 'big'
```

| Case | Error | Status |
|---|---|---|
| a value that is not a number | `the parameter 'size' should be a number, got 'big'` | 400 |
| a name the pattern does not have | `the route has no parameter 'id'` | 500 |

## Request.form, Request.form_with

```text
fn Request.form(self) -> Form
fn Request.form_with(self, options: record) -> Form
```

What a page sent with a `<form>`: fields as `application/x-www-form-urlencoded`, or fields and files as `multipart/form-data`.

```js
fn sign(request: Request) -> Response {
    let form = request.form()
    let saved = 0
    for file in form.files {
        saved = saved + 1
        file.save("photo-${saved}.png")
    }
    return Response.text("thank you ${form.get("name") ?? "stranger"}, ${saved} files")
}

Http.serve(8080, sign)
```

The options keep a form small, and all of them may be left out. `max_body` of [`serve_with`](#serve-serve_with) holds for the whole request.

| Option | Means | Without it |
|---|---|---|
| `max_parts` | the most fields and files | 1000 |
| `max_field` | the most bytes in one field | 1048576 |
| `max_file` | the most bytes in one file | no limit but `max_body` |

A body over 1 MB goes to a temporary file instead of memory while it arrives, and `save` copies out of it, so a large upload needs little memory. Reading `request.body`, `request.bytes` or `file.bytes()` brings it into memory. `max_body` is 10 MB unless `serve_with` says more. A client that asks first with `Expect: 100-continue` is told to go on.

A request that is not such a form is the client's mistake: when the handler does not go on, the client gets the message below with the status beside it, and nothing goes to the log.

| Case | Error | Status |
|---|---|---|
| another content type | `the request does not hold a form, its content type is 'application/json'` | 415 |
| no boundary in the content type | `the form does not say what separates its parts` | 400 |
| a body cut short or badly written | `the form is broken: the last part does not end`, or another reason in its place | 400 |
| more parts than allowed | `the form has more than 1000 parts` | 413 |
| a field or file that is too large | `the file 'photo' of the form is larger than 2000 bytes` | 413 |

## Form

```text
struct Form {
    fields: list<list<string>>,
    files: list<Upload>,
}
fn Form.get(self, name: string) -> string?
fn Form.all(self, name: string) -> list<string>
fn Form.file(self, name: string) -> Upload?
```

`fields` holds a `[name, value]` pair for each field, in the order they came. `get` gives the value of a field, the last one when it came several times, and `none` when it did not come; `all` gives every value, as for a group of checkboxes; `file` gives the first file with that name.

```js
let request = Request { method: "POST", path: "/", query: "", query_params: {}, headers: { "content-type": "application/x-www-form-urlencoded" }, body: "name=Ada+L.&tag=a&tag=b", bytes: bytes([]) }
let form = request.form()
print(form.get("name"), form.all("tag"), form.get("age"))
```

```output
Ada L. ["a", "b"] none
```

## Upload

```text
struct Upload {
    name: string,
    file_name: string,
    type: string,
    size: number,
    held: any,
}
fn Upload.bytes(self) -> bytes
fn Upload.save(self, path: string) uses File
```

A file in a form. `name` is the name of the field, `file_name` what the client calls the file, without folders, `type` the content type the client gave it, `application/octet-stream` without one, and `size` its bytes. `bytes` reads it and `save` writes it to a path. A browser sends a file with the name `""` and no bytes for a file field left empty.

The name and the type are what the client says, so look at the bytes before you trust them, and keep files under names of your own: two clients may send the same.

`save` stops with the errors of [`File.write_bytes`](file.md#write_bytes).

## Request.is_websocket, Request.protocol

```text
fn Request.is_websocket(self) -> bool
fn Request.protocol(self, supported: list<string>) -> string?
```

Whether the client asks to open a websocket, and the first of the given subprotocols that it offers, or `none` if it offers none of them.

```js
fn chat(socket: channel) {
    send(socket, "speaking ${socket.protocol() ?? "plain"}")
}

fn handle(request: Request) -> Response {
    if !request.is_websocket() {
        return Response.text("a page")
    }
    return Response.websocket_with(chat, { protocol: request.protocol(["chat.v2", "chat.v1"]) })
}

Http.serve(8080, handle)
```

```js
print(Http.get("http://localhost:8080/").body)
print(receive(Http.websocket_with("ws://localhost:8080/", { protocols: ["chat.v1"] })))
print(receive(Http.websocket("ws://localhost:8080/")))
```

```output
a page
speaking chat.v1
speaking plain
```

## Response

```text
struct Response {
    status: number,
    body: any,
    headers: record,
    bytes: bytes?,
    url: string?,
}
```

A reply, made by a handler or given by a client call. A handler's `body` is a string or `bytes`. In a client's reply `body` is the text, with anything that is not UTF-8 replaced, and `bytes` holds it as it came. The names of a client's reply headers are in lower case, and of a header that was sent twice, the name gives the first. `url` is the address that answered in the end, after all redirects.

A header whose value is a list of strings is sent once for each, as `set-cookie` needs. `content-length`, `connection` and `transfer-encoding` are the server's business: a handler that sets them is ignored. Without a `content-type`, `text/plain; charset=utf-8` is sent.

```js
let made = Response { status: 201, body: "made", headers: { location: "/notes/8" } }
print(made.status, made.headers.location)
```

```output
201 /notes/8
```

## Response.text, Response.html, Response.from_json, Response.error, Response.unauthorized

```text
fn Response.text(body: string) -> Response
fn Response.html(body: string) -> Response
fn Response.from_json(value: any) -> Response
fn Response.error(status: number, message: string) -> Response
fn Response.unauthorized() -> Response
```

Responses for the usual cases: status 200 with plain text, HTML or JSON, any status with a message as plain text, and a 401 whose `www-authenticate: Bearer` header tells the client that it needs a token.

```js
print(Response.html("<h1>Hi</h1>").headers)
print(Response.from_json({ id: 7 }).body, Response.error(404, "no such note").status)
print(Response.unauthorized().headers["www-authenticate"])
```

```output
{content-type: "text/html; charset=utf-8"}
{"id":7} 404
Bearer
```

`from_json` stops with the errors of [`Json.stringify`](json.md#stringify). `error` takes any number, and one outside 100 to 599 is found when the response is sent. Text from a client that goes into `html` should go through [`Html.escape`](#htmlescape) first.

## Response.redirect, Response.no_content

```text
fn Response.redirect(location: string) -> Response
fn Response.no_content() -> Response
```

`redirect` sends the browser to another address with a 303, which a browser always follows with a GET, also after a form was sent. For an address that has moved for good, set `status` to 308. `no_content` is a 204 without a body, for something done with nothing to show.

```js
let reply = Response.redirect("/notes/7")
print(reply.status, reply.headers.location, Response.no_content().status)
```

```output
303 /notes/7 204
```

Never redirect to an address that comes from the request without checking it: a link to your site would then lead anywhere.

## Response.file

```text
fn Response.file(path: string) -> Response uses File
```

A 200 with the bytes of a file as its body, and the type `application/octet-stream`, which browsers save instead of showing. To have it shown, give the type:

```js
File.write("style.css", "body { margin: 0 }")
let page = Response.file("style.css")
page.headers["content-type"] = "text/css"
print(page.status, page.body.len(), page.headers["content-type"])
```

```output
200 18 text/css
```

| Case | Error |
|---|---|
| a file that cannot be read | `cannot read style.css: it does not exist`, which in a handler is a 500 |

On Linux and macOS a file of at most 64 KB may be answered from memory while the system says that it has not changed: each thread keeps up to 768 KB of them. A change made before the call by writing, truncating, renaming, deleting, changing permissions or moving a link is always in the answer. Three kinds of change can be missed for up to a second: a write through a memory mapping, a change made by another machine on a network drive, and one whose time was set back on a drive that records no change time, such as FAT. [`File.read_bytes`](file.md#read_bytes) always reads the file.

The path is used as it is. Never build it from what a client sent without checking it, since `../` leads out of the folder; [`--allow file=public`](../09-errors.md#what-a-program-may-reach) keeps the program inside one.

## Response.stream

```text
fn Response.stream(producer: any) -> Response
```

A 200 whose body is sent piece by piece while it is made. The producer is a function that gets another function, and calls that one with each piece: a string, or `bytes` as they are. Anything else is sent as `print` would write it, and an empty piece is skipped.

```js
fn handle(request: Request) -> Response {
    return Response.stream(fn(emit: any) {
        for n in range(3) {
            emit("line ${n}\n")
        }
    })
}

Http.serve(8080, handle)
```

```js
print(Http.get("http://localhost:8080/").body.lines())
```

```output
["line 0", "line 1", "line 2"]
```

The type is `text/plain; charset=utf-8` unless `headers` says something else. The status and headers are gone before the first piece, so they cannot be changed, and an error in the producer cannot become a 500: the connection is closed with the body cut short.

## Response.events

```text
fn Response.events(events: channel) -> Response
```

Answer with server-sent events: what is sent to the channel goes to the client at once, as long as the channel is open. A page reads them with `new EventSource("/news")`, a Khipu program with [`Http.events`](#events-events_with), where there is an example. The handler gives the channel to a task and returns, so an open stream holds no handler and the server can have thousands.

Send a string, or a record with any of these fields:

| Field | Means |
|---|---|
| `data` | the content: a string as it is, anything else as JSON |
| `event` | a name for this kind of event, on one line |
| `id` | an id, which a browser sends back as `last-event-id` when it connects again |
| `retry` | the seconds a browser should wait before it connects again |

`close` ends the stream. When the client leaves, the channel closes: [`is_closed`](channels.md#is_closed) is then `true` and a `receive` on it gives `none`, so a task can stop its work, and `send` gives `false`. That is no error and ends nothing but this stream. A client that says nothing for 15 seconds is sent a comment that it does not see, which keeps proxies from cutting the connection and shows whether the client is still there.

| Case | Error |
|---|---|
| something else than a string or a record | `an event should be a string or a record, got number` |
| a field that is not in the table | `an event has no field 'name', the fields are data, event, id and retry` |
| a name or id with a line break, or not a string | `'id' of an event should be a string on one line, got 7` |
| a `retry` that is negative or no number | `'retry' of an event should be a number of seconds from 0 up, got -1` |
| the same channel in two responses | `a channel can only carry the events of one response` |

These stop the task that sends. For an event sent before the handler returned, the client gets a 500.

## Response.websocket, Response.websocket_with

```text
fn Response.websocket(handler: any) -> Response
fn Response.websocket_with(handler: any, options: record) -> Response
```

Accept a websocket and run the handler as a task, with a channel for the socket. The socket closes when the handler returns, with code 1000, or 1011 if it stopped with an error. The one option is `protocol`, the subprotocol to answer with, or `none`; it has to be one the client offered. There are examples under [`websocket`](#websocket-websocket_with) and [`Request.protocol`](#requestis_websocket-requestprotocol).

| Case | What happens |
|---|---|
| the request does not ask for a websocket | the client gets a 426 that says `this address only speaks websockets` |
| a protocol the client did not offer | the client gets a 500, and the log has `the client did not offer the websocket protocol 'chat.v3'` |

A client may leave at any time. `receive` then gives `none` and `send` gives `false`, also in another task that sends to the same socket, so nothing stops but this conversation. Only a `send` after the program itself called `close` is an error.

## Response.ok, Response.json

```text
fn Response.ok(self) -> bool
fn Response.json(self) -> any
```

Whether the status is from 200 to 299, and the body as [`Json.parse`](json.md#parse) reads it.

```js
let reply = Response.from_json([1, 2])
print(reply.ok(), Response.error(500, "").ok(), reply.json().sum())
```

```output
true false 3
```

`json` stops with `invalid JSON: ...` when the body is something else, which an error page usually is, so ask `ok()` first.

## Html.escape

```text
fn Html.escape(text: string) -> string
```

The text with `&`, `<`, `>`, `"` and `'` written as HTML entities, so that a browser shows it and does not run it. It is safe between tags and inside a quoted attribute, but not inside a `<script>` or as an attribute without quotes. A text with none of the five is given back as it is, without a copy.

```js
print(Html.escape("<b>Tom & \"Jerry\"</b>"))
```

```output
&lt;b&gt;Tom &amp; &quot;Jerry&quot;&lt;/b&gt;
```
