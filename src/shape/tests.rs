use crate::testing::{error, number, string};

const SHAPES: &str = "enum Shape {
    Circle(number)
    Rect(number, number)
    Empty
}
enum Found {
    Some(Shape)
    Pair(Shape, bool)
    Nothing
}
";

fn shown(found: &str, arms: &str) -> String {
    string(&format!(
        "{SHAPES}fn f(found: Found) -> string {{\n    return match found {{\n{arms}\n    }}\n}}\nf({found})"
    ))
}

fn refused(arms: &str) -> (i64, String) {
    let error = error(&format!(
        "{SHAPES}fn f(found: Found) {{\n    match found {{\n{arms}\n    }}\n}}"
    ));
    (error.line as i64 - 13, error.message)
}

#[test]
fn a_pattern_looks_inside_a_variant() {
    let arms = "Some(Circle(0)) => \"dot\"
Some(Circle(r)) => \"circle ${r}\"
Some(Shape.Rect(w, h)) => \"${w} by ${h}\"
Pair(Circle(r), true) => \"on ${r}\"
Pair(_, on) => \"pair ${on}\"
Some(Empty) => \"empty\"
Nothing => \"nothing\"";
    for (found, expected) in [
        ("Found.Some(Shape.Circle(0))", "dot"),
        ("Found.Some(Shape.Circle(2))", "circle 2"),
        ("Found.Some(Shape.Rect(3, 4))", "3 by 4"),
        ("Found.Some(Shape.Empty)", "empty"),
        ("Found.Pair(Shape.Circle(5), true)", "on 5"),
        ("Found.Pair(Shape.Circle(5), false)", "pair false"),
        ("Found.Nothing", "nothing"),
    ] {
        assert_eq!(shown(found, arms), expected, "{found}");
    }
}

#[test]
fn one_arm_takes_several_patterns() {
    let day = "fn f(n: number) -> string {\n    return match n {\n        1 | 7 => \"rest\"\n        2 | 3 |\n            4 => \"work\"\n        -1 | 0 => \"none\"\n        n => \"${n}?\"\n    }\n}\n[f(1), f(7), f(4), f(-1), f(9)].join(\" \")";
    assert_eq!(string(day), "rest rest work none 9?");
    let arms = "Some(Circle(a) | Rect(_, a)) | Pair(Rect(a, _), _) => \"${a}\"
Some(Empty) | Nothing | Pair(_, _) => \"-\"";
    for (found, expected) in [
        ("Found.Some(Shape.Circle(1))", "1"),
        ("Found.Some(Shape.Rect(1, 2))", "2"),
        ("Found.Pair(Shape.Rect(3, 4), true)", "3"),
        ("Found.Pair(Shape.Empty, true)", "-"),
    ] {
        assert_eq!(shown(found, arms), expected, "{found}");
    }
}

#[test]
fn a_match_says_which_nested_values_are_missing() {
    for (arms, line, message) in [
        (
            "Some(Circle(r)) => r\nPair(_, true) => 1",
            -1,
            "match on Found is missing Found.Some(Shape.Rect), Found.Pair(_, false), Found.Nothing",
        ),
        (
            "Some(Circle(1)) => 1\nSome(Rect(_, _) | Empty) | Pair(_, _) | Nothing => 1",
            -1,
            "match on Found is missing Found.Some(Shape.Circle)",
        ),
        (
            "Some(_) => 1\nSome(Circle(r)) => r\n_ => 2",
            1,
            "this arm can never be reached, the arms above it take every value it matches",
        ),
        (
            "Pair(_, true) => 1\nPair(_, false) => 1\nPair(Circle(_), true) => 1\n_ => 2",
            2,
            "this arm can never be reached, the arms above it take every value it matches",
        ),
        (
            "Some(\"a\") => 1\n_ => 2",
            0,
            "the value here is Shape, but the pattern is a string",
        ),
        (
            "Pair(_, Circle(r)) => 1\n_ => 2",
            0,
            "the value here is bool, which has no variants like Circle",
        ),
        (
            "Some(Circle(a, b)) => 1\n_ => 2",
            0,
            "Shape.Circle holds 1 value, but the pattern names 2",
        ),
        ("Pair(a, a) => 1\n_ => 2", 0, "the name 'a' is listed twice"),
        (
            "Some(Circle(a)) | Nothing => 1\n_ => 2",
            0,
            "the name 'a' is missing on one side of '|' in a pattern",
        ),
    ] {
        let (at, text) = refused(arms);
        assert_eq!((at, text.as_str()), (line, message), "{arms}");
    }
}

