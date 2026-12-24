use std::fmt::Write;

use crate::testing::{boolean, error, string};

fn rows(text: &str, separator: &str) -> String {
    let bytes: Vec<String> = text.bytes().map(|byte| byte.to_string()).collect();
    string(&format!(
        "\"${{Csv.parse(bytes([{}]).to_string() ?? \"\", \"{separator}\")}}\"",
        bytes.join(", ")
    ))
}

fn file(name: &str, text: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("khipu-csv-{}-{name}", std::process::id()));
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn rows_are_read_as_rfc_4180_writes_them() {
    for (text, shown) in [
        ("", "[]"),
        ("a,b\nc,d", r#"[["a", "b"], ["c", "d"]]"#),
        ("a,b\r\nc,d\r\n", r#"[["a", "b"], ["c", "d"]]"#),
        ("\"a,b\",\"c \"\"d\"\"\"", r#"[["a,b", "c \"d\""]]"#),
        ("\"a\nb\",c\nd,e", r#"[["a\nb", "c"], ["d", "e"]]"#),
        (",\n", r#"[["", ""]]"#),
        ("a,", r#"[["a", ""]]"#),
        ("a\n\n\r\nb\n", r#"[["a"], ["b"]]"#),
        ("\"\"\n", r#"[[""]]"#),
        (" a , b ", r#"[[" a ", " b "]]"#),
        ("\u{feff}é,ü", r#"[["é", "ü"]]"#),
        ("a\r", r#"[["a"]]"#),
        ("\"a\"\r", r#"[["a"]]"#),
        ("a,b,c\nd", r#"[["a", "b", "c"], ["d"]]"#),
    ] {
        assert_eq!(rows(text, ","), shown, "{text:?}");
    }
    assert_eq!(rows("a;b,c\n", ";"), r#"[["a", "b,c"]]"#);
    assert_eq!(rows("a\tb", "\\t"), r#"[["a", "b"]]"#);
}

#[test]
fn a_header_names_the_fields_of_the_records_below_it() {
    assert!(boolean(
        "let rows = Csv.parse_records(\"name,price\\ntea,2\\n\\ncake,3\", \",\")
rows.len() == 2 && rows[1].name == \"cake\" && keys(rows[0]) == [\"name\", \"price\"]"
    ));
    assert!(boolean("Csv.parse_records(\"name,price\", \",\") == []"));
    assert!(boolean("Csv.parse_records(\"\", \",\") == []"));
}

#[test]
fn errors_name_the_line_and_the_field() {
    for (call, message) in [
        (
            "parse(\"a,b\\nc,\\\"d\\ne\", \",\")",
            "invalid CSV: a quote that is never closed at line 2, field 2",
        ),
        (
            "parse(\"a\\n\\\"b\\nc\\\",\\\"d\\\"e\", \",\")",
            "invalid CSV: text after the closing quote at line 3, field 2",
        ),
        (
            "parse(\"a,b\\\"c\", \",\")",
            "invalid CSV: a quote inside a field without quotes at line 1, field 2",
        ),
        (
            "parse_records(\"a,b\\n1,2\\n3\", \",\")",
            "invalid CSV: 1 field where the header has 2 at line 3, field 2",
        ),
        (
            "parse_records(\"a,b\\n1,2,3\", \",\")",
            "invalid CSV: 3 fields where the header has 2 at line 2, field 3",
        ),
        (
            "parse_records(\"a,b,a\", \",\")",
            "invalid CSV: the name \"a\" for the second time at line 1, field 3",
        ),
    ] {
        let error = error(&format!("\nCsv.{call}"));
        assert_eq!((error.line, error.message.as_str()), (2, message));
        assert_eq!(crate::codes::code(message, "runtime"), Some("K406"));
    }
    for wrong in ["", ";;", "\\\"", "\\n", "é"] {
        let message = error(&format!("Csv.parse(\"a\", \"{wrong}\")")).message;
        assert!(
            message.starts_with(
                "'separator' should be one ASCII character other than a quote or a line end, got "
            ),
            "{message}"
        );
    }
}
