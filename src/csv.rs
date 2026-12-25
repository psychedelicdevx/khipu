use std::collections::HashSet;
use std::rc::Rc;

use crate::pieces::{self, Place, Taken};
use crate::value::{Native, Record, Shape, Value, charge, expect_text as text};

pub static NATIVES: [Native; 3] = [
    Native {
        name: "csv_parse#",
        function: parse_native,
    },
    Native {
        name: "csv_part#",
        function: part_native,
    },
    Native {
        name: "csv_write#",
        function: write_native,
    },
];

fn separator(value: &Value) -> Result<u8, String> {
    let given = text(value, "Csv")?;
    match given.as_bytes() {
        [byte] if !b"\"\r\n".contains(byte) => Ok(*byte),
        _ => Err(format!(
            "'separator' should be one ASCII character other than a quote or a line end, got {given:?}"
        )),
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    line: usize,
    separator: u8,
    last: bool,
}

enum Found {
    Row(Vec<String>),
    Blank,
    Unfinished,
}

fn broken(line: usize, field: usize, what: &str) -> String {
    format!("invalid CSV: {what} at line {line}, field {field}")
}

impl Reader<'_> {
    fn row(&mut self) -> Result<Found, String> {
        let bytes = self.text.as_bytes();
        let (mut at, mut line) = (self.at, self.line);
        let mut row = Vec::new();
        loop {
            let field = row.len() + 1;
            let mut value = String::new();
            if bytes.get(at) == Some(&b'"') {
                let opened = line;
                at += 1;
                loop {
                    let rest = &self.text[at..];
                    let Some(end) = rest.find('"') else {
                        if self.last {
                            return Err(broken(opened, field, "a quote that is never closed"));
                        }
                        return Ok(Found::Unfinished);
                    };
                    value.push_str(&rest[..end]);
                    line += rest[..end].bytes().filter(|&byte| byte == b'\n').count();
                    at += end + 1;
                    if bytes.get(at) != Some(&b'"') {
                        break;
                    }
                    value.push('"');
                    at += 1;
                }
            } else {
                let rest = &bytes[at..];
                let end = rest
                    .iter()
                    .position(|byte| *byte == self.separator || b"\"\n".contains(byte))
                    .unwrap_or(rest.len());
                let next = rest.get(end);
                if next == Some(&b'"') {
                    return Err(broken(line, field, "a quote inside a field without quotes"));
                }
                let mut stop = at + end;
                if next != Some(&self.separator) && self.text[at..stop].ends_with('\r') {
                    stop -= 1;
                }
                value.push_str(&self.text[at..stop]);
                at = stop;
            }
            let rest = &bytes[at..];
            if !self.last && rest.len() < 2 {
                return Ok(Found::Unfinished);
            }
            let quoted = at > 0 && bytes[at - 1] == b'"';
            let blank = row.is_empty() && value.is_empty() && !quoted;
            row.push(value);
            match rest {
                [byte, ..] if *byte == self.separator => {
                    at += 1;
                    continue;
                }
                [] => {}
                [b'\n', ..] => at += 1,
                [b'\r', b'\n', ..] => at += 2,
                [b'\r'] => at += 1,
                _ => return Err(broken(line, field, "text after the closing quote")),
            }
            self.at = at;
            self.line = line + 1;
            return Ok(if blank { Found::Blank } else { Found::Row(row) });
        }
    }
}

struct Header {
    names: Shape,
}

impl Header {
    fn new(row: Vec<String>, line: usize) -> Result<Header, String> {
        let mut seen = HashSet::new();
        for (at, name) in row.iter().enumerate() {
            if !seen.insert(name) {
                let what = format!("the name {name:?} for the second time");
                return Err(broken(line, at + 1, &what));
            }
        }
        Ok(Header {
            names: row.iter().map(|name| Rc::from(name.as_str())).collect(),
        })
    }

    fn record(&self, row: Vec<String>, line: usize) -> Result<Value, String> {
        let (want, got) = (self.names.len(), row.len());
        if want != got {
            let plural = if got == 1 { "" } else { "s" };
            let what = format!("{got} field{plural} where the header has {want}");
            return Err(broken(line, got.min(want) + 1, &what));
        }
        charge(got);
        Ok(Value::shaped(Record {
            shape: Rc::clone(&self.names),
            values: row.into_iter().map(Value::text).collect(),
        }))
    }
}

fn rows(
    reader: &mut Reader,
    header: &mut Option<Header>,
    named: bool,
) -> Result<Vec<Value>, String> {
    let mut found = Vec::new();
    while reader.at < reader.text.len() {
        let line = reader.line;
        match reader.row()? {
            Found::Unfinished => break,
            Found::Blank => {}
            Found::Row(row) if !named => {
                found.push(Value::list(row.into_iter().map(Value::text).collect()));
            }
            Found::Row(row) => match header {
                Some(header) => found.push(header.record(row, line)?),
                None => *header = Some(Header::new(row, line)?),
            },
        }
    }
    Ok(found)
}

