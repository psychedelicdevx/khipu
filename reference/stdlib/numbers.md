# Numbers

A number is a 64-bit float, the only number type there is. Whole numbers are exact up to 2^53, about 9 quadrillion; past that they are rounded. The functions that work on one number are there twice, as a method and in `Math`, and do the same: `(2).sqrt()` is `Math.sqrt(2)`. A method on a number written in the program needs the parentheses.

A result too large for a float is `inf`, and one that has no answer is `NaN`; neither stops the program. The table for each function says where it stops instead.

## sqrt, cbrt

```text
fn number.sqrt(self: number) -> number
fn Math.sqrt(x: number) -> number
fn Math.cbrt(x: number) -> number
```

The square root, and the cube root, which a number below 0 has too.

```js
print((16).sqrt(), Math.sqrt(2), Math.cbrt(-27))
```

```output
4 1.4142135623730951 -3
```

| Case | Error |
|---|---|
| a number below 0 | `sqrt needs a number of 0 or more, got -1` |

## floor, ceil, round, trunc

```text
fn number.floor(self: number) -> number
fn number.ceil(self: number) -> number
fn number.round(self: number) -> number
fn number.trunc(self: number) -> number
fn Math.floor(x: number) -> number
fn Math.ceil(x: number) -> number
fn Math.round(x: number) -> number
fn Math.trunc(x: number) -> number
```

The nearest whole number below, above, on either side, or towards zero. `round` takes a half away from zero, so 2.5 becomes 3 and -2.5 becomes -3; `trunc` drops what is after the point.

```js
print((2.7).floor(), (-1.5).floor(), (2.1).ceil(), (2.5).round(), Math.round(-2.5), (-1.5).trunc())
```

```output
2 -2 3 3 -3 -1
```

## round_to

```text
fn number.round_to(self: number, places: number) -> number
```

The number rounded to that many decimals, a half away from zero. With a negative count it is rounded to tens, hundreds and so on.

```js
print((3.14159).round_to(2), (2.5).round_to(0), (1250).round_to(-2), (1.005).round_to(2))
```

```output
3.14 3 1300 1
```

