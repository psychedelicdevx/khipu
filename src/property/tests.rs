use super::*;
use crate::parser::Parser;

fn outcomes(source: &str) -> Vec<(String, Outcome)> {
    let program = Parser::parse(source).unwrap();
    let mut interpreter = Interpreter::new();
    interpreter.run(&program).unwrap();
    check_contracts(&program, &mut interpreter)
}

fn only(source: &str) -> Outcome {
    let mut found = outcomes(source);
    assert_eq!(found.len(), 1, "{source}");
    found.remove(0).1
}

fn broken(source: &str) -> (String, String) {
    let Outcome::Broke { call, error } = only(source) else {
        panic!("nothing broke in {source}");
    };
    let again = Parser::parse(&format!("{source}\n{call}")).unwrap();
    let repeated = Interpreter::new().run(&again).unwrap_err();
    assert_eq!(repeated.message, error.message, "{call}");
    (call, error.message)
}

fn skipped(source: &str) -> String {
    match only(source) {
        Outcome::Skipped(reason) => reason,
        _ => panic!("{source} was tried"),
    }
}

#[test]
fn a_broken_contract_is_shrunk_to_a_call_that_can_be_pasted() {
    let half = "fn cap(n: number) -> number\n    ensures result < 30\n{\n    return n\n}";
    assert_eq!(
        broken(half),
        (
            "cap(30)".to_string(),
            "cap ensures result < 30, but it returned 30".to_string()
        )
    );
    assert_eq!(
        broken(
            "fn sum(xs: list<number>) -> number\n    ensures result >= 0\n{\n    return xs.sum()\n}"
        )
        .0,
        "sum([-1])"
    );
    assert_eq!(
        broken(
            "fn at(xs: list<string>, i: number) -> string\n    requires i >= 0\n{\n    return xs[i]\n}"
        ),
        (
            "at([], 0)".to_string(),
            "index 0 is out of range, the length is 0".to_string()
        )
    );
    assert_eq!(
        broken("fn same(s: string) -> string\n    ensures s != \"say \\\"\\${x}\\\"\\n\"\n{\n    return s\n}").0,
        "same(\"say \\\"\\${x}\\\"\\n\")"
    );
    assert_eq!(
        broken("fn none_only(s: string?) -> bool\n    ensures result\n{\n    return s == none\n}")
            .0,
        "none_only(\"\")"
    );
}

#[test]
fn structs_enums_and_methods_are_made_up_and_shrunk() {
    assert_eq!(
        broken("struct Point {\n    x: number,\n    y: number,\n\n    fn sum(self) -> number\n        ensures result >= 0\n    {\n        return self.x + self.y\n    }\n}").0,
        "(Point { x: 0, y: -1 }).sum()"
    );
    let shape = "enum Shape {\n    Circle(number),\n    Rect(number, number),\n    Empty,\n}\nfn area(shape: Shape) -> number\n    ensures result >= 0\n{\n    return match shape {\n        Shape.Circle(r) => r * r\n        Shape.Rect(w, h) => w * h\n        Shape.Empty => 0\n    }\n}";
    assert_eq!(broken(shape).0, "area(Shape.Rect(-1, 1))");
    let tree = "struct Tree {\n    kids: list<Tree>,\n    next: Tree?,\n}\nfn count(tree: Tree) -> number\n    ensures result < 3\n{\n    return 1 + tree.kids.map(count).sum()\n}";
    let (call, message) = broken(tree);
    assert_eq!(message, "count ensures result < 3, but it returned 3");
    assert!(call.matches("Tree {").count() == 3, "{call}");
}

#[test]
fn a_contract_that_holds_counts_only_the_calls_its_requires_let_in() {
    let held = |source: &str| match only(source) {
        Outcome::Held(calls) => calls,
        _ => panic!("{source} did not hold"),
    };
    assert_eq!(
        held(
            "fn root(n: number) -> number\n    requires n >= 0\n    ensures result >= 0\n{\n    return n.sqrt()\n}"
        ),
        100
    );
    assert_eq!(
        held(
            "fn first<T>(items: list<T>) -> T\n    requires items.len() > 0\n{\n    return items[0]\n}"
        ),
        100
    );
    assert_eq!(
        held("fn one() -> number\n    ensures result == 1\n{\n    return 1\n}"),
        1
    );
    let rare = held(
        "fn only(n: number) -> number\n    requires n == 7777\n    ensures result == 7778\n{\n    return n + 1\n}",
    );
    assert!((1..100).contains(&rare), "{rare}");
}

#[test]
fn a_function_that_reaches_the_outside_is_never_called() {
    let marker = std::env::temp_dir().join(format!("khipu-property-{}", std::process::id()));
    let marker = marker.to_str().unwrap();
    for (body, reason) in [
        (format!("File.write(\"{marker}\", \"x\")"), "it uses File"),
        ("helper(n)".to_string(), "it uses File"),
        ("(Disk { at: 1 }).save()".to_string(), "it uses File"),
        (
            "let write = File.write\n    write(\"x\", \"y\")".to_string(),
            "it uses File",
        ),
        ("disk.write(\"x\", \"y\")".to_string(), "it uses File"),
        (
            "[1].map(fn(x: number) -> number {\n        helper(x)\n        return x\n    })"
                .to_string(),
            "it uses File",
        ),
        ("print(n)".to_string(), "it uses print"),
        ("Process.exit(n)".to_string(), "it uses Process"),
        (
            "Math.random_int(0, n)".to_string(),
            "it uses Math.random_int",
        ),
        ("total = n".to_string(), "it changes total"),
        (
            "let seen = moving".to_string(),
            "it uses moving, which the program changes",
        ),
        ("spawn(helper, 1)".to_string(), "it uses spawn"),
    ] {
        let source = format!(
            "let disk = File\nlet total = 0\nlet moving = 0\nmoving = 1\nstruct Disk {{\n    at: number,\n\n    fn save(self) {{\n        helper(self.at)\n    }}\n}}\nfn helper(n: number) {{\n    File.write(\"{marker}\", \"x\")\n}}\nfn tried(n: number)\n    requires n > 0\n{{\n    {body}\n}}"
        );
        assert_eq!(skipped(&source), reason, "{body}");
    }
    assert!(!std::path::Path::new(marker).exists());
}

#[test]
fn a_function_that_cannot_be_tried_says_why() {
    let with = |params: &str, clause: &str, body: &str| {
        skipped(&format!(
            "fn f({params})\n    requires {clause}\n{{\n    {body}\n}}"
        ))
    };
    assert_eq!(with("n", "n > 0", ""), "parameter 'n' has no type");
    assert_eq!(
        with("n: any", "n == 1", ""),
        "parameter 'n' has the type any"
    );
    assert_eq!(
        with("f: fn(number) -> number", "f(1) == 1", ""),
        "parameter 'f' has the type fn(number) -> number"
    );
    assert_eq!(
        with("n: number", "n > 5000000", ""),
        "no random input met its 'requires'"
    );
    assert_eq!(
        with("n: number", "n > 0", "while true {\n    }"),
        "every random call ran too long"
    );
}

#[test]
fn a_function_without_a_body_is_left_out_and_one_that_calls_it_waits() {
    let found = outcomes(
        "fn later(n: number)\n    requires n > 0\nfn now(n: number)\n    requires n > 0\n{\n    later(n)\n}\nfn plain(n: number) -> number {\n    return n\n}",
    );
    assert_eq!(found.len(), 1);
    assert!(
        matches!(&found[0], (name, Outcome::Needs(needed)) if name == "now" && needed == "later")
    );
}
