# Uuid

A UUID is a 128-bit id that can be made anywhere without asking anyone, and is not made twice. It is a string of 36 characters, such as `f81d4fae-7dec-41d0-a765-00a0c91e6bf6`.

## v4, v7

```text
fn Uuid.v4() -> string
fn Uuid.v7() -> string uses Process
```

`v4` is random. `v7` starts with the time in milliseconds, so ids sort in the order they were made, also within one millisecond of one program. That keeps the index of a database table compact, and tells whoever sees the id when it was made. Both take their random part from the operating system.

```js
let first = Uuid.v7()
let second = Uuid.v7()
print(first.len(), [second, first].sorted()[0] == first, Uuid.v4() == Uuid.v4())
```

```output
36 true false
```

An id is hard to guess, but it is not a secret; use [`Auth.token`](auth.md) for those.

## parse, is_valid

```text
fn Uuid.parse(text: string) -> string?
fn Uuid.is_valid(text: string) -> bool
```

`parse` gives the id in its usual form, lowercase with hyphens, so that two ways to write one id compare equal. It also reads capital letters, `{...}` around it, `urn:uuid:` before it, and an id without hyphens. Anything else gives `none`. `is_valid` says whether `parse` would read it.

```js
print(Uuid.parse("{F81D4FAE-7DEC-41D0-A765-00A0C91E6BF6}"))
print(Uuid.is_valid("f81d4fae7dec41d0a76500a0c91e6bf6"), Uuid.is_valid("f81d4fae"))
```

```output
f81d4fae-7dec-41d0-a765-00a0c91e6bf6
true false
```

## version

```text
fn Uuid.version(text: string) -> number?
```

The version written in the id, or `none` when the text is not a UUID.

```js
print(Uuid.version("f81d4fae-7dec-41d0-a765-00a0c91e6bf6"), Uuid.version("tea"))
```

```output
4 none
```
