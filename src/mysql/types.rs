use std::fmt::Write;
use std::rc::Rc;

use super::messages::{Column, Cursor, put_length};
use crate::value::{Fields, Value};

const BINARY: u16 = 63;

const DECIMAL: u8 = 0;
const TINY: u8 = 1;
const SHORT: u8 = 2;
const LONG: u8 = 3;
const FLOAT: u8 = 4;
const DOUBLE: u8 = 5;
const NULL: u8 = 6;
const TIMESTAMP: u8 = 7;
const LONGLONG: u8 = 8;
const INT24: u8 = 9;
const DATE: u8 = 10;
const TIME: u8 = 11;
const DATETIME: u8 = 12;
const YEAR: u8 = 13;
const VARCHAR: u8 = 15;
const BIT: u8 = 16;
const JSON: u8 = 245;
const NEW_DECIMAL: u8 = 246;
const BLOB: u8 = 252;
const VAR_STRING: u8 = 253;
const STRING: u8 = 254;
const GEOMETRY: u8 = 255;

pub fn binary_row(columns: &[Column], body: &[u8]) -> Result<Value, String> {
    let malformed = || "the server sent a malformed row".to_string();
    let mut at = Cursor::new(body);
    let nulls = at
        .take(1 + (columns.len() + 9) / 8)
        .and_then(|head| head.get(1..))
        .ok_or_else(malformed)?;
    row(columns, |index, column| {
        if nulls[(index + 2) / 8] & (1 << ((index + 2) % 8)) != 0 {
            return Ok(Value::None);
        }
        binary(&mut at, column).ok_or_else(malformed)?
    })
}

pub fn text_row(columns: &[Column], body: &[u8]) -> Result<Value, String> {
    let mut at = Cursor::new(body);
    row(columns, |_, column| match at.maybe_bytes() {
        None => Err("the server sent a malformed row".to_string()),
        Some(None) => Ok(Value::None),
        Some(Some(raw)) => match column.kind {
            DATE | DATETIME | TIMESTAMP | TIME => Ok(string(raw)),
            _ => written(raw, column),
        },
    })
}

fn row(
    columns: &[Column],
    mut cell: impl FnMut(usize, &Column) -> Result<Value, String>,
) -> Result<Value, String> {
    let fields: Fields = columns
        .iter()
        .enumerate()
        .map(|(index, column)| Ok((column.name.clone(), cell(index, column)?)))
        .collect::<Result<_, String>>()?;
    Ok(Value::record(fields))
}

fn string(raw: &[u8]) -> Value {
    Value::str(&String::from_utf8_lossy(raw))
}

fn binary(at: &mut Cursor, column: &Column) -> Option<Result<Value, String>> {
    let number = match (column.kind, column.unsigned) {
        (TINY, true) => f64::from(at.u8()?),
        (TINY, false) => {
            let n = at.fixed().map(i8::from_le_bytes)?;
            if column.length == 1 {
                return Some(boolean(&n.to_string(), column));
            }
            f64::from(n)
        }
        (YEAR, _) | (SHORT, true) => f64::from(at.u16()?),
        (SHORT, false) => f64::from(at.fixed().map(i16::from_le_bytes)?),
        (LONG | INT24, true) => f64::from(at.u32()?),
        (LONG | INT24, false) => f64::from(at.fixed().map(i32::from_le_bytes)?),
        (LONGLONG, true) => at.u64()? as f64,
        (LONGLONG, false) => at.fixed().map(i64::from_le_bytes)? as f64,
        (FLOAT, _) => {
            let n = at.fixed().map(f32::from_le_bytes)?;
            n.to_string().parse().unwrap_or(f64::from(n))
        }
        (DOUBLE, _) => at.fixed().map(f64::from_le_bytes)?,
        (DATE | DATETIME | TIMESTAMP, _) => {
            return moment(at.bytes()?, column.kind == DATE).map(|text| Ok(Value::str(&text)));
        }
        (TIME, _) => return time(at.bytes()?).map(|text| Ok(Value::str(&text))),
        (NULL, _) => return Some(Ok(Value::None)),
        _ => return at.bytes().map(|raw| written(raw, column)),
    };
    Some(Ok(Value::Number(number)))
}

