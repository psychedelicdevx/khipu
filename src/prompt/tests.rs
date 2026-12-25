use super::*;

fn says(session: &mut Session, entry: &str) -> String {
    session.enter(entry).unwrap_or_else(|error| error)
}

#[test]
fn the_last_value_has_a_name_and_a_type() {
    let mut session = Session::new();
    for (entry, said) in [
        ("1 + 2", "= 3"),
        ("_ * 2", "= 6"),
        ("let x = _ + 1", ""),
        ("_", "= 6"),
        ("\"a\"", "= a"),
        ("_.len()", "= 1"),
        (":type _", "number"),
        ("fn(n: number) { return n }", "= <fn anonymous>"),
        ("_(4)", "= 4"),
        ("x", "= 7"),
    ] {
        assert_eq!(says(&mut session, entry), said, "{entry}");
    }
    let wrong = says(&mut session, "_ + \"a\"");
    assert!(wrong.starts_with("error[K3"), "{wrong}");
    assert_eq!(says(&mut session, "_"), "= 7");
}

#[test]
fn the_type_of_an_expression_is_told_without_running_it() {
    let mut session = Session::new();
    says(
        &mut session,
        "struct P {\n    x: number\n}\nlet p = P { x: 1 }",
    );
    for (entry, said) in [
        (":type p", "P"),
        (":type [p.x]", "list<number>"),
        (":type 1 / 0", "number"),
        (":type Http.get(\"x\")", "Response"),
        (
            ":type let q = 1",
            "that is not an expression, so it has no type",
        ),
        (":type", "usage: :type expression"),
    ] {
        assert_eq!(says(&mut session, entry), said, "{entry}");
    }
    assert!(says(&mut session, ":type q").contains("'q' is not defined"));
    assert!(says(&mut session, "q").contains("'q' is not defined"));
}

#[test]
fn an_error_shows_the_line_it_is_about_whenever_that_was_typed() {
    let mut session = Session::new();
    says(&mut session, "let a = 1");
    says(
        &mut session,
        "fn pick(n: number) -> number {\n    return [1, 2][n]\n}",
    );
    let error = says(&mut session, "let b = 2\npick(3)");
    assert!(
        error.contains("--> repl:3\n  |\n3 |     return [1, 2][n]\n"),
        "{error}"
    );
    assert!(
        error.ends_with("in pick(n = 3), called on line 6"),
        "{error}"
    );
    assert!(says(&mut session, "let = 1").contains("7 | let = 1"));
    assert!(says(&mut session, "\"abc").contains("8 | \"abc"));
}

