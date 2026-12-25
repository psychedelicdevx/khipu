use crate::testing::{boolean, error, number, run_files, string};

const CONNECT: &str = "fn connect(host: string, port: number = 5432, secure = true) -> string {
    return \"${host}:${port} ${secure}\"
}
";

#[test]
fn a_parameter_left_out_takes_its_default() {
    let said = |call: &str| string(&format!("{CONNECT}{call}"));
    assert_eq!(said("connect(\"db\")"), "db:5432 true");
    assert_eq!(said("connect(\"db\", 1)"), "db:1 true");
    assert_eq!(said("connect(\"db\", 1, false)"), "db:1 false");
    assert_eq!(number("let f = fn(a = -2) { return a }\nf()"), -2.0);
    assert!(boolean("let f = fn(a = none) { return a }\nf() == none"));
    assert_eq!(
        number(
            "fn outer() {\n    fn inner(a, b = a * 2) { return a + b }\n    return inner(3)\n}\nouter()"
        ),
        9.0
    );
}

#[test]
fn a_default_is_computed_at_each_call() {
    assert_eq!(
        string(
            "let made = 0
fn next() -> number {
    made = made + 1
    return made
}
fn add(item: number, to: list<number> = [], id: number = next()) -> list<number> {
    push(to, item * 10 + id)
    return to
}
\"${add(1)} ${add(2)} ${add(3, [0])} ${add(4, [], 0)} ${add(5)}\""
        ),
        "[11] [22] [0, 33] [40] [54]"
    );
    assert_eq!(
        number(
            "fn later(a = 5, f = fn() { return a }) {\n    a = a + 1\n    return f()\n}\nlater()"
        ),
        6.0
    );
}

#[test]
fn methods_and_calls_the_checker_cannot_see_take_defaults_too() {
    let program = "struct Shop {
    name: string
    fn open(name: string = \"corner\") -> Shop {
        return Shop { name: name }
    }
    fn sells(self, what: string, times: number = 1 + 1) -> string {
        return \"${self.name} ${what} ${times}\"
    }
}
fn any(value) {
    return value
}
";
    let said = |call: &str| string(&format!("{program}{call}"));
    assert_eq!(said("Shop.open().sells(\"tea\")"), "corner tea 2");
    assert_eq!(said("any(Shop).open(\"b\").sells(\"tea\", 1)"), "b tea 1");
    assert_eq!(said("any(Shop.open()).sells(\"tea\")"), "corner tea 2");
    assert_eq!(said("{ open: Shop.open }.open().name"), "corner");
    let files = [
        ("lib.kp", CONNECT),
        (
            "main.kp",
            "import { connect } from \"lib.kp\"\nimport lib from \"lib.kp\"\nconnect(\"a\") + \", \" + lib.connect(\"b\", 1)",
        ),
    ];
    let said = run_files("defaults", &files).unwrap().unwrap();
    assert_eq!(said.to_string(), "a:5432 true, b:1 true");
}

#[test]
fn a_task_starts_with_the_defaults() {
    assert_eq!(
        number(
            "let out = channel()
fn work(a: number, b: number = 20, c: number = a + b) {
    send(out, a + b + c)
}
spawn(work, 1)
receive(out)"
        ),
        42.0
    );
}

#[test]
fn a_function_with_defaults_stays_native() {
    let program = "fn NAME(n: number, step: number = 2, up: bool = true) -> number {
    let total = 0
    let at = 0
    while at < n {
        total = total + (if_up(up) * at)
        at = at + step
    }
    return total
}
fn if_up(up: bool) -> number {
    if up {
        return 1
    }
    return -1
}
fn twice_NAME(n: number) -> number {
    return NAME(n) + NAME(n, 1, false)
}
";
    let program = program.replace("NAME", "default_steps");
    assert_eq!(number(&format!("{program}default_steps(1000)")), 249_500.0);
    assert!(crate::native::compiled("default_steps"));
    assert_eq!(
        number(&format!(
            "{program}let sum = 0\nfor i in 0..200 {{\n    sum = sum + twice_default_steps(10)\n}}\nsum"
        )),
        -5000.0
    );
    assert!(crate::native::compiled("twice_default_steps"));
}

#[test]
fn contracts_see_the_default() {
    let program = "fn half(n: number, by: number = n - 6) -> number
    requires by != 0
    ensures result * by == n
{
    return n / by
}
";
    assert_eq!(number(&format!("{program}half(8)")), 4.0);
    let found = error(&format!("{program}\nhalf(6)"));
    assert_eq!(
        (found.line, found.message.as_str()),
        (8, "half requires by != 0 (n = 6, by = 0)")
    );
}

