use crate::testing::{error, run};

const UP: &str = "struct Up { size: number }\nfn up(n: number) -> Up? { if n == 0 { return none }\nreturn Up { size: n } }\n";

fn passes(body: &str) -> String {
    match run(&format!("{UP}{body}")) {
        Ok(value) => value.map_or(String::new(), |value| value.to_string()),
        Err(error) => panic!("{body}\n{}", error.message),
    }
}

fn stays_optional(body: &str) {
    let message = error(&format!("{UP}{body}")).message;
    assert!(
        message.starts_with("cannot read field 'size' of a value that might be none"),
        "{body}\n{message}"
    );
}

#[test]
fn a_check_that_leaves_holds_for_the_rest_of_the_block() {
    for check in [
        "if u == none { return 0 }",
        "if none == u { return 0 }",
        "if !(u != none) { return 0 }",
        "if u == none || u.size > 9 { return 0 }",
        "if u != none { print(u.size) } else { return 0 }",
        "if u == none { if n == 0 { return 0 } else { return 1 } }",
        "if u == none { while true { return 0 } }",
        "if u == none { match n { 0 => { return 0 } _ => { return 1 } } }",
        "if u == none { Process.exit(1) }",
        "if u == none { ? }",
        "assert(u != none)",
        "assert(u != none && u.size > 0, \"a size\")",
        "if u == none { u = Up { size: 7 } }",
        "u = Up { size: 7 }",
        "while u == none { u = up(7) }",
    ] {
        let body =
            format!("fn f(n: number) -> number {{ let u = up(n)\n{check}\nreturn u.size }}\nf(7)");
        assert_eq!(passes(&body), "7", "{check}");
    }
}

#[test]
fn a_check_holds_where_it_decides() {
    assert_eq!(
        passes("let u = up(3)\nlet n = 0\nif u != none { n = u.size }\nn"),
        "3"
    );
    assert_eq!(passes("let u = up(3)\nu != none && u.size == 3"), "true");
    assert_eq!(passes("let u = up(0)\nu == none || u.size == 3"), "true");
    assert_eq!(
        passes(
            "let u = up(3)\nlet v = up(4)\nlet n = 0\nif u != none && v != none { n = u.size + v.size }\nn"
        ),
        "7"
    );
    assert_eq!(
        passes(
            "let u = up(3)\nlet v = up(4)\nfn f(u: Up?, v: Up?) -> number { if u == none || v == none { return 0 }\nreturn u.size + v.size }\nf(u, v)"
        ),
        "7"
    );
    assert_eq!(
        passes("fn f(u: Up?) -> number requires u != none { return u.size }\nf(up(3))"),
        "3"
    );
    assert_eq!(
        passes(
            "let total = 0\nfor n in [0, 1, 2] { let u = up(n)\nif u == none { continue }\ntotal = total + u.size }\ntotal"
        ),
        "3"
    );
    assert_eq!(
        passes("let g: number? = 4\nlet n = 0\nif g != none { n = [g][0] + g }\nn"),
        "8"
    );
}

#[test]
fn a_loop_walks_a_chain_of_optionals() {
    let chain = "struct Node { value: number\nnext: Node? }\nlet head: Node? = Node { value: 1, next: Node { value: 2, next: none } }\nlet total = 0\n";
    for walk in [
        "let at = head\nwhile at != none { total = total + at.value\nat = at.next }",
        "if head != none { let at = head\nwhile at != none { total = total + at.value\nat = at.next } }",
        "let at = head\nwhile true { if at == none { break }\ntotal = total + at.value\nat = at.next }",
    ] {
        assert_eq!(passes(&format!("{chain}{walk}\ntotal")), "3", "{walk}");
    }
}

#[test]
fn a_loop_that_only_assigns_real_values_keeps_the_check() {
    let best = "fn best(xs: list<number>) -> number? { let best = xs.first()\nif best == none { return none }\n";
    for walk in [
        "for x in xs { if x > best { best = x } }",
        "for x in xs { if x <= best { continue }\nbest = x }",
        "for x in xs { for y in xs { if y > best { best = y } } }",
        "let n = 0\nwhile n < xs.len() { if xs[n] > best { best = xs[n] }\nn = n + 1 }",
        "best = none\nfor x in xs { if best == none { best = x } else { if x > best { best = x } } }\nif best == none { return none }",
    ] {
        assert_eq!(
            passes(&format!(
                "{best}{walk}\nreturn best + 0 }}\nbest([2, 5, 3])"
            )),
            "5",
            "{walk}"
        );
    }
    assert_eq!(
        passes(
            "let u = up(0)\nlet n = 0\nwhile true { n = n + 1\nu = up(n)\nif u != none { break } }\nu.size"
        ),
        "1"
    );
}

#[test]
fn a_loop_checked_again_reports_each_mistake_once() {
    let source = format!(
        "{UP}fn f(u: Up?) {{ if u == none {{ return }}\nfor a in [1] {{ for b in [1] {{ for c in [1] {{ print(u.size)\nprint(u.size)\nu = up(c) }} }} }} }}"
    );
    let program = crate::parser::Parser::parse(&source).unwrap();
    let mut checker = crate::checker::Checker::new();
    assert!(checker.check(&program).is_err());
    assert_eq!(checker.more.len(), 1);
}

