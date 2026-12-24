use crate::testing::{error, run, string};

fn shown(source: &str) -> String {
    run(source).unwrap().unwrap().to_string()
}

#[test]
fn trimming_one_end_leaves_the_other() {
    assert_eq!(string("\" \\n a b \\t\".trim_start()"), "a b \t");
    assert_eq!(string("\" \\n a b \\t\".trim_end()"), " \n a b");
}

#[test]
fn a_prefix_is_taken_off_once_and_counted_in_characters() {
    assert_eq!(string("\"éééa\".strip_prefix(\"é\")"), "ééa");
    assert_eq!(string("\"aéé\".strip_suffix(\"é\")"), "aé");
    assert_eq!(string("\"a\".strip_suffix(\"\")"), "a");
    assert_eq!(string("\"ab\".strip_prefix(\"ab\")"), "");
}

#[test]
fn splitting_with_a_limit() {
    assert_eq!(shown("\"a,b\".split_limit(\",\", 1)"), "[\"a,b\"]");
    assert_eq!(shown("\"a,b\".split_limit(\",\", 9)"), "[\"a\", \"b\"]");
    assert_eq!(shown("\"a,\".split_limit(\",\", 2)"), "[\"a\", \"\"]");
    assert_eq!(shown("\"äbc\".split_limit(\"\", 2)"), "[\"ä\", \"bc\"]");
    assert_eq!(shown("\"\".split_once(\"\")"), "none");
    assert_eq!(shown("\"\".words()"), "[]");
    assert_eq!(
        error("\"a\".split_limit(\",\", 0)").message,
        "split_limit needs a whole number of 1 or more, got 0"
    );
}

#[test]
fn a_part_is_counted_without_overlap() {
    assert_eq!(shown("\"aaaa\".count(\"aa\")"), "2");
    assert_eq!(shown("\"abc\".count(\"\")"), "0");
    assert_eq!(shown("\"ééé\".last_index_of(\"é\")"), "2");
}

#[test]
fn padding_counts_characters() {
    assert_eq!(string("\"é\".pad_start(4, \"ab\")"), "abaé");
    assert_eq!(string("\"é\".pad_end(4, \"ñ\")"), "éñññ");
    assert_eq!(string("\"abc\".center(2, \"-\")"), "abc");
    assert_eq!(string("\"abc\".center(3, \"-\")"), "abc");
    for (call, message) in [
        (
            "pad_start(3, \"\")",
            "pad_start needs a string to fill with, got an empty one",
        ),
        ("center(1.5, \"-\")", "center needs a whole number, got 1.5"),
        (
            "pad_end(9999999999, \"-\")",
            "pad_end would make a string longer than 1 GB",
        ),
    ] {
        assert_eq!(error(&format!("\"a\".{call}")).message, message);
    }
}

#[test]
fn only_first_letters_change() {
    assert_eq!(string("\"élan VITAL\".capitalize()"), "Élan VITAL");
    assert_eq!(string("\"\".capitalize()"), "");
    assert_eq!(
        string("\"don't stop, 2nd NASA\".title()"),
        "Don't Stop, 2nd NASA"
    );
}

#[test]
fn a_character_and_its_number() {
    assert_eq!(string("\"aé😀\".codes().map(from_code).join(\"\")"), "aé😀");
    let past = error("let s = \"ab\"\ns.code_at(2)");
    assert_eq!(
        (past.line, past.message.as_str()),
        (2, "index 2 is out of range, the length is 2")
    );
    for code in ["55296", "1114112", "-1", "1.5"] {
        assert_eq!(
            error(&format!("from_code({code})")).message,
            format!("from_code needs the number of a Unicode character, got {code}")
        );
    }
}

#[test]
fn what_people_see_as_one_character_stays_together() {
    for (text, parts) in [
        ("", 0),
        ("ab", 2),
        ("e\u{301}a", 2),
        ("\r\n\n", 2),
        ("👨‍👩‍👧‍👦👍🏽", 2),
        ("🇵🇪🇽🇰🇩", 3),
        ("한국어", 3),
        ("\u{1112}\u{1161}\u{11ab}", 1),
        ("क्षि", 1),
        ("நி", 1),
        ("a\u{200d}b", 2),
    ] {
        let found = super::graphemes(text);
        assert_eq!(found.len(), parts, "{text:?} {found:?}");
        assert_eq!(found.concat(), text);
    }
    assert_eq!(string("\"ae\u{301}👍🏽\".reversed()"), "👍🏽e\u{301}a");
}

#[test]
fn numbers_inside_text_sort_by_size() {
    let long = "1".repeat(40);
    let longer = "1".repeat(120);
    let sorted = [
        "",
        "0",
        "1",
        "9",
        "10",
        "12345678",
        "123456789",
        &long,
        &longer,
        "a",
        "a0b",
        "a1b",
        "a1c",
        "a02",
        "a2b",
        "a10",
        "b",
    ];
    let keys: Vec<String> = sorted
        .iter()
        .map(|text| {
            super::natural_key(&[crate::value::Value::str(text)])
                .unwrap()
                .to_string()
        })
        .collect();
    assert!(keys.is_sorted(), "{keys:?}");
}

#[test]
fn the_distance_between_strings() {
    for (a, b, edits) in [
        ("", "", 0),
        ("", "abc", 3),
        ("abc", "", 3),
        ("flaw", "lawn", 2),
        ("ñandú", "nandu", 2),
        ("same", "same", 0),
    ] {
        let call = format!("\"{a}\".distance(\"{b}\")");
        assert_eq!(shown(&call), edits.to_string(), "{call}");
    }
    assert_eq!(
        error("\"a\".repeat(10001).distance(\"b\")").message,
        "distance needs strings of at most 10000 characters, got 10001"
    );
}

#[test]
fn wrapping_and_taking_indentation_away() {
    assert_eq!(shown("\"a  b\\n\\nc\".wrap(9)"), "[\"a b\", \"\", \"c\"]");
    assert_eq!(
        shown("\"a éèàùç bb\".wrap(2)"),
        "[\"a\", \"éè\", \"àù\", \"ç\", \"bb\"]"
    );
    assert_eq!(shown("\"abcd e\".wrap(2)"), "[\"ab\", \"cd\", \"e\"]");
    assert_eq!(shown("\"\".wrap(5)"), "[]");
    assert_eq!(
        error("\"a\".wrap(0)").message,
        "wrap needs a whole number of 1 or more, got 0"
    );
    assert_eq!(string("\"\\ta\\n\\t b\\n   \\n\".dedent()"), "a\n b\n\n");
    assert_eq!(string("\"  a\\n\\tb\".dedent()"), "  a\n\tb");
    assert_eq!(string("\"\".dedent()"), "");
}

#[test]
fn a_slug_keeps_letters_and_digits() {
    for (text, slug) in [
        ("  --Hello,   World--  ", "hello-world"),
        ("Don't & won’t", "dont-wont"),
        ("Straße ÆØÅ łódź Đặng", "strasse-aeoa-lodz-dang"),
        ("e\u{301}te\u{301}", "ete"),
        ("Привет, мир", "привет-мир"),
        ("!?", ""),
    ] {
        assert_eq!(string(&format!("\"{text}\".slug()")), slug);
    }
}
