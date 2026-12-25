use super::*;
use crate::testing::{boolean, error, run, string};

mod oracle;
mod table;

fn made(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| panic!("{pattern}: {error}"))
}

fn spans(text: &str, slots: &[usize]) -> String {
    let place = |byte: usize| text[..byte].chars().count();
    let spans: Vec<String> = slots
        .chunks(2)
        .map(|slot| match slot[1] {
            NOWHERE => "-".to_string(),
            end => format!("{}:{}", place(slot[0]), place(end)),
        })
        .collect();
    spans.join(" ")
}

fn found(regex: &Regex, text: &str) -> String {
    regex
        .find(text, 0)
        .map_or("none".to_string(), |slots| spans(text, &slots))
}

fn all(regex: &Regex, text: &str) -> Vec<Slots> {
    let mut all = Vec::new();
    regex
        .each(text, |slots| {
            all.push(slots);
            Ok(())
        })
        .unwrap();
    all
}

fn all_within(regex: &Regex, text: &str, patience: usize) -> Vec<Slots> {
    let mut all = Vec::new();
    let mut see = |slots| {
        all.push(slots);
        Ok(())
    };
    regex.each_within(text, patience, &mut see).unwrap();
    all
}

fn swept(regex: &Regex, text: &str) -> Vec<Slots> {
    let mut all = Vec::new();
    let Programs { forward, classes } = &regex.programs;
    let mut see = |slots| {
        all.push(slots);
        Ok(())
    };
    sweep::each(forward, classes, text, 0, &mut see).unwrap();
    all
}

#[test]
fn matches_follow_one_another() {
    let shown = |pattern: &str, text: &str| -> String {
        let regex = made(pattern);
        let all: Vec<String> = all(&regex, text)
            .iter()
            .map(|slots| spans(text, slots))
            .collect();
        all.join(", ")
    };
    assert_eq!(shown("a", "abaca"), "0:1, 2:3, 4:5");
    assert_eq!(shown("aa", "aaaaa"), "0:2, 2:4");
    assert_eq!(shown("a*", "baac"), "0:0, 1:3, 3:3, 4:4");
    assert_eq!(shown("", "éa"), "0:0, 1:1, 2:2");
    assert_eq!(shown("x", "abc"), "");
    assert_eq!(shown("^a", "aaa"), "0:1");
    assert_eq!(shown("(?m)^.", "ab\ncd"), "0:1, 3:4");
    assert_eq!(shown("$", "ab"), "2:2");
    assert_eq!(shown(r"\b", "ab cd"), "0:0, 2:2, 3:3, 5:5");
    assert_eq!(shown(r"\b\w", "ab cd"), "0:1, 3:4");
    assert_eq!(shown(r"\Bb", "abb"), "1:2, 2:3");
    assert_eq!(shown("(a)|b", "ab"), "0:1 0:1, 1:2 -");
}

#[test]
fn the_time_grows_only_with_the_text() {
    let started = std::time::Instant::now();
    let text = "a".repeat(20_000);
    for pattern in [
        "(a*)*b",
        "(a+)+b",
        "(a|a)*b",
        "(a|aa)+$b",
        "(.*)(.*)(.*)(.*)(.*)b",
        "(a?){50}a{50}b",
        "(?:a*)*(?:a*)*b",
        "^(([a-z])+.)+[A-Z]([a-z])+$",
    ] {
        assert_eq!(found(&made(pattern), &text), "none", "{pattern}");
    }
    let seconds = started.elapsed().as_secs();
    assert!(seconds < 60, "took {seconds} seconds");
}