#[test]
fn a_last_arm_for_everything_else_is_always_allowed() {
    assert_eq!(
        string("let on = true\nmatch on { true => \"a\", false => \"b\", _ => \"c\" }"),
        "a"
    );
    assert_eq!(
        error("match 1 {\n    n => 1\n    2 => 2\n}").message,
        "this arm can never be reached, the arms above it take every value it matches"
    );
}

#[test]
fn after_none_a_name_has_a_value() {
    let source = "fn f(n: number?) -> number {\n    return match n { none => 0, found => found + 1 }\n}\nf(none) + f(4)";
    assert_eq!(number(source), 5.0);
    let shape = format!(
        "{SHAPES}fn f(s: Shape?) -> number {{\n    return match s {{ none => 0, Circle(r) => r, Rect(w, h) => w * h, Empty => 1 }}\n}}\nf(none) + f(Shape.Rect(2, 3))"
    );
    assert_eq!(number(&shape), 6.0);
    assert_eq!(
        error(&format!(
            "{SHAPES}fn f(s: Shape?) {{\n    match s {{ Circle(_) | Rect(_, _) | Empty => 1 }}\n}}"
        ))
        .message,
        "match on Shape? is missing none"
    );
}

#[test]
fn a_type_that_is_not_known_is_matched_while_the_program_runs() {
    let source = format!(
        "{SHAPES}fn f(v: any) -> string {{\n    return match v {{ Some(Circle(r)) => \"${{r}}\", 1 | \"a\" => \"plain\", _ => \"other\" }}\n}}\n[f(Found.Some(Shape.Circle(3))), f(\"a\"), f(1), f([])].join(\" \")"
    );
    assert_eq!(string(&source), "3 plain plain other");
    assert_eq!(
        error(&format!(
            "{SHAPES}fn f(v: any) {{\n    return match v {{ Some(Circle(a, b)) => 1 }}\n}}\nf(Found.Some(Shape.Circle(3)))"
        ))
        .message,
        "Shape.Circle holds 1 value, but the pattern names 2"
    );
}

#[test]
fn a_wide_or_deep_pattern_is_checked_in_bounded_time() {
    let wide = 1000;
    let source = format!(
        "enum Wide {{\n    A({})\n}}\nfn f(w: Wide) -> number {{\n    return match w {{ A({}) => 1, _ => 2 }}\n}}\n1",
        vec!["bool"; wide].join(", "),
        vec!["true"; wide].join(", "),
    );
    assert_eq!(number(&source), 1.0);
}

fn exploding(last: &str) -> String {
    let fields = 12;
    let side = |at: usize, arm: usize| {
        if at == arm % fields {
            "A | B"
        } else {
            "A | B | C"
        }
    };
    let arms: Vec<String> = (0..60)
        .map(|arm| {
            let row: Vec<&str> = (0..fields).map(|at| side(at, arm)).collect();
            format!("Many({}) => {arm}", row.join(", "))
        })
        .collect();
    format!(
        "enum Side {{\n    A\n    B\n    C\n    D\n}}\nenum Wide {{\n    Many({})\n}}\nfn f(w: Wide) -> number {{\n    return match w {{\n{}\n{last}\n    }}\n}}\n1",
        vec!["Side"; fields].join(", "),
        arms.join("\n")
    )
}

#[test]
fn a_match_that_would_explode_is_given_up_early() {
    let started = std::time::Instant::now();
    assert_eq!(number(&exploding("_ => 0")), 1.0);
    let found = error(&exploding(""));
    assert_eq!(
        (found.line, found.message.as_str()),
        (
            11,
            "match on Wide needs a '_' arm for the rest, its patterns have too many cases to check one by one"
        )
    );
    let taken = started.elapsed();
    assert!(taken.as_secs() < 5, "{taken:?}");
}

