# Paths

`Path` takes the text of a path apart and puts it together. It never looks at the disk: a path need not exist, and a symbolic link is a name like any other. The parts of a path are separated by `/`. Only `Path.absolute` needs to know where the program runs, so it alone is `uses Process`. To read and write what a path names, see [Files](file.md).

## join

```text
fn Path.join(parts: list<string>) -> string
```

The parts as one path, with one `/` where two parts meet. An empty part is left out. A part that starts with `/` starts again from there, as `cd` would, so a name from outside the program can lead out of the folder before it, as `..` can too. Use [`--allow`](../09-errors.md#what-a-program-may-reach) to hold a program to a folder.

```js
print(Path.join(["data", "2026", "july.csv"]))
print(Path.join(["data/", "/etc/hosts"]))
```

```output
data/2026/july.csv
/etc/hosts
```

## names

```text
fn Path.names(path: string) -> list<string>
```

The folders of a path and its last name, in order.

```js
print(Path.names("/data//2026/july.csv"))
```

```output
["data", "2026", "july.csv"]
```

## parent, name

```text
fn Path.parent(path: string) -> string
fn Path.name(path: string) -> string
```

The folder a path is in, and its last name. A path of one name is in `.`, the folder the program runs in. `/` has the name `""` and is its own parent.

```js
print(Path.parent("data/july.csv"), Path.name("data/july.csv"))
print(Path.parent("july.csv"), Path.parent("/etc"))
```

```output
data july.csv
. /
```

Only the text counts, so the parent of `..` is `.` too. Where that matters, use `Path.absolute` first.

## stem, extension

```text
fn Path.stem(path: string) -> string
fn Path.extension(path: string) -> string
```

The last name without its extension, and the extension without its dot. The extension is what follows the last dot. It is `""` when there is none, or when the only dots are at the start, as in `.profile`.

```js
print(Path.stem("data/july.tar.gz"), Path.extension("data/july.tar.gz"))
print(Path.stem(".profile"), Path.extension(".profile") == "")
```

```output
july.tar gz
.profile true
```

## is_absolute

```text
fn Path.is_absolute(path: string) -> bool
```

Whether a path starts at `/`. Any other path is relative to the folder the program runs in, [`Process.cwd()`](process.md#cwd).

```js
print(Path.is_absolute("/etc/hosts"), Path.is_absolute("data/july.csv"))
```

```output
true false
```

## normalize, absolute

```text
fn Path.normalize(path: string) -> string
fn Path.absolute(path: string) -> string uses Process
```

`normalize` gives the shortest path that says the same: without `.`, without a `/` too many, and with each `name/..` taken out. `absolute` does the same after putting the folder the program runs in before a relative path.

```js
print(Path.normalize("data/./2025/../july.csv"), Path.normalize("../a//b/"))
print(Path.absolute("july.csv") == Process.cwd() + "/july.csv")
```

```output
data/july.csv ../a/b
true
```

Where `data/2025` is a symbolic link, `data/2025/..` on disk is the folder around what it leads to, and not `data`.

## relative_to

```text
fn Path.relative_to(path: string, folder: string) -> string
```

The way to `path` for someone standing in `folder`.

```js
print(Path.relative_to("/data/2026/july.csv", "/data"))
print(Path.relative_to("data/july.csv", "logs/old"))
```

```output
2026/july.csv
../../data/july.csv
```

| Case | Error |
|---|---|
| one path is absolute and the other is not | `Path.relative_to requires Path.is_absolute(path) == Path.is_absolute(folder) (path = "/data", folder = "logs")` |
| the folder starts higher up than the path | `cannot tell the way to data from ../logs, which starts above the folder both are in` |

Both are solved by `Path.absolute` on the two paths first.
