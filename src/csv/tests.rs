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

#[test]
fn a_file_is_read_in_pieces_and_gives_what_the_text_gives() {
    let mut text = String::from("\u{feff}id,note\r\n");
    for n in 0..20_000 {
        writeln!(text, "{n},\"é {n}\nline \"\"two\"\"\"\r").unwrap();
    }
    let path = file("pieces", &text);
    let path = path.display();
    assert!(boolean(&format!(
        "let rows = []
let records = []
Csv.each(\"{path}\", \",\", fn(row: list<string>) {{ push(rows, row) }})
Csv.each_record(\"{path}\", \",\", fn(row: record) {{ push(records, row) }})
let text = File.read(\"{path}\")
rows == Csv.parse(text, \",\") && records == Csv.parse_records(text, \",\") && records.len() == 20000"
    )));
    std::fs::remove_file(path.to_string()).unwrap();
}

#[test]
fn a_row_longer_than_a_piece_is_read_whole() {
    let path = file("long", &format!("a,\"{}\"\nb,c", "x\n".repeat(100_000)));
    let path = path.display();
    assert!(boolean(&format!(
        "let sizes = []
Csv.each(\"{path}\", \",\", fn(row: list<string>) {{ push(sizes, row[1].len()) }})
sizes == [200000, 1]"
    )));
    std::fs::remove_file(path.to_string()).unwrap();
}

#[test]
fn a_broken_file_is_named_with_its_line() {
    let lines = "1,2\n".repeat(50_000);
    for (name, text, what) in [
        (
            "short",
            format!("a,b\n{lines}3\n"),
            "invalid CSV: 1 field where the header has 2 at line 50002, field 2",
        ),
        (
            "open",
            format!("a,b\n{lines}3,\"4\n"),
            "invalid CSV: a quote that is never closed at line 50002, field 2",
        ),
        (
            "endless",
            format!("a,b\n\"{}", "x".repeat(17 << 20)),
            "the row at line 2 is longer than 16 MB",
        ),
    ] {
        let path = file(name, &text);
        let path = path.display();
        let message = error(&format!(
            "Csv.each_record(\"{path}\", \",\", fn(row: record) {{}})"
        ))
        .message;
        assert_eq!(message, format!("cannot read {path}: {what}"));
        std::fs::remove_file(path.to_string()).unwrap();
    }
    let path = file("latin", "");
    std::fs::write(&path, b"a\nb\xe9\n").unwrap();
    let path = path.display();
    assert_eq!(
        error(&format!(
            "Csv.each(\"{path}\", \",\", fn(row: list<string>) {{}})"
        ))
        .message,
        format!("cannot read {path}: line 2 is not UTF-8 text")
    );
    std::fs::remove_file(path.to_string()).unwrap();
}

#[test]
fn what_is_written_reads_back() {
    assert_eq!(
        string(
            "Csv.stringify([[\"a\", 1.5, true, none], [\"x;y\", \"q\\\"\", \"l\\n\", \"\"], [\"\"]], \";\")"
        ),
        "a;1.5;true;\r\n\"x;y\";\"q\"\"\";\"l\n\";\r\n\"\"\r\n"
    );
    assert!(boolean(
        "let rows = [[\"a\", \"b,c\"], [\"d\\\"\", \"e\\nf\"], [\"\"], [\"\", \"\"]]
Csv.parse(Csv.stringify(rows, \",\"), \",\") == rows"
    ));
}

#[test]
fn records_are_written_under_one_header() {
    let shape = "struct Item {\n    name: string,\n    price: number,\n}\n";
    assert_eq!(
        string(&format!(
            "{shape}Csv.stringify_records([{{ name: \"tea\", price: 2 }}, {{ price: 3, name: \"cake\" }}, Item {{ name: \"pie\", price: 4 }}], \",\")"
        )),
        "name,price\r\ntea,2\r\ncake,3\r\npie,4\r\n"
    );
    assert_eq!(string("Csv.stringify_records([], \",\")"), "");
    for (rows, message) in [
        (
            "stringify_records([{ a: 1 }, { b: 1 }], \",\")",
            "Csv needs the same fields in each record, got b in row 2 after a",
        ),
        (
            "stringify_records([{ a: 1 }, { a: 1, b: 1 }], \",\")",
            "Csv needs the same fields in each record, got a, b in row 2 after a",
        ),
        (
            "stringify_records([1], \",\")",
            "Csv needs a record for each row, got number as row 1",
        ),
        (
            "stringify([[1, [2]]], \",\")",
            "a list cannot be written as a CSV field, in row 1, field 2",
        ),
    ] {
        let error = error(&format!("\nCsv.{rows}"));
        assert_eq!((error.line, error.message.as_str()), (2, message));
        assert!(crate::codes::code(message, "runtime").is_some());
    }
}
