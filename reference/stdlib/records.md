# Records

A record has no methods, since `person.name` always means the field. It is read and changed with the language's own syntax ([Expressions](../03-expressions.md)), and these functions work on it, as does [`len`](builtins.md#len), which counts its fields. [`Json.stringify`](json.md) writes it as JSON.

## keys

```text
fn keys(value: record) -> list<string>
```

The names of the fields, in the order the record was written with. With `record[name]` it goes through a record whose fields are not known in advance.

```js
let prices = { tea: 3, coffee: 4 }
prices["tea"] = 3.5
for name in keys(prices) {
    print(name, prices[name])
}
print(len(prices))
```

```output
tea 3.5
coffee 4
2
```

| Case | Error |
|---|---|
| something other than a record | `keys needs a record, got list` |

A struct is not a record, and `keys` refuses it; its fields are known from its declaration. A record keeps the fields it was made with: one can be given a new value, but none can be added or taken away. Reading or setting a field that is not there is an error:

```js
let prices = { tea: 3 }
let wanted = "juice"
print(prices[wanted])
```

```error
error[K205]: record has no field 'juice'
 --> main.kp:3
  |
3 | print(prices[wanted])
  | ^^^^^^^^^^^^^^^^^^^^^
```

## has

```text
fn has(value: record, name: string) -> bool
```

Whether the record has a field of that name, even when what it holds is `none`.

```js
let options = { color: "red", size: none }
print(has(options, "color"), has(options, "size"), has(options, "weight"))
```

```output
true true false
```

## values, entries

```text
fn values(value: record) -> list<any>
fn entries(value: record) -> list<list<any>>
```

What the fields hold, and a pair of name and value for each field, in the order of `keys`.

```js
let prices = { tea: 3, coffee: 4 }
print(values(prices), entries(prices))
let dearest = entries(prices).max_by(fn(entry: list<any>) -> any { return entry[1] })
print(dearest)
```

```output
[3, 4] [["tea", 3], ["coffee", 4]]
["coffee", 4]
```

## merge, without

```text
fn merge(first: record, second: record) -> record
fn without(value: record, names: list<string>) -> record
```

A new record with the fields of both, where a field of the second takes the place of one with the same name in the first, and a new record that leaves out some fields. This is how to get a record with other fields, since one that is made keeps the fields it has. A name that is not there is passed over.

```js
let defaults = { color: "black", size: 12 }
let chosen = merge(defaults, { size: 14, bold: true })
print(chosen, without(chosen, ["bold", "italic"]))
print(defaults)
```

```output
{color: "black", size: 14, bold: true} {color: "black", size: 14}
{color: "black", size: 12}
```
