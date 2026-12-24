# Strings

A string is a sequence of Unicode characters and never changes: each of these methods gives a new value. Positions and lengths count characters, from 0. A character is one code point, so `"é"` has length 1 when it is written as a single code point, and an emoji built from several has the length of its parts.

## len, is_empty

```text
fn string.len(self: string) -> number
fn string.is_empty(self: string) -> bool
```

The number of characters, and whether it is 0. A string of spaces is not empty; use `trim` first.

```js
print("héllo".len(), "".is_empty(), " ".is_empty())
```

```output
5 true false
```

## upper, lower

```text
fn string.upper(self: string) -> string
fn string.lower(self: string) -> string
```

The string in upper or lower case, by Unicode's rules for every alphabet. The length can change: `"ß".upper()` is `"SS"`. Characters without case stay as they are.

```js
print("Straße 5".upper(), "ÇA VA".lower())
```

```output
STRASSE 5 ça va
```

## capitalize, title

```text
fn string.capitalize(self: string) -> string
fn string.title(self: string) -> string
```

The string with its first character in upper case, and with the first letter of every word. Everything else stays as it is, so call `lower` first for a string in capitals. A word goes on over letters, digits and an apostrophe.

```js
print("two words".capitalize(), "the old sea-dog can't".title(), "NASA".lower().capitalize())
```

```output
Two words The Old Sea-Dog Can't Nasa
```

## equals_ignoring_case, compare

```text
fn string.equals_ignoring_case(self: string, other: string) -> bool
fn string.compare(self: string, other: string) -> number
```

