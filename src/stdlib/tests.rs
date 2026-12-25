use crate::testing::{boolean, error, number, string};
use crate::value::Value;

#[test]
fn write_bytes_names_the_wrong_value_exactly() {
    assert_eq!(
        super::write_bytes(&[Value::str("x"), Value::str("text")]).unwrap_err(),
        "File.write_bytes needs bytes, got string"
    );
}

#[test]
fn unknown_math_functions_are_named_exactly() {
    assert_eq!(
        super::math(&[Value::str("nope"), Value::Number(1.0)]).unwrap_err(),
        "unknown math function 'nope'"
    );
}

#[test]
fn native_checks_name_what_is_needed_and_what_was_given() {
    let wrong = Value::Number(1.0);
    assert_eq!(
        super::whole(&Value::Number(0.5), "slice").unwrap_err(),
        "slice needs a whole number, got 0.5"
    );
    assert_eq!(
        super::items(&wrong, "join").map(|_| ()).unwrap_err(),
        "join needs a list, got number"
    );
    assert_eq!(
        super::pop(std::slice::from_ref(&wrong)).unwrap_err(),
        "pop needs a list, got number"
    );
    assert_eq!(
        super::bytes_text(std::slice::from_ref(&wrong)).unwrap_err(),
        "to_string needs bytes, got number"
    );
    assert_eq!(
        super::bytes_from(&[wrong]).unwrap_err(),
        "bytes needs a list of numbers, got number"
    );
}

