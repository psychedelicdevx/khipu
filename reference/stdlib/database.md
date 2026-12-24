# Databases

`Postgres.connect`, `Mysql.connect` and `Sqlite.connect` all give a `Database`, and its functions are the same for the three. The examples use SQLite in memory, which needs no server. How columns and parameters become Khipu values and back, and how connections are shared, is in [chapter 11 of the book](../../book/11-standard-library.md#postgres).

## Postgres.connect

```text
fn Postgres.connect(url: string) -> Database uses Database
```

A database at a URL like `postgres://user:password@host:5432/name`. It does not connect yet: the first query does, so a wrong password or a server that is down shows up there. After a `?` the URL can have `sslmode=disable`, to connect without TLS, and `sslrootcert=/path/to/root.crt`, to trust that authority.

```js
let url = Process.env("DATABASE_URL")
if url != none {
    let db = Postgres.connect(url ?? "")
    print(db.one("select 1 + 1 as two", []).two)
}
```

| Case | Error |
|---|---|
| a URL for something else | `a database URL should start with postgres://, got 'mysql'` |
| no user in it | `the database URL has no user name` |
| a parameter it does not know | `the database URL has a parameter 'foo' that khipu does not know; it knows sslmode and sslrootcert` |
| no server there, at the first query | `cannot reach the database at localhost:5432/shop: Connection refused (os error 61)` |
| a server without TLS | `the database at localhost:5432/shop does not accept TLS; add sslmode=disable to the URL to connect without it` |
| a server that asks for the password in another way than SCRAM-SHA-256 | an error that says which way, and that `khipu signs in only with SCRAM-SHA-256` |

## Mysql.connect

```text
fn Mysql.connect(url: string) -> Database uses Database
```

A MySQL or MariaDB database at a URL like `mysql://user:password@host:3306/name`; `mariadb://` means the same. The URL takes `sslmode` and `sslrootcert` as the one for Postgres does. Khipu signs in with `caching_sha2_password`, the default since MySQL 8, or `mysql_native_password`, the default of MariaDB. A server that has made its own certificate, as MySQL does when it is installed, does not pass the check of `sslrootcert`, so a server on the same machine is most easily reached with `sslmode=disable`. The password is then encrypted with a key the server sends, but nobody can tell whose key it is: use that only where nobody can sit between the program and the server.

```js
let url = Process.env("MYSQL_URL")
if url != none {
    let db = Mysql.connect(url ?? "")
    print(db.one("select $1 + 1 as two", [1]).two)
}
```

| Column | Value |
|---|---|
| `tinyint` to `bigint`, `year`, `float`, `double`, `decimal`, `bit` | a number |
| `boolean`, which is `tinyint(1)` | a bool |
| `char`, `varchar`, the `text` types, `enum`, `set` | a string |
| `binary`, `varbinary`, the `blob` types | bytes |
| `date`, `datetime`, `timestamp`, `time` | their text, such as `2026-12-06 19:22:33.5` |
| `json` | parsed, in MySQL; MariaDB keeps it as text, for `Json.parse` |
| `NULL` | `none` |

A list or a record goes in as JSON text. MySQL has no `returning`; inside a [transaction](#transaction), `select last_insert_id() as id` gives the number of the row just inserted.

| Case | Error |
|---|---|
| a URL for something else | `a database URL should start with mysql://, got 'postgres'` |
| a wrong password, at the first query | `mysql error 1045: Access denied for user 'ada'@'localhost' (using password: YES)` |
| another way to sign in | `the server asked for the sign-in method client_ed25519, but khipu signs in only with caching_sha2_password and mysql_native_password` |
| a column of a type that is not read | `column 'area' has type 255 (geometry), which khipu does not read; turn it into text in the query, as in cast(area as char)` |
| `create`, `alter` or `drop` inside a transaction, or an error at which MySQL gives it up, at the next statement | `the transaction had already ended: MySQL ends one at some errors, such as a deadlock, and at a statement such as create, alter or drop` |

## Sqlite.connect

```text
fn Sqlite.connect(path: string) -> Database uses Database
```

The database in a file, which is created if it is not there, or with `":memory:"` a new and empty one in memory. The file is opened at the first query.

```js
let db = Sqlite.connect("shop.db")
db.execute("create table items (name text)", [])
print(File.exists("shop.db"))
```

```output
true
```

| Case | Error |
|---|---|
| an empty path, or a `file:` URI | `'path' should be a file path or :memory:, got ''` |
| a file that cannot be opened, at the first query | `could not open the database at no/such/shop.db: unable to open database file` |

## query

```text
fn Database.query(self, sql: string, params: list) -> list<record> uses Database
```

Runs a statement and gives its rows, each a record with a field for every column. No rows give an empty list. Values are written `$1`, `$2` in the SQL and given in the list; never put a value into the SQL text itself, since whoever chose the value then writes part of the statement.

```js
let db = Sqlite.connect(":memory:")
db.execute("create table items (name text, price real)", [])
db.execute("insert into items values ($1, $2), ($3, $4)", ["tea", 3, "coffee", 4.5])
print(db.query("select name, price from items where price > $1", [1]))
print(db.query("select name from items where name = $1", ["' or 1=1 --"]))
```

```output
[{name: "tea", price: 3}, {name: "coffee", price: 4.5}]
[]
```

| Case | Error |
|---|---|
| a mistake in the SQL, or a rule of a table broken | `sqlite error: `, `postgres error ` or `mysql error ` with its code, and the database's own message, such as `sqlite error: UNIQUE constraint failed: items.name` |
| more or fewer values than parameters | `the query has 1 parameters, got 0` |
| `?` in MySQL | `the query has a ?; parameters are written $1, $2 and so on` |
| `?` or `:name` in SQLite | `the query has no $1; parameters are written $1, $2 and so on` |
| a function or a channel as a value | `parameter $1 is a function, which cannot be sent to the database` |
| a Postgres column of a type that is not read | `column 'area' has type OID 600, which khipu does not read; cast it to text in the query, as in area::text` |
| two statements at once | the database's own error, such as `sqlite error: Multiple statements provided` |
| all 20 connections in use, from a task or inside a transaction | `the pool for localhost:5432/shop already has 20 connections open and all are in use` |
| the same from anywhere else, after waiting 30 seconds for one | the same, and `, and none came free in 30 seconds` |
| another program writing to an SQLite file for over 5 seconds | `sqlite error: database is locked` |

`execute` and `one` stop with the same errors.

## execute

```text
fn Database.execute(self, sql: string, params: list) -> number uses Database
```

Runs a statement and gives the number of rows it inserted, changed or deleted, 0 for one that touches none, such as `create table`.

```js
let db = Sqlite.connect(":memory:")
print(db.execute("create table items (name text)", []))
print(db.execute("insert into items values ('tea'), ('coffee')", []))
print(db.execute("delete from items where name = $1", ["juice"]))
```

```output
0
2
0
```

## one

```text
fn Database.one(self, sql: string, params: list) -> record uses Database
```

The single row a statement gives. It suits a count, or a row that must be there; for one that may be missing, use `query` and `first`.

```js
let db = Sqlite.connect(":memory:")
db.execute("create table items (name text)", [])
print(db.one("select count(*) as items from items", []).items)
print(db.query("select name from items", []).first())
```

```output
0
none
```

| Case | Error |
|---|---|
| no row, or more than one | `one expected exactly one row, got 0` |

## transaction

```text
fn Database.transaction(self, body: fn(Database) -> any) -> any uses Database
```

Runs a function inside a transaction and gives what it returns. The function gets a `Database` of its own, and what it does through that one is kept together: all of it when the function returns, and none of it if anything in the function stops with an error, which then carries on.

```js
let db = Sqlite.connect(":memory:")
db.execute("create table accounts (name text, balance integer)", [])
db.execute("insert into accounts values ('ada', 10), ('bo', 0)", [])
let left = db.transaction(fn(inside: Database) -> any {
    inside.execute("update accounts set balance = balance - 4 where name = 'ada'", [])
    inside.execute("update accounts set balance = balance + 4 where name = 'bo'", [])
    return inside.one("select balance from accounts where name = 'ada'", []).balance
})
print(left)
```

```output
6
```

| Case | Error |
|---|---|
| a transaction inside a transaction | `a transaction cannot start inside another` |
| in SQLite, a statement after a `commit` or `rollback` inside it, or after an error that made SQLite roll it back | `the transaction had already ended: a commit or rollback ran inside it, or SQLite rolled it back after an error` |
| the `Database` it was given, used after it ended | `this transaction has already finished` |
| the same, from a task while the function is using it | `this transaction is in use by another task` |
| the outer `Database` of a memory database, used inside | `a memory database has one connection and a transaction or another task is using it` |

With Postgres, MySQL or an SQLite file, the outer `Database` works inside the function, but on another connection: it does not see the changes, and they are not undone together.

## close

```text
fn Database.close(self) uses Database
```

Closes the connections not in use. A later query opens new ones, so it is safe to call at any time and more than once. A memory database is gone after it, and a later query finds an empty one.

```js
let db = Sqlite.connect(":memory:")
db.execute("create table items (name text)", [])
db.close()
print(db.query("select name from sqlite_master", []))
```

```output
[]
```
