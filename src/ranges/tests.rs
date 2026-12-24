use crate::testing::{boolean, error, number, run, string};

#[test]
fn a_range_is_a_list_that_ends_before_or_at_its_end() {
    let shown = |range: &str| string(&format!("\"${{{range}}}\""));
    assert_eq!(shown("0..4"), "[0, 1, 2, 3]");
    assert_eq!(shown("0..=4"), "[0, 1, 2, 3, 4]");
    assert_eq!(shown("-2..1 + 1"), "[-2, -1, 0, 1]");
    assert_eq!(shown("0..10 by 4"), "[0, 4, 8]");
    assert_eq!(shown("0..=8 by 4"), "[0, 4, 8]");
    assert_eq!(shown("3..0 by -1"), "[3, 2, 1]");
    assert_eq!(shown("3..=0 by -1"), "[3, 2, 1, 0]");
    assert_eq!(shown("3..0"), "[]");
    assert_eq!(shown("0..3 by -1"), "[]");
    assert!(boolean("(0..=4) == range(5)"));
    assert!(boolean("let r = 1..5\nr.contains(3) && !r.contains(5)"));
    assert!(boolean("let by = 2\n(0..by by by).len() == 1"));
}

#[test]
fn a_loop_over_a_range_takes_the_turns_the_list_has() {
    let loops = "fn walk(first: number, to: number) -> number {
    let sum = 0
    for i in RANGE {
        if i == 3 {
            continue
        }
        sum = sum * 3 + i
    }
    return sum
}
fn listed(first: number, to: number) -> number {
    let sum = 0
    let items = RANGE
    for i in items {
        if i == 3 {
            continue
        }
        sum = sum * 3 + i
    }
    return sum
}
let wrong = 0
for round in 0..70 {
    for first in -4..=4 {
        for to in -4..=4 {
            if walk(first, to) != listed(first, to) {
                wrong = wrong + 1
            }
        }
    }
}
wrong";
    for range in [
        "first..to",
        "first..=to",
        "first..to by 2",
        "first..=to by 2",
        "first..to by 3",
        "first..to by -1",
        "first..=to by -1",
        "first..=to by -2",
        "first..to by -3",
        "first..to by to - 5",
    ] {
        assert_eq!(number(&loops.replace("RANGE", range)), 0.0, "{range}");
    }
}

#[test]
fn a_range_is_as_native_as_a_call_of_range() {
    let program = "fn NAME(n: number) -> number {
    let total = 0
    for i in RANGE {
        total = total + i
    }
    return total
}
NAME(1000)";
    for (name, range, total) in [
        ("range_open", "0..n", 499_500.0),
        ("range_closed", "0..=n", 500_500.0),
        ("range_by", "0..n by 2", 249_500.0),
        ("range_down", "n..0 by -1", 500_500.0),
    ] {
        let program = program.replace("NAME", name).replace("RANGE", range);
        assert_eq!(number(&program), total, "{range}");
        assert!(crate::native::compiled(name), "{range}");
    }
}

#[test]
fn a_range_says_what_it_cannot_do() {
    for (source, line, message) in [
        ("\nlet r = 0..\"a\"", 2, "a range needs numbers, got string"),
        (
            "\nfor i in 0..[1] {\n}",
            2,
            "a range needs numbers, got list<number>",
        ),
        (
            "fn f(n: number?) {\n    return 0..=n\n}",
            2,
            "a range needs numbers, got number? (it might be none, use ?? to give a fallback)",
        ),
        (
            "fn f(x) {\n    return 0..x\n}\nf(\"a\")",
            2,
            "a range needs numbers, got string",
        ),
        (
            "fn f(x) {\n    for i in 0..x by 2 {\n    }\n}\nf(true)",
            2,
            "a range needs numbers, got bool",
        ),
        ("\nlet r = 0..1.5", 2, "range needs whole numbers"),
        (
            "\nfor i in 0..5 by 0.5 {\n}",
            2,
            "range needs whole numbers",
        ),
        ("\nfor i in 0..5 by 0 {\n}", 2, "a range cannot go by 0"),
        ("\nlet r = 0..5 by 0", 2, "a range cannot go by 0"),
        (
            "\nlet r = 0..1000000000 by 2",
            2,
            "a range with 'by' would make a list larger than 1 GB",
        ),
        ("\nlet x = [1][0..1 by 1]", 2, "expected ']', got 'by'"),
        (
            "\nlet x = [1][..=\"a\"]",
            2,
            "a slice needs numbers, got string",
        ),
        ("\nlet r = 1..2..3", 2, "unexpected '..'"),
        ("\nlet r = 1..", 2, "unexpected end of input"),
    ] {
        let found = error(source);
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, message),
            "{source}"
        );
    }
}

