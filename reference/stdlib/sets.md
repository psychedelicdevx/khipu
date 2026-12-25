# Sets

A set holds each of its items once. Asking whether an item is there, adding and removing one take the same time however large the set is. It keeps the order its items were added in. Its type is `set<T>`, and `set` alone is `set<any>`.

The items are what [the keys of a map](maps.md#keys) can be: numbers, strings, bools and enum variants. The errors for other values are the same.

```js
let seen: set<string> = Set.new()
for word in ["fig", "pear", "fig"] {
    if !seen.add(word) {
        print(word, "again")
    }
}
print(seen.len(), seen)
```

```output
fig again
2 Set.from(["fig", "pear"])
```

`for item in s` goes over the items there were when the loop began, so the body can add and remove. Two sets are equal when they hold the same items, in any order. A set is shared like a list, and copied when it is sent to a task. `Json.stringify` writes it as an array. A set has no positions; `to_list` gives a list that has.

## Set.new, Set.from

```text
fn Set.new<T>() -> set<T>
fn Set.from<T>(items: list<T>) -> set<T>
```

An empty set, and a set of the items of a list.

```js
print(Set.new(), Set.from([3, 1, 3]))
```

```output
Set.from([]) Set.from([3, 1])
```

## len, is_empty

```text
fn set.len<T>(self: set<T>) -> number
fn set.is_empty<T>(self: set<T>) -> bool
```

The number of items, and whether it is 0.

```js
print(Set.from([1, 1, 2]).len(), Set.new().is_empty())
```

```output
2 true
```

## has

```text
fn set.has<T>(self: set<T>, item: T) -> bool
```

Whether the item is in the set.

```js
let vowels = Set.from("aeiou".chars())
print("banana".chars().count(fn(c) { return vowels.has(c) }))
```

```output
3
```

## add, remove, clear

```text
fn set.add<T>(self: set<T>, item: T) -> bool
fn set.remove<T>(self: set<T>, item: T) -> bool
fn set.clear<T>(self: set<T>)
```

`add` puts an item in and says whether it was new. `remove` takes one out and says whether it was there. `clear` takes out every item.

```js
let s = Set.from([1, 2])
print(s.add(3), s.add(3), s.remove(1), s.remove(1), s)
```

```output
true false true false Set.from([2, 3])
```

## union, intersect, minus

```text
fn set.union<T>(self: set<T>, other: set<T>) -> set<T>
fn set.intersect<T>(self: set<T>, other: set<T>) -> set<T>
fn set.minus<T>(self: set<T>, other: set<T>) -> set<T>
```

New sets: the items in either, those in both, and those of the first that are not in the second. The order is that of the first set, then that of the second.

```js
let mine = Set.from(["tea", "milk", "salt"])
let yours = Set.from(["salt", "rice"])
print(mine.union(yours))
print(mine.intersect(yours), mine.minus(yours))
```

```output
Set.from(["tea", "milk", "salt", "rice"])
Set.from(["salt"]) Set.from(["tea", "milk"])
```

## is_subset

```text
fn set.is_subset<T>(self: set<T>, other: set<T>) -> bool
```

Whether every item is also in the other set. An empty set is a subset of any.

```js
let needed = Set.from(["read", "write"])
print(needed.is_subset(Set.from(["read"])), needed.is_subset(Set.from(["write", "read", "own"])))
```

```output
false true
```

## copy, to_list

```text
fn set.copy<T>(self: set<T>) -> set<T>
fn set.to_list<T>(self: set<T>) -> list<T>
```

Another set with the same items, and a list of them in their order.

```js
let s = Set.from([3, 1, 2])
print(s.to_list().sorted(), s.copy() == s)
```

```output
[1, 2, 3] true
```
