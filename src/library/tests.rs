use super::*;
use crate::checker::Checker;
use crate::testing::{run, string};

fn whole() -> Block {
    Parser::new(lex_prelude(PRELUDE).unwrap())
        .parse_program()
        .unwrap()
}

fn needed(source: &str) -> Vec<&'static str> {
    let mut loaded = Loaded::default();
    loaded.needed(&Parser::parse(source).unwrap());
    let mut names: Vec<_> = loaded.0.iter().map(|&at| ITEMS.list[at].name).collect();
    names.sort_unstable();
    names
}

#[test]
fn the_pieces_are_the_library() {
    let whole: Vec<String> = whole()
        .iter()
        .filter(|(_, stmt)| !matches!(stmt, Stmt::Test(..)))
        .map(|stmt| format!("{stmt:?}"))
        .collect();
    let pieces: Vec<String> = Loaded::default()
        .rest()
        .iter()
        .map(|stmt| format!("{stmt:?}"))
        .collect();
    assert_eq!(pieces, whole);
    assert_eq!(pieces.len(), ITEMS.list.len());
}

#[test]
fn the_library_checks_and_its_signatures_say_its_types() {
    let mut checker = Checker::with_library();
    let described = |checker: &Checker| {
        let mut all: Vec<String> = checker
            .globals()
            .map(|(name, ty)| format!("{name}: {ty} {:?}", checker.members(ty)))
            .collect();
        all.sort();
        all
    };
    let signatures = described(&checker);
    let checked = checker.check(&whole());
    assert!(checked.is_ok(), "{checked:?} {:?}", checker.more);
    assert_eq!(described(&checker), signatures);
}

#[test]
fn every_example_of_the_library_holds() {
    let (tests, setup): (Vec<_>, Vec<_>) = whole()
        .into_iter()
        .partition(|(_, stmt)| matches!(stmt, Stmt::Test(..)));
    let mut interpreter = crate::interpreter::Interpreter::new();
    interpreter.run(&setup).unwrap();
    assert!(tests.len() > 200, "{}", tests.len());
    for (line, stmt) in tests {
        if let Stmt::Test(test, body) = stmt {
            let ran = interpreter.run(&body);
            assert!(
                ran.is_ok(),
                "line {line}, {}: {:?}",
                test.title(),
                ran.err()
            );
        }
    }
}

#[test]
fn every_piece_brings_what_it_names() {
    for (index, item) in ITEMS.list.iter().enumerate() {
        let library = Library::new();
        assert!(library.find(item.name).is_some(), "{}", item.name);
        let globals = library.globals.borrow();
        for (name, value) in globals.names.iter().zip(&globals.values) {
            assert!(value.is_some(), "{} needs {name}", item.name);
        }
        let checked = Checker::new().check(&ITEMS.parsed(index).0);
        assert!(checked.is_ok(), "{}: {checked:?}", item.name);
    }
}

#[test]
fn a_program_brings_only_what_it_names() {
    assert!(needed("let a = 1\nprint(a)").is_empty());
    assert_eq!(needed("print([1].sorted())"), ["list#sorted"]);
    assert_eq!(needed("fn f(r: list<Route>?) {}"), ["Route"]);
    assert_eq!(needed("let input = 1"), ["input"]);
    assert_eq!(needed("let a = 1\n?").len(), ITEMS.list.len());
}

#[test]
fn a_shadowed_name_stays_shadowed_when_more_of_the_library_is_needed() {
    let mut interpreter = crate::interpreter::Interpreter::new();
    let mut line = |source: &str| interpreter.run(&Parser::parse(source).unwrap()).unwrap();
    line("fn match_path(pattern: number) -> number { return pattern }");
    line("let router = Http.router([], none)");
    assert_eq!(line("match_path(7)").unwrap().to_string(), "7");
    line("fn len(x: any) -> number { return 99 }");
    assert_eq!(line("[1].is_empty()").unwrap().to_string(), "false");
    assert_eq!(line("[1].len()").unwrap().to_string(), "1");
    assert_eq!(line("len([1])").unwrap().to_string(), "99");
}

#[test]
fn the_names_that_fit_a_hole_come_from_the_whole_library() {
    let mut checker = Checker::new();
    checker
        .check(&Parser::parse("let r: fn(string) -> string? = ?").unwrap())
        .unwrap();
    let names: Vec<_> = checker.holes[0]
        .names
        .iter()
        .map(|(name, _)| name)
        .collect();
    assert!(names.contains(&&"input".to_string()), "{names:?}");
}

#[test]
fn a_task_reaches_methods() {
    assert!(run("fn work(c: channel) { send(c, \"b,a\".split(\",\").sorted().join(\"-\")) }\nlet c = channel()\nspawn(work, c)\nassert_eq(receive(c), \"a-b\")").is_ok());
}

#[test]
fn a_program_that_takes_a_name_of_the_library_does_not_change_the_library() {
    let used = "fn answers() -> string {\n    let xs = [3, 1, 2]\n    let made = [xs.map(fn(x) { return x * 2 }), xs.filter(fn(x) { return x > 1 }), xs.sorted(), xs.reversed(), xs.sum(), xs.len(), xs.contains(2), xs.is_empty(), xs.slice(0, 2)]\n    let text = [\"a-b\".split(\"-\"), \"abc\".index_of(\"c\"), \" a \".trim(), \"ab\".upper(), \"ab\".repeat(2), \"abc\".slice(1, 2), \"héllo\".len()]\n    let numbers = [(2.5).floor(), (-2).abs(), (3).max(4), Math.floor(2.5), Json.stringify(Json.parse(\"[1, 2]\"))]\n    return \"${made} ${text} ${numbers}\"\n}\n";
    let expected = string(&format!("{used}answers()"));
    let items = ITEMS.list.iter().map(|item| item.name);
    let names = natives().map(|native| native.name).chain(items);
    for name in names.filter(|name| !name.contains('#')) {
        if ["Math", "Json"].contains(&name) {
            continue;
        }
        for take in [format!("fn {name}() {{\n}}\n"), format!("let {name} = 1\n")] {
            assert_eq!(
                string(&format!("{take}{used}answers()")),
                expected,
                "{take}"
            );
            let mut interpreter = crate::interpreter::Interpreter::new();
            let mut line = |source: &str| interpreter.run(&Parser::parse(source).unwrap()).unwrap();
            line(&take);
            line(used);
            assert_eq!(line("answers()").unwrap().to_string(), expected, "{take}");
        }
    }
}

#[test]
fn a_program_has_its_own_function_and_the_library_has_the_other() {
    let own = "fn len(xs: list<number>) -> number {\n    return 2\n}\nfn total(xs: list<number>) -> number {\n    let t = 0\n    for i in range(len(xs)) {\n        t = t + xs[i]\n    }\n    return t\n}\n";
    assert_eq!(
        string(&format!(
            "{own}let c = channel()\nfn work() {{\n    send(c, \"${{total([1, 2, 3])}} ${{[1, 2, 3].len()}}\")\n}}\nspawn(work)\nfor i in range(3000) {{\n    total([1, 2, 3])\n}}\n\"${{total([1, 2, 3])}} ${{[1, 2, 3].len()}} ${{receive(c)}}\""
        )),
        "3 3 3 3"
    );
    assert_eq!(
        string(
            "let before = len([1, 2])\nfn len(xs: any) -> number {\n    return 9\n}\n\"${before} ${len([1, 2])}\""
        ),
        "2 9"
    );
}
