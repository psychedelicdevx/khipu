use std::rc::Rc;

use super::{parse, stringify};
use crate::http::{from_json, to_json};
use crate::value::{Instance, List, NATIVES, StructDef, Value, charge, charged};

fn shown(value: &Value) -> String {
    match value {
        Value::Str(text) => format!("{text:?}"),
        Value::List(items) => {
            let items = items.borrow();
            let kind = match &*items {
                List::Values(_) => "values",
                List::Numbers(_) => "numbers",
                List::Bools(_) => "bools",
                List::Range(..) => "range",
            };
            let items: Vec<String> = items.iter().map(|item| shown(&item)).collect();
            format!("{kind}[{}]", items.join(" "))
        }
        Value::Record(record) => {
            let record = record.borrow();
            assert_eq!(record.shape.len(), record.values.len());
            let fields: Vec<String> = record
                .iter()
                .map(|(name, value)| format!("{name:?}:{}", shown(value)))
                .collect();
            format!("{{{}}}", fields.join(" "))
        }
        other => other.to_string(),
    }
}

fn charging<T>(call: impl FnOnce() -> T) -> (T, u64) {
    let before = charged();
    let result = call();
    (result, charged() - before)
}

fn read(text: &str) -> (Result<String, String>, u64) {
    let source = Value::str(text);
    let (value, work) = charging(|| parse(&[source]));
    (value.map(|value| shown(&value)), work)
}

fn read_by_the_tree(text: &str) -> (Result<String, String>, u64) {
    let (value, work) = charging(|| {
        charge(text.len());
        serde_json::from_str(text).map(from_json)
    });
    let value = value
        .map(|value| shown(&value))
        .map_err(|error| format!("invalid JSON: {error}"));
    (value, work)
}

fn written(value: &Value) -> (Result<String, String>, u64) {
    let (text, work) = charging(|| stringify(std::slice::from_ref(value)));
    (text.map(|text| text.to_string()), work)
}

fn written_by_the_tree(value: &Value) -> (Result<String, String>, u64) {
    charging(|| {
        let text = to_json(value)?.to_string();
        charge(text.len());
        Ok(text)
    })
}

fn nested(depth: usize) -> String {
    format!("{}{}", "[".repeat(depth), "]".repeat(depth))
}

