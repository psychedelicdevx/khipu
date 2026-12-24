# BigInt

A whole number of any size, always exact. A `number` is exact up to 2^53, about 9 quadrillion; a `BigInt` holds up to a million digits. It is a struct with its digits as text, and never changes: each method gives a new one. The operators `+`, `<` and the rest are for numbers, so a `BigInt` has methods for them, while `==` compares two of them by value.

## BigInt.of, BigInt.parse

```text
fn BigInt.of(value: number) -> BigInt
fn BigInt.parse(text: string) -> BigInt?
```

`of` makes one from a whole number, and `parse` from digits with a sign in front or none and spaces around, or gives `none` for any other text. A long number has to come as text, since written in the program without quotes it is rounded before `of` sees it.

```js
let a = BigInt.of(12)
let b = BigInt.parse("123456789012345678901234567890")
print(a, BigInt.parse("0012") == a, BigInt.parse("1.5"))
print((b ?? a).to_string())
```

```output
BigInt { digits: "12" } true none
123456789012345678901234567890
```

| Case | Error |
|---|---|
| a number that is not whole | `BigInt.of needs a whole number, got 1.5` |
| more than a million digits, here or in any result | `the result should be a number of at most 1000000 digits, got 1000003` |

## add, subtract, multiply, negate

```text
fn BigInt.add(self, other: BigInt) -> BigInt
fn BigInt.subtract(self, other: BigInt) -> BigInt
fn BigInt.multiply(self, other: BigInt) -> BigInt
fn BigInt.negate(self) -> BigInt
```

The sum, the difference, the product, and the number with its sign turned.

```js
let most = BigInt.of(Number.max_whole())
let one = BigInt.of(1)
print(most.add(one).add(one).to_string(), one.subtract(most).to_string(), one.negate().to_string())
```

```output
9007199254740993 -9007199254740990 -1
```

```js
let factorial = range(1, 31).reduce(BigInt.of(1), fn(product: BigInt, n: number) -> BigInt { return product.multiply(BigInt.of(n)) })
print(factorial.to_string())
```

```output
265252859812191058636308480000000
```

## divide, remainder, gcd

```text
fn BigInt.divide(self, other: BigInt) -> BigInt
fn BigInt.remainder(self, other: BigInt) -> BigInt
fn BigInt.gcd(self, other: BigInt) -> BigInt
```

`divide` drops what is after the point, and `remainder` is what is left then, with the sign of the number divided, as `%` has it. `gcd` is the largest number that divides both, without a sign.

```js
let a = BigInt.of(-7)
let b = BigInt.of(2)
print(a.divide(b).to_string(), a.remainder(b).to_string(), BigInt.of(12).gcd(BigInt.of(18)).to_string())
```

```output
-3 -1 6
```

| Case | Error |
|---|---|
| dividing by 0 | `divide needs a number other than 0 to divide by` |

## compare

```text
fn BigInt.compare(self, other: BigInt) -> number
```

-1 when the number is smaller than the other, 1 when it is larger and 0 when they are equal.

```js
print(BigInt.of(2).compare(BigInt.of(10)), BigInt.of(2).compare(BigInt.of(-10)))
```

```output
-1 1
```

## to_string, to_number

```text
fn BigInt.to_string(self) -> string
fn BigInt.to_number(self) -> number
```

The digits as text, and the nearest `number`, which is rounded past 2^53 and `inf` or `-inf` past 309 digits.

```js
let big = BigInt.parse("9007199254740993") ?? BigInt.of(0)
print(big.to_string(), big.to_number())
```

```output
9007199254740993 9007199254740992
```