#[test]
fn defaults_say_what_is_wrong() {
    for (source, line, message) in [
        ("connect()", 4, "connect expects at least 1 argument, got 0"),
        (
            "connect(\"a\", 1, true, 2)",
            4,
            "connect expects at most 3 arguments, got 4",
        ),
        (
            "let f = [connect][0]\nf()",
            5,
            "f expects 3 arguments, got 0",
        ),
        (
            "[connect][0](\"db\", port: 4)",
            4,
            "this function takes no arguments by name",
        ),
        (
            "fn any(f) { return f }\nany(connect)()",
            5,
            "connect expects at least 1 argument, got 0",
        ),
        (
            "fn f(a: number = \"x\") {}",
            4,
            "'a' should be number, got string",
        ),
        (
            "\nfn f(a: number, b: list<number> = [\"x\"]) {}",
            5,
            "'b' should be list<number>, got list<string>",
        ),
        (
            "fn f(a = 1, b) {}",
            4,
            "'b' needs a default, because 'a' before it has one",
        ),
        (
            "fn f(a = b, b = 1) {}",
            4,
            "the default of 'a' can only use the parameters before it, not 'b'",
        ),
        (
            "fn f(a = a + 1) {}",
            4,
            "the default of 'a' can only use the parameters before it, not 'a'",
        ),
        (
            "struct S {\n    x: number\n    fn m(self, a, b = 1) {}\n}\nS { x: 1 }.m()",
            8,
            "m expects at least 1 argument, got 0",
        ),
        (
            "struct S {\n    x: number\n    fn m(self, a, b = 1) {}\n}\nfn any(s) { return s }\nany(S { x: 1 }).m()",
            9,
            "S.m expects at least 1 argument, got 0",
        ),
    ] {
        let found = error(&format!("{CONNECT}{source}"));
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, message),
            "{source}"
        );
    }
}

#[test]
fn an_argument_can_be_given_by_name() {
    let said = |call: &str| string(&format!("{CONNECT}{call}"));
    assert_eq!(said("connect(\"db\", secure: false)"), "db:5432 false");
    assert_eq!(
        said("connect(\"db\", secure: false, port: 1)"),
        "db:1 false"
    );
    assert_eq!(said("connect(port: 2, host: \"b\")"), "b:2 true");
    assert_eq!(
        said("connect(\n    \"db\",\n    port: 5,\n    secure: 1 > 2,\n)"),
        "db:5 false"
    );
    assert_eq!(
        said("let record = { connect: connect }\nrecord.connect(\"db\", port: 4)"),
        "db:4 true"
    );
    assert_eq!(number("[1, 2, 3, 4].slice(start: 1, end: 3).len()"), 2.0);
    assert_eq!(
        string(
            "let order = \"\"
fn note(what: string) -> string {
    order = order + what
    return what
}
fn f(a: string, b: string, c: string = note(\"c\")) {}
f(b: note(\"b\"), a: note(\"a\"))
order"
        ),
        "bac"
    );
}

#[test]
fn methods_take_arguments_by_name() {
    let program = "struct Point {
    x: number
    y: number
    fn at(x: number, y: number = 0) -> Point {
        return Point { x: x, y: y }
    }
    fn moved(self, right: number = 0, down: number = 0) -> Point {
        return Point { x: self.x + right, y: self.y + down }
    }
    fn shown(self) -> string {
        return \"${self.x},${self.y}\"
    }
}
fn any(value) {
    return value
}
";
    let said = |call: &str| string(&format!("{program}{call}"));
    assert_eq!(said("Point.at(y: 2, x: 1).shown()"), "1,2");
    assert_eq!(said("Point.at(1).moved(down: 5).shown()"), "1,5");
    assert_eq!(said("any(Point).at(y: 2, x: 1).shown()"), "1,2");
    assert_eq!(said("any(Point.at(1)).moved(down: 5).shown()"), "1,5");
}

#[test]
fn a_call_by_name_stays_native() {
    let program = "fn weigh(a: number, b: number = 2, c: number = 3) -> number {
    return a * 100 + b * 10 + c
}
fn weigh_all(n: number) -> number {
    let total = 0
    for i in 0..n {
        total = total + weigh(i, c: 1) - weigh(i, b: 1)
    }
    return total
}
weigh_all(1000)";
    assert_eq!(number(program), 8000.0);
    assert!(crate::native::compiled("weigh_all"));
}

#[test]
fn arguments_by_name_say_what_is_wrong() {
    for (source, line, message) in [
        (
            "connect(\"a\", prot: 1)",
            4,
            "connect has no parameter 'prot'",
        ),
        (
            "connect(\"a\", host: \"b\")",
            4,
            "connect gets 'host' twice",
        ),
        (
            "connect(\"a\", port: 1, port: 2)",
            4,
            "connect gets 'port' twice",
        ),
        ("connect(port: 1)", 4, "connect is missing 'host'"),
        (
            "connect(\"a\", port: 1, true)",
            4,
            "the argument after 'port' needs a name too",
        ),
        (
            "connect(\n    \"a\",\n    port: \"b\")",
            6,
            "argument 'port' of 'connect' should be number, got string",
        ),
        (
            "connect(1, port: 1)",
            4,
            "argument 1 of 'connect' should be string, got number",
        ),
        ("print(value: 1)", 4, "print takes no arguments by name"),
        ("len(value: [])", 4, "len takes no arguments by name"),
        (
            "fn any(f) { return f }\nany(connect)(\"a\", prot: 1)",
            5,
            "connect has no parameter 'prot'",
        ),
        (
            "fn any(f) { return f }\nany(connect)(port: 1)",
            5,
            "connect is missing 'host'",
        ),
        (
            "enum E { A(number) }\nE.A(x: 1)",
            5,
            "E.A takes no arguments by name",
        ),
        ("\"a\".upper(x: 1)", 4, "string.upper has no parameter 'x'"),
    ] {
        let found = error(&format!("{CONNECT}{source}"));
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, message),
            "{source}"
        );
    }
}

