use std::cell::RefCell;
use std::rc::Rc;

use crate::value::{Instance, Native, StructDef, Value, charge, expect_text as text};

mod charset;
mod parser;
mod pike;
mod program;
mod sweep;

use pike::NOWHERE;
use program::Programs;

const KEPT: usize = 32;
const SHOWN: usize = 20;
const PATIENCE: usize = 16;

pub static NATIVES: [Native; 8] = [
    native("regex_check#", check_native),
    native("regex_matches#", matches),
    native("regex_find#", find),
    native("regex_find_all#", find_all),
    native("regex_group#", group),
    native("regex_replace#", replace),
    native("regex_split#", split),
    native("regex_escape#", escape),
];

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

type Slots = Vec<usize>;

#[derive(Debug)]
struct Regex {
    names: Vec<Option<String>>,
    programs: Programs,
    first: String,
    needed: String,
    only_text: bool,
}

impl Regex {
    fn new(pattern: &str) -> Result<Regex, String> {
        let parsed = parser::parse(pattern).map_err(|wrong| {
            let rest = || pattern.chars().skip(wrong.at);
            let shown: String = rest().take_while(|&c| c != '\n').take(SHOWN).collect();
            let more = if rest().nth(SHOWN).is_some() {
                "..."
            } else {
                ""
            };
            let message = wrong.message;
            format!(
                "wrong pattern at character {}, '{shown}{more}': {message}",
                wrong.at + 1
            )
        })?;
        let programs = program::compile(&parsed).map_err(|_| {
            "wrong pattern: it is too large once its counted repeats are written out".to_string()
        })?;
        let mut first = String::new();
        let whole = parsed.node.first_text(&mut first);
        Ok(Regex {
            only_text: whole && programs.forward.search as usize == first.chars().count() + 1,
            needed: parsed.node.needed_text(),
            names: parsed.names,
            programs,
            first,
        })
    }

    fn search(&self, text: &str, from: usize) -> (Option<Slots>, usize) {
        let ahead = text[from..].find(&self.needed);
        charge(ahead.unwrap_or(text.len() - from));
        let Some(ahead) = ahead else {
            return (None, text.len());
        };
        if self.only_text && !self.needed.is_empty() {
            let start = from + ahead;
            let end = start + self.needed.len();
            return (Some(vec![start, end]), end);
        }
        let Programs { forward, classes } = &self.programs;
        pike::run(forward, classes, text, from, &self.first)
    }

    fn find(&self, text: &str, from: usize) -> Option<Slots> {
        self.search(text, from).0
    }

    fn each(
        &self,
        text: &str,
        mut see: impl FnMut(Slots) -> Result<(), String>,
    ) -> Result<(), String> {
        self.each_within(text, text.len().saturating_mul(PATIENCE), &mut see)
    }

    fn each_within(
        &self,
        text: &str,
        mut patience: usize,
        see: &mut dyn FnMut(Slots) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut from = 0;
        while let (Some(slots), read) = self.search(text, from) {
            let (start, end) = (slots[0], slots[1]);
            see(slots)?;
            from = end;
            if start == end {
                match text[end..].chars().next() {
                    Some(c) => from += c.len_utf8(),
                    None => break,
                }
            }
            match patience.checked_sub(read - end) {
                Some(left) => patience = left,
                None => {
                    let Programs { forward, classes } = &self.programs;
                    return sweep::each(forward, classes, text, from, see);
                }
            }
        }
        Ok(())
    }

    fn group(&self, name: &str) -> Result<usize, String> {
        let index = match name.parse::<usize>() {
            Ok(index) => (index < self.names.len()).then_some(index),
            Err(_) => self
                .names
                .iter()
                .position(|known| known.as_deref() == Some(name)),
        };
        index.ok_or_else(|| format!("the pattern has no group '{name}'"))
    }
}

pub fn check(pattern: &str) -> Result<(), String> {
    Regex::new(pattern).map(|_| ())
}

thread_local! {
    static RECENT: RefCell<Vec<(Rc<String>, Rc<Regex>)>> = const { RefCell::new(Vec::new()) };
}

fn regex(pattern: &Value) -> Result<Rc<Regex>, String> {
    let Value::Str(pattern) = pattern else {
        let found = pattern.type_name();
        return Err(format!("Regex.compile needs a string, got {found}"));
    };
    RECENT.with_borrow_mut(|recent| {
        let known = recent
            .iter()
            .position(|(known, _)| Rc::ptr_eq(known, pattern) || known == pattern);
        match known {
            Some(0) => {}
            Some(at) => recent[..=at].rotate_right(1),
            None => {
                charge(pattern.len());
                let made = Rc::new(Regex::new(pattern)?);
                recent.truncate(KEPT - 1);
                recent.insert(0, (Rc::clone(pattern), made));
            }
        }
        Ok(Rc::clone(&recent[0].1))
    })
}

struct Matches<'a> {
    def: &'a Rc<StructDef>,
    pattern: &'a Value,
    text: &'a str,
    seen: (usize, usize),
}