#[test]
fn a_program_finds_replaces_and_splits() {
    let value = |source: &str| run(source).unwrap().unwrap().to_string();
    assert_eq!(
        value(r#"Regex.compile("(\\w)(\\d)?").find("é1")"#),
        r#"Match { text: "é1", start: 0, end: 2, groups: ["é1", "é", "1"], pattern: "(\\w)(\\d)?" }"#
    );
    assert_eq!(
        value(r#"Regex.compile("b+").find_all("ébb b").map(fn(m) { return [m.start, m.end] })"#),
        "[[1, 3], [4, 5]]"
    );
    assert_eq!(value(r#"Regex.compile("x").find_all("abc")"#), "[]");
    assert_eq!(
        value(r#"Regex.compile("(?<a>x)|(?<b>y)").find("y")?.group("a")"#),
        "none"
    );
    assert!(boolean(r#"Regex.compile("a.c").matches("xabcx")"#));
    assert!(!boolean(r#"Regex.compile("a.c").matches("ac")"#));
    for (pattern, text, with, expected) in [
        ("a", "banana", "o", "bonono"),
        ("a", "xyz", "o", "xyz"),
        ("(a)(b)?", "abac", "[$1$2]", "[ab][a]c"),
        ("(a)", "a", "${1}0$0$$1$", "a0a$1$"),
        ("(?<x>a)", "a", "${x}${x}", "aa"),
        ("(a)", "a", "$ 1", "$ 1"),
        ("", "ab", "-", "-a-b-"),
        ("b*", "abc", "-", "-a--c-"),
        ("é", "aéb", "e", "aeb"),
    ] {
        let source = format!(
            "Regex.compile({pattern:?}).replace({text:?}, {:?})",
            with.replace("${", "\u{1}")
        );
        assert_eq!(
            string(&source.replace("\\u{1}", "\\${")),
            expected,
            "{source}"
        );
    }
    assert_eq!(
        string(
            r#"Regex.compile("\\d+").replace_with("é7 + 12", fn(m) { return "<${m.text}@${m.start}>" })"#
        ),
        "é<7@1> + <12@5>"
    );
    for (pattern, text, expected) in [
        (",", "a,b,,c", r#"["a", "b", "", "c"]"#),
        (",", "", r#"[""]"#),
        (",", ",a,", r#"["", "a", ""]"#),
        (" *, *", "a , b,c", r#"["a", "b", "c"]"#),
        ("", "aéb", r#"["a", "é", "b"]"#),
        ("x*", "axbc", r#"["a", "b", "c"]"#),
        ("(,)", "a,b", r#"["a", "b"]"#),
    ] {
        let source = format!("Regex.compile({pattern:?}).split({text:?})");
        assert_eq!(value(&source), expected, "{source}");
    }
}

#[test]
fn an_escaped_text_matches_itself() {
    let every: String = (1..128).map(char::from).chain("é日😀".chars()).collect();
    let escaped = escape(&[Value::str(&every)]).unwrap().to_string();
    for flags in ["", "(?x)"] {
        let regex = made(&format!("{flags}^{escaped}$"));
        assert_eq!(found(&regex, &every), "0:130");
    }
}

#[test]
fn a_pattern_goes_to_a_task_and_back() {
    assert_eq!(
        string(
            r#"let digits = Regex.compile("\\d+")
let out = channel()
spawn(fn(regex: Regex, out: channel) { send(out, regex.find("room 12")) }, digits, out)
let found: any = receive(out)
found.text + found.group("0")"#
        ),
        "1212"
    );
}

#[test]
fn errors_say_what_is_wrong() {
    let literal = error("let a = 1\nlet b = Regex.compile(\"(\")");
    assert_eq!(literal.line, 2);
    assert_eq!(
        literal.message,
        "wrong pattern at character 1, '(': this '(' is never closed, write \\( for the character"
    );
    assert!(matches!(literal.stage, Some(crate::error::Stage::Type)));
    let made = error("let p = \"a\" + \"**\"\nRegex.compile(p)");
    assert_eq!(made.line, 2);
    assert_eq!(
        made.message,
        "wrong pattern at character 3, '*': this repeats a repeat, put the first one in a group: (?:...)"
    );
    for (source, message) in [
        (
            r#"Regex.compile("(a)").replace("a", "$2")"#,
            "the pattern has no group '2'",
        ),
        (
            r#"Regex.compile("(a)").replace("a", "\${x}")"#,
            "the pattern has no group 'x'",
        ),
        (
            r#"Regex.compile("(a)").replace("a", "\${1")"#,
            "'${' is never closed in the replacement '${1'",
        ),
        (
            r#"Regex.compile("(a)").find("a")?.group("x")"#,
            "the pattern has no group 'x'",
        ),
    ] {
        let error = error(source);
        assert_eq!(error.message, message);
        assert_eq!(crate::codes::code(message, "runtime"), Some("K407"));
    }
}

#[test]
fn a_struct_of_the_program_may_be_called_regex() {
    assert_eq!(
        string(
            "struct Regex {\n    fn compile(p: string) -> string {\n        return p\n    }\n}\nRegex.compile(\"(\")"
        ),
        "("
    );
}

#[test]
fn a_sweep_finds_what_one_search_after_another_finds() {
    let mut several = 0;
    for seed in 0..12_000 {
        let mut dice = oracle::Dice::new(seed + 1_000_000);
        let pattern = dice.pattern(4);
        let regex = made(&pattern);
        for longest in [6, 20, 200] {
            let text = dice.text(longest);
            let expected = all_within(&regex, &text, usize::MAX);
            several += usize::from(expected.len() > 1);
            assert_eq!(swept(&regex, &text), expected, "{pattern:?} on {text:?}");
            let turned = all_within(&regex, &text, 0);
            assert_eq!(turned, expected, "{pattern:?} on {text:?}");
        }
    }
    assert!(several > 10_000, "only {several} had several matches");
}

#[test]
fn finding_every_match_takes_steps_in_proportion_to_the_text() {
    let steps = |pattern: &str, text: &str| {
        let regex = made(pattern);
        let before = crate::value::charged();
        let found = all(&regex, text).len();
        (crate::value::charged() - before, found)
    };
    for (pattern, unit) in [
        ("a(.*z)?", "a"),
        ("a(?:.*z)?", "a"),
        ("a.*z|a", "a"),
        ("(a+z)|a", "a"),
        ("(?:[^z]*z)?", "a"),
        ("(?:.*z|)", "ab"),
        ("\\w(\\w*!)?", "é"),
        ("\"(?:[^\"]*\"!)?", "\"a"),
        ("(?s)<(?:.*>)?", "<a\n"),
        ("(?:a.*?z)??a", "a"),
        ("\\b\\w(?:.*\\bz)?", "a "),
        ("(?m)^.(?s:.*z)?", "ab\n"),
        ("[ab]", "a"),
    ] {
        let sizes = [2_000, 4_000, 8_000, 16_000];
        let counts = sizes.map(|size| steps(pattern, &unit.repeat(size / unit.chars().count())));
        for pair in counts.windows(2) {
            let ((fewer, some), (more, many)) = (pair[0], pair[1]);
            assert!(
                some > 100 && many >= some * 19 / 10,
                "{pattern}: {counts:?}"
            );
            assert!(more < fewer * 21 / 10, "{pattern}: {counts:?}");
        }
    }
}
