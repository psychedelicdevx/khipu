use crate::testing::{error, number, run_files, string};

#[test]
fn a_name_stands_for_its_type() {
    assert_eq!(
        number(
            "type Step = fn(number) -> number
type Steps = list<Step>
fn all(steps: Steps, start: number) -> Count {
    let value: Count = start
    for step in steps {
        value = step(value)
    }
    return value
}
fn first(steps: Steps) -> Step? {
    if steps.len() == 0 {
        return none
    }
    return steps[0]
}
type Count = number
fn double(n: number) -> number { return n * 2 }
let one = first([double]) ?? double
all([double, double], 3) + one(1)"
        ),
        14.0
    );
    assert_eq!(
        string(
            "type Place = Point
struct Point {
    x: Size
    kept: fn() -> Place?
    note: Note
}
type Size = number
type Note = string?
fn far(p: Place) -> Size {
    return p.x + 1
}
let p = Point { x: 1, kept: fn() { return none } }
\"${far(p)} ${p.note == none}\""
        ),
        "2 true"
    );
    assert_eq!(number("let type = 4\ntype = type + 1\ntype"), 5.0);
}

#[test]
fn a_function_with_named_types_stays_native() {
    let program = "type Meters = number
type Path = list<Meters>
fn metered(path: Path, more: Meters) -> Meters {
    let total: Meters = more
    for step in path {
        total = total + step
    }
    return total
}
metered((0..1000).map(fn(n) { return n }), 1)";
    assert_eq!(number(program), 499_501.0);
    assert!(crate::native::compiled("metered"));
}

#[test]
fn a_type_is_imported_by_its_name() {
    let library = "type Handler = fn(Request) -> string
struct Request {
    path: string
}
fn serve(handler: Handler) -> string {
    return handler(Request { path: \"/\" })
}
";
    let with = |main: &str| run_files("types", &[("lib.kp", library), ("main.kp", main)]);
    let main = "import { Handler, Request, serve } from \"lib.kp\"
fn twice(handler: Handler, request: Request) -> string {
    return handler(request) + handler(request)
}
";
    let shown = "fn shown(request: Request) -> string {
    return request.path
}
";
    let said = with(&format!(
        "{main}{shown}twice(shown, Request {{ path: \"a\" }}) + serve(shown)"
    ));
    assert_eq!(said.unwrap().unwrap().to_string(), "aa/");
    let found = with(&format!("{main}twice(5, Request {{ path: \"a\" }})")).unwrap_err();
    assert_eq!(
        (found.line, found.message.as_str()),
        (5, "argument 1 of 'twice' should be Handler, got number")
    );
}

#[test]
fn errors_say_the_name_of_the_type() {
    let program = "type Handler = fn(string) -> number
type Ids = list<number>
fn on(handler: Handler, ids: Ids) -> Handler {
    return handler
}
";
    for (source, line, message) in [
        (
            "on(fn(n: number) -> number { return n }, [])",
            6,
            "argument 1 of 'on' should be Handler, got fn(number) -> number",
        ),
        (
            "let ids: Ids = [\"a\"]",
            6,
            "'ids' should be Ids, got list<string>",
        ),
        (
            "fn f() -> Handler? {\n    return 1\n}",
            7,
            "'f' should return Handler?, got number",
        ),
        ("print(Handler)", 6, "'Handler' is a type, not a value"),
        ("Ids = [1]", 6, "'Ids' is a type, not a value"),
        ("let x: Idz = []", 6, "unknown type 'Idz'"),
        ("\ntype Bad = Missing", 7, "unknown type 'Missing'"),
        (
            "type A = list<B>\ntype B = fn(A)",
            6,
            "the type 'A' is made of itself",
        ),
        ("type A = A?", 6, "the type 'A' is made of itself"),
        (
            "type handler = number",
            6,
            "type names start with a capital letter, so 'handler' cannot be one",
        ),
        (
            "fn f() {\n    type A = number\n}",
            7,
            "a type name can only be written at the top level of a file",
        ),
        ("type A = 5", 6, "expected a type, got '5'"),
    ] {
        let found = error(&format!("{program}{source}"));
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, message),
            "{source}"
        );
    }
    let doubling: String = (0..40)
        .map(|at| format!("type T{at} = fn(T{0}) -> T{0}\n", at + 1))
        .collect();
    let found = error(&format!("{doubling}type T40 = number"));
    assert_eq!(found.message, "the type 'T0' is too large");
}
