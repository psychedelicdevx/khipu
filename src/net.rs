use crate::value::{Native, Value};

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

pub static NATIVES: [Native; 16] = [
    native("net_connect#", connect),
    native("net_resolve#", resolve),
    native("net_start_tls#", start_tls),
    native("net_read#", read),
    native("net_read_exact#", read_exact),
    native("net_read_line#", read_line),
    native("net_write#", write),
    native("net_timeout#", timeout),
    native("net_max_line#", max_line),
    native("net_problem#", problem),
    native("net_close#", close),
    native("net_listen#", listen),
    native("net_accept#", accept),
    native("net_serves#", serves),
    native("net_handle#", handle),
    native("net_finish#", finish),
];

#[cfg(target_arch = "wasm32")]
macro_rules! unavailable {
    ($($name:ident)*) => {
        $(fn $name(_: &[Value]) -> Result<Value, String> {
            Err("Net is not available in the playground".to_string())
        })*
    };
}
#[cfg(target_arch = "wasm32")]
unavailable!(connect resolve start_tls read read_exact read_line write timeout max_line problem close listen accept serves handle finish);

#[cfg(not(target_arch = "wasm32"))]
mod listener;
#[cfg(not(target_arch = "wasm32"))]
mod natives;
#[cfg(not(target_arch = "wasm32"))]
mod socket;
#[cfg(not(target_arch = "wasm32"))]
mod wait;

#[cfg(not(target_arch = "wasm32"))]
use natives::*;

#[cfg(not(target_arch = "wasm32"))]
fn lock<T: ?Sized>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
