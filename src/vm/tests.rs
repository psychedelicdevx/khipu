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
