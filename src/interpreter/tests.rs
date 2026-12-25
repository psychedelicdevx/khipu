use super::{Interpreter, Value};
use crate::testing::{boolean, error, number, run, string};
use crate::{lexer::lex, parser::Parser};

#[test]
fn a_function_with_clauses_can_leave_out_its_body() {
    let half = "fn half(n: number) -> number\n    requires n > 0\n    ensures result * 2 == n\n";
    assert_eq!(number(&format!("{half}\n1 + 1")), 2.0);
    let called = error(&format!("{half}\nlet x = 1\nhalf(4)"));
    assert_eq!(
        (called.line, called.message.as_str()),
        (6, "half has no body yet")
    );
    assert_eq!(
        error(&format!("{half}\nhalf(0)")).message,
        "half requires n > 0 (n = 0)"
    );
    let looped = error(&format!(
        "{half}\nfn all(n: number) -> number {{\n    let total = 0\n    for i in range(n) {{\n        total = total + half(i + 1)\n    }}\n    return total\n}}\nall(1000)"
    ));
    assert_eq!(
        (looped.line, looped.message.as_str()),
        (8, "half has no body yet")
    );
    assert_eq!(
        error(&format!("{half}\nlet s: string = half(4)")).message,
        "'s' should be string, got number"
    );
    let clause = error("fn name() -> string\n    ensures result > 1\n");
    assert_eq!(
        (clause.line, clause.message.as_str()),
        (2, "cannot use '>' on string and number")
    );
    let bare = error("fn f()\n\n1");
    assert_eq!(
        (bare.line, bare.message.as_str()),
        (1, "expected '{', got end of line")
    );
    assert_eq!(
        error("fn outer() {\n    fn inner(n: number)\n        requires n > 0\n}").message,
        "expected '{', got '}'"
    );
    assert_eq!(
        error("let f = fn(n: number)\n    requires n > 0\nlet g = 1").message,
        "expected '{', got 'let'"
    );
}

#[test]
fn respects_precedence_and_parentheses() {
    assert_eq!(number("2 + 3 * 4"), 14.0);
    assert_eq!(number("(2 + 3) * 4"), 20.0);
    assert_eq!(number("8 / 2 / 2"), 2.0);
    assert_eq!(number("-2 * 3"), -6.0);
    assert_eq!(number("17 % 5"), 2.0);
}

#[test]
fn bit_operations_work_on_whole_numbers() {
    for (source, value) in [
        ("0b1100 & 0b1010", 8.0),
        ("0b1100 | 0b1010", 14.0),
        ("0b1100 ^ 0b1010", 6.0),
        ("~5", -6.0),
        ("~~5", 5.0),
        ("-1 & 0xff", 255.0),
        ("-7 >> 1", -4.0),
        ("1 << 52", 4_503_599_627_370_496.0),
        ("-1 << 53", -9_007_199_254_740_992.0),
        ("~9007199254740991", -9_007_199_254_740_992.0),
        ("~-9007199254740992", 9_007_199_254_740_991.0),
        ("5 >> 53", 0.0),
        ("1 | 6 ^ 3 & 2 << 1 + 0", 7.0),
        ("8 >> 1 << 2 >> 1", 8.0),
        ("if 6 & 3 == 2 { 1 } else { 0 }\n1", 1.0),
        (
            "let xs: list<list<number>> = [[6]]\nxs[0][0] &= 3\nxs[0][0] <<= 4\nxs[0][0] |= 1\nxs[0][0] ^= 3\nxs[0][0] >>= 1\nxs[0][0]",
            17.0,
        ),
    ] {
        assert_eq!(number(source), value, "{source}");
    }
    assert!(!boolean("4 & 1 == 1 || false"));
}

#[test]
fn bit_operations_say_which_number_does_not_fit() {
    let range = "-9007199254740992 to 9007199254740991";
    for (source, message) in [
        ("1.5 & 1", "'&' needs whole numbers, got 1.5".to_string()),
        ("1 | 0 / 0", "'|' needs whole numbers, got NaN".to_string()),
        ("~0.5", "'~' needs whole numbers, got 0.5".to_string()),
        (
            "9007199254740992 ^ 1",
            format!("'^' needs numbers from {range}, got 9007199254740992"),
        ),
        (
            "1 << 54",
            "'<<' shifts by 0 to 53 places, got 54".to_string(),
        ),
        (
            "1 >> -1",
            "'>>' shifts by 0 to 53 places, got -1".to_string(),
        ),
        (
            "3 << 52",
            format!("3 << 52 does not fit, '<<' gives numbers from {range}"),
        ),
        (
            "let a: any = true\na & 1",
            "cannot use '&' on bool and number".to_string(),
        ),
        (
            "let a: any = true\n~a",
            "cannot use '~' on bool".to_string(),
        ),
        (
            "true | false",
            "cannot use '|' on bool and bool".to_string(),
        ),
        ("~\"a\"", "cannot use '~' on string".to_string()),
    ] {
        let failed = error(source);
        assert_eq!(failed.message, message, "{source}");
        assert!(failed.code().is_some(), "{message}");
    }
}

#[test]
fn runs_a_multi_line_program() {
    let source = "// set up\nlet x = 2 + 3\n\nlet y = x * 4 // twenty\ny";
    assert_eq!(number(source), 20.0);
}

#[test]
fn a_parse_error_points_at_the_token_it_names() {
    let twice =
        crate::parser::Parser::parse("let x = 1\nlet p = { x: 1, y: 2, x: 3 }").unwrap_err();
    assert_eq!((twice.line, twice.column), (2, Some((22, 1))));
    let ahead = crate::parser::Parser::parse("let x = 1 let y = 2").unwrap_err();
    assert_eq!(ahead.column, Some((10, 3)));
    let unnamed = crate::parser::Parser::parse("1 + 2 = 3").unwrap_err();
    assert_eq!(unnamed.column, None);
}

#[test]
fn a_run_time_error_points_at_the_item_that_failed() {
    let failed = error("let xs: any = [1]\nlet r = [\n  xs[0],\n  xs[5],\n]");
    assert_eq!(failed.message, "index 5 is out of range, the length is 1");
    assert_eq!(failed.line, 4);
}

#[test]
fn match_is_an_expression_anywhere() {
    let program = "fn f(n) {\n    let a = 10\n    let xs = [a, match n { 0 => 1, k => k + a }]\n    xs[0] = 2 * match n { 0 => 3, _ => 4 }\n    return xs[0] + xs[1] + match a { 10 => 100, _ => 0 }\n}\nlet total = 0\nfor i in [1, 2, 3] {\n    total = total + match i { 3 => { break }, k => k }\n}\nf(0) + f(5) + total";
    assert_eq!(
        number(program),
        6.0 + 1.0 + 100.0 + 8.0 + 15.0 + 100.0 + 3.0
    );
}

#[test]
fn checks_contracts() {
    let divide = "fn divide(a: number, b: number) -> number\n    requires b != 0\n    ensures result * b == a\n    example divide(6, 3) == 2\n{\n    return a / b\n}\n";
    assert_eq!(number(&format!("{divide}divide(9, 3)")), 3.0);
    let broken = error(&format!("{divide}let x = 1\ndivide(x, 0)"));
    assert_eq!(broken.message, "divide requires b != 0 (a = 1, b = 0)");
    assert_eq!(broken.line, 9);
    assert_eq!(
        error("fn g(n) ensures result > 5 {\n    print(match n { _ => { return 1 } })\n    return 9\n}\ng(1)").message,
        "g ensures result > 5, but it returned 1"
    );
    let untyped = error("fn f(n) requires n { return n }\n\nf(1)");
    assert_eq!(untyped.message, "requires needs true or false, got number");
    assert_eq!(untyped.line, 1);
    let after = error("fn f(n)\n    ensures n\n{\n    return 1\n}\nf(1)");
    assert_eq!(after.message, "ensures needs true or false, got number");
    assert_eq!(after.line, 2);
    assert_eq!(
        error("fn f(s: string) requires s == \"a\" { return s }\nf(\"b c\")").message,
        "f requires s == \"a\" (s = \"b c\")"
    );

    let wrong = error(
        "fn up(n: number) -> number\n    ensures result > n\n{\n    if n > 0 {\n        return n + 1\n    }\n    return n\n}\nup(1) + up(-1)",
    );
    assert_eq!(wrong.message, "up ensures result > n, but it returned -1");
    assert_eq!(wrong.line, 7);

    assert_eq!(
        error("fn outer() {\n    fn inner()\n        example inner() == none\n    {\n    }\n}")
            .message,
        "examples can only be written on top-level functions and methods"
    );
    assert_eq!(
        number("let requires = 2\nlet example = 3\nrequires * example"),
        6.0
    );
}

