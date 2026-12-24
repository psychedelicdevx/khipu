use super::body::Body;
use super::refusal::refuse;
use crate::encoding::percent_decode;
use crate::value::{Value, charge, expect_text as text};

const MAX_PARTS: usize = 1000;
const MAX_FIELD: usize = 1024 * 1024;
const MAX_PART_HEAD: usize = 8 * 1024;
const MAX_BOUNDARY: usize = 200;
const OPTIONS: [&str; 3] = ["max_parts", "max_field", "max_file"];

#[derive(Clone, Copy)]
struct Limits {
    parts: usize,
    field: usize,
    file: usize,
}

impl Limits {
    fn of(options: &Value) -> Result<Limits, String> {
        let mut limits = Limits {
            parts: MAX_PARTS,
            field: MAX_FIELD,
            file: usize::MAX,
        };
        let Value::Record(record) = options else {
            return Err(format!(
                "'options' should be a record, got {}",
                options.type_name()
            ));
        };
        for (name, value) in record.borrow().iter() {
            let limit = match &**name {
                "max_parts" => &mut limits.parts,
                "max_field" => &mut limits.field,
                "max_file" => &mut limits.file,
                other => {
                    return Err(format!(
                        "a form has no option '{other}', the options are {}",
                        OPTIONS.join(", ")
                    ));
                }
            };
            *limit = match value {
                Value::Number(n) if n.fract() == 0.0 && *n >= 0.0 => *n as usize,
                other => {
                    return Err(format!(
                        "'{name}' should be a whole number from 0 up, got {other:?}"
                    ));
                }
            };
        }
        Ok(limits)
    }

    fn count(&self, parts: usize) -> Result<(), String> {
        if parts > self.parts {
            return Err(refuse(
                413,
                format!("the form has more than {} parts", self.parts),
            ));
        }
        Ok(())
    }