#[test]
fn an_alternative_that_takes_everything_stands_for_the_whole() {
    let source = "enum Pair {\n    Two(bool, bool)\n}\nfn f(p: Pair) -> number {\n    return match p { Two(true | _, true | true) => 1, Two(_, false) => 2 }\n}\nf(Pair.Two(false, true)) + f(Pair.Two(true, false)) * 10";
    assert_eq!(number(source), 21.0);
}

#[test]
fn a_shape_travels_into_a_task() {
    let source = format!(
        "{SHAPES}fn size(found: Found) -> number {{\n    return match found {{ Some(Circle(r) | Rect(r, _)) => r, _ => 0 }}\n}}\nlet done = channel()\nspawn(fn() {{\n    send(done, size(Found.Some(Shape.Rect(7, 1))))\n}})\nreceive(done)"
    );
    assert_eq!(number(&source), 7.0);
}

#[test]
fn an_arm_can_ask_for_more_than_its_pattern() {
    let source = "fn f(n: number?) -> string {
    let limit = 10
    return match n {
        n if n == none => \"none\"
        1 | 2 if limit > 10 => \"never\"
        1 | 2 => \"small\"
        n if (n ?? 0) > limit => \"big ${n}\"
        other => \"${other}\"
    }
}
[f(none), f(1), f(11), f(5)].join(\" \")";
    assert_eq!(string(source), "none small big 11 5");
    let shapes = "Some(Circle(r) | Rect(r, _)) if r > 3 => \"big ${r}\"
Pair(_, on) if on => \"on\"
Some(_) | Pair(_, _) => \"else\"
Nothing => \"nothing\"";
    for (found, expected) in [
        ("Found.Some(Shape.Rect(4, 1))", "big 4"),
        ("Found.Some(Shape.Rect(1, 4))", "else"),
        ("Found.Pair(Shape.Empty, true)", "on"),
        ("Found.Pair(Shape.Empty, false)", "else"),
    ] {
        assert_eq!(shown(found, shapes), expected, "{found}");
    }
    let kept = "let made = []\nfor n in [1, 2, 3] {\n    match n {\n        k if [k].map(fn(x) { return x + k })[0] > 3 => made.push(fn() { return k })\n        _ => continue\n    }\n}\nmade[0]() + made[1]()";
    assert_eq!(number(kept), 5.0);
}

#[test]
fn a_condition_does_not_cover_a_case_and_has_to_be_true_or_false() {
    assert_eq!(
        refused("Some(_) | Pair(_, _) => 1\nNothing if true => 2"),
        (-1, "match on Found is missing Found.Nothing".to_string())
    );
    assert_eq!(
        error("match 1 {\n    n if n => 1\n    _ => 2\n}").message,
        "if needs true or false, got number"
    );
    assert_eq!(
        error("let v: any = 1\nmatch v {\n    n if n => 1\n    _ => 2\n}").message,
        "if needs true or false, got number"
    );
    assert_eq!(
        refused("_ => 1\nNothing if true => 2"),
        (
            1,
            "this arm can never be reached, the arms above it take every value it matches"
                .to_string()
        )
    );
}

#[test]
fn an_arm_can_leave_the_function_or_the_loop() {
    let source = "fn f(n: number?) -> number {
    return 1 + match n {
        none => return 0
        7 => return
            7,
        n => n
    }
}
let total = f(none) + f(7) + f(2)
for n in [1, 2, 3, 4] {
    total = total + 100 * match n { 2 => continue, 4 => break, n => n }
}
total";
    let error_first = error(source);
    assert_eq!(error_first.line, 5, "{}", error_first.message);
    let source = source.replace("return\n            7,", "return 7,");
    assert_eq!(number(&source), 410.0);
    let typed = "fn f(n: number?) -> string {\n    let kept = match n { none => return \"\", n => n }\n    return kept\n}";
    assert_eq!(error(typed).message, "'f' should return string, got number");
    assert_eq!(
        error("match 1 {\n    _ => return 1\n}").message,
        "'return' can only be used inside a function"
    );
    let ensured = "fn f(n: number) -> number\n    ensures result > 0\n{\n    let m = match n { 0 => return 0, n => n }\n    return m\n}\nf(0)";
    assert_eq!(
        error(ensured).message,
        "f ensures result > 0, but it returned 0"
    );
}