`equals_ignoring_case` says whether two strings are the same once case is left out, for every alphabet. `compare` gives -1 when the string comes before the other, 1 when it comes after and 0 when they are equal, in the order [`sorted`](lists.md#sorted-sort_by-sorted_desc-sort_by_desc) puts them, which is by code point.

```js
print("Straße".equals_ignoring_case("STRASSE"), "Ada".equals_ignoring_case("Ida"))
print("apple".compare("pear"), "a".compare("B"), "a".compare("a"))
```

```output
true false
-1 1 0
```

## natural_key

```text
fn string.natural_key(self: string) -> string
```

A key for [`sort_by`](lists.md#sorted-sort_by-sorted_desc-sort_by_desc) that puts the numbers inside strings in order of size, the way people number files and versions. It is made for comparing, not for reading. Zeros before a number do not count.

```js
let files = ["file10", "file2", "File1", "file1"]
print(files.sorted())
print(files.sort_by(fn(name: string) -> any { return name.natural_key() }))
print(files.sort_by(fn(name: string) -> any { return name.lower().natural_key() }))
```

```output
["File1", "file1", "file10", "file2"]
["File1", "file1", "file2", "file10"]
["File1", "file1", "file2", "file10"]
```

## distance, similarity

```text
fn string.distance(self: string, other: string) -> number
fn string.similarity(self: string, other: string) -> number
```

`distance` is the least number of characters to add, take away or change to make one string into the other (the Levenshtein distance). `similarity` puts that on a scale from 0, nothing in common, to 1, the same. The time grows with the two lengths multiplied.

```js
print("kitten".distance("sitting"), "abcd".similarity("abce"))
let known = ["build", "check", "test"]
let typed = "chekc"
print(known.min_by(fn(name: string) -> any { return name.distance(typed) }))
```

```output
3 0.75
check
```

| Case | Error |
|---|---|
| a string over 10000 characters | `distance needs strings of at most 10000 characters, got 10001` |

## trim, trim_start, trim_end

```text
fn string.trim(self: string) -> string
fn string.trim_start(self: string) -> string
fn string.trim_end(self: string) -> string
```

The string without the spaces, tabs and line ends at both ends, at its start or at its end.

```js
print("[" + "  two words \n".trim() + "]")
print("[" + "  two words \n".trim_start().trim_end() + "]", "[" + "  two words ".trim_end() + "]")
```

```output
[two words]
[two words] [  two words]
```

## split

```text
fn string.split(self: string, separator: string) -> list<string>
```

The pieces between the separators. Two separators in a row give an empty string between them, an empty string gives a list of one empty string, and an empty separator splits into characters.

```js
print("a,,b".split(","), "".split(","), "abc".split(""))
```

```output
["a", "", "b"] [""] ["a", "b", "c"]
```

## split_once, split_limit

```text
fn string.split_once(self: string, separator: string) -> list<string>?
fn string.split_limit(self: string, separator: string, limit: number) -> list<string>
```

`split_once` cuts at the first separator and gives the two sides, or `none` when it is not there. `split_limit` gives at most `limit` pieces, the last of which holds the rest with its separators.

```js
print("path=a=b".split_once("="), "path".split_once("="))
print("a b c d".split_limit(" ", 3))
```

```output
["path", "a=b"] none
["a", "b", "c d"]
```

| Case | Error |
|---|---|
| a limit below 1 | `split_limit needs a whole number of 1 or more, got 0` |

## words

```text
fn string.words(self: string) -> list<string>
```

The pieces between spaces, tabs and line ends, however many stand together. There is never an empty one, which is where this differs from `split(" ")`.

```js
print("  so  many\nspaces ".words(), "a  b".split(" "), "".words())
```

```output
["so", "many", "spaces"] ["a", "", "b"] []
```

## lines

```text
fn string.lines(self: string) -> list<string>
```

The lines, without their line ends; `\n` and the Windows `\r\n` both end one. A line end at the very end of the string does not add an empty line, which is where this differs from `split("\n")`.

```js
print("one\ntwo\n".lines(), "one\ntwo\n".split("\n"), "".lines())
```

```output
["one", "two"] ["one", "two", ""] []
```

## chars

```text
fn string.chars(self: string) -> list<string>
```

A list with each character as a string of its own.

```js
print("añb".chars())
```

```output
["a", "ñ", "b"]
```

## codes, code_at, from_code

```text
fn string.codes(self: string) -> list<number>
fn string.code_at(self: string, index: number) -> number
fn from_code(code: number) -> string
```

The Unicode number, or code point, of every character and of the one at a position; and the character that has a number. `from_code` is a function of its own.

```js
print("añ".codes(), "añ".code_at(1), from_code(241))
let shifted = "khipu".codes().map(fn(code: number) -> string { return from_code(code + 1) })
print(shifted.join(""))
```

```output
[97, 241] 241 ñ
lijqv
```

| Case | Error |
|---|---|
| a position past the end | `index 5 is out of range, the length is 2` |
| a number no character has | `from_code needs the number of a Unicode character, got 55296` |

## graphemes, reversed

```text
fn string.graphemes(self: string) -> list<string>
fn string.reversed(self: string) -> string
```

What a reader sees as one character can be several code points: a letter with an accent of its own, a flag, a family. `graphemes` gives a list of these, by the rules of Unicode 17, and its length is the number of characters on the screen. `reversed` turns the string around without taking them apart.

```js
let text = "né👍🏽🇵🇪"
print(text.len(), text.graphemes().len(), text.graphemes())
print("stressed".reversed(), text.reversed())
```

```output
6 4 ["n", "é", "👍🏽", "🇵🇪"]
desserts 🇵🇪👍🏽én
```

## contains, starts_with, ends_with

```text
fn string.contains(self: string, part: string) -> bool
fn string.starts_with(self: string, part: string) -> bool
fn string.ends_with(self: string, part: string) -> bool
```

Whether the string has the part in it, at its start or at its end. Case matters. An empty part is in every string, so it gives `true`.

```js
let file = "report.csv"
print(file.contains("port"), file.starts_with("Report"), file.ends_with(".csv"), file.contains(""))
```

```output
true false true true
```

## strip_prefix, strip_suffix

```text
fn string.strip_prefix(self: string, prefix: string) -> string
fn string.strip_suffix(self: string, suffix: string) -> string
```

The string without the prefix it starts with, or the suffix it ends with, taken off once. A string that does not have it comes back as it was.

```js
print("v1.2".strip_prefix("v"), "1.2".strip_prefix("v"), "notes.txt".strip_suffix(".txt"))
```

```output
1.2 1.2 notes
```

## is_digit, is_letter, is_space, is_upper, is_lower

```text
fn string.is_digit(self: string) -> bool
fn string.is_letter(self: string) -> bool
fn string.is_space(self: string) -> bool
fn string.is_upper(self: string) -> bool
fn string.is_lower(self: string) -> bool
```

What a string, or one character of it, is made of. The first three ask it of every character: a digit from 0 to 9, a letter of any alphabet, or a space, tab or line end. An empty string is none of them. `is_upper` and `is_lower` need at least one letter of that case and none of the other, and pass over characters without case.

```js
print("2024".is_digit(), "2.5".is_digit(), "né".is_letter(), " \n".is_space(), "".is_space())
print("A-1".is_upper(), "Ab".is_upper(), "1".is_lower())
let letters = "a1 b2".chars().filter(fn(c: string) -> bool { return c.is_letter() })
print(letters)
```

```output
true false true true false
true false false
["a", "b"]
```

`is_digit` does not mean the string is a number: ask [`to_number`](#to_number) for that.

## replace

```text
fn string.replace(self: string, old: string, new: string) -> string
```

The string with every `old` replaced by `new`, from the left. When `old` is not there, or is empty, the string comes back as it was.

```js
print("a-b-c".replace("-", "+"), "aaa".replace("aa", "b"), "abc".replace("", "-"))
```

```output
a+b+c ba abc
```

## index_of, last_index_of, count

```text
fn string.index_of(self: string, part: string) -> number?
fn string.last_index_of(self: string, part: string) -> number?
fn string.count(self: string, part: string) -> number
```

The position of the first character of the first match and of the last one, or `none`; and how many matches there are, read from the left without overlap. An empty part is found by `index_of` at 0 and by `last_index_of` at the end, and `count` does not count it.

```js
print("héllo".index_of("l"), "héllo".last_index_of("l"), "héllo".index_of("z"))
print("banana".count("an"), "aaaa".count("aa"), "abc".count(""))
```

```output
2 3 none
2 2 0
```

## slice

```text
fn string.slice(self: string, start: number, end: number) -> string
```

The characters from `start` up to but not including `end`. A negative position counts back from the end. A position past either end stops at that end, and when `end` comes before `start` the result is empty, so no whole number is an error.

```js
let word = "khipu"
print(word.slice(1, 3), word.slice(-2, word.len()), word.slice(2, 99), "[" + word.slice(3, 1) + "]")
```

```output
hi pu ipu []
```

| Case | Error |
|---|---|
| a position that is not whole | `slice needs a whole number, got 0.5` |

## repeat

```text
fn string.repeat(self: string, count: number) -> string
```

The string that many times over.

```js
print("ab".repeat(3), "[" + "ab".repeat(0) + "]")
```

```output
ababab []
```

| Case | Error |
|---|---|
| a count below 0 | `repeat needs a count of 0 or more, got -1` |
| a count that is not whole | `repeat needs a whole number, got 1.5` |
| a result over 1 GB | `repeat would make a string longer than 1 GB` |

## pad_start, pad_end, center

```text
fn string.pad_start(self: string, width: number, fill: string) -> string
fn string.pad_end(self: string, width: number, fill: string) -> string
fn string.center(self: string, width: number, fill: string) -> string
```

The string made `width` characters long by repeating `fill` before it, after it or on both sides. `center` puts the odd one at the end. A string that is that long already comes back as it was; nothing is cut.

```js
print("7".pad_start(3, "0"), "1234".pad_start(3, "0"), "[" + "title".center(10, " ") + "]")
for row in [["tea", "3.50"], ["coffee", "12.00"]] {
    print(row[0].pad_end(10, ".") + row[1].pad_start(6, "."))
}
```

```output
007 1234 [  title   ]
tea.........3.50
coffee.....12.00
```

| Case | Error |
|---|---|
| an empty `fill` | `pad_start needs a string to fill with, got an empty one` |
| a width below 0 | `pad_end needs a whole number of 0 or more, got -1` |
| a result over 1 GB | `center would make a string longer than 1 GB` |

## wrap, dedent

```text
fn string.wrap(self: string, width: number) -> list<string>
fn string.dedent(self: string) -> string
```

`wrap` gives the text as lines of at most `width` characters, broken between words, with one space where there were several. A word that is too long is cut. Line ends in the text stay, so an empty line between paragraphs is an empty line in the list. `dedent` takes away the spaces or tabs that every line begins with, and leaves lines of nothing but spaces empty.

```js
for line in "A khipu is a record kept in knotted cords.".wrap(16) {
    print("| " + line.pad_end(16, " ") + " |")
}
print("    if ready {\n        go()\n    }".dedent())
```

```output
| A khipu is a     |
| record kept in   |
| knotted cords.   |
if ready {
    go()
}
```

| Case | Error |
|---|---|
| a width below 1 | `wrap needs a whole number of 1 or more, got 0` |

## slug

```text
fn string.slug(self: string) -> string
```

The string as a part of an address or a file name: in lower case, with the accents taken off Latin letters, apostrophes left out, and one `-` for everything else between letters and digits. Letters of other alphabets stay as they are. The result can be empty, and two titles can give the same one.

```js
print("Crème Brûlée, 2 ways!".slug(), "Don't panic".slug(), "Привет, мир".slug())
```

```output
creme-brulee-2-ways dont-panic привет-мир
```

## to_number

```text
fn string.to_number(self: string) -> number?
```

The number the string holds, or `none` if it does not hold exactly one. Spaces around it are allowed. A sign, a decimal point and an exponent are read; hexadecimal, underscores, `inf` and `NaN` are not.

```js
print(" 42 ".to_number(), "-1.5e3".to_number(), "12px".to_number(), "".to_number(), "0x10".to_number())
print("7".to_number() ?? 0)
```

```output
42 -1500 none none none
7
```

## to_bytes

```text
fn string.to_bytes(self: string) -> bytes
```

The string's UTF-8 encoding, as [bytes](bytes.md).

```js
print("é".to_bytes(), "é".to_bytes()[0])
```

```output
<2 bytes> 195
```

## to_string

```text
fn string.to_string(self: string) -> string
```

The string itself. It is there so that code handling numbers, bools and strings alike can call `to_string` on all of them.

```js
print("same".to_string() == "same")
```

```output
true
```