#[test]
fn a_file_is_loaded_and_the_session_saved() {
    let dir = std::env::temp_dir().join(format!("khipu-prompt-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let place = |name: &str| dir.join(name).display().to_string();
    std::fs::write(
        place("a.kp"),
        "fn twice(n: number) -> number {\n    return n * 2\n}\nfn bad() {\n    return [1][2]\n}\n",
    )
    .unwrap();
    std::fs::write(place("b.kp"), "let z = 1\nbad()\n").unwrap();
    let mut session = Session::new();
    says(&mut session, "let one = 1");
    assert_eq!(says(&mut session, &format!(":load {}", place("a.kp"))), "");
    assert_eq!(says(&mut session, "twice( one )"), "= 2");
    says(&mut session, "let four = _ * 2");
    let error = says(&mut session, "bad()");
    assert!(
        error.contains("a.kp:5\n") && error.contains("5 |     return [1][2]"),
        "{error}"
    );
    let error = says(&mut session, &format!(":load {}", place("b.kp")));
    assert!(error.contains("a.kp:5\n"), "{error}");
    let saved = place("c.kp");
    assert_eq!(
        says(&mut session, &format!(":save {saved}")),
        format!("wrote {saved}, without 1 entry that uses _")
    );
    let text = std::fs::read_to_string(&saved).unwrap();
    assert!(
        text.starts_with("let one = 1\nfn twice(n") && text.ends_with("}\ntwice(one)\n"),
        "{text}"
    );
    assert!(says(&mut session, &format!(":save {saved}")).starts_with("could not write "));
    assert!(says(&mut session, ":load nowhere.kp").starts_with("could not read nowhere.kp"));
    says(&mut session, ":reset");
    assert!(says(&mut session, "one").contains("'one' is not defined"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn docs_are_found_for_builtins_methods_and_own_functions() {
    let mut session = Session::new();
    says(
        &mut session,
        "fn half(n: number) -> number\n    requires n > 0\n{\n    return n / 2\n}\nlet xs = [1]",
    );
    assert_eq!(
        says(&mut session, ":doc half"),
        "fn half(n: number) -> number\n    requires n > 0"
    );
    assert_eq!(
        says(&mut session, ":doc keys"),
        "fn keys(value: record) -> list<string>"
    );
    assert!(says(&mut session, ":doc Http.get").starts_with("fn get(url: string"));
    assert!(says(&mut session, ":doc xs.map").starts_with("fn list.map"));
    assert!(says(&mut session, ":doc string.trim").starts_with("fn string.trim(self: string)"));
    assert_eq!(
        says(&mut session, ":doc Http.nope"),
        "there is nothing called 'Http.nope'"
    );
    assert_eq!(
        says(&mut session, ":doc nope"),
        "there is nothing called 'nope'"
    );
    assert_eq!(
        says(&mut session, ":nope"),
        "there is no command ':nope', :help lists them"
    );
    assert!(says(&mut session, ":help").contains(":load file.kp"));
}

#[test]
fn a_long_value_is_cut_and_shown_in_full_when_asked() {
    let mut session = Session::new();
    let short = says(&mut session, "\"é\".repeat(5000)");
    assert!(short.ends_with("é...\n(5000 characters in all, :all shows them)"));
    assert_eq!(short.matches('é').count(), CHARACTERS);
    assert_eq!(says(&mut session, ":all"), "é".repeat(5000));
    let short = says(&mut session, "\"a\\n\".repeat(100)");
    assert_eq!(short.matches("a\n").count(), LINES - 1, "{short}");
    assert!(says(&mut session, ":time 1 + 1").starts_with("= 2\ntook "));
}

#[test]
fn names_fields_commands_and_files_are_completed() {
    let mut session = Session::new();
    says(
        &mut session,
        "struct Point {\n    across: number,\n    down: number,\n    fn sum(self) -> number {\n        return self.across + self.down\n    }\n}\nlet place = Point { across: 1, down: 2 }",
    );
    let gives = |before: &str, names: &[&str]| {
        let (typed, found) = session.complete(before);
        assert_eq!(found, names, "{before}");
        typed
    };
    assert_eq!(gives("print(place.", &["across", "down", "sum"]), 0);
    assert_eq!(gives("let a = 1\nplace.d", &["down"]), 1);
    assert_eq!(gives("pla", &["place"]), 3);
    assert_eq!(gives("Http.pos", &["post", "post_json"]), 3);
    assert_eq!(gives("fn f(quantity) {\n    qu", &["quantity"]), 2);
    assert_eq!(gives(":t", &["time", "type"]), 1);
    assert_eq!(gives(":load Cargo.t", &[]), 7);
    assert_eq!(gives(":load ex", &["examples/", "experiments/"]), 2);
    assert_eq!(gives(":load examples/fizz", &["fizzbuzz.kp"]), 4);
}

#[test]
fn code_is_painted_and_open_brackets_counted() {
    let letters = |text: &str| -> String {
        let (colours, _) = painted(text);
        let letter = |colour: &u8| match *colour {
            COMMENT => 'c',
            TEXT => 's',
            TYPE => 't',
            KEYWORD => 'k',
            NUMBER => 'n',
            _ => '.',
        };
        colours.iter().map(letter).collect()
    };
    for (text, colours) in [
        ("let a = 1.5 // x", "kkk.....nnn.cccc"),
        ("\"a${b + \"c\"}d\" 2.x()", "ss......sss.ss.n...."),
        ("\"a\\\"b\" + P", "ssssss...t"),
        ("\"a\nif", "ss.kk"),
        ("\"a\\\nif", "sss.kk"),
        ("\"${a\nif", "s....kk"),
    ] {
        assert_eq!(letters(text), colours, "{text}");
    }
    for (text, open) in [
        ("fn f() {", 1),
        ("f([{", 3),
        ("f(\"{\")", 0),
        ("f(\"${g({\n", 1),
        ("// {", 0),
        ("}", 0),
    ] {
        assert_eq!(painted(text).1, open, "{text}");
    }
}
