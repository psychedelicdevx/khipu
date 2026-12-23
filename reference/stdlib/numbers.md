# Numbers

A number is a 64-bit float, the only number type there is. Whole numbers are exact up to 2^53, about 9 quadrillion; past that they are rounded. The functions that work on one number are there twice, as a method and in `Math`, and do the same: `(2).sqrt()` is `Math.sqrt(2)`. A method on a number written in the program needs the parentheses.

A result too large for a float is `inf`, and one that has no answer is `NaN`; neither stops the program. The table for each function says where it stops instead.

## sqrt

```text
fn number.sqrt(self: number) -> number
fn Math.sqrt(x: number) -> number
```

The square root.

```js
print((16).sqrt(), Math.sqrt(2))
```

```output
4 1.4142135623730951
```

| Case | Error |
|---|---|
| a number below 0 | `sqrt needs a number of 0 or more, got -1` |

## floor, ceil, round

```text
fn number.floor(self: number) -> number
fn number.ceil(self: number) -> number
fn number.round(self: number) -> number
fn Math.floor(x: number) -> number
fn Math.ceil(x: number) -> number
fn Math.round(x: number) -> number
```

The nearest whole number below, above, or on either side. `round` takes a half away from zero, so 2.5 becomes 3 and -2.5 becomes -3.

```js
print((2.7).floor(), (-1.5).floor(), (2.1).ceil(), (2.5).round(), Math.round(-2.5))
```

```output
2 -2 3 3 -3
```

To round to two decimals, round the number times 100 and divide by 100.

## abs

```text
fn number.abs(self: number) -> number
fn Math.abs(x: number) -> number
```

The number without its sign.

```js
print((-3).abs(), Math.abs(3))
```

```output
3 3
```

## pow

```text
fn number.pow(self: number, exponent: number) -> number
fn Math.pow(x: number, exponent: number) -> number
```

The number to a power, which may be negative or a fraction.

```js
print((2).pow(10), Math.pow(9, 0.5), (2).pow(-1))
print((10).pow(400), (-8).pow(0.5))
```

```output
1024 3 0.5
inf NaN
```

The second line shows the two cases with no ordinary answer: one too large, and a fractional power of a negative number.

## min, max, clamp

```text
fn number.min(self: number, other: number) -> number
fn number.max(self: number, other: number) -> number
fn number.clamp(self: number, low: number, high: number) -> number
fn Math.min(a: number, b: number) -> number
fn Math.max(a: number, b: number) -> number
```

The smaller of two numbers, the larger, and the number moved into the range from `low` to `high` if it lies outside. `clamp` does not check that `low` is below `high`; when it is not, the result is `high`. For a list, see [`list.min`](lists.md#sum-min-max).

```js
print((3).min(5), Math.max(3, 5), (12).clamp(0, 10), (-2).clamp(0, 10), (5).clamp(10, 1))
```

```output
3 5 10 0 1
```

## to_string

```text
fn number.to_string(self: number) -> string
fn bool.to_string(self: bool) -> string
```

The text `print` shows: a whole number without a decimal point, and otherwise the shortest digits that read back as the same number.

```js
print((3).to_string() + "!", (0.1 + 0.2).to_string(), true.to_string().len())
```

```output
3! 0.30000000000000004 4
```

[`string.to_number`](strings.md#to_number) goes the other way.

## pi, e

```text
fn Math.pi() -> number
fn Math.e() -> number
```

The two constants. They are functions, so they are written with parentheses.

```js
print(Math.pi(), Math.e())
```

```output
3.141592653589793 2.718281828459045
```

## sin, cos, tan, atan2

```text
fn Math.sin(x: number) -> number
fn Math.cos(x: number) -> number
fn Math.tan(x: number) -> number
fn Math.atan2(y: number, x: number) -> number
```

Trigonometry in radians; multiply degrees by `Math.pi() / 180`. `atan2` gives the angle of the point `x`, `y` from the origin, between -π and π, and takes `y` first.

```js
print(Math.sin(0), Math.cos(0), Math.tan(0))
print(Math.atan2(1, 1) * 180 / Math.pi())
```

```output
0 1 0
45
```

## log, exp

```text
fn Math.log(x: number) -> number
fn Math.exp(x: number) -> number
```

The natural logarithm, and e to a power. For another base, divide: `Math.log(x) / Math.log(10)`.

```js
print(Math.log(1), Math.exp(0), (Math.log(1000) / Math.log(10)).round())
```

```output
0 1 3
```

| Case | Error |
|---|---|
| `log` of 0 or less | `log needs a number above 0, got 0` |

`exp` of a large number is `inf`.

## random, random_int

```text
fn Math.random() -> number
fn Math.random_int(low: number, high: number) -> number
```

`random` gives a number from 0 up to but not including 1, and `random_int` a whole number from `low` to `high` with both ends possible.

```js
let dice = range(100).map(fn(_: number) -> number { return Math.random_int(1, 6) })
print(dice.all(fn(n: number) -> bool { return n >= 1 && n <= 6 }), Math.random() < 1)
```

```output
true true
```

`random_int` checks neither argument: with fractions the result is a fraction, and with `low` above `high` it falls between the two but is not spread evenly. The numbers can be predicted by someone who sees enough of them, so passwords, tokens and keys come from [`Auth.token`](auth.md#authtoken) instead.
