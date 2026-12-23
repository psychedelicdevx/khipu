use crate::testing::run_files;
use crate::value::Value;

const GEOMETRY: &str = "let pi = 3\nfn area(r) {\n  return pi * r * r\n}\n";

#[test]
fn imports_a_whole_module() {
    let result = run_files(
        "whole",
        &[
            ("geometry.kp", GEOMETRY),
            (
                "main.kp",
                "import geometry from \"geometry.kp\"\ngeometry.area(2) + geometry.pi",
            ),
        ],
    );
    assert!(matches!(result.unwrap(), Some(Value::Number(n)) if n == 15.0));
}

#[test]
fn imports_chosen_names() {
    let result = run_files(
        "names",
        &[
            ("geometry.kp", GEOMETRY),
            (
                "main.kp",
                "import { area, pi } from \"geometry.kp\"\narea(1) + pi",
            ),
        ],
    );
    assert!(matches!(result.unwrap(), Some(Value::Number(n)) if n == 6.0));
}

#[test]
fn a_module_exports_its_own_functions_with_names_of_built_in_ones() {
    let result = run_files(
        "own-names",
        &[
            (
                "m.kp",
                "fn input(p: string) -> string { return p + \"!\" }\nfn len(x: any) -> number { return 99 }\nstruct Response { a: number }\nlet p = print",
            ),
            (
                "main.kp",
                "import m from \"m.kp\"\nimport { input, len, Response } from \"m.kp\"\n\"${input(\"a\")} ${len([1])} ${Response { a: 1 }.a} ${keys(m)}\"",
            ),
        ],
    );
    assert_eq!(
        result.unwrap().unwrap().to_string(),
        "a! 99 1 [\"Response\", \"input\", \"len\"]"
    );
}

#[test]
fn runs_each_module_once() {
    let main =
        "import a from \"state.kp\"\nimport b from \"state.kp\"\na.box.count = 5\nb.box.count";
    let result = run_files(
        "once",
        &[("state.kp", "let box = { count: 0 }\n"), ("main.kp", main)],
    );
    assert!(matches!(result.unwrap(), Some(Value::Number(n)) if n == 5.0));
}

#[test]
fn resolves_paths_from_the_importing_file() {
    let result = run_files(
        "nested",
        &[
            ("helper.kp", "let answer = 42\n"),
            (
                "middle.kp",
                "import { answer } from \"helper.kp\"\nlet doubled = answer * 2\n",
            ),
            ("main.kp", "import { doubled } from \"middle.kp\"\ndoubled"),
        ],
    );
    assert!(matches!(result.unwrap(), Some(Value::Number(n)) if n == 84.0));
}

#[test]
fn reports_module_mistakes() {
    let missing_name = run_files(
        "missing-name",
        &[
            ("geometry.kp", GEOMETRY),
            ("main.kp", "import { volume } from \"geometry.kp\""),
        ],
    );
    assert_eq!(
        missing_name.unwrap_err().message,
        "geometry.kp has no 'volume'"
    );

    let missing_file = run_files(
        "missing-file",
        &[("main.kp", "\nimport nope from \"nope.kp\"")],
    );
    let error = missing_file.unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (2, "cannot find nope.kp")
    );

    let broken = run_files(
        "broken",
        &[
            ("broken.kp", "let a = 1\nlet b = nope\n"),
            ("main.kp", "import broken from \"broken.kp\""),
        ],
    );
    let error = broken.unwrap_err();
    assert_eq!(
        (error.line, error.message.as_str()),
        (2, "'nope' is not defined")
    );
    assert!(error.file.unwrap().ends_with("broken.kp"));

    let looped = run_files(
        "loop",
        &[
            ("a.kp", "import b from \"b.kp\"\n"),
            ("b.kp", "import a from \"a.kp\"\n"),
            ("main.kp", "import a from \"a.kp\""),
        ],
    );
    assert!(
        looped
            .unwrap_err()
            .message
            .contains("a.kp is part of an import loop")
    );
}

#[test]
fn a_runtime_error_lists_the_calls_that_led_to_it() {
    let shown = |error: crate::error::Error| {
        error.calls.map_or_else(Vec::new, |calls| {
            calls.shown.iter().map(ToString::to_string).collect()
        })
    };
    let error = crate::testing::error(
        "fn pick(xs: list<number>, i: number) -> number {\n    return xs[i]\n}\n\
         fn first(name: string) -> number {\n    return pick([1], 3)\n}\n\
         print([1].map(fn(x: number) -> number { return first(\"a\") }))",
    );
    assert_eq!(
        shown(error),
        [
            "in pick(xs = [1], i = 3), called on line 5",
            "in first(name = \"a\"), called on line 7",
            "in anonymous(x = 1), called on line 7",
        ]
    );

    let error = crate::testing::error(
        "fn divide(a: number, b: number) -> number\n    requires b != 0\n{\n    return a / b\n}\n\
         fn half(n: number) -> number {\n    return divide(n, 0)\n}\nprint(half(4))",
    );
    assert_eq!(shown(error), ["in half(n = 4), called on line 9"]);

    let error = crate::testing::error(
        "fn down(n: number) -> number {\n    return down(n + 1)\n}\nprint(down(0))",
    );
    assert_eq!(
        shown(error),
        [
            "in down(n = 9998), called on line 2, after 9997 more calls to down from line 2",
            "in down(n = 0), called on line 4",
        ]
    );

    let long = "x".repeat(100);
    let error = crate::testing::error(&format!(
        "fn f(s: any) {{\n    print(s - 1)\n}}\nf(\"{long}\")"
    ));
    assert_eq!(
        shown(error),
        [format!(
            "in f(s = \"{}...), called on line 4",
            "x".repeat(59)
        )]
    );
    assert!(crate::testing::error("print(1 - \"a\")").calls.is_none());
}

