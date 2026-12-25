# The Standard Library Reference

Every function the language comes with, a page for each part of the library. An entry has the signature as `khipu api` prints it, what the function gives, a program that uses it, and what it does with a value it cannot use. [Chapter 11 of the book](../../book/11-standard-library.md) teaches the same library in reading order; these pages are for looking one thing up.

| Page | Holds |
|---|---|
| [Built-in functions](builtins.md) | `print`, `len`, `push`, `range`, `assert`, `assert_eq`, `assert_snapshot` |
| [Strings](strings.md) | the methods of `string` |
| [Lists](lists.md) | the methods of `list` |
| [Maps](maps.md) | `Map` and the methods of `map` |
| [Sets](sets.md) | `Set` and the methods of `set` |
| [Records](records.md) | `keys`, `values`, `entries` and what else works on a record |
| [Numbers](numbers.md) | the methods of `number` and `bool`, `Math` and `Number` |
| [Decimal](decimal.md) | `Decimal`, exact amounts for money |
| [BigInt](bigint.md) | `BigInt`, whole numbers of any size |
| [Random](random.md) | `Random`, random numbers from a seed |
| [Bytes](bytes.md) | `bytes(values)` and the methods of `bytes` |
| [Tasks and channels](channels.md) | `spawn`, `channel`, `send`, `receive`, `close` |
| [Files](file.md) | `File`, `FileInfo` |
| [Paths](path.md) | `Path` |
| [Process](process.md) | `Process` and `input` |
| [Time](time.md) | `Time` |
| [Json](json.md) | `Json` |
| [Hash](hash.md) | `Hash` |
| [Base64 and Hex](encoding.md) | `Base64`, `Hex` |
| [Url](url.md) | `Url` |
| [Uuid](uuid.md) | `Uuid` |
| [Csv](csv.md) | `Csv` |
| [Http](http.md) | `Http`, `HttpClient`, `Request`, `Response`, `Route`, `match_path`, `Html` |
| [Net](net.md) | `Net`, `Connection`, `Listener`, `Udp` |
| [Mail](mail.md) | `Mail`, `Smtp` |
| [Databases](database.md) | `Database`, `Postgres`, `Mysql`, `Sqlite`, `Migrate` |
| [Redis](redis.md) | `Redis` |
| [Log](log.md) | `Log` |
| [Metrics](metrics.md) | `Metrics` |
| [Cookies and sessions](session.md) | `Cookie`, `Session` |
| [Auth and Jwt](auth.md) | `Auth`, `Jwt` |
| [Rate limits](limit.md) | `Limit` |
| [Regular expressions](regex.md) | `Regex`, `Match` |

`khipu api` prints all of the signatures in a terminal, and `khipu api main.kp` those of a file. `scripts/check-docs.py` compares these pages with it, so a function missing here, or one that has since changed, fails the build.

## Reading a signature

```text
fn string.split(self: string, separator: string) -> list<string>
fn File.read(path: string) -> string uses File
fn Database.query(self, sql: string, params: list) -> list<record> uses Database
```

When the first parameter is `self` the function is a method, called on a value: `"a,b".split(",")`, or `db.query("select 1", [])` on what `Sqlite.connect` gave. Without it, it is called on the name before the dot: `File.read("notes.txt")`. A `?` after a type means the value may be `none`. A signature that ends in `uses File` belongs to a function that reaches outside the program, and names what it reaches; see [Functions and contracts](../05-functions-and-contracts.md) for what that asks of a function that calls it.

## Values of the wrong type

An argument of the wrong type is found before the program runs:

```js
print("a,b".split(1))
```

```error
error[K302]: argument 1 of 'string.split' should be string, got number
 --> main.kp:1
  |
1 | print("a,b".split(1))
  | ^^^^^^^^^^^^^^^^^^^^^
```

When the checker cannot know the type, because the value is `any`, the function finds out when it is called:

```js
let separator: any = 1
print("a,b".split(separator))
```

```error
error[K402]: split needs a string, got number
 --> main.kp:2
  |
2 | print("a,b".split(separator))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Every function behaves this way, so the pages do not repeat it. Their tables hold the other errors: a value of the right type that the function cannot use, and what can go wrong outside the program. An error stops the program, or the task or request it happened in; Khipu has no way to catch one ([Errors](../09-errors.md)). Where a failure is an ordinary answer, such as a key that is not there, the function gives `none` or `false` instead, and its entry says so.

## In the browser

A page made by `khipu web`, and the playground, have no files, network or processes. There `File` stops with `files are not available here`, and most of the rest with a message like `Process.exit is not available in the playground`, both under the code [K802](../10-error-codes.md).
