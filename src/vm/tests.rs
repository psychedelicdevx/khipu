use crate::testing::{error, number, run, run_files, string};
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

#[test]
fn one_place_reads_and_writes_fields_of_every_shape_that_comes_by() {
    let source = "struct P {\n    name: string,\n    id: number,\n}\nstruct Q {\n    id: number,\n    more: number,\n    name: string,\n}\nlet rows: list<any> = [{ id: 1, name: \"a\" }, { name: \"b\", id: 2 }, P { name: \"c\", id: 3 }, { more: 0, name: \"d\", id: 4 }, Q { id: 5, more: 0, name: \"e\" }, { id: 6, name: \"f\" }]\nlet out = \"\"\nfor _ in range(2) {\n    for row in rows {\n        row.id = row.id + 10\n        out = out + row.name + \"${row.id} \"\n    }\n}\nout";
    assert_eq!(
        string(source),
        "a11 b12 c13 d14 e15 f16 a21 b22 c23 d24 e25 f26 "
    );
}

#[test]
fn a_field_that_is_missing_is_missed_after_the_place_has_found_it_in_others() {
    let read = "fn name(row: any) -> any {\n    return row.name\n}\nlet rows: list<any> = [{ id: 1, name: \"a\" }, { name: \"b\" }, { id: 1 }]\nfor row in rows {\n    name(row)\n}";
    let failed = error(read);
    assert_eq!(
        (failed.line, failed.message.as_str()),
        (2, "record has no field 'name'")
    );
    let write = "let rows: list<any> = [{ id: 1, name: \"a\" }, { id: 1 }]\nfor row in rows {\n    row.name = \"b\"\n}";
    let failed = error(write);
    assert_eq!(failed.line, 3);
    assert!(
        failed.message.starts_with("record has no field 'name'"),
        "{failed:?}"
    );
}

#[test]
fn a_name_in_an_index_may_change_at_the_same_place() {
    let source = "let row: any = { a: 1, b: 2, c: 3 }\nlet out = 0\nfor name in [\"a\", \"b\", \"c\", \"a\"] {\n    row[name] = row[name] * 10\n    out = out * 1000 + row[name]\n}\nout";
    assert_eq!(number(source), 10_020_030_100.0);
}

#[test]
fn the_first_of_two_fields_with_one_name_is_read_every_time() {
    let source = "let texts = [\"{\\\"a\\\": 1, \\\"b\\\": 2}\", \"{\\\"b\\\": 3, \\\"a\\\": 4, \\\"a\\\": 5}\"]\nlet out: list<any> = []\nfor text in texts {\n    let row = Json.parse(text)\n    for _ in range(3) {\n        out.push(row.a)\n    }\n}\nout.join(\" \")";
    let shown = string(source);
    let (first, second) = shown.split_at(6);
    assert_eq!(first, "1 1 1 ");
    let each: Vec<_> = second.split(' ').collect();
    assert!(each.len() == 3 && each.iter().all(|value| *value == each[0]));
}

#[test]
fn one_call_finds_the_method_of_whatever_it_is_called_on() {
    let source = "struct A {\n    n: number,\n    fn len(self) -> number {\n        return self.n\n    }\n}\nstruct B {\n    n: number,\n    fn other(self) -> number {\n        return -1\n    }\n    fn len(self) -> number {\n        return self.n * 2\n    }\n}\nenum E {\n    len(number),\n}\nlet things: list<any> = [\"abc\", [1, 2], A { n: 7 }, \"four\".to_bytes(), B { n: 9 }, { len: fn() -> number { return 11 } }]\nlet out: list<any> = []\nfor _ in range(2) {\n    for thing in things {\n        out.push(thing.len())\n    }\n}\nlet kinds: any = E\nout.join(\" \") + \"${kinds.len(5)}\"";
    assert_eq!(string(source), "3 2 7 4 18 11 3 2 7 4 18 11E.len(5)");
}

