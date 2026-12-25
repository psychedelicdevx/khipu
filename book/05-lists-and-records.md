# 5. Lists and records

## Lists

A list is an ordered collection in square brackets. Indexes start at 0, and `len` or `.len()` gives the length:

```js
let primes = [2, 3, 5, 7]
print(primes[0], primes[3], primes.len())
primes[0] = 11
print(primes)
```

```text
2 7 4
[11, 3, 5, 7]
```

Reading past the end is an error, not `undefined`: `index 10 is out of range, the length is 4`. Negative indexes are errors too.

A range inside the brackets takes a part, as a new list. It works on strings too, and a negative position counts from the end:

```js
let primes = [2, 3, 5, 7]
print(primes[1..3], primes[2..], primes[-1..], "khipu"[..3])
```

```text
[3, 5] [5, 7] [7] khi
```

`push` adds to the end. Lists are changed in place, and a variable assigned from another variable is the same list:

```js
let a = [1, 2]
let b = a
push(b, 3)
print(a)
```

```text
[1, 2, 3]
```

Lists can nest, and `for` walks them:

```js
let grid = [[1, 2], [3, 4]]
let total = 0
for row in grid {
    for cell in row {
        total = total + cell
    }
}
print(grid[1][0], total)
```

```text
3 10
```

## Records

A record is a set of named fields. Read with `.name`, or with `["name"]` when the name is in a variable or is not a plain identifier. Change an existing field by assigning to it:

```js
let ada = {
    name: "Ada Lovelace",
    born: 1815,
    known_for: ["the first program"],
}

print(ada.name, ada["born"], ada.known_for[0])
ada.born = 1816
print(ada)
```

```text
Ada Lovelace 1815 the first program
{name: "Ada Lovelace", born: 1816, known_for: ["the first program"]}
```

The fields of a record are fixed when it is created. Reading a field that is not there is an error (`record has no field 'b'`), and so is adding one (`record has no field 'y', fields can only be added when the record is created`). If you need a collection that grows, use a list or a map. `merge(first, second)` makes a new record with the fields of both, and `without(record, names)` one that leaves some out.

`keys` gives the field names, in the order they were written:

```js
let point = { x: 3, y: 4 }
print(keys(point))
for field, value in point {
    print(field, "->", value)
}
```

```text
["x", "y"]
x -> 3
y -> 4
```

## Maps

A map is for names you do not know when you write the program: words in a text, users by id. It is written like a list with a `:` in each entry, `[:]` is an empty one, and `m[key] = value` adds a key or gives it a new value:

```js
let stock: map<string, number> = ["tea": 3, "milk": 1]
stock["salt"] = 7
stock["tea"] = stock["tea"] - 1
print(stock, stock.len())
print(stock.has("rice"), stock.get("rice"), stock.get_or("rice", 0))
```

```text
["tea": 2, "milk": 1, "salt": 7] 3
false none 0
```

`stock["rice"]` would be an error, `the map has no key "rice"`, so use `get` or `get_or` for a key that may be missing. `for` goes over the keys, in the order they were added:

```js
let counts: map<string, number> = [:]
for word in "the cat and the dog and the bird".split(" ") {
    counts[word] = counts.get_or(word, 0) + 1
}
for word in counts {
    if counts[word] > 1 {
        print(word, counts[word])
    }
}
```

```text
the 3
and 2
```

Keys are numbers, strings, bools or enum variants, and finding one takes the same time in a map of ten keys and of a million. `remove` takes a key out, and `keys`, `values` and `entries` give lists.

## Sets

A set is a map without values: it only knows what is in it. `add` says whether the item was new.

```js
let seen: set<string> = Set.new()
for name in ["ann", "bo", "ann"] {
    if !seen.add(name) {
        print(name, "came twice")
    }
}
let invited = Set.from(["ann", "bo", "cy"])
print(invited.minus(seen), seen.is_subset(invited))
```

```text
ann came twice
Set.from(["cy"]) true
```

The [reference](../reference/stdlib/maps.md) has every method of both.

## Equality compares contents

Lists and records are equal when their contents are, however deep. This is not JavaScript, where `[1] == [1]` is false:

```js
print([1, [2, 3]] == [1, [2, 3]])
print({ a: 1 } == { a: 1 }, { a: 1 } == { a: 2 })
```

```text
true
true false
```

## String methods

Strings have methods, and none of them change the string; each gives a new value:

```js
let s = "Hello, World"
print(s.len(), s.upper(), s.lower())
print(s.contains("World"), s.starts_with("He"), s.ends_with("x"))
print(s.split(", "), s.slice(0, 5), s.replace("l", "L"))
print("ab".repeat(3), "  padded ".trim(), "".is_empty())
print("a\nb".lines(), "abc".chars())
```

```text
12 HELLO, WORLD hello, world
true true false
["Hello", "World"] Hello HeLLo, WorLd
ababab padded true
["a", "b"] ["a", "b", "c"]
```

A string is read by position like a list, and a position counts characters, not bytes. A loop over the positions takes time in proportion to the length, whatever the letters are, so a scanner that looks ahead and back can be written this way:

```js
let word = "mañana"
let twice = 0
let i = 0
while i + 2 < len(word) {
    if word[i] == word[i + 2] {
        twice = twice + 1
    }
    i = i + 1
}
print(len(word), word[2], twice)
```

```text
6 ñ 2
```

`index_of` and `to_number` can fail, so they give `none` instead of a magic `-1` or `NaN`:

```js
print("hello".index_of("l"), "hello".index_of("z"))
print("42".to_number(), "forty".to_number())
print(("42".to_number() ?? 0) + 1)
```

