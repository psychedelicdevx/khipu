# Random

`Random.seed` makes a source of random numbers that gives the same ones for the same seed, on every machine and in every version of Khipu: for a game that can be played again, a test that fails the same way twice, or sample data. For numbers that differ on every run there are [`Math.random`](numbers.md#random-random_int) and the list methods [`shuffle`, `sample` and `pick`](lists.md#shuffle-sample-pick). Neither is for passwords or tokens, which come from [`Auth.token`](auth.md#authtoken).

## Random.seed

```text
fn Random.seed(seed: number) -> Random
```

A source that begins at a whole number. It is a struct that counts how many numbers were drawn, and each call moves it on, so two sources with one seed go through the same numbers independently.

```js
let a = Random.seed(42)
let b = Random.seed(42)
print(a.number() == b.number(), a.number() == a.number())
print(a)
```

```output
true false
Random { start: 42, drawn: 3 }
```

| Case | Error |
|---|---|
| a seed that is not whole or past 2^53 | `Random.seed needs a whole number of at most 9007199254740991, got 0.5` |

The numbers are those of SplitMix64 started at the seed: the number at place `n`, counted from 0, mixes the 64 bits of `seed + (n + 1) * 0x9e3779b97f4a7c15`, and its upper 53 bits divided by 2^53 are what `number` gives. This will not change.

## number, int

```text
fn Random.number(self) -> number
fn Random.int(self, low: number, high: number) -> number
```

A number from 0 up to but not including 1, and a whole number from `low` to `high` with both ends possible. Each draws one number.

```js
let random = Random.seed(1)
print(random.number(), random.int(1, 6), random.int(1, 6))
```

```output
0.5665615751722809 5 6
```

| Case | Error |
|---|---|
| `low` above `high` | `int needs a whole number of 5 or more, got 1` |
| an end that is not whole | `int needs a whole number, got 0.5` |

## pick, shuffle, sample

```text
fn Random.pick<T>(self, items: list<T>) -> T?
fn Random.shuffle<T>(self, items: list<T>)
fn Random.sample<T>(self, items: list<T>, count: number) -> list<T>
```

The same as the [list methods](lists.md#shuffle-sample-pick) of these names, with the numbers of this source. `shuffle` changes the list it is given, from the last position down to the second, exchanging each with one drawn by `int(0, position)`.

```js
let random = Random.seed(2024)
let deck = ["ace", "king", "queen", "jack"]
random.shuffle(deck)
print(deck, random.pick(deck), random.sample(range(1, 50), 6).sorted())
```

```output
["king", "jack", "ace", "queen"] king [9, 12, 24, 28, 31, 41]
```

## normal

```text
fn Random.normal(self, mean: number, deviation: number) -> number
```

A number from the normal distribution, the bell curve: about two thirds fall within one `deviation` of the `mean` and 95 of 100 within two. It is made by Marsaglia's polar method from two numbers at a time until a pair fits, with a logarithm worked out by additions and multiplications alone, since the one that comes with a system can differ in the last digit.

```js
let random = Random.seed(7)
let heights = range(1000).map(fn(_: number) -> number { return random.normal(170, 8) })
print((heights.average() ?? 0).round())
```

```output
170
```