fn parse_native(args: &[Value]) -> Result<Value, String> {
    let source = text(&args[0], "Csv")?;
    let mut reader = Reader {
        text: source.strip_prefix('\u{feff}').unwrap_or(source),
        at: 0,
        line: 1,
        separator: separator(&args[1])?,
        last: true,
    };
    let named = matches!(args[2], Value::Bool(true));
    rows(&mut reader, &mut None, named).map(Value::list)
}

fn part_native(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "Csv.each")?;
    let separator = separator(&args[1])?;
    let named = matches!(args[2], Value::Bool(true));
    let state = match &args[3] {
        Value::List(state) => state.borrow().to_vec(),
        _ => Vec::new(),
    };
    let mut header = match state.get(2) {
        Some(Value::List(names)) => Some(Header {
            names: names
                .borrow()
                .iter()
                .map(|name| Rc::from(name.to_string()))
                .collect(),
        }),
        _ => None,
    };
    let place = Place::of(&state);
    let (found, next) = pieces::next(path, &place, "row", |text, last| {
        let mut reader = Reader {
            text,
            at: 0,
            line: place.line,
            separator,
            last,
        };
        let found = rows(&mut reader, &mut header, named)?;
        Ok(Taken {
            found,
            bytes: reader.at,
            line: reader.line,
        })
    })?;
    let next = next.map_or(Value::None, |place| {
        let names = header.map_or(Value::None, |header| {
            Value::list(header.names.iter().map(|name| Value::str(name)).collect())
        });
        Value::list(vec![
            Value::Number(place.start as f64),
            Value::Number(place.line as f64),
            names,
        ])
    });
    Ok(Value::list(vec![Value::list(found), next]))
}

fn write_field(out: &mut String, value: &Value, separator: u8, alone: bool) -> Result<(), String> {
    let written = match value {
        Value::None => String::new(),
        Value::Str(text) => text.to_string(),
        Value::Number(_) | Value::Bool(_) => value.to_string(),
        other => {
            return Err(format!(
                "a {} cannot be written as a CSV field",
                other.type_name()
            ));
        }
    };
    let special = |byte: u8| byte == separator || b"\"\r\n".contains(&byte);
    if written.bytes().any(special) || alone && written.is_empty() {
        out.push('"');
        out.push_str(&written.replace('"', "\"\""));
        out.push('"');
    } else {
        out.push_str(&written);
    }
    Ok(())
}

fn write_row(out: &mut String, row: &[Value], separator: u8, at: usize) -> Result<(), String> {
    for (field, value) in row.iter().enumerate() {
        if field > 0 {
            out.push(separator as char);
        }
        write_field(out, value, separator, row.len() == 1)
            .map_err(|error| format!("{error}, in row {at}, field {}", field + 1))?;
    }
    out.push_str("\r\n");
    Ok(())
}

fn fields(value: &Value) -> Option<(Shape, Vec<Value>)> {
    match value {
        Value::Record(record) => {
            let record = record.borrow();
            Some((Rc::clone(&record.shape), record.values.clone()))
        }
        Value::Instance(instance) => {
            Some((Rc::clone(&instance.def.fields), instance.fields().clone()))
        }
        _ => None,
    }
}

fn write_native(args: &[Value]) -> Result<Value, String> {
    let Value::List(rows) = &args[0] else {
        return Err(format!("Csv needs a list, got {}", args[0].type_name()));
    };
    let separator = separator(&args[1])?;
    let named = matches!(args[2], Value::Bool(true));
    let mut out = String::new();
    let mut header: Option<Shape> = None;
    for (at, row) in rows.borrow().iter().enumerate() {
        let at = at + 1;
        if !named {
            let Value::List(row) = &row else {
                return Err(format!(
                    "Csv needs a list for each row, got {} as row {at}",
                    row.type_name()
                ));
            };
            write_row(&mut out, &row.borrow().values(), separator, at)?;
            continue;
        }
        let Some((names, values)) = fields(&row) else {
            return Err(format!(
                "Csv needs a record for each row, got {} as row {at}",
                row.type_name()
            ));
        };
        let header = match &header {
            Some(header) => header,
            None => {
                let titles: Vec<Value> = names.iter().map(|name| Value::str(name)).collect();
                write_row(&mut out, &titles, separator, 0)?;
                header.insert(Rc::clone(&names))
            }
        };
        if Rc::ptr_eq(header, &names) || **header == *names {
            write_row(&mut out, &values, separator, at)?;
            continue;
        }
        let place = |name| names.iter().position(|other| other == name);
        let ordered: Option<Vec<Value>> = header
            .iter()
            .map(|name| place(name).map(|at| values[at].clone()))
            .collect();
        match ordered {
            Some(ordered) if names.len() == header.len() => {
                write_row(&mut out, &ordered, separator, at)?;
            }
            _ => {
                return Err(format!(
                    "Csv needs the same fields in each record, got {} in row {at} after {}",
                    names.join(", "),
                    header.join(", ")
                ));
            }
        }
    }
    Ok(Value::text(out))
}

#[cfg(test)]
mod tests;
