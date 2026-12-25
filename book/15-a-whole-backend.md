# 15. A whole backend

Chapter 11 showed each module of the standard library on its own. This chapter puts them together in one program, `examples/backend/main.kp`: a service with users in Postgres, passwords hashed with Argon2id, a sealed cookie session for a browser and a bearer token for an API client, a sign-in limit shared through Redis, an audit log in SQLite, one JSON log line per request, metrics for Prometheus and a health route. It is about 180 lines. Read it top to bottom once, then come back here for the why of each part.

## Running it

The example needs a Postgres and a Redis, named by the same variables the test suite uses:

```bash
KHIPU_POSTGRES_URL='postgres://postgres:khipu@localhost:5432/postgres?sslmode=disable' \
KHIPU_REDIS_URL='redis://:khipu@localhost:6379/1' \
khipu examples/backend/main.kp
```

It listens on 8080, or on `PORT`. `SESSION_KEY` and `JWT_SECRET` are read when set and made up when not, so sessions and tokens outlive a restart only when both are set; `AUDIT_DB` names the SQLite file, `audit.sqlite` in the working directory by default. In CI the example runs against the same Postgres and Redis as the rest of the suite, through `tests/backend.rs`, which walks every route below.

## Setting up

The program starts by refusing to run without its services, then connects to all three stores and makes its tables:

```excerpt examples/backend/main.kp
let postgres_url = Process.env("KHIPU_POSTGRES_URL")
let redis_url = Process.env("KHIPU_REDIS_URL")
if postgres_url == none || redis_url == none {
    print("set KHIPU_POSTGRES_URL and KHIPU_REDIS_URL to run the example backend")
    Process.exit(1)
}

let db = Postgres.connect(postgres_url ?? "")
let cache = Redis.connect(redis_url ?? "")
let audit = Sqlite.connect(Process.env("AUDIT_DB") ?? "audit.sqlite")
let key = { hs256: Process.env("JWT_SECRET") ?? Auth.token(32) }
let nobody = Auth.hash(Auth.token(16))
```

`db`, `cache` and `audit` are top-level values, so every handler sees them, and each is a pool shared by all the server's workers. The audit log is a file rather than `":memory:"` because a memory database belongs to one connection, and a pool has several. `nobody` is the hash of a random password; the sign-in route checks against it when the name is unknown, so an unknown name takes as long to refuse as a wrong password, and the time a sign-in takes does not say which names exist.

