# 6. Structs and enums

A struct is a named set of typed fields with methods; an enum is a named set of variants, each holding a fixed number of values. This chapter rests on `struct_decl`, `enum_decl`, `struct_literal` and `pattern` in `src/parser.rs`, `register_struct`, `register_enum`, `struct_literal` and `match_expr` in `src/checker.rs`, and the struct, enum and pattern instructions in `src/compiler.rs` and `src/vm.rs`.

## Struct declarations

```ebnf
struct = "struct" Name [ "<" name { "," name } ">" ] "{" { ( field | method ) [ "," ] } "}" ;
field  = name ":" type [ "=" expression ] ;
method = "fn" name function ;
```

Fields and methods may come in any order, separated by line breaks or commas. A field's type may name any struct or enum declared in the same block, before or after this one. Each field name may appear once (`field 'x' is listed twice`), each method name once (`method 'a' is defined twice`), and a field and a method may not share a name (`P has both a field and a method called 'x'`, on the `struct` line).

A `struct` statement binds its name, like `let`, when it runs. The checker knows every struct and enum of a block from the start of the block as a type, but rejects code outside every function that uses the name above its declaration, with `'P' is not defined until line 3`.

The name of a struct must start with an uppercase letter, because a struct literal is recognised only after such a name. A lowercase name is an error at the declaration:

```js
struct point { x: number }
```

```error
error[K108]: struct names start with a capital letter, so 'point' cannot be one
 --> main.kp:1
  |
1 | struct point { x: number }
  |        ^^^^^
```

## Struct literals

```ebnf
struct_literal = Name "{" [ name ":" expression { "," name ":" expression } [ "," ] ] "}" ;
```

`Name { field: value, ... }` builds a new instance. Fields may be given in any order; the instance keeps the order of the declaration. Every field must be given, except one with a default (`port: number = 5432`), which takes it when left out, and one whose type is optional (`T?`), which is then `none`. A default is a number, a string, `true`, `false`, `none`, or a list, a record or a map of these, and every instance gets its own; anything else is `the default of field 'x' has to be written out, like 1, "a", [] or {}`. Each value must fit its field's type. The errors about which fields are given come from the checker when it knows the struct and when the literal runs otherwise; a value of the wrong type is found only by the checker:

| Case | Error |
|---|---|
| a field left out | `P is missing field 'x'` |
| a field the struct does not have | `P has no field 'z'` |
| the same field twice | `field 'x' is listed twice` |
| a value of the wrong type | `'P.x' should be number, got string` |

