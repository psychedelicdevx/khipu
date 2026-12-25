use super::*;
use crate::parser::Parser;

fn outcomes(source: &str) -> Vec<(String, Outcome)> {
    let program = Parser::parse(source).unwrap();
    let mut interpreter = Interpreter::new();
    interpreter.run(&program).unwrap();
    let mut found = Vec::new();
    check_contracts(
        &program,
        &mut interpreter,
        &|_| true,
        &mut |name, outcome| found.push((name.to_string(), outcome)),
    );
    found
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
fn numbers_reach_the_bounds_a_requires_sets() {
    let source = "fn day(seconds: number) -> number\n    requires seconds >= 0 && seconds < 4000000000\n    ensures result < LIMIT\n{\n    return (seconds / 86400).floor()\n}";
    for limit in ["20000", "46296"] {
        assert!(
            broken(&source.replace("LIMIT", limit))
                .0
                .starts_with("day(")
        );
    }
    assert!(matches!(
        only(&source.replace("LIMIT", "46297")),
        Outcome::Held(1000)
    ));
}

#[test]
fn what_a_requires_let_in_is_used_again_in_longer_lists() {
    let source = "fn count(names: list<string>) -> number\n    requires names.all(fn(name: string) -> bool { return name.len() > 1 && name.chars().all(fn(c: string) -> bool { return \"ab\".contains(c) }) })\n    ensures result < 4\n{\n    return names.len()\n}";
    assert_eq!(
        broken(source).1,
        "count ensures result < 4, but it returned 4"
    );
}

#[test]
fn constants_are_taken_from_everything_a_function_calls() {
    let source = "let marks = \"0123456789=~!%&/()?*+#<>|0123456789=~!%&/()?*+#<>|\"\nfn is_mark(c: string) -> bool {\n    return marks.contains(c)\n}\nfn kind(text: string) -> number {\n    return match text {\n        \"GET\" => 1\n        _ => 0\n    }\n}\nfn plain(text: string) -> bool\n    ensures result\n{\n    return CONDITION\n}";
    for (condition, call) in [
        ("kind(text) == 0", "plain(\"GET\")"),
        (
            "text.len() != 1 || !is_mark(text) || text == \"0\" || text == \"7\"",
            "",
        ),
    ] {
        let (found, _) = broken(&source.replace("CONDITION", condition));
        assert!(found.starts_with(call), "{found}");
    }
}

#[test]
fn bytes_are_made_up_and_shrunk() {
    let source = "fn total(data: bytes) -> number\n    ensures result < 300\n{\n    let sum = 0\n    for i in range(data.len()) {\n        sum = sum + data[i]\n    }\n    return sum\n}";
    let (call, message) = broken(source);
    assert!(
        call.starts_with("total(bytes([") && call.matches(", ").count() == 1,
        "{call}"
    );
    assert_eq!(message, "total ensures result < 300, but it returned 300");
}

#[test]
fn maps_and_sets_are_made_up_and_shrunk() {
    let (call, message) = broken(
        "fn small(stock: map<string, number>) -> number\n    ensures result < 3\n{\n    return stock.len()\n}",
    );
    assert_eq!(message, "small ensures result < 3, but it returned 3");
    assert!(
        call.starts_with("small([\"") && call.matches(": 0").count() == 3,
        "{call}"
    );

    let (call, message) = broken(
        "fn none_negative(s: set<number>) -> bool\n    ensures result\n{\n    for n in s {\n        if n < 0 {\n            return false\n        }\n    }\n    return true\n}",
    );
    assert_eq!(
        message,
        "none_negative ensures result, but it returned false"
    );
    assert_eq!(call, "none_negative(Set.from([-0.5]))");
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
        1000
    );
    assert_eq!(
        held(
            "fn first<T>(items: list<T>) -> T\n    requires items.len() > 0\n{\n    return items[0]\n}"
        ),
        1000
    );
    assert_eq!(
        held("fn one() -> number\n    ensures result == 1\n{\n    return 1\n}"),
        1
    );
    let rare = held(
        "fn only(n: number) -> number\n    requires n == 7777\n    ensures result == 7778\n{\n    return n + 1\n}",
    );
    assert!((1..1000).contains(&rare), "{rare}");
    let long = held(
        "fn turns(n: number) -> number\n    ensures result == 15000\n{\n    let i = 0\n    while i < 15000 {\n        i = i + 1\n    }\n    return i\n}",
    );
    assert!((100..1000).contains(&long), "{long}");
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
        with("n: number", "n != n", ""),
        "no random input met its 'requires'"
    );
    assert_eq!(
        with("n: number", "n > 0", "while true {\n    }"),
        "every random call ran too long"
    );
}

