use super::{from_json, to_json};
use crate::value::{Value, expect_text};

pub(super) fn parse(args: &[Value]) -> Result<Value, String> {
    let source = expect_text(&args[0], "Json.parse")?;
    serde_json::from_str(&source)
        .map(from_json)
        .map_err(|error| format!("invalid JSON: {error}"))
}

pub(super) fn stringify(args: &[Value]) -> Result<Value, String> {
    Ok(Value::text(to_json(&args[0])?.to_string()))
}

#[cfg(test)]
mod tests;