The last one is not a mistake: the number written `1.005` is stored as 1.00499999999999989…, which is below the half. Where that matters, as with money, use [`Decimal`](decimal.md). To show a number with a fixed count of decimals, use [`format`](#format-format_with-percent), since `round_to` leaves no zeros at the end.

## abs, sign

```text
fn number.abs(self: number) -> number
fn number.sign(self: number) -> number
fn Math.abs(x: number) -> number
fn Math.sign(x: number) -> number
```

The number without its sign, and the sign alone: 1, -1, or 0 for 0.

```js
print((-3).abs(), Math.abs(3), (-3).sign(), Math.sign(0))
```

```output
3 3 -1 0
```

## is_whole, is_finite, is_nan

```text
fn number.is_whole(self: number) -> bool
fn number.is_finite(self: number) -> bool
fn number.is_nan(self: number) -> bool
```

Whether the number has nothing after the point, whether it is neither `inf` nor `-inf` nor `NaN`, and whether it is `NaN`, which is the only way to find out, since `NaN` is not equal to itself.

```js
let ratio = 0 / 0
print((3).is_whole(), (3.5).is_whole(), (1 / 0).is_finite(), ratio.is_nan(), ratio == ratio)
```

```output
true false false true false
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

## gcd, lcm

```text
fn Math.gcd(a: number, b: number) -> number
fn Math.lcm(a: number, b: number) -> number
```

The largest whole number that divides both, and the smallest that both divide. Signs are ignored.

```js
print(Math.gcd(12, 18), Math.lcm(4, 6), Math.gcd(0, 5))
```

```output
6 12 5
```

| Case | Error |
|---|---|
| a number that is not whole | `gcd needs a whole number, got 1.5` |

## lerp

```text
fn Math.lerp(from_value: number, to_value: number, share: number) -> number
```

The number that lies `share` of the way from one to the other: the first at 0, the second at 1, and beyond them outside that range.

```js
print(Math.lerp(10, 20, 0.25), Math.lerp(20, 10, 0.25), Math.lerp(10, 20, 1.5))
```

```output
12.5 17.5 25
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

## format, format_with, percent

```text
fn number.format(self: number, places: number) -> string
fn number.format_with(self: number, options: record) -> string
fn number.percent(self: number, places: number) -> string
```

The number as text with exactly that many decimals, rounded as [`round_to`](#round_to) does. `percent` writes a share of 1 as a percentage. `format_with` takes a record with any of these:

| Option | Meaning | Without it |
|---|---|---|
| `places` | how many decimals | as many as the number has |
| `group` | what stands between every three digits before the point | nothing |
| `point` | what stands for the point | `.` |

```js
let total = 1234567.891
print("total: ${total.format(2)}, up ${(0.256).percent(1)}")
print(total.format_with({ places: 2, group: "," }), total.format_with({ places: 0, group: " " }))
print(total.format_with({ places: 2, group: ".", point: "," }))
```

```output
total: 1234567.89, up 25.6%
1,234,567.89 1 234 568
1.234.567,89
```

| Case | Error |
|---|---|
| decimals below 0, above 100 or not whole | `'places' should be a whole number from 0 to 100, got -1` |
| an option there is not | `'digits' should be one of places, group and point, the options of format_with` |

## to_base, Number.parse

```text
fn number.to_base(self: number, base: number) -> string
fn Number.parse(text: string, base: number) -> number?
```

A whole number written in a base from 2 to 36, with the letters from `a` for the digits past 9, and the way back. `Number.parse` takes capitals too, a sign and spaces around the number, and gives `none` for anything else and for a number past [`Number.max_whole`](#numbermax_whole). For base 10 with decimals there is [`string.to_number`](strings.md#to_number).

```js
print((255).to_base(16), (10).to_base(2).pad_start(8, "0"))
print(Number.parse("ff", 16), Number.parse("0755", 8), Number.parse("12", 2))
```

```output
ff 00001010
255 493 none
```

| Case | Error |
|---|---|
| a base below 2, above 36 or not whole | `to_base needs a base from 2 to 36, got 1` |
| a number that is not whole or past 2^53 | `to_base needs a whole number of at most 9007199254740991, got 0.5` |

## Number.max_whole

```text
fn Number.max_whole() -> number
```

The largest whole number of which every smaller one is exact too, 2^53 - 1. Past it, neighbours fall together; [`BigInt`](bigint.md) has no such limit.

```js
let most = Number.max_whole()
print(most, most + 1 == most + 2)
```

```output
9007199254740991 true
```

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

## sin, cos, tan, asin, acos, atan, atan2

```text
fn Math.sin(x: number) -> number
fn Math.cos(x: number) -> number
fn Math.tan(x: number) -> number
fn Math.asin(x: number) -> number
fn Math.acos(x: number) -> number
fn Math.atan(x: number) -> number
fn Math.atan2(y: number, x: number) -> number
```

Trigonometry in radians; multiply degrees by `Math.pi() / 180`. The three that begin with `a` give the angle back. `atan2` gives the angle of the point `x`, `y` from the origin, between -π and π, and takes `y` first.

```js
print(Math.sin(0), Math.cos(0), Math.tan(0))
print(Math.atan2(1, 1) * 180 / Math.pi())
print(Math.acos(0) == Math.pi() / 2)
```

```output
0 1 0
45
true
```

| Case | Error |
|---|---|
| `asin` or `acos` of a number outside -1 to 1 | `asin needs a number from -1 to 1, got 2` |

## sinh, cosh, tanh, asinh, acosh, atanh

```text
fn Math.sinh(x: number) -> number
fn Math.cosh(x: number) -> number
fn Math.tanh(x: number) -> number
fn Math.asinh(x: number) -> number
fn Math.acosh(x: number) -> number
fn Math.atanh(x: number) -> number
```

The hyperbolic functions and the ones that undo them.

```js
print(Math.sinh(0), Math.cosh(0), Math.tanh(100), Math.acosh(1))
```

```output
0 1 1 0
```

| Case | Error |
|---|---|
| `acosh` of a number below 1 | `acosh needs a number of 1 or more, got 0` |
| `atanh` of -1, 1 or anything outside | `atanh needs a number between -1 and 1, got 1` |

## hypot

```text
fn Math.hypot(x: number, y: number) -> number
```

The length of the line from the origin to the point `x`, `y`: the square root of `x * x + y * y`, without the overflow that has for very large numbers.

```js
print(Math.hypot(3, 4))
```

```output
5
```

## log, log2, log10, exp

```text
fn Math.log(x: number) -> number
fn Math.log2(x: number) -> number
fn Math.log10(x: number) -> number
fn Math.exp(x: number) -> number
```

The natural logarithm, the ones to base 2 and 10, and e to a power. For another base, divide: `Math.log(x) / Math.log(3)`.

```js
print(Math.log(1), Math.log2(1024), Math.log10(1000), Math.exp(0))
```

```output
0 10 3 1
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
