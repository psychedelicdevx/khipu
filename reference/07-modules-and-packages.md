# 7. Modules and packages

Every `.kp` file is a module. `import` runs another file once and gives the importer its top-level names. A package is a folder of Khipu code fetched from git or linked from disk and recorded in `khipu.json` and `khipu.lock`. This chapter rests on the `import` statement in `src/parser.rs` and `src/checker.rs`, `Code::Import` and `load_module` in `src/vm.rs`, `exports` in `src/interpreter/mod.rs`, and `src/package.rs`.

## `import`

```ebnf
import = "import" name "from" string
       | "import" "{" name { "," name } "}" "from" string ;
```

`import name from "path"` binds `name` to a record holding the module's exports. `import { a, b } from "path"` binds each listed name to the export of that name. The names in braces may be split across lines. The path must be a string literal; anything else is `expected a file path like "math.kp", got <token>`.

A path that ends in `.kp` is a file, found relative to the folder of the file that imports it, so `"sub/inner.kp"` and `"../shared.kp"` work. Any other path is a package name (see [Packages](#packages)). An `import` is a statement like any other: it runs when it is reached, may appear inside a function or a block, and binds its names in the current scope.

```js geometry.kp
let pi = 3.14

fn area(r: number) -> number {
    return pi * r * r
}

struct Point {
    x: number
}

if true {
    let inside_a_block = 1
}
```

```js
import geometry from "geometry.kp"
import { area, pi } from "geometry.kp"
print(geometry.area(1), area(2), pi)
print(geometry)
```

```output
3.14 12.56 3.14
{Point: <struct Point>, area: <fn area>, pi: 3.14}
```

(A block whose first line names a file, like `geometry.kp` above, is written to that file next to the program before the examples run.)

## What a module exports

A module's exports are every name bound at its top level, outside every block, by `let`, `fn`, `struct`, `enum` and `import`, with the value each has when the module finishes running. The record holds them in alphabetical order. Names bound inside a block are not exported. A name whose value is a built-in function is not exported either, so neither the built-ins nor a top-level `let p = print` appear in the record. A function or a type of the module's own that has the name of a built-in one is exported like any other.

The record is made once, when the module finishes. Its fields hold copies of the module's variables at that moment, not the variables themselves: when an exported function later changes a variable of its module, the function sees the change and the record does not.

```js counter.kp
let count = 0

fn bump() -> number {
    count = count + 1
    return count
}
```

```js
import counter from "counter.kp"
import { bump } from "counter.kp"
counter.bump()
print(bump(), counter.count)
```

```output
2 0
```

## Running a module

The first `import` of a file runs it from the top, in its own global scope, with its own type checker, and prints whatever it prints. Every later `import` of the same file anywhere in the program, found by its full path on disk, gets the same record without running it again. A module sees only its own names and the built-ins, not the importer's.

The checker of the importing file knows the [types](#types-from-another-file) it imports in braces and nothing else of another module: a module imported whole is a `record`, so its fields are `any`, and any other name imported in braces is `any`. A wrong use of an imported function is therefore found only when it runs.

| Case | Error |
|---|---|
| a `.kp` file that does not exist | `cannot find missing.kp`, on the importing line |
| a file that exists but cannot be read | `cannot read <path>: <reason>` |
| a name in braces the module does not export | `geometry.kp has no 'nope'`, after the module has run |
| a file that is being imported further up the chain of imports | `a.kp is part of an import loop`, reported in the file whose `import` closes the loop |
| an error while the module runs, at check time or run time | the module's own error, reported with the module's path and line |

```js
import { nope } from "geometry.kp"
```

```error
error[K703]: geometry.kp has no 'nope'
 --> main.kp:1
  |
1 | import { nope } from "geometry.kp"
  |          ^^^^
```

```js
import missing from "missing.kp"
```

```error
error[K701]: cannot find missing.kp
 --> main.kp:1
  |
1 | import missing from "missing.kp"
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

These errors are found when the `import` runs. When the file uses the name as a type, the first five are found before the program starts.

An error raised inside an imported function while the importer is running names the importing file, with the line number inside the module. When that line does not exist in the importing file, only the `-->` line is printed:

```js
import geometry from "geometry.kp"
print(geometry.area("x"))
```

```error
error[K305]: cannot use '*' on number and string
  --> main.kp:4
  = in area(r = "x"), called on line 2
```

## Types from another file

A struct or an enum imported in braces means what it means in its own file: it can be an annotation, the type of a field, a literal, and the name in a `match` pattern, and the checker knows its fields, methods and variants.

```js shapes.kp
struct Square {
    side: number

    fn area(self) -> number {
        return self.side * self.side
    }
}

enum Size {
    Small
    Large(number)
}
```

```js
import { Square, Size } from "shapes.kp"

fn size(s: Square) -> Size {
    if s.area() < 10 {
        return Size.Small
    }
    return Size.Large(s.area())
}

let squares: list<Square> = [Square { side: 2 }, Square { side: 5 }]
for s in squares {
    print(match size(s) {
        Size.Small => "small",
        Size.Large(area) => "large, ${area}",
    })
}
```

```output
small
large, 25
```

```js
import { Square } from "shapes.kp"

fn wide(s: Square) -> number {
    return s.width
}
```

```error
error[K205]: Square has no field 'width'
 --> main.kp:4
  |
4 |     return s.width
  |              ^^^^^
```

For this the checker reads the imported file, and the files that one imports from in braces, before the program starts. It reads their top-level `struct`, `enum` and `import` statements and runs nothing. A method without a written return type gives `any` in the importing file. A name that is not a type there, such as a function, is `unknown type '<name>'` in an annotation.

A type belongs to the file that declares it. It is one type however many files it is imported through, and two files that each declare a `Square` have two. Where they are mixed, the error says which is which: `'Holder.inner' should be Square, got Square (one is from a.kp, the other from b.kp)`. A name the same block gives twice, such as `Square` imported from both files, is `any` after each `import`, and cannot be an annotation: `unknown type 'Square', since this file gives the name twice`. Import one of them through a file of its own that uses it.

An annotation is one name, so a type cannot be written through a module imported whole. Import it in braces, next to the module or instead of it:

```js
import shapes from "shapes.kp"

fn area(s: shapes.Square) -> number {
    return s.area()
}
```

```error
error[K203]: 'shapes.Square' cannot be a type, import the name itself: import { Square } from "..."
 --> main.kp:3
  |
3 | fn area(s: shapes.Square) -> number {
  |            ^^^^^^^^^^^^^
```

## Packages

A package name is 1 to 64 characters, each a lowercase ASCII letter, a digit, `-` or `_`. Any other import path without `.kp` is the error `'<path>' is not a package name; to import a file, give its path with .kp at the end`.

To find a package, Khipu looks for the project: the nearest folder, starting at the importing file's folder and going up, that holds a `khipu.json` and is not itself a package inside a store. It then looks for `.khipu/packages/<name>` in the importing file's folder and each parent up to and including the project folder, and takes the first one found. A package that is not there is `package '<name>' is not installed; add it with: khipu add <name> <git url>`. So imports of packages only look inside the project, and a package can import its own dependencies from its own store.

The file a package import runs is the package's `main` from its own `khipu.json`, or `main.kp` when it has none. It must exist (`<package> has no <main>`, where `<package>` is the package's full path in the store, such as `/home/me/app/.khipu/packages/colors has no main.kp`) and must be inside the package's folder (`<package>: main file <main> is outside the package`).

```js
import colors from "colors"
print(colors.red("hello"))
```

```output
<red>hello</red>
```

(Every example in this reference runs in a project whose `khipu.json` has the dependency `"colors": "path:../colors"`, a package with one function `red`.)

```js
import absent from "nothing"
```

```error
error[K704]: package 'nothing' is not installed; add it with: khipu add nothing <git url>
 --> main.kp:1
  |
1 | import absent from "nothing"
  |                     ^^^^^^^
```

## `khipu.json`

`khipu.json` is a JSON object. Khipu reads three of its fields: `main`, the file `khipu run` and package imports run, `dependencies`, an object mapping each package name to its source, and `files`, a list of the files and folders [`khipu build`](../docs/tooling.md#one-executable-file) puts into the program. `khipu new` and `khipu init` also write `name` and `version`. A file that is not valid JSON is `khipu.json is not valid JSON: <reason>`, and one that is not an object `khipu.json should hold a JSON object`, both with the file's full path.

A source is one of:

| Source | Means |
|---|---|
| `https://...`, `ssh://...`, `git@...`, or any other git URL | the repository's default branch |
| any of those followed by `#ref` | the tag, branch or commit `ref` |
| `path:folder` | a folder on disk, relative to the project, linked rather than copied |

A source or reference that starts with `-` is refused: `<name>: '<source>' is not a valid source`.

## `khipu.lock` and installing

`khipu install` reads `khipu.json` from the current folder or its nearest parent that has one (otherwise `no khipu.json here or in any parent folder; start one with: khipu new <name>, or khipu init in this folder`) and makes `.khipu/packages` match it:

- A git package is cloned into `.khipu/packages/<name>` and checked out at a detached commit. If `khipu.lock` has an entry for the package with the same source, it checks out the commit recorded there; otherwise the `#ref` or the default branch, and records the commit it got. A recorded commit that is not 40 or 64 hexadecimal characters is the error `khipu.lock has an invalid commit for <name>: '<commit>'`.
- A `path:` package is a symbolic link to its folder, recorded as `path`. A folder that does not exist is `<name>: cannot find the folder <path>`.
- When an installed package has its own `khipu.json`, its dependencies are installed into the same store. They must come from `https://`, `ssh://` or `git@` sources; a package that asks for a `path:` or any other source is `<parent> wants <name> from '<source>'; a package's own dependencies must come from https://, ssh:// or git@ sources`. Two packages asking for the same name from different sources is `two packages need '<name>' from different places: <a> and <b>`.
- Folders in the store that no dependency needs any more are removed, and `khipu.lock` is rewritten with an entry `{ "source": ..., "commit": ... }` for every installed package.
- `.khipu/packages` and `.khipu` must be real folders: a link or a file there is `<folder> must be a real folder, not a link or a file; remove it and run khipu install`.

Git runs with the `ext` protocol disabled and without any `GIT_` variables from the environment. Installing never runs a package's code. `khipu install` prints each installed package with the first ten characters of its commit, or `local folder` for a `path:` package, or `no dependencies`.

## Commands

| Command | Does |
|---|---|
| `khipu new <name>` | makes the folder `<name>` with a project in it: `khipu.json` with `name`, `version` `0.1.0`, `main` `main.kp` and no dependencies, a `main.kp` with a test, and a `.gitignore` holding `.khipu/`. The program prints a line; with `--server` it is a web server with two routes, with `--package` code for other projects to import. Prints `created <name>; run it with: cd <name> && khipu run`. The last part of a path is the name. Refuses a folder that exists and a name that is not a package name. |
| `khipu init` | writes the same files into the current folder, leaving a `main.kp` and a `.gitignore` that exist as they are; the name is the folder's, lowercased, with other characters turned into `-`, or `app`. It takes `--server` and `--package` too. Prints `created khipu.json for <name>; run it with: khipu run`. Refuses with `khipu.json already exists here`. |
| `khipu add <name> <source>` | checks the name, sets the dependency in `khipu.json`, forgets its lock entry and installs; if installing fails, restores `khipu.json` as it was |
| `khipu remove <name>` | removes the dependency and installs; a name that is not a dependency is `'<name>' is not a dependency` |
| `khipu install` | installs as described above |
| `khipu run` | runs the `main` file of the project found from the current folder; `khipu run --allow <list>` with only [what is listed](09-errors.md#what-a-program-may-reach), `khipu run --record <file>` with [a recording](09-errors.md#recording-a-run) |

Every failure prints `error: <message>` and exits with status 1. Too few or too many words print the usage line and exit with status 2, and `khipu add` with a name that is not a package name is `'<name>' is not a valid package name (use lowercase letters, digits, - and _)`.
