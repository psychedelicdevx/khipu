use super::{Checker, Hole};
use crate::testing::{boolean, error, number, run_files, string};

#[test]
fn logical_operators_name_what_they_need() {
    assert_eq!(
        error("fn f(n: number) requires n { return n }").message,
        "requires needs true or false, got number"
    );
    assert_eq!(
        error("fn f() -> string ensures result { return \"a\" }").message,
        "ensures needs true or false, got string"
    );
    let and = error("1 && 2");
    assert_eq!(
        (and.line, and.message.as_str()),
        (1, "'&&' needs true or false, got number")
    );
    let or = error("1 || 2");
    assert_eq!(
        (or.line, or.message.as_str()),
        (1, "'||' needs true or false, got number")
    );
}

#[test]
fn an_item_on_a_later_line_has_its_own_line() {
    let wrong = error("fn f(a: number, b: number) {\n  return a + b\n}\nf(\n  1,\n  \"x\",\n)");
    assert_eq!(wrong.line, 6);
    assert_eq!(
        wrong.message,
        "argument 2 of 'f' should be number, got string"
    );
    let inner = error("let xs = [\n  1,\n  [\n    \"a\" - 1,\n  ],\n]");
    assert_eq!(inner.line, 4);
    assert_eq!(
        error("struct P { x: number }\nlet p = P {\n  x: \"s\",\n}").line,
        3
    );
    let pushed = error("let xs = [1]\npush(\n  xs,\n  \"a\",\n)");
    assert_eq!(
        (pushed.line, pushed.message.as_str()),
        (4, "argument 2 of 'push' should be number, got string")
    );
}

#[test]
fn accepts_type_annotations() {
    assert_eq!(number("let age: number = 36\nage + 1"), 37.0);
    assert_eq!(string("let name: string = \"Ada\"\nname"), "Ada");
    let source = "fn add(a: number, b: number) -> number {\n  return a + b\n}\nadd(2, 3)";
    assert_eq!(number(source), 5.0);
}

#[test]
fn rejects_mismatched_annotations() {
    assert_eq!(
        error("let age: number = \"old\"").message,
        "'age' should be number, got string"
    );
    assert_eq!(
        error("let ok: bool = 1").message,
        "'ok' should be bool, got number"
    );
}

#[test]
fn infers_types_from_the_first_value() {
    let error = error("let count = 0\ncount = \"zero\"");
    assert_eq!(
        (error.line, error.message.as_str()),
        (2, "'count' should be number, got string")
    );
    assert_eq!(number("let n = 1\nn = n + 1\nn"), 2.0);
}

#[test]
fn checks_types_before_anything_runs() {
    let error = error("let first = [1][5]\nlet second: number = \"x\"");
    assert_eq!(error.line, 2);
    assert_eq!(error.message, "'second' should be number, got string");
}

#[test]
fn checks_function_signatures() {
    let add = "fn add(a: number, b: number) -> number {\n  return a + b\n}\n";
    assert_eq!(
        error(&format!("{add}add(1, \"2\")")).message,
        "argument 2 of 'add' should be number, got string"
    );
    assert_eq!(
        error("fn name() -> string {\n  return 5\n}").message,
        "'name' should return string, got number"
    );
    assert_eq!(
        error("fn sign(x: number) -> number {\n  if x > 0 {\n    return 1\n  }\n}").message,
        "'sign' should return number, but can reach the end without returning"
    );
    let both = "fn sign(x: number) -> number {\n  if x > 0 {\n    return 1\n  } else {\n    return -1\n  }\n}\nsign(-5)";
    assert_eq!(number(both), -1.0);
}

#[test]
fn nullable_types_need_a_fallback() {
    let message = error("let nick: string? = none\nlet shown: string = nick").message;
    assert_eq!(
        message,
        "'shown' should be string, got string? (it might be none, use ?? to give a fallback)"
    );
    assert_eq!(
        string("let nick: string? = none\nlet shown: string = nick ?? \"anon\"\nshown"),
        "anon"
    );
    assert!(
        error("let n: number = none")
            .message
            .contains("'n' should be number, got none")
    );
    assert_eq!(
        error("fn find() -> record? {\n  return none\n}\nfind().name").message,
        "cannot read field 'name' of a value that might be none, use '?.name'"
    );
}

#[test]
fn checks_function_types() {
    let twice = "fn twice(f: fn(number) -> number, x: number) -> number {\n  return f(f(x))\n}\n";
    assert_eq!(
        number(&format!(
            "{twice}twice(fn(n: number) -> number {{ return n * 2 }}, 3)"
        )),
        12.0
    );
    assert_eq!(
        error(&format!(
            "{twice}twice(fn(s: string) -> string {{ return s }}, 3)"
        ))
        .message,
        "argument 1 of 'twice' should be fn(number) -> number, got fn(string) -> string"
    );
}

#[test]
fn untyped_code_stays_flexible() {
    assert_eq!(number("fn id(x) {\n  return x\n}\nid(1) + id(2)"), 3.0);
    assert_eq!(
        string("fn id(x) {\n  return x\n}\nid(\"a\") + id(\"b\")"),
        "ab"
    );
}

#[test]
fn knows_functions_declared_later() {
    let source = "fn main() {\n  return helper(1)\n}\nfn helper(n: number) -> number {\n  return n\n}\nmain()";
    assert_eq!(number(source), 1.0);
    let bad =
        "fn main() {\n  return helper(\"x\")\n}\nfn helper(n: number) -> number {\n  return n\n}";
    assert_eq!(
        error(bad).message,
        "argument 1 of 'helper' should be number, got string"
    );
}