#[test]
fn a_call_that_does_not_end_is_a_failure_and_a_slow_one_is_not() {
    let Outcome::Broke { call, error } = only(
        "fn count(text: string) -> number\n    ensures result >= 0\n{\n    let at = 0\n    while at < text.len() {\n        if text[at] != \"+\" {\n            at = at + 1\n        }\n    }\n    return at\n}",
    ) else {
        panic!("an endless loop held");
    };
    assert_eq!(
        (call.as_str(), error.line, error.message.as_str()),
        (
            "count(\"+\")",
            5,
            "count had not ended after 100 times the work of any call that did"
        )
    );
    assert!(matches!(
        only(&format!("{SLOW} && n < 5000\n{SLOW_BODY}")),
        Outcome::TooLong(call) if call.starts_with("squares(")
    ));
    assert!(matches!(
        only(&format!("{SLOW} && n < 30\n{SLOW_BODY}")),
        Outcome::Held(1000)
    ));
}

const SLOW: &str = "fn squares(n: number) -> number\n    requires n >= 0 && n == n.floor()";
const SLOW_BODY: &str = "    ensures result >= n\n{\n    let count = 0\n    for a in range(n) {\n        for b in range(n) {\n            count = count + 1\n        }\n    }\n    return count\n}";

#[test]
fn a_variable_named_like_a_type_is_a_variable() {
    let source = "fn f(n: number) -> number\n    ensures result == n\n{\n    let number = n\n    return number\n}";
    assert!(matches!(only(source), Outcome::Held(1000)));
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

fn costs_of(program: &Block, interpreter: &mut Interpreter) -> Vec<Cost> {
    let mut found = Vec::new();
    check_costs(program, interpreter, &|_| true, &mut |cost| {
        found.push(cost);
    });
    found
}

fn costed(source: &str) -> Vec<String> {
    let program = Parser::parse(source).unwrap();
    let mut interpreter = Interpreter::new();
    interpreter.run(&program).unwrap();
    costs_of(&program, &mut interpreter)
        .into_iter()
        .map(|cost| match cost.measured {
            Measured::Kept(_) => format!("{} keeps {}", cost.name, cost.text),
            Measured::Broke(error) => format!("{}: {}", error.line, error.message),
            Measured::Skipped(reason) => format!("{} skipped, {reason}", cost.name),
        })
        .collect()
}

fn on_list(costs: &str, body: &str) -> String {
    let mut found = costed(&format!(
        "fn f(xs: list<number>) -> any\n    costs {costs}\n{{\n    {body}\n}}"
    ));
    assert_eq!(found.len(), 1);
    found.remove(0)
}

const DEDUPE: &str = "let seen: list<number> = []\n    for x in xs {\n        if !seen.contains(x) {\n            seen.push(x)\n        }\n    }\n    return seen";

#[test]
fn a_cost_that_holds_is_kept() {
    for (costs, body) in [
        ("1", "return xs[xs.len() - 1]"),
        (
            "len(xs)",
            "return xs.map(fn(x: number) -> number { return x * 2 })",
        ),
        (
            "xs.len()",
            "return xs.filter(fn(x: number) -> bool { return x > 400000 })",
        ),
        ("len(xs) * log(len(xs))", "return xs.sorted()"),
        ("len(xs) * len(xs)", DEDUPE),
        (
            "log(len(xs))",
            "let n = xs.len()\n    while n > 1 {\n        n = (n / 2).floor()\n    }\n    return n",
        ),
        (
            "len(xs)",
            "let s = \"\"\n    for x in xs {\n        s = s + \"ab\"\n    }\n    return s",
        ),
    ] {
        assert_eq!(on_list(costs, body), format!("f keeps {costs}"), "{body}");
    }
    assert_eq!(
        costed(
            "struct Stack {\n    items: list<string>,\n    fn top(self) -> string?\n        costs 1\n    {\n        if self.items.len() == 0 {\n            return none\n        }\n        return self.items[self.items.len() - 1]\n    }\n    fn shown(self, by: string) -> string\n        costs len(self.items) * len(by)\n    {\n        return self.items.join(by)\n    }\n}\nfn triangle(n: number) -> number\n    costs n\n{\n    let total = 0\n    for i in range(n) {\n        total = total + i\n    }\n    return total\n}\nfn both(a: list<number>, b: string) -> number\n    costs len(a) + len(b)\n{\n    return a.sum() + b.chars().len()\n}\nfn twice<T, U>(xs: list<T>, f: fn(T) -> U) -> list<U>\n    costs len(xs)\n{\n    return xs.map(f)\n}"
        ),
        [
            "Stack.top keeps 1",
            "Stack.shown keeps len(self.items) * len(by)",
            "triangle keeps n",
            "both keeps len(a) + len(b)",
            "twice keeps len(xs)",
        ]
    );
}

const SCAN: &str = "let n = 0\n    let i = 0\n    while i + 1 < len(text) && i < len(text) {\n        if text[i] == \"a\" || text[i] == text[i + 1] || text[len(text) - 1 - i] == \"b\" || text.slice(i, i + 2) == \"cd\" {\n            n = n + 1\n        }\n        i = i + 1\n    }\n    return n";

fn on_text(costs: &str, body: &str) -> String {
    let source = "fn f(text: string) -> any\n    costs COSTS\n{\n    BODY\n}";
    costed(&source.replace("COSTS", costs).replace("BODY", body)).remove(0)
}

#[test]
fn reading_a_text_by_index_costs_its_length_once() {
    for (costs, body) in [
        ("len(text)", SCAN),
        ("len(text)", "return len(text)"),
        ("len(text)", "return text[len(text) - 1]"),
        ("1", "return text.slice(0, 1)"),
        (
            "len(text)",
            "let s = \"\"\n    let n = 0\n    for a in text {\n        s = s + a + \"é\"\n        if s[len(s) - 1] == s[len(s) - 2] {\n            n = n + 1\n        }\n    }\n    return n",
        ),
        (
            "len(text) * len(text)",
            "let n = 0\n    for a in text {\n        let i = 0\n        while i < len(text) {\n            if text[i] == a {\n                n = n + 1\n            }\n            i = i + 1\n        }\n    }\n    return n",
        ),
    ] {
        assert_eq!(on_text(costs, body), format!("f keeps {costs}"), "{body}");
    }
    for (costs, body, class) in [
        ("1", "return len(text)", "like len(text)"),
        ("1", "return text[len(text) - 1]", "like len(text)"),
        ("1", "return text.slice(-2, -1)", "like len(text)"),
        (
            "len(text)",
            "let n = 0\n    for a in text {\n        n = n + len(text + a)\n    }\n    return n",
            "like len(text) * len(text)",
        ),
    ] {
        let found = on_text(costs, body);
        assert!(found.ends_with(class), "{body}\n{found}");
    }
}

#[test]
fn work_that_outgrows_its_cost_is_reported_with_its_class() {
    let line = |rest: &str| format!("2: f costs {rest}");
    assert_eq!(
        on_list("len(xs)", DEDUPE),
        line("len(xs), but 8 times len(xs) took 62 times the work, like len(xs) * len(xs)")
    );
    for (costs, body, class) in [
        (
            "len(xs)",
            "return xs.sorted()",
            "like len(xs) * log(len(xs))",
        ),
        ("1", "return xs.sum()", "like len(xs)"),
        ("log(len(xs))", "return xs.contains(-1)", "like len(xs)"),
        (
            "len(xs)",
            "let s = \"\"\n    for x in xs {\n        s = \"${s}-\"\n    }\n    return s",
            "like len(xs) * len(xs)",
        ),
        (
            "len(xs) * log(len(xs))",
            "let n = 0\n    for a in xs {\n        for b in xs {\n            n = n + 1\n        }\n    }\n    return n",
            "like len(xs) * len(xs)",
        ),
        (
            "len(xs)",
            "let last = 0\n    for x in xs {\n        if x < last {\n            return 0\n        }\n        last = x\n    }\n    for a in xs {\n        for b in xs {\n            last = b\n        }\n    }\n    return 0",
            "like len(xs) * len(xs), on items in order",
        ),
    ] {
        let found = on_list(costs, body);
        assert!(found.ends_with(class), "{body}\n{found}");
    }
    let two = "fn f(xs: list<number>, ys: list<number>) -> number\n    costs COSTS\n{\n    let n = 0\n    for x in xs {\n        for y in ys {\n            n = n + 1\n        }\n    }\n    return n\n}";
    assert_eq!(
        costed(&two.replace("COSTS", "len(xs) * len(ys)")),
        ["f keeps len(xs) * len(ys)"]
    );
    let found = costed(&two.replace("COSTS", "len(xs) + len(ys)"));
    assert!(
        found[0].contains("but 8 times len(xs) and len(ys) took")
            && found[0].ends_with("like n * n"),
        "{found:?}"
    );
    let found = costed(&two.replace("COSTS", "len(xs)"));
    assert!(
        found[0].contains("but 8 times len(ys) took") && found[0].ends_with("like len(ys)"),
        "{found:?}"
    );
    let found = costed(
        "fn fib(n: number) -> number\n    costs n\n{\n    if n < 2 {\n        return n\n    }\n    return fib(n - 1) + fib(n - 2)\n}",
    );
    assert!(
        found[0].starts_with("2: fib costs n, but 4 times n took more than"),
        "{found:?}"
    );
}

#[test]
fn a_cost_that_cannot_be_measured_says_why() {
    assert_eq!(
        costed(
            "fn a(xs: list<number>)\n    costs len(xs)\n{\n    print(xs)\n}\nfn b(xs)\n    costs len(xs)\n{\n}\nfn c() -> number\n    costs 1\n{\n    return 1\n}\nfn d(xs: list<number>)\n    requires xs.len() < 50\n    costs len(xs)\n{\n}\nfn e(xs: list<number>)\n    costs len(xs)\n"
        ),
        [
            "a skipped, it uses print",
            "b skipped, parameter 'xs' has no type",
            "c skipped, it has nothing that can grow",
            "d skipped, no call could be measured at four sizes",
        ]
    );
}

#[test]
fn the_costs_of_the_standard_library_hold() {
    let program = crate::lexer::lex_prelude(crate::stdlib::PRELUDE)
        .and_then(|tokens| Parser::new(tokens).parse_program())
        .unwrap();
    let costs = costs_of(&program, &mut Interpreter::new());
    assert!(costs.len() > 20, "{}", costs.len());
    for cost in costs {
        match cost.measured {
            Measured::Kept(_) => {}
            Measured::Broke(error) => panic!("{}", error.message),
            Measured::Skipped(reason) => panic!("{}: {reason}", cost.name),
        }
    }
}

#[test]
fn values_of_types_with_parameters_are_made_from_what_the_type_says() {
    let source = "struct Pair<A, B> {\n    a: A\n    b: B\n}\nenum Option<T> {\n    Some(T)\n    Nothing\n}\nfn f(p: Pair<number, Option<string>>) -> number\n    ensures result < 20\n{\n    return match p.b {\n        Some(text) => p.a + text.len() * 0\n        Nothing => 0\n    }\n}";
    assert_eq!(broken(source).0, "f(Pair { a: 20, b: Option.Some(\"\") })");
    let method = "struct Box<T> {\n    items: list<T>\n\n    fn size(self) -> number\n        ensures result == 0\n    {\n        return self.items.len()\n    }\n}";
    assert_eq!(broken(method).0, "(Box { items: [0] }).size()");
    assert_eq!(
        skipped("struct Box<T> { value: T }\nfn f(b: Box)\n    requires true\n{\n}"),
        "parameter 'b' has the type Box"
    );
}

#[test]
fn a_parameter_named_like_a_global_does_not_stop_the_random_calls() {
    let Outcome::Held(calls) = only(
        "fn half(size: number) -> number\n    requires size > 0\n    ensures result < size\n{\n    return size / 2\n}\nlet size = Process.args().len()",
    ) else {
        panic!("half was not tried");
    };
    assert_eq!(calls, 1000);
}