#[test]
fn a_field_that_holds_a_function_can_be_replaced_while_it_runs() {
    let source = "let row: any = { go: none, seen: \"\" }\nrow.go = fn(n: number) -> number {\n    row.go = fn(n: number) -> number { return n * 100 }\n    return n + row.go(n)\n}\n[row.go(1), row.go(2), row.go(3)].join(\" \")";
    assert_eq!(string(source), "101 200 300");
}

#[test]
fn tasks_read_other_shapes_at_the_same_place() {
    let source = "let done = channel()\nfn walk(rows: any, by: number) {\n    let sum = 0\n    for _ in range(300) {\n        for row in rows {\n            sum = sum + row.id + row.name.len()\n        }\n    }\n    send(done, sum * by)\n}\nlet first: list<any> = [{ id: 1, name: \"ab\" }, { name: \"abc\", id: 2 }]\nlet second: list<any> = [{ name: \"\", more: 1, id: 5 }]\nspawn(walk, first, 1)\nspawn(walk, second, 10000)\nwalk(first, 100000000)\nlet all = 0\nfor _ in range(3) {\n    all = all + receive(done)\n}\nall";
    assert_eq!(number(source), 240_015_002_400.0);
}

#[test]
fn strings_are_compared_by_what_they_hold() {
    let source = "let same = \"é🧶\"\nlet values: list<any> = [\"\", \"a\", \"b\", \"ab\", \"é\", \"e\u{301}\", same, same, none]\nlet out = \"\"\nfor a in values {\n    for b in values {\n        if a == b {\n            out = out + \"1\"\n        } else {\n            out = out + \"0\"\n        }\n        if a != b {\n            out = out + \"x\"\n        }\n    }\n    if a == \"ab\" {\n        out = out + \"!\"\n    }\n    if a != \"\" {\n        out = out + \"?\"\n    }\n    out = out + \" \"\n}\nout";
    let row = |same: &[usize], end: &str| {
        let cells: String = (0..9)
            .map(|at| if same.contains(&at) { "1" } else { "0x" })
            .collect();
        format!("{cells}{end} ")
    };
    let rows = [
        row(&[0], ""),
        row(&[1], "?"),
        row(&[2], "?"),
        row(&[3], "!?"),
        row(&[4], "?"),
        row(&[5], "?"),
        row(&[6, 7], "?"),
        row(&[6, 7], "?"),
        row(&[8], "?"),
    ];
    assert_eq!(string(source), rows.concat());
}

#[test]
fn a_string_and_another_type_are_compared_as_before() {
    let failed = error("let a: any = \"1\"\nlet b: any = 1\nif a == b {\n    print(a)\n}");
    assert_eq!(
        (failed.line, failed.message.as_str()),
        (3, "cannot use '==' on string and number")
    );
    let failed = error(
        "fn f(a: any, b: any) -> bool {\n    if a < b {\n        return true\n    }\n    return false\n}\nf(\"a\", \"b\")",
    );
    assert_eq!(
        (failed.line, failed.message.as_str()),
        (2, "cannot use '<' on string and string")
    );
}

#[test]
fn an_error_in_a_function_called_without_a_frame_has_the_line_and_the_calls_of_its_caller() {
    let failed = error(
        "fn inner(xs: any) -> any {\n    let own = 5\n    return xs.sum()\n}\nfn outer(xs: any) -> any {\n    return inner(xs)\n}\nouter([1])\nouter([\"a\"])",
    );
    assert_eq!(failed.line, 3);
    assert_eq!(failed.message, "sum needs a number, got string");
    let calls = failed.calls.unwrap();
    assert_eq!(calls.locals, [("own".into(), "5".into())]);
    let shown: Vec<_> = calls.shown.iter().map(ToString::to_string).collect();
    assert_eq!(
        shown,
        [
            "in inner(xs = [\"a\"]), called on line 6",
            "in outer(xs = [\"a\"]), called on line 9",
        ]
    );
}

