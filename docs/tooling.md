# Tooling

The command line, editor support, output for other programs, the native tier, web pages and the playground. Installing the `khipu` command itself is in the [README](../README.md#getting-started).

## The command line

`khipu --help` lists the commands and options, `khipu help fmt` or `khipu fmt --help` says what one of them does, and `khipu --version` prints the version. A word that is no command and no file is an error that names the nearest command:

```text
$ khipu tset main.kp
error: no command or file 'tset'; did you mean 'test'?
```

Options of `khipu` stand before the file; every word after `main.kp` goes to the program, `--help` too. A command ends with status 0 when all went well, 1 when a program or a file has a mistake, and 2 when the command line has one, so a script can tell them apart. [The reference](../reference/09-errors.md#every-way-a-program-stops) has every case.

A program need not be a file: `khipu -e 'print(1 + 2)'` runs what is written on the command line, and `khipu -` what comes from standard input. Errors call them `-e` and `-`, and imports start from the current folder. A file with `#!/usr/bin/env khipu` as its first line can be started by its own name after `chmod +x`, and needs no `.kp`.

`khipu completions` prints a script that completes commands, options, error codes and `.kp` files:

```bash
echo 'source <(khipu completions zsh)' >> ~/.zshrc
echo 'eval "$(khipu completions bash)"' >> ~/.bashrc
khipu completions fish > ~/.config/fish/completions/khipu.fish
```

In zsh the line has to come after `compinit`.

## Editor support

`khipu lsp` is a language server. Any editor that speaks LSP gets:

- errors as you type, underlined where the problem is
- hover to see the type of any name, field or method
- autocomplete for names, keywords, struct fields and methods, and enum variants, which keeps working while the line is half typed
- formatting, the same as `khipu fmt`
- go to definition, for names, fields, methods and enum variants, into other files too
- rename, in every file of the project, the same as [`khipu rename`](#changing-a-program-by-its-names)

`editors/vscode` is a VS Code extension that uses it, plus syntax highlighting, the `.kp` file icon, comment toggling and bracket handling. It runs `khipu` from your `PATH`; set `khipu.path` if it lives somewhere else. To build it:

```bash
cargo install --path .
cd editors/vscode && npm install && npx @vscode/vsce package
code --install-extension khipu-*.vsix
```

If you use the Symbols icon theme, run `editors/vscode/patch-symbols.sh` to give `.kp` files the KP icon there too.

`editors/tree-sitter-khipu` is a tree-sitter grammar with highlight queries, for Zed, Neovim, Helix and anything else built on tree-sitter. It parses every example and benchmark in this repository; run its tests with `npx tree-sitter-cli test` in that folder.

## The prompt

`khipu` without a file opens a prompt. What you enter runs in one session, so names stay defined, and the value of an expression is printed after `= `.

| Key | Does |
|---|---|
| Enter | runs the code, or goes on with an indented line while a bracket is open |
| Alt-Enter | goes on with another line in any case, for a function whose contracts stand before its brace |
| Tab | completes a name, field, method, command or file, from what the language server knows, or lists what fits |
| Up, Down | earlier entries; inside one of several lines, its lines |
| Ctrl-R | searches the earlier entries for what you type; again for the one before; Enter runs it, an arrow key edits it |
| Ctrl-Left, Ctrl-Right, or Alt-B, Alt-F | a word back or on; Ctrl-A and Ctrl-E go to the ends of the line |
| Ctrl-W, Alt-D, Ctrl-U, Ctrl-K | take away the word before or after, or the line before or after; Ctrl-Y puts it back |
| Ctrl-C | gives up what you are typing, or stops the program that is running |
| Ctrl-D | ends the prompt |

| Command | Does |
|---|---|
| `:type <expression>` | its type, without running it |
| `:doc <name>` | the signature and contracts of a function, a struct or a method: `:doc keys`, `:doc Http.get`, `:doc xs.map` for a variable `xs` |
| `:time <code>` | runs the code and says how long it took |
| `:load <file.kp>` | runs a file as if it were typed; its imports are looked for from the folder `khipu` was started in |
| `:save <file.kp>` | writes everything that ran without an error to a new file, formatted; entries that use `_` are left out, and an existing file is not overwritten |
| `:all` | the last value in full |
| `:reset` | forgets everything that was defined |
| `:help`, `:quit` | the list of commands and keys; the end |

`_` is the last value that was not `none`, with its type. A value of more than 25 lines or 2,000 characters is cut, and `:all` prints it whole.

Ctrl-C stops a loop, a recursion or a `receive` and says on which line; what was defined before stays, and so does what the program had changed. Tasks it had started go on. A request that waits for an answer or a query to a database is not stopped: a second Ctrl-C then ends the prompt. An error in a spawned task is printed after the entry that is running.

Entries are kept in `~/.khipu/history`, which only you can read, or in the file `KHIPU_HISTORY` names; with `KHIPU_HISTORY=` nothing is kept. An entry that starts with a space is never kept.

When the input or the output is not a terminal, as in `echo '1 + 1' | khipu`, there are no keys, colours or commands: each line is read, run and answered after a plain `> `.

## Output for other programs

`khipu check main.kp` reads, type-checks and compiles a file without running it, so a script that serves or reads input can be checked from another program or a commit hook. It prints every type error, not only the first, and every [hole](../reference/03-expressions.md#holes), a `?` in place of code still to write, with the type that belongs there, the names in scope that fit and the contracts that apply. `--json` before the file's name, as in `khipu check --json main.kp`, `khipu test --json main.kp` or `khipu --json main.kp`, prints every error as one line of JSON: its kind (`syntax`, `type`, `compile`, `runtime`, or `hole` for a hole), [code](../reference/10-error-codes.md), message, file, line, column and the text of the line, and for an error raised inside a function the calls that led to it with each parameter's value, and the local names of the function that failed with theirs. `khipu test --json` prints one line per test, one per function that has contracts but no body yet, one per function called with [random inputs](../reference/05-functions-and-contracts.md#random-calls) with the smallest call that broke its contract, and a last line with the counts. Where the message names its own fix, such as a missing `let`, an `edit` says what to change on the line. The fields are in [Errors](../reference/09-errors.md#as-json).

`khipu explain K201` prints what an error code means, with a program that is wrong and the same program put right, and `khipu explain` lists every code. The codes stay the same from version to version; the words of a message may not.

`khipu api` prints the standard library as signatures: every built-in function, then every function and struct of `src/prelude.kp` with its `uses`, `requires`, `ensures`, `costs` and `example` lines and without its body, about 560 lines in all. `khipu api Http` prints only what is named `Http`, a struct, a function or the methods of a type such as `string`; a name that is not there is an error listing the names that are. `khipu api main.kp` does the same for a program's own top-level functions, structs and enums, formatted first, and `khipu api main.kp area` for one of them. With `--json` each declaration is one line, `{"name": ..., "text": ...}`.

## Testing

`khipu test` runs the [tests, examples and contracts](../reference/05-functions-and-contracts.md#tests) of every file of the project, several files at a time, and prints them in order. `khipu test shop.kp` runs one file, `khipu test lib` one folder.

```bash
khipu test --only basket
khipu test --slowest
khipu test --update
khipu test --record tapes
```

- `--only <text>` runs only the tests whose name has the text in it. A function's examples and contracts go by the function's name.
- `--slowest` lists the ten slowest tests at the end.
- `--update` writes the [snapshots](../reference/05-functions-and-contracts.md#snapshots) that are new or have changed; look at them with `git diff`.
- `--record <folder>` runs a test that failed again until it fails again, and keeps a recording of that run. `khipu replay tapes/shop-pays-once.tape` then repeats exactly that failure, with the same clock, random numbers, answers and order of tasks, as often as it takes to understand it. A test that passes twenty times in a row is said to have done so.
- `--jobs 1` tests one file at a time, for files that share a port or a database.

`before { ... }` and `after { ... }` in a file run [around each of its tests](../reference/05-functions-and-contracts.md#before-and-after-each-test).

## Changing a program by its names

Three commands change a program by what its names mean rather than by their text, so a comment, a string or another variable that happens to be spelled the same is left alone.

```bash
khipu rename area surface
khipu rename Point.x across
khipu rename main.kp:12:total sum
khipu move area scale lib/sizes.kp
khipu extract main.kp:12-18 add_up
```

- `khipu rename <name> <new name>` renames a function, variable, struct, enum, field, method or variant everywhere it is used: in every file that imports it, inside `${...}` and in contracts. A name at the top level is given as it is, or with its file when several have it, `shapes.kp:area`. One inside a function is given with a line it is on, `main.kp:12:total`.
- `khipu move <name>... <file.kp>` moves what a file declares at its top level to another file, which is made if it is not there, with the comments right above it. Imports are added, changed and taken away in every file that needs it.
- `khipu extract <file.kp>:<first>-<last> <new name>` makes a function of whole lines of a file and calls it in their place. What the lines read becomes its parameters, with their types where they are known, and the one value they leave for what follows is returned.

Each prints what it changed as a diff that `git apply` and `patch -p1` understand, and with `--json` as a line `{"file":"...","diff":"..."}` for each file. `--dry-run` prints it and changes nothing.

Before anything is written the changed program is checked, and every name in it is compared with what it meant before. If there is an error, or a name would come to mean something else, the command says where, exits with status 1 and no file is changed. This is also what happens when:

- a file that uses the name has an error already;
- two files would import each other after a move; what they share can be moved along by naming it too;
- a variable that is given new values would be moved away from code that uses it, since an import takes its value once;
- lines to extract leave more than one value, return only sometimes, or share a variable with a function that changes it.

What cannot be known is said and left: `value.x` where the type of `value` is not known, as for a parameter without a type, gives `warning: main.kp:18: 'x' is left as it is`. Names in comments and strings are not changed, nor is the name of a field where a struct becomes JSON.

The project is the nearest folder above with a `khipu.json`, or the current folder; folders whose name starts with a dot, `target` and `node_modules` are passed over. The language server uses the same code for its rename.

## Serving the commands to other programs

`khipu mcp` serves the commands as tools over the [Model Context Protocol](https://modelcontextprotocol.io), one JSON message a line on standard input and output, as `khipu lsp` serves editors. A client starts it itself; most are set up with a command and its arguments:

```json
{ "mcpServers": { "khipu": { "command": "khipu", "args": ["mcp"] } } }
```

| Tool | Arguments |
|---|---|
| `check` | `files` |
| `test` | `files` or folders (the whole project when left out), `only`, `allow`, `seconds` |
| `run` | `file` (the project's main file when left out), `args`, `input`, `allow`, `seconds` |
| `api` | `name`, `file` |
| `rename` | `name`, `to`, `dry_run` |
| `move` | `names`, `to`, `dry_run` |
| `extract` | `file`, `first`, `last`, `name`, `dry_run` |

Every tool also takes `folder`, the folder to work in; without it, that is where the server was started. A tool gives back what the command prints, with errors [as JSON](../reference/09-errors.md#as-json) for `check`, `test` and `run` and a diff for the edits. An error found in a program is a result like any other; `isError` is set when the tool could not do its work: an edit that was refused, an argument that does not fit, or a program that had to be stopped.

Each call runs in a process of its own. A program is stopped after 30 seconds, or after `seconds`, at most 600, and when the client cancels the call or goes away; what it had printed is given back. No more than 200,000 bytes of each output are kept.

`run` and `test` run code with everything your user can reach. To limit that, start the server with a list, `khipu --allow file=data mcp`: it then holds for every call, and no call can change it. A folder is the one its path led to when the server started, and `run` and `test` refuse to start a program if that path has a comma in it. Without one, a call can limit itself with `allow` ([What a program may reach](../reference/09-errors.md#what-a-program-may-reach)). The edits write `.kp` files wherever they are asked to, with or without a list.

The server speaks revision 2026-07-28 of the protocol, and 2025-11-25, 2025-06-18 and 2024-11-05 with clients that open with `initialize`.

## Seeing a failure again

`khipu --record run.tape main.kp` runs a program and records what it was given: files, answers from the network and databases, the clock, random numbers, requests to a server, and the order its tasks ran in. `khipu replay run.tape` runs it again exactly, without touching any of them, on this computer or another. A failure that is hard to catch can be recorded in a loop until it happens:

```bash
while khipu --record run.tape main.kp; do :; done
khipu replay run.tape
```

The file holds everything the program read, secrets included. [The reference](../reference/09-errors.md#recording-a-run) says what is recorded.

## Running code you do not trust

`khipu --allow net=api.example.com,file=data main.kp` runs a program that can connect to that host, read and write inside `data`, and nothing else; `khipu --allow none main.kp` runs one that can only compute and print. `khipu run` and `khipu test` take it too. What it tried and was not given is error K804, in the form the list takes. [The reference](../reference/09-errors.md#what-a-program-may-reach) has the whole list. It limits what the program reaches, not how much memory or time it takes. Following a path costs time: a server that sends a small file takes 1.7 to 1.9 times the processor time under a list when the program names the file by its whole path, 8 folders deep, and 3 to 4 times with a relative one; every folder more adds to it ([Experiment 46](../experiments/46-cheap-allow.md)).

## Native code

Functions that work only with numbers and bools are compiled to machine code while the program runs. A function qualifies when its body uses only number and bool values, arithmetic, comparisons, `&&` `||` `!`, `let`, assignment, `if`, `while`, `break`, `continue`, `return`, and calls to other functions that qualify, itself included. The compiler ([Cranelift](https://cranelift.dev)) runs the 1,024th time such a function is called, or on the first call if the function contains a loop, and from then on the call runs natively: `fib(32)` goes from 165 ms to 24 ms. The same goes for a `while` or `for ... in range(...)` loop whose variables hold numbers or bools, wherever it appears, even at the top level of a program: the loop is compiled when it is first reached, its variables go in, and their final values come back out. `loop` goes from 341 ms to 26 ms and `mandelbrot` from 78 ms to 7 ms. Nothing changes for the program: arguments or variables of another type fall back to the bytecode, too much recursion is still an error on the right line, and reassigning a global function throws the native code for it away. Spawned tasks keep running bytecode, so they keep taking turns.

## Soaking the server

`scripts/soak-http.sh` builds the release binary, starts `benchmarks/http/server.kp`, runs `wrk` against `/hello` and samples the server's resident memory once a minute into `rss.log`, so a leak shows as a rising line. `DURATION` (default one hour), `THREADS`, `CONNECTIONS`, `PORT` and `OUT` are environment variables. `RATE` holds the load at a fixed number of requests per second, so a short run at several times the usual load exercises what grows with the number of requests: a leak per request, a table that never shrinks, a counter that overflows. It is passed to `wrk -R`, which only the wrk2 build has; with a plain `wrk` the script stops and says so. `RATE=5000 DURATION=10m scripts/soak-http.sh` is a ten-minute run at five thousand requests per second. It does not replace the 24-hour run, which also covers what only time brings: timer drift, port exhaustion, expiring TLS tickets. `scripts/soak-backend.sh` takes the same variables and soaks the example backend instead. The runs so far are in [docs/audit.md](audit.md).

## Running again when a file changes

```bash
khipu watch main.kp
khipu watch run
khipu watch test main.kp shapes.kp
```

`khipu watch` runs a file, the project (`run`), tests (`test`) or a check (`check`), and does it again whenever one of the files changes: those given, every file they import, `khipu.json` and what it lists in `files`. In a terminal it clears the screen first. When a run ends it says so on standard error with the time it took:

```text
khipu watch: ended with status 1 after 38 ms; waiting for a change
```

A program that is still running, such as a server, is asked to stop as Ctrl-C would, finishes the requests it is answering, and then the new one starts, so for a moment nobody listens on the port. When the changed files have a mistake, the errors are printed and the program that ran before goes on. Words after the file go to the program, and `--allow` stands before it: `khipu watch --allow net,file=data main.kp`.

## One executable file

`khipu build main.kp -o app` makes one file that runs without Khipu and without the program's own files. `khipu build` alone builds the project of the current folder and names the file after it:

```bash
khipu build main.kp -o app
./app --port 80
```

The file is Khipu itself with the program behind it, about 10 MB. Inside are the program, every file and package it imports, and what `khipu.json` lists in `files`, a list of files and folders of the project:

```json
{ "name": "shop", "files": ["pages", "logo.png"] }
```

The program finds those under the same names as before: `File.read("pages/home.html")`, `File.read_bytes`, `File.exists`, `File.list` and `Response.file` look inside first, whatever folder the program is started in, and nothing is unpacked. They cannot be written to or deleted. Any other path is a file of the computer the program runs on.

- Every argument goes to the program, `--help` too.
- The program is checked before anything is written, and so is each file it imports.
- The source is inside as text. Whoever has the file can read it, so it is no place for a password.
- On macOS the file is signed for this computer with `codesign`, which comes with the system. To give it to others without a warning, sign it again with your own certificate.
- To build for another system, give its `khipu` with `--target`: `khipu build main.kp --target downloads/khipu-linux -o app`. One for macOS can only be built on macOS, because of the signature.

## Web pages

`khipu web app.kp` turns a program into `app.html`: one file with the program and the Khipu runtime (compiled to WebAssembly) inside. It opens with a double-click, works offline, runs the program in the background so the page stays responsive, and shows output and errors just like the terminal. The program is type-checked first, so mistakes are caught before the page is written. The functions that qualify for native code (see above) are compiled straight to WebAssembly instructions when the page is built, so `fib(32)` takes 25 ms in the browser instead of over a second in the interpreter. Web pages cannot import other files or use files, HTTP or tasks yet.

## Playground

`playground/` runs Khipu in the browser, and is online at [psychedelicdevx.github.io/khipu/playground](https://psychedelicdevx.github.io/khipu/playground/). The interpreter is compiled to WebAssembly and runs in a web worker, so a long loop never freezes the page and Stop ends it. Errors are underlined as you type, Format tidies the code, and Copy link shares a program.

```bash
scripts/build-playground.sh
python3 -m http.server -d playground 8000
```

Then open http://localhost:8000. You need the WebAssembly target once: `rustup target add wasm32-unknown-unknown`.