const POINT: &str = "struct Point {\n  x: number,\n  y: number,\n\n  fn length_squared(self) -> number {\n    return self.x * self.x + self.y * self.y\n  }\n\n  fn moved(self, dx: number) -> Point {\n    return Point { x: self.x + dx, y: self.y }\n  }\n\n  fn origin() -> Point {\n    return Point { x: 0, y: 0 }\n  }\n}\n";

#[test]
fn builds_structs_and_calls_methods() {
    assert_eq!(
        number(&format!(
            "{POINT}let p = Point {{ x: 3, y: 4 }}\np.length_squared()"
        )),
        25.0
    );
    assert_eq!(
        number(&format!("{POINT}Point {{ y: 2, x: 1 }}.moved(10).x")),
        11.0
    );
    assert_eq!(
        number(&format!("{POINT}Point.origin().length_squared()")),
        0.0
    );
    assert_eq!(
        string(&format!("{POINT}\"${{Point {{ x: 1, y: 2 }}}}\"")),
        "Point { x: 1, y: 2 }"
    );
    assert!(boolean(&format!(
        "{POINT}Point {{ x: 1, y: 2 }} == Point {{ x: 1, y: 2 }}"
    )));
    assert_eq!(
        number(&format!(
            "{POINT}let p = Point {{ x: 1, y: 2 }}\np.x = 9\np.x"
        )),
        9.0
    );
}

#[test]
fn checks_struct_usage() {
    assert_eq!(
        error(&format!("{POINT}Point {{ x: 1 }}")).message,
        "Point is missing field 'y'"
    );
    assert_eq!(
        error(&format!("{POINT}Point {{ x: 1, y: 2, z: 3 }}")).message,
        "Point has no field 'z'"
    );
    assert_eq!(
        error(&format!("{POINT}Point {{ x: \"1\", y: 2 }}")).message,
        "'Point.x' should be number, got string"
    );
    assert_eq!(
        error(&format!("{POINT}Point.origin().z")).message,
        "Point has no field 'z'"
    );
    assert_eq!(
        error(&format!("{POINT}Point.origin().moved(\"far\")")).message,
        "argument 1 of 'moved' should be number, got string"
    );
    assert_eq!(
        error(&format!("{POINT}let p: Point = Point.origin()\np = 5")).message,
        "'p' should be Point, got number"
    );
    assert_eq!(
            error("struct Box {\n  size: number,\n  fn get(self) -> string {\n    return self.size\n  }\n}").message,
            "'Box.get' should return string, got number"
        );
}

const SHAPE: &str = "enum Shape {\n  Circle(number),\n  Rect(number, number),\n  Empty,\n}\n";

#[test]
fn matches_enums() {
    let area = "fn area(s: Shape) -> number {\n  return match s {\n    Shape.Circle(r) => 3 * r * r,\n    Shape.Rect(w, h) => w * h,\n    Shape.Empty => 0,\n  }\n}\n";
    assert_eq!(
        number(&format!(
            "{SHAPE}{area}area(Shape.Rect(2, 5)) + area(Shape.Circle(1)) + area(Shape.Empty)"
        )),
        13.0
    );
    assert_eq!(
        string(&format!(
            "{SHAPE}\"${{Shape.Rect(2, 5)}} ${{Shape.Empty}}\""
        )),
        "Shape.Rect(2, 5) Shape.Empty"
    );
    assert!(boolean(&format!(
        "{SHAPE}Shape.Circle(2) == Shape.Circle(2)"
    )));
    assert!(!boolean(&format!("{SHAPE}Shape.Circle(2) == Shape.Empty")));
}

#[test]
fn match_needs_every_case() {
    let partial = "let s = Shape.Empty\nmatch s {\n  Shape.Circle(r) => print(r),\n  Shape.Empty => print(0),\n}";
    assert_eq!(
        error(&format!("{SHAPE}{partial}")).message,
        "match on Shape is missing Shape.Rect"
    );
    let wildcard = "let s = Shape.Rect(1, 2)\nlet label = match s {\n  Shape.Circle(r) => \"round\",\n  _ => \"other\",\n}\nlabel";
    assert_eq!(string(&format!("{SHAPE}{wildcard}")), "other");
    assert_eq!(
        error("let n = 5\nmatch n {\n  1 => print(1),\n}").message,
        "match on number needs a '_' arm for the other values"
    );
    assert_eq!(
            error(&format!("{SHAPE}let s = Shape.Empty\nmatch s {{\n  Shape.Rect(w) => print(w),\n  _ => print(0),\n}}")).message,
            "Shape.Rect holds 2 values, but the pattern names 1"
        );
}

#[test]
fn matches_plain_values() {
    let source = "fn describe(n: number) -> string {\n  return match n {\n    0 => \"zero\",\n    1 => \"one\",\n    other => \"many: ${other}\",\n  }\n}\ndescribe(0) + \" \" + describe(1) + \" \" + describe(7)";
    assert_eq!(string(source), "zero one many: 7");
    let blocks = "let total = 0\nfor n in [1, 2, 3] {\n  match n % 2 == 0 {\n    true => {\n      total = total + 10\n    }\n    false => {\n      total = total + 1\n    }\n  }\n}\ntotal";
    assert_eq!(number(blocks), 12.0);
}
#[test]
fn checks_generic_lists_and_functions() {
    let first = "fn first<T>(items: list<T>) -> T {\n  return items[0]\n}\n";
    assert_eq!(number(&format!("{first}first([4, 5]) + 1")), 5.0);
    assert_eq!(
        error(&format!("{first}first([\"a\"]) + 1")).message,
        "cannot use '+' on string and number, use \"${...}\" to put values inside a string"
    );
    assert_eq!(
        error("let names: list<string> = [\"a\"]\npush(names, 5)").message,
        "argument 2 of 'push' should be string, got number"
    );
    assert_eq!(
        error("let xs = [1]\npush(xs, xs)").message,
        "argument 2 of 'push' should be number, got list<number>"
    );
    assert_eq!(
        error("let xs: list<number> = [\"a\", \"b\"]").message,
        "'xs' should be list<number>, got list<string>"
    );
    let typed = "let total = 0\nlet xs: list<number> = [1, 2, 3]\nfor x in xs {\n  total = total + x\n}\ntotal";
    assert_eq!(number(typed), 6.0);
    assert_eq!(
        error("for x in [\"a\"] {\n  let n: number = x\n}").message,
        "'n' should be number, got string"
    );
}