#[test]
fn a_function_called_without_a_frame_still_needs_room_for_one() {
    let deepest = |last: &str| {
        let fits = |n: usize| {
            run(&format!(
                "fn down(n: number, text: any) -> any {{\n    if n == 0 {{\n        return {last}\n    }}\n    let more = down(n - 1, text)\n    return more\n}}\ndown(5000, \"abc\")\ndown({n}, \"abc\")"
            ))
            .is_ok()
        };
        (9_990..10_010).take_while(|n| fits(*n)).last().unwrap()
    };
    assert_eq!(deepest("text"), deepest("text.len()") + 1);
}

#[test]
fn a_function_that_only_forwards_can_be_passed_around() {
    let source = "let show = Json.stringify\nlet all: list<any> = [1, \"a\", [2]]\nall.map(Json.stringify).join(\"|\") + show({ a: 1 })";
    assert_eq!(string(source), "1|\"a\"|[2]{\"a\":1}");
    let failed = error("let show: any = Json.stringify\nshow(1, 2)");
    assert_eq!(
        (failed.line, failed.message.as_str()),
        (2, "stringify expects 1 argument, got 2")
    );
}

#[test]
fn the_clauses_of_a_function_that_forwards_are_checked() {
    let source = "fn size(text: string) -> number\n    requires text != \"\"\n    ensures result < 4\n{\n    return text.len()\n}\n";
    let failed = error(&format!("{source}size(\"abc\")\nsize(\"\")"));
    assert_eq!(failed.line, 8);
    assert!(failed.message.starts_with("size requires"), "{failed:?}");
    let failed = error(&format!("{source}size(\"abc\")\nsize(\"abcd\")"));
    assert!(failed.message.starts_with("size ensures"), "{failed:?}");
}

#[test]
fn a_call_without_a_frame_and_a_comparison_cost_what_they_did() {
    let work = |call: &str| {
        let mut interpreter = crate::interpreter::Interpreter::new();
        crate::testing::run_in(
            &mut interpreter,
            "fn sizes(text: string, n: number) -> number {\n    let sum = 0\n    for _ in range(n) {\n        sum = sum + text.len()\n        if text == \"abcdefgh\" {\n            sum = sum + 1\n        }\n    }\n    return sum\n}",
        )
        .unwrap();
        let call = crate::parser::Parser::parse(call).unwrap();
        interpreter.work_of(&call, 100).unwrap()
    };
    let (short, long) = (
        work("sizes(\"abcdefgh\", 10)"),
        work("sizes(\"abcdefgh\", 110)"),
    );
    assert_eq!(long - short, 1_800);
    assert_eq!(
        work("sizes(\"abc\", 110)") - work("sizes(\"abc\", 10)"),
        500
    );
}

#[test]
fn more_methods_than_are_remembered_are_all_found() {
    let calls = [
        ("text.len()", "3"),
        ("text.upper()", "ABC"),
        ("text.chars().len()", "3"),
        ("text.contains(\"b\")", "true"),
        ("text.starts_with(\"b\")", "false"),
        ("text.ends_with(\"c\")", "true"),
        ("text.index_of(\"c\")", "2"),
        ("text.slice(1, 2)", "b"),
        ("text.repeat(2)", "abcabc"),
        ("list.len()", "4"),
        ("list.first()", "4"),
        ("list.last()", "2"),
        ("list.contains(9)", "false"),
        ("list.index_of(1)", "1"),
        ("list.sum()", "10"),
        ("list.min()", "1"),
        ("list.max()", "4"),
        ("list.sorted().join(\"\")", "1234"),
        ("list.reversed().join(\"\")", "2314"),
        ("(7).to_string()", "7"),
        ("true.to_string()", "true"),
    ];
    let mut source = String::from("let text = \"abc\"\nlet list = [4, 1, 3, 2]\n");
    let mut wanted = String::new();
    for function in 0..12 {
        let shown: Vec<String> = (0..calls.len())
            .map(|at| calls[(at + function) % calls.len()].0.to_string())
            .map(|call| format!("${{{call}}}"))
            .collect();
        source += &format!(
            "fn f{function}() -> string {{\n    return '{}'\n}}\n",
            shown.join(" ")
        );
        wanted += &(0..calls.len())
            .map(|at| calls[(at + function) % calls.len()].1)
            .collect::<Vec<_>>()
            .join(" ");
    }
    let all: Vec<String> = (0..12).map(|function| format!("f{function}()")).collect();
    source += &format!(
        "fn all() -> string {{\n    return {}\n}}\nall()\nall()",
        all.join(" + ")
    );
    assert_eq!(string(&source.replace('\'', "\"")), wanted);
}

