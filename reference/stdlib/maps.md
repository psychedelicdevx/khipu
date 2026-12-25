# Maps

A map holds a value for each of its keys, for keys that are not known when the program is written. Finding, adding and removing one takes the same time however large the map is. It keeps the order its keys were added in.

A map is written in brackets, with a `:` between key and value; `[:]` is an empty one. Its type is `map<K, V>`, and `map` alone is `map<any, any>`. `m[key]` reads a value and `m[key] = value` puts one in, for a new key as well as for a known one.

```js
let ages = ["ann": 31, "bo": 25]
ages["cy"] = 40
ages["bo"] = 26
print(ages["bo"], ages)
```

```output
26 ["ann": 31, "bo": 26, "cy": 40]
```

Reading a key that is not there is an error. [`get`](#get-get_or) is for a key that may be missing.

```js
let ages = ["ann": 31]
print(ages["bo"])
```

```error
error[K401]: the map has no key "bo"
 --> main.kp:2
  |
2 | print(ages["bo"])
  | ^^^^^^^^^^^^^^^^^
```

A map is not a [record](records.md). A record has the fields it was written with, each read by name as `person.name`; a map has any number of keys of one type, which come and go.

## Keys

A key is a number, a string, a bool or an enum variant. Keys are the same when they are equal with `==`, so `0` and `-0` are one key, and two variants are one key when they hold equal values. Lists, records, maps and structs can change after they were put in, so they cannot be keys. A key made of several values is an enum variant that holds them:

```js
enum Cell {
    At(number, number)
}

let board = [Cell.At(0, 0): "rook", Cell.At(0, 1): "knight"]
print(board[Cell.At(0, 1)], board.get(Cell.At(5, 5)))
```

```output
knight none
```

| Case | Error |
|---|---|
| any other value as a key | `a key must be a number, a string, a bool or an enum variant, got list` |
| `NaN` as a key | `NaN cannot be a key, since it is not equal to itself` |
| a key of the wrong type, before the program runs | `a key of this map must be string, got number` |
| a variant that holds variants more than 200 deep | `cannot use values nested more than 200 levels deep as a key` |

### Keys that come from outside

A server may use what a request holds as keys, such as names from a form or the fields of a JSON body. Someone who knows how a map finds its keys could choose thousands that all lead to the same place, and each one more would take longer than the last. Khipu mixes a secret into where a key goes. It is drawn anew each time the program starts and is never shown, so such keys cannot be worked out in advance. Sets have the same protection.

The secret changes nothing a program can see. The order of a map is the order its keys were added in, and a [recorded run](../09-errors.md) replays the same way with another secret. What it does not limit is how many keys there are: a server that keeps them between requests has to stop at some number itself.

## Loops, equality and copies

`for key in m` goes over the keys in their order. It goes over the keys there were when the loop began, so the body can add and remove as it likes: a key added is not visited, and one removed before its turn still is.

```js
let stock = ["tea": 0, "milk": 4, "salt": 0]
for name in stock {
    if stock[name] == 0 {
        stock.remove(name)
    }
}
print(stock)
```

```output
["milk": 4]
```

Giving a known key a new value keeps its place. A key that is removed and added again goes to the end.

Two maps are equal when they have the same keys with equal values, in any order. A map is shared like a list: a second name for it is the same map, and [`copy`](#copy-merge) makes another. Sent to a task it is copied.

[`Json.stringify`](json.md) writes a map with string keys as an object, in the order of the map. `Json.parse` gives records; `Map.from` makes a map of one.

## Map.new, Map.from

```text
fn Map.new<K, V>() -> map<K, V>
fn Map.from<K, V>(entries: any) -> map<K, V>
```

`new` gives an empty map, the same as `[:]`. `from` makes a map of a list of `[key, value]` pairs or of the fields of a record. When a key is there twice the later value counts. The types are those of the name the map is given to; without one they are `any`.

```js
let prices: map<string, number> = Map.from(Json.parse("{\"tea\": 3, \"coffee\": 4}"))
let names: map<number, string> = Map.from([[1, "one"], [2, "two"]])
print(prices["tea"], names)
```

```output
3 [1: "one", 2: "two"]
```

| Case | Error |
|---|---|
| neither a list, a record nor a map | `Map.from needs a list of pairs, a record or a map, got number` |
| an item that is not a pair | `Map.from needs pairs like [key, value], got a list of 1 at index 0` |

## len, is_empty

```text
fn map.len<K, V>(self: map<K, V>) -> number
fn map.is_empty<K, V>(self: map<K, V>) -> bool
```

The number of keys, and whether it is 0.

```js
print(["a": 1, "b": 2].len(), [:].is_empty())
```

```output
2 true
```

## has

```text
fn map.has<K, V>(self: map<K, V>, key: K) -> bool
```

Whether the key is there, also when its value is `none`.

```js
let seats: map<string, string?> = ["1A": "ann", "1B": none]
print(seats.has("1B"), seats.has("1C"))
```

```output
true false
```

## get, get_or

```text
fn map.get<K, V>(self: map<K, V>, key: K) -> V?
fn map.get_or<K, V>(self: map<K, V>, key: K, default: V) -> V
```

The value of a key. When the key is not there, `get` gives `none` and `get_or` gives the second argument. Neither changes the map.

```js
let ages = ["ann": 31]
print(ages.get("ann"), ages.get("bo"), ages.get_or("bo", 18), ages.len())
```

```output
31 none 18 1
```

## update

```text
fn map.update<K, V>(self: map<K, V>, key: K, default: V, change: fn(V) -> V)
```

Gives the key what `change` makes of its value, or of `default` when the key is new.

```js
let groups: map<number, list<string>> = [:]
for word in ["fig", "pear", "nut"] {
    groups.update(word.len(), [], fn(words) { return words.concat([word]) })
}
print(groups)
```

```output
[3: ["fig", "nut"], 4: ["pear"]]
```

## remove, clear

```text
fn map.remove<K, V>(self: map<K, V>, key: K) -> V?
fn map.clear<K, V>(self: map<K, V>)
```

`remove` takes a key out and gives the value it had, or `none` when it was not there. `clear` takes out every key.

```js
let ages = ["ann": 31, "bo": 25]
print(ages.remove("ann"), ages.remove("ann"), ages)
ages.clear()
print(ages)
```

```output
31 none ["bo": 25]
[:]
```

## keys, values, entries

```text
fn map.keys<K, V>(self: map<K, V>) -> list<K>
fn map.values<K, V>(self: map<K, V>) -> list<V>
fn map.entries<K, V>(self: map<K, V>) -> list<list>
```

New lists of the keys, of the values and of `[key, value]` pairs, each in the order of the map. `Map.from(m.entries())` equals `m`.

```js
let votes = ["pear": 2, "fig": 5]
print(votes.keys(), votes.values().sum())
let by_votes = votes.entries().sort_by(fn(entry) { return entry[1] })
print(by_votes)
```

```output
["pear", "fig"] 7
[["pear", 2], ["fig", 5]]
```

## copy, merge

```text
fn map.copy<K, V>(self: map<K, V>) -> map<K, V>
fn map.merge<K, V>(self: map<K, V>, other: map<K, V>) -> map<K, V>
```

A new map with the same entries, and a new map with the entries of both. Where both have a key, `other` counts. The values themselves are shared, not copied.

```js
let usual = ["color": "blue", "size": "m"]
print(usual.merge(["size": "l", "fit": "slim"]), usual)
```

```output
["color": "blue", "size": "l", "fit": "slim"] ["color": "blue", "size": "m"]
```
