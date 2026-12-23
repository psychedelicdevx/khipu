# Bytes

`bytes` is binary data: a sequence of whole numbers from 0 to 255 that never changes. It comes from `bytes(values)`, from [`string.to_bytes`](strings.md#to_bytes), from [`File.read_bytes`](file.md#read_bytes) and from the bodies of HTTP requests and replies. `data[i]` reads one byte as a number, and an index past the end is the error a list gives. Two are equal when they hold the same bytes, and `print` shows only the size, as `<3 bytes>`.

## bytes

```text
fn bytes(values: list<number>) -> bytes
```

Makes bytes from a list of numbers.

```js
let data = bytes([75, 104, 105])
print(data, data[0], data.to_string())
```

```output
<3 bytes> 75 Khi
```

| Case | Error |
|---|---|
| a number below 0, above 255 or not whole | `bytes needs whole numbers from 0 to 255, got 256 at index 0` |
| an item that is not a number | `bytes needs whole numbers from 0 to 255, got "a" at index 0` |

## len

```text
fn bytes.len(self: bytes) -> number
```

The number of bytes, which for text can be more than its characters.

```js
print("é".len(), "é".to_bytes().len())
```

```output
1 2
```

## slice

```text
fn bytes.slice(self: bytes, start: number, end: number) -> bytes
```

The bytes from `start` up to but not including `end`, with the same rules as [`string.slice`](strings.md#slice): a negative position counts from the end, and one out of range stops at the end.

```js
let data = bytes([1, 2, 3, 4])
print(data.slice(1, 3) == bytes([2, 3]), data.slice(-1, 99)[0])
```

```output
true 4
```

| Case | Error |
|---|---|
| a position that is not whole | `slice needs a whole number, got 0.5` |

## to_string

```text
fn bytes.to_string(self: bytes) -> string?
```

The text the bytes hold as UTF-8, or `none` when they are not valid UTF-8, as when a slice cuts a character in two.

```js
let data = "é".to_bytes()
print(data.to_string(), data.slice(0, 1).to_string())
```

```output
é none
```
