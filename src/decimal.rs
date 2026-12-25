use std::fmt;

use crate::bigint::{Whole, written};
use crate::number::Shape;
use crate::value::{Native, Value, brief, expect_number as number, expect_text as text};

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
    Native {
        name: "decimal_divide#",
        function: decimal_divide,
    },
    Native {
        name: "decimal_format#",
        function: decimal_format,
    },
];

const MOST_PLACES: f64 = 1000.0;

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
    Decimal::parse(digits).ok_or_else(|| {
        format!(
            "'digits' should be a decimal number as text, got {}",
            brief(format_args!("{value:?}"))
        )
    })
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

fn rounded(above: &Whole, below: &Whole, rounding: &Value) -> Result<Whole, String> {
    let (quotient, rest) = above.over(below);
    let negative = above.negative != below.negative;
    let odd = quotient.to_string().ends_with(['1', '3', '5', '7', '9']);
    let half = rest.size().plus(&rest.size()).order(&below.size());
    let away = match text(rounding, "'rounding'")? {
        "half_up" => half.is_ge(),
        "half_even" => half.is_gt() || half.is_eq() && odd,
        "up" => true,
        "down" => false,
        "floor" => negative,
        "ceiling" => !negative,
        _ => {
            return Err(format!(
                "'rounding' should be half_up, half_even, up, down, floor or ceiling, got {}",
                brief(format_args!("{rounding:?}"))
            ));
        }
    };
    if rest.is_zero() || !away {
        return Ok(quotient);
    }
    Ok(quotient.plus(&Whole::new(negative, vec![1])))
}

fn decimal_divide(args: &[Value]) -> Result<Value, String> {
    let (a, b) = (read(&args[0])?, read(&args[1])?);
    let places = number(&args[2], "'places'")?;
    if places.fract() != 0.0 || !(0.0..=MOST_PLACES).contains(&places) {
        return Err(format!(
            "'places' should be a whole number from 0 to {MOST_PLACES}, got {places}"
        ));
    }
    if b.whole.is_zero() {
        return Err("divide needs a number other than 0 to divide by".to_string());
    }
    let places = places as usize;
    let above = shifted(&a.whole, b.places + places);
    let below = shifted(&b.whole, a.places);
    let whole = rounded(&above, &below, &args[3])?;
    written(&Decimal { whole, places })
}

fn decimal_format(args: &[Value]) -> Result<Value, String> {
    let mut amount = read(&args[0])?;
    let shape = Shape::read(&args[1])?;
    if let Some(places) = shape.places {
        let above = shifted(&amount.whole, places);
        let below = shifted(&Whole::new(false, vec![1]), amount.places);
        amount.whole = rounded(&above, &below, &Value::str("half_up"))?;
        amount.places = places;
    }
    Ok(Value::text(shape.write(&amount.written())))
}

#[cfg(test)]
mod tests;
