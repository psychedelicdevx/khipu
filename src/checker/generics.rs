use super::Checker;
use crate::parser::Parser;
use crate::testing::{boolean, error, number, run_files, string};

const PAIR: &str = "struct Pair<A, B> {\n  a: A\n  b: B\n\n  fn swap(self) -> Pair<B, A> {\n    return Pair { a: self.b, b: self.a }\n  }\n\n  fn with<C>(self, b: C) -> Pair<A, C> {\n    return Pair { a: self.a, b: b }\n  }\n\n  fn of(a: A, b: B) -> Pair<A, B> {\n    return Pair { a: a, b: b }\n  }\n}\n";
const OPTION: &str = "enum Option<T> {\n  Some(T)\n  Nothing\n}\n";

fn message(source: &str) -> String {
    error(source).message
}

fn type_of(source: &str, name: &str) -> String {
    let mut checker = Checker::new();
    checker.check(&Parser::parse(source).unwrap()).unwrap();
    checker.global(name).unwrap().to_string()
}

fn typed(source: &str) -> String {
    type_of(&format!("{PAIR}{OPTION}let it = {source}"), "it")
}

#[test]
fn a_constructor_infers_its_types_from_what_it_is_given() {
    assert_eq!(typed("Pair { a: 1, b: \"x\" }"), "Pair<number, string>");
    assert_eq!(typed("Pair { b: 1, a: \"x\" }"), "Pair<string, number>");
    assert_eq!(typed("Pair.of(1, [true])"), "Pair<number, list<bool>>");
    assert_eq!(typed("Option.Some(3)"), "Option<number>");
    assert_eq!(typed("Option.Nothing"), "Option");
    assert_eq!(
        typed("Option.Some(Pair { a: 1, b: none })"),
        "Option<Pair<number, any>>"
    );
    assert_eq!(
        typed("[Option.Some(1), Option.Nothing]"),
        "list<Option<number>>"
    );
}

#[test]
fn methods_and_fields_have_the_types_of_the_value() {
    assert_eq!(
        typed("Pair { a: 1, b: \"x\" }.swap()"),
        "Pair<string, number>"
    );
    assert_eq!(
        typed("Pair { a: 1, b: \"x\" }.with(true)"),
        "Pair<number, bool>"
    );
    assert_eq!(typed("Pair { a: 1, b: \"x\" }.swap().a"), "string");
    assert_eq!(
        number(&format!(
            "{PAIR}let p = Pair {{ a: 1, b: \"x\" }}\np.a = 4\np.swap().b + 1"
        )),
        5.0
    );
    let wrong = error(&format!("{PAIR}let p = Pair.of(1, \"x\")\np.a = \"y\""));
    assert_eq!(
        (wrong.line, wrong.message.as_str()),
        (18, "'Pair.a' should be number, got string")
    );
    assert_eq!(
        message(&format!("{PAIR}let n: number = Pair.of(1, \"x\").swap().a")),
        "'n' should be number, got string"
    );
}

#[test]
fn a_type_with_arguments_is_checked_everywhere_it_stands() {
    assert_eq!(
        message(&format!(
            "{PAIR}let p: Pair<number, string> = Pair {{ a: 1, b: 2 }}"
        )),
        "'p' should be Pair<number, string>, got Pair<number, number>"
    );
    assert_eq!(
        message(&format!(
            "{PAIR}fn f(p: Pair<number, string>) {{}}\nf(Pair {{ a: \"x\", b: \"y\" }})"
        )),
        "argument 1 of 'f' should be Pair<number, string>, got Pair<string, string>"
    );
    assert_eq!(
        message(&format!(
            "{OPTION}fn f() -> Option<number> {{\n  return Option.Some(\"x\")\n}}"
        )),
        "'f' should return Option<number>, got Option<string>"
    );
    assert_eq!(
        message(&format!(
            "{PAIR}{OPTION}let xs: list<Option<Pair<number, number>>> = [Option.Some(Pair.of(1, true))]"
        )),
        "'xs' should be list<Option<Pair<number, number>>>, got list<Option<Pair<number, bool>>>"
    );
    assert_eq!(
        message("struct Two<T> {\n  a: T\n  b: T\n}\nlet t = Two {\n  a: 1,\n  b: \"x\",\n}"),
        "'Two.b' should be number, got string"
    );
}

