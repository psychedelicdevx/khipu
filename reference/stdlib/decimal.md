# Decimal

A number with decimals that is kept exactly as it is written, for money above all. A `number` cannot hold 0.1 or 1.005, only the nearest binary fraction, so sums of prices drift by a cent; a `Decimal` has every digit. It is a struct with its digits as text and never changes: each method gives a new one. It has methods where numbers have operators, while `==` compares two of them by value, so 1.5 and 1.50 are equal.

## Decimal.of, Decimal.parse

```text
fn Decimal.of(value: number) -> Decimal
fn Decimal.parse(text: string) -> Decimal?
```

`of` takes a number as `print` shows it, so `Decimal.of(0.1)` is one tenth. `parse` reads digits with a point and more digits after it or without, a sign and spaces around, and gives `none` for any other text. Zeros at the end are not kept; [`format`](#format-format_with) writes them again.

```js
print(Decimal.of(0.1), Decimal.parse("12.50"), Decimal.parse("12,50"))
print(Decimal.parse("1.50") == Decimal.of(1.5))
```

```output
Decimal { digits: "0.1" } Decimal { digits: "12.5" } none
true
```

| Case | Error |
|---|---|
| `inf` or `NaN` | `Decimal.of needs a finite number, got NaN` |
| more than a million digits, here or in any result | `the result should be a number of at most 1000000 digits, got 1000003` |

## add, subtract, multiply, negate

```text
fn Decimal.add(self, other: Decimal) -> Decimal
fn Decimal.subtract(self, other: Decimal) -> Decimal
fn Decimal.multiply(self, other: Decimal) -> Decimal
fn Decimal.negate(self) -> Decimal
```

The sum, the difference, the product, and the amount with its sign turned, with every decimal kept: a price with two times a rate with three has up to five.

```js
let prices = [19.99, 0.1, 0.2].map(fn(price: number) -> Decimal { return Decimal.of(price) })
let total = prices.reduce(Decimal.of(0), fn(sum: Decimal, price: Decimal) -> Decimal { return sum.add(price) })
print(total.to_string(), total.multiply(Decimal.of(0.075)).to_string(), 0.1 + 0.2)
```

```output
20.29 1.52175 0.30000000000000004
```

## compare

```text
fn Decimal.compare(self, other: Decimal) -> number
```

-1 when the amount is smaller than the other, 1 when it is larger and 0 when they are equal.

```js
print(Decimal.of(1.5).compare(Decimal.of(1.25)), Decimal.of(-3).compare(Decimal.of(2)))
```

```output
1 -1
```

## to_string, to_number

```text
fn Decimal.to_string(self) -> string
fn Decimal.to_number(self) -> number
```

The digits as text, and the nearest `number`.

```js
let price = Decimal.of(19.9)
print(price.to_string(), price.to_number() + 1)
```

```output
19.9 20.9
```
