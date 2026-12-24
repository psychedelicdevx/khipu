use crate::value::{Native, Value, expect_number as number, expect_text as text};

pub static NATIVES: &[Native] = &[
    native("round_to#", round_to),
    native("format_number#", format_number),
    native("to_base#", to_base),
    native("parse_base#", parse_base),
];

const MAX_WHOLE: f64 = 9_007_199_254_740_991.0;

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

fn fixed(x: f64, places: usize) -> String {
    let halfway = x.fract() != 0.0 && (x * 2f64.powi(places as i32 + 1)).fract() == 0.0;
    let x = match x {
        x if halfway && x > 0.0 => x.next_up(),
        x if halfway => x.next_down(),
        x => x,
    };
    let text = format!("{x:.places$}");
    match text.strip_prefix('-') {
        Some(zero) if !zero.contains(|c: char| ('1'..='9').contains(&c)) => zero.to_string(),
        _ => text,
    }
}

fn round_to(args: &[Value]) -> Result<Value, String> {
    let x = number(&args[0], "round_to")?;
    let places = number(&args[1], "round_to")?;
    if places.fract() != 0.0 {
        return Err(format!("round_to needs a whole number, got {places}"));
    }
    if !x.is_finite() || places > 400.0 {
        return Ok(args[0].clone());
    }
    if places >= 0.0 {
        let rounded = fixed(x, places as usize).parse();
        return Ok(Value::Number(rounded.unwrap_or(x)));
    }
    let unit = 10f64.powi(-places.max(-400.0) as i32);
    if unit.is_infinite() {
        return Ok(Value::Number(0.0));
    }
    Ok(Value::Number((x / unit).round() * unit))
}

pub struct Shape {
    pub places: Option<usize>,
    group: String,
    point: String,
}

impl Shape {
    pub fn read(options: &Value) -> Result<Shape, String> {
        let Value::Record(options) = options else {
            return Err(format!(
                "'options' should be a record, got {}",
                options.type_name()
            ));
        };
        let mut shape = Shape {
            places: None,
            group: String::new(),
            point: ".".to_string(),
        };
        for (name, value) in options.borrow().iter() {
            match (&**name, value) {
                ("places", Value::Number(n)) if n.fract() == 0.0 && (0.0..=100.0).contains(n) => {
                    shape.places = Some(*n as usize);
                }
                ("places", other) => {
                    return Err(format!(
                        "'places' should be a whole number from 0 to 100, got {other:?}"
                    ));
                }
                ("group", Value::Str(text)) => shape.group = text.to_string(),
                ("point", Value::Str(text)) => shape.point = text.to_string(),
                ("group" | "point", other) => {
                    return Err(format!(
                        "'{name}' should be a string, got {}",
                        other.type_name()
                    ));
                }
                _ => {
                    return Err(format!(
                        "'{name}' should be one of places, group and point, the options of format_with"
                    ));
                }
            }
        }
        Ok(shape)
    }

    pub fn write(&self, digits: &str) -> String {
        let (sign, digits) = match digits.strip_prefix('-') {
            Some(digits) => ("-", digits),
            None => ("", digits),
        };
        let (whole, rest) = digits.split_once('.').unwrap_or((digits, ""));
        let mut out = String::from(sign);
        for (at, digit) in whole.char_indices() {
            if at > 0 && (whole.len() - at) % 3 == 0 {
                out.push_str(&self.group);
            }
            out.push(digit);
        }
        if !rest.is_empty() {
            out.push_str(&self.point);
            out.push_str(rest);
        }
        out
    }
}

fn format_number(args: &[Value]) -> Result<Value, String> {
    let x = number(&args[0], "format")?;
    let shape = Shape::read(&args[1])?;
    if !x.is_finite() {
        return Ok(Value::text(x.to_string()));
    }
    let digits = match shape.places {
        Some(places) => fixed(x, places),
        None => x.to_string(),
    };
    Ok(Value::text(shape.write(&digits)))
}

fn base(value: &Value, what: &str) -> Result<u32, String> {
    let base = number(value, what)?;
    if base.fract() != 0.0 || !(2.0..=36.0).contains(&base) {
        return Err(format!("{what} needs a base from 2 to 36, got {base}"));
    }
    Ok(base as u32)
}

fn to_base(args: &[Value]) -> Result<Value, String> {
    let x = number(&args[0], "to_base")?;
    let base = base(&args[1], "to_base")?;
    if x.fract() != 0.0 || x.abs() > MAX_WHOLE {
        return Err(format!(
            "to_base needs a whole number of at most {MAX_WHOLE}, got {x}"
        ));
    }
    let mut rest = x.abs() as u64;
    let mut digits = Vec::new();
    while rest > 0 || digits.is_empty() {
        digits.extend(char::from_digit((rest % u64::from(base)) as u32, base));
        rest /= u64::from(base);
    }
    if x < 0.0 {
        digits.push('-');
    }
    Ok(Value::text(digits.iter().rev().collect()))
}

fn parse_base(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "Number.parse")?.trim();
    let base = base(&args[1], "Number.parse")?;
    let (sign, digits) = match whole.strip_prefix('-') {
        Some(digits) => (-1.0, digits),
        None => (1.0, whole.strip_prefix('+').unwrap_or(whole)),
    };
    let found = Some(digits)
        .filter(|digits| digits.chars().all(|c| c.is_digit(base)))
        .and_then(|digits| u64::from_str_radix(digits, base).ok())
        .map(|n| n as f64)
        .filter(|n| *n <= MAX_WHOLE);
    Ok(found.map_or(Value::None, |n| Value::Number(sign * n)))
}

#[cfg(test)]
mod tests;