#[test]
fn struct_literals_do_not_confuse_conditions() {
    let source = "let Ready = true\nlet count = 0\nif Ready {\n  count = 1\n}\nwhile Ready {\n  Ready = false\n}\ncount";
    assert_eq!(number(source), 1.0);
    let index = "struct P { x: number }\nlet xs = [1, 2]\nlet found = 0\nif xs[P { x: 1 }.x] == 2 {\n  found = xs[P { x: 0 }.x]\n}\nfound";
    assert_eq!(number(index), 1.0);
}

#[test]
fn finds_undefined_names_before_running() {
    let never = error("if false {\n  print(nope)\n}");
    assert_eq!(
        (never.line, never.message.as_str()),
        (2, "'nope' is not defined")
    );
    let assign = error("if false {\n  nope = 1\n}");
    assert_eq!(
        assign.message,
        "'nope' is not defined, use 'let nope = ...' first"
    );
    let early = error("print(f())\nfn f() {\n  return 1\n}");
    assert_eq!(
        (early.line, early.message.as_str()),
        (1, "'f' is not defined until line 2")
    );
    assert_eq!(number("fn g() {\n  return x\n}\nlet x = 5\ng()"), 5.0);
    let local = "fn outer() {\n  fn fact(n) {\n    if n < 2 {\n      return 1\n    }\n    return n * fact(n - 1)\n  }\n  return fact(4)\n}\nouter()";
    assert_eq!(number(local), 24.0);
}

#[test]
fn rejects_comparing_two_functions() {
    let error =
        error("fn a() {\n  return 1\n}\nfn b() {\n  return 2\n}\nif false {\n  print(a == b)\n}");
    assert_eq!(
        (error.line, error.message.as_str()),
        (8, "cannot use '==' on function and function")
    );
}

#[test]
fn rejects_a_parameter_listed_twice() {
    let error = error("fn f(a, a) {\n  return a\n}");
    assert_eq!(
        (error.line, error.message.as_str()),
        (1, "parameter 'a' is listed twice")
    );
}

#[test]
fn a_loop_without_break_never_reaches_the_end() {
    assert_eq!(
        number("fn f() -> number {\n  while true {\n    return 1\n  }\n}\nf()"),
        1.0
    );
    let error =
        error("fn f() -> number {\n  while true {\n    if 1 > 0 {\n      break\n    }\n  }\n}");
    assert_eq!(
        error.message,
        "'f' should return number, but can reach the end without returning"
    );
}

#[test]
fn a_type_parameter_fits_only_itself_inside_its_function() {
    let body = error("fn first<T>(xs: list<T>) -> T {\n  let s: string = xs[0]\n  return s\n}");
    assert_eq!(
        (body.line, body.message.as_str()),
        (2, "'s' should be string, got T")
    );
    let wrong = error("fn give<T>(x: T) -> T {\n  return 1\n}");
    assert_eq!(wrong.message, "'give' should return T, got number");
    let identity = "fn identity<T>(x: T) -> T {\n  return x\n}\n";
    assert_eq!(number(&format!("{identity}[1, 2].map(identity)[1]")), 2.0);
    assert_eq!(
        number(&format!(
            "{identity}let g: fn(number) -> number = identity\ng(3)"
        )),
        3.0
    );
}

#[test]
fn a_generic_method_used_as_a_value_has_any_for_its_type_parameters() {
    let boxed = "struct Box {\n  fn same<T>(x: T) -> T {\n    return x\n  }\n}\n";
    assert_eq!(
        number(&format!(
            "{boxed}let g: fn(number) -> number = Box.same\ng(3)"
        )),
        3.0
    );
    assert_eq!(
        number(&format!(
            "{boxed}let xs: list<number> = [1, 2].map(Box.same)\nxs[1]"
        )),
        2.0
    );
    assert_eq!(number(&format!("{boxed}Box.same(4) + 1")), 5.0);
}

#[test]
fn an_operator_with_any_blames_the_known_side() {
    let error = error("fn f(a: any) {\n  return \"x\" * a\n}");
    assert_eq!(error.message, "cannot use '*' on string");
    assert_eq!(number("fn f(a: any) {\n  return 2 * a\n}\nf(3)"), 6.0);
}

#[test]
fn infers_a_function_result_from_its_returns() {
    let error = error("let f: fn() -> number = fn() {\n  let a = 1\n  return \"s\"\n}");
    assert_eq!(
        (error.line, error.message.as_str()),
        (3, "'f' should be fn() -> number, got fn() -> string")
    );
    assert_eq!(
        number("let f: fn() -> number = fn() {\n  return 2\n}\nf()"),
        2.0
    );
    let shout = "let f: fn(number) = fn(n) {\n  if n > 0 {\n    return 1\n  }\n}\nf(1)";
    assert_eq!(number(&format!("{shout}\n3")), 3.0);
}