```text
2 none
42 none
43
```

The type checker will not let you add to a `number?` without handling the `none` first; the `??` operator gives a fallback (chapter 6).

There are methods for taking a line apart and for writing one that lines up:

```js
let line = "coffee = 12.5"
let sides = line.split_once("=") ?? []
let name = sides[0].trim()
let price = sides[1].to_number() ?? 0
print(name.capitalize().pad_end(12, ".") + price.format(2).pad_start(8, "."))
print("so  many   spaces".words(), "v1.2".strip_prefix("v"), "banana".count("an"))
print("Crème Brûlée!".slug(), "file2".natural_key() == "file02".natural_key())
```

```text
Coffee.........12.50
["so", "many", "spaces"] 1.2 2
creme-brulee true
```

`len` counts code points, and some characters on the screen are several, such as a flag or a letter with a separate accent. `graphemes` gives what a reader would count, and `reversed` keeps them whole. [The reference](../reference/stdlib/strings.md) has all the methods, among them `wrap`, `title`, `is_digit` and `similarity`.

## List methods

Methods that return a changed copy leave the original alone (`sorted`, `reversed`, `concat`, `slice`, `map`, `filter`). Methods that change the list in place are `push`, `pop`, `insert`, `insert_sorted`, `remove`, `swap`, `fill` and `shuffle`.

```js
let l = [3, 1, 2]
print(l.sorted(), l.reversed(), l)
print(l.sum(), l.min(), l.max(), l.len())
print(l.contains(2), l.index_of(2), l.index_of(9))
print(l.join("+"), l.first(), l.last(), [].first())
print(l.slice(0, 2), l.concat([7, 8]))
```

```text
[1, 2, 3] [2, 1, 3] [3, 1, 2]
6 1 3 3
true 2 none
3+1+2 3 2 none
[3, 1] [3, 1, 2, 7, 8]
```

`first`, `last`, `pop`, `min` and `max` give `none` for an empty list. `insert(index, item)` puts an item at a position, `remove(index)` takes one out and returns it, and `pop()` removes and returns the last.

```js
let stack = [1, 2, 3]
print(stack.pop(), stack)
stack.insert(0, 99)
print(stack)
print(stack.remove(1))
print(stack)
```

```text
3 [1, 2]
[99, 1, 2]
1
[99, 2]
```

The ones that take a function are where closures (chapter 4) pay off:

```js
let numbers = [1, 2, 3, 4, 5]
let double = fn(n: number) -> number { return n * 2 }
let is_even = fn(n: number) -> bool { return n % 2 == 0 }
let add = fn(total: number, n: number) -> number { return total + n }

print(numbers.map(double))
print(numbers.filter(is_even))
print(numbers.reduce(0, add))
print(numbers.find(fn(n: number) -> bool { return n > 3 }))
print(numbers.any(is_even), numbers.all(is_even), numbers.count(is_even))
print(["pear", "fig", "apple"].sort_by(fn(s: string) -> number { return s.len() }))
```

```text
[2, 4, 6, 8, 10]
[2, 4]
15
4
true false 2
["fig", "pear", "apple"]
```

`reduce(start, f)` folds the list into one value, `find` gives the first match or `none`, and `sort_by` sorts by whatever the function returns. For these methods, write the types in the function (`n: number`, `-> bool`): they are checked against the list.

Lists can be cut up, joined and paired:

```js
let days = [3, 8, 2, 9, 4, 7, 1]
print(days.take(2), days.drop(5), days.chunks(3))
print(days.partition(fn(n: number) -> bool { return n > 5 }))
print(days.windows(2).count(fn(pair: list<number>) -> bool { return pair[1] > pair[0] }), "days were better than the day before")
print(["a", "b"].zip([1, 2]), [[1, 2], [3]].flat(), [2, 1, 2].unique())
print(days.average(), days.median())
```

```text
[3, 8] [7, 1] [[3, 8, 2], [9, 4, 7], [1]]
[[8, 9, 7], [3, 2, 4, 1]]
3 days were better than the day before
[["a", 1], ["b", 2]] [1, 2, 3] [2, 1]
4.857142857142857 4
```

To sort by one thing and then by another, let the function given to `sort_by` return a list. `sort_by_desc` puts the largest first, and `max_by` gives only that one:

```js
let runs = [["Mary", 52], ["Alan", 47], ["Ada", 52]]
print(runs.sort_by(fn(run: list<any>) -> any { return [run[1], run[0]] }))
print(runs.max_by(fn(run: list<any>) -> any { return run[1] }))
```

```text
[["Alan", 47], ["Ada", 52], ["Mary", 52]]
["Mary", 52]
```

Numbers have methods as well, written with parentheses around a literal: `(9).sqrt()`, `(2.5).round()`, `(7).min(2)`, `(5).clamp(1, 3)`, `(2).pow(10)`, `(5).to_string()`.

## Exercises

1. Make a list of the squares of 1 to 10 using `range` and `push`, then print the sum.
2. Given `let words = ["pear", "fig", "apple"]`, print them joined with commas, in alphabetical order.
3. Write a function `count_words(text)` that returns how many words a sentence has, splitting on a space.

### Solutions

```js
let squares = []
for n in range(1, 11) {
    push(squares, n * n)
}
print(squares.sum())
```

```js
let words = ["pear", "fig", "apple"]
print(words.sorted().join(","))
```

```js
fn count_words(text) {
    return text.trim().split(" ").len()
}

print(count_words("the quick brown fox"))
```

The first prints `385`, the second `apple,fig,pear` and the third `4`.
