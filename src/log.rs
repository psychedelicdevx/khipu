use std::cell::RefCell;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde_json::Value as Json;

#[cfg(not(target_arch = "wasm32"))]
use crate::value::expect_text as text;
use crate::value::{Native, Value};

pub static NATIVES: [Native; 3] = [
    Native {
        name: "log#",
        function: log,
    },
    Native {
        name: "log_level#",
        function: set_level,
    },
    Native {
        name: "log_requests#",
        function: set_requests,
    },
];

pub const DEBUG: usize = 0;
pub const INFO: usize = 1;
pub const WARN: usize = 2;
pub const ERROR: usize = 3;
const LEVELS: [&str; 4] = ["debug", "info", "warn", "error"];
const RESERVED: [&str; 4] = ["time", "level", "message", "request"];
#[cfg(not(target_arch = "wasm32"))]
const MAX_ID: usize = 64;

static LOWEST: AtomicUsize = AtomicUsize::new(INFO);
static REQUESTS: AtomicBool = AtomicBool::new(false);

thread_local! {
    static REQUEST: RefCell<Option<Arc<str>>> = const { RefCell::new(None) };
}

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static MINTED: RefCell<Vec<[u8; 8]>> = const { RefCell::new(Vec::new()) };
}

pub fn enter(id: Option<Arc<str>>) -> Option<Arc<str>> {
    REQUEST.with(|request| request.replace(id))
}

pub fn current() -> Option<Arc<str>> {
    REQUEST.with(|request| request.borrow().clone())
}

pub fn requests() -> bool {
    REQUESTS.load(Ordering::Relaxed)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn request_id(offered: Option<&str>) -> Arc<str> {
    match offered {
        Some(id)
            if !id.is_empty()
                && id.len() <= MAX_ID
                && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') =>
        {
            Arc::from(id)
        }
        _ => Arc::from(format!("{:016x}", u64::from_be_bytes(minted())).as_str()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn minted() -> [u8; 8] {
    use ring::rand::SecureRandom;
    MINTED.with_borrow_mut(|left| {
        if left.is_empty() {
            let mut bits = [[0u8; 8]; 32];
            let _ = ring::rand::SystemRandom::new().fill(bits.as_flattened_mut());
            left.extend(bits);
        }
        left.pop().unwrap_or_default()
    })
}

pub fn stamp(millis: u64) -> String {
    let secs = millis / 1000;
    let (year, month, day) = civil(secs);
    let clock = secs % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        clock / 3600,
        clock % 3600 / 60,
        clock % 60,
        millis % 1000
    )
}

pub fn civil(secs: u64) -> (i64, i64, i64) {
    let days = i64::try_from(secs / 86_400).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn now() -> String {
    stamp(crate::record::clock(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| {
                u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
            })
    }))
}

pub fn line(
    time: &str,
    level: usize,
    message: &str,
    request: Option<&str>,
    fields: &[(String, Json)],
) -> String {
    let mut out = format!(
        "{{\"time\":\"{time}\",\"level\":\"{}\",\"message\":{}",
        LEVELS[level],
        Json::from(message)
    );
    if let Some(id) = request {
        let _ = write!(out, ",\"request\":{}", Json::from(id));
    }
    for (name, value) in fields {
        let _ = write!(out, ",{}:{value}", Json::from(name.as_str()));
    }
    out.push_str("}\n");
    out
}

pub fn field(name: &str, value: impl Into<Json>) -> (String, Json) {
    (name.to_string(), value.into())
}

pub fn enabled(level: usize) -> bool {
    level >= LOWEST.load(Ordering::Relaxed)
}

pub fn write(level: usize, message: &str, fields: &[(String, Json)]) {
    if !enabled(level) {
        return;
    }
    let request = current();
    let text = line(&now(), level, message, request.as_deref(), fields);
    let _ = std::io::stderr().lock().write_all(text.as_bytes());
}

#[cfg(not(target_arch = "wasm32"))]
fn level_named(value: &Value, what: &str) -> Result<usize, String> {
    let name = text(value, what)?;
    LEVELS
        .iter()
        .position(|level| *level == name)
        .ok_or_else(|| format!("{what} needs debug, info, warn or error, got '{name}'"))
}

pub fn fields(value: &Value) -> Result<Vec<(String, Json)>, String> {
    let Value::Record(record) = value else {
        return Err(format!(
            "'fields' should be a record, got {}",
            value.type_name()
        ));
    };
    record
        .borrow()
        .iter()
        .map(|(name, value)| {
            if RESERVED.contains(&&**name) {
                return Err(format!(
                    "field '{name}' is one Log writes itself, so give it another name"
                ));
            }
            let json = crate::http::to_json(value)
                .map_err(|error| format!("field '{name}' cannot be logged: {error}"))?;
            Ok((name.to_string(), json))
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn log(args: &[Value]) -> Result<Value, String> {
    let level = level_named(&args[0], "Log")?;
    let message = text(&args[1], "Log")?;
    let fields = fields(&args[2])?;
    write(level, &message, &fields);
    Ok(Value::None)
}

#[cfg(not(target_arch = "wasm32"))]
fn set_level(args: &[Value]) -> Result<Value, String> {
    LOWEST.store(level_named(&args[0], "Log.level")?, Ordering::Relaxed);
    Ok(Value::None)
}

#[cfg(not(target_arch = "wasm32"))]
fn set_requests(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Bool(on) => {
            REQUESTS.store(*on, Ordering::Relaxed);
            Ok(Value::None)
        }
        other => Err(format!(
            "Log.requests needs true or false, got {}",
            other.type_name()
        )),
    }
}

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[Value]) -> Result<Value, String> {
    Err("Log is not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as log;
#[cfg(target_arch = "wasm32")]
use unavailable as set_level;
#[cfg(target_arch = "wasm32")]
use unavailable as set_requests;

#[cfg(test)]
mod tests;
