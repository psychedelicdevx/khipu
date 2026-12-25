use std::cmp::Ordering;
use std::fmt;

use crate::value::{Native, Value, brief, expect_number as number, expect_text as text};

pub static NATIVES: &[Native] = &[
    native("big#", big),
    native("big_of#", big_of),
    native("big_parse#", big_parse),
    native("big_power#", big_power),
    native("big_power_mod#", big_power_mod),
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

const SHORT: usize = 40;

fn add_at(out: &mut [u32], at: usize, more: &[u32]) {
    let mut carry = 0;
    for (place, limb) in out[at..].iter_mut().enumerate() {
        if place >= more.len() && carry == 0 {
            return;
        }
        let sum = *limb + more.get(place).copied().unwrap_or(0) + carry;
        carry = u32::from(sum >= BASE);
        *limb = sum - carry * BASE;
    }
}

fn multiply(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (long, short) = if a.len() < b.len() { (b, a) } else { (a, b) };
    let mut out = vec![0; long.len() + short.len()];
    if short.len() < SHORT {
        for (at, x) in short.iter().enumerate() {
            let mut carry = 0;
            for (place, y) in out[at..].iter_mut().zip(long) {
                let sum = u64::from(*place) + u64::from(*x) * u64::from(*y) + carry;
                *place = (sum % u64::from(BASE)) as u32;
                carry = sum / u64::from(BASE);
            }
            out[at + long.len()] = carry as u32;
        }
        return trimmed(out);
    }
    let half = long.len().div_ceil(2);
    if short.len() <= half {
        for (at, part) in long.chunks(short.len()).enumerate() {
            add_at(&mut out, at * short.len(), &multiply(part, short));
        }
        return trimmed(out);
    }
    let ((a_low, a_high), (b_low, b_high)) = (long.split_at(half), short.split_at(half));
    let low = multiply(a_low, b_low);
    let high = multiply(a_high, b_high);
    let mut middle = multiply(&add(a_low, a_high), &add(b_low, b_high));
    take_away(&mut middle, &low);
    take_away(&mut middle, &high);
    add_at(&mut out, 0, &low);
    add_at(&mut out, half, &trimmed(middle));
    add_at(&mut out, 2 * half, &high);
    trimmed(out)
}

fn divide_small(a: &[u32], b: u32) -> (Vec<u32>, u32) {
    let mut out = vec![0; a.len()];
    let mut rest = 0;
    for (at, limb) in a.iter().enumerate().rev() {
        let here = rest * u64::from(BASE) + u64::from(*limb);
        out[at] = (here / u64::from(b)) as u32;
        rest = here % u64::from(b);
    }
    (trimmed(out), rest as u32)
}

fn divide(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if compare(a, b).is_lt() {
        return (Vec::new(), a.to_vec());
    }
    let size = b.len();
    if size == 1 {
        let (quotient, rest) = divide_small(a, b[0]);
        return (quotient, trimmed(vec![rest]));
    }
    let scale = BASE / (b[size - 1] + 1);
    let mut rest = multiply(a, &[scale]);
    rest.resize(a.len() + 1, 0);
    let b = multiply(b, &[scale]);
    let base = u64::from(BASE);
    let (top, next) = (u64::from(b[size - 1]), u64::from(b[size - 2]));
    let mut quotient = vec![0; a.len() - size + 1];
    for at in (0..quotient.len()).rev() {
        let here = u64::from(rest[at + size]) * base + u64::from(rest[at + size - 1]);
        let (mut guess, mut left) = (here / top, here % top);
        while guess >= base || guess * next > left * base + u64::from(rest[at + size - 2]) {
            guess -= 1;
            left += top;
            if left >= base {
                break;
            }
        }
        let mut carry = 0;
        for (limb, less) in rest[at..].iter_mut().zip(b.iter().chain(&[0])) {
            let less = guess * u64::from(*less) + carry;
            let low = (less % base) as u32;
            let borrow = u32::from(*limb < low);
            *limb = *limb + borrow * BASE - low;
            carry = less / base + u64::from(borrow);
        }
        if carry > 0 {
            guess -= 1;
            add_at(&mut rest[at..=at + size], 0, &b);
        }
        quotient[at] = guess as u32;
    }
    let (rest, _) = divide_small(&trimmed(rest), scale);
    (trimmed(quotient), rest)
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

    pub fn times(&self, other: &Whole) -> Whole {
        Whole::new(
            self.negative != other.negative,
            multiply(&self.limbs, &other.limbs),
        )
    }

    pub fn over(&self, other: &Whole) -> (Whole, Whole) {
        let (quotient, rest) = divide(&self.limbs, &other.limbs);
        (
            Whole::new(self.negative != other.negative, quotient),
            Whole::new(self.negative, rest),
        )
    }

    fn common(self, other: Whole) -> Whole {
        let (mut a, mut b) = (self, other);
        while !b.is_zero() {
            let rest = a.over(&b).1;
            a = std::mem::replace(&mut b, rest);
        }
        Whole::new(false, a.limbs)
    }

    pub fn negated(&self) -> Whole {
        Whole::new(!self.negative, self.limbs.clone())
    }

    pub fn size(&self) -> Whole {
        Whole::new(false, self.limbs.clone())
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
    Whole::parse(digits).ok_or_else(|| {
        format!(
            "'digits' should be a whole number as text, got {}",
            brief(format_args!("{value:?}"))
        )
    })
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
        what @ ("divide" | "remainder") if b.is_zero() => {
            return Err(format!("{what} needs a number other than 0 to divide by"));
        }
        "divide" => a.over(&b).0,
        "remainder" => a.over(&b).1,
        "gcd" => a.common(b),
        "add" => a.plus(&b),
        "subtract" => a.plus(&b.negated()),
        "multiply" => a.times(&b),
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

fn big_power(args: &[Value]) -> Result<Value, String> {
    let mut square = read(&args[0])?;
    let mut exponent = number(&args[1], "power")? as u64;
    let top = square.limbs.last().copied().unwrap_or(1);
    let size = (square.limbs.len().max(1) - 1) as f64 * WIDTH as f64 + f64::from(top).log10();
    if size * exponent as f64 > MOST_DIGITS as f64 {
        return Err(format!(
            "power would make a number of more than {MOST_DIGITS} digits"
        ));
    }
    if square.limbs == [1] {
        exponent %= 2;
    }
    let mut found = Whole::new(false, vec![1]);
    while exponent > 0 {
        if exponent % 2 == 1 {
            found = found.times(&square);
        }
        exponent /= 2;
        if exponent > 0 {
            square = square.times(&square);
        }
    }
    written(&found)
}

const LONGEST_MODULUS: usize = 5000;

fn big_power_mod(args: &[Value]) -> Result<Value, String> {
    let (base, exponent, modulus) = (read(&args[0])?, read(&args[1])?, read(&args[2])?);
    if exponent.negative {
        return Err(format!(
            "power_mod needs an exponent of 0 or more, got {}",
            brief(&exponent)
        ));
    }
    if modulus.negative || modulus.is_zero() {
        return Err(format!(
            "power_mod needs a modulus above 0, got {}",
            brief(&modulus)
        ));
    }
    for part in [&base, &exponent, &modulus] {
        if part.limbs.len() > LONGEST_MODULUS.div_ceil(WIDTH) {
            return Err(format!(
                "power_mod needs numbers of at most {LONGEST_MODULUS} digits"
            ));
        }
    }
    let within = |n: Whole| n.over(&modulus).1;
    let mut bits = Vec::new();
    let mut left = exponent.limbs;
    while !left.is_empty() {
        let (half, bit) = divide_small(&left, 2);
        bits.push(bit == 1);
        left = half;
    }
    let base = within(within(base).plus(&modulus));
    let mut found = within(Whole::new(false, vec![1]));
    for bit in bits.into_iter().rev() {
        found = within(found.times(&found));
        if bit {
            found = within(found.times(&base));
        }
    }
    written(&found)
}

#[cfg(test)]
mod tests;
