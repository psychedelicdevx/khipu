use std::time::Duration;

use super::body::Body;
use super::refusal;
use crate::value::{Value, expect_text as text};

const LONGEST: f64 = 86400.0;
const SHOWN: usize = 100;

pub fn route_limits(args: &[Value]) -> Result<Value, String> {
    match &args[1] {
        Value::None => {}
        Value::Number(most) if *most >= 0.0 && most.fract() == 0.0 => {
            let Value::Instance(request) = &args[0] else {
                return Err(format!(
                    "a route needs a Request, got {}",
                    args[0].type_name()
                ));
            };
            let len = Body::of(request).len();
            if len as f64 > *most {
                return Err(refusal::refuse(
                    413,
                    format!("the body may have at most {most} bytes, got {len}"),
                ));
            }
        }
        other => {
            return Err(format!(
                "'max_body' of a route should be a whole number from 0 up, got {other:?}"
            ));
        }
    }
    match &args[2] {
        Value::None => {}
        Value::Number(seconds) if *seconds > 0.0 && *seconds <= LONGEST => {
            if !crate::record::replaying() {
                refusal::until(Some(Duration::from_secs_f64(*seconds)));
            }
        }
        other => {
            return Err(format!(
                "'timeout' of a route should be a number of seconds above 0 and up to 86400, got {other:?}"
            ));
        }
    }
    Ok(Value::None)
}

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
