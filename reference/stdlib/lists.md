# Lists

A list holds items in order, at positions from 0. `push`, `pop`, `insert`, `insert_sorted`, `remove`, `swap`, `fill` and `shuffle` change the list they are called on; every other method leaves it alone and gives a new value. `items[i]` reads or writes one item ([Expressions](../03-expressions.md)).

## len, is_empty

```text
fn list.len<T>(self: list<T>) -> number
fn list.is_empty<T>(self: list<T>) -> bool
```

The number of items, and whether it is 0.

```js
print([4, 5].len(), [].is_empty())
```

```output
2 true
```

## push, pop

```text
fn list.push<T>(self: list<T>, item: T)
fn list.pop<T>(self: list<T>) -> T?
```

`push` adds an item at the end. `pop` takes the last item off and gives it, or gives `none` when the list is empty.

```js
let stack = ["a"]
stack.push("b")
print(stack.pop(), stack.pop(), stack.pop(), stack)
```

```output
b a none []
```

## insert, remove

```text
fn list.insert<T>(self: list<T>, index: number, item: T)
fn list.remove<T>(self: list<T>, index: number) -> T
```

`insert` puts an item at a position and moves the ones from there on up by one; the position may be the length of the list, which adds at the end. `remove` takes the item at a position out and gives it.

```js
let queue = ["b", "c"]
queue.insert(0, "a")
queue.insert(3, "d")
print(queue.remove(1), queue)
```

```output
b ["a", "c", "d"]
```

| Case | Error |
|---|---|
| `insert` below 0 or past the length | `insert index 3 is outside a list of length 2` |
| `remove` where there is no item | `remove index 2 is outside a list of length 2` |
| a position that is not whole | `insert needs a whole number, got 0.5` |

Unlike in `slice`, a negative position does not count from the end.

## swap, fill

```text
fn list.swap<T>(self: list<T>, first: number, second: number)
fn list.fill<T>(self: list<T>, item: T)
```

`swap` exchanges the items at two positions. `fill` puts the same item at every position. Both change the list and give nothing.

```js
let row = ["a", "b", "c"]
row.swap(0, 2)
print(row)
row.fill("-")
print(row)
```

```output
["c", "b", "a"]
["-", "-", "-"]
```

A list or record given to `fill` is one value at every position, not a copy for each. A position that is not there is the error reading it would be, `index 3 is out of range, the length is 3`.

## shuffle, sample, pick

```text
fn list.shuffle<T>(self: list<T>)
fn list.sample<T>(self: list<T>, count: number) -> list<T>
fn list.pick<T>(self: list<T>) -> T?
```

