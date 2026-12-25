# Url

A URL in its parts. All parts are kept as they are written in the URL, with escapes such as `%20` still in them, because a decoded path could no longer tell the `/` between two names from one inside a name. Decode a part with `Url.decode` once it is on its own.

| Field | In `https://ada:pw@khipu.dev:4000/docs?page=2#top` |
|---|---|
| `scheme: string` | `https`, in lowercase |
| `user: string?` | `ada` |
| `password: string?` | `pw` |
| `host: string` | `khipu.dev`, in lowercase; empty when there is none, as in `mailto:` |
| `port: number?` | `4000`; `none` when the URL does not say it |
| `path: string` | `/docs` |
| `query: string?` | `page=2` |
| `fragment: string?` | `top` |

## parse

```text
fn Url.parse(text: string) -> Url?
```

The parts of a whole URL, or `none` when the text is not one: it has no scheme, a port that is not a number up to 65535, a space, a control character or a `\`. Browsers read some of those as something else, which has let a check of the host be tricked.

```js
let url = Url.parse("https://khipu.dev:4000/docs?page=2")
print(url?.host, url?.port, url?.path, url?.fragment)
print(Url.parse("/docs"), Url.parse("http://khipu.dev:http/"))
```

```output
khipu.dev 4000 /docs none
none none
```

## to_string

```text
fn Url.to_string(self) -> string
```

The URL as text. Parts that are left out are `none`.

```js
let url = Url { scheme: "https", host: "khipu.dev", path: "/search", query: Url.build_query([["q", "tea & cake"]]) }
print(url.to_string())
```

```output
https://khipu.dev/search?q=tea%20%26%20cake
```

A part that would end early or run into the next one is an error, so text from outside cannot change where a URL leads:

```js
let name = "a?admin=1"
print(Url { scheme: "https", host: "khipu.dev", path: "/users/${name}" }.to_string())
```

```error
error[K402]: 'path' should have '?' encoded with Url.encode, got '/users/a?admin=1'
 --> main.kp:2
  |
2 | print(Url { scheme: "https", host: "khipu.dev", path: "/users/${name}" }.to_string())
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

| Case | Error |
|---|---|
| a character that belongs to the next part, a space or a `\` | `'path' should have '?' encoded with Url.encode, got '/a?b'` |
| a scheme that is not one | `'scheme' should be a name such as https, got 'a b'` |
| a host that is not one | `'host' should be a host name or an address, got 'a.com/x'` |
| a path without its `/` | `'path' should start with / after a host, got 'docs'` |
| a port out of range | `'port' should be a whole number from 0 to 65535, got 70000` |
| a user or a port without a host | `'host' should not be empty beside a user or a port` |
| a password without a user | `'password' should not be given without a user` |

## encode, decode

```text
fn Url.encode(text: string) -> string
fn Url.decode(text: string) -> string?
```

`encode` makes text safe as one piece of a path or a query: everything but letters, digits, `-`, `.`, `_` and `~` becomes `%` and two digits for each byte. `decode` goes back, and gives `none` when a `%` is not followed by two digits or the result is not UTF-8. A `+` stays a `+`.

```js
let name = "tea/cake 50%"
print("https://khipu.dev/items/${Url.encode(name)}")
print(Url.decode(Url.encode(name)), Url.decode("50%"))
```

```output
https://khipu.dev/items/tea%2Fcake%2050%25
tea/cake 50% none
```

## parse_query, build_query

```text
fn Url.parse_query(query: string) -> list<list<string>>
fn Url.build_query(pairs: list<list<string>>) -> string
```

A query string as pairs of a name and a value, decoded, in the order they are written and with every repeat, where `query_params` of a [request](http.md) has each name once. A name without `=` has the value `""`, a `+` is a space, and an escape that is not one stays as it is, as browsers do. `build_query` encodes and joins such pairs.

```js
let pairs = Url.parse_query("tag=tea&page=2&tag=hot+drinks")
for pair in pairs {
    print(pair[0], "is", pair[1])
}
print(Url.build_query([["tag", "tea"], ["tag", "a=b"]]))
```

```output
tag is tea
page is 2
tag is hot drinks
tag=tea&tag=a%3Db
```

## join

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
