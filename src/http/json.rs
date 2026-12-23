use std::borrow::Cow;
use std::rc::Rc;

use super::{from_json, to_json};
use crate::value::{List, Nesting, Record, Shape, Value, charge, expect_str};

const MAX_DEPTH: usize = 127;
const KNOWN: usize = 8;

type Layout = (Shape, Rc<[u32]>);

pub(super) fn parse(args: &[Value]) -> Result<Value, String> {
    let source = expect_str(&args[0], "Json.parse")?;
    charge(source.len());
    read(source).map_err(|error| format!("invalid JSON: {error}"))
}

pub(super) fn stringify(args: &[Value]) -> Result<Value, String> {
    write(&args[0]).map(Value::text)
}

pub(crate) fn read(text: &str) -> Result<Value, serde_json::Error> {
    match Reader::read(text) {
        Some(value) => Ok(value),
        None => serde_json::from_str(text).map(from_json),
    }
}

pub(crate) fn write(value: &Value) -> Result<String, String> {
    match Writer::write(value) {
        Some(text) => Ok(text),
        None => to_json(value).map(|json| json.to_string()),
    }
}

#[derive(Default)]
struct Reader<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
    work: usize,
    names: Vec<Cow<'a, str>>,
    values: Vec<Value>,
    layouts: Vec<Layout>,
}