#[test]
fn a_budget_stops_a_program_that_never_ends() {
    let program = Parser::new(lex("let i = 0\nwhile true {\n    i = i + 1\n}").unwrap())
        .parse_program()
        .unwrap();
    let mut interpreter = Interpreter::new();
    let stopped = interpreter.run_with_budget(&program, 3).unwrap_err();
    assert_eq!(stopped.message, "out of time");
    let again = Parser::new(lex("1 + 1").unwrap()).parse_program().unwrap();
    assert!(matches!(interpreter.run(&again).unwrap(), Some(Value::Number(n)) if n == 2.0));
}

#[test]
fn tasks_take_turns_inside_deep_recursion() {
    let mut interpreter = Interpreter::new();
    let program = Parser::new(
            lex("fn count(n: number) -> number {\n    if n == 0 {\n        return 0\n    }\n    return count(n - 1) + 1\n}\nfn twice() -> number {\n    return count(8000) + count(8000)\n}")
                .unwrap(),
        )
        .parse_program()
        .unwrap();
    interpreter.run(&program).unwrap();
    let twice = {
        let globals = interpreter.vm.globals.borrow();
        let slot = globals.names.iter().position(|n| n == "twice").unwrap();
        globals.values[slot].clone().unwrap()
    };
    let mut task = crate::vm::Vm::task(std::path::Path::new("."));
    task.prepare(twice, Vec::new()).unwrap();
    let paused = task.resume().unwrap_err();
    assert_eq!(paused.message, crate::task::YIELDED);
    let finished = task.resume().unwrap();
    assert!(matches!(finished, Value::Number(n) if n == 16000.0));
}

#[test]
fn reports_every_error_with_its_line() {
    let cases: &[(&str, usize, &str)] = &[
        ("let x: Thing = 1", 1, "unknown type 'Thing'"),
        (
            "struct A {\n    x: number,\n    fn x(self) -> number {\n        return 1\n    }\n}",
            1,
            "A has both a field and a method called 'x'",
        ),
        (
            "let xs: list? = none\nxs[0]",
            2,
            "cannot index into a value that might be none",
        ),
        ("let n = 5\nn[0]", 2, "cannot index into number"),
        ("let s = -\"a\"", 1, "'-' needs a number, got string"),
        ("let b = !1", 1, "'!' needs true or false, got number"),
        (
            "struct A {\n    fn go(self) -> number {\n        return 1\n    }\n}\nlet a = A {}\nprint(a.go)",
            7,
            "'go' is a method of A, call it like value.go(...)",
        ),
        (
            "struct A {\n    fn go(self) -> number {\n        return 1\n    }\n}\nA.go()",
            6,
            "A.go needs a A, call it on a value instead",
        ),
        (
            "enum E {\n    A(number),\n}\nlet e = E.A",
            4,
            "E.A holds 1 value, write E.A(...)",
        ),
        (
            "enum E {\n    A,\n}\nlet e = E.B",
            4,
            "E has no variant 'B'",
        ),
        (
            "struct A {\n    fn make() -> number {\n        return 1\n    }\n}\nlet a = A {}\na.make()",
            7,
            "A.make has no 'self', call it as A.make(...)",
        ),
        ("push([1])", 1, "push expects 2 arguments, got 1"),
        (
            "let n = 1\nmatch n {\n    \"a\" => print(1),\n    _ => print(2),\n}",
            3,
            "this match is on number, but the pattern is a string",
        ),
        (
            "enum E {\n    A,\n}\nenum F {\n    B,\n}\nlet e = E.A\nmatch e {\n    F.B => print(1),\n    _ => print(2),\n}",
            9,
            "this match is on E, but the pattern is F.B",
        ),
        (
            "let n = 1\nmatch n {\n    E.A => print(1),\n    _ => print(2),\n}",
            3,
            "this match is on number, which has no variants like A",
        ),
        (
            "let b = true\nmatch b {\n    true => print(1),\n}",
            2,
            "match on bool needs both true and false, or a '_' arm",
        ),
        ("let x = (1 + 2", 1, "expected ')', got end of input"),
        (
            "if true {\n    fn f()\n        example f() == none\n    {\n    }\n}",
            3,
            "examples can only be written on top-level functions and methods",
        ),
        (
            "if true {\n    test \"t\" { assert_eq(1, 2) }\n}",
            2,
            "tests can only be written at the top level",
        ),
        (
            "struct point { x: number }",
            1,
            "struct names start with a capital letter, so 'point' cannot be one",
        ),
        ("let x = (1 +\nlet y = 2", 1, "unexpected end of line"),
        ("let x = (\"a\" \"b\")", 1, "expected ')', got string"),
        (
            "fn f(a: number) { return a",
            1,
            "expected '}', got end of input",
        ),
        ("let x = [1, 2", 1, "expected ']', got end of input"),
        (
            "select {\n    x => 1\n}",
            2,
            "expected receive(channel) at the start of a select arm, got 'x'",
        ),
        ("let x = 1.2.3", 1, "'1.2.3' is not a valid number"),
        ("let x = 1 @ 2", 1, "unexpected character '@'"),
        (
            "let x = 1\nprint('a')",
            2,
            "unexpected character ''', a string is written with double quotes",
        ),
        ("let s = \"\\q\"", 1, "unknown escape '\\q'"),
        (
            "\"a\".repeat(-1)",
            1,
            "repeat needs a count of 0 or more, got -1",
        ),
        (
            "[1, \"a\"].sorted()",
            1,
            "can only sort numbers or strings, got number and string",
        ),
        ("Math.log(0)", 1, "log needs a number above 0, got 0"),
        (
            "fn f(n: number) -> number {\n    return f(n + 1)\n}\nf(0)",
            2,
            "too much recursion: more than 10000 calls deep",
        ),
        (
            "x = x + 1",
            1,
            "'x' is not defined, use 'let x = ...' first",
        ),
        (
            "fn f(x) {\n    return -x\n}\nf(\"a\")",
            2,
            "'-' needs a number, got string",
        ),
        (
            "fn f(x) {\n    return !x\n}\nf(1)",
            2,
            "'!' needs true or false, got number",
        ),
        (
            "fn f(e) {\n    return e.Nope(1)\n}\nenum E {\n    A(number),\n}\nf(E)",
            2,
            "E has no variant 'Nope'",
        ),
        (
            "fn f(e) {\n    return e.A(1, 2)\n}\nenum E {\n    A(number),\n}\nf(E)",
            2,
            "E.A holds 1 value, got 2",
        ),
        (
            "fn f(x) {\n    x.name = 1\n}\nf(5)",
            2,
            "cannot set field 'name' on number",
        ),
        (
            "fn f(x) {\n    return match x {\n        1 => 2,\n    }\n}\nf(3)",
            2,
            "no match arm for 3",
        ),
        (
            "fn f(x) {\n    for k in x {\n    }\n}\nf({ a: 1 })",
            2,
            "for needs a list or a string, got record, try 'for key in keys(record)'",
        ),
        (
            "fn f(x) {\n    return x[0]\n}\nf(5)",
            2,
            "cannot index into number",
        ),
        (
            "struct A {\n    fn go(self) -> number {\n        return 1\n    }\n}\nfn f(x) {\n    return x.go\n}\nf(A {})",
            7,
            "'go' is a method of A, call it like value.go(...)",
        ),
        (
            "enum E {\n    A(number),\n}\nfn f(x) {\n    return x.A\n}\nf(E)",
            5,
            "E.A holds 1 value, write E.A(...)",
        ),
        (
            "enum E {\n    A,\n}\nfn f(x) {\n    return x.B\n}\nf(E)",
            5,
            "E has no variant 'B'",
        ),
        (
            "fn f(x) {\n    return len(x)\n}\nf(5)",
            2,
            "len needs a list, a map, a set, a string, bytes or a record, got number",
        ),
        (
            "range(\"a\")",
            1,
            "range expects one or two numbers: range(end) or range(start, end)",
        ),
        (
            "fn f(x) {\n    return keys(x)\n}\nf(5)",
            2,
            "keys needs a record, got number",
        ),
        (
            "fn f(x) {\n    assert(x)\n}\nf(5)",
            2,
            "assert needs a bool, got number",
        ),
        (
            "assert()",
            1,
            "assert expects a condition and an optional message",
        ),
        (
            "[1, 2].slice(0.5, 1)",
            1,
            "slice needs a whole number, got 0.5",
        ),
        (
            "fn f(x) {\n    return x.sqrt()\n}\nf(\"a\")",
            2,
            "string has no method 'sqrt'",
        ),
        (
            "let a: list = []\nlet b: list = []\npush(a, a)\npush(b, b)\na == b",
            5,
            "cannot compare values nested more than 200 levels deep, does one contain itself?",
        ),
        (
            "let a: list = []\npush(a, a)\nJson.stringify(a)",
            3,
            "cannot write values nested more than 200 levels deep as JSON, does one contain itself?",
        ),
        (
            "Http.request(\"FLY\", \"http://localhost:1\", \"\", {})",
            1,
            "unknown HTTP method 'FLY'",
        ),
        (
            "Http.serve(70000, fn(r: Request) -> Response { return Response.text(\"\") })",
            1,
            "Http.serve needs a port from 1 to 65535, got 70000",
        ),
        ("channel(1)", 1, "channel expects 0 arguments, got 1"),
        ("send(channel())", 1, "send expects 2 arguments, got 1"),
        (
            "fn f(x) {\n    receive(x)\n}\nf(1)",
            2,
            "receive needs a channel, got number",
        ),
        ("receive()", 1, "receive expects 1 argument, got 0"),
        ("spawn()", 1, "spawn needs a function to run"),
        ("spawn(1)", 1, "spawn needs a function, got number"),
        (
            "let p = { a: 1 }\nfn f(x) {\n    x.b = 2\n}\nf(p)",
            3,
            "record has no field 'b', fields can only be added when the record is created",
        ),
    ];
    for (source, line, message) in cases {
        let error = error(source);
        assert_eq!(
            (error.line, error.message.as_str()),
            (*line, *message),
            "for the program:\n{source}"
        );
    }
    let deep = format!("let x = {}1{}", "(".repeat(201), ")".repeat(201));
    assert_eq!(
        error(&deep).message,
        "the code is nested more than 200 levels deep"
    );
    let shown = string("let a: list = []\npush(a, a)\n\"${a}\"");
    assert_eq!(shown, "[...]");
    let deep_scalar = string("let a: list = [1]\npush(a, a)\n\"${a} ${[2]}\"");
    assert!(deep_scalar.ends_with(" [2]"), "{deep_scalar}");
}