#[test]
fn what_is_expected_decides_where_the_values_leave_it_open() {
    for source in [
        "let p: Pair<number?, any> = Pair { a: 1, b: \"x\" }",
        "let o: Option<number?> = Option.Some(1)",
        "let o: Option<Pair<number?, number>> = Option.Some(Pair { a: 1, b: 2 })",
        "let o: Option<number> = Option.Nothing",
        "let p: Pair<number, string> = Pair.of(1, \"x\")",
        "let p: Pair<string?, string> = Pair.of(none, \"x\")",
        "fn f(p: Pair<number?, number>?) {}\nf(Pair { a: 1, b: 2 })",
        "fn f() -> Pair<number?, number> {\n  return Pair { a: 1, b: 2 }\n}",
        "let p: Pair<number?, number> = Pair.of(1, 2)",
        "let both = [Pair { a: 1, b: \"x\" }, Pair { a: \"x\", b: 1 }]",
        "let same: any = Pair { a: 1, b: 2 } == Pair { a: 2, b: 1 }",
        "let bare: Pair = Pair { a: 1, b: 2 }\nlet p: Pair<string, string> = bare",
    ] {
        let program = Parser::parse(&format!("{PAIR}{OPTION}{source}")).unwrap();
        assert!(Checker::new().check(&program).is_ok(), "{source}");
    }
    assert_eq!(
        type_of(
            &format!(
                "{PAIR}fn f() -> Pair<number?, number> {{\n  return Pair {{ a: 1, b: 2 }}\n}}\nlet it = f()"
            ),
            "it"
        ),
        "Pair<number?, number>"
    );
}

#[test]
fn a_struct_is_only_the_same_with_the_same_types_and_an_enum_may_hold_less() {
    let widened = "let n: Pair<number, number> = Pair { a: 1, b: 2 }\n";
    assert_eq!(
        message(&format!("{PAIR}{widened}let p: Pair<number?, number> = n")),
        "'p' should be Pair<number?, number>, got Pair<number, number>"
    );
    assert_eq!(
        number(&format!(
            "{OPTION}let n = Option.Some(4)\nlet o: Option<number?> = n\nmatch o {{\n  Some(x) => x ?? 0\n  Nothing => 0\n}}"
        )),
        4.0
    );
    assert_eq!(
        message(&format!("{OPTION}Option.Some(1) == Option.Some(\"x\")")),
        "cannot use '==' on Option<number> and Option<string>"
    );
    assert!(boolean(&format!(
        "{OPTION}Option.Some(1) != Option.Nothing"
    )));
}

#[test]
fn a_pattern_gives_its_names_the_types_of_the_matched_value() {
    let wrong = error(&format!(
        "{OPTION}let o = Option.Some(1)\nlet s: string = match o {{\n  Some(n) => n\n  Nothing => 0\n}}"
    ));
    assert_eq!(wrong.message, "'s' should be string, got number");
    assert_eq!(
        message(&format!(
            "{OPTION}fn f(o: Option<list<string>>) -> number {{\n  return match o {{\n    Option.Some(xs) => xs[0] * 2\n    Option.Nothing => 0\n  }}\n}}"
        )),
        "cannot use '*' on string and number"
    );
    assert_eq!(
        string(&format!(
            "{OPTION}fn or<T>(o: Option<T>, other: T) -> T {{\n  return match o {{\n    Some(x) => x\n    Nothing => other\n  }}\n}}\nor(Option.Some(\"a\"), \"b\") + or(Option.Nothing, \"c\")"
        )),
        "ac"
    );
    assert_eq!(
        message(&format!(
            "{OPTION}match Option.Some(1) {{\n  Some(n) => n\n}}"
        )),
        "match on Option<number> is missing Option.Nothing"
    );
}

#[test]
fn a_type_parameter_stands_for_one_type_inside_the_struct() {
    assert_eq!(
        message(
            "struct Box<T> {\n  value: T\n\n  fn read(self) -> number {\n    return self.value\n  }\n}"
        ),
        "'Box.read' should return number, got T"
    );
    assert_eq!(
        message(
            "struct Box<T> {\n  value: T\n\n  fn put(self, n: number) {\n    self.value = n\n  }\n}"
        ),
        "'Box.value' should be T, got number"
    );
    assert_eq!(
        message("fn f<T>(x: T) {\n  struct S { v: T }\n  let s = S { v: 1 }\n}"),
        "'S.v' should be T, got number"
    );
    assert_eq!(
        string(
            "struct T { x: number }\nstruct Box<T> {\n  value: T\n}\nlet b = Box { value: \"a\" }\nb.value + \"b\""
        ),
        "ab"
    );
}

