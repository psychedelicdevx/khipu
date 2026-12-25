# Process

`Process` is the program's surroundings: its arguments, environment, clock and exit. `input` reads what is typed.

## args

```text
fn Process.args() -> list<string> uses Process
```

The words after the file's name on the command line. `khipu main.kp report 2026` gives `["report", "2026"]`; the file's own name is not among them.

```js
let year = Process.args().first() ?? "2026"
print(year)
```

```output
2026
```

## env

```text
fn Process.env(name: string) -> string? uses Process
```

The value of an environment variable, or `none` when it is not set or is not valid text. A variable set to nothing gives `""`, so `??` does not replace it.

```js
print(Process.env("NO_SUCH_VARIABLE") ?? "not set")
```

```output
not set
```

Under [`--allow`](../09-errors.md#what-a-program-may-reach), a variable that is not listed is an error and not `none`.

## now

```text
fn Process.now() -> number uses Process
```

The time as whole seconds since the start of 1970, in UTC. [`Time.now`](time.md#now) gives the same moment with its date and milliseconds.

```js
let started = Process.now()
print(started > 1700000000, Process.now() - started < 5)
```

```output
true true
```

## cwd

```text
fn Process.cwd() -> string uses Process
```

The folder the program was started in, as an absolute path. Relative paths start there.

```js
print(Path.is_absolute(Process.cwd()))
```

```output
true
```

## pid, hostname, platform

```text
fn Process.pid() -> number uses Process
fn Process.hostname() -> string uses Process
fn Process.platform() -> string uses Process
```

The number the system knows this program by, the name of the computer, and the system it runs: `"macos"` or `"linux"`.

```js
print(Process.pid() > 0, Process.hostname() != "")
print(["macos", "linux"].contains(Process.platform()))
```

```output
true true
true
```

## exit

```text
fn Process.exit(code: number) uses Process
```

Stops the program at once with an exit status: 0 says it went well, and anything else that it did not. A server gets up to 10 seconds to finish the requests it is answering. Nothing after the call runs.

```js
print("checking")
Process.exit(0)
print("never printed")
```

```output
checking
```

| Case | Error |
|---|---|
| a code that is not whole | `Process.exit needs a whole number, got 1.5` |

An exit status is a number from 0 to 255. A code below that becomes 0, which reads as success, and one above becomes 255.

## input

```text
fn input(prompt: string) -> string? uses Process
```

Writes the prompt, waits for a line on standard input and gives it without its line end. It gives `none` when the input has ended, which is Ctrl-D in a terminal or the end of a piped file, so a program can read until then. An empty line is `""`.

```js
let name = input("name? ")
print()
print("hello", name ?? "stranger")
```

```output
name? 
hello stranger
```

This program was run with no input to read. A line that is not UTF-8 gives `none` too.
