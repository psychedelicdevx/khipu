# Redis

`Redis.connect` gives a client whose methods are named after the commands they send. Everything here is `uses Redis`. The examples run only when `REDIS_URL` is set, so what they print is shown as it was seen with Redis 8 and an empty database.

Values are given as strings, numbers or bytes. Redis stores all of them as text, so they come back as strings: a `set` of `1815` is a `get` of `"1815"`. A string that is not valid UTF-8 comes back as [bytes](bytes.md).

These errors belong to every command, and the sections below do not repeat them:

| Case | Error |
|---|---|
| no server there | `cannot reach Redis at localhost:6379/0: Connection refused (os error 61)` |
| a value that is a list, a record, a bool or `none` | `'value' should be a string or a number, got list` |
| a command for another kind of value than the key holds | `redis error WRONGTYPE: Operation against a key holding the wrong kind of value` |
| a fraction where Redis wants a whole number | `redis error ERR: value is not an integer or out of range` |
| all 20 connections in use, from a task | `the pool for localhost:6379/0 already has 20 connections open and all are in use` |
| the same from anywhere else, after waiting 30 seconds for one | the same, and `, and none came free in 30 seconds` |

## connect

```text
fn Redis.connect(url: string) -> Redis uses Redis
```

A client for a URL like `redis://:password@host:6379/0`, where the number at the end picks the database; `rediss://` connects over TLS. The connection is made by the first command.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    print(cache.command("PING", []))
}
```

```text
PONG
```

| Case | Error |
|---|---|
| a URL for something else | `a Redis URL should start with redis:// or rediss://, got 'http'` |
| a database that is not a number | `'database' should be a whole number, got 'x'` |
| an `@`, `/` or `?` in the password | an error that says to write it as `%40`, `%2F` or `%3F` |
| a wrong password, at the first command | `redis error WRONGPASS: ` and Redis's message |

## get, set, set_for, del, exists

```text
fn Redis.get(self, key: string) -> string? uses Redis
fn Redis.set(self, key: string, value: any) uses Redis
fn Redis.set_for(self, key: string, value: any, seconds: number) uses Redis
fn Redis.del(self, key: string) -> number uses Redis
fn Redis.exists(self, key: string) -> bool uses Redis
```

`get` gives the value of a key, or `none`. `set` stores one until it is deleted, replacing what was there of any kind, and `set_for` stores one for that many seconds. `del` gives the number of keys it deleted, 1 or 0.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    cache.set("born", 1815)
    cache.set_for("greeting", "hello", 60)
    print(cache.get("born"), cache.get("greeting"), cache.get("nothing"))
    print(cache.exists("born"), cache.del("born"), cache.del("born"), cache.exists("born"))
}
```

```text
1815 hello none
true 1 0 false
```

| Case | Error |
|---|---|
| `set_for` with 0 seconds or less | `redis error ERR: invalid expire time in 'set' command` |

## incr

```text
fn Redis.incr(self, key: string) -> number uses Redis
```

Adds one to a number and gives the result. A key that is not there counts as 0. Two programs that call it at once get two different numbers.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    print(cache.incr("visits"), cache.incr("visits"))
}
```

```text
1 2
```

A key that holds something other than a whole number is the `not an integer` error above.

## expire, ttl

```text
fn Redis.expire(self, key: string, seconds: number) -> bool uses Redis
fn Redis.ttl(self, key: string) -> number uses Redis
```

`expire` makes a key disappear after that many seconds, and gives `false` when there is no such key; 0 or less deletes it at once. `ttl` gives the seconds a key has left, -1 for one that stays, and -2 for one that is not there.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    cache.set("code", "9241")
    print(cache.ttl("code"), cache.expire("code", 60), cache.ttl("code"))
    print(cache.expire("nothing", 60), cache.ttl("nothing"))
}
```

```text
-1 true 60
false -2
```

## hget, hset, hgetall, hdel

```text
fn Redis.hget(self, key: string, field: string) -> string? uses Redis
fn Redis.hset(self, key: string, field: string, value: any) -> number uses Redis
fn Redis.hgetall(self, key: string) -> record uses Redis
fn Redis.hdel(self, key: string, field: string) -> number uses Redis
```

A hash keeps several fields under one key. `hset` sets one and gives 1 when the field is new and 0 when it replaced one. `hget` gives one, or `none`. `hgetall` gives them all as a record, `{}` when there is no such key. `hdel` gives the number of fields it deleted.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    print(cache.hset("user:1", "name", "Ada"), cache.hset("user:1", "name", "Ada L."))
    print(cache.hget("user:1", "name"), cache.hget("user:1", "email"), cache.hgetall("user:1"))
    print(cache.hdel("user:1", "name"), cache.hgetall("user:1"))
}
```