#[test]
fn a_type_that_holds_itself_with_other_types_is_checked_in_the_end() {
    let tree = "enum Tree<T> {\n  Leaf\n  Node(Tree<T>, T, Tree<T>)\n}\nfn add(t: Tree<number>, n: number) -> Tree<number> {\n  return match t {\n    Leaf => Tree.Node(Tree.Leaf, n, Tree.Leaf)\n    Node(l, v, r) => Tree.Node(add(l, n), v, r)\n  }\n}\nfn sum(t: Tree<number>) -> number {\n  return match t {\n    Leaf => 0\n    Node(l, v, r) => sum(l) + v + sum(r)\n  }\n}\nsum(add(add(Tree.Leaf, 3), 4))";
    assert_eq!(number(tree), 7.0);
    let nested = "struct Nest<T> {\n  value: T\n  next: Nest<list<T>>?\n}\nlet n = Nest { value: 1, next: Nest { value: [2] } }\nn.next?.value ?? [0]";
    assert_eq!(
        type_of(&format!("let it = 1\n{nested}"), "n"),
        "Nest<number>"
    );
    assert_eq!(
        message(
            "struct Nest<T> {\n  value: T\n  next: Nest<list<T>>?\n}\nlet n = Nest { value: 1, next: Nest { value: 2 } }"
        ),
        "'Nest.next' should be Nest<list<number>>?, got Nest<number>"
    );
}

#[test]
fn the_number_of_types_has_to_fit() {
    let few = error(&format!("{PAIR}let x = 1\nlet p: Pair<number> = x"));
    assert_eq!(
        (few.line, few.message.as_str()),
        (18, "'Pair<A, B>' expects 2 types, got 1")
    );
    assert_eq!(
        message("struct Point { x: number }\nfn f(p: Point<number>) {}"),
        "'Point' expects 0 types, got 1"
    );
    assert_eq!(
        message("enum Box<T> { Full(T) }\nfn f(p: Box<number, string>) {}"),
        "'Box<T>' expects 1 type, got 2"
    );
    assert_eq!(
        message("fn f<T>(x: T<number>) {}"),
        "'T' expects 0 types, got 1"
    );
    assert_eq!(
        message(&format!("{PAIR}let p: Pair<number, Nope> = 1")),
        "unknown type 'Nope'"
    );
}

#[test]
fn a_type_parameter_is_named_once() {
    let twice = error("let x = 1\nstruct Pair<A, A> { a: A }");
    assert_eq!(
        (twice.line, twice.message.as_str()),
        (2, "type parameter 'A' is listed twice")
    );
    assert_eq!(
        message("fn f<T, T>(x: T) {}"),
        "type parameter 'T' is listed twice"
    );
    let method = error("struct Box<T> {\n  value: T\n  fn map<T>(self, f: fn(T) -> T) {}\n}");
    assert_eq!(
        (method.line, method.message.as_str()),
        (
            3,
            "type parameter 'T' is listed twice, for Box and for 'map'"
        )
    );
    assert_eq!(
        message("enum Box<T { Full(T) }"),
        "expected ',' or '>', got '{'"
    );
    assert_eq!(
        message("let p: Pair<number"),
        "expected '>', got end of input"
    );
}

#[test]
fn types_with_parameters_come_from_other_files() {
    let library = format!(
        "{PAIR}{OPTION}fn first(p: Pair<number, string>) -> Option<number> {{\n  return Option.Some(p.a)\n}}"
    );
    let main = |source: &str| {
        run_files(
            "generic-import",
            &[
                ("lib.kp", library.as_str()),
                (
                    "main.kp",
                    &format!("import {{ Pair, Option, first }} from \"lib.kp\"\n{source}"),
                ),
            ],
        )
    };
    let good = "let p: Pair<number, string> = Pair { a: 7, b: \"x\" }\nlet n: number = match first(p) {\n  Some(n) => n\n  Nothing => 0\n}\nn";
    assert_eq!(main(good).unwrap().unwrap().to_string(), "7");
    assert_eq!(
        main("let p: Pair<number, string> = Pair { a: 7, b: 8 }")
            .unwrap_err()
            .message,
        "'p' should be Pair<number, string>, got Pair<number, number>"
    );
    assert_eq!(
        main("let p: Pair<number> = 1").unwrap_err().message,
        "'Pair<A, B>' expects 2 types, got 1"
    );
}
