# Regular expressions

`Regex` finds text by a pattern. The time a search takes grows with the length of the text, and with nothing else: there is no pattern and no text for which it explodes, so a server can match what strangers send. The price is that a few things other engines have are missing; [they are listed below](#what-is-not-supported).

```js
let date = Regex.compile("(\\d{4})-(\\d\\d)-(\\d\\d)")
print(date.matches("due 2026-12-24"), date.replace("due 2026-12-24", "$3.$2.$1"))
```

```output
true due 24.12.2026
```

A `\` in a Khipu string is written `\\`, so the pattern `\d` is `"\\d"`. The tables on this page show the patterns themselves.

## compile

```text
fn Regex.compile(pattern: string) -> Regex
```

The pattern, ready to use. The value has one field, `pattern`; it can be kept in a variable or a struct and sent to a task. The compiled form is kept beside it for the 32 patterns a worker used last, so compiling the same pattern again costs next to nothing.

```js
let word = Regex.compile("\\w+")
print(word.pattern, word.find_all("one two").len())
```

```output
\w+ 2
```

A pattern that is wrong is an error with the place in it. When the pattern is written in the call, `khipu check` finds it before the program runs:

```js
let broken = Regex.compile("(\\d+")
```

```error
error[K406]: wrong pattern at character 1, '(\d+': this '(' is never closed, write \( for the character
 --> main.kp:1
  |
1 | let broken = Regex.compile("(\\d+")
  | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

| Case | Error |
|---|---|
| a pattern that cannot be read | `wrong pattern at character 3, '+': there is nothing to repeat before this '+', ...` |
| a pattern of more than about 10,000 parts, where `a{500}` counts as 500 | `wrong pattern: it is too large once its counted repeats are written out` |

## escape

```text
fn Regex.escape(text: string) -> string
```

A pattern that matches exactly this text, for putting a user's words inside a larger pattern.

```js
let wanted = "1+1"
print(Regex.escape(wanted), Regex.compile("^" + Regex.escape(wanted) + "=").matches("1+1=2"))
```

```output
1\+1 true
```

## matches

```text
fn Regex.matches(self, text: string) -> bool
```

Whether the pattern is found anywhere in the text. To ask about the whole text, put the pattern between `^` and `$`.

```js
print(Regex.compile("\\d+").matches("room 12"), Regex.compile("^\\d+$").matches("room 12"))
```

```output
true false
```

## find

```text
fn Regex.find(self, text: string) -> Match?
```

The first match, or `none`. A `Match` has these fields:

| Field | Holds |
|---|---|
| `text` | the text that was matched |
| `start`, `end` | where it starts and where it ends, counted in characters as `string.slice` counts them |
| `groups` | the text of each group by its number, with the whole match as number 0; `none` for a group that took no part |
| `pattern` | the pattern it was found with |

```js
let found = Regex.compile("(\\w+)@(\\w+)(\\.\\w+)?").find("write to ada@home now")
print(found?.text, found?.start, found?.end)
print(found?.groups)
print(Regex.compile("x").find("abc"))
```

```output
ada@home 9 17
["ada@home", "ada", "home", none]
none
```

## Match.group

```text
fn Match.group(self, name: string) -> string?
```

The text of the group with this name, or `none` when the group took no part in the match.

```js
let found = Regex.compile("(?<key>\\w+)=(?<value>\\w*)").find("size=12")
print(found?.group("key"), found?.group("value"))
```

```output
size 12
```

| Case | Error |
|---|---|
| a name the pattern does not have | `the pattern has no group 'size'` |

## find_all

```text
fn Regex.find_all(self, text: string) -> list<Match>
```

Every match from left to right, each starting where the one before it ended or later. After a match of the empty text the search goes on one character further. Each match is a search of its own, and so it is in `replace`, `replace_with` and `split`: a pattern whose end may lie far away, such as `a(.*z)?`, can read the rest of the text again for every match, which on a text of only `a` takes time that grows with the square of its length. Bound the length of a stranger's text for such a pattern.

```js
for found in Regex.compile("[A-Z]\\w*").find_all("Ada met Grace") {
    print(found.start, found.text)
}
```

```output
0 Ada
8 Grace
```

## replace, replace_with

```text
fn Regex.replace(self, text: string, with: string) -> string
fn Regex.replace_with(self, text: string, with: fn(Match) -> string) -> string
```

The text with every match replaced. In the `with` of `replace`, `$1` stands for the text of group 1, `$0` for the whole match, `${name}` or `${1}` for a group where a letter or digit follows, and `$$` for a `$`. A group that took no part gives nothing. In a Khipu string `${` starts a value to put in, so the group is written `"\${name}"`.

```js
let name = Regex.compile("(?<first>\\w+) (?<last>\\w+)")
print(name.replace("Ada Lovelace", "$2, $1"))
print(name.replace("Ada Lovelace", "\${last}_\${first}"))
```

```output
Lovelace, Ada
Lovelace_Ada
```

`replace_with` calls a function with each match and puts in what it gives. Use it also for text from outside, in which a `$` should stay a `$`.

```js
print(Regex.compile("\\d+").replace_with("3 of 12", fn(found) { return "<" + found.text + ">" }))
```

```output
<3> of <12>
```

| Case | Error |
|---|---|
| a group the pattern does not have | `the pattern has no group '7'` |
| a `${` without its `}` | `'${' is never closed in the replacement '${name'` |

## split

```text
fn Regex.split(self, text: string) -> list<string>
```

The pieces between the matches. Two matches in a row give an empty string between them, as with `string.split`; a match of the empty text splits between two characters but not at the ends.

```js
print(Regex.compile("\\s*[,;]\\s*").split("a , b;c"), Regex.compile("").split("abc"))
```

```output
["a", "b", "c"] ["a", "b", "c"]
```

## The syntax

A character that is not in these tables stands for itself.

| Characters | Match |
|---|---|
| `.` | any character but a line end `\n` |
| `[abc]`, `[a-z0-9]` | one of these characters |
| `[^abc]` | a character that is none of these, line ends included |
| `\d`, `\D` | a digit `0` to `9`; anything else |
| `\w`, `\W` | a letter or digit of any alphabet, or `_`; anything else |
| `\s`, `\S` | a space, tab, line end or another of Unicode's spaces; anything else |
| `\n` `\r` `\t` `\f` `\v` `\0` | line end, carriage return, tab, form feed, vertical tab, zero |
| `\x41`, `\u0041`, `\u{1f600}` | the character with this number |
| `\.`, `\*`, `\\` and so on | the character after the `\`, for any that is not a letter or a digit |

Inside `[...]` only `]`, `\`, a `-` between two characters and a `^` at the start mean something. A `]` at the start and a `-` at an end stand for themselves, and `[\b]` is a backspace.

| Places | Match |
|---|---|
| `^`, `$` | the start and the end of the text; with the flag `m`, of each line |
| `\A`, `\z` | the start and the end of the text, whatever the flags |
| `\b`, `\B` | where a word starts or ends; anywhere else |

`$` is the very end: `^\d+$` does not match `"12\n"`.

| Repeats and choices | Match |
|---|---|
| `a*`, `a+`, `a?` | any number, one or more, none or one, as many as possible |
| `a{3}`, `a{2,}`, `a{2,5}`, `a{,5}` | exactly 3, 2 or more, 2 to 5, up to 5 |
| `a*?`, `a+?`, `a??`, `a{2,5}?` | the same, as few as possible |
| `ab\|cd` | the left side, or else the right one |

A `{` that does not start a count stands for itself.

| Groups | Do |
|---|---|
| `(...)` | keep a part together and remember its text |
| `(?<name>...)`, `(?P<name>...)` | the same, with a name of `a-z`, `A-Z`, `0-9` and `_` |
| `(?:...)` | keep a part together only |

| Flags | Do |
|---|---|
| `(?i)` | upper and lower case are the same, by Unicode's simple case folding: `ß` matches `ẞ` but not `ss` |
| `(?m)` | `^` and `$` match at every line |
| `(?s)` | `.` matches a line end too |
| `(?x)` | spaces in the pattern mean nothing, and `#` starts a comment up to the line end |

A flag holds to the end of the group it stands in. Several are written together, `(?im)`, a `-` turns off the ones after it, `(?i-s)`, and `(?i:...)` sets them for one group.

## Which match is found

The match that starts first. Of those that start there it is the one a reader would find by trying: a choice prefers its left side, and a repeat takes as many as it can, or as few with `?`. So `a|ab` finds `a` in `"ab"`, as in Perl, Python and JavaScript. A group inside a repeat holds what it matched last. A round of a repeat that matches the empty text does not count, unless it is the first, and then it is the only one.

## What is not supported

A backreference such as `\1`, and looking ahead or behind with `(?=...)`, `(?!...)`, `(?<=...)` and `(?<!...)`, cannot be matched in time that grows only with the text, so they are errors that say so. Possessive repeats `a*+` and atomic groups `(?>...)` steer a search that tries one way after the other, which this one does not. `\p{...}` and `[:alpha:]` are missing too; write `\w` or a range.
