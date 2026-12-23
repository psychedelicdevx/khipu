use std::borrow::Cow;
use std::rc::Rc;

use serde_json::Deserializer;

use super::{from_json, to_json};
use crate::value::{List, Nesting, Record, Shape, Value, charge, expect_str};

const MAX_DEPTH: usize = 127;
const MAX_DIGITS: usize = 19;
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
            names: Vec::with_capacity(16),
            values: Vec::with_capacity(16),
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
                let text = self.string()?;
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
        let rest = &self.text.as_bytes()[self.at..];
        let negative = rest[0] == b'-';
        let start = usize::from(negative);
        let (mut digits, mut scale) = (0u64, 1u64);
        let mut at = start;
        let mut point = None;
        while let Some(byte) = rest.get(at) {
            match byte {
                b'0'..=b'9' => {
                    digits = digits.wrapping_mul(10).wrapping_add(u64::from(byte - b'0'));
                    if point.is_some() {
                        scale = scale.wrapping_mul(10);
                    }
                }
                b'.' if point.is_none() => point = Some(at),
                b'.' | b'e' | b'E' => return self.long_number(),
                _ => break,
            }
            at += 1;
        }
        let whole = point.unwrap_or(at) - start;
        if whole == 0 || whole > 1 && rest[start] == b'0' || point == Some(at - 1) {
            return None;
        }
        if at - start > MAX_DIGITS {
            return self.long_number();
        }
        self.at += at;
        let size = digits as f64 / scale as f64;
        Some(if negative { -size } else { size })
    }

    fn long_number(&mut self) -> Option<f64> {
        let mut found = Deserializer::from_str(&self.text[self.at..]).into_iter();
        let number = found.next()?.ok()?;
        self.at += found.byte_offset();
        Some(number)
    }

    fn string(&mut self) -> Option<String> {
        let mut found = Deserializer::from_str(&self.text[self.at..]).into_iter();
        let text = found.next()?.ok()?;
        self.at += found.byte_offset();
        Some(text)
    }

    fn name(&mut self) -> Option<Cow<'a, str>> {
        let mut found = Deserializer::from_str(&self.text[self.at..]).into_iter::<&str>();
        if let Some(Ok(name)) = found.next() {
            self.at += found.byte_offset();
            return Some(name.into());
        }
        self.string().map(Cow::from)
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
                let name = self.name()?;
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
    let mut order: Rc<[u32]> = (0..names.len() as u32).collect();
    let name = |&at: &u32| names[at as usize].as_ref();
    Rc::get_mut(&mut order)?.sort_unstable_by_key(name);
    order
        .is_sorted_by(|a, b| name(a) < name(b))
        .then_some(order)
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
