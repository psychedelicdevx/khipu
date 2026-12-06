use std::fmt::Write;
use std::iter::Peekable;
use std::rc::Rc;
use std::str::Chars;

use super::connection::Outcome;
use crate::value::{Fields, Value};

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Number,
    Bool,
    Bytes,
    Json,
}

fn kind(oid: u32) -> Option<(Kind, bool)> {
    Some(match oid {
        19 | 25 | 1042 | 1043 | 1082 | 1114 | 1184 | 2950 => (Kind::Text, false),
        20 | 21 | 23 | 700 | 701 | 1700 => (Kind::Number, false),
        16 => (Kind::Bool, false),
        17 => (Kind::Bytes, false),
        114 | 3802 => (Kind::Json, false),
        1003 | 1009 | 1014 | 1015 | 1115 | 1182 | 1185 | 2951 => (Kind::Text, true),
        1005 | 1007 | 1016 | 1021 | 1022 | 1231 => (Kind::Number, true),
        1000 => (Kind::Bool, true),
        1001 => (Kind::Bytes, true),
        199 | 3807 => (Kind::Json, true),
        _ => return None,
    })
}

pub fn rows(outcome: &Outcome) -> Result<Vec<Value>, String> {
    let mut columns = Vec::with_capacity(outcome.columns.len());
    for column in &outcome.columns {
        let Some(kind) = kind(column.oid) else {
            return Err(format!(
                "column '{name}' has type OID {oid}, which khipu does not read; cast it to text in the query, as in {name}::text",
                name = column.name,
                oid = column.oid
            ));
        };
        columns.push((Rc::<str>::from(column.name.as_str()), kind));
    }
    outcome
        .rows
        .iter()
        .map(|row| {
            let fields: Fields = columns
                .iter()
                .zip(row)
                .map(|((name, (kind, array)), raw)| {
                    let value = match raw {
                        None => Value::None,
                        Some(raw) => {
                            let text = String::from_utf8_lossy(raw);
                            if *array {
                                parse_array(&text, *kind, name)?
                            } else {
                                scalar(&text, *kind, name)?
                            }
                        }
                    };
                    Ok((name.clone(), value))
                })
                .collect::<Result<_, String>>()?;
            Ok(Value::record(fields))
        })
        .collect()
}

fn scalar(text: &str, kind: Kind, column: &str) -> Result<Value, String> {
    let wrong = |what: &str| format!("column '{column}' has '{text}', which is not {what}");
    Ok(match kind {
        Kind::Text => Value::str(text),
        Kind::Number => Value::Number(text.parse().map_err(|_| wrong("a number"))?),
        Kind::Bool => match text {
            "t" => Value::Bool(true),
            "f" => Value::Bool(false),
            _ => return Err(wrong("a bool")),
        },
        Kind::Bytes => Value::Bytes(Rc::new(unhex(text).ok_or_else(|| wrong("bytea"))?)),
        Kind::Json => {
            crate::http::from_json(serde_json::from_str(text).map_err(|_| wrong("JSON"))?)
        }
    })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.strip_prefix("\\x")?.as_bytes();
    if digits.len() % 2 != 0 {
        return None;
    }
    let digit = |byte: u8| (byte as char).to_digit(16);
    digits
        .chunks(2)
        .map(|pair| Some((digit(pair[0])? * 16 + digit(pair[1])?) as u8))
        .collect()
}

fn parse_array(text: &str, kind: Kind, column: &str) -> Result<Value, String> {
    let malformed = || format!("column '{column}' has '{text}', which is not an array");
    let mut chars = text.chars().peekable();
    let list = array_items(&mut chars, kind, column, 0).ok_or_else(malformed)??;
    if chars.next().is_some() {
        return Err(malformed());
    }
    Ok(list)
}

fn array_items(
    chars: &mut Peekable<Chars>,
    kind: Kind,
    column: &str,
    depth: usize,
) -> Option<Result<Value, String>> {
    if depth > 6 || chars.next()? != '{' {
        return None;
    }
    let mut items = Vec::new();
    if chars.peek() == Some(&'}') {
        chars.next();
        return Some(Ok(Value::list(items)));
    }
    loop {
        let item = match chars.peek()? {
            '{' => match array_items(chars, kind, column, depth + 1)? {
                Ok(list) => list,
                failed => return Some(failed),
            },
            '"' => {
                chars.next();
                let mut text = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => text.push(chars.next()?),
                        other => text.push(other),
                    }
                }
                match scalar(&text, kind, column) {
                    Ok(value) => value,
                    failed => return Some(failed),
                }
            }
            _ => {
                let mut text = String::new();
                while !matches!(chars.peek()?, ',' | '}') {
                    text.push(chars.next()?);
                }
                if text.eq_ignore_ascii_case("NULL") {
                    Value::None
                } else {
                    match scalar(&text, kind, column) {
                        Ok(value) => value,
                        failed => return Some(failed),
                    }
                }
            }
        };
        items.push(item);
        match chars.next()? {
            ',' => {}
            '}' => return Some(Ok(Value::list(items))),
            _ => return None,
        }
    }
}

pub fn params(values: &[Value]) -> Result<Vec<Option<String>>, String> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            param(value).map_err(|kind| {
                format!(
                    "parameter ${} is a {kind}, which cannot be sent to the database",
                    index + 1
                )
            })
        })
        .collect()
}

fn param(value: &Value) -> Result<Option<String>, &'static str> {
    let Some(_guard) = crate::value::Nesting::enter() else {
        return Err("list nested too deeply");
    };
    Ok(Some(match value {
        Value::None => return Ok(None),
        Value::Number(n) => number(*n),
        Value::Bool(b) => b.to_string(),
        Value::Str(text) => text.to_string(),
        Value::Bytes(bytes) => hex(bytes),
        Value::List(items) => {
            let mut out = String::from("{");
            for (index, item) in items.borrow().iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                match (&item, param(&item)?) {
                    (_, None) => out.push_str("NULL"),
                    (Value::List(_) | Value::Number(_) | Value::Bool(_), Some(text)) => {
                        out.push_str(&text);
                    }
                    (_, Some(text)) => {
                        out.push('"');
                        out.push_str(&text.replace('\\', "\\\\").replace('"', "\\\""));
                        out.push('"');
                    }
                }
            }
            out.push('}');
            out
        }
        Value::Record(_) | Value::Instance(_) => crate::http::to_json(value)
            .map_err(|_| value.type_name())?
            .to_string(),
        other => return Err(other.type_name()),
    }))
}

fn number(n: f64) -> String {
    if n.is_nan() {
        "NaN".to_string()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity" } else { "-Infinity" }.to_string()
    } else {
        n.to_string()
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("\\x");
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