impl<'a> Matches<'a> {
    fn new(args: &'a [Value]) -> Result<Matches<'a>, String> {
        let [Value::StructDef(def), pattern, text] = args else {
            return Err("internal error: a match needs its struct".to_string());
        };
        Ok(Matches {
            def,
            pattern,
            text: self::text(text, "Regex.find")?,
            seen: (0, 0),
        })
    }

    fn place(&mut self, at: usize) -> Value {
        let (byte, chars) = self.seen;
        self.seen = (at, chars + self.text[byte..at].chars().count());
        Value::Number(self.seen.1 as f64)
    }

    fn make(&mut self, slots: &[usize]) -> Value {
        let groups: Vec<Value> = slots
            .chunks(2)
            .map(|slot| match slot {
                [start, end] if *end != NOWHERE => Value::str(&self.text[*start..*end]),
                _ => Value::None,
            })
            .collect();
        let whole = groups[0].clone();
        let (start, end) = (self.place(slots[0]), self.place(slots[1]));
        let fields = vec![whole, start, end, Value::list(groups), self.pattern.clone()];
        Value::instance(Instance::new(Rc::clone(self.def), fields))
    }
}

fn check_native(args: &[Value]) -> Result<Value, String> {
    regex(&args[0]).map(|_| Value::None)
}

fn matches(args: &[Value]) -> Result<Value, String> {
    let regex = regex(&args[0])?;
    let text = text(&args[1], "Regex.matches")?;
    Ok(Value::Bool(regex.find(text, 0).is_some()))
}

fn find(args: &[Value]) -> Result<Value, String> {
    let mut matches = Matches::new(args)?;
    let found = regex(matches.pattern)?.find(matches.text, 0);
    Ok(found.map_or(Value::None, |slots| matches.make(&slots)))
}

fn find_all(args: &[Value]) -> Result<Value, String> {
    let mut matches = Matches::new(args)?;
    let mut all = Vec::new();
    regex(matches.pattern)?.each(matches.text, |slots| {
        all.push(matches.make(&slots));
        Ok(())
    })?;
    Ok(Value::list(all))
}

fn group(args: &[Value]) -> Result<Value, String> {
    let index = regex(&args[0])?.group(text(&args[2], "Match.group")?)?;
    match &args[1] {
        Value::List(groups) => Ok(groups.borrow().get(index).unwrap_or(Value::None)),
        other => Err(format!(
            "Match.group needs a list, got {}",
            other.type_name()
        )),
    }
}

enum Piece<'a> {
    Text(&'a str),
    Group(usize),
}

fn pieces<'a>(regex: &Regex, with: &'a str) -> Result<Vec<Piece<'a>>, String> {
    let mut pieces = Vec::new();
    let mut rest = with;
    while let Some(at) = rest.find('$') {
        pieces.push(Piece::Text(&rest[..at]));
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix('$') {
            pieces.push(Piece::Text("$"));
            rest = after;
        } else if let Some(after) = rest.strip_prefix('{') {
            let Some((name, after)) = after.split_once('}') else {
                return Err(format!("'${{' is never closed in the replacement '{with}'"));
            };
            pieces.push(Piece::Group(regex.group(name)?));
            rest = after;
        } else {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                pieces.push(Piece::Text("$"));
            } else {
                pieces.push(Piece::Group(regex.group(&rest[..digits])?));
                rest = &rest[digits..];
            }
        }
    }
    pieces.push(Piece::Text(rest));
    Ok(pieces)
}

fn replace(args: &[Value]) -> Result<Value, String> {
    let regex = regex(&args[0])?;
    let text = self::text(&args[1], "Regex.replace")?;
    let pieces = pieces(&regex, self::text(&args[2], "Regex.replace")?)?;
    let mut made = String::new();
    let mut copied = 0;
    regex.each(text, |slots| {
        made.push_str(&text[copied..slots[0]]);
        copied = slots[1];
        for piece in &pieces {
            match piece {
                Piece::Text(piece) => made.push_str(piece),
                Piece::Group(index) if slots[index * 2 + 1] != NOWHERE => {
                    made.push_str(&text[slots[index * 2]..slots[index * 2 + 1]]);
                }
                Piece::Group(_) => {}
            }
        }
        if made.len() > 1 << 30 {
            return Err("Regex.replace would make a string longer than 1 GB".to_string());
        }
        Ok(())
    })?;
    made.push_str(&text[copied..]);
    made.shrink_to_fit();
    Ok(Value::text(made))
}

fn split(args: &[Value]) -> Result<Value, String> {
    let regex = regex(&args[0])?;
    let text = self::text(&args[1], "Regex.split")?;
    let mut parts = Vec::new();
    let mut copied = 0;
    regex.each(text, |slots| {
        let (start, end) = (slots[0], slots[1]);
        if start < end || (copied < start && end < text.len()) {
            parts.push(Value::str(&text[copied..start]));
            copied = end;
        }
        Ok(())
    })?;
    parts.push(Value::str(&text[copied..]));
    Ok(Value::list(parts))
}

fn escape(args: &[Value]) -> Result<Value, String> {
    let mut escaped = String::new();
    for c in text(&args[0], "Regex.escape")?.chars() {
        if c.is_ascii_punctuation() && c != '_' || c.is_whitespace() {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    Ok(Value::text(escaped))
}

#[cfg(test)]
mod tests;
