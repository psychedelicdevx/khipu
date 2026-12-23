# Auth and Jwt

`Auth` stores passwords, makes secrets and reads bearer tokens. `Jwt` signs and checks JSON Web Tokens.

## Auth.hash, Auth.verify

```text
fn Auth.hash(password: string) -> string
fn Auth.verify(password: string, hash: string) -> bool
```

`hash` turns a password into a string to store in its place, and `verify` says whether a password is the one it was made from. Every hash has its own salt, so the same password gives another string each time, and the two cannot be compared with `==`. Each call takes about 10 milliseconds on purpose, to make guessing slow.

```js
let stored = Auth.hash("open sesame")
print(stored.slice(0, 31))
print(Auth.verify("open sesame", stored), Auth.verify("open says me", stored))
```

```output
$argon2id$v=19$m=19456,t=2,p=1$
true false
```

A wrong password is `false`. Only a hash that is not one is an error:

| Case | Error |
|---|---|
| a string that `hash` did not make | `'hash' should be a password hash made by Auth.hash, a string like $argon2id$v=19$m=19456,t=2,p=1$salt$hash` |
| a hash that costs more to check than is reasonable | `'hash' asks for m=1048576,t=2,p=1, over the most Auth.verify will spend, m=65536,t=16,p=8` |

## Auth.token

```text
fn Auth.token(bytes: number) -> string
```

A random secret of that many bytes, written in letters, digits, `-` and `_`, so that it fits in a URL. 32 is plenty for a password reset link or a key.

```js
print(Auth.token(32).len(), Auth.token(32) == Auth.token(32))
```

```output
43 false
```

| Case | Error |
|---|---|
| under 16, over 64, or not whole | `'bytes' should be a whole number from 16 to 64, got 8` |

## Auth.equal

```text
fn Auth.equal(a: string, b: string) -> bool
```

Whether two strings are the same, in a time that does not tell where they differ. Use it, and not `==`, to compare a secret a client sent with the right one.

```js
print(Auth.equal("s3cret", "s3cret"), Auth.equal("s3cret", "s3cres"), Auth.equal("s3cret", "s3"))
```

```output
true false false
```

## Auth.bearer

```text
fn Auth.bearer(request: Request, key: record) -> record
```

The claims of the token in the request's `authorization: Bearer ...` header, or `{}` when there is none or it does not verify. The reason is written as a `debug` line by [`Log`](log.md). The key is the one `Jwt.verify` takes.

```js
let key = { hs256: Auth.token(32) }

fn asking(headers: record) -> Request {
    return Request { method: "GET", path: "/", query: "", query_params: {}, headers: headers, body: "", bytes: bytes([]) }
}

let token = Jwt.sign({ sub: "ada", exp: Process.now() + 3600 }, key)
print(Auth.bearer(asking({ authorization: "Bearer ${token}" }), key).sub)
print(Auth.bearer(asking({}), key), Auth.bearer(asking({ authorization: "Bearer nonsense" }), key))
```

```output
ada
{} {}
```

A key that is not valid is the program's mistake and stops it, with the errors listed under `Jwt.sign`.

## Jwt.sign

```text
fn Jwt.sign(claims: record, key: record) -> string
```

A token that holds the claims, signed with the key. The claims can be read by anyone who has the token; the signature only shows that they were not changed. `exp`, the Unix time it runs out, is required.

The key is a record with one of these, and may have a `kid`, a name for the key that goes into the token:

| Key | Signs with |
|---|---|
| `{ hs256: secret }` | HMAC-SHA256 and a secret of at least 32 bytes; whoever can verify can also sign |
| `{ es256: private }` | ECDSA on P-256 and a private key; the public key verifies |

```js
let key = { hs256: Auth.token(32) }
let token = Jwt.sign({ sub: "ada", exp: Process.now() + 3600 }, key)
print(token.split(".").len(), Jwt.verify(token, key).sub)
```

```output
3 ada
```

| Case | Error |
|---|---|
| no `exp`, or one that is not a number | `a token needs an expiry, give the claims an 'exp' as a Unix time in seconds` |
| a claim that JSON cannot hold | `claim 'f' cannot be put in a token: a function cannot be written as JSON` |
| a secret that is too short | `an hs256 secret should be at least 32 bytes, got 5, make one with Auth.token(32)` |
| no key in the record, or two | `'key' should name one algorithm, hs256 or es256, as in { hs256: secret }` |
| another algorithm | `'key' has a field 'rs256', and a key is { hs256: secret } or { es256: key } with an optional kid` |
| a private key that cannot be read | `an es256 key for signing should be a P-256 private key in PKCS#8, as PEM or base64, make a pair with Jwt.keypair()` |

## Jwt.verify

```text
fn Jwt.verify(token: string, key: record) -> record
```

The claims of a token, once its signature and times are checked. The times may be off by 60 seconds, for clocks that disagree.

```js
let key = { hs256: Auth.token(32) }
let expired = Jwt.sign({ sub: "ada", exp: Process.now() - 3600 }, key)
print(Jwt.verify(expired, key))
```

```error
error[K908]: the token has expired
 --> main.kp:3
  |
3 | print(Jwt.verify(expired, key))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

| Case | Error |
|---|---|
| not a token | `the token is not a JSON Web Token, which is three base64url parts joined by dots` |
| signed with another key, or changed | `the token's signature does not match the key` |
| signed in another way than the key's | `the token is not signed with HS256, the algorithm the key names` |
| `exp` has passed | `the token has expired` |
| no `exp` in it | `the token has no 'exp', and a token that never expires is refused` |
| `nbf` has not come | `the token is not valid yet, its 'nbf' is in the future` |
| the key has a `kid` and the token's is another | `the token's kid is not the key's, 'k2'` |

A bad token stops the program, or makes a request a 500. For a token that comes from a client, `Auth.bearer` gives `{}` instead.

## Jwt.keypair

```text
fn Jwt.keypair() -> record
```

A new pair of keys for `es256`, as `{ private, public }`, both in base64. Make it once and keep it in the configuration. The service that signs has the private one, and the services that verify need only the public one.

```js
let pair = Jwt.keypair()
let token = Jwt.sign({ sub: "ada", exp: Process.now() + 60 }, { es256: pair.private })
print(keys(pair), Jwt.verify(token, { es256: pair.public }).sub)
```

```output
["private", "public"] ada
```