fn boolean(text: &str, column: &Column) -> Result<Value, String> {
    match text {
        "0" => Ok(Value::Bool(false)),
        "1" => Ok(Value::Bool(true)),
        _ => Err(wrong("a bool", text, column)),
    }
}

fn wrong(what: &str, text: &str, column: &Column) -> String {
    format!("column '{}' should be {what}, got '{text}'", column.name)
}

fn written(raw: &[u8], column: &Column) -> Result<Value, String> {
    let text = || String::from_utf8_lossy(raw);
    match column.kind {
        TINY if column.length == 1 && !column.unsigned => boolean(&text(), column),
        DECIMAL | NEW_DECIMAL | TINY | SHORT | LONG | INT24 | LONGLONG | YEAR | FLOAT | DOUBLE => {
            let text = text();
            let number = text.parse().map_err(|_| wrong("a number", &text, column))?;
            Ok(Value::Number(number))
        }
        BIT if raw.len() <= 8 => Ok(Value::Number(
            raw.iter()
                .fold(0u64, |all, byte| all << 8 | u64::from(*byte)) as f64,
        )),
        JSON => crate::http::json::read(&text()).map_err(|_| wrong("JSON", &text(), column)),
        VARCHAR | 247..=BLOB | VAR_STRING | STRING => Ok(if column.charset == BINARY {
            Value::Bytes(Rc::new(raw.to_vec()))
        } else {
            string(raw)
        }),
        kind => Err(format!(
            "column '{name}' has type {kind}{geometry}, which khipu does not read; turn it into text in the query, as in cast({name} as char)",
            name = column.name,
            geometry = if kind == GEOMETRY { " (geometry)" } else { "" },
        )),
    }
}

fn moment(raw: &[u8], date: bool) -> Option<String> {
    let mut at = Cursor::new(raw);
    let (year, month, day) = if raw.is_empty() {
        (0, 0, 0)
    } else {
        (at.u16()?, at.u8()?, at.u8()?)
    };
    let mut out = format!("{year:04}-{month:02}-{day:02}");
    if !date {
        let clock = if raw.len() > 4 {
            (at.u8()?, at.u8()?, at.u8()?)
        } else {
            (0, 0, 0)
        };
        let _ = write!(out, " {:02}:{:02}:{:02}", clock.0, clock.1, clock.2);
        if raw.len() > 7 {
            fraction(&mut out, at.u32()?);
        }
    }
    Some(out)
}

fn time(raw: &[u8]) -> Option<String> {
    if raw.is_empty() {
        return Some("00:00:00".to_string());
    }
    let mut at = Cursor::new(raw);
    let sign = if at.u8()? == 1 { "-" } else { "" };
    let days = u64::from(at.u32()?);
    let hours = days * 24 + u64::from(at.u8()?);
    let mut out = format!("{sign}{hours:02}:{:02}:{:02}", at.u8()?, at.u8()?);
    if raw.len() > 8 {
        fraction(&mut out, at.u32()?);
    }
    Some(out)
}

fn fraction(out: &mut String, micros: u32) {
    if micros > 0 {
        out.push_str(format!(".{micros:06}").trim_end_matches('0'));
    }
}

pub struct Params {
    pub nulls: Vec<u8>,
    pub kinds: Vec<u8>,
    pub values: Vec<u8>,
}

pub fn params(values: &[Value], order: &[usize]) -> Result<Params, String> {
    let mut out = Params {
        nulls: vec![0; order.len().div_ceil(8)],
        kinds: Vec::with_capacity(order.len() * 2),
        values: Vec::new(),
    };
    for (place, index) in order.iter().enumerate() {
        let kind = param(&values[*index], &mut out.values).map_err(|kind| {
            format!(
                "parameter ${} is a {kind}, which cannot be sent to the database",
                index + 1
            )
        })?;
        if kind == NULL {
            out.nulls[place / 8] |= 1 << (place % 8);
        }
        out.kinds.extend([kind, 0]);
    }
    Ok(out)
}