#[test]
fn a_field_left_out_takes_its_default() {
    let program = "struct Config {
    host: string
    port: number = 5432
    low: number = -1
    tags: list<string> = []
    more: record = { a: [1] }
    note: string?
}
";
    assert_eq!(
        string(&format!(
            "{program}let a = Config {{ host: \"a\" }}
let b = Config {{ port: 1, host: \"b\", tags: [\"x\"] }}
push(a.tags, \"y\")
let c = Config {{ host: \"c\" }}
\"${{a}} ${{b.port}} ${{b.tags}} ${{c.tags}} ${{c.more.a[0] + c.low}} ${{c.note == none}}\""
        )),
        "Config { host: \"a\", port: 5432, low: -1, tags: [\"y\"], more: {a: [1]}, note: none } 1 [\"x\"] [] 0 true"
    );
    assert_eq!(
        number(&format!(
            "{program}let out = channel()
fn work(c: Config) {{
    send(out, c.port + Config {{ host: \"t\" }}.port)
}}
spawn(work, Config {{ host: \"a\" }})
receive(out)"
        )),
        10864.0
    );
    for (source, line, message) in [
        ("Config { port: 1 }", 9, "Config is missing field 'host'"),
        (
            "struct S {\n    x: number = \"a\"\n}",
            10,
            "'S.x' should be number, got string",
        ),
        (
            "struct S {\n    x: number = 1 + 1\n}",
            10,
            "the default of field 'x' has to be written out, like 1, \"a\", [] or {}",
        ),
    ] {
        let found = error(&format!("{program}{source}"));
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, message),
            "{source}"
        );
    }
}

#[test]
fn a_pipe_puts_the_value_first() {
    let program = "fn add(a: number, b: number = 1) -> number {
    return a + b
}
fn sum(items: list<number>) -> number {
    let total = 0
    for item in items {
        total = total + item
    }
    return total
}
let tools = { twice: fn(n) { return n * 2 }, all: [add] }
";
    let given = |call: &str| number(&format!("{program}{call}"));
    assert_eq!(given("5 |> add"), 6.0);
    assert_eq!(given("5 |> add(2) |> add(b: 10)"), 17.0);
    assert_eq!(given("1 + 2 |> add"), 4.0);
    assert_eq!(given("1..4 |> sum"), 6.0);
    assert_eq!(given("0..=10 by 5 |> sum |> tools.twice"), 30.0);
    assert_eq!(given("5 |> tools.all[0..1][0]"), 6.0);
    assert_eq!(given("5 |> fn(n) { return n - 1 }"), 4.0);
    assert_eq!(given("[7, 8][0 |> add]"), 8.0);
    assert_eq!(
        given("let n = [1, 2]\n    |> sum\n\n    // and twice\n    |> tools.twice\nn"),
        6.0
    );
    assert_eq!(given("fn f() {\n    return 1\n        |> add\n}\nf()"), 2.0);
}

#[test]
fn a_pipe_says_what_is_wrong_on_its_line() {
    let program = "fn add(a: number, b: number) -> number {
    return a + b
}
fn any(x) {
    return x
}
";
    for (source, line, message) in [
        ("1\n    |> add", 8, "add expects 2 arguments, got 1"),
        ("1\n    |> any\n    |> 5", 9, "number is not a function"),
        (
            "\"a\"\n    |> add(1)",
            7,
            "argument 1 of 'add' should be number, got string",
        ),
        (
            "any(\"a\")\n    |> any\n    |> add(1)\n    |> any",
            2,
            "cannot use '+' on string and number, use \"${...}\" to put values inside a string",
        ),
        ("1 |>", 7, "unexpected end of input"),
    ] {
        let found = error(&format!("{program}{source}"));
        assert_eq!(
            (found.line, found.message.as_str()),
            (line, message),
            "{source}"
        );
    }
}