impl<'a> Reader<'a> {
    fn read(text: &'a str) -> Option<Value> {
        let mut reader = Reader {
            text,
            ..Reader::default()
        };
        let value = reader.value()?;
        reader.blanks();
        if reader.at < text.len() {
            return None;
        }
        charge(reader.work);
        Some(value)
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn blanks(&mut self) {
        while let Some(b' ' | b'\n' | b'\t' | b'\r') = self.peek() {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.blanks();
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn value(&mut self) -> Option<Value> {
        self.blanks();
        match self.peek()? {
            b'"' => {
                let text = self.string()?.into_owned();
                self.work += text.len();
                Some(Value::Str(Rc::new(text)))
            }
            b'[' => self.nested(Reader::list),
            b'{' => self.nested(Reader::record),
            b'n' => self.word("null", Value::None),
            b't' => self.word("true", Value::Bool(true)),
            b'f' => self.word("false", Value::Bool(false)),
            _ => self.number().map(Value::Number),
        }
    }

    fn word(&mut self, word: &str, value: Value) -> Option<Value> {
        self.text[self.at..].starts_with(word).then(|| {
            self.at += word.len();
            value
        })
    }

    fn number(&mut self) -> Option<f64> {
        let rest = &self.text[self.at..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let end = digits
            + rest[digits..]
                .bytes()
                .take_while(|byte| matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E'))
                .count();
        self.at += end;
        let number = &rest[..end];
        if end == digits && (1..=15).contains(&end) && (end == 1 || !number.starts_with('0')) {
            let whole = number
                .bytes()
                .fold(0, |whole, digit| whole * 10 + u64::from(digit - b'0'));
            return Some(whole as f64);
        }
        serde_json::from_str(number).ok()
    }

    fn string(&mut self) -> Option<Cow<'a, str>> {
        let start = self.at;
        let mut escaped = false;
        self.at += 1;
        loop {
            match self.peek()? {
                b'"' => break,
                b'\\' => {
                    escaped = true;
                    self.at += 2;
                }
                0..=0x1f => return None,
                _ => self.at += 1,
            }
        }
        self.at += 1;
        if escaped {
            let text: String = serde_json::from_str(&self.text[start..self.at]).ok()?;
            return Some(text.into());
        }
        Some(self.text[start + 1..self.at - 1].into())
    }

    fn nested(&mut self, read: fn(&mut Self) -> Option<Value>) -> Option<Value> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return None;
        }
        self.at += 1;
        let value = read(self);
        self.depth -= 1;
        value
    }

    fn list(&mut self) -> Option<Value> {
        let start = self.values.len();
        if !self.eat(b']') {
            loop {
                let item = self.value()?;
                self.values.push(item);
                if self.eat(b']') {
                    break;
                }
                if !self.eat(b',') {
                    return None;
                }
            }
        }
        let items: Vec<Value> = self.values.drain(start..).collect();
        self.work += items.len();
        Some(Value::from_list(List::from_values(items)))
    }

    fn record(&mut self) -> Option<Value> {
        let (first_name, first_value) = (self.names.len(), self.values.len());
        if !self.eat(b'}') {
            loop {
                self.blanks();
                if self.peek()? != b'"' {
                    return None;
                }
                let name = self.string()?;
                self.names.push(name);
                if !self.eat(b':') {
                    return None;
                }
                let value = self.value()?;
                self.values.push(value);
                if self.eat(b'}') {
                    break;
                }
                if !self.eat(b',') {
                    return None;
                }
            }
        }
        let names = &self.names[first_name..];
        let known = self.layouts.iter().position(|(shape, order)| {
            let mut fields = order.iter().zip(shape.iter());
            names.len() == shape.len() && fields.all(|(&at, name)| *names[at as usize] == **name)
        });
        let known = match known {
            Some(at) => at,
            None => {
                let order = sorted(names)?;
                let shape = order
                    .iter()
                    .map(|&at| Rc::from(&*names[at as usize]))
                    .collect();
                remember(&mut self.layouts, (shape, order))
            }
        };
        self.names.truncate(first_name);
        let (shape, order) = &self.layouts[known];
        let read = &mut self.values[first_value..];
        let values = order
            .iter()
            .map(|&at| std::mem::replace(&mut read[at as usize], Value::None))
            .collect();
        self.values.truncate(first_value);
        Some(Value::shaped(Record {
            shape: Rc::clone(shape),
            values,
        }))
    }
}

fn remember(layouts: &mut Vec<Layout>, layout: Layout) -> usize {
    if layouts.len() == KNOWN {
        layouts.remove(0);
    }
    layouts.push(layout);
    layouts.len() - 1
}

fn sorted<T: AsRef<str>>(names: &[T]) -> Option<Rc<[u32]>> {
    let mut order: Vec<u32> = (0..names.len() as u32).collect();
    order.sort_unstable_by_key(|&at| names[at as usize].as_ref());
    order
        .is_sorted_by(|&a, &b| names[a as usize].as_ref() < names[b as usize].as_ref())
        .then(|| order.into())
}

#[derive(Default)]
struct Writer {
    out: Vec<u8>,
    layouts: Vec<Layout>,
}

impl Writer {
    fn write(value: &Value) -> Option<String> {
        let mut writer = Writer::default();
        writer.value(value)?;
        String::from_utf8(writer.out).ok()
    }

    fn value(&mut self, value: &Value) -> Option<()> {
        let _guard = Nesting::enter()?;
        match value {
            Value::None => self.out.extend(b"null"),
            Value::Bool(true) => self.out.extend(b"true"),
            Value::Bool(false) => self.out.extend(b"false"),
            Value::Number(n) if n.fract() == 0.0 && n.abs() < 9e15 => {
                serde_json::to_writer(&mut self.out, &(*n as i64)).ok()?;
            }
            Value::Number(n) if n.is_finite() => serde_json::to_writer(&mut self.out, n).ok()?,
            Value::Str(text) => self.text(text)?,
            Value::List(items) => {
                self.out.push(b'[');
                for (at, item) in items.borrow().iter().enumerate() {
                    if at > 0 {
                        self.out.push(b',');
                    }
                    self.value(&item)?;
                }
                self.out.push(b']');
            }
            Value::Record(record) => {
                let record = record.borrow();
                self.fields(&record.shape, &record.values)?;
            }
            Value::Instance(instance) => self.fields(&instance.def.fields, &instance.fields())?,
            _ => return None,
        }
        Some(())
    }

    fn text(&mut self, text: &str) -> Option<()> {
        serde_json::to_writer(&mut self.out, text).ok()
    }

    fn fields(&mut self, shape: &Shape, values: &[Value]) -> Option<()> {
        let order = self.order(shape)?;
        self.out.push(b'{');
        for (count, &at) in order.iter().enumerate() {
            if count > 0 {
                self.out.push(b',');
            }
            self.text(&shape[at as usize])?;
            self.out.push(b':');
            self.value(&values[at as usize])?;
        }
        self.out.push(b'}');
        Some(())
    }

    fn order(&mut self, shape: &Shape) -> Option<Rc<[u32]>> {
        let mut layouts = self.layouts.iter();
        if let Some((_, order)) = layouts.find(|(known, _)| Rc::ptr_eq(known, shape)) {
            return Some(Rc::clone(order));
        }
        let order = sorted(shape)?;
        remember(&mut self.layouts, (Rc::clone(shape), Rc::clone(&order)));
        Some(order)
    }
}

#[cfg(test)]
mod tests;