```text
1 0
Ada L. none {name: "Ada L."}
1 {}
```

## lpush, rpush, lpop, rpop

```text
fn Redis.lpush(self, key: string, value: any) -> number uses Redis
fn Redis.rpush(self, key: string, value: any) -> number uses Redis
fn Redis.lpop(self, key: string) -> string? uses Redis
fn Redis.rpop(self, key: string) -> string? uses Redis
```

A list under a key, with a left and a right end. The pushes add at one end and give the new length; the pops take from one end, and give `none` when the list is empty. `rpush` with `lpop` makes a queue.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    print(cache.rpush("jobs", "resize"), cache.rpush("jobs", "upload"), cache.lpush("jobs", "urgent"))
    print(cache.lpop("jobs"), cache.rpop("jobs"), cache.lpop("jobs"), cache.lpop("jobs"))
}
```

```text
1 2 3
urgent upload resize none
```

## lrange, llen

```text
fn Redis.lrange(self, key: string, start: number, stop: number) -> list uses Redis
fn Redis.llen(self, key: string) -> number uses Redis
```

`lrange` gives the items from one position to another without taking them. Unlike `slice`, it includes the one at `stop`, and -1 is the last. `llen` gives the length. A key that is not there is an empty list.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    for name in ["a", "b", "c"] {
        cache.rpush("letters", name)
    }
    print(cache.lrange("letters", 0, 1), cache.lrange("letters", 0, -1), cache.llen("letters"), cache.llen("nothing"))
}
```

```text
["a", "b"] ["a", "b", "c"] 3 0
```

## publish, subscribe

```text
fn Redis.publish(self, channel: string, message: any) -> number uses Redis
fn Redis.subscribe(self, channels: list<string>) -> channel uses Redis
```

`subscribe` gives a channel that receives a record for every message published on the Redis channels it names, with the `channel` and the `message`. `publish` sends a message to whoever is subscribed at that moment and gives how many there were; nobody else will ever see it. [`close`](channels.md#close) ends a subscription.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    let news = cache.subscribe(["news"])
    print(cache.publish("news", "open"), cache.publish("sport", "2-1"))
    print(receive(news))
    close(news)
    print(receive(news))
}
```

```text
1 0
{channel: "news", message: "open"}
none
```

| Case | Error |
|---|---|
| no channels named | `'channels' should name at least one channel, got an empty list` |
| `send` on the subscription | `a subscription cannot be sent values; publish on the Redis client` |

## command

```text
fn Redis.command(self, name: string, args: list) -> any uses Redis
```

Any other command. The name may be two words, such as `"CLIENT ID"`. The answer comes back as Redis sent it: a string, a number, `none` or a list.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    print(cache.command("MSET", ["a", 1, "b", 2]), cache.command("MGET", ["a", "b", "c"]))
}
```

```text
OK ["1", "2", none]
```

| Case | Error |
|---|---|
| an empty name | `'name' should be a Redis command, got ''` |
| a command Redis does not have | `redis error ERR: unknown command 'NOPE'` and more from Redis |
| an argument of the wrong type | `'args[1]' should be a string or a number, got list` |

Each call may use another connection, so a command that changes the connection, such as `SELECT`, `MULTI` or `WATCH`, does not hold for the next.

## close

```text
fn Redis.close(self) uses Redis
```

Closes the connections not in use. A later command opens new ones, so it can be called more than once. It does not end subscriptions.

```js
let url = Process.env("REDIS_URL")
if url != none {
    let cache = Redis.connect(url ?? "")
    cache.incr("visits")
    cache.close()
}
```
