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

fn refused(arms: &str) -> (usize, String) {
    let error = error(&format!(
        "{SHAPES}fn f(found: Found) {{\n    match found {{\n{arms}\n    }}\n}}"
    ));
    (error.line - 11, error.message)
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
        assert_eq!((at as i64, text.as_str()), (line, message), "{arms}");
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
        "{SHAPES}fn size(found: Found) -> number {{\n    return match found {{ Some(Circle(r) | Rect(r, _)) => r, _ => 0 }}\n}}\nlet done = channel()\nspawn(fn() {{\n    done.send(size(Found.Some(Shape.Rect(7, 1))))\n}})\ndone.receive()"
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
        (
            usize::MAX,
            "match on Found is missing Found.Nothing".to_string()
        )
    );
    assert_eq!(
        error("match 1 {\n    n if n => 1\n    _ => 2\n}").message,
        "if needs true or false, got number"
    );
    assert_eq!(
        error("let v: any = 1\nmatch v {\n    n if n => 1\n    _ => 2\n}").message,
        "if needs true or false, got 1"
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
