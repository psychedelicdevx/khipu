use crate::value::{Native, Value, expect_number as number};

pub static NATIVES: &[Native] = &[native("round_to#", round_to)];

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

#[cfg(test)]
mod tests;
