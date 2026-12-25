use crate::value::{Native, Value};

#[cfg(not(target_arch = "wasm32"))]
mod message;
#[cfg(not(target_arch = "wasm32"))]
mod natives;

#[cfg(not(target_arch = "wasm32"))]
use natives::{address, encoded, fail, server, source};

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[Value]) -> Result<Value, String> {
    Err("Mail is not available in the playground".to_string())
}
#[cfg(target_arch = "wasm32")]
use unavailable as address;
#[cfg(target_arch = "wasm32")]
use unavailable as encoded;
#[cfg(target_arch = "wasm32")]
use unavailable as fail;
#[cfg(target_arch = "wasm32")]
use unavailable as server;
#[cfg(target_arch = "wasm32")]
use unavailable as source;

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

pub static NATIVES: [Native; 5] = [
    native("mail_source#", source),
    native("mail_address#", address),
    native("mail_server#", server),
    native("mail_encoded#", encoded),
    native("mail_fail#", fail),
];

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