fn param(value: &Value, out: &mut Vec<u8>) -> Result<u8, &'static str> {
    let mut bytes = |bytes: &[u8]| {
        put_length(out, bytes.len());
        out.extend(bytes);
    };
    Ok(match value {
        Value::None => NULL,
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 9.2e18 => {
            out.extend((*n as i64).to_le_bytes());
            LONGLONG
        }
        Value::Number(n) if n.is_finite() => {
            out.extend(n.to_le_bytes());
            DOUBLE
        }
        Value::Number(_) => return Err("number that is not finite"),
        Value::Bool(b) => {
            out.push(u8::from(*b));
            TINY
        }
        Value::Str(text) => {
            bytes(text.as_bytes());
            VAR_STRING
        }
        Value::Bytes(raw) => {
            bytes(raw);
            BLOB
        }
        Value::List(_) | Value::Record(_) | Value::Instance(_) => {
            let text = crate::http::json::write(value).map_err(|_| value.type_name())?;
            bytes(text.as_bytes());
            VAR_STRING
        }
        other => return Err(other.type_name()),
    })
}

pub fn translate(sql: &str, backslash: bool) -> Result<(String, Vec<usize>), String> {
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len());
    let mut order = Vec::new();
    let mut copied = 0;
    let mut at = 0;
    while at < bytes.len() {
        let rest = &bytes[at..];
        at += match rest[0] {
            quote @ (b'\'' | b'"' | b'`') => quoted(rest, backslash && quote != b'`'),
            b'#' => line(rest),
            b'-' if rest.starts_with(b"--") && rest.get(2).is_none_or(|b| *b <= b' ') => line(rest),
            b'/' if rest.starts_with(b"/*") => rest
                .windows(2)
                .skip(2)
                .position(|pair| pair == b"*/")
                .map_or(rest.len(), |end| end + 4),
            b'?' => {
                return Err(
                    "the query has a ?; parameters are written $1, $2 and so on".to_string()
                );
            }
            b'$' => {
                let digits = rest[1..].iter().take_while(|b| b.is_ascii_digit()).count();
                if digits > 0 {
                    let number = &sql[at + 1..at + 1 + digits];
                    let place = number.parse::<usize>().ok().filter(|n| *n > 0);
                    let place = place.ok_or_else(|| {
                        format!(
                            "the query has no ${number}; parameters are written $1, $2 and so on"
                        )
                    })?;
                    order.push(place - 1);
                    out.push_str(&sql[copied..at]);
                    out.push('?');
                    copied = at + 1 + digits;
                }
                1 + digits
            }
            b if word(b) => rest.iter().take_while(|b| word(**b) || **b == b'$').count(),
            _ => 1,
        };
    }
    out.push_str(&sql[copied..]);
    Ok((out, order))
}

fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

fn line(rest: &[u8]) -> usize {
    rest.iter().position(|b| *b == b'\n').unwrap_or(rest.len())
}

fn quoted(rest: &[u8], backslash: bool) -> usize {
    let mut at = 1;
    while at < rest.len() {
        if rest[at] == b'\\' && backslash {
            at += 1;
        } else if rest[at] == rest[0] {
            return at + 1;
        }
        at += 1;
    }
    rest.len()
}

pub fn expect(order: &[usize], given: usize) -> Result<(), String> {
    let most = order.iter().max().map_or(0, |index| index + 1);
    if most != given {
        return Err(format!("the query has {most} parameters, got {given}"));
    }
    let mut used = vec![false; given];
    for index in order {
        used[*index] = true;
    }
    match used.iter().position(|used| !used) {
        Some(missing) => Err(format!(
            "the query has no ${}; parameters are written $1, $2 and so on",
            missing + 1
        )),
        None => Ok(()),
    }
}