#[test]
fn infers_a_method_result_from_its_returns() {
    let point = "struct P {\n  x: number\n  fn get(self) {\n    return 1\n  }\n  fn make() {\n    return P { x: 2 }\n  }\n}\nlet p = P { x: 0 }\n";
    let wrong = error(&format!("{point}let s: string = p.get()"));
    assert_eq!(wrong.message, "'s' should be string, got number");
    let made = error(&format!("{point}let s: string = P.make()"));
    assert_eq!(made.message, "'s' should be string, got P");
    assert_eq!(number(&format!("{point}p.get() + P.make().x")), 3.0);
}

#[test]
fn checks_the_arguments_of_spawn() {
    let arity = error(
        "fn two(a: number, b: number) {\n  print(a + b)\n}\nprint(\"before\")\nlet t = spawn(two, 1)",
    );
    assert_eq!(
        (arity.line, arity.message.as_str()),
        (5, "two expects 2 arguments, got 1")
    );
    let wrong = error("fn one(a: number) {\n}\nspawn(one, \"x\")");
    assert_eq!(
        (wrong.line, wrong.message.as_str()),
        (3, "argument 1 of 'one' should be number, got string")
    );
}

#[test]
fn names_a_spawned_method_like_a_call() {
    let method =
        error("struct Point {\n  fn make(a: number, b: number) {\n  }\n}\nspawn(Point.make, 1)");
    assert_eq!(method.message, "Point.make expects 2 arguments, got 1");
}

#[test]
fn checks_test_bodies_on_a_plain_run() {
    let error = error("print(1)\ntest \"broken\" {\n  let x: number = \"a\"\n}");
    assert_eq!(
        (error.line, error.message.as_str()),
        (3, "'x' should be number, got string")
    );
}

#[test]
fn keeps_what_only_run_time_can_decide() {
    let closure = "let c = channel()\nlet n = 2\nspawn(fn() {\n  send(c, n + 1)\n})\nreceive(c)";
    assert_eq!(number(closure), 3.0);
    let any = "let c = channel()\nfn work(c) {\n  send(c, 4)\n}\nlet f: any = work\nspawn(f, c)\nreceive(c)";
    assert_eq!(number(any), 4.0);
    let early = error("let p = P { x: 1 }\nstruct P {\n  x: number\n}");
    assert_eq!(
        (early.line, early.message.as_str()),
        (1, "'P' is not defined until line 2")
    );
    let later = "test \"uses a later global\" {\n  assert_eq(total, 1)\n}\nlet total = 1\ntotal";
    assert_eq!(number(later), 1.0);
}

fn checked(source: &str) -> (Vec<String>, Vec<Hole>) {
    let mut checker = Checker::with_library();
    let first = checker.check(&crate::parser::Parser::parse(source).unwrap());
    let errors = first
        .err()
        .iter()
        .chain(&checker.more)
        .map(|error| format!("{}: {}", error.line, error.message))
        .collect();
    (errors, checker.holes)
}

fn wanted(body: &str) -> String {
    let source = format!(
        "struct Point {{\n    x: number,\n    name: string?,\n\n    fn scaled(self, by: number) -> Point {{\n        return self\n    }}\n}}\nenum Shape {{\n    Circle(number),\n    Named(string),\n}}\nfn half(n: number, s: string) -> number {{\n    return n / 2\n}}\nfn tried(p: Point, xs: list<string>, r: record, maybe: bool?, flag: bool) -> list<number> {{\n    let n = 1\n    {body}\n    return []\n}}"
    );
    let (errors, holes) = checked(&source);
    assert_eq!(errors, Vec::<String>::new(), "{body}");
    let [hole] = &holes[..] else {
        panic!("{} holes in {body}", holes.len());
    };
    hole.expected.to_string()
}

#[test]
fn a_hole_knows_the_type_its_place_needs() {
    for (body, expected) in [
        ("return ?", "list<number>"),
        ("return [1, ?]", "number"),
        ("?", "list<number>"),
        ("let s: string = ?", "string"),
        ("let s: string? = ?", "string?"),
        ("let s = ?", "any"),
        ("n = ?", "number"),
        ("p.name = ?", "string?"),
        ("xs[0] = ?", "string"),
        ("xs[?] = \"a\"", "number"),
        ("print(r[?])", "string"),
        ("print(half(?, \"a\"))", "number"),
        ("print(half(\n        1,\n        ?,\n    ))", "string"),
        ("print(p.scaled(?))", "number"),
        ("print(Shape.Named(?))", "string"),
        ("print(Point { x: ? })", "number"),
        ("print(xs.contains(?))", "string"),
        ("push(xs, ?)", "string"),
        ("print(range(?))", "number"),
        ("print([true, ?])", "bool"),
        ("for x in ? {\n    }", "list"),
        ("while ? {\n    }", "bool"),
        ("print(flag && ?)", "bool"),
        ("print(!?)", "bool"),
        ("print(-?)", "number"),
        ("print(n * ?)", "number"),
        ("print(? < n)", "number"),
        ("print(\"a\" + ?)", "string"),
        ("print(? == p)", "Point"),
        ("print(maybe ?? ?)", "bool"),
        ("assert(?, \"m\")", "bool"),
        ("assert_eq(n, ?)", "number"),
        (
            "let s: string = match flag {\n        true => ?\n        false => \"b\"\n    }",
            "string",
        ),
        (
            "let s = match flag {\n        true => \"b\"\n        false => ?\n    }",
            "string",
        ),
        (
            "print(xs.map(fn(x: string) -> number {\n        ?\n    }))",
            "number",
        ),
        ("print(\"${?}\")", "any"),
    ] {
        assert_eq!(wanted(body), expected, "{body}");
    }
}