#[test]
fn every_parser_message_has_the_exact_wording_and_line() {
    let cases: &[(&str, usize, &str)] = &[
        (
            "import { a b } from \"x.kp\"",
            1,
            "expected ',' or '}', got 'b'",
        ),
        ("import { a", 1, "import list is never closed"),
        ("import a from", 1, "expected a file path like \"math.kp\""),
        (
            "import a from b",
            1,
            "expected a file path like \"math.kp\", got 'b'",
        ),
        (
            "1 + 2 = 3",
            1,
            "only a name, a list item or a field can be assigned to",
        ),
        ("select {", 1, "select is never closed"),
        ("fn f<T X>() {}", 1, "expected ',' or '>', got 'X'"),
        ("fn f<T", 1, "type parameters are never closed"),
        ("[1 2]", 1, "expected ',' or ']', got '2'"),
        (
            "struct A {\n    fn go() {}\n    fn go() {}\n}",
            3,
            "method 'go' is defined twice",
        ),
        (
            "struct A { let x: number }",
            1,
            "expected a field or a method, got 'let'",
        ),
        (
            "enum E { A(number number) }",
            1,
            "expected ',' or ')', got 'number'",
        ),
        ("match 1 {", 1, "match is never closed"),
        (
            "match 1 { - }",
            1,
            "expected a number after '-' in a pattern",
        ),
        ("match 1 { + }", 1, "expected a pattern, got '+'"),
        ("match 1 { A(x x) => 1 }", 1, "expected ',' or ')', got 'x'"),
        ("match 1 { A(x", 1, "pattern is never closed"),
        ("let x: = 1", 1, "expected a type, got '='"),
        ("let x:", 1, "expected a type, got end of input"),
        ("let x = )", 1, "unexpected ')'"),
        ("let x =", 1, "unexpected end of input"),
        ("\"${1 2}\"", 1, "unexpected '2' inside ${...}"),
        ("let = 1", 1, "expected a name, got '='"),
        ("let", 1, "expected a name, got end of input"),
        ("{ 1: 2 }", 1, "expected a field name, got '1'"),
        ("{ a: 1 b: 2 }", 1, "expected ',' or '}', got 'b'"),
        ("{ a: 1", 1, "record is never closed"),
    ];
    for (source, line, message) in cases {
        let found = error(source);
        assert_eq!(
            (found.line, found.message.as_str()),
            (*line, *message),
            "for the program:\n{source}"
        );
    }
}

#[test]
fn skips_tests_in_a_normal_run_and_asserts() {
    assert_eq!(
        number("test \"never runs\" {\n    assert(false)\n}\nlet a = 1\na"),
        1.0
    );
    assert_eq!(error("assert_eq(1 + 1, 3)").message, "expected 3, got 2");
    assert_eq!(
        error("assert_eq(\"a\", \"b\")").message,
        "expected \"b\", got \"a\""
    );
    assert_eq!(
        error("assert(1 > 2, \"maths\")").message,
        "assertion failed: maths"
    );
    assert_eq!(
        error("fn f() {\n    test \"x\" {}\n}").message,
        "tests can only be written at the top level"
    );
}

#[test]
fn reports_the_line_of_an_error() {
    let error = error("let a = 1\n\nprint(b)");
    assert_eq!(error.line, 3);
    assert_eq!(error.message, "'b' is not defined");
}

#[test]
fn rejects_two_statements_on_one_line() {
    assert_eq!(error("let x = 1\n2 3").line, 2);
}

#[test]
fn compares_and_combines() {
    assert!(boolean("1 + 2 * 3 == 7 && !false"));
    assert!(boolean("3 >= 3 || [true][5]"));
    assert!(!boolean("false && [true][5]"));
    assert!(boolean("2 != 3"));
}

#[test]
fn picks_the_right_branch() {
    let source = "let x = 5\nlet y = 0\nif x > 3 {\n  y = 1\n} else if x > 1 {\n  y = 2\n} else {\n  y = 3\n}\ny";
    assert_eq!(number(source), 1.0);
    assert_eq!(number(&source.replace("x = 5", "x = 2")), 2.0);
    assert_eq!(number(&source.replace("x = 5", "x = 0")), 3.0);
}

#[test]
fn loops_with_while() {
    let source =
        "let i = 1\nlet total = 0\nwhile i <= 5 {\n  total = total + i\n  i = i + 1\n}\ntotal";
    assert_eq!(number(source), 15.0);
}

#[test]
fn updates_every_target_an_assignment_has() {
    assert_eq!(
        string(
            "let n = 7\nn += 3\nn -= 1\nn *= 4\nn /= 6\nn %= 4\nlet word = \"a\"\nword += \"b\"\nword += \"${n}\" + word\n\"${n} ${word}\""
        ),
        "2 ab2ab"
    );
    assert_eq!(
        string(
            "struct P {\n    x: number,\n    fn grow(self, by: number) {\n        self.x *= by\n    }\n}\nlet p = P { x: 2 }\np.grow(5)\np.x -= 1\nlet r = { n: 1, at: [1, 2] }\nr.n += 1\nr[\"n\"] += 1\nr.at[1] += r.n\nlet rows = [[1], [2]]\nrows[1][0] *= 9\n(rows)[0][0] += 1\n\"${p.x} ${r} ${rows}\""
        ),
        "9 {n: 3, at: [1, 5]} [[2], [18]]"
    );
    assert_eq!(
        number(
            "fn counter() {\n    let n = 0\n    return fn() {\n        n += 2\n        return n\n    }\n}\nlet next = counter()\nnext()\nnext()"
        ),
        4.0
    );
    assert_eq!(number("let n = 10\nn -= 2 + 3\nn"), 5.0);
}