fn locals(source: &str) -> String {
    let error = crate::testing::error(source);
    let locals = error.calls.map_or_else(Vec::new, |calls| calls.locals);
    let shown: Vec<_> = locals
        .iter()
        .map(|(name, value)| format!("{name} = {value}"))
        .collect();
    shown.join(", ")
}

#[test]
fn a_runtime_error_gives_the_locals_alive_where_it_stopped() {
    for (source, expected) in [
        (
            "fn f(x: any) {\n    let a = 1\n    if a > 0 {\n        let gone = 2\n    }\n    let b = x - 1\n    let later = 3\n}\nf(\"s\")",
            "a = 1",
        ),
        (
            "fn f(x: any) {\n    let a = 1\n    let a = \"new\"\n    let g = fn() -> string { return a }\n    print(x - 1)\n}\nf(\"s\")",
            "a = \"new\"",
        ),
        (
            "fn f(x: any) {\n    for i in range(5) {\n        let twice = i * 2\n        if i == 3 {\n            print(x - 1)\n        }\n    }\n}\nf(\"s\")",
            "i = 3, twice = 6",
        ),
        (
            "enum E {\n    Two(number, number)\n}\nfn f(x: any) {\n    let before = 1\n    print(10 + match E.Two(7, 8) {\n        E.Two(p, _) => match p {\n            q => x - q\n        }\n    })\n}\nf(\"s\")",
            "before = 1, p = 7, q = 7",
        ),
        (
            "fn need(n: number)\n    requires n > 0\n{\n    let inside = 1\n}\nfn f() {\n    let mine = 2\n    need(0)\n}\nf()",
            "mine = 2",
        ),
        (
            "fn f() {\n    let step = 2\n    [1].map(fn(x: any) -> any {\n        let y = x\n        let z: any = \"a\"\n        return y - z\n    })\n}\nf()",
            "y = 1, z = \"a\"",
        ),
        (
            "let top = 1\nfor i in [4] {\n    let x: any = \"s\"\n    print(x - i)\n}",
            "i = 4, x = \"s\"",
        ),
        ("let top = 1\nlet x: any = \"s\"\nprint(x - top)", ""),
    ] {
        assert_eq!(locals(source), expected, "{source}");
    }
}

#[test]
fn a_failure_in_machine_code_gives_the_same_values_and_call() {
    let setup = "let xs: list<number> = []\nfor i in range(5000) {\n    push(xs, i)\n}\nfn run(xs: list<number>, note: any) -> number {\n    let sum = 0\n    let last = 0\n    for i in range(6000) {\n        sum = sum + xs[i]\n        xs[i] = 1\n        last = i\n    }\n";
    assert_eq!(
        locals(&format!(
            "{setup}    print(note)\n    return sum\n}}\nrun(xs, \"a\")"
        )),
        "sum = 12497500, last = 4999"
    );
    let error = crate::testing::error(
        "fn run(xs: list<number>, n: number) -> number {\n    for i in range(n) {\n        xs[i] = 1\n    }\n    return n\n}\nlet mine = [2]\nfor i in range(3000) {\n    run(mine, 1)\n}\nfn outer() {\n    let own = 5\n    run(mine, 2)\n}\nouter()",
    );
    let calls = error.calls.unwrap();
    assert_eq!(
        calls
            .shown
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        [
            "in run(xs = [1], n = 2), called on line 13",
            "in outer(), called on line 15",
        ]
    );
    assert!(!calls.locals.iter().any(|(name, _)| name == "own"));
}

#[test]
fn a_function_from_a_module_calls_methods_the_program_never_names() {
    let result = run_files(
        "methods",
        &[
            (
                "m.kp",
                "fn turned(xs) {\n  return xs.reversed().join(\"\")\n}\nfn len(x) {\n  return 9\n}",
            ),
            (
                "main.kp",
                "import m from \"m.kp\"\n\"${m.turned([1, 2, 3])} ${m}\"",
            ),
        ],
    );
    let shown = result.unwrap().unwrap().to_string();
    assert!(shown.starts_with("321 {len: "), "{shown}");
    assert!(!shown.contains("reversed"), "{shown}");
}
