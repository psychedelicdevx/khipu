# Csv

Tables as text, in the form of RFC 4180: one row per line, fields between separators, and quotes around a field that holds a separator, a quote or a line end. Every function takes the separator, which is `","` in most files, `";"` where the comma is a decimal sign, and `"\t"` for tabs.

A field is always a string. `"2.50"` stays text until the program calls [`to_number`](strings.md#to_number), so an order number keeps its zeros in front.

## parse, parse_records

```text
fn Csv.parse(text: string, separator: string) -> list<list<string>>
fn Csv.parse_records(text: string, separator: string) -> list<record>
```

`parse` gives each row as a list of its fields. `parse_records` takes the first row as names, and gives each row below it as a record with those names. Lines may end in `\n` or in a carriage return and `\n`, an empty line is skipped, spaces belong to the field, and a byte order mark at the start is ignored.

```js
let text = "name,price\ntea,2.50\n\"cake, large\",4\n"
print(Csv.parse(text, ","))
for item in Csv.parse_records(text, ",") {
    print(item.name, item.price.to_number())
}
```

```output
[["name", "price"], ["tea", "2.50"], ["cake, large", "4"]]
tea 2.5
cake, large 4
```

An error says on which line it is and in which field, counted from 1:

```js
Csv.parse_records("name,price\ntea\n", ",")
```

```error
error[K406]: invalid CSV: 1 field where the header has 2 at line 2, field 2
 --> main.kp:1
  |
1 | Csv.parse_records("name,price\ntea\n", ",")
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

| Case | Error |
|---|---|
| a quote without its end | `invalid CSV: a quote that is never closed at line 2, field 1`, the line where it opens |
| something between a closing quote and the separator | `invalid CSV: text after the closing quote at line 1, field 2` |
| a quote in a field that does not start with one | `invalid CSV: a quote inside a field without quotes at line 1, field 1` |
| `parse_records`: more or fewer fields than names | `invalid CSV: 3 fields where the header has 2 at line 2, field 3` |
| `parse_records`: a name twice | `invalid CSV: the name "price" for the second time at line 1, field 3` |
| another separator | `'separator' should be one ASCII character other than a quote or a line end, got ""` |

## each, each_record

```text
fn Csv.each(path: string, separator: string, handle: fn(list<string>)) uses File
fn Csv.each_record(path: string, separator: string, handle: fn(record)) uses File
```

Reads a file and calls the function with each row, as `parse` and `parse_records` would give it. Only a small piece of the file is in memory at a time, so it can be larger than the memory.

```js
File.write("sales.csv", "item,count\ntea,3\ncake,2\n")
let total = 0
Csv.each_record("sales.csv", ",", fn(sale: record) {
    total = total + (sale.count.to_number() ?? 0)
})
print(total)
```

```output
5
```

The errors are those above behind `cannot read sales.csv: `, and:

| Case | Error |
|---|---|
| no such file | `cannot read sales.csv: it does not exist` |
| text that is not UTF-8 | `cannot read sales.csv: line 7 is not UTF-8 text` |
| a row over 16 MB, such as one with a quote that is never closed | `cannot read sales.csv: the row at line 7 is longer than 16 MB` |

The rows before the error have been handled by then.

## stringify, stringify_records

```text
fn Csv.stringify(rows: list<list>, separator: string) -> string
fn Csv.stringify_records(records: list, separator: string) -> string
```

The rows as text, with quotes where they are needed. Strings, numbers and booleans are written as `print` shows them, and `none` as an empty field. `stringify_records` takes records or structs with the same fields, and writes the names first. Each line ends in a carriage return and `\n`, as the standard says.

```js
let items = [{ name: "tea", price: 2.5 }, { name: "cake \"large\"", price: 4 }]
print(Csv.stringify_records(items, ";").trim())
File.append("log.csv", Csv.stringify([["tea", 1, none]], ","))
```

```output
name;price
tea;2.5
"cake ""large""";4
```

| Case | Error |
|---|---|
| a list, a record or another value that is not one field | `a list cannot be written as a CSV field, in row 1, field 2` |
| records with other names than the first | `Csv needs the same fields in each record, got name in row 2 after name, price` |

A spreadsheet runs a field that starts with `=`, `+`, `-` or `@` as a formula. Put a `'` in front of such text when it comes from someone you do not trust.