#[test]
fn an_update_works_its_target_out_once_and_first() {
    let calls = "let said = []\nlet xs = [10, 20]\nlet p = { n: 1, at: [5] }\nfn say(word: string, value: any) -> any {\n    push(said, word)\n    return value\n}\n";
    let after = |update: &str| string(&format!("{calls}{update}\n\"${{said}} ${{xs}} ${{p}}\""));
    assert_eq!(
        after("xs[say(\"at\", 1)] += say(\"value\", 1)"),
        "[\"at\", \"value\"] [10, 21] {n: 1, at: [5]}"
    );
    assert_eq!(
        after("say(\"made\", p).n -= say(\"value\", 3)"),
        "[\"made\", \"value\"] [10, 20] {n: -2, at: [5]}"
    );
    assert_eq!(
        after("say(\"made\", p).at[say(\"at\", 0)] *= say(\"value\", 2)"),
        "[\"made\", \"at\", \"value\"] [10, 20] {n: 1, at: [10]}"
    );
    assert_eq!(
        string(
            "let xs = [1]\nlet old = xs\nfn swap() -> number {\n    xs = [100]\n    return 0\n}\nxs[swap()] += 1\n\"${old} ${xs}\""
        ),
        "[2] [100]"
    );
}

#[test]
fn text_over_several_lines_runs_its_code_and_knows_its_lines() {
    run("let who = \"you\"\nlet s = \"\"\"\n    a ${who + \"!\"}\n      ${[1, 2].len()}\\u{21}\n    \"\"\"\nassert_eq(s, \"a you!\\n  2!\")\nassert_eq(r\"\\n${who}\", \"\\\\n\\${who}\")").unwrap();
    for source in [
        "let xs = [1]\nlet s = \"\"\"\n    a\n    ${xs[3]}\n    \"\"\"\n",
        "let xs = [1]\nlet s = \"\"\"\n    a\n    ${xs + \"\"}\n    \"\"\"\n",
        "let xs = [1]\nlet s = \"\"\"\n    a\n    ${xs 1}\n    \"\"\"\n",
    ] {
        assert_eq!(error(source).line, 4, "{source}");
    }
}

#[test]
fn an_error_does_not_show_what_an_update_holds() {
    let failed = error(
        "fn made() -> record {\n    return { n: 1 }\n}\nfn f(by: any) {\n    let k = 2\n    made().n += by\n}\nf(true)",
    );
    assert_eq!(
        failed.calls.unwrap().locals,
        [("k".to_string(), "2".to_string())]
    );
}

#[test]
fn an_update_fails_like_the_operator_in_it() {
    let failed = |source: &str| {
        let error = error(source);
        format!("{}: {}", error.line, error.message)
    };
    assert_eq!(
        failed("let n = 1\nn += \"a\""),
        "2: cannot use '+' on number and string, use \"${...}\" to put values inside a string"
    );
    assert_eq!(
        failed("let xs = [1]\nxs[1] += 1"),
        "2: index 1 is out of range, the length is 1"
    );
    assert_eq!(
        failed("n += 1"),
        "1: 'n' is not defined, use 'let n = ...' first"
    );
    assert_eq!(
        failed("let n = 1\nn + 1 += 2"),
        "2: only a name, a list item or a field can be assigned to"
    );
    assert_eq!(
        failed("let p = none\np?.n += 1"),
        "2: only a name, a list item or a field can be assigned to"
    );
    assert_eq!(failed("let n = 1\nn +="), "2: unexpected end of input");
    assert_eq!(failed("+= 1"), "1: unexpected '+='");
    assert_eq!(failed("let n += 1"), "1: expected '=', got '+='");
    assert_eq!(
        failed(
            "struct P {\n    x: number,\n}\nfn make() -> P {\n    return P { x: 1 }\n}\nmake().x += true"
        ),
        "7: cannot use '+' on number and bool"
    );
}

#[test]
fn keeps_block_variables_inside_the_block() {
    assert_eq!(number("let x = 1\nif true {\n  let x = 2\n}\nx"), 1.0);
    assert_eq!(error("if true { let y = 2 }\ny").line, 2);
}

#[test]
fn has_no_truthiness_or_coercion() {
    assert!(error("if 1 { print(1) }").message.contains("true or false"));
    assert!(error("1 + true").message.contains("cannot use '+'"));
    assert!(error("1 == true").message.contains("cannot use '=='"));
    assert!(error("x = 5").message.contains("not defined"));
}

#[test]
fn reports_errors_inside_blocks_on_their_own_line() {
    assert_eq!(error("let a = 1\nif true {\n  print(nope)\n}").line, 3);
}