#[test]
fn a_hole_lists_the_names_that_fit_and_the_contracts_that_apply() {
    let (errors, holes) = checked(
        "let limit = 10\nlet title = \"t\"\nstruct Box {\n    width: number,\n    label: string,\n\n    fn grow(self, by: number) -> Box\n        requires by > 0\n    {\n        return Box { width: ?, label: \"\" }\n    }\n}\nfn half(n: number, text: string) -> number\n    requires n > 0\n    ensures result < n\n{\n    if n == 1 {\n        let limit = \"shadowed\"\n        return ?\n    }\n    return half(?, text)\n}\nlet box = Box { width: 1, label: \"\" }\nlet grown = box.grow(?)",
    );
    assert_eq!(errors, Vec::<String>::new());
    let notes: Vec<String> = holes.iter().map(|hole| hole.notes().join("; ")).collect();
    assert_eq!(
        notes,
        [
            "grow requires by > 0; in scope: by: number, self.width: number, limit: number",
            "half requires n > 0; half ensures result < n; in scope: n: number",
            "half requires n > 0; half ensures result < n; in scope: n: number, limit: number",
            "grow requires by > 0; in scope: box.width: number, limit: number",
        ]
    );
}

#[test]
fn a_hole_in_a_function_given_back_is_not_what_the_outer_one_returns() {
    let (errors, holes) = checked(
        "fn make() -> fn() -> number {\n    if true {\n        let f = fn() -> number {\n            let y = ?\n            return 1\n        }\n        return f\n    }\n    return fn() -> number { return 1 }\n}",
    );
    assert!(errors.is_empty());
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0].expected.to_string(), "any");
}

#[test]
fn a_hole_in_a_promise_is_listed_once_and_sees_the_result() {
    let (_, holes) = checked(
        "fn f(n: number) -> number\n    ensures result > ?\n{\n    if n > 1 {\n        return 1\n    }\n    return 2\n}",
    );
    assert_eq!(holes.len(), 1);
    assert_eq!(
        holes[0].notes(),
        [
            "f ensures result > ?",
            "in scope: result: number, n: number"
        ]
    );
}

#[test]
fn every_wrong_statement_is_reported_and_none_because_of_another() {
    let (errors, holes) = checked(
        "let a: number = \"x\"\nlet b = a + 1\nlet c = missing\nlet d = c + 1\nfn f(n: number) -> number {\n    let s = n + \"a\"\n    if n {\n        return \"b\"\n    }\n    return s\n}\nfn g(n: Missing) -> number {\n    return ?\n}\nprint(f(1) + 1)\nprint(f(\"a\"))",
    );
    assert_eq!(
        errors,
        [
            "12: unknown type 'Missing'",
            "1: 'a' should be number, got string",
            "3: 'missing' is not defined",
            "6: cannot use '+' on number and string, use \"${...}\" to put values inside a string",
            "7: if needs true or false, got number",
            "16: argument 1 of 'f' should be number, got string",
        ]
    );
    assert!(holes.is_empty());
}

#[test]
fn a_program_with_a_hole_runs_until_it_gets_there() {
    assert_eq!(
        number(
            "fn f(n: number) -> number {\n    if n > 0 {\n        return n\n    }\n    ?\n}\nf(3)"
        ),
        3.0
    );
    let stopped = error(
        "fn f(n: number) -> number {\n    if n > 0 {\n        return n\n    }\n    ?\n}\nf(0)",
    );
    assert_eq!(
        (stopped.line, stopped.message.as_str(), stopped.kind()),
        (
            5,
            "reached a '?', which stands for code that is not written yet",
            "runtime"
        )
    );
}

#[test]
fn a_function_says_what_it_uses_once_one_in_the_file_does() {
    let found = |source: &str| -> Vec<String> {
        let errors = checked(source).0;
        errors
            .iter()
            .map(|error| error.split_once(": ").unwrap().1.to_string())
            .collect()
    };
    let quiet = "fn load() -> string { return File.read(\"a\") }";
    assert!(found(quiet).is_empty());
    let opted = |rest: &str| found(&format!("fn quiet() uses none {{}}\n{rest}"));
    for (source, name, uses, label, says) in [
        (quiet, "File.read", "File", "load", "File"),
        (
            "fn a() -> any { return [\"x\"].map(fn(p: string) -> string { return File.read(p) }) }",
            "File.read",
            "File",
            "a",
            "File",
        ),
        (
            "fn a() -> any { return File.read }",
            "File.read",
            "File",
            "a",
            "File",
        ),
        (
            "fn b() uses File, Http {}\nfn a() uses Process { b() }",
            "b",
            "File, Http",
            "a",
            "Process, File, Http",
        ),
        (
            "fn b() uses Redis {}\nfn a() -> any { return b }",
            "b",
            "Redis",
            "a",
            "Redis",
        ),
        (
            "fn b() uses Redis {}\nfn a() { spawn(b) }",
            "b",
            "Redis",
            "a",
            "Redis",
        ),
        (
            "struct S {\n    fn save(self) uses File {}\n    fn twice(self) { self.save() }\n}",
            "S.save",
            "File",
            "S.twice",
            "File",
        ),
        (
            "let db = Sqlite.connect(\":memory:\")\nfn a() { db.close() }",
            "Database.close",
            "Database",
            "a",
            "Database",
        ),
        (
            "fn a() { let ask = fn() -> string? { return input(\"\") } }",
            "input",
            "Process",
            "a",
            "Process",
        ),
    ] {
        assert_eq!(
            opted(source),
            [format!(
                "'{name}' uses {uses}, so the signature of {label} should say 'uses {says}'"
            )],
            "{source}"
        );
    }
    for source in [
        "fn a() uses File { File.write(\"a\", File.read(\"b\")) }",
        "fn a() { print(\"x\")\n Log.info(\"x\", {}) }",
        "fn b() uses File {}\nfn a(b: number) -> number { return b }",
        "print(File.exists(\"a\"))\n[1].map(fn(n: number) -> bool { return File.exists(\"a\") })",
        "test \"t\" { File.read(\"a\") }",
        "fn a() uses Http, File",
    ] {
        assert!(opted(source).is_empty(), "{source}: {:?}", opted(source));
    }
    assert_eq!(
        error("fn a() uses Files {}").message,
        "unknown effect 'Files', a function can use File, Http, Process, Database, Redis, Time, Net or none"
    );
    assert_eq!(
        error("fn a() uses File, File {}").message,
        "effect 'File' is listed twice"
    );
}