#[test]
fn has_a_standard_library() {
    assert_eq!(
        string(
            "\"  a,b ,c \".trim().split(\",\").map(fn(s: string) -> string { return s.trim().upper() }).join(\"\")"
        ),
        "ABC"
    );
    assert_eq!(
        number(
            "[3, 1, 2].sorted().reversed()[0] + [4, 5].sum() + [1, 2, 3].reduce(0, fn(a: number, n: number) -> number { return a + n })"
        ),
        18.0
    );
    assert_eq!(
        number("[1, 2, 3, 4].filter(fn(n: number) -> bool { return n % 2 == 0 }).len()"),
        2.0
    );
    assert_eq!(
        string(
            "[\"bb\", \"a\", \"ccc\"].sort_by(fn(s: string) -> any { return s.len() }).join(\" \")"
        ),
        "a bb ccc"
    );
    assert_eq!(
        number("(2).pow(8) + (9.7).floor() + Math.sqrt(9) + (-1).abs()"),
        269.0
    );
    assert_eq!(number("\"khipu\".index_of(\"pu\") ?? -1"), 3.0);
    assert_eq!(number("\"x\".to_number() ?? -1"), -1.0);
    assert_eq!(string("\"khipu\".slice(-3, 5)"), "ipu");
    assert!(boolean(
        "[1, 2].any(fn(n: number) -> bool { return n > 1 }) && ![1, 2].all(fn(n: number) -> bool { return n > 1 })"
    ));
    assert_eq!(
        number(
            "let xs = [1, 2]\nxs.push(3)\nxs.insert(0, 0)\nxs.remove(1) + xs.len() + (xs.pop() ?? 0)"
        ),
        7.0
    );
    assert_eq!(
        string("let none_yet: list<number> = []\nnone_yet.sum().to_string()"),
        "0"
    );
    assert_eq!(
        error("[\"a\"].sum()").message,
        "list.sum needs a list<number>, got list<string>"
    );
    assert_eq!(
        error("\"a\".upper(1)").message,
        "string.upper expects 0 arguments, got 1"
    );
    assert_eq!(
        error("\"a\".shout()").message,
        "string has no method 'shout'"
    );
    assert_eq!(
        error("[1].remove(5)").message,
        "remove index 5 is outside a list of length 1"
    );
    assert_eq!(
        error("(-1).sqrt()").message,
        "sqrt needs a number of 0 or more, got -1"
    );

    let folder = std::env::temp_dir().join(format!("khipu-files-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("notes.txt").display().to_string();
    let source = format!(
        "File.write(\"{path}\", \"a\\nb\\n\")\nFile.append(\"{path}\", \"c\")\nlet seen = File.lines(\"{path}\").join(\"\") + File.list(\"{}\").join(\",\")\nFile.delete(\"{path}\")\nif File.exists(\"{path}\") {{\n    seen = \"left behind\"\n}}\nseen",
        folder.display()
    );
    assert_eq!(string(&source), "abcnotes.txt");
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(
        error("File.read(\"/no/such/khipu/file\")").message,
        "cannot read /no/such/khipu/file: it does not exist"
    );
}

#[test]
fn bytes_index_build_from_lists_and_go_to_files() {
    assert_eq!(
        number("let b = bytes([0, 7, 255])\nb[0] + b[1] + b[2]"),
        262.0
    );
    assert_eq!(number("\"h\u{e9}\".to_bytes()[1]"), 195.0);
    assert!(boolean("bytes([104, 105]).to_string() == \"hi\""));
    assert!(boolean("len(bytes([])) == 0"));
    assert_eq!(
        error("let b = bytes([1, 2])\nb[2]").message,
        "index 2 is out of range, the length is 2"
    );
    assert_eq!(
        error("let b = bytes([1, 2])\nb[0.5]").message,
        "index must be a whole number, got 0.5"
    );
    assert_eq!(
        error("let b = bytes([1])\nb[\"x\"]").message,
        "index must be a number, got string"
    );
    let wide = error("let n = 256\nbytes([1, n])");
    assert_eq!(
        (wide.line, wide.message.as_str()),
        (
            2,
            "bytes needs whole numbers from 0 to 255, got 256 at index 1"
        )
    );
    assert_eq!(
        error("let x: any = [1.5]\nbytes(x)").message,
        "bytes needs whole numbers from 0 to 255, got 1.5 at index 0"
    );
    assert_eq!(
        error("let x: any = [\"a\"]\nbytes(x)").message,
        "bytes needs whole numbers from 0 to 255, got \"a\" at index 0"
    );
    assert_eq!(
        error("let x: any = -1\nbytes([x])").message,
        "bytes needs whole numbers from 0 to 255, got -1 at index 0"
    );
    let path = std::env::temp_dir().join(format!("khipu-bytes-{}.bin", std::process::id()));
    let source = format!(
        "let all = []\nfor n in range(256) {{\n    push(all, n)\n}}\nFile.write_bytes(\"{0}\", bytes(all))\nlet back = File.read_bytes(\"{0}\")\nlen(back) == 256 && back[200] == 200 && back == bytes(all)",
        path.display()
    );
    assert!(boolean(&source));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        (0..=255).collect::<Vec<u8>>()
    );
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        error("File.write_bytes(\"x\", \"text\")").message,
        "argument 2 of 'File.write_bytes' should be bytes, got string"
    );
}

#[test]
fn optional_struct_fields_may_be_left_out() {
    let shape = "struct Note {\n    text: string,\n    tag: string?,\n}\n";
    assert!(boolean(&format!(
        "{shape}let n = Note {{ text: \"a\" }}\nn.tag == none && Note {{ text: \"a\", tag: \"b\" }}.tag == \"b\""
    )));
    assert_eq!(
        error(&format!("{shape}Note {{ tag: \"b\" }}")).message,
        "Note is missing field 'text'"
    );
    assert!(boolean(
        "let r = Response { status: 200, body: \"x\", headers: {} }\nr.bytes == none"
    ));
}

