# Base64 and Hex

Two ways to write any bytes as plain text. Both take a string, which is encoded as its UTF-8 bytes, or [bytes](bytes.md), and decode to bytes; `to_string` turns those into text when they are text. Text that is not in the format decodes to `none`.

Encoding is not encryption: anyone can decode it.

## Base64

Four characters for every three bytes, out of `A` to `Z`, `a` to `z`, `0` to `9`, `+` and `/`. The URL alphabet has `-` and `_` instead of the last two, which mean nothing special in a URL or a file name. `=` at the end, the padding, fills the last group up to four.

### encode, encode_url

```text
fn Base64.encode(data: any) -> string
fn Base64.encode_url(data: any) -> string
```

`encode` uses the standard alphabet with padding, and `encode_url` the URL alphabet without.

```js
let data = bytes([251, 255, 254, 1])
print(Base64.encode(data), Base64.encode_url(data), Base64.encode("tea"))
```

```output
+//+AQ== -__-AQ dGVh
```

### encode_with

```text
fn Base64.encode_with(data: any, options: record) -> string
```

The other two combinations. `url` is `false` unless given, and `padding` is `true`.

```js
let data = bytes([251, 255, 254, 1])
print(Base64.encode_with(data, { padding: false }), Base64.encode_with(data, { url: true }))
```

```output
+//+AQ -__-AQ==
```

| Case | Error |
|---|---|
| an option that is not `true` or `false` | `'url' should be true or false, got 1` |
| another option | `'options' should have only url and padding, got pad` |

### decode, decode_url

```text
fn Base64.decode(text: string) -> bytes?
fn Base64.decode_url(text: string) -> bytes?
```

The bytes, or `none` when the text is not Base64 in that alphabet. Padding may be there or not, but not half of it. Spaces and line ends are not skipped; take them out first with `replace`.

```js
let data = Base64.decode("dGVh") ?? bytes([])
print(data.to_string(), Base64.decode("dGVh!"), Base64.decode_url("-__-AQ") == bytes([251, 255, 254, 1]))
```

```output
tea none true
```

## Hex

Two characters for every byte.

### encode

```text
fn Hex.encode(data: any) -> string
```

```js
print(Hex.encode("tea"), Hex.encode(bytes([0, 255])))
```

```output
746561 00ff
```

### decode

```text
fn Hex.decode(text: string) -> bytes?
```

The bytes, or `none` when a character is not a hexadecimal digit or one is left over. Capital letters are accepted.

```js
print(Hex.decode("00FF") == bytes([0, 255]), Hex.decode("0f0"))
```

```output
true none
```