#[test]
fn every_library_function_that_reaches_outside_says_so() {
    let mut name = "";
    let mut says = "";
    for line in crate::stdlib::PRELUDE.lines() {
        if let Some(rest) = line.trim_start().strip_prefix("fn ") {
            name = rest;
            says = rest.split_once(" uses ").map_or("", |(_, says)| says);
            continue;
        }
        for (natives, effect) in [
            (
                &[
                    "read_file#",
                    "write_file#",
                    "read_bytes#",
                    "write_bytes#",
                    "append_file#",
                    "file_exists#",
                    "delete_file#",
                    "list_dir#",
                    "make_folder#",
                    "delete_folder#",
                    "copy_file#",
                    "copy_folder#",
                    "move_file#",
                    "file_info#",
                    "file_permissions#",
                    "walk_folder#",
                    "find_files#",
                    "temporary#",
                    "replace_file#",
                    "read_piece#",
                    "follow_file#",
                    "watch_files#",
                    "hash_file#",
                    "csv_part#",
                ][..],
                "File",
            ),
            (
                &["fetch#", "websocket_connect#", " serve#", "serve_tls#"],
                "Http",
            ),
            (
                &[
                    "args#",
                    "env#",
                    "now#",
                    " exit#",
                    "input#",
                    "cwd#",
                    "pid#",
                    "hostname#",
                    "platform#",
                    "uuid_v7#",
                ],
                "Process",
            ),
            (&["db_run#", "db_begin#", "db_commit#"], "Database"),
            (&["db_migrate#", "db_migrations#"], "Database, File"),
            (&["redis_run#", "redis_subscribe#"], "Redis"),
            (&["net_"], "Net"),
            (&["time_wall#", "time_steady#", "timer#"], "Time"),
        ] {
            if natives.iter().any(|native| line.contains(native)) {
                assert_eq!(says, effect, "{name}");
            }
        }
    }
}

#[test]
fn costs_are_made_of_the_sizes_of_parameters() {
    let with = |params: &str, costs: &str| {
        error(&format!("fn f({params})\n    costs {costs}\n{{\n}}")).message
    };
    assert_eq!(
        with("xs: list<number>", "xs"),
        "costs needs a number, got list<number>"
    );
    assert_eq!(
        with("n: number", "len(n)"),
        "costs needs a list or a string in len, got number"
    );
    let shape =
        "costs can only add and multiply numbers above 0, parameters, len(...) and log(...), got ";
    for costs in [
        "n - 1",
        "n / 2",
        "0",
        "other",
        "n * sqrt(n)",
        "log(n, 2)",
        "n * n.max(2)",
    ] {
        assert_eq!(with("n: number", costs), format!("{shape}{costs}"));
    }
    assert_eq!(
        with("n: number", "n\n    costs n"),
        "'costs' is listed twice"
    );
    assert_eq!(
        error("fn outer() {\n    let f = fn(n: number)\n        costs n\n    {\n    }\n}").message,
        "costs can only be written on top-level functions and methods"
    );
    assert_eq!(
        error("struct P {\n    items: list<number>,\n    fn f(self)\n        costs len(self.things)\n    {\n    }\n}").message,
        "P has no field 'things'"
    );
    assert_eq!(
        number(
            "let costs = 2\nfn half(n: number) -> number\n    requires n > 0\ncosts = costs * 3\ncosts"
        ),
        6.0
    );
    assert_eq!(
        number(
            "fn costs(n: number) -> number\n    costs n\n{\n    return n\n}\nfn half(n: number)\n    costs 1\ncosts(4)"
        ),
        4.0
    );
    assert_eq!(
        number(
            "fn f(costs: number, log: number) -> number\n    costs costs * log(log)\n{\n    return costs + log\n}\nf(1, 2)"
        ),
        3.0
    );
}

const SHAPES: &str = "struct Square {
    side: number
    fn area(self) -> number { return self.side * self.side }
    fn unit() -> Square { return Square { side: 1 } }
}
enum Color { Red, Mixed(number, number) }
fn grow(s: Square, by: number) -> Square { return Square { side: s.side + by } }
let count = 1
";

fn shown(name: &str, files: &[(&str, &str)]) -> String {
    run_files(name, files).unwrap().unwrap().to_string()
}

fn refused(
    name: &str,
    files: &[(&str, &str)],
) -> (Option<String>, usize, String, Option<&'static str>) {
    let error = run_files(name, files).unwrap_err();
    let file = error.file.as_ref().and_then(|file| file.file_name());
    let file = file.map(|file| file.to_string_lossy().into_owned());
    let code = error.code();
    (file, error.line, error.message, code)
}

