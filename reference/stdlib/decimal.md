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

## divide, round

```text
fn Decimal.divide(self, other: Decimal, places: number, rounding: string) -> Decimal
fn Decimal.round(self, places: number, rounding: string) -> Decimal
```

A division may never end, so `divide` is told how many decimals to give and how to round the last one, and `round` does the same to an amount as it is. The ways to round are:

| `rounding` | 2.5 | 3.5 | 2.4 | -2.5 | Rounds |
|---|---|---|---|---|---|
| `"half_up"` | 3 | 4 | 2 | -3 | to the nearest, a half away from zero, as on most bills |
| `"half_even"` | 2 | 4 | 2 | -2 | to the nearest, a half to the even digit, as banks do, so that halves even out |
| `"up"` | 3 | 4 | 3 | -3 | away from zero |
| `"down"` | 2 | 3 | 2 | -2 | towards zero |
| `"floor"` | 2 | 3 | 2 | -3 | to the smaller |
| `"ceiling"` | 3 | 4 | 3 | -2 | to the larger |

```js
let bill = Decimal.of(100)
let share = bill.divide(Decimal.of(3), 2, "down")
let last = bill.subtract(share).subtract(share)
print(share.to_string(), last.to_string())
print(Decimal.of(1.005).round(2, "half_up").to_string())
```

```output
33.33 33.34
1.01
```

| Case | Error |
|---|---|
| dividing by 0 | `divide needs a number other than 0 to divide by` |
| decimals below 0, above 1000 or not whole | `'places' should be a whole number from 0 to 1000, got -1` |
| another way to round | `'rounding' should be half_up, half_even, up, down, floor or ceiling, got "nearest"` |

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

## format, format_with

```text
fn Decimal.format(self, places: number) -> string
fn Decimal.format_with(self, options: record) -> string
```

The amount as text with exactly that many decimals, a half rounded away from zero, and the same with the options of [`number.format_with`](numbers.md#format-format_with-percent): `places`, `group` and `point`.

```js
let total = Decimal.of(1234.5)
print(total.format(2), total.format_with({ places: 2, group: "," }), total.format_with({ places: 2, group: ".", point: "," }))
```

```output
1234.50 1,234.50 1.234,50
```