#[test]
fn an_item_or_a_field_that_is_only_compared_gives_the_same_answer() {
    let source = "struct Thing { name: any, more: any }
enum Mood { Good, Bad(any) }
fn item(x: any, y: any) -> string {
    let found = \"\"
    if x[0] == y { found = found + \"=\" }
    if x[0] != y { found = found + \"!\" }
    if x[0] == \"a\" { found = found + \"a\" }
    if x[0] == none { found = found + \"n\" }
    if x[0] != none { found = found + \"s\" }
    return found
}
fn field(x: any, y: any) -> string {
    let found = \"\"
    if x.name == y { found = found + \"=\" }
    if x.name != y { found = found + \"!\" }
    if x.name == \"a\" { found = found + \"a\" }
    if x.name == none { found = found + \"n\" }
    if x.name != none { found = found + \"s\" }
    return found
}
fn all(x: any, y: any) -> string {
    return [item([x, 1], y), field({ name: x }, y), field({ more: 1, name: x }, y), field(Thing { name: x, more: 1 }, y)].join(\" \")
}
";
    let ask = |x: &str, y: &str| string(&format!("{source}all({x}, {y})"));
    assert_eq!(ask("\"a\"", "\"a\""), "=as =as =as =as");
    assert_eq!(ask("\"é\"", "\"a\""), "!s !s !s !s");
    assert_eq!(ask("none", "none"), "=n =n =n =n");
    assert_eq!(ask("none", "1"), "!n !n !n !n");
    let alone = |x: &str, y: &str| {
        let source = source
            .replace("    if x[0] == \"a\" { found = found + \"a\" }\n", "")
            .replace("    if x.name == \"a\" { found = found + \"a\" }\n", "");
        string(&format!("{source}all({x}, {y})"))
    };
    assert_eq!(alone("2", "2"), "=s =s =s =s");
    assert_eq!(alone("0 / 0", "0 / 0"), "!s !s !s !s");
    assert_eq!(alone("true", "true"), "=s =s =s =s");
    assert_eq!(alone("[1, 0 / 0]", "[1, 0 / 0]"), "!s !s !s !s");
    assert_eq!(alone("[1, [\"a\"]]", "[1, [\"a\"]]"), "=s =s =s =s");
    assert_eq!(alone("{ a: 1, b: 2 }", "{ b: 2, a: 1 }"), "=s =s =s =s");
    assert_eq!(alone("Mood.Bad([1])", "Mood.Bad([1])"), "=s =s =s =s");
    assert_eq!(alone("Mood.Good", "Mood.Bad(1)"), "!s !s !s !s");
}

#[test]
fn a_comparison_in_place_reads_its_left_side_before_the_right_one_changes_it() {
    let source = "fn put(xs: any, x: any) -> any {
    xs[0] = x
    return x
}
fn rename(r: any, x: any) -> any {
    r.name = x
    return x
}
fn ask(xs: any, r: any) -> list<any> {
    let found: list<any> = []
    if xs[0] == put(xs, \"new\") { found.push(1) }
    if xs[0] == put(xs, \"new\") { found.push(2) }
    if r.name == rename(r, \"new\") { found.push(3) }
    if r.name == rename(r, \"new\") { found.push(4) }
    if put(xs, \"end\") == xs[0] { found.push(5) }
    if rename(r, \"end\") == r.name { found.push(6) }
    let x: any = \"end\"
    if (match put(xs, 7) { it => { x = it } }) == none && xs[0] == x { found.push(7) }
    return found
}
";
    assert_eq!(
        string(&format!(
            "{source}\"${{ask([\"old\", 1], {{ name: \"old\" }})}}\""
        )),
        "[2, 4, 5, 6, 7]"
    );
}

#[test]
fn a_comparison_in_place_fails_as_one_on_the_stack_does() {
    let failed = |body: &str, x: &str| {
        let error = error(&format!(
            "struct Thing {{\n    name: any,\n    fn size(self) -> number {{ return 1 }}\n}}\nfn ask(x: any, y: any) -> any {{\n    let own = 5\n    {body}\n    return own\n}}\nask({x}, \"b\")"
        ));
        let calls = error.calls.as_ref().expect("the call is shown");
        assert_eq!(calls.locals, [("own".to_string(), "5".to_string())]);
        assert_eq!(calls.shown[0].function, "ask");
        (error.line, error.message)
    };
    for (body, x, line, message) in [
        (
            "if x[2] == y { own = 1 }",
            "[1, \"a\"]",
            7,
            "index 2 is out of range, the length is 2",
        ),
        (
            "if x[0] == y { own = 1 }",
            "[]",
            7,
            "index 0 is out of range, the length is 0",
        ),
        (
            "if x[0.5] == y { own = 1 }",
            "[\"a\"]",
            7,
            "index must be a whole number, got 0.5",
        ),
        (
            "if x[0] == y { own = 1 }",
            "none",
            7,
            "cannot index into none",
        ),
        (
            "if x[0] == y { own = 1 }",
            "{ name: 1 }",
            7,
            "record fields are named with strings, got number",
        ),
        (
            "if x[0] == y { own = 1 }",
            "[1, \"a\"]",
            7,
            "cannot use '==' on number and string",
        ),
        (
            "if x[0] < y { own = 1 }",
            "[\"a\", 1]",
            7,
            "cannot use '<' on string and string",
        ),
        (
            "if x.name == y { own = 1 }",
            "none",
            7,
            "cannot read field 'name' of none, use '?.name' if it might be none",
        ),
        (
            "if x.name == y { own = 1 }",
            "{ more: 1 }",
            7,
            "record has no field 'name'",
        ),
        (
            "if x.name != y { own = 1 }",
            "{ name: 1 }",
            7,
            "cannot use '!=' on number and string",
        ),
        (
            "if x.size == y { own = 1 }",
            "Thing { name: 1 }",
            7,
            "'size' is a method of Thing, call it like value.size(...)",
        ),
        (
            "if x.more == y { own = 1 }",
            "Thing { name: 1 }",
            7,
            "Thing has no field 'more'",
        ),
        (
            "if x.name == 1 { own = 1 }",
            "{ name: \"a\" }",
            7,
            "cannot use '==' on string and number",
        ),
    ] {
        assert_eq!(
            failed(body, x),
            (line, message.to_string()),
            "{body} with {x}"
        );
    }
    let source = "fn same(x: any) -> any { return x }\nfn ask(x: any, y: any) -> any {\n    if same(\n        x[3]) == y { return 1 }\n    return 0\n}\n";
    assert_eq!(error(&format!("{source}ask([1], 1)")).line, 4);
}

#[test]
fn a_comparison_in_place_costs_what_it_did() {
    let work = |thing: &str, times: usize| {
        let mut interpreter = crate::interpreter::Interpreter::new();
        crate::testing::run_in(
            &mut interpreter,
            "fn count(x: any, r: any, y: any, n: number) -> number {\n    let sum = 0\n    for _ in range(n) {\n        if x[0] == y { sum = sum + 1 }\n        if r.name == y { sum = sum + 1 }\n        if r.name == none { sum = sum + 1 }\n    }\n    return sum\n}",
        )
        .unwrap();
        let call = format!("count([{thing}], {{ more: 1, name: {thing} }}, \"abcdefgh\", {times})");
        let call = crate::parser::Parser::parse(&call).unwrap();
        interpreter.work_of(&call, 100).unwrap()
    };
    assert_eq!(work("\"abcdefgh\"", 110) - work("\"abcdefgh\"", 10), 1_700);
    assert_eq!(work("\"abc\"", 110) - work("\"abc\"", 10), 100);
}