#[test]
fn a_type_of_another_file_is_an_annotation_like_one_of_its_own() {
    let main = "import { Square, Color, grow } from \"shapes.kp\"
struct Card { square: Square, color: Color? }
fn area(s: Square) -> number { return s.area() }
fn first(squares: list<Square>, otherwise: Square) -> Square {
    for square in squares { return square }
    return otherwise
}
fn sum(color: Color) -> number {
    return match color { Color.Red => 0, Mixed(a, b) => a + b }
}
let made: Square = Square { side: 3 }
let card = Card { square: grow(made, 2), color: Color.Mixed(4, 5) }
[area(made), area(card.square), area(first([], Square.unit())), sum(card.color ?? Color.Red)]";
    assert_eq!(
        shown("type-used", &[("shapes.kp", SHAPES), ("main.kp", main)]),
        "[9, 25, 1, 9]"
    );
    for (body, line, message) in [
        (
            "fn f(s: Square) -> string { return s.area() }",
            2,
            "'f' should return string, got number",
        ),
        (
            "fn f(s: Square) { return s.width }",
            2,
            "Square has no field 'width'",
        ),
        (
            "fn f(c: Color) { return match c { Color.Red => 1 } }",
            2,
            "match on Color is missing Color.Mixed",
        ),
        (
            "Square { side: \"a\" }",
            2,
            "'Square.side' should be number, got string",
        ),
        (
            "fn f(s: Square) { return s }\nf(Color.Red)",
            3,
            "argument 1 of 'f' should be Square, got Color",
        ),
        ("Color.Blue", 2, "Color has no variant 'Blue'"),
    ] {
        let main = format!("import {{ Square, Color }} from \"shapes.kp\"\n{body}");
        let found = refused("type-wrong", &[("shapes.kp", SHAPES), ("main.kp", &main)]);
        assert_eq!((found.1, found.2.as_str()), (line, message), "{body}");
    }
}

