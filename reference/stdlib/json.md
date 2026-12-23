# Json

## parse

```text
fn Json.parse(text: string) -> any
```

The value the JSON text stands for: an object as a record, an array as a list, `null` as `none`, and strings, numbers and booleans as themselves. A record made this way has its fields in alphabetical order, whatever order they had in the text. The result is `any`, so its fields are checked as the program reads them.

```js
let order = Json.parse("{\"id\": 7, \"items\": [\"tea\", \"cake\"], \"note\": null}")
print(order.id + 1, order.items.len(), order.note)
```

```output
8 2 none
```

When an object has the same name twice, the last one counts. A number with more digits than a float holds is rounded, so `12345678901234567890` becomes `12345678901234567000`; ask for such ids as strings.

```js
Json.parse("{\"id\": 7,}")
```

```error
error[K405]: invalid JSON: trailing comma at line 1 column 10
 --> main.kp:1
  |
1 | Json.parse("{\"id\": 7,}")
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^
```

| Case | Error |
|---|---|
| the text is not JSON | `invalid JSON: ` with what was wrong and where, such as `trailing comma at line 1 column 10` |
| the text is empty | `invalid JSON: EOF while parsing a value at line 1 column 0` |
| something after the value | `invalid JSON: trailing characters at line 1 column 3` |
| a number too large for a float | `invalid JSON: number out of range at line 1 column 5` |
| arrays or objects nested about 128 deep | `invalid JSON: recursion limit exceeded at line 1 column 128` |

An error stops the program. In a request handler that means the client is told 500, though the mistake was in what it sent.

## stringify

```text
fn Json.stringify(value: any) -> string
```

The value as JSON on one line without spaces. Records and structs become objects with their fields in alphabetical order, and `none` becomes `null`.

```js
struct Item {
    name: string,
    price: number,
    note: string?,
}

print(Json.stringify([Item { name: "tea", price: 2.5 }, { sold: true, tags: ["hot"] }]))
```

```output
[{"name":"tea","note":null,"price":2.5},{"sold":true,"tags":["hot"]}]
```

| Case | Error |
|---|---|
| a function or a channel, also inside a list or record | `a function cannot be written as JSON` |
| bytes or an enum value | `a bytes cannot be written as JSON`, `a enum cannot be written as JSON` |
| `inf` or `NaN` | `inf cannot be written as JSON` |
| more than 200 levels, or a list that contains itself | `cannot write values nested more than 200 levels deep as JSON, does one contain itself?` |

To send bytes in JSON, turn them into text the other side can read back, such as a list of numbers.