#[test]
fn bytes_hold_binary_data_and_convert_to_and_from_strings() {
    assert_eq!(number("\"héllo\".to_bytes().len()"), 6.0);
    assert_eq!(
        string("\"héllo\".to_bytes().slice(0, 3).to_string() ?? \"bad\""),
        "hé"
    );
    assert!(boolean("\"é\".to_bytes().slice(0, 1).to_string() == none"));
    assert_eq!(number("\"abcdef\".to_bytes().slice(-2, 100).len()"), 2.0);
    assert!(boolean("\"ab\".to_bytes() == \"ab\".to_bytes()"));
    assert!(boolean("\"ab\".to_bytes() != \"ba\".to_bytes()"));
    assert_eq!(string("\"${\"abc\".to_bytes()}\""), "<3 bytes>");
    assert_eq!(number("let b: bytes = \"xyz\".to_bytes()\nlen(b)"), 3.0);
    assert_eq!(
        number("let c = channel()\nsend(c, \"ab\".to_bytes())\nlen(receive(c))"),
        2.0
    );
    assert_eq!(
        error("let b: bytes = \"x\"").message,
        "'b' should be bytes, got string"
    );
    assert_eq!(
        error("\"x\".to_bytes() + \"y\"").message,
        "cannot use '+' on bytes and string, use \"${...}\" to put values inside a string"
    );
}

#[test]
fn a_built_in_charges_for_its_arguments_and_its_result() {
    let text = |text: &str| Value::str(text);
    let n = Value::Number;
    let words = || Value::list(vec![text("b"), text("é"), text("a")]);
    let widened = || {
        let mut numbers = crate::value::List::from_values(vec![n(2.0), n(-0.0), n(1.5)]);
        numbers.push(text("x"));
        numbers.pop();
        Value::from_list(numbers)
    };
    let hello = || text("héllo");
    let ranges = vec![Value::range(0, 2), Value::range(5, 6)];
    let half = "slice needs a whole number, got 0.5";
    let calls: [(crate::value::NativeFn, Vec<Value>, &str, u64); 15] = [
        (super::starts_with, vec![hello(), text("h")], "true", 7),
        (super::upper, vec![text("aß")], "\"ASS\"", 6),
        (
            super::replace,
            vec![text("aaa"), text("aa"), text("b")],
            "\"ba\"",
            8,
        ),
        (
            super::replace,
            vec![text("aé"), text(""), text("b")],
            "\"aé\"",
            4,
        ),
        (super::slice, vec![hello(), n(1.0), n(3.0)], "\"él\"", 3),
        (super::slice, vec![hello(), n(-2.0), n(99.0)], "\"lo\"", 8),
        (super::slice, vec![hello(), n(9.0), n(1.0)], "\"\"", 0),
        (super::slice, vec![hello(), n(0.5), n(1.0)], half, 0),
        (super::contains, vec![words(), text("é")], "true", 5),
        (super::index_of, vec![text("aéb"), text("b")], "2", 1),
        (super::join, vec![words(), text("é")], "\"béééa\"", 13),
        (super::sum, vec![widened()], "3.5", 3),
        (super::reversed, vec![widened()], "[1.5, -0, 2]", 6),
        (super::slice, vec![widened(), n(1.0), n(2.0)], "[-0]", 4),
        (super::concat, ranges, "[0, 1, 5]", 6),
    ];
    for (function, args, expected, charge) in calls {
        let before = crate::value::charged();
        let shown = function(&args).map_or_else(|error| error, |value| format!("{value:?}"));
        let work = crate::value::charged() - before;
        assert_eq!((shown.as_str(), work), (expected, charge));
    }
}

#[test]
fn text_is_indexed_by_character() {
    assert_eq!(string("\"aé🧶b\"[2]"), "🧶");
    assert_eq!(string("\"aé🧶b\"[3]"), "b");
    assert_eq!(
        error("\"aé🧶b\"[4]").message,
        "index 4 is out of range, the length is 4"
    );
    assert_eq!(
        error("\"é\"[1.5]").message,
        "index must be a whole number, got 1.5"
    );
    assert_eq!(
        string("let xs: list<any> = [1]\nxs.push(xs)\nxs.join(\"-\")"),
        "1-[1, ...]"
    );
}