const POINT: &str = "struct Point {
    x: number
    y: number
    on: bool
}
";

fn refused_point(ty: &str, arms: &str) -> (i64, String) {
    let error = error(&format!(
        "{POINT}fn f(p: {ty}) {{\n    match p {{\n{arms}\n    }}\n}}"
    ));
    (error.line as i64 - 8, error.message)
}

#[test]
fn a_pattern_looks_at_the_fields_of_a_struct() {
    let source = format!(
        "{POINT}fn f(p: Point?) -> string {{
    return match p {{
        none => \"none\"
        Point {{ x: 0, y: 0 }} => \"origin\"
        Point {{ x, y: 0 }} => \"x ${{x}}\"
        {{ x: 0, y }} => \"y ${{y}}\"
        {{ x: -1 | -2, on: true }} => \"left\"
        Point {{ x, y, on }} if on => \"${{x + y}}\"
        {{ x }} => \"off ${{x}}\"
    }}
}}
let at = fn(x: number, y: number, on: bool) -> Point {{ return Point {{ x: x, y: y, on: on }} }}
[f(none), f(at(0, 0, true)), f(at(3, 0, true)), f(at(0, 4, true)), f(at(-2, 1, true)), f(at(5, 6, true)), f(at(5, 6, false))].join(\", \")"
    );
    assert_eq!(string(&source), "none, origin, x 3, y 4, left, 11, off 5");
}

