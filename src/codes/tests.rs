use super::*;
use crate::error::Error;

const FRAGMENTS: [&str; 32] = [
    "GET, HEAD, POST, PUT, PATCH, DELETE",
    "Content-Type: multipart/1;rn boundary=\"=_khipu_1\"rnrn",
    "1 sent a line that is not UTF-8",
    "the system sends no datagram that large",
    "it does not exist",
    ", but it returned ",
    "internal server error",
    "permessage-deflate; server_no_context_takeover; client_no_context_takeover",
    "out of time",
    "a map",
    "a set",
    "a string",
    "a number",
    "a bool",
    "never closed",
    "append to",
    "1, use \"${...}\" to put values inside a string",
    "'$1') => depth -= 1,\n            Some('",
    "1 times 1 took more than 1 times the work",
    "1 times 1 took 1 times the work, like 1",
    "the folder to copy to does not exist",
    "make the folder",
    "1 to 1",
    "copy the permissions to",
    "look at",
    "set the permissions of",
    "make a temporary file in",
    "this program is ending",
    "there is no place for '1'",
    "there is no option 11",
    "1 takes no value",
    "1 (1)",
];

fn literal(text: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Some((out, &text[at + 1..])),
            '\\' => match chars.next()?.1 {
                '\n' => {
                    let (more, end) = literal(chars.as_str().trim_start())?;
                    return Some((out + &more, end));
                }
                'u' => return None,
                other => out.push(other),
            },
            '{' if chars.as_str().starts_with('{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.as_str().starts_with('}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                chars.by_ref().find(|(_, c)| *c == '}')?;
                out.push('1');
            }
            c => out.push(c),
        }
    }
    None
}

fn messages(source: &str) -> Vec<String> {
    let source = source.split("#[cfg(test)]\nmod tests").next().unwrap();
    let mut found = Vec::new();
    for opener in [
        "Err(",
        "Error::new(",
        "fail!(",
        "self.fail(",
        "self.error(",
        ".ok_or(",
        ".ok_or_else(",
        ".map_err(",
        "&str =",
        "-> String {",
    ] {
        for (at, _) in source.match_indices(opener) {
            let after = &source[at + opener.len()..];
            let Some(quote) = after.find('"') else {
                continue;
            };
            let between = &after[..quote];
            if between.len() < 90
                && !between.contains([';', '}'])
                && let Some((text, _)) = literal(&after[quote + 1..])
                && text.trim().contains(' ')
                && !text.contains("redis.call")
            {
                found.push(text);
            }
        }
    }
    found
}

#[test]
fn every_message_in_the_source_has_a_code() {
    let mut pending = vec![std::path::PathBuf::from("src")];
    let mut missing = Vec::new();
    let mut seen = 0;
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_str().unwrap();
            if [
                "tests.rs",
                "testing.rs",
                "generics.rs",
                "codes.rs",
                "cli.rs",
                "build.rs",
                "main.rs",
                "prompt.rs",
                "new.rs",
                "web.rs",
                "kernel.rs",
                "wasmgen.rs",
                "property.rs",
                "allow.rs",
                "record.rs",
                "names.rs",
                "edit.rs",
                "mcp.rs",
                "package.rs",
                "watch.rs",
                "lsp.rs",
                "suite.rs",
            ]
            .contains(&name)
                || !name.ends_with(".rs")
            {
                continue;
            }
            let area = path.strip_prefix("src").unwrap().iter().next().unwrap();
            let kind = match area.to_str().unwrap() {
                "lexer.rs" | "parser.rs" | "parser" => SYNTAX,
                "checker.rs" | "checker" => TYPE,
                _ => RUNTIME,
            };
            let before = match name {
                "archive.rs" | "tar.rs" | "zip.rs" => "cannot unpack 1: ",
                "csv.rs" => "invalid CSV: ",
                "ini.rs" => "invalid INI: ",
                "pieces.rs" => "cannot read 1: ",
                "toml.rs" => "invalid TOML: ",
                _ => "",
            };
            for message in messages(&std::fs::read_to_string(&path).unwrap()) {
                seen += 1;
                let known = [&message, &format!("{before}{message}")]
                    .iter()
                    .any(|message| code(message, kind).is_some());
                if !known && !FRAGMENTS.contains(&message.as_str()) {
                    missing.push(format!("{name}: {message}"));
                }
            }
        }
    }
    assert!(seen > 300, "only {seen} messages were found");
    assert!(missing.is_empty(), "no code for:\n{}", missing.join("\n"));
}

