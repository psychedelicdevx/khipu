use std::fmt;

use crate::bigint::{Whole, written};
use crate::value::{Native, Value, expect_number as number, expect_text as text};

pub static NATIVES: &[Native] = &[
    Native {
        name: "decimal#",
        function: decimal,
    },
    Native {
        name: "decimal_of#",
        function: decimal_of,
    },
    Native {
        name: "decimal_parse#",
        function: decimal_parse,
    },
];

struct Decimal {
    whole: Whole,
    places: usize,
}

fn shifted(whole: &Whole, places: usize) -> Whole {
    if places == 0 {
        return whole.clone();
    }
    let digits = format!("{whole}{}", "0".repeat(places));
    Whole::parse(&digits).unwrap_or_else(|| whole.clone())
}

impl Decimal {
    fn parse(written: &str) -> Option<Decimal> {
        let (before, after) = written.split_once('.').unwrap_or((written, "0"));
        if !before.ends_with(|c: char| c.is_ascii_digit())
            || after.is_empty()
            || !after.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let after = after.trim_end_matches('0');
        Some(Decimal {
            whole: Whole::parse(&format!("{before}{after}"))?,
            places: after.len(),
        })
    }

    fn aligned(&self, other: &Decimal) -> (Whole, Whole, usize) {
        let places = self.places.max(other.places);
        (
            shifted(&self.whole, places - self.places),
            shifted(&other.whole, places - other.places),
            places,
        )
    }

    fn written(&self) -> String {
        let digits = self.whole.to_string();
        let (sign, digits) = match digits.strip_prefix('-') {
            Some(digits) => ("-", digits),
            None => ("", &*digits),
        };
        if self.places == 0 {
            return format!("{sign}{digits}");
        }
        let digits = format!("{digits:0>width$}", width = self.places + 1);
        let (before, after) = digits.split_at(digits.len() - self.places);
        format!("{sign}{before}.{after}")
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let digits = self.written();
        if self.places == 0 {
            return write!(f, "{digits}");
        }
        write!(f, "{}", digits.trim_end_matches('0').trim_end_matches('.'))
    }
}

fn read(value: &Value) -> Result<Decimal, String> {
    let digits = text(value, "Decimal")?;
    Decimal::parse(digits)
        .ok_or_else(|| format!("'digits' should be a decimal number as text, got {value:?}"))
}

fn decimal(args: &[Value]) -> Result<Value, String> {
    let (a, b) = (read(&args[1])?, read(&args[2])?);
    let what = text(&args[0], "Decimal")?;
    if what == "multiply" {
        return written(&Decimal {
            whole: a.whole.times(&b.whole),
            places: a.places + b.places,
        });
    }
    let (x, y, places) = a.aligned(&b);
    let whole = match what {
        "add" => x.plus(&y),
        "subtract" => x.plus(&y.negated()),
        _ => return Ok(Value::Number(f64::from(x.order(&y) as i8))),
    };
    written(&Decimal { whole, places })
}

fn decimal_of(args: &[Value]) -> Result<Value, String> {
    let n = number(&args[0], "Decimal.of")?;
    if !n.is_finite() {
        return Err(format!("Decimal.of needs a finite number, got {n}"));
    }
    Ok(Value::text((n + 0.0).to_string()))
}

fn decimal_parse(args: &[Value]) -> Result<Value, String> {
    match Decimal::parse(text(&args[0], "Decimal.parse")?.trim()) {
        Some(found) => written(&found),
        None => Ok(Value::None),
    }
}

#[cfg(test)]
mod tests;