#[test]
fn a_slice_is_written_like_a_range() {
    let shown = |slice: &str| {
        string(&format!(
            "let xs = [1, 2, 3, 4]\nlet word = \"héllo\"\nlet n = 2\n\"${{{slice}}}\""
        ))
    };
    assert_eq!(shown("xs[1..3]"), "[2, 3]");
    assert_eq!(shown("xs[1..=n]"), "[2, 3]");
    assert_eq!(shown("xs[n..]"), "[3, 4]");
    assert_eq!(shown("xs[..n]"), "[1, 2]");
    assert_eq!(shown("xs[..]"), "[1, 2, 3, 4]");
    assert_eq!(shown("xs[-2..]"), "[3, 4]");
    assert_eq!(shown("xs[..-1]"), "[1, 2, 3]");
    assert_eq!(shown("xs[..=-1]"), "[1, 2, 3, 4]");
    assert_eq!(shown("xs[1..=-2]"), "[2, 3]");
    assert_eq!(shown("word[1..3]"), "él");
    assert_eq!(shown("word[..=0] + word[3..]"), "hlo");
    assert_eq!(shown("word[1..][0]"), "é");
    assert!(run("let b = bytes([1, 2, 3])[1..]\nlet n: number = b[0]").is_ok());
    assert_eq!(
        error("let a: string = [1, 2][0..1]").message,
        "'a' should be string, got list<number>"
    );
}

#[test]
fn a_loop_with_two_names_gives_the_place_too() {
    assert_eq!(
        string(
            "let out = \"\"\nfor i, x in [\"a\", \"b\"] {\n    out = \"${out}${i + 1}${x} \"\n}\nout"
        ),
        "1a 2b "
    );
    assert_eq!(
        string(
            "let out = \"\"\nfor i, c in \"né\" {\n    out = \"${out}${i}${c.upper()}\"\n}\nout"
        ),
        "0N1É"
    );
    assert_eq!(
        string(
            "let out = \"\"\nfor name, value in { a: 1, \"b c\": none } {\n    out = \"${out}${name.upper()}=${value};\"\n}\nout"
        ),
        "A=1;B C=none;"
    );
    assert_eq!(
        string(
            "fn walk(x) {\n    let out = \"\"\n    for a, b in x {\n        out = \"${out}${a}${b}\"\n    }\n    return out\n}\n\"${walk([5, 6])} ${walk(\"xy\")} ${walk({ k: 7 })}\""
        ),
        "0516 0x1y k7"
    );
    assert_eq!(
        number(
            "let sum = 0\nfor i, x in 5..8 {\n    if i == 1 {\n        continue\n    }\n    sum = sum + i * x\n}\nsum"
        ),
        14.0
    );
    assert_eq!(
        number(
            "let xs = [1, 2]\nlet sum = 0\nfor i, x in xs {\n    if i < 4 {\n        xs.push(x)\n    }\n    sum = sum + i\n}\nsum"
        ),
        15.0
    );
    assert_eq!(
        number(
            "let xs = [1, 2]\nlet sum = 0\nfor i, xs in xs {\n    for i, y in [xs, xs] {\n        sum = sum + i * y\n    }\n    sum = sum + 10 * i\n}\nsum"
        ),
        13.0
    );
    assert_eq!(
        number(
            "let makes = []\nfor i, x in [3, 4] {\n    push(makes, fn() {\n        return i * x\n    })\n}\nmakes[1]()"
        ),
        4.0
    );
}

#[test]
fn a_loop_with_two_names_over_a_list_is_native() {
    let program = "fn paired_total(xs: list<number>) -> number {
    let total = 0
    for i, x in xs {
        if i % 2 == 0 {
            continue
        }
        total = total + i * x
    }
    return total
}
let xs = [1, 2, 3, 4]
let total = 0
for i in 0..100 {
    total = paired_total(xs)
}
total";
    assert_eq!(number(program), 14.0);
    assert!(crate::native::compiled("paired_total"));
    let points = "struct PairedPoint {
    x: number
}
fn paired_points(ps: list<PairedPoint>) -> number {
    let total = 0
    for i, p in ps {
        total = total + i * p.x
    }
    return total
}
let ps = [PairedPoint { x: 5 }, PairedPoint { x: 6 }]
let total = 0
for i in 0..100 {
    total = paired_points(ps)
}
total";
    assert_eq!(number(points), 6.0);
    assert!(crate::native::compiled("paired_points"));
}

#[test]
fn a_loop_with_two_names_says_what_it_needs() {
    for (source, line, message) in [
        (
            "\nfor a, b in 5 {\n}",
            2,
            "for needs a list, a string or a record, got number",
        ),
        (
            "fn f(x) {\n    for a, b in x {\n    }\n}\nf(none)",
            2,
            "for needs a list, a string or a record, got none",
        ),
        ("\nfor a, a in [1] {\n}", 2, "'a' is listed twice"),
        (
            "\nfor i, x in [\"a\"] {\n    let n: number = x\n}",
            3,
            "'n' should be number, got string",
        ),
        (
            "\nfor k, v in { a: 1 } {\n    let n: number = k\n}",
            3,
            "'n' should be number, got string",
        ),
    ] {
        let found = error(source);
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, message),
            "{source}"
        );
    }
}

#[test]
fn a_loop_with_an_index_reads_it_from_the_turns_of_its_own_loop() {
    let program = "let seen = []
for i, x in [\"a\", \"b\", \"c\"] {
    if i == 0 {
        continue
    }
    for j, y in \"xyz\" {
        if j == 1 {
            break
        }
        let i = i * 10
        push(seen, \"${i}${j}${x}${y}\")
    }
    for name, value in { p: i, q: x } {
        i = i + 1
        push(seen, \"${name}${value}${i}\")
    }
}
seen.join(\" \")";
    assert_eq!(string(program), "100bx p12 qb3 200cx p23 qc4");
}
