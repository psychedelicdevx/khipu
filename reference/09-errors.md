# 9. Errors

Khipu has no exceptions: a program cannot catch an error. Every error stops the program, or the test it is in, with a message on standard error. A test can say [which error it must stop with](05-functions-and-contracts.md#tests-that-must-fail). This chapter gives the shape of that message, the rule for the line it points at, and every way a program stops. The messages themselves are listed in the chapters on the constructs that raise them. It rests on `src/error.rs`, `src/main.rs`, the `fail!` macro and `with_calls` in `src/vm.rs`, `report` in `src/task.rs` and `exit` in `src/stdlib.rs`.

## How an error is shown

```text
error[<code>]: <message>
 --> <path>:<line>
  |
<line> | <the source line>
  | <carets>
```

`<code>` names the kind of mistake and stays the same from one version to the next, while the words of the message may change. Each is explained in [Error codes](10-error-codes.md), and by `khipu explain <code>`.

The gutter is as wide as the line number, so with line 10 and up every line after the first shifts right by one column. `<path>` is the path the program was started with, or, for an error in an imported module, the module's path relative to the current folder ([Running a module](07-modules-and-packages.md#running-a-module)).

When the line number is 0 or past the end of the file, only the first two lines are printed, with `  --> ` always indented by two spaces, followed by the calls described in [The calls that led to it](#the-calls-that-led-to-it):

```text
error[<code>]: <message>
  --> <path>:<line>
```

This happens for an error inside an imported function whose line does not exist in the importing file, and for an error in a spawned task that has no line ([Errors in tasks](08-tasks-and-channels.md#errors-in-tasks)).

When standard error is a terminal, `error[<code>]:` is bold red, the message bold, the gutter and arrow blue, and the carets red. Otherwise the text is plain.

### The carets

An error from the parser carries the position of the token it names: the token just read, or the next one, whichever the message shows, as in `unexpected 'let'` or `parameter 'a' is listed twice`. The carets mark that token, and for `end of line` the place just past the last character of the line. Every other error, from the lexer, the parser when its message names no token, the checker or the running program, has only a line, and its carets are chosen from the message alone:

1. If the message contains `end of line` or `end of input`, one caret is placed just past the last character of the line.
2. Otherwise the message's quoted word is looked for: the text between `got '` and the next `'` if the message has `got '`, else the text between its first two `'`. If that word is made only of letters, digits and `_`, it must appear in the line as a whole word; otherwise anywhere. The carets mark its first appearance on the line.
3. If there is no quoted word, or it is not on the line, the carets mark the whole line from its first non-space character.

Because only the first appearance is marked, the carets of such an error can point at an earlier, innocent use of the same word or operator.

```js
let total = 1
let x: any = "a"
total = total + total + x
```

```error
error[K305]: cannot use '+' on number and string, use "${...}" to put values inside a string
 --> main.kp:3
  |
3 | total = total + total + x
  |               ^
```

### The calls that led to it

An error raised while the program runs inside a function is followed by one line per call it was raised in, from the innermost out, each starting with ` = ` after the gutter's width of spaces. A line names the function, gives each parameter's value as it is when the error is raised, and the line of the call:

```js
fn average(xs: list<number>) -> number {
    return xs[0] / len(xs) + xs[5]
}

fn report(name: string, scores: list<number>) -> string {
    return "${name}: ${average(scores)}"
}

print(report("ana", [1, 2, 3]))
```

```error
error[K401]: index 5 is out of range, the length is 3
 --> main.kp:2
  |
2 |     return xs[0] / len(xs) + xs[5]
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  = in average(xs = [1, 2, 3]), called on line 6
  = in report(name = "ana", scores = [1, 2, 3]), called on line 9
```

Values are shown as a failed `requires` shows them, strings in double quotes, and a value longer than 60 characters is cut there and ends in `...`. A function with no name is `anonymous`. The rules for which calls are listed:

- a call into a standard library function written in Khipu, such as `list.map`, is not listed, and a call made from one gets the line of the program's call to it;
- the body of a test or an example is not listed;
- a failed `requires` does not list the function whose `requires` failed, since its message already names it and its values and the error points at its call;
- a call made where the program starts a task, by `spawn` or by the server for a request, has no `, called on line` part;
- calls in a row to the same function from the same line are one line, the innermost, ending in `, after <n> more calls to <function> from line <line>`, so a recursion that goes too deep takes one or two lines;
- after 10 lines, the rest are counted in a last line, `= and <n> more calls`.

An error found before the program runs, by the lexer, parser, checker or compiler, has no calls and no locals.

### The locals

Before the calls comes one line, starting ` = with `, with the names defined in the function that failed and the values they have at that moment, in the order they were defined. It says which turn of a loop went wrong without a `print`:

```js
fn total(prices: list<number>, count: number) -> number {
    let sum = 0
    for i in range(count) {
        sum = sum + prices[i]
    }
    return sum
}

print(total([5, 10], 3))
```

```error
error[K401]: index 2 is out of range, the length is 2
 --> main.kp:4
  |
4 |         sum = sum + prices[i]
  |         ^^^^^^^^^^^^^^^^^^^^^
  = with sum = 15, i = 2
  = in total(prices = [5, 10], count = 3), called on line 9
```

Values are shown as in the calls. The rules for which names are listed:

- names from `let`, a `for`, a pattern or an import, whose block is still running; a name defined further down, or in a block that has ended, is not listed, and of two with the same name only the inner one is;
- parameters are not listed, since the calls give them, and neither are names whose value is a function, a struct or an enum;
- a name defined at the top level of a file, outside every block, is not a local and is not listed; one in a block there, such as the `i` of a `for`, is;
- a function uses names of the function around it, but they are not its own and are not listed;
- when a `requires` fails, the locals are those of the caller, where the error points, and when a standard library function fails, those of the function of the program that called it;
- inside an `ensures`, `result` is one of the locals.

A loop or a function that runs often is compiled to machine code. One that fails before it has changed a list, a struct or a global is run again without it, and nothing is lost. One that has already changed something reports the error itself: for a loop, the names defined inside it, its own `for` name among them, are missing; for a function, its locals are missing, and so are the calls between it and the place that failed, if those were machine code too.

### As JSON

With `--json` anywhere before the file's name, as in `khipu --json main.kp`, `khipu run --json`, `khipu check --json main.kp` or `khipu test --json main.kp`, every error Khipu prints is one line of JSON instead, on the same stream. The words after the file still go to the program. An error is an object with:

| Field | Holds |
|---|---|
| `kind` | `syntax` (the lexer or parser), `type` (the checker), `compile` (the compiler, which finds no mistake in a program that the stages before it let through, so this means a mistake in Khipu), `hole` (a [hole](03-expressions.md#holes) listed by `khipu check`, which is not an error) or `runtime` (everything found while the program runs, including failed contracts and asserts) |
| `code` | the [error code](10-error-codes.md), such as `K201`; left out for a hole |
| `message` | the message, as after `error[<code>]: ` |
| `edit` | only when the message names its fix and the place is certain: a change to the line that makes it, with `column` (from 1), `width` (the characters to take out, 0 to only add) and `text` (what to put there) |
| `file` | the path, as after `-->` |
| `line` | the line number |
| `column`, `width` | where the carets start, counting characters from 1, and how many there are; left out when the line does not exist, as for line 0 |
| `source` | the text of the line; left out with `column` |
| `calls` | only for an error with calls: one object per line of [the calls that led to it](#the-calls-that-led-to-it), innermost first, with `function`, `args` (a list of objects with `name`, `null` when it is not known, and `value`, shown as in the text), `line` (0 when the call has no line) and `repeats` (the calls folded into it) |
| `locals` | only for an error with [locals](#the-locals): a list of objects with `name` and `value`, shown as in the text |
| `more_calls` | with `calls`: how many calls past the tenth were left out |
| `expected`, `names`, `contracts` | only for a hole: the type that belongs there, `any` when every type does; the names in scope that fit, a list of objects with `name` and `type`; and the contracts that apply, a list of texts |

A failure that is not an error in a program, such as a file that cannot be read, a usage line or an error from the package commands, is `{"kind":"error","message":"<the text>"}` with the text that would have been printed, without `error: `. The warning about tasks still waiting or running when a program or a test ends is `{"kind":"warning","message":"<the text after warning: >"}`. Output the program prints itself is not changed, and an error from a request handler is a log line as it is without `--json` ([Log](../book/11-standard-library.md#log)).

`khipu test --json` prints one object per test on standard output instead of the file's name and the `✓` and `✗` lines: `{"file": <path>, "test": <name>, "passed": true}`, or `"passed": false` with the error under `"error"`, and the text under `"expected"` when the test should have [failed with another](05-functions-and-contracts.md#tests-that-must-fail). A file that fails to parse or to run its setup is one object with `"test": null`. A [function without a body](05-functions-and-contracts.md#functions-without-a-body) is `{"file": <path>, "function": <name>, "line": <n>, "unimplemented": true}`, before the file's tests, and a test that stopped because it called one has `"passed": null` and the function's name under `"needs"`; one that reached a hole has `the '?' on line <n>` there. A function tried with [random calls](05-functions-and-contracts.md#random-calls) is `{"file": <path>, "function": <name>}` with `"passed": true` and the number of `"calls"`, `"passed": false` with the failing `"call"` as source text and its `"error"`, or `"passed": null` with `"needs"`, or with `"skipped"` and the reason it was not called; when its calls ran too long, `"call"` is one of them. A snapshot that was written is `{"file": <path>, "snapshot": <path>, "written": true}`, and with `--record` a test that was run again is `{"file": <path>, "test": <name>, "recording": <path>, "runs": <n>}`, with `null` as the recording when it did not fail again. The last line is `{"passed": <n>, "failed": <n>, "unimplemented": <n>}`, with `--slowest` also `"slowest"`, a list of `{"test": <name>, "ms": <n>}`.

An `edit` is given for five mistakes: an assignment without `let`, `.` on a value that might be none, a method without `self` called on a value, a `for` over a record, and a variant without its values, which are filled in as [holes](03-expressions.md#holes). For `total = 5` it is `{"column": 1, "width": 0, "text": "let "}`.

## Which line an error points at

Each part of Khipu gives its errors a line in its own way:

| Found by | The line |
|---|---|
| the lexer and the parser | the line of the token being read when the problem was found ([Line numbers](01-lexical-structure.md#line-numbers)) |
| the checker | the line where the statement being checked starts, or the line of the item being checked when it starts on a later line (below); for a `match` arm, the arm's line; inside a function value written over several lines, the line of the last statement of it that was checked ([What fits where](02-types.md#what-fits-where)) |
| the program as it runs | the line where the running statement starts, the line of the running item when it starts on a later line (below), or the running `match` arm's line |

An item of a list, an argument of a call, or a field of a record or struct literal that starts on a later line than the bracket or brace that opens it carries its own line. So at run time and in the checker an error inside a statement written over several lines points at the line of the item that failed, and a wrong argument or field type at the line of that argument or field:

```js
let items = [
    1,
    "a" - 1
]
```

```error
error[K305]: cannot use '-' on string and number
 --> main.kp:3
  |
3 |     "a" - 1
  |         ^
```

A statement inside a function body is a statement of its own, so an error in a function points into the body, at the statement that was running there. The exceptions at run time are:

- a failed `requires` points at the line of the call ([`requires`](05-functions-and-contracts.md#requires));
- a failed `ensures` points at the `return`, or at the last statement of the body ([`ensures`](05-functions-and-contracts.md#ensures));
- an error inside a standard library function written in Khipu, such as `list.map`, points at the line of the program's call;
- an error in a spawned task with no line of its own, such as a wrong number of arguments, has line 0 ([Errors in tasks](08-tasks-and-channels.md#errors-in-tasks)).

```js
let f: any = 5
let xs = [1, 2]
print(
    xs.map(f)
)
```

```error
error[K309]: number is not a function
 --> main.kp:4
  |
4 |     xs.map(f)
  |     ^^^^^^^^^
```

## When errors are found

A program goes through four stages, and an error in one stops it before the next. Output printed before the error stays printed.

1. The lexer reads the whole file ([Lexical structure](01-lexical-structure.md)).
2. The parser reads the whole file ([Statements](04-statements.md#grammar)).
3. The checker checks the whole file, including code that never runs and the bodies of tests and examples ([When the checker runs](02-types.md#when-the-checker-runs)).
4. The compiler turns the whole file into bytecode, and the program runs.

The first three stages stop at the first error, so a file with two mistakes reports only the first. Names that are bound nowhere and assignments to names that are not declared are found by the checker; a global used by a function before its binding has run, and every error that depends on a value, are found only when the code runs ([Names](03-expressions.md#names), [Assignment](04-statements.md#assignment)). An imported module goes through the same stages when its `import` runs.

## What a program may reach

A program may read, write and connect to whatever the person who started it can. `--allow` before the file's name, as in `khipu --allow net=api.example.com,file=data main.kp`, `khipu run --allow none` or `khipu test --allow file=data main.kp`, gives it only what is listed; everything else in the table is refused when the program tries it, with [K804](10-error-codes.md#k804-something-the-program-was-not-given):

| In the list | Gives |
|---|---|
| `net=<host>`, `net=<host>:<port>` | connecting to that host, on any port or on that one: `Http`, websockets, `Postgres`, `Redis`, `Net` and `Smtp`; `Net.resolve` needs the host with any port |
| `file=<path>` | that file, or that folder and everything in it: `File`, `Response.file`, `Sqlite`, Unix sockets and the certificates and keys a program names |
| `serve=<port>` | listening on that port, for `Http` and `Net` |
| `env=<name>` | reading that variable with `Process.env` |
| `net`, `file`, `serve`, `env` | all of that kind |
| `none` | nothing; it stands alone |

Items are separated by commas, and `--allow` can be given more than once. It has to come before the file: words after the file go to the program, `--allow` among them, and then nothing is refused.

- A host is compared as the program wrote it, without regard to case: `net=localhost` does not give `127.0.0.1`, and `net=example.com` does not give `www.example.com`. A redirect to another host needs that host in the list too. The proxy named by `HTTP_PROXY` and similar variables is not used.
- A path is followed to where it really leads, so neither `..` nor a symbolic link gets out of a folder. A path that ends in a link to nothing is refused. Anyone else who can change the links in the folder while the program runs can still lead it elsewhere.
- With `--allow`, an SQLite database cannot `ATTACH` another one, nor run `VACUUM`, which attaches one itself: both fail with `too many attached databases - max 0`. The pragmas that name another place, `temp_store_directory`, `data_store_directory` and `lock_proxy_file`, fail with `not authorized`. `:memory:` needs nothing. SQLite may put temporary files, which have no name once they are open, in the system's own temporary folder, with any list, `none` included.
- `file=one.db` is enough to open that database. SQLite keeps further files beside it, `one.db-journal` while it writes, or `one.db-wal` and `one.db-shm` in WAL mode, which may stay after the program ends. The list need not name them, but their folder has to be writable, or a write fails with `attempt to write a readonly database`. Where `one.db` is a symbolic link they are beside the file it leads to. `File` is not given them by `file=one.db`, so a program that copies or deletes a database with those files needs the folder in its list.
- Deleting or moving a symbolic link is a matter of the folder it is in, not of where it leads.
- Printing, `input`, `Process.args`, `Process.exit` and the clock (`Process.now`, `Time`) with the time zones of the system are always given, and so are the program's own files and the modules they import.

A refusal is an error like any other: it stops the program, or the task or request it happened in.

## Recording a run

`khipu --record run.tape main.kp`, or `khipu run --record run.tape`, runs the program as usual and writes to `run.tape` everything it was given and the order its tasks ran in. `khipu replay run.tape` runs it again from that file alone: the same output, the same errors with the same calls and locals, and the same exit status. A failure that happens once in a hundred runs is recorded until it happens, and can then be replayed as often as it takes to understand it, on another computer too.

What is recorded, and given back on replay:

- the program's own source and that of every module it imports, so a replay runs the program as it was, whatever the files hold now;
- what every call to the outside returned, or the error it gave: files, `Process`, `input`, `Http`, databases, Redis, websockets, `Net`;
- the clock and random numbers, wherever the library uses them: `Process.now`, `Time`, `Math.random`, `Auth`, `Jwt`, `Session`, `Limit`, and the times and request numbers in log lines;
- the time zones it looked up, as the files were then;
- the order of every `spawn`, `send`, `receive`, `select`, `close`, `print` and `Log` line across all tasks;
- for a server, each request, which worker answered it, and each websocket message.

A replay touches nothing outside: it writes no file, waits for no `Time.sleep` or timer, sends no request, runs no query and listens on no port, though `Http.serve` still prints its `listening on` line. A server is given the requests it had, one after another without waiting between them.

- The recording is written as the program runs, so one stopped from outside, or by a crash, is complete up to that point. Its replay goes that far, prints `the recording ends here, while the program was still running` and exits with status 0.
- The file holds whatever the program read, passwords and tokens included. It can be read only by the user who made it; look at it before giving it to anyone.
- An existing file is overwritten only when it is itself a recording.
- The lines of `Log.requests` are not printed again, since the server writes them and not the program.
- A program that is recorded is slower where it calls the outside or a channel often, since each of those is a line in the file and they are written one at a time. Computing is as fast as before.
- `khipu test --record tapes` runs each failed test alone again, with its file's setup and its `before` and `after`, up to 20 times or 10 seconds, and records the first run that fails to a file in the folder `tapes`. `khipu replay` with that file runs this one test again. The random calls of a contract are the same every time, so they are not recorded.

## Every way a program stops

`khipu <file.kp>`, `khipu -e <program>`, `khipu -` and `khipu run`:

| How | Exit status | Standard error |
|---|---|---|
| the top level finishes | 0 | nothing; tasks still running are stopped ([When the program ends](08-tasks-and-channels.md#when-the-program-ends)) |
| `Process.exit(n)` | `n`, with numbers below 0 taken as 0 and above 255 as 255 | nothing |
| the file cannot be read | 1 | `could not read <path>: <reason>`, without `error:` |
| the first word is neither a command nor a file, and does not end in `.kp` | 2 | `error: no command or file '<word>'`, with the nearest command when one is close: `did you mean 'test'?` |
| `khipu run` finds no `khipu.json`, or the main file is missing | 1 | `error: <message>` ([Commands](07-modules-and-packages.md#commands)) |
| a lexer, parser, checker or compiler error, in the file or a module it imports | 1 | the error |
| a run-time error, failed contract, failed `assert` or `assert_eq`, or too deep recursion | 1 | the error |
| a deadlock | 1 | `error[K601]: deadlock: every task is waiting on a channel that will never get a value` ([Deadlock](08-tasks-and-channels.md#deadlock)) |
| an error in a spawned task | 1 | the error, with `in a spawned task: ` before the message |
| a failure inside Khipu itself | 1 | the internal panic message |
| standard output is a pipe whose reader has gone, as in `khipu file.kp \| head -1` | 141 | nothing; the program stops at the first line it cannot write. The other commands stop the same way |

`Process.exit` needs a whole number (`Process.exit needs a whole number, got 1.5`). Before exiting it flushes standard output and lets a running web server finish the requests it has, waiting up to 10 seconds. A request or websocket that calls `Process.exit` itself, or through a task it spawned, is not waited for, and its client gets no answer.

So `print("before")` followed by `Process.exit(300)` prints `before` and exits with status 255.

Every other command ends with 0 when all went well, with 1 when a program, a file or the work itself has a mistake, and with 2 when the command line has one: too few or too many words, for which the usage line is printed, or an option the command does not have, such as `khipu fmt has no option '--chekc'; did you mean '--check'?`. Both go to standard error. `--help` after a command prints what it does and ends with 0.

| Command | Exit status |
|---|---|
| `khipu test [files]` | 0 when no test failed, even if some functions have no body yet or a test reached a hole; 1 when any test failed or a random call broke a contract, or a file failed to parse or to run its setup, each counted as one failure; 1 at once when a file cannot be read, or there is nothing to test ([Tests](05-functions-and-contracts.md#tests)) |
| `khipu check [--json] <files>` | checks each file without running it: the lexer, parser, checker and compiler, the stages before the program runs, so a file that reads input or serves never waits. Every type error of a file is printed, in the order they were found, while a run stops at the first, and then every [hole](03-expressions.md#holes); after an error in the syntax or in a struct or enum declaration the rest of the file is not checked. 0 when every file passed, holes or not; 1 when any failed; 1 at once when a file cannot be read. An imported module is read only when its `import` runs, so its errors are found by checking the module's own file |
| `khipu api [file.kp] [name]` | prints the signatures, contracts and examples of the standard library, or of the file, without bodies ([Tooling](../docs/tooling.md#output-for-other-programs)). 0; 1 when the file cannot be read or parsed, or nothing has the name |
| `khipu replay <recording>` | the status the recorded program ended with; 0 when the recording ends before the program did; 1 when the file is not a recording ([Recording a run](#recording-a-run)) |
| `khipu rename`, `move`, `extract` | 0; 1 when nothing is changed, with the reason ([Changing a program by its names](../docs/tooling.md#changing-a-program-by-its-names)) |
| `khipu mcp` | 0 when its input ends ([Serving the commands to other programs](../docs/tooling.md#serving-the-commands-to-other-programs)) |
| `khipu explain [code]` | prints what an [error code](10-error-codes.md) means with a wrong and a right program, or all codes with their titles. 0; 1 for a code that does not exist |
| `khipu fmt [--check] <files>` | 0; 1 when a file cannot be read (at once), cannot be parsed or written, or with `--check` is not formatted |
| `khipu new`, `init`, `add`, `remove`, `install` | 0; 1 on any failure ([Commands](07-modules-and-packages.md#commands)) |
| `khipu build [file.kp] [-o app] [--target khipu]` | makes [one executable file](../docs/tooling.md#one-executable-file). 0; 1 when a file has an error, cannot be read or written, or signing fails, and then nothing is written |
| `khipu watch <file.kp, run, test or check> ...` | runs [again and again](../docs/tooling.md#running-again-when-a-file-changes) until it is stopped with Ctrl-C or a signal, and then 0; 1 when it cannot start |
| `khipu web <file.kp> [-o page.html]` | 0; 1 on a failure |
| `khipu --help`, `--version`, `help [command]` | 0; 2 for a command that does not exist |
| `khipu completions <zsh\|bash\|fish>` | 0; 2 for another shell |
| `khipu` with no file | the interactive [prompt](../docs/tooling.md#the-prompt): an error is printed and the prompt goes on; it ends with status 0 at the end of input, and with status 130 when a second Ctrl-C comes before the program has stopped |
