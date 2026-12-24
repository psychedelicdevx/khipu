use crate::value::{Native, Value};

#[cfg(not(target_arch = "wasm32"))]
mod message;
#[cfg(not(target_arch = "wasm32"))]
mod natives;

#[cfg(not(target_arch = "wasm32"))]
use natives::source;

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[Value]) -> Result<Value, String> {
    Err("Mail is not available in the playground".to_string())
}
#[cfg(target_arch = "wasm32")]
use unavailable as source;

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

pub static NATIVES: [Native; 1] = [
    native("mail_source#", source),
];

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
