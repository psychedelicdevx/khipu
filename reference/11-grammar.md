# 11. Grammar

The whole grammar of Khipu on one page. The other chapters say what each part means; this one says only what may be written. `python3 scripts/check-grammar.py` reads the rules below and compares them with the parser, on every program in this repository and on damaged copies of them.

## How to read it

| Written | Means |
|---|---|
| `"let"` | exactly this text |
| `a b` | `a`, then `b` |
| `a \| b` | `a` or `b` |
| `[ a ]` | `a` or nothing |
| `{ a }` | `a` any number of times, or not at all |
| `(* ... *)` | a remark |

`name`, `number`, `string` and `newline` are tokens, described under [Tokens](#tokens). Spaces, tabs, carriage returns and comments may stand between any two tokens and mean nothing. The end of a line does mean something, so the rules name every place where one may stand: `newline` where there must be one, `lines` where there may be any number.

```ebnf
lines = { newline } ;
```

## Statements

```ebnf
program    = [ statement ] { newline [ statement ] } ;
block      = "{" [ statement ] { newline [ statement ] } "}" ;

statement  = let | assignment | if | while | for | "break" | "continue" | return
           | function | struct | enum | typename | import | test | select | expression ;

let        = "let" ( name [ ":" type ] | apart ) "=" expression ;
assignment = target ( "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" ) expression ;
target     = name | postfix "." name | postfix index | "(" target ")" ;

if         = "if" ask block [ "else" ( block | if ) ] ;
while      = "while" ask block ;
ask        = condition | "let" pattern "=" condition ;
for        = "for" ( name [ "," name ] | apart ) "in" condition block ;
return     = "return" [ expression ] ;

import     = "import" ( name | "{" names "}" ) "from" string ;
names      = lines name lines { "," lines name lines } ;

test       = "test" string [ "fails" string ] block
           | ( "before" | "after" ) block ;

select     = "select" "{" lines receiver { receiver } "}" ;
receiver   = [ name "=" ] "receive" "(" expression ")" "=>" ( block | statement )
             lines [ "," ] lines ;
```

## Functions

```ebnf
function   = "fn" name signature ( block | clauses [ lines block ] ) ;
closure    = "fn" signature ( block | clauses lines block ) ;

signature  = [ generics ] "(" [ parameters ] ")" [ "->" type ] ;
generics   = "<" name { "," name } ">" ;
parameters = parameter { "," parameter } { "," defaulted } | defaulted { "," defaulted } ;
parameter  = name [ ":" type ] ;
defaulted  = parameter "=" expression ;

clauses    = lines clause { lines clause } ;
clause     = "requires" condition
           | "ensures" condition
           | "example" condition
           | "costs" amount
           | "uses" ( "none" | name { "," name } ) ;
amount     = condition ;     (* starts with a number or a name *)
```

## Structs and enums

```ebnf
struct     = "struct" name [ generics ] "{" lines { member lines [ "," ] lines } "}" ;
member     = name ":" type [ "=" expression ] | function ;

enum       = "enum" name [ generics ] "{" lines { variant lines [ "," ] lines } "}" ;
variant    = name [ "(" type { "," type } ")" ] ;
```

## Types

```ebnf
typename   = "type" name "=" type ;     (* at the top level only *)
type       = plain [ "?" ] ;
plain      = name [ "<" type { "," type } ">" ]
           | "none"
           | "fn" "(" [ type { "," type } ] ")" [ "->" type ] ;
```

`number`, `bool`, `string`, `any`, `list`, `map`, `set`, `record`, `bytes` and `channel` are names here, not keywords.

## Expressions

From the operator that binds loosest to the one that binds tightest. Those between two values group to the left.

```ebnf
expression = spread { lines "|>" postfix } ;
spread     = coalesce [ range ] ;
range      = ( ".." | "..=" ) coalesce [ "by" coalesce ] ;
coalesce   = or { "??" or } ;
or         = and { "||" and } ;
and        = equality { "&&" equality } ;
equality   = comparison { ( "==" | "!=" ) comparison } ;
comparison = bitor { ( "<" | "<=" | ">" | ">=" ) bitor } ;
bitor      = bitxor { "|" bitxor } ;
bitxor     = bitand { "^" bitand } ;
bitand     = shift { "&" shift } ;
shift      = sum { ( "<<" | ">>" ) sum } ;
sum        = product { ( "+" | "-" ) product } ;
product    = unary { ( "*" | "/" | "%" ) unary } ;
unary      = { "-" | "!" | "~" } postfix ;
postfix    = primary { arguments | index | "." name | "?." name } ;

primary    = number | string | "true" | "false" | "none" | "?" | name
           | list | map | record | literal | group | match | closure ;

arguments  = "(" lines [ argument lines { "," lines argument lines } [ "," lines ] ] ")" ;
argument   = [ name ":" ] expression ;
index      = "[" ( coalesce { lines "|>" postfix } | slice ) "]" ;
slice      = [ coalesce ] ( ".." [ coalesce ] | "..=" coalesce ) ;
list       = "[" items "]" ;
map        = "[" ":" "]"
           | "[" lines entry lines { "," lines entry lines } [ "," lines ] "]" ;
entry      = expression ":" expression ;
items      = lines [ expression lines { "," lines expression lines } [ "," lines ] ] ;
group      = "(" expression ")" ;

record     = "{" lines [ field lines { "," lines field lines } [ "," lines ] ] "}" ;
field      = ( name | string ) ":" expression ;
literal    = name "{" lines [ part lines { "," lines part lines } [ "," lines ] ] "}" ;
part       = name ":" expression ;

condition  = expression ;     (* without a bare literal, see below *)
```

## Match

```ebnf
match      = "match" condition "{" lines { arm lines [ "," ] lines } "}" ;
arm        = pattern [ "if" expression ] "=>"
             ( block | expression | return | "break" | "continue" ) ;

pattern    = single { "|" lines single } ;
single     = signed [ ( ".." | "..=" ) signed ]
           | string | "true" | "false" | "none"
           | name [ "." name ] [ "(" pattern { "," pattern } ")" ]
           | apart ;
signed     = [ "-" ] number ;

apart      = shape | inner | row ;
shape      = name inner ;
inner      = "{" lines [ entry lines { "," lines entry lines } [ "," lines ] ] "}" ;
entry      = name | ( name | string ) ":" pattern ;
row        = "[" lines [ place lines { "," lines place lines } [ "," lines ] ] "]" ;
place      = pattern | ".." [ name ] ;
```

A name alone that starts with a small letter takes the value, `_` takes anything, and a name that starts with a capital letter is a variant. Only a variant can be followed by patterns in parentheses, and only a name that starts with a capital letter by fields in `{ }`.

The `apart` of a `let` or a `for` is made of names, `_`, fields and items only, at every depth: `let { a: 1 } = r` is an error. A list pattern has one `..` at most, both sides of a `|` bind the same names, and a range has to hold a number.

## Tokens

These are made of characters, with nothing between them.

```text
name          = ( letter | "_" ) { letter | digit | "_" } ;    not one of the keywords
number        = digits [ "." [ digits ] ] [ ( "e" | "E" ) [ "+" | "-" ] digits ]
              | "0x" hex { [ "_" ] hex } | "0o" octal { [ "_" ] octal } | "0b" bit { [ "_" ] bit } ;
digits        = digit { [ "_" ] digit } ;                      no letter, digit, "_" or single "." may follow a number
string        = '"' { character | escape | interpolation } '"'      on one line
              | '''"""''' { character | escape | interpolation } '''"""'''
              | 'r"' { character } '"' | '''r"""''' { character } '''"""''' ;
escape        = "\" ( "n" | "r" | "t" | "0" | '"' | "\" | "$" | "u{" hex { hex } "}" ) ;
interpolation = "${" expression "}" ;                          on one line
newline       = the end of a line ;
comment       = "//" { character }                             up to the end of the line
              | "/*" { character | comment } "*/"              only comments of this second kind nest
              | "#!" { character } ;                           on the first line only
```

The keywords are `break`, `continue`, `else`, `enum`, `false`, `fn`, `for`, `if`, `import`, `in`, `let`, `match`, `none`, `return`, `struct`, `true` and `while`. Words such as `from`, `test`, `select`, `type`, `by`, `requires` and `uses` are names that mean something only where a rule above asks for them. [Lexical structure](01-lexical-structure.md) has the details.

A `string` after `import`, `test` and `fails`, in a pattern and as the name of a field cannot have an `interpolation`.

## What the rules do not say

Five places where the rules allow two readings, and which one is taken:

- **A `{` after a condition opens the block.** In a `condition`, `Point { x: 1 }` is not a struct literal unless it stands inside `(`, `[` or `{`. So `if p == Point { x: 1 } {` is an error and `if p == (Point { x: 1 }) {` is not.
- **A `{` after `=>` opens a block,** never a record. Write `=> ({ a: 1 })` for a record.
- **A `{` after the clauses of a function opens its body,** also on a later line.
- **A line that starts with `uses`, `requires`, `ensures`, `example` or `costs` right after the clauses of a function is one more clause,** not a new statement after a function without a body.
- **A name followed by `{` is a struct literal only if it starts with a capital letter.** A struct must have such a name.

Some programs that follow the rules are still turned away while they are read:

- `return` stands only in a function, `break` and `continue` only in a loop, and `test` only at the top level. `costs` and `example` belong to functions at the top level and to methods.
- A function without a body stands at the top level or is a method.
- `costs` takes only sums and products of numbers, parameters, `len(...)` and `log(...)`. `uses` takes only the [effects](05-functions-and-contracts.md#uses) there are.
- A parameter, type parameter, field, method, variant, effect or plain key of a map is not listed twice, and neither is `uses` or `costs`.
- `list` and `set` take one type or none, `map` two or none, and the other built-in types none.
- Nesting ends at [200 levels](01-lexical-structure.md#line-numbers).

What a program must fulfil after that, such as names that exist and types that fit, is in [Types](02-types.md).