#[test]
fn a_pattern_looks_at_the_fields_of_a_record() {
    let source = "fn f(event: record) -> string {
    return match event {
        { kind: \"move\", to: { x, y } } => \"to ${x} ${y}\"
        { kind: \"say\", \"text\": text } => \"say ${text}\"
        { kind } => \"some ${kind}\"
        {} => \"no kind\"
    }
}
[f({ kind: \"move\", to: { x: 1, y: 2 } }), f({ text: \"hi\", kind: \"say\" }), f({ kind: \"move\" }), f({ a: 1 })].join(\", \")";
    assert_eq!(string(source), "to 1 2, say hi, some move, no kind");
}

#[test]
fn a_pattern_looks_at_the_items_of_a_list() {
    let source = "fn f(xs: list<number>) -> string {
    return match xs {
        [] => \"empty\"
        [one] => \"one ${one}\"
        [0, ..rest] => \"zero and ${rest}\"
        [first, .., 9] => \"${first} to nine\"
        [first, ..middle, last] => \"${first} ${middle.len()} ${last}\"
    }
}
[f([]), f([4]), f([0, 1, 2]), f([5, 9]), f([5, 6, 7, 8]), f(range(0, 1000)), f(range(3, 6))].map(fn(t) { return t.slice(0, 12) }).join(\", \")";
    assert_eq!(
        string(source),
        "empty, one 4, zero and [1,, 5 to nine, 5 2 8, zero and [1,, 3 1 5"
    );
    let changed = "let xs = [1, 2, 3]\nmatch xs {\n    [first, ..rest] => {\n        rest.push(first)\n        xs.push(rest.len())\n    }\n    [] => print(0)\n}\n\"${xs}\"";
    assert_eq!(string(changed), "[1, 2, 3, 3]");
    let nested = "fn f(xs: list) -> number {\n    return match xs { [[a, _], { b }, \"x\"] => a + b, _ => 0 }\n}\nf([[1, 2], { b: 5 }, \"x\"]) + f([[1], { b: 5 }, \"x\"])";
    assert_eq!(number(nested), 6.0);
}

#[test]
fn a_pattern_takes_a_range_of_numbers() {
    let source = "fn f(n: number) -> string {
    return match n {
        -10..0 => \"below\"
        0 => \"zero\"
        1..=9 | 1000 => \"digit\"
        10..100 => \"tens\"
        _ => \"more\"
    }
}
[f(-10), f(-0.5), f(0), f(9), f(9.5), f(10), f(99.9), f(100), f(1000)].join(\" \")";
    assert_eq!(
        string(source),
        "below below zero digit more tens tens more digit"
    );
}

#[test]
fn a_match_on_fields_items_and_ranges_covers_every_value() {
    for (ty, arms, line, message) in [
        (
            "Point",
            "{ on: true } => 1",
            -1,
            "match on Point is missing Point { on: false }",
        ),
        (
            "Point",
            "{ x: 1 } => 1",
            -1,
            "match on Point needs a '_' arm for the other values",
        ),
        (
            "Point",
            "{ on: true } => 1\nPoint { x, on: false } => 2\n{ on: true, y } => 3",
            2,
            "this arm can never be reached, the arms above it take every value it matches",
        ),
        (
            "list<bool>",
            "[] => 1\n[true, ..] => 2\n[_, _, ..] => 3",
            -1,
            "match on list<bool> is missing [false]",
        ),
        (
            "list<bool>",
            "[_] => 1\n[_, .., true] => 2",
            -1,
            "match on list<bool> is missing [], [_, .., false]",
        ),
        (
            "list<number>",
            "[a] => 1\n[a, ..] => 2\n[a, b] => 2\n_ => 1",
            2,
            "this arm can never be reached, the arms above it take every value it matches",
        ),
        (
            "number",
            "0..5 => 1\n5..=9 => 2\n3..=9 => 3\n_ => 4",
            2,
            "this arm can never be reached, the arms above it take every value it matches",
        ),
        (
            "number",
            "0..5 => 1\n5..9 => 2\n3..=9 => 3",
            -1,
            "match on number needs a '_' arm for the other values",
        ),
        (
            "record",
            "{ a: 1 } => 1\n{ a } => 2\n{ a, b } => 3\n_ => 4",
            2,
            "this arm can never be reached, the arms above it take every value it matches",
        ),
        (
            "record",
            "{ a } => 1",
            -1,
            "match on record needs a '_' arm for the other values",
        ),
        ("Point", "{ z } => 1\n_ => 4", 0, "Point has no field 'z'"),
        (
            "Point",
            "[a] => 1\n_ => 4",
            0,
            "this match is on Point, but the pattern is a list",
        ),
        (
            "number",
            "{ a } => 1\n_ => 4",
            0,
            "this match is on number, but the pattern is a record",
        ),
        (
            "number",
            "Point { x } => 1\n_ => 4",
            0,
            "this match is on number, but the pattern is Point",
        ),
        (
            "Point",
            "{ on: 1..2 } => 1\n_ => 4",
            0,
            "the value here is bool, but the pattern is a range of numbers",
        ),
        ("any", "f { x } => 1\n_ => 4", 0, "expected '=>', got '{'"),
        (
            "any",
            "Nowhere { x } => 1\n_ => 4",
            0,
            "'Nowhere' is not defined",
        ),
        (
            "number",
            "5..5 => 1\n_ => 4",
            0,
            "nothing fits the range 5..5 in a pattern",
        ),
        (
            "number",
            "5..a => 1\n_ => 4",
            0,
            "expected the last number of a range in a pattern",
        ),
        ("any", "[.., ..] => 1\n_ => 4", 0, "'..' is listed twice"),
        (
            "any",
            "{ a, a: 1 } => 1\n_ => 4",
            0,
            "field 'a' is listed twice",
        ),
        ("any", "{ a b } => 1", 0, "expected ',' or '}', got 'b'"),
        ("any", "[a b] => 1", 0, "expected ',' or ']', got 'b'"),
        ("any", "{ 1 } => 1", 0, "expected a field name, got '1'"),
    ] {
        let (at, text) = refused_point(ty, arms);
        assert_eq!((at, text.as_str()), (line, message), "{arms}");
    }
    let whole = format!(
        "{POINT}fn f(xs: list<Point?>) -> number {{\n    return match xs {{ [] | [none, ..] => 0, [{{ on: true }}, ..] => 1, [Point {{ x, on: false }}, ..] => x }}\n}}\nf([Point {{ x: 7, y: 1, on: false }}])"
    );
    assert_eq!(number(&whole), 7.0);
}