#[test]
fn every_code_has_one_section_that_shows_it() {
    let mut codes: Vec<&str> = CODES.iter().map(|(code, ..)| *code).collect();
    codes.sort_unstable();
    codes.dedup();
    let mut explained: Vec<&str> = sections().iter().map(|section| section.code).collect();
    explained.sort_unstable();
    assert_eq!(explained, codes);
    for section in sections() {
        let shown = section.text.contains(&format!("error[{}]: ", section.code));
        let hidden = ["K000", "K109", "K802", "K803", "K903"].contains(&section.code);
        assert_eq!(shown, !hidden, "{}", section.code);
        assert!(section.text.matches("```error").count() <= 1);
    }
}

#[test]
fn a_code_follows_what_went_wrong_and_not_the_words_of_the_program() {
    for (message, kind, expected) in [
        ("'x' should be number, got string", TYPE, Some("K301")),
        ("'x' should be a list, got number", RUNTIME, Some("K402")),
        ("expected ')', got 'x'", SYNTAX, Some("K103")),
        ("expected 1, got 2", RUNTIME, Some("K503")),
        (
            "assertion failed: 'x' is not defined",
            RUNTIME,
            Some("K503"),
        ),
        (
            "f requires a != \"'x' is not defined\" (a = 1)",
            RUNTIME,
            Some("K501"),
        ),
        (
            "this function ensures result > 0, but it returned 0",
            RUNTIME,
            Some("K502"),
        ),
        (
            "f costs len(xs), but 8 times len(xs) took 63 times the work, like len(xs) * len(xs)",
            RUNTIME,
            Some("K505"),
        ),
        (
            "in a spawned task: index 2 is out of range, the length is 2",
            RUNTIME,
            Some("K401"),
        ),
        (
            "/p/khipu.json is not valid JSON: expected value",
            RUNTIME,
            Some("K704"),
        ),
        ("/p/shapes has no main.kp", RUNTIME, Some("K704")),
        ("shapes.kp has no 'area'", RUNTIME, Some("K703")),
        ("out of time", RUNTIME, None),
    ] {
        assert_eq!(code(message, kind), expected, "{message}");
    }
}

fn first_error(source: &str) -> Option<Error> {
    crate::parser::Parser::parse(source)
        .and_then(|program| crate::interpreter::Interpreter::new().run(&program))
        .err()
}

#[test]
fn an_edit_takes_the_error_away() {
    for (source, fixed) in [
        (
            "if true {\n    total = total\n}",
            "if true {\n    let total = total\n}",
        ),
        (
            "struct A { n: number }\nfn f(a: A?) -> any {\n    return a.n\n}",
            "struct A { n: number }\nfn f(a: A?) -> any {\n    return a?.n\n}",
        ),
        (
            "struct A {\n    n: number,\n    fn make(n: number) -> A { return A { n: n } }\n}\nlet é = A { n: 1 }\nprint(é.make(2))",
            "struct A {\n    n: number,\n    fn make(n: number) -> A { return A { n: n } }\n}\nlet é = A { n: 1 }\nprint(A.make(2))",
        ),
        (
            "let r = { a: 1 }\nfor k in r { let x = k }",
            "let r = { a: 1 }\nfor k in keys(r) { let x = k }",
        ),
        (
            "enum S {\n    Rect(number, number)\n}\nlet s = S.Rect",
            "enum S {\n    Rect(number, number)\n}\nlet s = S.Rect(?, ?)",
        ),
    ] {
        let error = first_error(source).unwrap();
        let mut lines: Vec<Vec<char>> = source.lines().map(|line| line.chars().collect()).collect();
        let line = &mut lines[error.line - 1];
        let text: String = line.iter().collect();
        let edit = edit(&error.message, &text).unwrap_or_else(|| panic!("{}", error.message));
        let at = edit["column"].as_u64().unwrap() as usize - 1;
        let width = edit["width"].as_u64().unwrap() as usize;
        line.splice(at..at + width, edit["text"].as_str().unwrap().chars());
        let edited: Vec<String> = lines.iter().map(|line| line.iter().collect()).collect();
        assert_eq!(edited.join("\n"), fixed);
        assert_ne!(
            first_error(fixed).map(|error| error.message),
            Some(error.message)
        );
    }
}

#[test]
fn no_edit_is_given_when_the_place_is_not_certain() {
    for (message, line) in [
        (
            "cannot read field 'n' of a value that might be none, use '?.n'",
            "print(a.n + b.n)",
        ),
        (
            "'x' is not defined, use 'let x = ...' first",
            "if a { x = 1 }",
        ),
        (
            "A.make has no 'self', call it as A.make(...)",
            "f(1).make(2)",
        ),
        ("'x' is not defined", "print(x)"),
    ] {
        assert!(edit(message, line).is_none(), "{line}");
    }
}
