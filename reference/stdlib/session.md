# Cookies and sessions

`Cookie` reads and sets cookies. `Session` keeps a small record in one, encrypted so that the client can neither read nor change it. The functions that set a cookie do not change the response they are given: they give a new one, which the handler has to return.

## Cookie.parse

```text
fn Cookie.parse(request: Request) -> record
```

The cookies a request came with, as a record of strings, `{}` when there are none. When a name comes twice the first one counts, a piece without `=` is skipped, and nothing is decoded.

```js
let request = Request { method: "GET", path: "/", query: "", query_params: {}, headers: { cookie: "theme=dark; lang=sq" }, body: "", bytes: bytes([]) }
let cookies = Cookie.parse(request)
print(cookies.theme, keys(cookies).contains("user"))
```

```output
dark false
```

It never fails. What it gives is whatever the client chose to send.

## Cookie.set

```text
fn Cookie.set(response: Response, name: string, value: string, options: record) -> Response
```

The response with one more cookie. The options, all of which may be left out:

| Option | Means | Without it |
|---|---|---|
| `path` | the part of the site that gets it | `/` |
| `domain` | a domain whose subdomains get it too | only this host |
| `max_age` | the seconds it is kept | until the browser closes |
| `expires` | the Unix time it is kept until | until the browser closes |
| `secure` | only sent over HTTPS, or to `localhost` | `true` |
| `http_only` | hidden from the page's scripts | `true` |
| `same_site` | `"strict"`, `"lax"` or `"none"`: whether requests from other sites carry it | `"lax"` |

```js
let response = Cookie.set(Response.text("saved"), "theme", "dark", { max_age: 86400, http_only: false })
print(response.headers["set-cookie"])
```

```output
["theme=dark; Path=/; Max-Age=86400; Secure; SameSite=Lax"]
```

| Case | Error |
|---|---|
| an empty name | `a cookie needs a name, got an empty one` |
| a space, `=`, `;` or another forbidden character in the name | `cookie name 'my theme' has a U+0020, which RFC 6265 forbids in a name` |
| a space, `;`, `,` or quote in the value | `cookie 'theme' has a ';' in its value, which RFC 6265 forbids and a browser would cut the value at` |
| an option that does not exist | `a cookie has no option 'age', the options are path, domain, max_age, expires, secure, http_only, same_site` |
| `max_age` or `expires` below 0 or not whole | `'max_age' should be a whole number of seconds from 0 up, got -1` |
| another `same_site` | `'same_site' should be "strict", "lax" or "none", got "maybe"` |
| `same_site: "none"` with `secure: false` | `cookie 'theme' has same_site "none" without secure, which browsers reject` |

## Cookie.delete

```text
fn Cookie.delete(response: Response, name: string, options: record) -> Response
```

The response with a cookie that expires at once, which makes the browser forget the one it has. Give the `path` and `domain` it was set with, since the browser takes others for a different cookie.

```js
print(Cookie.delete(Response.text("bye"), "theme", {}).headers["set-cookie"])
```

```output
["theme=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax"]
```

It fails as `Cookie.set` does. A cookie that was never set is not an error.

## Session.key, Session.keys

```text
fn Session.key() -> string
fn Session.keys(keys: list<string>)
```

`key` makes a new random key, 32 bytes in base64. `keys` gives the program the keys to use, before the first session is read or written: the first one writes, and all of them read, so an old key can stay in second place while a new one takes over. Make a key once and keep it in the configuration; one made at every start ends every session at every restart.

```js
Session.keys([Process.env("SESSION_KEY") ?? Session.key()])
print(Session.key().len())
```

```output
44
```

| Case | Error |
|---|---|
| an empty list | `Session.keys needs at least one key, got an empty list` |
| a string that is not such a key | `a session key should be 32 random bytes written in base64, make one with Session.key() and keep it in the program's configuration` |

## Session.write, Session.read

```text
fn Session.write(response: Response, session: record, options: record) -> Response
fn Session.read(request: Request) -> record
```

`write` gives the response with the record sealed into a cookie called `session`. The options are those of `Cookie.set`, with a `max_age` of one day unless given. `read` gives the record back.

```js
Session.keys([Session.key()])

fn handle(request: Request) -> Response {
    let session = Session.read(request)
    if !keys(session).contains("user") {
        return Session.write(Response.text("welcome"), { user: "ada" }, {})
    }
    return Response.text("hello again ${session.user}")
}

Http.serve(8080, handle)
```

```js
let first = Http.get("http://localhost:8080/")
let cookie = first.headers["set-cookie"].split(";")[0]
let second = Http.request("GET", "http://localhost:8080/", "", { cookie: cookie })
print(first.body, second.body)
```

```output
welcome hello again ada
```

`read` gives `{}` when there is no session, and also when it was changed, has run out, or was sealed with a key that is no longer given. None of these is an error, since it is the client that sends it.

| Case | Error |
|---|---|
| either one before `Session.keys` | `Session has no keys yet, give it them with Session.keys(...) before reading or writing a session` |
| a field that JSON cannot hold | `field 'f' cannot be kept in a session: a function cannot be written as JSON` |
| too much for a cookie | `the session cookie would be 5461 bytes, over the 4096 a browser keeps, so keep large data on the server and only its id in the session` |

## Session.clear

```text
fn Session.clear(response: Response, options: record) -> Response
```

The response with the session cookie deleted. Give it the `path` and `domain` the session was written with.

```js
print(Session.clear(Response.text("bye"), {}).headers["set-cookie"])
```

```output
["session=; Path=/; Max-Age=0; Secure; HttpOnly; SameSite=Lax"]
```

It makes the browser forget the session, but a copy of the cookie someone kept still reads until its time is up. To be able to end a session for good, keep it in a database and only its id in the cookie.