#[test]
fn reading_keeps_its_values_and_their_order() {
    for (text, value) in [
        ("null", "none"),
        (" \t\r\n true ", "true"),
        ("0", "0"),
        ("-0", "-0"),
        ("-7", "-7"),
        ("0.1", "0.1"),
        ("1e15", "1000000000000000"),
        ("1E+2", "100"),
        ("999999999999999", "999999999999999"),
        ("9007199254740993", "9007199254740992"),
        ("12345678901234567890", "12345678901234567000"),
        (
            "123456789012345678901234567890",
            "123456789012345680000000000000",
        ),
        ("1e-400", "0"),
        ("[]", "numbers[]"),
        ("[1,2.5]", "numbers[1 2.5]"),
        ("[true,false]", "bools[true false]"),
        ("[1,true]", "values[1 true]"),
        ("{}", "{}"),
        ("{\"b\":1,\"a\":2,\"B\":3}", "{\"B\":3 \"a\":2 \"b\":1}"),
        ("{\"a\":1,\"b\":2,\"a\":3}", "{\"a\":3 \"b\":2}"),
        ("{\"\\u0061\":1,\"a\":2}", "{\"a\":2}"),
        (
            r#"[{"\u0061":1},{"a":1},{"\\u0061":1}]"#,
            r#"values[{"a":1} {"a":1} {"\\u0061":1}]"#,
        ),
        ("{\"\":[{\"é\":\"é\"}]}", "{\"\":values[{\"é\":\"é\"}]}"),
        (r#""\"\\\/\b\f\n\r\t""#, r#""\"\\/\u{8}\u{c}\n\r\t""#),
        (r#""\ud83d\ude00\u00e9""#, "\"😀é\""),
    ] {
        assert_eq!(read(text).0.as_deref(), Ok(value), "{text}");
    }
    assert!(read(&nested(127)).0.is_ok());
}

#[test]
fn reading_says_what_is_wrong_and_where() {
    let deep = nested(128);
    for (text, message) in [
        ("", "EOF while parsing a value at line 1 column 0"),
        ("{\"id\": 7,}", "trailing comma at line 1 column 10"),
        ("[1,\n2,]", "trailing comma at line 2 column 3"),
        ("1 2", "trailing characters at line 1 column 3"),
        ("[1", "EOF while parsing a list at line 1 column 2"),
        ("[1 2]", "expected `,` or `]` at line 1 column 4"),
        ("{\"a\"", "EOF while parsing an object at line 1 column 4"),
        ("{\"a\" 1}", "expected `:` at line 1 column 6"),
        ("{1:2}", "key must be a string at line 1 column 2"),
        ("\"a", "EOF while parsing a string at line 1 column 2"),
        (
            "\"a\nb\"",
            "control character (\\u0000-\\u001F) found while parsing a string at line 2 column 0",
        ),
        (r#""\x""#, "invalid escape at line 1 column 3"),
        (
            r#""\ud800""#,
            "unexpected end of hex escape at line 1 column 8",
        ),
        (
            r#""\ude00""#,
            "lone leading surrogate in hex escape at line 1 column 7",
        ),
        ("tru", "EOF while parsing a value at line 1 column 3"),
        ("trux", "expected ident at line 1 column 4"),
        ("nan", "expected ident at line 1 column 2"),
        ("+1", "expected value at line 1 column 1"),
        ("01", "invalid number at line 1 column 2"),
        ("1.", "EOF while parsing a value at line 1 column 2"),
        ("-", "EOF while parsing a value at line 1 column 1"),
        ("1e999", "number out of range at line 1 column 5"),
        (&deep, "recursion limit exceeded at line 1 column 128"),
        ("\u{feff}1", "expected value at line 1 column 1"),
    ] {
        assert_eq!(
            read(text),
            (Err(format!("invalid JSON: {message}")), text.len() as u64),
            "{text}"
        );
    }
    assert_eq!(
        parse(&[Value::Number(1.0)]).unwrap_err(),
        "Json.parse needs a string, got number"
    );
}

#[test]
fn reading_charges_for_the_text_the_strings_and_the_items() {
    for (text, work) in [
        ("[1,2,[3]]", 9 + 3 + 1),
        ("[1,\"a\"]", 7 + 2 + 1),
        ("{\"name\":\"ada\"}", 14 + 3),
        (r#"["\u00e9"]"#, 10 + 1 + 2),
        (r#"{"a":"dropped","a":"b"}"#, 23 + 1),
    ] {
        assert_eq!(read(text).1, work, "{text}");
    }
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(
        fields
            .into_iter()
            .map(|(name, value)| (Rc::from(name), value))
            .collect(),
    )
}

fn def(fields: &[&str]) -> Rc<StructDef> {
    Rc::new(StructDef {
        name: "Item".into(),
        fields: fields.iter().map(|name| Rc::from(*name)).collect(),
        defaults: std::sync::Arc::from([]),
        methods: Vec::new(),
    })
}

fn lazy(fields: &[&str]) -> Value {
    Value::instance(Instance::lazy(
        def(fields),
        Box::new(|name| match name {
            "bad" => Value::Number(f64::NAN),
            name => Value::str(name),
        }),
    ))
}

#[test]
fn writing_keeps_its_text() {
    for (value, text) in [
        (Value::None, "null"),
        (Value::Bool(true), "true"),
        (Value::Number(-0.0), "0"),
        (Value::Number(0.1), "0.1"),
        (Value::Number(1e15), "1000000000000000"),
        (Value::Number(9e15), "9000000000000000.0"),
        (Value::Number(1e16), "1e+16"),
        (Value::Number(-1e-7), "-1e-7"),
        (Value::Number(f64::MAX), "1.7976931348623157e+308"),
        (Value::range(2, 5), "[2,3,4]"),
        (Value::list(Vec::new()), "[]"),
        (record(Vec::new()), "{}"),
        (
            Value::str("\"\\/\u{8}\u{c}\n\r\t\u{1}\u{7f}é😀"),
            "\"\\\"\\\\/\\b\\f\\n\\r\\t\\u0001\u{7f}é😀\"",
        ),
        (
            record(vec![
                ("b", Value::Number(1.0)),
                ("a\n", Value::list(vec![Value::Bool(false)])),
                ("B", Value::None),
            ]),
            "{\"B\":null,\"a\\n\":[false],\"b\":1}",
        ),
        (
            record(vec![("a", Value::Number(1.0)), ("a", Value::Number(2.0))]),
            "{\"a\":2}",
        ),
        (
            Value::instance(Instance::new(
                def(&["name", "id"]),
                vec![Value::str("tea"), Value::Number(7.0)],
            )),
            "{\"id\":7,\"name\":\"tea\"}",
        ),
    ] {
        assert_eq!(written(&value), (Ok(text.to_string()), text.len() as u64));
    }
    assert_eq!(
        written(&lazy(&["path", "body"])),
        (
            Ok("{\"body\":\"body\",\"path\":\"path\"}".to_string()),
            29 + 8
        )
    );
}

#[test]
fn writing_says_what_cannot_be_written() {
    let itself = Value::list(Vec::new());
    if let Value::List(items) = &itself {
        items.borrow_mut().push(itself.clone());
    }
    let function = || Value::Native(&NATIVES[0]);
    let mut deep = Value::None;
    for _ in 0..199 {
        deep = Value::list(vec![deep]);
    }
    assert_eq!(written(&deep).1, 402);
    let too_deep =
        "cannot write values nested more than 200 levels deep as JSON, does one contain itself?";
    for (value, message) in [
        (Value::list(vec![deep]), too_deep),
        (itself.clone(), too_deep),
        (Value::Number(f64::NAN), "NaN cannot be written as JSON"),
        (
            Value::Number(f64::NEG_INFINITY),
            "-inf cannot be written as JSON",
        ),
        (function(), "a function cannot be written as JSON"),
        (
            Value::Bytes(Rc::new(vec![1])),
            "a bytes cannot be written as JSON",
        ),
        (
            record(vec![("b", function()), ("a", Value::Number(f64::NAN))]),
            "a function cannot be written as JSON",
        ),
        (
            record(vec![("a", function()), ("a", Value::Number(1.0))]),
            "a function cannot be written as JSON",
        ),
        (lazy(&["bad"]), "NaN cannot be written as JSON"),
    ] {
        assert_eq!(written(&value), (Err(message.to_string()), 0));
    }
    if let Value::List(items) = &itself {
        items.borrow_mut().pop();
    }
}

#[test]
fn a_number_that_was_written_is_read_as_the_same_number() {
    for top in 1..200 {
        for bottom in 1..200 {
            let number = f64::from(top) / f64::from(bottom);
            let text = stringify(&[Value::Number(number)]).unwrap();
            let Value::Number(back) = parse(&[text]).unwrap() else {
                panic!("{top} / {bottom} is not read as a number");
            };
            assert_eq!(back.to_bits(), number.to_bits(), "{top} / {bottom}");
        }
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % bound as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

const NAMES: [&str; 10] = [
    "id",
    "name",
    "a",
    "b",
    "",
    "A",
    "é",
    "\\u0061",
    "na\\nme",
    "\\\\u0061",
];
const NUMBERS: [&str; 22] = [
    "0",
    "7",
    "-1",
    "42",
    "-0",
    "0.1",
    "-2.50",
    "1e15",
    "1E-3",
    "9e15",
    "123456789012345",
    "1234567890123456",
    "9007199254740993",
    "18446744073709551616",
    "1e999",
    "1e-999",
    "01",
    "1.",
    "-",
    "2.2250738585072011e-308",
    "0.30000000000000004",
    "8.5e+22",
];
const STRINGS: [&str; 16] = [
    "",
    "a",
    "hello there",
    "é",
    "😀",
    "\\n",
    "\\\"",
    "\\\\",
    "\\/",
    "\\u00e9",
    "\\ud83d\\ude00",
    "\\ud83d",
    "\\ude00",
    "\\q",
    "\n",
    "\u{7f}",
];
const BLANKS: [&str; 8] = ["", "", "", "", "", " ", "\n", "\t\r"];

fn document(rng: &mut Rng, depth: usize, out: &mut String) {
    out.push_str(rng.pick(&BLANKS));
    match rng.below(if depth == 0 { 4 } else { 8 }) {
        0 => out.push_str(rng.pick(&["null", "true", "false"])),
        1 => {
            let size = 1 << (rng.below(30) + 1);
            let whole = rng.below(size) as i64 - 500;
            let more = rng.below(1 << 31) as u64 * rng.below(1 << 31) as u64;
            let more = format!("{more:020}");
            let more = &more[rng.below(20)..];
            out.push_str(&format!("{whole}.{more}"));
        }
        2 => {
            let safe = rng.below(8) > 0;
            let number = rng.pick(&NUMBERS[..if safe { 14 } else { NUMBERS.len() }]);
            out.push_str(number);
        }
        3 => {
            out.push('"');
            for _ in 0..rng.below(4) {
                let safe = rng.below(8) > 0;
                out.push_str(rng.pick(&STRINGS[..if safe { 11 } else { STRINGS.len() }]));
            }
            out.push('"');
        }
        kind @ (4 | 5) => {
            out.push('[');
            for at in 0..rng.below(5) {
                if at > 0 {
                    out.push(',');
                }
                document(rng, if kind == 4 { 0 } else { depth - 1 }, out);
            }
            out.push(']');
        }
        _ => {
            out.push('{');
            let first = rng.below(NAMES.len());
            for at in 0..rng.below(5) {
                if at > 0 {
                    out.push(',');
                }
                let name = if rng.below(6) == 0 {
                    rng.pick(&NAMES)
                } else {
                    NAMES[(first + at) % NAMES.len()]
                };
                out.push_str(rng.pick(&BLANKS));
                out.push('"');
                out.push_str(name);
                out.push('"');
                out.push_str(rng.pick(&BLANKS));
                out.push(':');
                document(rng, depth - 1, out);
            }
            out.push('}');
        }
    }
    out.push_str(rng.pick(&BLANKS));
}

fn broken(rng: &mut Rng, text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for _ in 0..=rng.below(2) {
        let at = rng.below(chars.len() + 1);
        let other = rng
            .pick(&[
                "{", "}", "[", "]", ",", ":", "\"", "\\", "0", "-", ".", "e", "t", " ", "\u{1}",
                "é",
            ])
            .chars();
        match rng.below(4) {
            0 => chars.truncate(at),
            1 if at < chars.len() => drop(chars.remove(at)),
            2 if at < chars.len() => drop(chars.splice(at..=at, other)),
            _ => drop(chars.splice(at..at, other)),
        }
    }
    chars.into_iter().collect()
}

#[test]
fn generated_documents_read_as_they_do_through_the_tree() {
    let mut rng = Rng(42);
    let mut valid = 0;
    for _ in 0..6_000 {
        let mut text = String::new();
        document(&mut rng, 4, &mut text);
        if rng.below(3) == 0 {
            text = broken(&mut rng, &text);
        }
        let found = read(&text);
        valid += usize::from(found.0.is_ok());
        assert_eq!(found, read_by_the_tree(&text), "{text}");
    }
    assert!((2_000..5_000).contains(&valid), "{valid} were valid");
}

fn value(rng: &mut Rng, depth: usize) -> Value {
    match rng.below(if depth == 0 { 6 } else { 11 }) {
        0 => Value::None,
        1 => Value::Bool(rng.below(2) == 0),
        2 => Value::Number(rng.below(1_000) as f64 - 500.0),
        3 => Value::Number(f64::from_bits(
            (rng.below(1 << 31) as u64) << 33 | rng.below(1 << 31) as u64,
        )),
        4 => match rng.below(40) {
            0 => Value::Native(&NATIVES[0]),
            1 => Value::Number(f64::INFINITY),
            2 => Value::Bytes(Rc::new(Vec::new())),
            _ => Value::range(0, rng.below(4) as i64),
        },
        5 => Value::str(rng.pick(&[
            "",
            "plain",
            "é\u{1}",
            "\"\\\n",
            "a longer text, with a tab\t",
        ])),
        6 | 7 => {
            let count = rng.below(4);
            let one = value(rng, depth - 1);
            let mut items = vec![one; count];
            items.push(value(rng, depth - 1));
            Value::list(items)
        }
        8 | 9 => {
            let first = rng.below(NAMES.len());
            let fields = (0..rng.below(5))
                .map(|at| {
                    let name = NAMES[(first + at * 4) % NAMES.len()];
                    (name, value(rng, depth - 1))
                })
                .collect();
            record(fields)
        }
        _ => {
            let fields = vec![value(rng, depth - 1), value(rng, depth - 1)];
            Value::instance(Instance::new(def(&["size", "at"]), fields))
        }
    }
}

#[test]
fn generated_values_are_written_as_they_are_through_the_tree() {
    let mut rng = Rng(7);
    let mut valid = 0;
    for _ in 0..6_000 {
        let value = value(&mut rng, 4);
        let found = written(&value);
        valid += usize::from(found.0.is_ok());
        assert_eq!(found, written_by_the_tree(&value), "{value:?}");
    }
    assert!((3_000..6_000).contains(&valid), "{valid} were valid");
}
