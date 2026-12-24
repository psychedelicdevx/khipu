# Hash

A hash is a short fingerprint of data: the same data always gives the same one, and other data gives another. `Hash` takes a string, which is hashed as its UTF-8 bytes, or [bytes](bytes.md), and gives the hash as lowercase hexadecimal text. For the raw bytes, use [`Hex.decode`](encoding.md#decode-1).

Do not store passwords this way. These functions are fast, so guesses are too; [`Auth.hash`](auth.md) is made for passwords.

## sha256, sha512

```text
fn Hash.sha256(data: any) -> string
fn Hash.sha512(data: any) -> string
```

The SHA-256 hash, 64 characters long, and the SHA-512 hash, 128 characters long.

```js
print(Hash.sha256("tea"))
print(Hash.sha256("tea") == Hash.sha256("tea".to_bytes()))
```

```output
a9f74d1ec36ebdeb2da3f6e5868090cd2a2d20b3dcca7b62f60304b1d3d9ef42
true
```

| Case | Error |
|---|---|
| data that is not a string or bytes | `Hash needs a string or bytes, got number` |

## unsafe_sha1

```text
fn Hash.unsafe_sha1(data: any) -> string
```

The SHA-1 hash, 40 characters long. Two different files with the same SHA-1 hash can be made on purpose, so it proves nothing about who made the data or whether it was changed. It is here for the protocols that still ask for it, such as Git and one-time codes.

```js
print(Hash.unsafe_sha1("tea"))
```

```output
75490f32c06a50051804339453d3fe2f0cd5564b
```

## hmac

```text
fn Hash.hmac(algorithm: string, key: any, data: any) -> string
```

A hash that only someone with the key can make, which is how a webhook proves who sent it. The algorithm is `sha256`, `sha512` or `unsafe_sha1`, and the key is a string or bytes. Compare it with [`Auth.equal`](auth.md) and not with `==`, whose time tells how much of a guess was right.

```js
let body = "{\"paid\": true}"
let signature = Hash.hmac("sha256", "the shared secret", body)
print(Auth.equal(signature, Hash.hmac("sha256", "the shared secret", body)))
print(Auth.equal(signature, Hash.hmac("sha256", "a guess", body)))
```

```output
true
false
```

| Case | Error |
|---|---|
| another algorithm | `Hash needs sha256, sha512 or unsafe_sha1 as its algorithm, got md5` |
| a key that is not a string or bytes | `the key of Hash needs a string or bytes, got none` |

## file

```text
fn Hash.file(algorithm: string, path: string) -> string uses File
```

The hash of what a file holds. The file is read in small pieces, so its size does not matter.

```js
File.write("menu.txt", "tea")
print(Hash.file("sha256", "menu.txt") == Hash.sha256("tea"))
```

```output
true
```

| Case | Error |
|---|---|
| no such file | `cannot read menu.txt: it does not exist` |
| another algorithm | as for `hmac` |

## start, start_hmac, add, finish

```text
fn Hash.start(algorithm: string) -> Hash
fn Hash.start_hmac(algorithm: string, key: any) -> Hash
fn Hash.add(self, data: any)
fn Hash.finish(self) -> string
```

A hash of data that arrives in pieces. `start` and `start_hmac` make one, `add` takes the next piece, and `finish` gives the hash of all pieces so far. How the data was cut makes no difference. After `finish` more can be added, and `finish` asked again.

```js
let hash = Hash.start("sha256")
for piece in ["t", "e", "a"] {
    hash.add(piece)
}
print(hash.finish() == Hash.sha256("tea"))
```

```output
true
```

| Case | Error |
|---|---|
| a `Hash` the program built itself | `this Hash should be made by Hash.start` |
