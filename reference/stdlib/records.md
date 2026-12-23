# Records

A record has no methods, since `person.name` always means the field. It is read and changed with the language's own syntax ([Expressions](../03-expressions.md)), and two built-in functions work on it: `keys`, and [`len`](builtins.md#len), which counts its fields.

## keys

```text
fn keys(value: record) -> list<string>
```

The names of the fields, in the order the record was written with. With `record[name]` it goes through a record whose fields are not known in advance, and `keys(record).contains(name)` asks whether a field is there.

```js
let prices = { tea: 3, coffee: 4 }
prices["tea"] = 3.5
for name in keys(prices) {
    print(name, prices[name])
}
print(len(prices), keys(prices).contains("juice"))
```

```output
tea 3.5
coffee 4
2 false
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