`shuffle` puts the items of the list itself in a random order. The other two leave it alone: `sample` gives a new list of `count` of its items in a random order, each position at most once, or all of them when there are fewer, and `pick` gives one item, or `none` when the list is empty. They use the numbers of [`Math.random`](numbers.md#random-random_int), so they are not for passwords or prizes.

```js
let deck = range(1, 53).map(fn(n: number) -> number { return n })
deck.shuffle()
let hand = deck.sample(5)
print(deck.len(), deck.sorted().first(), hand.len(), hand.unique().len(), deck.contains(deck.pick() ?? 0))
```

```output
52 1 5 5 true
```

| Case | Error |
|---|---|
| a `sample` of fewer than 0 | `sample needs a whole number of 0 or more, got -1` |

## first, last

```text
fn list.first<T>(self: list<T>) -> T?
fn list.last<T>(self: list<T>) -> T?
```

The item at either end, or `none` when the list is empty.

```js
let empty: list<number> = []
print([3, 4, 5].first(), [3, 4, 5].last(), empty.first() ?? 0)
```

```output
3 5 0
```

## contains, index_of, last_index_of

```text
fn list.contains<T>(self: list<T>, item: T) -> bool
fn list.index_of<T>(self: list<T>, item: T) -> number?
fn list.last_index_of<T>(self: list<T>, item: T) -> number?
```

Whether an equal item is in the list, and the position of the first one or of the last one, or `none`. Items are compared with `==`, so lists and records match by what they hold.

```js
let points = [{ x: 1 }, { x: 2 }]
print(points.contains({ x: 2 }), points.index_of({ x: 2 }), points.index_of({ x: 3 }))
```

```output
true 1 none
```

```js
print([3, 1, 3].index_of(3), [3, 1, 3].last_index_of(3))
```

```output
0 2
```

## slice

```text
fn list.slice<T>(self: list<T>, start: number, end: number) -> list<T>
```

A new list of the items from `start` up to but not including `end`. A negative position counts back from the end, a position past either end stops at that end, and when `end` comes before `start` the result is empty.

```js
let items = [1, 2, 3, 4]
print(items.slice(1, 3), items.slice(-2, 99), items.slice(3, 1))
```

```output
[2, 3] [3, 4] []
```

| Case | Error |
|---|---|
| a position that is not whole | `slice needs a whole number, got 0.5` |

## take, drop

```text
fn list.take<T>(self: list<T>, count: number) -> list<T>
fn list.drop<T>(self: list<T>, count: number) -> list<T>
```

A new list of the first `count` items, and a new list of all the others. When there are fewer, `take` gives them all and `drop` gives an empty list.

```js
print([1, 2, 3].take(2), [1, 2, 3].drop(2), [1, 2, 3].take(9), [1, 2, 3].drop(9))
```

```output
[1, 2] [3] [1, 2, 3] []
```

| Case | Error |
|---|---|
| a count below 0 | `take needs a whole number of 0 or more, got -1` |
| a count that is not whole | `take needs a whole number, got 0.5` |

## chunks, windows

```text
fn list.chunks<T>(self: list<T>, size: number) -> list<list<T>>
fn list.windows<T>(self: list<T>, size: number) -> list<list<T>>
```

`chunks` cuts the list into pieces of `size` items, the last of which may be shorter. `windows` gives every run of `size` neighbours, each beginning one item after the one before; a list shorter than that has none.

```js
print([1, 2, 3, 4, 5].chunks(2))
let heights = [3, 5, 4, 9]
print(heights.windows(2).map(fn(pair: list<number>) -> number { return pair[1] - pair[0] }))
```

```output
[[1, 2], [3, 4], [5]]
[2, -1, 5]
```

| Case | Error |
|---|---|
| a size below 1 | `chunks needs a whole number of 1 or more, got 0` |
| a size that is not whole | `windows needs a whole number, got 1.5` |

## concat, reversed

```text
fn list.concat<T>(self: list<T>, other: list<T>) -> list<T>
fn list.reversed<T>(self: list<T>) -> list<T>
```

A new list with the items of both, and a new list with the items in the opposite order.

```js
let items = [1, 2]
print(items.concat([3]), items.reversed(), items)
```

```output
[1, 2, 3] [2, 1] [1, 2]
```

## rotate

```text
fn list.rotate<T>(self: list<T>, count: number) -> list<T>
```

A new list with the first `count` items moved to the end. A negative count moves items from the end to the start, and a count past the length goes round again.

```js
print([1, 2, 3, 4].rotate(1), [1, 2, 3, 4].rotate(-1), [1, 2, 3, 4].rotate(6))
```

```output
[2, 3, 4, 1] [4, 1, 2, 3] [3, 4, 1, 2]
```

## unique

```text
fn list.unique<T>(self: list<T>) -> list<T>
```

A new list with each item once, where it was first. Items are compared with `==`, each with all that are kept, so the time grows with the square of how many different ones there are.

```js
print([3, 1, 3, 2, 1].unique(), [{ x: 1 }, { x: 1 }].unique())
```

```output
[3, 1, 2] [{x: 1}]
```

## flat

```text
fn list.flat<T>(self: list<list<T>>) -> list<T>
```

One list of the items of all the lists in this one. It opens one level: a list inside those stays a list.

```js
print([[1, 2], [], [3]].flat(), [[[1], [2]], [[3]]].flat())
```

```output
[1, 2, 3] [[1], [2], [3]]
```

## repeat

```text
fn list.repeat<T>(self: list<T>, count: number) -> list<T>
```

A new list with the items that many times over, which is also the short way to make a list of a given length. A list or record in it is the same value each time, not a copy, so a grid needs `range(3).map(fn(_: number) -> list<number> { return [0].repeat(3) })`.

```js
print([0].repeat(5), ["a", "b"].repeat(2))
```

```output
[0, 0, 0, 0, 0] ["a", "b", "a", "b"]
```

| Case | Error |
|---|---|
| a count below 0 | `repeat needs a count of 0 or more, got -1` |
| a count that is not whole | `repeat needs a whole number, got 1.5` |
| a result over 100 million items | `repeat would make a list of more than 100 million items` |

## intersperse

```text
fn list.intersperse<T>(self: list<T>, between: T) -> list<T>
```

A new list with one more item between every two.

```js
print(["a", "b", "c"].intersperse("-"))
```

```output
["a", "-", "b", "-", "c"]
```

## sorted, sort_by, sorted_desc, sort_by_desc

```text
fn list.sorted<T>(self: list<T>) -> list<T>
fn list.sort_by<T>(self: list<T>, key: fn(T) -> any) -> list<T>
fn list.sorted_desc<T>(self: list<T>) -> list<T>
fn list.sort_by_desc<T>(self: list<T>, key: fn(T) -> any) -> list<T>
```

A new list from smallest to largest. `sorted` compares the items themselves, and `sort_by` the key the function gives for each, which it calls once per item. Strings are compared by code point, so every capital comes before every small letter. Items with equal keys keep the order they had. The two that end in `desc` go from largest to smallest, and there too items with equal keys keep the order they had.

```js
print([10, 9, 2].sorted(), ["b", "a", "C"].sorted(), [2, 10, 9].sorted_desc())
let people = [{ name: "Ada", born: 1815 }, { name: "Alan", born: 1912 }, { name: "Mary", born: 1780 }]
print(people.sort_by(fn(person: record) -> any { return person.born }).map(fn(person: record) -> string { return person.name }))
```

```output
[2, 9, 10] ["C", "a", "b"] [10, 9, 2]
["Mary", "Ada", "Alan"]
```

To sort by several keys, let the function give a list of them: the second counts where the first is equal, and so on. A number is turned around by its sign, so here the highest score comes first and equal scores are in the order of the names:

```js
let scores = [["Mary", 7], ["Alan", 9], ["Ada", 7]]
print(scores.sort_by(fn(entry: list<any>) -> any { return [-entry[1], entry[0]] }))
```

```output
[["Alan", 9], ["Ada", 7], ["Mary", 7]]
```

| Case | Error |
|---|---|
| items or keys that are neither all numbers, all strings, nor all lists of these with the same type at each position | `can only sort numbers or strings, got number and string` |

## is_sorted, binary_search, insert_sorted

```text
fn list.is_sorted<T>(self: list<T>) -> bool
fn list.binary_search<T>(self: list<T>, item: T) -> number?
fn list.insert_sorted<T>(self: list<T>, item: T)
```

`is_sorted` says whether the items are in the order `sorted` would give. The other two need a list that is: `binary_search` finds the position of the first equal item or `none`, looking at about 20 items of a million, where `index_of` looks at them all, and `insert_sorted` puts an item in its place, after those equal to it. On a list that is not in order they give a wrong answer, not an error.

```js
let scores = [12, 40, 40, 77]
print(scores.is_sorted(), scores.binary_search(40), scores.binary_search(50))
scores.insert_sorted(50)
print(scores)
```

```output
true 1 none
[12, 40, 40, 50, 77]
```

## join

```text
fn list.join<T>(self: list<T>, separator: string) -> string
```

One string of all the items with the separator between them. Items that are not strings are written as `print` writes them.

```js
print(["a", "b"].join(", "), [1, 2, 3].join("+"))
```

```output
a, b 1+2+3
```

## sum, min, max

```text
fn list.sum(self: list<number>) -> number
fn list.min(self: list<number>) -> number?
fn list.max(self: list<number>) -> number?
```

The total, the smallest and the largest of a list of numbers. An empty list has the sum 0, and `none` as its `min` and `max`.

```js
let empty: list<number> = []
print([3, 1, 2].sum(), [3, 1, 2].min(), [3, 1, 2].max())
print(empty.sum(), empty.min())
```

```output
6 1 3
0 none
```

| Case | Error |
|---|---|
| a list of another type | `list.sum needs a list<number>, got list<string>` |
| an item that turns out not to be a number | `sum needs a number, got string` |

## min_by, max_by, sum_by

```text
fn list.min_by<T>(self: list<T>, key: fn(T) -> any) -> T?
fn list.max_by<T>(self: list<T>, key: fn(T) -> any) -> T?
fn list.sum_by<T>(self: list<T>, amount: fn(T) -> number) -> number
```

The item with the smallest or the largest key, and the total of what the function gives for each item. Keys are compared as in [`sort_by`](#sorted-sort_by-sorted_desc-sort_by_desc). Of several items with the same key the first is given, and `none` for an empty list.

```js
let words = ["fig", "apple", "pear", "grape"]
fn size(word: string) -> number {
    return word.len()
}

print(words.min_by(size), words.max_by(size), words.sum_by(size))
```

```output
fig apple 17
```

## product, average, median

```text
fn list.product(self: list<number>) -> number
fn list.average(self: list<number>) -> number?
fn list.median(self: list<number>) -> number?
```

All numbers multiplied with each other, their sum divided by how many there are, and the one in the middle once they are in order. With an even count `median` is halfway between the two in the middle. An empty list has the product 1, and `none` as its average and median.

```js
print([2, 3, 4].product(), [1, 2, 6].average(), [9, 1, 2].median(), [9, 1, 2, 4].median())
```

```output
24 3 2 3
```

## map

```text
fn list.map<T, U>(self: list<T>, f: fn(T) -> U) -> list<U>
```

A new list of what the function gives for each item.

```js
print([1, 2, 3].map(fn(n: number) -> number { return n * n }))
```

```output
[1, 4, 9]
```

## flat_map

```text
fn list.flat_map<T, U>(self: list<T>, f: fn(T) -> list<U>) -> list<U>
```

Like `map` for a function that gives a list, with all those lists joined into one. A function that gives an empty list for an item leaves it out.

```js
print(["a b", "", "c"].flat_map(fn(line: string) -> list<string> { return line.split(" ") }))
```

```output
["a", "b", "", "c"]
```

## zip, zip_with

```text
fn list.zip<T, U>(self: list<T>, other: list<U>) -> list<list<any>>
fn list.zip_with<T, U, V>(self: list<T>, other: list<U>, f: fn(T, U) -> V) -> list<V>
```

`zip` gives a list of pairs, the first item of both lists, the second of both, and so on. `zip_with` calls the function with each pair and gives the results, which keeps the types the items have. Both stop at the end of the shorter list.

```js
print(["Ada", "Alan"].zip([1815, 1912, 1906]))
let prices = [2, 5]
let amounts = [10, 3]
print(prices.zip_with(amounts, fn(price: number, amount: number) -> number { return price * amount }).sum())
```

```output
[["Ada", 1815], ["Alan", 1912]]
35
```

## enumerate

```text
fn list.enumerate<T>(self: list<T>) -> list<list<any>>
```

A list of pairs, each item's position and the item.

```js
for pair in ["gold", "silver"].enumerate() {
    print(pair[0] + 1, pair[1])
}
```

```output
1 gold
2 silver
```

## filter

```text
fn list.filter<T>(self: list<T>, keep: fn(T) -> bool) -> list<T>
```

A new list of the items for which the function gives `true`.

```js
print([5, 12, 8, 20].filter(fn(n: number) -> bool { return n > 7 }))
```

```output
[12, 8, 20]
```

## take_while, drop_while

```text
fn list.take_while<T>(self: list<T>, test: fn(T) -> bool) -> list<T>
fn list.drop_while<T>(self: list<T>, test: fn(T) -> bool) -> list<T>
```

The items before the first one for which the function gives `false`, and the items from that one on. Later items are not tested, so an item that would pass can be in the second list.

```js
fn small(n: number) -> bool {
    return n < 5
}

print([1, 2, 9, 1].take_while(small), [1, 2, 9, 1].drop_while(small))
```

```output
[1, 2] [9, 1]
```

## partition

```text
fn list.partition<T>(self: list<T>, test: fn(T) -> bool) -> list<list<T>>
```

A list of two lists: the items for which the function gives `true`, then the others, both in the order they had.

```js
let split = [5, 12, 8, 20].partition(fn(n: number) -> bool { return n > 7 })
print(split[0], split[1])
```

```output
[12, 8, 20] [5]
```

## reduce

```text
fn list.reduce<T, A>(self: list<T>, start: A, f: fn(A, T) -> A) -> A
```

Goes through the list with a running value: it begins as `start`, and the function gets it with each item and gives the next one. The last is the result, so an empty list gives `start`.

```js
print([2, 3, 4].reduce(1, fn(product: number, n: number) -> number { return product * n }))
```

```output
24
```

## scan

```text
fn list.scan<T, A>(self: list<T>, start: A, f: fn(A, T) -> A) -> list<A>
```

Like `reduce`, with the running value after each item in a list. The result is as long as the list, and its last item is what `reduce` gives.

```js
print([100, -30, 50].scan(0, fn(balance: number, change: number) -> number { return balance + change }))
```

```output
[100, 70, 120]
```

## each

```text
fn list.each<T>(self: list<T>, f: fn(T) -> any)
```

Calls the function with each item, in order, for what it does; what it gives is dropped. It is the end of a chain of calls where a `for` loop would need a name for the list.

```js
["b", "a"].sorted().each(fn(name: string) -> any { print(name) })
```

```output
a
b
```

## find, find_index

```text
fn list.find<T>(self: list<T>, matches: fn(T) -> bool) -> T?
fn list.find_index<T>(self: list<T>, matches: fn(T) -> bool) -> number?
```

The first item for which the function gives `true`, and its position, or `none`. Later items are not looked at.

```js
print([5, 12, 8].find(fn(n: number) -> bool { return n > 7 }), [5].find(fn(n: number) -> bool { return n > 7 }))
```

```output
12 none
```

```js
print(["a", "bb"].find_index(fn(s: string) -> bool { return s.len() == 2 }))
```

```output
1
```

## any, all, none_of, count

```text
fn list.any<T>(self: list<T>, test: fn(T) -> bool) -> bool
fn list.all<T>(self: list<T>, test: fn(T) -> bool) -> bool
fn list.none_of<T>(self: list<T>, test: fn(T) -> bool) -> bool
fn list.count<T>(self: list<T>, test: fn(T) -> bool) -> number
```

Whether the function gives `true` for at least one item, for every item or for no item, and for how many. The first three stop at the item that settles it. For an empty list `any` is `false`, `all` and `none_of` are `true` and `count` is 0.

```js
fn even(n: number) -> bool {
    return n % 2 == 0
}

let empty: list<number> = []
print([1, 2, 4].any(even), [1, 2, 4].all(even), [1, 2, 4].count(even), empty.all(even))
print([1, 3].none_of(even))
```

```output
true false 2 true
true
```

## count_by, group_by

```text
fn list.count_by<T, K>(self: list<T>, key: fn(T) -> K) -> map<K, number>
fn list.group_by<T, K>(self: list<T>, key: fn(T) -> K) -> map<K, list<T>>
```

`key` gives each item a key, and the result is a [map](maps.md) from every key to how many items have it, or to a list of those items. The keys stand in the order they first came up.

```js
let words = ["fig", "pear", "nut", "plum"]
print(words.count_by(fn(word) { return word[0] }))
print(words.group_by(fn(word) { return word.len() }))
```

```output
["f": 1, "p": 2, "n": 1]
[3: ["fig", "nut"], 4: ["pear", "plum"]]
```

## to_map, to_set

```text
fn list.to_map<T, K, V>(self: list<T>, key: fn(T) -> K, value: fn(T) -> V) -> map<K, V>
fn list.to_set<T>(self: list<T>) -> set<T>
```

`to_map` makes a map with a key and a value worked out from each item; where two items give the same key the later one counts. `to_set` is the same as `Set.from`.

```js
let people = [{ id: 7, name: "ann" }, { id: 9, name: "bo" }]
let names = people.to_map(fn(p) { return p.id }, fn(p) { return p.name })
print(names[9], [1, 2, 1].to_set())
```

```output
bo Set.from([1, 2])
```

What can be a key, and the error for what cannot, is under [Keys](maps.md#keys).

## When the function given is wrong

A function of the wrong type is found before the program runs:

```js
print([1, 2].filter(fn(n: number) -> number { return n }))
```

```error
error[K302]: argument 1 of 'list.filter' should be fn(number) -> bool, got fn(number) -> number
 --> main.kp:1
  |
1 | print([1, 2].filter(fn(n: number) -> number { return n }))
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

An error inside the function stops the program like any other. The list may be changed by the function while a method goes through it, and items pushed that way are visited too, so a function that pushes to its own list on every call never finishes.