#[test]
fn a_type_keeps_its_meaning_through_two_files() {
    let files = [
        ("point.kp", "struct Point { x: number }"),
        (
            "shape.kp",
            "import { Point } from \"point.kp\"\nstruct Shape {\n  at: Point\n  fn moved(self, by: number) -> Shape { return Shape { at: Point { x: self.at.x + by } } }\n}",
        ),
    ];
    let main = "import { Shape } from \"shape.kp\"
struct Point { y: string }
fn far(s: Shape) -> number { return s.moved(2).at.x }
fn own(p: Point) -> string { return p.y }
fn both() -> string {
    import { Point } from \"shape.kp\"
    let s = Shape { at: Point { x: 1 } }
    return \"${far(s)}\"
}
both() + own(Point { y: \"!\" })";
    assert_eq!(
        shown("type-through", &[files[0], files[1], ("main.kp", main)]),
        "3!"
    );
    let same = "import { Shape } from \"shape.kp\"\nimport { Point } from \"point.kp\"\nfn x(p: Point) -> number { return p.x }\nx(Shape { at: Point { x: 7 } }.at)";
    assert_eq!(
        shown("type-same", &[files[0], files[1], ("main.kp", same)]),
        "7"
    );
}

#[test]
fn types_of_the_same_name_in_two_files_are_two_types() {
    let files = [
        (
            "a.kp",
            "struct Square { side: number }\nfn make() { return Square { side: 1 } }",
        ),
        (
            "b.kp",
            "struct Square { side: number }\nstruct Holder { inner: Square }",
        ),
    ];
    let own = "import { Holder } from \"b.kp\"\nstruct Square { side: string }\nlet s = Square { side: \"a\" }\nfn f(h: Holder) -> number { return h.inner.side }\ns.side";
    assert_eq!(
        shown("same-own", &[files[0], files[1], ("main.kp", own)]),
        "a"
    );
    let mixed = "import { Holder } from \"b.kp\"\nimport { Square } from \"a.kp\"\nHolder { inner: Square { side: 1 } }";
    let found = refused("same-mixed", &[files[0], files[1], ("main.kp", mixed)]);
    assert_eq!(found.1, 3);
    assert!(
        found
            .2
            .starts_with("'Holder.inner' should be Square, got Square (one is from ")
            && found.2.contains("a.kp, the other from ")
            && found.2.ends_with("b.kp)"),
        "{}",
        found.2
    );
    let twice = "import { Square } from \"a.kp\"\nlet one = Square { side: 1 }\nimport { Square } from \"b.kp\"\n[one.side, Square { side: 2 }.side]";
    assert_eq!(
        shown("same-twice", &[files[0], files[1], ("main.kp", twice)]),
        "[1, 2]"
    );
    let named = format!("{twice}\nfn f(s: Square) {{ return s }}");
    let found = refused("same-named", &[files[0], files[1], ("main.kp", &named)]);
    assert_eq!(
        (found.2.as_str(), found.3),
        (
            "unknown type 'Square', since this file gives the name twice",
            Some("K203")
        )
    );
}

#[test]
fn files_that_import_each_other_do_not_hang_the_checker() {
    let looped = [
        ("a.kp", "import { B } from \"b.kp\"\nstruct A { b: B? }"),
        ("b.kp", "\nimport { A } from \"a.kp\"\nstruct B { a: A? }"),
        (
            "main.kp",
            "import { A } from \"a.kp\"\nfn f(a: A) { return a }",
        ),
    ];
    let message = "a.kp is part of an import loop".to_string();
    assert_eq!(
        refused("type-loop", &looped),
        (Some("b.kp".to_string()), 2, message, Some("K702"))
    );
    let itself = [(
        "main.kp",
        "import { A } from \"main.kp\"\nfn f(a: A) { return a }",
    )];
    let message = "main.kp is part of an import loop".to_string();
    assert_eq!(
        refused("type-itself", &itself),
        (Some("main.kp".to_string()), 1, message, Some("K702"))
    );
    let later = [
        (
            "a.kp",
            "struct A { x: number }\nfn f(a: A) -> number {\n  import { B } from \"b.kp\"\n  let b = B { a: a }\n  return b.a.x\n}",
        ),
        ("b.kp", "import { A } from \"a.kp\"\nstruct B { a: A }"),
        ("main.kp", "import { A, f } from \"a.kp\"\nf(A { x: 5 })"),
    ];
    assert_eq!(shown("type-later", &later), "5");
}

#[test]
fn a_type_that_an_imported_file_does_not_have_is_named() {
    let file = ("shapes.kp", SHAPES);
    for (main, line, message, code) in [
        (
            "import { Circle } from \"shapes.kp\"\nfn f(c: Circle) { return c }",
            1,
            "shapes.kp has no 'Circle'",
            "K703",
        ),
        (
            "import { Circle } from \"gone.kp\"\nfn f(c: Circle) { return c }",
            1,
            "cannot find gone.kp",
            "K701",
        ),
        (
            "import { grow } from \"shapes.kp\"\nfn f(c: grow) { return c }",
            2,
            "unknown type 'grow'",
            "K203",
        ),
        (
            "import { count } from \"shapes.kp\"\nlet c: count = 1",
            2,
            "unknown type 'count'",
            "K203",
        ),
        (
            "import shapes from \"shapes.kp\"\nfn f(c: shapes.Square) { return c }",
            2,
            "'shapes.Square' cannot be a type, import the name itself: import { Square } from \"...\"",
            "K203",
        ),
    ] {
        assert_eq!(
            refused("type-gone", &[file, ("main.kp", main)]),
            (None, line, message.to_string(), Some(code)),
            "{main}"
        );
    }
    let broken = ("shapes.kp", "\nstruct Square { side: Nope }");
    let main = "import { Square } from \"shapes.kp\"\nfn f(s: Square) { return s }";
    assert_eq!(
        refused("type-broken", &[broken, ("main.kp", main)]),
        (
            Some("shapes.kp".to_string()),
            2,
            "unknown type 'Nope'".to_string(),
            Some("K203")
        )
    );
    let unused = "if false {\n  import { Circle } from \"shapes.kp\"\n  import { Oval } from \"gone.kp\"\n}\n1";
    assert_eq!(shown("type-unused", &[file, ("main.kp", unused)]), "1");
}

#[test]
fn an_import_inside_a_block_changes_nothing_before_it() {
    let main = "struct Square { width: number }
fn f() -> number {
    let own = Square { width: 2 }
    import { Square } from \"shapes.kp\"
    let other: Square = Square { side: 3 }
    return own.width * other.area()
}
f() + Square { width: 1 }.width";
    assert_eq!(
        shown("type-inside", &[("shapes.kp", SHAPES), ("main.kp", main)]),
        "19"
    );
}

#[test]
fn a_file_written_after_its_types_were_read_is_read_again_by_the_import() {
    let old = "struct Dot { x: number }\nfn name() { return \"old\" }";
    let main = "File.write(\"FILE\", \"struct Dot { x: number }\\nfn name() { return 1 + 1 }\")\nfn go() {\n    import { Dot, name } from \"dot.kp\"\n    let d: Dot = Dot { x: 3 }\n    return [d.x, name()]\n}\ngo()";
    let file = std::env::temp_dir().join(format!("khipu-test-{}-type-late", std::process::id()));
    let main = main.replace("FILE", &file.join("dot.kp").display().to_string());
    assert_eq!(
        shown("type-late", &[("dot.kp", old), ("main.kp", &main)]),
        "[3, 2]"
    );
}

#[test]
fn a_method_after_a_question_mark_is_checked_and_gives_an_optional() {
    let user = "struct User {\n    name: string\n    fn greet(self, word: string) -> string { return word + self.name }\n    fn rest(self) {}\n}\nfn find(id: number) -> User? {\n    if id == 1 { return User { name: \"Ada\" } }\n    return none\n}\n";
    let message = |rest: &str| error(&format!("{user}{rest}")).message;
    assert_eq!(
        message("let s: string = find(1)?.greet(\"a\")"),
        "'s' should be string, got string? (it might be none, use ?? to give a fallback)"
    );
    assert_eq!(
        message("find(1)?.greet(2)"),
        "argument 1 of 'greet' should be string, got number"
    );
    assert_eq!(message("find(1)?.shout()"), "User has no field 'shout'");
    assert_eq!(
        message("find(1)?.greet()"),
        "greet expects 1 argument, got 0"
    );
    assert_eq!(
        message("find(1).greet(\"a\")"),
        "cannot read field 'greet' of a value that might be none, use '?.greet'"
    );
}

#[test]
fn a_built_in_struct_in_an_imported_one_is_the_same_struct() {
    let page = "struct Page { answer: Response }\nfn make() -> Page { return Page { answer: Response { status: 200, body: \"\", headers: {} } } }";
    let main = "import { Page, make } from \"page.kp\"\nfn status(r: Response) -> number { return r.status }\nfn of(p: Page) -> number { return status(p.answer) }\nof(make())";
    assert_eq!(
        shown("type-built-in", &[("page.kp", page), ("main.kp", main)]),
        "200"
    );
    let own = "import { Page, make } from \"page.kp\"\nstruct Response { text: string }\nfn of(p: Page) -> number { return p.answer.status }\nlet mine = Response { text: \"a\" }\n[of(make()), mine.text]";
    assert_eq!(
        shown("type-own-built-in", &[("page.kp", page), ("main.kp", own)]),
        "[200, \"a\"]"
    );
}
