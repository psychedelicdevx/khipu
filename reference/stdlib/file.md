# Files

`File` reads and writes files. A path is relative to the folder the program was started in, unless it starts with `/`. Every function here is `uses File`, and one run with [`--allow`](../09-errors.md#what-a-program-may-reach) that does not list the path is refused. Only `make_folder`, `copy_folder` and `temporary_folder` make folders. To take a path apart or put one together, see [Paths](path.md).

A symbolic link counts as what it leads to: reading, writing, copying, `exists`, `info`, `list` and `set_permissions` go to the file or folder behind it. `delete`, `delete_folder`, `delete_folder_and_contents` and `move` take the link itself and leave what it leads to alone. `walk`, `copy_folder` and the `**` of `find` come across links inside a folder: they name them or copy them as links, and do not go in.

The reason at the end of an error is `it does not exist` or `permission denied` for those two cases, and the operating system's own words for any other. When writing fails with `it does not exist`, it is the folder that is missing.

## read, lines

```text
fn File.read(path: string) -> string uses File
fn File.lines(path: string) -> list<string> uses File
```

The whole file as a string, and as a list of its lines without line ends (see [`string.lines`](strings.md#lines)). Both read the file in one go, so it has to fit in memory.

```js
File.write("notes.txt", "tea\ncoffee\n")
print(File.read("notes.txt").len(), File.lines("notes.txt"))
```

```output
11 ["tea", "coffee"]
```

| Case | Error |
|---|---|
| no such file | `cannot read notes.txt: it does not exist` |
| the file is not UTF-8 text | `cannot read logo.png: stream did not contain valid UTF-8`; use `read_bytes` |
| the path is a folder | `cannot read data: Is a directory (os error 21)` |

## write, append

```text
fn File.write(path: string, text: string) uses File
fn File.append(path: string, text: string) uses File
```

`write` makes the file hold exactly the text, replacing what was there. `append` adds the text to the end. Both create the file if it does not exist, and neither adds a line end.

```js
File.write("log.txt", "one\n")
File.append("log.txt", "two\n")
print(File.lines("log.txt"))
```

```output
["one", "two"]
```

| Case | Error |
|---|---|
| the folder does not exist | `cannot write no/such/a.txt: it does not exist`, or `cannot append to ...` |
| the file may not be written | `cannot write /etc/hosts: permission denied` |

## read_bytes

```text
fn File.read_bytes(path: string) -> bytes uses File
```

The whole file as [bytes](bytes.md), whatever it holds.

```js
File.write("word.txt", "né")
print(File.read_bytes("word.txt").len())
```

```output
3
```

It fails as `read` does, except that any content is accepted.

## write_bytes

```text
fn File.write_bytes(path: string, data: bytes) uses File
```

Makes the file hold exactly these bytes.

```js
File.write_bytes("dot.bin", bytes([0, 255]))
print(File.read_bytes("dot.bin")[1])
```

```output
255
```

It fails as `write` does.

## exists

```text
fn File.exists(path: string) -> bool uses File
```

Whether there is a file or a folder at the path. It is also `false` when the program is not permitted to look.

```js
File.write("here.txt", "")
print(File.exists("here.txt"), File.exists("gone.txt"), File.exists("."))
```

```output
true false true
```

## delete

```text
fn File.delete(path: string) uses File
```

Deletes a file for good. A symbolic link is deleted and what it leads to stays. For a folder there is [`delete_folder`](#make_folder-delete_folder-delete_folder_and_contents).

```js
File.write("old.txt", "")
File.delete("old.txt")
print(File.exists("old.txt"))
```

```output
false
```

| Case | Error |
|---|---|
| no such file | `cannot delete old.txt: it does not exist` |
| a folder | `cannot delete data: ` and the system's reason, which is `permission denied` on macOS |

## list

```text
fn File.list(folder: string) -> list<string> uses File
```

The names of the files and folders in a folder, sorted, hidden ones included. They are names and not paths, so put the folder in front to open one. It does not look inside the folders it finds.

```js
File.write("a.csv", "")
File.write("b.csv", "")
print(File.list(".").filter(fn(name: string) -> bool { return name.ends_with(".csv") }))
```

```output
["a.csv", "b.csv"]
```

| Case | Error |
|---|---|
| no such folder | `cannot list data: it does not exist` |
| the path is a file | `cannot list a.csv: Not a directory (os error 20)` |

## walk, find

```text
fn File.walk(folder: string) -> list<string> uses File
fn File.find(pattern: string) -> list<string> uses File
```

`walk` gives the path of everything in a folder and in the folders inside it, each folder before what is in it. `find` gives the paths that fit a pattern, sorted. In a pattern `*` stands for any part of a name, `?` for one letter, and `**` between two `/` for any number of folders, none included. Everything else stands for itself, and hidden files count like others.

```js
File.make_folder("site/posts/2026")
File.write("site/index.md", "# Home")
File.write("site/posts/2026/july.md", "# July")
print(File.walk("site"))
print(File.find("site/**/*.md"))
print(File.find("site/*.html"))
```

```output
["site/index.md", "site/posts", "site/posts/2026", "site/posts/2026/july.md"]
["site/index.md", "site/posts/2026/july.md"]
[]
```

| Case | Error |
|---|---|
| no folder to walk | `cannot list data: it does not exist`; `find` gives `[]` |
| a folder inside may not be read | `cannot list data/private: permission denied` |

## info

```text
fn File.info(path: string) -> FileInfo uses File
```

```text
struct FileInfo {
    size: number,
    kind: string,
    changed: number,
    permissions: string,
    link: string?,
}
```

What is known about a file or folder: its size in bytes, its kind, when its contents last changed as seconds since 1970 with a fraction, and its permissions as `chmod` takes them. The kind is `"file"`, `"folder"`, `"link"` or `"other"`, which is a pipe, a socket or a device. For a symbolic link `link` is where it leads, and the other fields are about what is there; the kind is `"link"` only for one that leads nowhere.

```js
File.write("tea.txt", "green")
let info = File.info("tea.txt")
print(info.size, info.kind, info.link)
print(Process.now() - info.changed < 60)
```

```output
5 file none
true
```

It fails with `cannot look at tea.txt: it does not exist`.

## set_permissions

```text
fn File.set_permissions(path: string, permissions: string) uses File
```

Sets who may read, write and run a file, as three digits: for the owner, the group and everyone else. Each digit is the sum of 4 to read, 2 to write and 1 to run.

```js
File.write("deploy.sh", "echo done")
File.set_permissions("deploy.sh", "750")
print(File.info("deploy.sh").permissions)
```

```output
750
```

Anything else fails with `'permissions' should be three or four digits from 0 to 7, such as "644", got "rwx"`.

## make_folder, delete_folder, delete_folder_and_contents

```text
fn File.make_folder(path: string) uses File
fn File.delete_folder(path: string) uses File
fn File.delete_folder_and_contents(path: string) uses File
```

`make_folder` makes a folder and the folders around it that are missing. A folder that is already there is fine. `delete_folder` deletes an empty folder, and `delete_folder_and_contents` one with everything in it, for good.

```js
File.make_folder("out/pages")
File.write("out/pages/index.html", "")
File.delete_folder_and_contents("out")
print(File.exists("out"))
```

```output
false
```

| Case | Error |
|---|---|
| a file is in the way | `cannot make the folder out: there is a file of that name` |
| the folder is not empty | `cannot delete the folder out: it is not empty, File.delete_folder_and_contents deletes what is in it too` |
| a file, or a link to a folder | `cannot delete the folder out: it is not a folder, use File.delete` |

## copy, copy_folder, move

```text
fn File.copy(path: string, to: string) uses File
fn File.copy_folder(path: string, to: string) uses File
fn File.move(path: string, to: string) uses File
```

`copy` copies one file and its permissions, and `copy_folder` a folder with everything in it. `move` gives a file or folder another path, on another disk too. The second path is always the new path itself and not the folder to put it in, and a file that is already there is replaced. `copy_folder` adds to a folder that is already there.

```js
File.make_folder("notes")
File.write("notes/tea.txt", "green")
File.copy("notes/tea.txt", "notes/copy.txt")
File.copy_folder("notes", "backup")
File.move("backup/copy.txt", "backup/coffee.txt")
print(File.list("notes"), File.list("backup"))
```

```output
["copy.txt", "tea.txt"] ["coffee.txt", "tea.txt"]
```

| Case | Error |
|---|---|
| nothing at the first path | `cannot copy a.txt: it does not exist`, or `cannot move ...` |
| no folder for the second path | `cannot copy a.txt to no/b.txt: the folder to copy to does not exist` |
| `copy` with a folder | `cannot copy notes to backup: it is a folder, use File.copy_folder` |
| both paths lead to one file | `cannot copy a.txt to ./a.txt: they are the same file` |
| a folder into itself | `cannot copy notes to notes/old: that is inside it` |

## replace, replace_bytes

```text
fn File.replace(path: string, text: string) uses File
fn File.replace_bytes(path: string, data: bytes) uses File
```

Makes the file hold exactly this, in one step: someone who reads it gets all of the old contents or all of the new, and after a crash or a power cut it holds one of the two. `write` empties the file first and then fills it. `replace` writes a new file beside the old one and puts it in its place once it is on disk, so it takes longer. The permissions stay as they were.

```js
File.replace("settings.json", Json.stringify({ theme: "dark" }))
print(File.read("settings.json"))
```

```output
{"theme":"dark"}
```

It fails as `write` does, and then the old contents are still there.

## temporary, temporary_folder

```text
fn File.temporary() -> string uses File
fn File.temporary_folder() -> string uses File
```

The path of a new empty file or folder that only this user may open. It is deleted when the program ends, by itself, by an error, by `Process.exit` or by Ctrl-C.

```js
let folder = File.temporary_folder()
File.write(Path.join([folder, "page.html"]), "<p>hi</p>")
print(File.list(folder))
```

```output
["page.html"]
```

They are made in the system's folder for such files, which `TMPDIR` can name. A program killed with `kill -9` leaves them there. To keep the result, `move` it to its place.

## read_piece

```text
fn File.read_piece(path: string, start: number, length: number) -> bytes uses File
```

At most `length` bytes from the byte `start` on, counted from 0. There are fewer when the file ends before, and none past its end, so a file of any size can be read in pieces.

```js
File.write("log.txt", "one two three")
print(File.read_piece("log.txt", 4, 3).to_string())
print(File.read_piece("log.txt", 100, 3).len())
```

```output
two
0
```

A negative number fails with `'start' should be 0 or more, got -1`.

## follow

```text
fn File.follow(path: string, start: number) -> channel uses File
```

A [channel](channels.md) of the lines of a file from the byte `start` on, and of those that are added later. With 0 it begins with the first line, and with `File.info(path).size` with the next one to be written. Each line comes when its line end has been written.

```js
File.write("server.log", "started\n")
let lines = File.follow("server.log", 0)
spawn(fn() { File.append("server.log", "ready\n") })
print(receive(lines), receive(lines))
close(lines)
```

```output
started ready
```

When the file is cut short or replaced by a new one, as logs are, reading goes on at its start. The channel does not end by itself: `close` it. The file is looked at ten times a second. A line longer than 1 MB comes in pieces, letters that are not valid UTF-8 are replaced, and reading waits while 4 MB are not received yet.

## watch

```text
fn File.watch(path: string) -> channel uses File
```

A [channel](channels.md) of what changes in a folder and in the folders inside it, or in one file. Each change is a record: `path` is the path of the file or folder, beginning as the one given does, and `kind` is `"created"`, `"changed"` or `"deleted"`.

```js
File.make_folder("pages")
let changes = File.watch("pages")
File.write("pages/index.md", "# Home")
let change = receive(changes)
print(change.kind, change.path)
close(changes)
```

```output
created pages/index.md
```

A file that moves is deleted in one place and created in the other. A folder is not `changed` by what happens inside it. Several changes to one file within a few hundredths of a second come as one, and a file that is written slowly can be `changed` several times. The channel goes on until it is closed, also when the folder itself is deleted and made again.

The system tells the program about a change at once, on Linux through inotify and on macOS through kqueue. macOS needs an open file for everything that is watched, so with more than 100 files and folders the rest is looked at four times a second, less often when looking takes long. The same is done where the system gives no notice, as for some network folders.

| Case | Error |
|---|---|
| nothing at the path | `cannot watch pages: it does not exist` |