#[test]
fn joins_and_compares_strings() {
    assert_eq!(string(r#""Hello, " + "world""#), "Hello, world");
    assert!(boolean(r#""a" + "b" == "ab""#));
    assert!(boolean(r#""a" != "b""#));
}

#[test]
fn interpolates_expressions_into_strings() {
    let source = "let price = 20\nlet tax = 4\n\"total: ${price + tax}, paid: ${price > 10}\"";
    assert_eq!(string(source), "total: 24, paid: true");
    assert_eq!(string(r#""${"nested ${1 + 1}"}!""#), "nested 2!");
}

#[test]
fn joins_a_template_and_the_strings_after_it_in_one_build() {
    let source = r#""item ${7}: " + "ok" + "${[1, "x"]} ${-0} ${0.5} ${none}""#;
    assert_eq!(string(source), r#"item 7: ok[1, "x"] -0 0.5 none"#);
    let program = Parser::new(lex(source).unwrap()).parse_program().unwrap();
    let mut globals = crate::compiler::Globals::default();
    let (proto, _) = crate::compiler::compile_script(&program, &mut globals, false).unwrap();
    let names: Vec<String> = proto.code.iter().map(|code| format!("{code:?}")).collect();
    assert_eq!(
        names
            .iter()
            .filter(|name| name.starts_with("TextStart"))
            .count(),
        1
    );
    assert!(!names.iter().any(|name| name == "Add"));
    let looped = "let total = 0\nfor i in range(3) {\n    let line = \"item ${i}: \" + \"ok\"\n    total = total + len(line)\n}\ntotal";
    assert_eq!(number(looped), 30.0);
    let program = Parser::new(lex(looped).unwrap()).parse_program().unwrap();
    let mut globals = crate::compiler::Globals::default();
    let (proto, _) = crate::compiler::compile_script(&program, &mut globals, false).unwrap();
    let text: Vec<String> = proto
        .code
        .iter()
        .map(|code| format!("{code:?}"))
        .filter(|name| name.starts_with("Text"))
        .collect();
    assert_eq!(text.len(), 3, "{text:?}");
    assert!(text[1].starts_with("TextLocal"), "{text:?}");
    let order = "let xs = [1]\nfn grow() {\n    push(xs, 2)\n    return \"!\"\n}\n\"${xs}\" + \"${grow()}\"";
    assert_eq!(string(order), "[1]!");
    assert!(
        error(r#""a" + "${1}" + 2"#)
            .message
            .contains("cannot use '+' on string and number")
    );
}

#[test]
fn a_dead_string_lends_its_buffer_only_to_the_next_string_built() {
    let source = r#"let kept = []
let last = ""
let box = {s: ""}
let calls = []
fn named(i) {
    let inside = "f${i}"
    return inside
}
let back = []
for i in range(5) {
    let line = "n${i}"
    push(kept, line)
    let dead = "dead ${i} " + "gone"
    let w = "w${i}"
    last = w
    let c = "c${i}"
    push(calls, fn() {
        return c
    })
    box.s = "r${i}"
    push(back, named(i))
}
let ch = channel()
let task = spawn(fn() {
    for i in range(3) {
        let message = "m${i}"
        send(ch, message)
    }
})
let got = []
for i in range(3) {
    let message = receive(ch)
    let dead = "x${i}"
    push(got, message)
}
"${kept} ${last} ${box.s} ${calls[0]()}${calls[4]()} ${back} ${got}""#;
    assert_eq!(
        string(source),
        r#"["n0", "n1", "n2", "n3", "n4"] w4 r4 c0c4 ["f0", "f1", "f2", "f3", "f4"] ["m0", "m1", "m2"]"#
    );
}

#[test]
fn a_global_called_with_one_local_reads_it_in_place() {
    let source = r#"fn twice(x) {
    return x * 2
}
let out = channel()
let inbox = channel()
let worker = spawn(fn() {
    let source = inbox
    let first = receive(source)
    let second = receive(source)
    send(out, first + second)
})
send(inbox, 20)
send(inbox, 22)
fn run() {
    let s = "héllo"
    let n = 4
    let got = receive(out)
    return "${len(s)} ${twice(n)} ${got}"
}
run()"#;
    assert_eq!(string(source), "5 8 42");
    let failed = error("fn bad() {\n    let n = 3\n    return len(n)\n}\nbad()");
    assert_eq!(failed.line, 3);
    assert_eq!(
        failed.message,
        "len needs a list, a map, a set, a string, bytes or a record, got number"
    );
    let rebound = "fn f() {\n    let xs = [1, 2]\n    return len(xs)\n}\nlet a = f()\nlen = fn(x) {\n    return 7\n}\na + f()";
    assert_eq!(number(rebound), 9.0);
}

#[test]
fn interpolates_every_kind_of_value() {
    let source = r#"struct Point {
    x: number
    y: number
}
enum Shape {
    Dot
    Circle(number)
}
fn f() {
    return 1
}
let p = Point { x: 1, y: 2 }
let b = "ab".to_bytes()
let text = "${1} ${-2.5} ${true} ${none} ${"s"} ${[1, "a", [true]]} ${{k: "v", n: 1}} ${p} ${Shape.Dot} ${Shape.Circle(2)} ${b} ${f} ${len}" + "!"
text"#;
    assert_eq!(
        string(source),
        r#"1 -2.5 true none s [1, "a", [true]] {k: "v", n: 1} Point { x: 1, y: 2 } Shape.Dot Shape.Circle(2) <2 bytes> <fn f> <fn len>!"#
    );
}

#[test]
fn refuses_to_mix_strings_and_numbers() {
    let message = error(r#""age: " + 36"#).message;
    assert!(message.contains("cannot use '+' on string and number"));
    assert!(message.contains("${...}"));
    assert!(error(r#""1" == 1"#).message.contains("cannot use '=='"));
}

#[test]
fn reports_errors_inside_interpolation_on_the_right_line() {
    let error = error("let a = 1\nprint(\"value: ${nope}\")");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "'nope' is not defined");
}

#[test]
fn code_that_is_too_deep_is_an_error_and_a_long_chain_is_not() {
    let sum = format!("{}1", "1 + ".repeat(5000));
    assert_eq!(number(&sum), 5001.0);
    let joined = format!("len({}\"b\")", "\"a\" + ".repeat(5000));
    assert_eq!(number(&joined), 5001.0);
    assert!(boolean(&format!("{}true", "!".repeat(5000))));
    let rows = format!("[\n{}]", "  1 + 2 * 3,\n".repeat(7000));
    assert_eq!(number(&format!("len({rows})")), 7000.0);

    let chain = "the code is nested more than 6000 levels deep";
    let nested = "the code is nested more than 200 levels deep";
    let many = 100_000;
    let cases = [
        (format!("{}true", "!".repeat(many)), chain),
        (format!("{}1", "-".repeat(many)), chain),
        (format!("{}1", "1 + ".repeat(many)), chain),
        (format!("{}true", "true && ".repeat(many)), chain),
        (format!("print{}", "()".repeat(many)), chain),
        (format!("{{}}{}", ".a".repeat(many)), chain),
        (
            format!("if true {{}}{}", " else if true {}".repeat(many)),
            chain,
        ),
        (
            format!(
                "{}1{}",
                "(".repeat(100),
                format!("{})", " + 1".repeat(100)).repeat(100)
            ),
            chain,
        ),
        (format!("let x: {}number", "list<".repeat(many)), nested),
    ];
    for (source, message) in cases {
        let found = error(&format!("let first = 1\n{source}"));
        assert_eq!((found.line, found.message.as_str()), (2, message));
        assert_eq!(found.code(), Some("K109"));
    }
}

#[test]
fn strings_inside_strings_count_as_levels() {
    let nested = |depth: usize| format!("{}1{}", "\"${".repeat(depth), "}\"".repeat(depth));
    assert_eq!(string(&nested(150)), "1");
    let brackets = format!("\"${{{}1{}}}\"", "(".repeat(150), ")".repeat(150));
    assert_eq!(string(&brackets), "1");
    let both = format!("{}{brackets}{}", "(".repeat(100), ")".repeat(100));
    for source in [nested(250), nested(4000), nested(100_000), both] {
        let found = error(&format!("let first = 1\n{source}"));
        assert_eq!(
            (found.line, found.message.as_str()),
            (2, "the code is nested more than 200 levels deep")
        );
    }
}

#[test]
fn an_example_inside_a_string_is_a_test() {
    let titles = |source: &str| -> Vec<String> {
        Parser::parse(source)
            .unwrap()
            .into_iter()
            .filter_map(|(_, stmt)| match stmt {
                crate::parser::Stmt::Test(test, ..) => Some(test.title().to_string()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        titles("let s = \"${fn(x) example 1 == 2 { return x }}\""),
        ["this function: 1 == 2"]
    );
    assert_eq!(
        error("fn f() {\n    return \"${fn(x) example 1 == 2 { return x }}\"\n}").message,
        "examples can only be written on top-level functions and methods"
    );
}

#[test]
fn calls_functions_and_returns_values() {
    assert_eq!(number("fn add(a, b) {\n  return a + b\n}\nadd(2, 3)"), 5.0);
    assert_eq!(
        number("let double = fn(n) { return n * 2 }\ndouble(21)"),
        42.0
    );
}

#[test]
fn supports_recursion() {
    let source = "fn fib(n) {\n  if n < 2 {\n    return n\n  }\n  return fib(n - 1) + fib(n - 2)\n}\nfib(15)";
    assert_eq!(number(source), 610.0);
}

#[test]
fn closures_remember_their_variables() {
    let source = "fn counter() {\n  let count = 0\n  return fn() {\n    count = count + 1\n    return count\n  }\n}\nlet next = counter()\nnext()\nnext()\nnext()";
    assert_eq!(number(source), 3.0);
}

#[test]
fn passes_functions_as_values() {
    let source = "fn twice(f, x) {\n  return f(f(x))\n}\ntwice(fn(n) { return n * 2 }, 3)";
    assert_eq!(number(source), 12.0);
}

#[test]
fn functions_without_return_give_none() {
    assert!(matches!(
        run("fn nothing() {\n  let x = 1\n}\nnothing()").unwrap(),
        Some(Value::None)
    ));
    assert_eq!(string("\"${print}\""), "<fn print>");
}

#[test]
fn reports_bad_calls() {
    assert_eq!(
        error("fn add(a, b) {\n  return a + b\n}\nadd(1)").message,
        "add expects 2 arguments, got 1"
    );
    assert_eq!(error("let x = 1\nx(2)").message, "number is not a function");
    assert_eq!(
        error("return 5").message,
        "'return' can only be used inside a function"
    );
    assert!(
        error("fn forever(n) {\n  return forever(n + 1)\n}\nforever(0)")
            .message
            .contains("too much recursion")
    );
}

#[test]
fn reports_errors_inside_functions_on_their_own_line() {
    let error = error("fn broken() {\n  return nope\n}\nbroken()");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "'nope' is not defined");
}

#[test]
fn builds_and_reads_lists() {
    assert_eq!(number("let xs = [10, 20, 30]\nxs[1]"), 20.0);
    assert_eq!(number("len([1, 2, 3]) + len(\"four\")"), 7.0);
    assert_eq!(
        string("\"${[1, \"two\", [true]]}\""),
        "[1, \"two\", [true]]"
    );
    assert_eq!(string("\"hello\"[1]"), "e");
    assert_eq!(
        number("let grid = [\n  [1, 2],\n  [3, 4],\n]\ngrid[1][0]"),
        3.0
    );
}

#[test]
fn changes_lists_in_place() {
    assert_eq!(
        number("let xs = [1, 2]\npush(xs, 3)\nxs[0] = 9\nxs[0] + xs[2]"),
        12.0
    );
    assert_eq!(number("let a = [1]\nlet b = a\npush(b, 2)\nlen(a)"), 2.0);
}

#[test]
fn compares_lists_by_contents() {
    assert!(boolean("[1, [2, \"x\"]] == [1, [2, \"x\"]]"));
    assert!(boolean("[1, 2] != [2, 1]"));
    assert!(boolean("range(3) == [0, 1, 2]"));
    assert!(boolean("range(2, 5) == [2, 3, 4]"));
}

#[test]
fn ranges_count_without_building_a_list() {
    assert_eq!(number("len(range(100000000000))"), 100_000_000_000.0);
    assert_eq!(number("range(5, 100000000000)[2]"), 7.0);
    assert_eq!(number("len(range(5, 2))"), 0.0);
    assert_eq!(
        number("let r = range(3)\npush(r, 9)\nr[0] = 7\nr[0] + r[3] + len(r)"),
        20.0
    );
    assert_eq!(string("\"${range(2, 5)}\""), "[2, 3, 4]");
    assert!(boolean("range(3).contains(2) && !range(3).contains(3)"));
    assert_eq!(number("range(1, 4).sum() + (range(3).last() ?? 0)"), 8.0);
    assert_eq!(error("range(1.5)").message, "range needs whole numbers");
}

#[test]
fn lists_of_one_kind_can_still_take_anything() {
    let source = "let xs: list = [true, false]\nxs[1] = 5\npush(xs, \"s\")\nxs.insert(0, none)\n\"${xs} ${xs.pop() ?? \"\"} ${xs.remove(0)}\"";
    assert_eq!(string(source), "[none, true, 5, \"s\"] s none");
    assert!(boolean(
        "let ns = [1, 2]\npush(ns, 3)\nns[0] = 0\nns == [0, 2, 3] && ns.reversed() == [3, 2, 0]"
    ));
    assert_eq!(
        number("let xs: list = []\npush(xs, true)\npush(xs, 2)\nlen(xs)"),
        2.0
    );
}

#[test]
fn loops_over_lists_and_strings() {
    assert_eq!(
        number("let total = 0\nfor n in [1, 2, 3, 4] {\n  total = total + n\n}\ntotal"),
        10.0
    );
    assert_eq!(
        string("let out = \"\"\nfor c in \"abc\" {\n  out = c + out\n}\nout"),
        "cba"
    );
}

#[test]
fn breaks_and_continues() {
    let source = "let total = 0\nfor n in range(10) {\n  if n == 7 {\n    break\n  }\n  if n % 2 == 0 {\n    continue\n  }\n  total = total + n\n}\ntotal";
    assert_eq!(number(source), 1.0 + 3.0 + 5.0);
    let source = "let i = 0\nwhile true {\n  i = i + 1\n  if i == 5 {\n    break\n  }\n}\ni";
    assert_eq!(number(source), 5.0);
}

#[test]
fn each_loop_round_gets_its_own_variable() {
    let source = "let getters = []\nfor i in range(3) {\n  push(getters, fn() { return i })\n}\ngetters[1]()";
    assert_eq!(number(source), 1.0);
}

#[test]
fn reports_list_mistakes() {
    assert_eq!(
        error("[1, 2][5]").message,
        "index 5 is out of range, the length is 2"
    );
    assert_eq!(
        error("[1, 2][0.5]").message,
        "index must be a whole number, got 0.5"
    );
    assert_eq!(
        error("[1][\"a\"]").message,
        "index must be a number, got string"
    );
    assert_eq!(
        error("let s = \"hi\"\ns[0] = \"y\"").message,
        "strings can't be changed in place"
    );
    assert_eq!(
        error("for x in 5 {\n}").message,
        "for needs a list or a string, got number"
    );
    assert_eq!(
        error("break").message,
        "'break' can only be used inside a loop"
    );
    assert_eq!(
        error("while true {\n  fn f() {\n    continue\n  }\n}").message,
        "'continue' can only be used inside a loop"
    );
    assert_eq!(error("push(1, 2)").message, "push needs a list, got number");
    assert_eq!(error("len()").message, "len expects 1 argument, got 0");
    assert_eq!(
        error("[1] == 1").message,
        "cannot use '==' on list<number> and number"
    );
}

#[test]
fn builds_and_reads_records() {
    let person = "let ada = { name: \"Ada\", born: 1815, langs: [\"math\"] }\n";
    assert_eq!(string(&format!("{person}ada.name")), "Ada");
    assert_eq!(
        number(&format!("{person}ada.born + len(ada.langs)")),
        1816.0
    );
    assert_eq!(number(&format!("{person}ada[\"born\"]")), 1815.0);
    assert_eq!(
        string(&format!("{person}\"${{ada}}\"")),
        "{name: \"Ada\", born: 1815, langs: [\"math\"]}"
    );
    assert_eq!(number("let p = {\n  x: 1,\n  y: { z: 2 },\n}\np.y.z"), 2.0);
    assert_eq!(number("len({ a: 1, b: 2 }) + len({})"), 2.0);
}

#[test]
fn one_field_access_serves_records_of_every_shape() {
    let program = "struct P {\n    y: number,\n    x: number,\n}\nfn read(v) {\n    return v.x\n}\nlet shapes: list = [{ x: 1, y: 2 }, { y: 3, x: 4 }, P { y: 5, x: 6 }, { z: 0, x: 7 }]\nlet total = 0\nfor round in range(50) {\n    for v in shapes {\n        total = total + read(v)\n    }\n}\nfn write(v, n: number) {\n    v.x = n\n}\nwrite(shapes[0], 100)\nwrite(shapes[2], 200)\nwrite(shapes[3], 300)\n\"${total} ${read(shapes[0])} ${read(shapes[2])} ${read(shapes[3])} ${shapes[1]}\"";
    assert_eq!(string(program), "900 100 200 300 {y: 3, x: 4}");
    assert_eq!(
        error("fn read(v) {\n    return v.x\n}\nlet a = read({ x: 1 })\nread({ y: 1 })").message,
        "record has no field 'x'"
    );
}

#[test]
fn a_field_site_keeps_each_shape_and_a_named_index_keeps_each_key() {
    let program = "struct A {\n    x: number,\n    y: number,\n}\nstruct B {\n    y: number,\n    x: number,\n}\nlet items: list = [A { x: 1, y: 2 }, B { y: 30, x: 40 }, A { x: 5, y: 6 }]\nlet total = 0\nfor round in range(3) {\n    for v in items {\n        let w = v\n        w.y = w.y + w.x\n        total = total + w.x * 1000 + w.y\n    }\n}\nlet r = { a: 1, b: 20, c: 300 }\nlet keyed = 0\nfor key in [\"a\", \"b\", \"c\", \"b\", \"a\"] {\n    keyed = keyed + r[key]\n}\n\"${total} ${items[1].y} ${keyed}\"";
    assert_eq!(string(program), "138390 150 342");
    assert_eq!(
        error("struct A {\n    x: number,\n}\nstruct B {\n    y: number,\n}\nlet items: list = [A { x: 1 }, B { y: 2 }]\nfor v in items {\n    let w = v\n    print(w.x)\n}").message,
        "B has no field 'x'"
    );
}

#[test]
fn changes_existing_fields() {
    assert_eq!(
        number("let p = { age: 36 }\np.age = p.age + 1\np.age"),
        37.0
    );
    assert_eq!(number("let p = { age: 36 }\np[\"age\"] = 40\np.age"), 40.0);
    assert_eq!(number("let a = { n: 1 }\nlet b = a\nb.n = 2\na.n"), 2.0);
}

#[test]
fn one_index_site_reads_and_writes_different_fields() {
    let read = "let p = { a: 1, b: 2 }\nlet t = 0\nfor k in keys(p) {\n    t = t * 10 + p[k]\n}\nt";
    assert_eq!(number(read), 12.0);
    let write = "let p = { a: 1, b: 2 }\nfor k in keys(p) {\n    p[k] = 7\n}\np.a * 10 + p.b";
    assert_eq!(number(write), 77.0);
}

#[test]
fn lists_keys_and_compares_records() {
    assert!(boolean("keys({ b: 1, a: 2 }) == [\"b\", \"a\"]"));
    assert!(boolean("{ a: 1, b: [2] } == { b: [2], a: 1 }"));
    assert!(boolean("{ a: 1 } != { a: 2 }"));
    assert!(boolean("{ a: 1 } != { a: 1, b: 2 }"));
}

#[test]
fn records_can_hold_functions() {
    let source = "let math = { square: fn(n) { return n * n } }\nmath.square(7)";
    assert_eq!(number(source), 49.0);
}

#[test]
fn reports_record_mistakes() {
    assert_eq!(
        error("let p = { age: 1 }\np.agee").message,
        "record has no field 'agee'"
    );
    assert!(
        error("let p = { age: 1 }\np.email = \"x\"")
            .message
            .starts_with("record has no field 'email', fields can only be added")
    );
    assert_eq!(error("{ a: 1, a: 2 }").message, "field 'a' is listed twice");
    assert_eq!(
        error("let n = 5\nn.size").message,
        "cannot read field 'size' of number"
    );
    assert!(
        error("for k in { a: 1 } {\n}")
            .message
            .contains("keys(record)")
    );
    assert_eq!(
        error("{ a: 1 }[0]").message,
        "record fields are named with strings, got number"
    );
}

#[test]
fn none_is_the_one_empty_value() {
    assert!(boolean("none == none"));
    assert!(!boolean("5 == none"));
    assert!(boolean("\"a\" != none"));
    assert!(boolean("fn nothing() {}\nnothing() == none"));
    assert_eq!(string("\"${none}\""), "none");
}

#[test]
fn falls_back_with_double_question_mark() {
    assert_eq!(number("none ?? 5"), 5.0);
    assert_eq!(number("3 ?? 5"), 3.0);
    assert_eq!(number("0 ?? 5"), 0.0);
    assert_eq!(number("1 ?? [1][5]"), 1.0);
    assert_eq!(number("none ?? none ?? 7"), 7.0);
}

#[test]
fn reads_fields_safely_with_question_dot() {
    let empty = "let user = { address: none }\n";
    let full = "let user = { address: { city: \"Paris\" } }\n";
    assert!(boolean(&format!("{empty}user.address?.city == none")));
    assert_eq!(string(&format!("{full}user.address?.city")), "Paris");
    assert_eq!(
        string(&format!("{empty}user.address?.city ?? \"unknown\"")),
        "unknown"
    );
}

#[test]
fn a_method_after_a_question_mark_is_called_only_on_a_value() {
    let source = "struct User {\n    name: string\n    fn greet(self, word: string) -> string { return word + self.name }\n}\nfn find(id: number) -> User? {\n    if id == 1 { return User { name: \"Ada\" } }\n    return none\n}\nlet asked = []\nfn word(w: string) -> string {\n    push(asked, w)\n    return w\n}\n";
    let shown = |rest: &str| {
        run(&format!("{source}{rest}"))
            .unwrap()
            .unwrap()
            .to_string()
    };
    assert_eq!(
        shown("[find(1)?.greet(word(\"hi \")), find(2)?.greet(word(\"yo \")), asked]"),
        "[\"hi Ada\", none, [\"hi \"]]"
    );
    assert_eq!(
        shown(
            "fn f() {\n    let a = 1\n    let b = [a, find(2)?.greet(\"x\") ?? \"nobody\", find(1)?.greet(\"x\")?.len()]\n    let c = 3\n    return [a, b, c]\n}\nf()"
        ),
        "[1, [1, \"nobody\", 4], 3]"
    );
    assert_eq!(
        shown(
            "let r: any = { f: fn(x: number) -> number { return x + 1 } }\nlet no: any = none\n[r?.f(1), no?.f(1), \"ab\"?.upper()]"
        ),
        "[2, none, \"AB\"]"
    );
}

#[test]
fn none_is_not_falsy_or_a_number() {
    assert_eq!(
        error("if none {\n}").message,
        "if needs true or false, got none"
    );
    assert_eq!(
        error("none + 1").message,
        "cannot use '+' on none and number"
    );
    assert_eq!(
        error("let user = { address: none }\nuser.address.city").message,
        "cannot read field 'city' of none, use '?.city' if it might be none"
    );
    assert_eq!(error("5?.x").message, "cannot read field 'x' of number");
}

#[test]
fn updates_variables_in_place_safely() {
    assert_eq!(
        number("let i = 0\ni = i + 1\ni = i - 3\ni = i + 10\ni"),
        8.0
    );
    assert_eq!(
        number("fn f() {\n  let n = 5\n  n = n + 2\n  n = n - 1\n  return n\n}\nf()"),
        6.0
    );
    assert_eq!(
        string("let s = \"a\"\nlet t = s\ns = s + \"b\"\nt + \"/\" + s"),
        "a/ab"
    );
    assert_eq!(
        string(
            "fn f() {\n  let s = \"x\"\n  let keep = s\n  s = s + \"y\"\n  return keep + s\n}\nf()"
        ),
        "xxy"
    );
    let source = "fn counter() {\n  let c = 0\n  return fn() {\n    c = c + 1\n    return c\n  }\n}\nlet next = counter()\nnext()\nnext()";
    assert_eq!(number(source), 2.0);
}

#[test]
fn failed_updates_keep_the_old_value() {
    let mut interpreter = Interpreter::new();
    let setup = Parser::new(lex("let x = 1").unwrap())
        .parse_program()
        .unwrap();
    interpreter.run(&setup).unwrap();
    let bad = Parser::new(lex("x = x + true").unwrap())
        .parse_program()
        .unwrap();
    assert!(interpreter.run(&bad).is_err());
    let read = Parser::new(lex("x").unwrap()).parse_program().unwrap();
    assert!(matches!(interpreter.run(&read).unwrap(), Some(Value::Number(n)) if n == 1.0));
}

#[test]
fn prints_numbers_like_before() {
    assert_eq!(
        string("\"${12} ${-7} ${0} ${2.5} ${1 / 3} ${-0.5}\""),
        "12 -7 0 2.5 0.3333333333333333 -0.5"
    );
    assert_eq!(
        string("\"${1000000000000000} ${0 - 0}\""),
        "1000000000000000 0"
    );
}

#[test]
fn the_prompt_remembers_types_and_recovers_from_mistakes() {
    let mut interpreter = Interpreter::new();
    let mut run = |source: &str| {
        let program = Parser::new(lex(source).unwrap()).parse_program().unwrap();
        interpreter.run(&program)
    };
    run("let x: number = 1").unwrap();
    assert_eq!(
        run("x = \"s\"").unwrap_err().message,
        "'x' should be number, got string"
    );
    assert!(matches!(run("x").unwrap(), Some(Value::Number(n)) if n == 1.0));
}

#[test]
fn an_enum_value_equals_itself_without_looking_inside() {
    assert!(boolean(
        "enum Box {\n    Of(any)\n}\nlet n = Box.Of(0 / 0)\nn == n && n != Box.Of(0 / 0)"
    ));
}

const CHAIN: &str = "let log: list<any> = []
fn say(x: any) -> any {
    log.push(x)
    return x
}
";

#[test]
fn a_chain_of_text_gives_what_each_plus_gives_alone() {
    let given = |chain: &str| {
        string(&format!(
            "{CHAIN}let x: any = \"é\"\nlet n: any = 2\n{chain}"
        ))
    };
    for (chain, expected) in [
        ("\"<\" + x + \">\"", "<é>"),
        ("x + \", \" + x", "é, é"),
        ("x + \"${n}\" + x", "é2é"),
        ("x + x + \"a\" + x + \"\" + x", "ééaéé"),
        (
            "\"a\" + (x + \"b\") + (\"c\" + \"d\") + \"${x}${n}\"",
            "aébcdé2",
        ),
        ("x + (\"a\" + x) + (x + x)", "éaééé"),
        ("\"\" + x", "é"),
        (
            "let y = x + \"a\" + x\nlet z = y + \"b\"\nx + y + z",
            "ééaééaéb",
        ),
        (
            "\"a\" + match n { 1 => \"b\", other => \"c${other}\" } + x",
            "ac2é",
        ),
        (
            "x + \"a\" + match n { held => match x { inner => inner + \"b\" + held.to_string() } } + \"c\"",
            "éaéb2c",
        ),
        (
            "\"${match x { held => held + \"-\" + match n { inner => \"${inner}\" + held } }}\" + x",
            "é-2éé",
        ),
    ] {
        assert_eq!(given(chain), expected, "{chain}");
    }
}

#[test]
fn a_chain_fails_at_the_operand_that_is_not_text_and_runs_none_after_it() {
    let cannot = |left: &str, right: &str| {
        format!(
            "cannot use '+' on {left} and {right}, use \"${{...}}\" to put values inside a string"
        )
    };
    for (chain, left, right, line, ran) in [
        (
            "say(\"a\") + \"b\" + say(1) + say(\"c\")",
            "string",
            "number",
            7,
            2,
        ),
        ("say(1) + \"b\" + say(\"c\")", "number", "string", 7, 1),
        (
            "say(none) + \"${say(2)}\" + say(\"c\")",
            "none",
            "string",
            7,
            2,
        ),
        ("say(1) + say(2) + \"b\" + say(3)", "number", "string", 7, 2),
        (
            "\"a\" + [\n    say([1])\n][0] + say(\"c\")",
            "string",
            "list",
            7,
            1,
        ),
        (
            "say(\"a\") + say(\"b\") + say(true) + \"c\" + say(1)",
            "string",
            "bool",
            7,
            3,
        ),
        (
            "\"a\" + (say(1) + \"b\") + say(\"c\")",
            "number",
            "string",
            7,
            1,
        ),
    ] {
        for start in [
            "print(",
            "out = (",
            "out = out + (",
            "out = \"\" + (",
            "out = out + \"\" + say(",
        ] {
            let mut interpreter = Interpreter::new();
            let source = format!("{CHAIN}let out: any = \"\"\n{start}{chain})");
            let failed = crate::testing::run_in(&mut interpreter, &source).unwrap_err();
            assert_eq!(
                (failed.message, failed.line),
                (cannot(left, right), line),
                "{start}{chain}"
            );
            let logged = crate::testing::run_in(&mut interpreter, "log.len()").unwrap();
            assert!(
                matches!(logged, Some(Value::Number(n)) if n == ran as f64),
                "{start}{chain} {logged:?}"
            );
            let out = crate::testing::run_in(&mut interpreter, "out").unwrap();
            assert!(matches!(out, Some(Value::Str(text)) if text.is_empty()));
        }
    }
}

#[test]
fn a_variable_added_to_itself_and_more_is_read_first() {
    for (kind, before, after) in [
        ("top", "", "x"),
        ("global", "", "fn read() -> any {\nreturn x\n}\nread()"),
        ("local", "fn run() -> any {\n", "return x\n}\nrun()"),
    ] {
        let given = |body: &str| {
            run(&format!("{before}{body}\n{after}"))
                .unwrap()
                .unwrap()
                .to_string()
        };
        for (body, expected) in [
            (
                "let x: any = \"s\"\nlet a: any = \"b\"\nx = x + a + a",
                "sbb",
            ),
            ("let x: any = 1\nlet a: any = 2\nx = x + a + a", "5"),
            (
                "let x: any = 1\nlet a: any = 2\nx = x + a + (a + a) + a",
                "9",
            ),
            ("let x: any = \"s\"\nx = x + x + x", "sss"),
            (
                "let x: any = \"s\"\nlet y = x\nx = x + \"a\" + y\ny = y + x + \"!\"\nx = x + y + \"\"",
                "sasssas!",
            ),
            (
                "let x: any = \"s\"\nx = x + \"a\" + match 1 { held => x + \"b\" + held.to_string() } + \"c\"",
                "sasb1c",
            ),
            (
                "let x: any = \"s\"\nlet a: any = \"b\"\nx = x + a + match 7 { 7 => \"7\" + a, held => held } + a",
                "sb7bb",
            ),
            (
                "let x: any = 1\nlet a: any = 2\nx = x + match 7 { 7 => 9, held => held } + match 8 { 8 => 10, held => held }",
                "20",
            ),
            (
                "let x: any = \"s\"\nlet f = fn(n: any) -> any { return n }\nx = x + f(\"a\") + f(\"b\") + f(\"c\")",
                "sabc",
            ),
            (
                "let x: any = 1\nlet f = fn() -> any {\nx = 10\nreturn 5\n}\nx = x + f()",
                "6",
            ),
            (
                "let x: any = 1\nlet f = fn() -> any {\nx = 10\nreturn 5\n}\nx = x - f()",
                "-4",
            ),
            (
                "let x: any = \"s\"\nlet f = fn() -> any {\nx = \"z\"\nreturn \"b\"\n}\nx = x + f()",
                "sb",
            ),
            (
                "let x: any = 1\nlet f = fn() -> any {\nx = 10\nreturn 5\n}\nx = x + match f() {\n5 => 100\n_ => 200\n}",
                "101",
            ),
            (
                "let x: any = 1\nlet f = fn() -> any {\nx = 10\nreturn 5\n}\nx = x + match f() {\nn => n * 2\n}",
                "11",
            ),
            (
                "enum E {\nA(number)\nB\n}\nlet x: any = 1\nlet f = fn() -> any {\nx = 10\nreturn E.A(7)\n}\nx = x + match f() {\nE.A(n) => n\nE.B => 50\n}",
                "8",
            ),
            (
                "let x: any = 1\nx = x + [match 1 { _ => { x = 10 } }].len()",
                "2",
            ),
        ] {
            assert_eq!(given(body), expected, "{kind}: {body}");
        }
    }
    for (start, add, expected) in [("\"s\"", "\"a\"", "sabz"), ("1", "1", "9")] {
        let (to, part) = if start == "1" {
            ("5", "2")
        } else {
            ("\"z\"", "\"b\"")
        };
        let source = format!(
            "fn same(a: any, b: any) -> any {{ return b }}\nfn run(n: any) -> any {{\n    let x: any = {start}\n    x = x + {add} + same(match n {{ _ => {{ x = {to} }} }}, {part}) + x\n    return x\n}}\nrun(1)"
        );
        assert_eq!(run(&source).unwrap().unwrap().to_string(), expected);
    }
    let changes = "let x: any = \"s\"\nfn f(to: any) -> any {\n    x = to\n    return \"b\"\n}\n";
    for (line, expected) in [
        ("x = x + f(\"z\") + f(1)", "sbb"),
        ("x = x + \"a\" + f(none)", "sab"),
        ("x = x + f(f) + \"a\"", "sba"),
        ("x = \"a\" + x + f(\"z\") + x", "asbz"),
    ] {
        assert_eq!(string(&format!("{changes}{line}\nx")), expected, "{line}");
    }
    assert_eq!(
        string(
            "fn run() -> any {\n    let x: any = \"s\"\n    let f = fn() -> any {\n        x = \"z\"\n        return \"b\"\n    }\n    x = x + f() + \"a\" + x\n    return x\n}\nrun()"
        ),
        "sbaz"
    );
}

#[test]
fn appending_several_parts_stays_in_place() {
    let work = |body: &str, turns: usize| {
        let source = format!(
            "fn same(x: any) -> any {{\n    return x\n}}\nfn build(n: number) -> any {{\n    let out: any = \"\"\n    let a: any = \"ab\"\n    for i in range(n) {{\n        {body}\n    }}\n    return out\n}}\nbuild({turns}).len()"
        );
        let before = crate::value::charged();
        assert!(number(&source) >= turns as f64);
        crate::value::charged() - before
    };
    for body in [
        "out = out + a + a",
        "out = out + a + \",\"",
        "out = out + \"<\" + same(a) + \">\"",
        "out = out + same(a) + same(a) + same(a)",
        "out = out + \"${i}\" + a",
    ] {
        let (once, twice) = (work(body, 2000), work(body, 4000));
        assert!(twice < once * 5 / 2, "{body}: {once} and {twice}");
    }
}

#[test]
fn text_appended_with_a_call_on_the_right_grows_in_place() {
    let program = "fn id(x: string) -> string {\n    return x\n}\nlet global = \"\"\nfn run() -> number {\n    let local = \"\"\n    for i in range(2000) {\n        local = local + id(\"ab\")\n        global = global + id(\"ab\")\n    }\n    return local.len()\n}\nrun() + global.len()";
    let before = crate::value::charged();
    assert_eq!(number(program), 8000.0);
    let work = crate::value::charged() - before;
    assert!(work < 100_000, "{work}");
}

#[test]
fn the_forms_that_share_a_sign_work_next_to_each_other() {
    run(include_str!("tests/signs.kp")).unwrap();
    for (source, message) in [
        ("type A = list<number>>\nlet x: A = [1]", "unexpected '>>'"),
        (
            "type A = number\nlet x: A<number> = 1",
            "'A' expects 0 types, got 1",
        ),
        (
            "struct Box<T> { one: T = 1 }",
            "'Box.one' should be T, got number",
        ),
        (
            "struct Box { by: map<string, number> = [\"a\": 1 | 2] }",
            "the default of field 'by' has to be written out, like 1, \"a\", [] or {}",
        ),
        (
            "let m: map<string, number?> = [\"a\": 1]\nmatch m[\"a\"] { n if n != none => n + 1, n => n + 1 }",
            "cannot use '+' on number? and number",
        ),
    ] {
        assert_eq!(error(source).message, message, "{source}");
    }
}
