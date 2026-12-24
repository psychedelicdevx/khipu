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