The tables come from two folders of [migrations](11-standard-library.md#migrate), one for each database. A server that starts applies the files its database has not seen, so a new table or column is a new file there, and nobody has to run it by hand:

```excerpt examples/backend/main.kp
Migrate.run(db, "examples/backend/migrations")
Migrate.run(audit, "examples/backend/audit")
```

The paths start at the folder the program is started from, the top of the repository here.

Four lines then switch on what the server does by itself:

```excerpt examples/backend/main.kp
Session.keys([Process.env("SESSION_KEY") ?? Session.key()])
Limit.shared(cache)
Log.requests(true)
Metrics.expose("/metrics")
```

From here on every session cookie is sealed with that key, every rate-limit bucket lives in Redis under `limit:name:address` so that a second server behind the same load balancer shares the count, every request is one `info` line on stderr, and `GET /metrics` is answered before the router sees it.

## Two helpers

`record_event` writes one row to the audit table and one log line. The row keeps `request.id`, the id the server minted for this request and sent back in the `x-request-id` header, so a line in the log and a row in the audit table can be matched:

```excerpt examples/backend/main.kp
fn record_event(request: Request, event: string, user: string) {
    audit.execute("insert into audit (at, request, ip, event, user) values ($1, $2, $3, $4, $5)", [Process.now(), request.id ?? "", request.ip ?? "", event, user])
    Log.info(event, { user: user })
}
```

`current_user` is how a route finds out who is asking. It tries the session cookie first and the bearer token second, and gives `{}` when neither is there, since both `Session.read` and `Auth.bearer` give `{}` rather than stopping the program when the client sent nothing usable:

```excerpt examples/backend/main.kp
fn current_user(request: Request) -> record {
    let session = Session.read(request)
    if keys(session).contains("user") {
        return { id: session.id, name: session.user }
    }
    let claims = Auth.bearer(request, key)
    if keys(claims).contains("sub") {
        return { id: claims.uid, name: claims.sub }
    }
    return {}
}
```

When a client sends both, the cookie wins and the token is never looked at, so a browser that still holds a session cookie cannot act as another user by adding a header. Every protected route begins the same way, `let user = current_user(request)` and `Response.unauthorized()` when it is `{}`. A missing field is an error in Khipu, which is why the test is `keys(session).contains("user")` and not `session.user != none`.

## POST /signup

The body is JSON with a `name` and a `password`. `credentials` checks what can be checked before any field is touched: that the request says `content-type: application/json`, that what `request.json()` gave is a record and not a list or a number, that both fields are there, and that both are strings; then that each has a sensible length. It gives `{}` for anything else, which the route turns into a 400 that says what it wanted. Khipu has no way to ask a value its type yet, so the shape tests go through `Json.stringify`: a record's text starts with `{` and a string's with `"`. A body that claims to be JSON and is not needs no test: `request.json()` stops the handler, and the client gets a 400 that says where the JSON is broken:

```excerpt examples/backend/main.kp
fn sign_up(request: Request, params: list<list<string>>) -> Response {
    let form = credentials(request)
    if form == {} {
        return Response.error(400, "send {\"name\": ..., \"password\": ...} with a name of 1 to 64 characters and a password of 8 to 256")
    }
    let rows = db.query("insert into users (name, hash) values ($1, $2) on conflict (name) do nothing returning id", [form.name, Auth.hash(form.password)])
    if rows.is_empty() {
        return Response.error(409, "the name ${form.name} is taken")
    }
    record_event(request, "signed up", form.name)
    return Response { status: 201, body: Json.stringify({ id: rows[0].id, name: form.name }), headers: { "content-type": "application/json" } }
}
```

The password is stored only as `Auth.hash` gives it. The insert and the uniqueness check are one statement: `on conflict do nothing returning id` gives a row when the name was free and none when it was taken, so two sign-ups of the same name at the same moment cannot both succeed, and the route never has to read before it writes.

## POST /signin

Sign-in is the one route that must be slow to guess at, so it is wrapped in a limit before anything else runs:

```excerpt examples/backend/main.kp
fn sign_in(request: Request, params: list<list<string>>) -> Response {
    return Limit.check(request, "signin", 1, 5) ?? check_password(request)
}
```

Each address gets five tries and one more a second; the sixth in a burst gets a 429 with `retry-after`. Because `Limit.shared(cache)` was called at the top, the bucket is in Redis, and if Redis is down every sign-in is refused rather than allowed, which is the right way round for a password check. `??` runs its right side only when the left is `none`, so `check_password` never runs for a refused request.

`check_password` looks the name up, verifies against the stored hash or against `nobody`, and on success counts the sign-in in Redis, signs a token and seals a session:

```excerpt examples/backend/main.kp
    let rows = db.query("select id, hash from users where name = $1", [form.name])
    let hash = nobody
    if !rows.is_empty() {
        hash = rows[0].hash
    }
    if rows.is_empty() || !Auth.verify(form.password, hash) {
        Metrics.counter("signins_total", { outcome: "refused" })
        if rows.is_empty() {
            Log.warn("sign-in refused for an unknown name", { length: form.name.len() })
        } else {
            record_event(request, "sign-in refused", form.name)
        }
        return Response.error(401, "wrong name or password")
    }
    let id = rows[0].id
    Metrics.counter("signins_total", { outcome: "ok" })
    record_event(request, "signed in", form.name)
    let count = cache.incr("signins:${form.name}")
    let token = Jwt.sign({ sub: form.name, uid: id, exp: Process.now() + 8 * 3600 }, key)
    let reply = Response.from_json({ id: id, name: form.name, signins: count, token: token })
    return Session.write(reply, { id: id, user: form.name }, { max_age: 86400 })
```

One response serves both kinds of client. A browser keeps the `session` cookie and sends it back by itself; an API client reads `token` out of the body and sends it as `authorization: Bearer`. The token carries the user's id as `uid` beside the standard `sub`, so a route that needs the id does not have to ask the database for it. It expires in eight hours and cannot be taken back sooner, which is why the session, which can be cleared, is the better fit for a browser. A refused sign-in for a name that exists is a row in that user's audit trail, so they can see someone tried; one for a name that does not exist is a `warn` line with only the length of the name, since a client that can make up names could otherwise fill the audit table five rows a second per address. The two counters, `signins_total` by `outcome`, are what a dashboard would graph to see a guessing attack.

## GET /me, GET /api/notes, POST /api/notes, GET /api/audit

These are the protected routes, and they are alike: find the user, refuse with 401 when there is none, do one thing. `/me` reads the sign-in count back from Redis; `Redis.get` gives a string or `none`, hence the two `??`:

```excerpt examples/backend/main.kp
fn me(request: Request, params: list<list<string>>) -> Response {
    let user = current_user(request)
    if user == {} {
        return Response.unauthorized()
    }
    let signins = (cache.get("signins:${user.name}") ?? "0").to_number() ?? 0
    return Response.from_json({ id: user.id, name: user.name, signins: signins })
}
```

`/api/notes` lists and adds notes that belong to the user. The list is the rows as the database gives them, so a `timestamptz` arrives as text, and the insert uses `db.one` with `returning` to send the new row back without a second query:

```excerpt examples/backend/main.kp
    let note = db.one("insert into notes (user_id, body) values ($1, $2) returning id, body", [user.id, body])
    Metrics.counter("notes_total", {})
    return Response { status: 201, body: Json.stringify(note), headers: { "content-type": "application/json" } }
```

`/api/audit` is the same shape over SQLite, the user's last ten events, newest first. Nothing in the query changes between the two databases but the name of the value it runs on, which is the point of `Database` being one type.

## POST /signout, GET /health, GET /

`sign_out` records who left, when it knows, and clears the cookie; the token, if the client has one, stays valid until it expires. `health` asks each store for something trivial and answers 200 when all three agree, 503 otherwise:

```excerpt examples/backend/main.kp
fn health(request: Request, params: list<list<string>>) -> Response {
    let postgres = db.one("select 1 as one", []).one == 1
    let redis = cache.command("PING", []) == "PONG"
    let sqlite = audit.one("select 1 as one", []).one == 1
    let ok = postgres && redis && sqlite
    let status = 200
    if !ok {
        status = 503
    }
    return Response { status: status, body: Json.stringify({ ok: ok, postgres: postgres, redis: redis, sqlite: sqlite }), headers: { "content-type": "application/json" } }
}
```

A store that cannot be reached at all makes the query stop with an error, which is a 500 rather than a 503; either is unhealthy to whatever is polling. `/` is one HTML line that names the signed-in user, there so that a browser has something to look at. The name goes through `Html.escape`, since a user may sign up as `<script>` and a name put into a page unescaped is markup; every string from a client that ends up in HTML needs it.

## The router

The routes are a list, and the server is one line:

```excerpt examples/backend/main.kp
let routes = [
    Route { method: "GET", pattern: "/", handler: home },
    Route { method: "POST", pattern: "/signup", handler: sign_up },
    Route { method: "POST", pattern: "/signin", handler: sign_in },
    Route { method: "POST", pattern: "/signout", handler: sign_out },
    Route { method: "GET", pattern: "/me", handler: me },
    Route { method: "GET", pattern: "/api/notes", handler: list_notes },
    Route { method: "POST", pattern: "/api/notes", handler: add_note },
    Route { method: "GET", pattern: "/api/audit", handler: recent_audit },
    Route { method: "GET", pattern: "/health", handler: health },
]

let port = (Process.env("PORT") ?? "8080").to_number() ?? 8080
Log.info("listening", { port: port })
Http.serve(port, Http.router(routes, not_found))
```

Because the handler is an `Http.router`, the server's own metrics are labelled by route pattern, so `http_requests_total{method="POST",route="/signin",status="429"}` counts the refused guesses without the program doing anything.

## Forms, limits and other origins

The example speaks JSON to a client that is not a browser. These are the parts it would need for pages, tried in a small server of their own:

```js
fn sign(request: Request, params: list<list<string>>) -> Response {
    let form = request.form()
    let saved = 0
    for file in form.files {
        saved = saved + 1
        file.save("photo-${saved}.png")
    }
    return Response.redirect("/guests/${form.get("name") ?? "nobody"}")
}

fn guest(request: Request, params: list<list<string>>) -> Response {
    let page = request.query_number("page") ?? 1
    return Response.text("${request.param("name")}, page ${page}")
}

let routes = [
    Route { method: "POST", pattern: "/guests", handler: sign, max_body: 5000000, timeout: 10 },
    Route { method: "GET", pattern: "/guests/:name", handler: guest },
]
let router = Http.router(routes, Http.files("public"))
let api = Http.cors(router, { origins: ["https://app.example.com"] })
Http.serve(8080, Http.secure(api, {}))
```

`request.form()` reads what a `<form>` sends, files included, and a large file waits on disk and not in memory. After a form comes a `redirect`, so that reloading the page does not send it twice. `max_body` and `timeout` hold for one route: a larger body is a 413, a handler that takes longer a 504.

What is wrong with a request is answered for you. `/guests/ada?page=two` is a 400 that says `the parameter 'page' should be a number, got 'two'`, without a line in the handler.

`Http.cors` lets the pages of one other origin read the answers and `Http.secure` adds the headers that a browser needs to protect your visitors. Both take a handler and give a handler. A function of your own can do the same, and that is all there is to it:

```js
fn versioned(handler: fn(Request) -> Response) -> fn(Request) -> Response {
    return fn(request: Request) -> Response {
        let response = handler(request)
        response.headers = merge(response.headers, { "x-version": "7" })
        return response
    }
}

fn hello(request: Request) -> Response {
    return Response.text("hello")
}

Http.serve(8080, versioned(hello))
```

## Calling other services

A backend often asks others. [`Http.client`](../reference/stdlib/http.md#client) keeps what all calls to one service share, and tries again when the service is busy:

```js
fn handle(request: Request) -> Response {
    return Response.text("${request.path} for ${request.headers.authorization}")
}

Http.serve(8080, handle)
```

```js
let shop = Http.client({ base: "http://localhost:8080", headers: { authorization: "Bearer x" }, retries: 3 })
print(shop.get("/orders/1").body)
for reply in shop.get_all(["/orders/2", "/orders/3"]) {
    print(reply.body)
}
```

```output
/orders/1 for Bearer x
/orders/2 for Bearer x
/orders/3 for Bearer x
```

## A session at the terminal

With the example running, a sign-up, a sign-in that keeps the cookie in a jar, and the protected route both ways:

```bash
curl -H 'content-type: application/json' -X POST localhost:8080/signup -d '{"name": "ada", "password": "open sesame"}'
curl -H 'content-type: application/json' -c jar -X POST localhost:8080/signin -d '{"name": "ada", "password": "open sesame"}'
curl -b jar localhost:8080/me
curl -H 'authorization: Bearer eyJ...' localhost:8080/me
```

answer, in order:

```text
{"id":1,"name":"ada"}
{"id":1,"name":"ada","signins":1,"token":"eyJ..."}
{"id":1,"name":"ada","signins":1}
{"id":1,"name":"ada","signins":1}
```

Six wrong passwords in a row from one address end in:

```text
HTTP/1.1 429
retry-after: 1
x-ratelimit-limit: 5
x-ratelimit-remaining: 0

too many requests, try again in 1 seconds
```

and the server's stderr has one line per request, each with the request id the response carried in `x-request-id`:

```text
{"time":"2026-12-07T17:02:27.862Z","level":"info","message":"signed in","request":"f1b9e876a19228c7","user":"ada"}
{"time":"2026-12-07T17:02:27.862Z","level":"info","message":"served a request","request":"f1b9e876a19228c7","method":"POST","path":"/signin","status":200,"ms":12.369}
```

The twelve milliseconds are Argon2id; every other route answers in well under one.

## What it leaves out

It is an example, so it stops where a real service would go on: there is no way to change or reset a password, no refresh token, no `delete` on a note, no pagination, nothing that prunes the audit table, which grows by a row per sign-in and sign-out for as long as the service runs, and the session cookie is `Secure`, which a browser sends over plain HTTP only to `localhost`. Each of those is a few lines with the same pieces.

## Exercises

1. Add `DELETE /api/notes/:id` that removes one of the signed-in user's notes and answers 404 when the id is not theirs.
2. The sign-in limit is per address, so one attacker behind many addresses gets five tries each. Add a second limit per name, keyed on `form.name`, with `Limit.allow`.
3. Make `/health` answer 503, not 500, when Postgres is down. What would it take, and what does Khipu lack for it?

### Solutions

```
fn delete_note(request: Request, params: list<list<string>>) -> Response {
    let user = current_user(request)
    if user == {} {
        return Response.unauthorized()
    }
    let id = params[0][1].to_number() ?? 0
    if db.execute("delete from notes where id = $1 and user_id = $2", [id, user.id]) == 0 {
        return Response.error(404, "no note ${params[0][1]}")
    }
    return Response.text("deleted")
}
```

and `Route { method: "DELETE", pattern: "/api/notes/:id", handler: delete_note }` in the list. The `user_id` in the `where` is what keeps one user's notes from another; without it a 404 would still be right for a missing id, but a `delete` of someone else's note would succeed.

In `check_password`, before the lookup:

```
    let by_name = Limit.allow("signin_name", form.name, 0.1, 10)
    if !by_name.allowed {
        return Response.error(429, "too many tries for ${form.name}, wait ${by_name.retry_after} seconds")
    }
```

Ten tries per name and one more every ten seconds. `Limit.allow` shares the Redis buckets too, since `Limit.shared` applies to every limit of the process.

A query against a database that is down stops the handler with an error, and Khipu has no way to catch one, so the handler cannot turn it into a 503. The server turns it into a 500 and an `error` log line instead. What is missing is a way to call a function and get its error as a value. Until Khipu has one, a health route reports the stores it could reach, and the 500 says the rest.
