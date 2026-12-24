use crate::error::Error;
use crate::testing::{error, number, string};

fn message(source: &str) -> (usize, String) {
    let Error { line, message, .. } = error(source);
    (line, message)
}

#[test]
fn a_let_takes_a_value_apart() {
    let source = "struct Point {
    x: number
    y: number
}
let p = Point { x: 1, y: 2 }
let Point { x, y: down } = p
let { name, at: { x: far }, \"b c\": _ } = { name: \"n\", at: Point { x: 30, y: 4 }, \"b c\": 5 }
let [a, [b, ..], ..rest, z] = [[1], [200, 0], 3, 4, 5]
let [_, _] = [1, 2]
\"${x} ${down} ${name} ${far} ${a} ${b} ${rest} ${z}\"";
    assert_eq!(string(source), "1 2 n 30 [1] 200 [3, 4] 5");
    let inside = "fn f(pair: list<number>) -> number {
    let [a, b] = pair
    let more = fn() { return a * 10 + b }
    return more()
}
f([4, 2])";
    assert_eq!(number(inside), 42.0);
}

#[test]
fn a_for_takes_each_item_apart() {
    let source = "let total = 0
for { n, by: [first, ..] } in [{ n: 1, by: [2, 3] }, { n: 10, by: [4] }] {
    if n == 0 { continue }
    total = total + n * first
}
let kept = []
for [a, b] in [[1, 2], [3, 4]] {
    kept.push(fn() { return a * b })
}
total + 100 * kept[0]() + 1000 * kept[1]()";
    assert_eq!(number(source), 12242.0);
}

#[test]
fn if_let_and_while_let_run_when_the_pattern_fits() {
    let source = "enum Shape {
    Circle(number)
    Empty
}
fn f(shape: Shape?, more: number?) -> string {
    if let Circle(r) = shape {
        return \"circle ${r}\"
    } else if let n = more {
        return \"more ${n + 1}\"
    } else if shape == none {
        return \"none\"
    } else {
        return \"else\"
    }
}
let left = [3, 2, 1]
let sum = 0
while let [first, ..rest] = left {
    if first == 1 { break }
    sum = sum + first
    left = rest
}
[f(Shape.Circle(2), 1), f(none, 1), f(none, none), f(Shape.Empty, none), \"${sum}\"].join(\", \")";
    assert_eq!(string(source), "circle 2, more 2, none, else, 5");
}

#[test]
fn a_value_that_cannot_be_taken_apart_is_named() {
    for (source, line, text) in [
        (
            "let x = 1\nlet Some(y) = x",
            2,
            "only names, fields and items can be taken apart here, use 'if let' or match for a value that may not fit",
        ),
        (
            "let { a: 1 } = { a: 1 }",
            1,
            "only names, fields and items can be taken apart here, use 'if let' or match for a value that may not fit",
        ),
        ("let [a, b] = 5", 1, "cannot take number apart as a list"),
        (
            "let v: any = \"ab\"\n\nlet [a, b] = v",
            3,
            "cannot take string apart as a list",
        ),
        (
            "let [a, b] = [1]",
            1,
            "the pattern takes 2 items apart, but the list has 1",
        ),
        (
            "let [a] = [1, 2]",
            1,
            "the pattern takes 1 item apart, but the list has 2",
        ),
        (
            "let [a, ..] = []",
            1,
            "the pattern takes 1 or more items apart, but the list has 0",
        ),
        (
            "struct P {\n    x: number\n}\nlet P { x } = 5",
            4,
            "the value taken apart should be P, got number",
        ),
        (
            "struct P {\n    x: number\n}\nlet { y } = P { x: 1 }",
            4,
            "P has no field 'y'",
        ),
        (
            "let { a, b: a } = { a: 1, b: 2 }",
            1,
            "the name 'a' is listed twice",
        ),
        (
            "let n = 5\nif let m = n {\n    print(m)\n}",
            2,
            "this pattern takes every value, so there is nothing to test, use a plain 'let'",
        ),
        (
            "struct P {\n    x: number\n}\nlet p = P { x: 1 }\nwhile let { x } = p {\n    print(x)\n}",
            5,
            "this pattern takes every value, so there is nothing to test, use a plain 'let'",
        ),
    ] {
        assert_eq!(message(source), (line, text.to_string()), "{source}");
    }
}