    fn fits(&self, name: &str, size: usize, file: bool) -> Result<(), String> {
        let (most, what) = if file {
            (self.file, "file")
        } else {
            (self.field, "field")
        };
        if size > most {
            return Err(refuse(
                413,
                format!("the {what} '{name}' of the form is larger than {most} bytes"),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Default, PartialEq)]
struct Part {
    name: String,
    file: Option<String>,
    kind: Option<String>,
    body: std::ops::Range<usize>,
}

pub fn parse(args: &[Value]) -> Result<Value, String> {
    let limits = Limits::of(&args[1])?;
    let Value::Instance(request) = &args[0] else {
        return Err(format!("form needs a Request, got {}", args[0].type_name()));
    };
    let field = |name: &str| {
        let at = request.def.fields.iter().position(|f| &**f == name)?;
        request.field(at)
    };
    let kind = field("headers").and_then(|headers| header(&headers, "content-type"));
    let kind = kind.unwrap_or_default();
    let body = Body::of(request);
    charge(body.len());
    let essence = kind.split(';').next().unwrap_or("").trim();
    if essence.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        return urlencoded(&body, limits);
    }
    if !essence.eq_ignore_ascii_case("multipart/form-data") {
        return Err(refuse(
            415,
            format!("the request does not hold a form, its content type is '{essence}'"),
        ));
    }
    let boundary = parameter(&kind, "boundary")
        .filter(|boundary| (1..=MAX_BOUNDARY).contains(&boundary.len()))
        .ok_or_else(|| refuse(400, "the form does not say what separates its parts".into()))?;
    let parts = parts(&body, &boundary, limits)?;
    let (files, fields): (Vec<Part>, Vec<Part>) =
        parts.into_iter().partition(|part| part.file.is_some());
    let fields = fields
        .into_iter()
        .map(|part| {
            let value = body.read(part.body)?;
            Ok(pair(&part.name, &String::from_utf8_lossy(&value)))
        })
        .collect::<Result<_, String>>()?;
    let files = files
        .into_iter()
        .map(|part| {
            Ok(Value::list(vec![
                Value::str(&part.name),
                Value::str(&part.file.unwrap_or_default()),
                Value::str(part.kind.as_deref().unwrap_or("application/octet-stream")),
                Value::Number(part.body.len() as f64),
                body.hold(part.body),
            ]))
        })
        .collect::<Result<_, String>>()?;
    Ok(Value::list(vec![Value::list(fields), Value::list(files)]))
}

fn pair(name: &str, value: &str) -> Value {
    Value::list(vec![Value::str(name), Value::str(value)])
}

pub(super) fn header(headers: &Value, wanted: &str) -> Option<String> {
    let Value::Record(record) = headers else {
        return None;
    };
    let record = record.borrow();
    let mut found = record.iter();
    found
        .find(|(name, _)| name.eq_ignore_ascii_case(wanted))
        .map(|(_, value)| value.to_string())
}

fn urlencoded(body: &Body, limits: Limits) -> Result<Value, String> {
    let body = body.read(0..body.len())?;
    let body = String::from_utf8_lossy(&body);
    let mut fields = Vec::new();
    for sent in body.split('&').filter(|sent| !sent.is_empty()) {
        limits.count(fields.len() + 1)?;
        let (name, value) = sent.split_once('=').unwrap_or((sent, ""));
        let name = percent_decode(name);
        limits.fits(&name, value.len(), false)?;
        fields.push(pair(&name, &percent_decode(value)));
    }
    Ok(Value::list(vec![
        Value::list(fields),
        Value::list(Vec::new()),
    ]))
}

fn parts(body: &Body, boundary: &str, limits: Limits) -> Result<Vec<Part>, String> {
    let broken = |message: &str| refuse(400, message.to_string());
    let line = format!("--{boundary}");
    let between = format!("\r\n{line}");
    let mut at = match body.read(0..line.len().min(body.len()))? {
        start if *start == *line.as_bytes() => line.len(),
        _ => {
            body.find(between.as_bytes(), 0)?
                .ok_or_else(|| broken("the form is broken: it has no parts"))?
                + between.len()
        }
    };
    let mut found = Vec::new();
    loop {
        let head = body.read(at..(at + MAX_PART_HEAD).min(body.len()))?;
        if head.starts_with(b"--") {
            return Ok(found);
        }
        let padding = head
            .iter()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count();
        let head = head[padding..].strip_prefix(b"\r\n").ok_or_else(|| {
            broken("the form is broken: a part does not begin on a line of its own")
        })?;
        let end = if head.starts_with(b"\r\n") {
            0
        } else {
            head.windows(4)
                .position(|four| four == b"\r\n\r\n")
                .map(|end| end + 2)
                .ok_or_else(|| broken("the form is broken: the headers of a part do not end"))?
        };
        limits.count(found.len() + 1)?;
        let mut part = described(&String::from_utf8_lossy(&head[..end]))
            .ok_or_else(|| broken("the form is broken: a part has no name"))?;
        let start = at + padding + 2 + end + 2;
        let stop = body
            .find(between.as_bytes(), start - 2)?
            .ok_or_else(|| broken("the form is broken: the last part does not end"))?;
        part.body = start..stop.max(start);
        limits.fits(&part.name, part.body.len(), part.file.is_some())?;
        found.push(part);
        at = stop + between.len();
    }
}

fn described(head: &str) -> Option<Part> {
    let mut part = Part::default();
    let mut named = false;
    for line in head.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("content-disposition") {
            part.name = unescaped(&parameter(value, "name")?);
            part.file = parameter(value, "filename").map(|name| own_name(&unescaped(&name)));
            named = true;
        } else if name.trim().eq_ignore_ascii_case("content-type") {
            part.kind = Some(value.trim().to_string());
        }
    }
    named.then_some(part)
}

fn parameter(value: &str, wanted: &str) -> Option<String> {
    let mut rest = value.split_once(';')?.1;
    loop {
        let (name, after) = rest.split_once('=')?;
        let after = after.trim_start();
        let (text, left) = match after.strip_prefix('"') {
            Some(quoted) => until_quote(quoted),
            None => {
                let (text, left) = after.split_once(';').unwrap_or((after, ""));
                (text.trim_end().to_string(), left)
            }
        };
        if name.trim().eq_ignore_ascii_case(wanted) {
            return Some(text);
        }
        rest = left.trim_start().trim_start_matches(';');
    }
}

fn until_quote(quoted: &str) -> (String, &str) {
    let mut text = String::new();
    let mut letters = quoted.char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return (text, &quoted[at + 1..]),
            '\\' if letters.peek().is_some_and(|(_, next)| *next == '"') => {
                letters.next();
                text.push('"');
            }
            letter => text.push(letter),
        }
    }
    (text, "")
}

fn unescaped(name: &str) -> String {
    name.replace("%22", "\"")
        .replace("%0D", "\r")
        .replace("%0A", "\n")
}

fn own_name(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or("").to_string()
}

pub fn upload_bytes(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        held @ Value::Bytes(_) => Ok(held.clone()),
        other => Err(format!("bytes needs an upload, got {}", other.type_name())),
    }
}

pub fn upload_save(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[1], "save")?;
    crate::allow::file(path)?;
    let Value::Bytes(bytes) = upload_bytes(args)? else {
        return Ok(Value::None);
    };
    std::fs::write(path, bytes.as_slice())
        .map(|()| Value::None)
        .map_err(|error| format!("cannot write {path}: {error}"))
}

#[cfg(test)]
mod tests;