#[test]
fn deep_loops_are_checked_in_a_moment() {
    let depth = 40;
    let names: Vec<String> = (0..depth).map(|n| format!("u{n}")).collect();
    let mut body = "print(1)\n".to_string();
    for name in &names {
        body = format!("while true {{ {body}{name} = up(1)\nif up(2) == none {{ break }} }}\n");
    }
    let made: String = names
        .iter()
        .map(|name| format!("let {name} = up(1)\nif {name} == none {{ return 0 }}\n"))
        .collect();
    assert_eq!(
        passes(&format!("fn f() -> number {{ {made}{body}return 1 }}\n1")),
        "1"
    );
}

#[test]
fn it_ends_with_the_block_or_the_next_assignment() {
    for body in [
        "let u = up(1)\nif u != none { u = up(0)\nprint(u.size) }",
        "let u = up(1)\nif u != none { print(u.size) }\nprint(u.size)",
        "let u = up(1)\nif u == none { print(0) }\nprint(u.size)",
        "let u = up(1)\nif u == none || up(1) == none { print(u.size) }",
        "fn f(u: Up?, n: number) -> number { if u == none && n == 0 { return 0 }\nreturn u.size }",
        "fn f(u: Up?, n: number) -> number { if u != none || n == 0 { return u.size }\nreturn 0 }",
        "fn f(u: Up?, n: number) { if u == none { return }\nwhile n > 0 { print(u.size)\nu = none\nn = n - 1 } }",
        "fn f(u: Up?) { if u == none { return }\nfor n in [1, 2] { print(u.size)\nu = up(0) } }",
        "fn f(u: Up?) { while u == none { if up(1) == none { break }\nu = up(1) }\nprint(u.size) }",
        "fn f(u: Up?) { while u == none { for n in match 1 { 1 => { break } _ => [1] } { print(n) } }\nprint(u.size) }",
        "fn f(u: Up?) { if u == none { while true { break } }\nprint(u.size) }",
        "fn f(u: Up?, a: any) { u = a\nprint(u.size) }",
        "fn f(u: Up?) { if u == none { return }\nmatch 1 { 1 => { u = up(0) } _ => {} }\nprint(u.size) }",
        "fn f(u: Up?) { if u == none { return }\nfor n in [1, 2] { print(u.size)\nif n == 1 { u = up(0)\ncontinue }\nu = Up { size: 1 } } }",
        "fn f(u: Up?) { if u == none { return }\nfor n in [1, 2] { if n == 1 { u = up(0)\nbreak } }\nprint(u.size) }",
        "fn f(u: Up?) { while true { if u != none { break }\nif up(1) != none { break } }\nprint(u.size) }",
        "fn f(u: Up?) { if u != none && [match 1 { _ => { u = none } }].len() == 1 { print(u.size) } }",
        "fn f(u: Up?) { if u == none { return }\nif true { let u = up(0)\nprint(u.size) } }",
        "fn f(u: Up?) { if u != none { let u = up(0)\nprint(u.size) } }",
        "fn f(u: Up?) { let n = 1 ?? match 1 { _ => { u = Up { size: 1 } } }\nprint(u.size) }",
    ] {
        stays_optional(body);
    }
}

#[test]
fn a_variable_another_function_changes_stays_optional() {
    for body in [
        "let u = up(1)\nfn reset() { u = none }\nif u != none { reset()\nprint(u.size) }",
        "fn f() { let u = up(1)\nlet reset = fn() { u = none }\nif u == none { return }\nreset()\nprint(u.size) }",
        "fn f(u: Up?) { spawn(fn() { u = none })\nif u != none { print(u.size) } }",
        "let u = up(1)\nstruct Reset { n: number\nfn now(self) { u = none } }\nif u != none { print(u.size) }",
        "let u = up(1)\nfn show() { if u != none { print(u.size) } }\nu = none",
        "fn f(u: Up?) { if u == none { return }\nlet show = fn() { print(u.size) }\nu = none\nshow() }",
        "let u = up(1)\nif u == none { u = Up { size: 1 } }\nlet show = fn() { print(u.size) }",
        "let u = up(1)\nif u != none { let show = fn() { print(u.size) }\nshow() }\nlet u = up(0)",
        "let u = up(1)\nif u == none { Process.exit(1) }\nstruct Show { n: number\nfn now(self) { print(u.size) } }",
    ] {
        stays_optional(body);
    }
}

#[test]
fn a_function_made_after_the_check_knows_a_variable_that_never_changes() {
    assert_eq!(
        passes(
            "fn f(u: Up?) -> number { if u == none { return 0 }\nlet show = fn() -> number { return u.size }\nreturn show() }\nf(up(5))"
        ),
        "5"
    );
    assert_eq!(
        passes(
            "let u = up(5)\nfn size() -> number { if u == none { return 0 }\nreturn u.size }\nfn other() { let u = 1\nu = 2 }\nsize()"
        ),
        "5"
    );
}

#[test]
fn only_the_real_exit_and_assert_count() {
    stays_optional(
        "struct Process { n: number\nfn exit(code: number) { print(code) } }\nlet u = up(1)\nif u == none { Process.exit(1) }\nprint(u.size)",
    );
    stays_optional(
        "let assert = fn(b: bool) { print(b) }\nlet u = up(1)\nassert(u != none)\nprint(u.size)",
    );
}
