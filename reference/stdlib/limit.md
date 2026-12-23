# Rate limits

`Limit` keeps a bucket of tokens for each client. A bucket holds up to `burst` tokens and fills at `rate` tokens a second; a request takes one, and is refused when there is none. The buckets are in the memory of the server, and gone when it restarts, unless `Limit.shared` puts them in Redis.

## check

```text
fn Limit.check(request: Request, name: string, rate: number, burst: number) -> Response?
```

Takes a token for the request's address. It gives `none` when the request may go on, and otherwise a finished 429 response to return, with `retry-after` and the `x-ratelimit` headers. The name keeps the limits of different routes apart.

```js
fn login(request: Request) -> Response {
    return Limit.check(request, "login", 0.1, 2) ?? Response.text("checking the password")
}

let request = Request { method: "POST", path: "/login", query: "", query_params: {}, headers: {}, body: "", bytes: bytes([]), ip: "203.0.113.9" }
print(login(request).status, login(request).status)
print(login(request).status, login(request).body)
```

```output
200 200
429 too many requests, try again in 10 seconds
```

An IPv6 address counts as its `/64`, and requests without an `ip` share one bucket. Behind a proxy every client has the proxy's address, unless [`trusted_proxies`](http.md#serve-serve_with) names it. The errors are those of `Limit.allow`.

## allow

```text
fn Limit.allow(name: string, key: string, rate: number, burst: number) -> record
```

The same for a key of the program's choosing, such as a user name. It gives a record: `allowed`, `remaining` for the whole tokens left, `retry_after` for the whole seconds to wait, 0 when allowed, and `limit`, which is `burst`.

```js
for _ in range(2) {
    print(Limit.allow("reset", "ada@example.com", 0.5, 1))
}
```

```output
{allowed: true, remaining: 0, retry_after: 0, limit: 1}
{allowed: false, remaining: 0, retry_after: 2, limit: 1}
```

| Case | Error |
|---|---|
| a name that is empty or has a `:` | `'name' should be a word without ':', such as "login", got 'a:b'` |
| a rate of 0 or less | `'rate' should be tokens per second, more than 0, got 0` |
| a burst below 1 | `'burst' should be at least 1, got 0` |
| a bucket that would take over 10000000000 seconds to fill | `'rate' should refill 'burst' within 10000000000 seconds, got ...` |

Being refused is not an error: the program has to look at `allowed`.

## headers

```text
fn Limit.headers(result: record) -> record
```

The `x-ratelimit-limit` and `x-ratelimit-remaining` headers for a result of `Limit.allow`, to put on a response.

```js
let result = Limit.allow("search", "ada", 1, 10)
print(Response { status: 200, body: "found", headers: Limit.headers(result) }.headers)
```

```output
{x-ratelimit-limit: "10", x-ratelimit-remaining: "9"}
```

| Case | Error |
|---|---|
| a record that is not such a result | `record has no field 'limit'` |

## shared, shared_with

```text
fn Limit.shared(redis: Redis)
fn Limit.shared_with(redis: Redis, options: record)
```

Keep the buckets in Redis from now on, so that several servers share one limit. Call one of them once, before serving. While Redis cannot be reached, every request is refused with a `retry_after` of 1 and the log says so; with `{ fail_open: true }` every request is allowed instead.

```js
let url = Process.env("REDIS_URL")
if url != none {
    Limit.shared_with(Redis.connect(url ?? ""), { fail_open: true })
}
```

| Case | Error |
|---|---|
| `fail_open` that is not a bool | `'fail_open' should be true or false, got 1` |

Another option is ignored.
