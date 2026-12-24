use std::cmp::Ordering;
use std::fmt;

use crate::value::{Native, Value, expect_number as number, expect_text as text};

pub static NATIVES: &[Native] = &[
    native("big#", big),
    native("big_of#", big_of),
    native("big_parse#", big_parse),
];

const BASE: u32 = 1_000_000_000;
const WIDTH: usize = 9;
pub const MOST_DIGITS: usize = 1_000_000;

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    pub negative: bool,
    limbs: Vec<u32>,
}

fn trimmed(mut limbs: Vec<u32>) -> Vec<u32> {
    while limbs.last() == Some(&0) {
        limbs.pop();
    }
    limbs
}

fn compare(a: &[u32], b: &[u32]) -> Ordering {
    a.len()
        .cmp(&b.len())
        .then_with(|| a.iter().rev().cmp(b.iter().rev()))
}

fn add(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (long, short) = if a.len() < b.len() { (b, a) } else { (a, b) };
    let mut out = Vec::with_capacity(long.len() + 1);
    let mut carry = 0;
    for (at, limb) in long.iter().enumerate() {
        let sum = limb + short.get(at).copied().unwrap_or(0) + carry;
        carry = u32::from(sum >= BASE);
        out.push(sum - carry * BASE);
    }
    if carry > 0 {
        out.push(carry);
    }
    out
}

fn take_away(from: &mut [u32], other: &[u32]) {
    let mut borrow = 0;
    for (at, limb) in from.iter_mut().enumerate() {
        if at >= other.len() && borrow == 0 {
            return;
        }
        let less = other.get(at).copied().unwrap_or(0) + borrow;
        borrow = u32::from(*limb < less);
        *limb = *limb + borrow * BASE - less;
    }
}

impl Whole {
    pub fn new(negative: bool, limbs: Vec<u32>) -> Whole {
        let limbs = trimmed(limbs);
        Whole {
            negative: negative && !limbs.is_empty(),
            limbs,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    pub fn parse(written: &str) -> Option<Whole> {
        let (negative, digits) = match written.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, written.strip_prefix('+').unwrap_or(written)),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let limbs = digits.as_bytes().rchunks(WIDTH).map(|chunk| {
            chunk
                .iter()
                .fold(0, |limb, digit| limb * 10 + u32::from(digit - b'0'))
        });
        Some(Whole::new(negative, limbs.collect()))
    }

    pub fn plus(&self, other: &Whole) -> Whole {
        if self.negative == other.negative {
            return Whole::new(self.negative, add(&self.limbs, &other.limbs));
        }
        let (large, small) = if compare(&self.limbs, &other.limbs).is_lt() {
            (other, self)
        } else {
            (self, other)
        };
        let mut limbs = large.limbs.clone();
        take_away(&mut limbs, &small.limbs);
        Whole::new(large.negative, limbs)
    }

    pub fn negated(&self) -> Whole {
        Whole::new(!self.negative, self.limbs.clone())
    }

    pub fn order(&self, other: &Whole) -> Ordering {
        match (self.negative, other.negative) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => compare(&self.limbs, &other.limbs),
            (true, true) => compare(&other.limbs, &self.limbs),
        }
    }
}

impl fmt::Display for Whole {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Some((top, rest)) = self.limbs.split_last() else {
            return write!(f, "0");
        };
        write!(f, "{}{top}", if self.negative { "-" } else { "" })?;
        rest.iter()
            .rev()
            .try_for_each(|limb| write!(f, "{limb:09}"))
    }
}

fn read(value: &Value) -> Result<Whole, String> {
    let digits = text(value, "BigInt")?;
    Whole::parse(digits)
        .ok_or_else(|| format!("'digits' should be a whole number as text, got {value:?}"))
}

pub fn written(found: &impl ToString) -> Result<Value, String> {
    let digits = found.to_string();
    if digits.len() > MOST_DIGITS + 2 {
        return Err(format!(
            "the result should be a number of at most {MOST_DIGITS} digits, got {}",
            digits.len()
        ));
    }
    Ok(Value::text(digits))
}

fn big(args: &[Value]) -> Result<Value, String> {
    let (a, b) = (read(&args[1])?, read(&args[2])?);
    let found = match text(&args[0], "BigInt")? {
        "add" => a.plus(&b),
        "subtract" => a.plus(&b.negated()),
        _ => return Ok(Value::Number(f64::from(a.order(&b) as i8))),
    };
    written(&found)
}

fn big_of(args: &[Value]) -> Result<Value, String> {
    let n = number(&args[0], "BigInt.of")?;
    if n.fract() != 0.0 {
        return Err(format!("BigInt.of needs a whole number, got {n}"));
    }
    Ok(Value::text(format!("{:.0}", n + 0.0)))
}

fn big_parse(args: &[Value]) -> Result<Value, String> {
    match Whole::parse(text(&args[0], "BigInt.parse")?.trim()) {
        Some(found) => written(&found),
        None => Ok(Value::None),
    }
}

#[cfg(test)]
mod tests;
