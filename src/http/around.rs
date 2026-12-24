use super::refusal;
use crate::value::{Value, expect_text as text};

const SHOWN: usize = 100;

pub fn parameter_number(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "parameter")?;
    let given = text(&args[1], "parameter")?;
    let number = given.trim().parse::<f64>().ok();
    number
        .filter(|number| number.is_finite())
        .map(Value::Number)
        .ok_or_else(|| {
            let shown: String = given.chars().take(SHOWN).collect();
            refusal::refuse(
                400,
                format!("the parameter '{name}' should be a number, got '{shown}'"),
            )
        })
}

pub fn parameter_missing(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "Request.param")?;
    Err(format!("the route has no parameter '{name}'"))
}

pub fn request_json(args: &[Value]) -> Result<Value, String> {
    super::json::parse(args).map_err(|message| refusal::refuse(400, message))
}