A struct literal cannot appear directly in an `if` or `while` condition, a `for` list, a `match` value or a contract clause; see [Literals](03-expressions.md#literals).

```js
struct Point {
    x: number, y: number
    note: string?
}

let p = Point { y: 4, x: 3 }
print(p, p.note)
p.note = "seen"
print(p)
```

```output
Point { x: 3, y: 4, note: none } none
Point { x: 3, y: 4, note: "seen" }
```

```js
struct Point {
    x: number
}

print(Point { })
```

```error
error[K211]: Point is missing field 'x'
 --> main.kp:5
  |
5 | print(Point { })
  | ^^^^^^^^^^^^^^^^
```

## Fields

`value.field` reads a field and `value.field = new` sets it. A struct instance is shared by reference, so a change is seen through every name that holds it (see [Values](02-types.md#values)). Reading or setting a field the struct does not have is `P has no field 'y'`; reading a method as if it were a field is `'get' is a method of P, call it like value.get(...)`.

## Methods

A method whose first parameter is named `self` is an instance method: `value.method(args)` calls it with `self` bound to `value`, and `self` has the struct's type without an annotation. A method without `self` first is a static method, called on the struct type: `P.method(args)`. A parameter named `self` in any other position is an ordinary parameter of type `any`.

| Call | Error |
|---|---|
| a static method on an instance | `P.make has no 'self', call it as P.make(...)` |
| an instance method on the type, or reading it from the type | `P.get needs a P, call it on a value instead` |
| a method that does not exist | `P has no method 'nope'` |
| the wrong number of arguments, not counting `self` | `p.show expects 1 argument, got 0` from the checker, which names the call by its target when that is a plain name and by the method alone (`show expects ...`) otherwise; `P.show expects 1 argument, got 0` at run time |
| an argument of the wrong type | `argument 1 of 'p.show' should be string, got number`, from the checker |

Methods may change the instance through `self`, may have type parameters, and may carry contracts and examples like any function; their contract messages use the method's name.

```js
struct Point {
    x: number, y: number

    fn length_squared(self) -> number {
        return self.x * self.x + self.y * self.y
    }

    fn shift(self, dx: number) {
        self.x = self.x + dx
    }

    fn origin() -> Point {
        return Point { x: 0, y: 0 }
    }
}

let p = Point { x: 3, y: 4 }
print(p.length_squared())
p.shift(1)
print(p, Point.origin())
```

```output
25
Point { x: 4, y: 4 } Point { x: 0, y: 0 }
```

```js
struct Point {
    x: number

    fn origin() -> Point {
        return Point { x: 0 }
    }
}

let p = Point { x: 1 }
print(p.origin())
```

```error
error[K208]: Point.origin has no 'self', call it as Point.origin(...)
  --> main.kp:10
   |
10 | print(p.origin())
   | ^^^^^^^^^^^^^^^^^
```

If an instance has no method of the called name, but a field of that name holds a function, `value.name(args)` calls that function.

## Struct equality and printing

Two instances are equal when their structs have the same name and their fields are equal in order; see [Equality](02-types.md#equality). An instance prints as `Name { field: value, ... }` in declaration order, and the struct type itself as `<struct Name>`. Struct types cannot be compared: the checker accepts `P == P`, and it fails at run time with `cannot use '==' on struct type and struct type`.

## Enum declarations

```ebnf
enum    = "enum" Name [ "<" name { "," name } ">" ] "{" { variant [ "," ] } "}" ;
variant = name [ "(" type { "," type } ")" ] ;
```

Each variant has a name and a fixed list of value types, possibly empty. A variant name may appear once (`variant 'A' is listed twice`). An `enum` statement binds its name when it runs, like `struct`.

## Enum values

`Enum.Variant` is the value of a variant without values; `Enum.Variant(a, b)` builds a variant with values, which must fit its types.

| Case | Error |
|---|---|
| a variant that does not exist | `Shape has no variant 'Square'` |
| a variant with values used without them | `Shape.Circle holds 1 value, write Shape.Circle(...)` |
| the wrong number of values, found by the checker | `Shape.Dot expects 0 arguments, got 1` |
| the wrong number of values, found at run time | `A.X holds 1 value, got 2` |
| a value of the wrong type | `argument 1 of 'Shape.Circle' should be number, got string` |

Two enum values are equal when their enums have the same name, the variants are the same, and their values are equal. An enum value prints as `Enum.Variant` or `Enum.Variant(a, b)`, the enum itself as `<enum Name>`.

```js
enum Shape {
    Dot
    Circle(number)
    Rect(number, number)
}

print(Shape.Dot, Shape.Rect(2, 3), Shape.Circle(1) == Shape.Circle(1), Shape.Dot == Shape.Circle(1), Shape)
```

```output
Shape.Dot Shape.Rect(2, 3) true false <enum Shape>
```

```js
enum Shape {
    Dot
    Circle(number)
}

print(Shape.Circle)
```

```error
error[K313]: Shape.Circle holds 1 value, write Shape.Circle(...)
 --> main.kp:6
  |
6 | print(Shape.Circle)
  | ^^^^^^^^^^^^^^^^^^^
```

## Variant patterns

In a [`match`](03-expressions.md#match), a pattern that starts with an uppercase name is a variant pattern:

```ebnf
variant_pattern = [ Name "." ] Name [ "(" pattern { "," pattern } ")" ] ;
```

It matches an enum value of that variant whose values, in order, match the [patterns](03-expressions.md#match) in parentheses. A name there binds the value, and `Some(Circle(r))` looks inside the value that `Some` holds. With the enum's name, `Shape.Circle(r)`, it also requires the value to belong to that enum; without it, `Circle(r)`, the checker takes the enum from the matched value's type, and at run time any enum's variant of that name matches. A value that is not an enum does not match.

The checker requires:

- the number of patterns to equal the variant's number of values: `Shape.Circle holds 1 value, but the pattern names 2`;
- a named enum to be the matched value's enum: `this match is on A, but the pattern is B.X`;
- the matched value to be an enum, or `any`: `this match is on number, which has no variants like X`;
- every variant to be covered, with every value it can hold, unless there is a `_` or a name arm: `match on Shape is missing Shape.Circle`, or `Found.Some(Shape.Dot)` when only that is left out, on the `match` line.

```js
enum Shape {
    Dot
    Circle(number)
    Rect(number, number)
}

fn area(s: Shape) -> number {
    return match s {
        Shape.Dot => 0
        Circle(r) => r * r
        Rect(w, h) => w * h
    }
}

print(area(Shape.Dot), area(Shape.Circle(2)), area(Shape.Rect(2, 3)))
```

```output
0 4 6
```

```js
enum Shape {
    Dot
    Circle(number)
}

let s = Shape.Dot
match s {
    Dot => print("dot")
}
```

```error
error[K312]: match on Shape is missing Shape.Circle
 --> main.kp:7
  |
7 | match s {
  | ^^^^^^^^^
```

When the matched value's type is `any`, the checker still checks a pattern that names its enum, such as `Shape.Circle(r)`: the variant must exist and the number of patterns must match. A pattern without the enum's name, such as `Circle(r)`, is not checked before the program runs, and one whose number of patterns differs from the value's is the error `<Enum>.<Variant> holds <n> values, but the pattern names <m>` when that arm is tried.

## Type parameters

A struct or an enum can name type parameters after its name. They stand for types in the fields, the methods and the values of the variants:

```js
struct Pair<A, B> {
    a: A
    b: B

    fn swap(self) -> Pair<B, A> {
        return Pair { a: self.b, b: self.a }
    }

    fn with<C>(self, b: C) -> Pair<A, C> {
        return Pair { a: self.a, b: b }
    }
}

enum Option<T> {
    Some(T)
    Nothing
}

fn found(names: list<string>, name: string) -> Option<number> {
    for at in range(names.len()) {
        if names[at] == name {
            return Option.Some(at)
        }
    }
    return Option.Nothing
}

let p: Pair<number, string> = Pair { a: 1, b: "one" }
let flipped: Pair<string, number> = p.swap()
print(flipped, p.with(true))
let at: number = match found(["x", "y"], "y") {
    Some(at) => at
    Nothing => -1
}
print(at)
```

```output
Pair { a: "one", b: 1 } Pair { a: 1, b: true }
1
```

A type names them in angle brackets: `Pair<number, string>`. As many must stand there as the declaration has, or none at all: `Pair` is `Pair<any, any>`, as `list` is `list<any>`. The wrong number is `'Pair<A, B>' expects 2 types, got 1`. An error prints the whole type.

A struct literal and a variant take no types, since the checker finds them: each parameter is the type of the first field or value that mentions it, and the others have to fit. One that nothing mentions, as in `Option.Nothing`, is `any`, and so is one that is given only `none`. Where a type is expected, by a `let`, a parameter, a field or a declared result, and the values fit it, that type is taken: `let p: Pair<number?, string> = Pair { a: 1, b: "one" }`.

```js
struct Pair<A, B> {
    a: A
    b: B
}

let p: Pair<number, string> = Pair { a: 1, b: 2 }
```

```error
error[K301]: 'p' should be Pair<number, string>, got Pair<number, number>
 --> main.kp:6
  |
6 | let p: Pair<number, string> = Pair { a: 1, b: 2 }
  |     ^
```

A field or method of a value has the types of that value, so `p.b` above is a `string`. A static method takes them from its arguments. Two types with the same name fit when their arguments do: for a struct both ways, since its fields can be set, so `Pair<number, number>` does not fit `Pair<number?, number>`; for an enum, whose values never change, `Option<number>` fits `Option<number?>`.

Inside the declaration a type parameter is a type of its own, as [in a function](02-types.md#generics). A method may add parameters of its own, with other names: `type parameter 'A' is listed twice, for Pair and for 'map'`. The types are gone when the program runs: a value prints as `Pair { a: 1, b: "one" }`, and two values are compared by what they hold.