fn escaped_by_replace(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn escaped(text: &Value) -> Value {
    super::escape_html(std::slice::from_ref(text)).unwrap()
}

#[test]
fn html_is_escaped_at_every_position_between_characters_of_every_length() {
    let letters = ["&", "<", ">", "\"", "'", "a", ";", "é", "€", "🧶"];
    let mut texts = vec![String::new()];
    let mut from = 0;
    for _ in 0..4 {
        let until = texts.len();
        for at in from..until {
            for letter in letters {
                texts.push(format!("{}{letter}", texts[at]));
            }
        }
        from = until;
    }
    assert_eq!(texts.len(), 11111);
    for text in texts {
        assert_eq!(
            escaped(&Value::str(&text)).to_string(),
            escaped_by_replace(&text)
        );
    }
    for (letter, entity) in [
        ("&", "&amp;"),
        ("<", "&lt;"),
        (">", "&gt;"),
        ("\"", "&quot;"),
        ("'", "&#39;"),
    ] {
        for filler in ["a", "é", "€", "🧶"] {
            for at in 0..70 {
                let (before, after) = (filler.repeat(at), filler.repeat(69 - at));
                let given = escaped(&Value::str(&format!("{before}{letter}{after}")));
                assert_eq!(given.to_string(), format!("{before}{entity}{after}"));
            }
        }
    }
}

#[test]
fn html_is_escaped_as_five_replaces_would_in_random_texts() {
    let mut state: u64 = 58;
    let mut next = |below: u64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) % below
    };
    for _ in 0..100_000 {
        let special = next(12);
        let text: String = (0..next(40))
            .map(|_| match next(12) {
                kind if kind < special => ['&', '<', '>', '"', '\''][next(5) as usize],
                11 => char::from_u32(next(0x11_0000) as u32).unwrap_or('\u{fffd}'),
                _ => char::from(next(128) as u8),
            })
            .collect();
        let given = Value::str(&text);
        let escaped = escaped(&given);
        assert_eq!(escaped.to_string(), escaped_by_replace(&text));
        if !text.contains(['&', '<', '>', '"', '\'']) {
            let (Value::Str(given), Value::Str(escaped)) = (&given, &escaped) else {
                panic!("not text");
            };
            assert!(std::rc::Rc::ptr_eq(given, escaped));
        }
    }
}

#[test]
fn escaping_something_else_than_text_is_an_error() {
    let error = error("let x: any = 5\nHtml.escape(x)");
    assert_eq!(
        (error.message.as_str(), error.line),
        ("escape needs a string, got number", 2)
    );
}

#[test]
fn text_that_does_not_change_is_not_copied() {
    let same = |function: crate::value::NativeFn, args: &[Value]| {
        let (Value::Str(given), Value::Str(back)) = (&args[0], function(args).unwrap()) else {
            panic!("not text");
        };
        std::rc::Rc::ptr_eq(given, &back)
    };
    let text = Value::str("é b");
    assert!(same(super::trim, std::slice::from_ref(&text)));
    assert!(same(
        super::replace,
        &[text.clone(), Value::str("c"), Value::str("")]
    ));
    assert!(same(
        super::replace,
        &[text.clone(), Value::str(""), Value::str("c")]
    ));
    assert!(!same(
        super::replace,
        &[text, Value::str("b"), Value::str("b")]
    ));
    assert!(!same(super::trim, &[Value::str("é ")]));
    assert_eq!(
        string(
            "let a = \"b\"\nlet b = a.trim()\na = a + \"c\"\nb = b.replace(\"x\", \"y\") + \"d\"\na + b"
        ),
        "bcbd"
    );
}

#[test]
fn a_broken_contract_shows_the_start_of_a_long_value() {
    let numbers = "0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 1...";
    let first =
        "fn first(xs: list<number>) -> number\n    requires len(xs) < 5\n{\n    return xs[0]\n}\n";
    assert_eq!(
        error(&format!("{first}first(range(100000))")).message,
        format!("first requires len(xs) < 5 (xs = [{numbers})")
    );
    let all = "fn all(n: number) -> list<number>\n    ensures len(result) < 5\n{\n    return range(n)\n}\n";
    let message = error(&format!("{all}all(100000)")).message;
    assert!(
        message.ends_with(&format!("but it returned [{numbers}")),
        "{message}"
    );
}
