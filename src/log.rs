use std::cell::RefCell;
use std::io::{IsTerminal as _, Write as _};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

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
const MOST: usize = 4096;
const HOLD: Duration = Duration::from_millis(1);

static LOWEST: AtomicUsize = AtomicUsize::new(INFO);
static REQUESTS: AtomicBool = AtomicBool::new(false);
static LEFT: Mutex<Left> = Mutex::new(Left {
    lines: Vec::new(),
    written: 0,
});
static HELD: AtomicBool = AtomicBool::new(false);
static WAKE: Condvar = Condvar::new();

struct Left {
    lines: Vec<u8>,
    written: u64,
}

fn left() -> std::sync::MutexGuard<'static, Left> {
    LEFT.lock().unwrap_or_else(PoisonError::into_inner)
}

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

fn now() -> u64 {
    crate::record::clock(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| {
                u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
            })
    })
}

fn quote(out: &mut Vec<u8>, text: &str) {
    let _ = serde_json::to_writer(out, text);
}

fn line(
    out: &mut Vec<u8>,
    time: &str,
    level: usize,
    message: &str,
    request: Option<&str>,
    fields: &[u8],
) {
    out.extend_from_slice(b"{\"time\":\"");
    out.extend_from_slice(time.as_bytes());
    out.extend_from_slice(b"\",\"level\":\"");
    out.extend_from_slice(LEVELS[level].as_bytes());
    out.extend_from_slice(b"\",\"message\":");
    quote(out, message);
    if let Some(id) = request {
        out.extend_from_slice(b",\"request\":");
        quote(out, id);
    }
    out.extend_from_slice(fields);
    out.extend_from_slice(b"}\n");
}

fn written(fields: &[(String, Json)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, value) in fields {
        out.push(b',');
        quote(&mut out, name);
        let _ = write!(out, ":{value}");
    }
    out
}

pub fn field(name: &str, value: impl Into<Json>) -> (String, Json) {
    (name.to_string(), value.into())
}

pub fn enabled(level: usize) -> bool {
    level >= LOWEST.load(Ordering::Relaxed)
}

pub fn write(level: usize, message: &str, fields: &[(String, Json)]) {
    if enabled(level) {
        send(level, message, &written(fields), false);
    }
}

pub fn asked(method: &str, path: &str) -> Vec<u8> {
    let mut fields = Vec::with_capacity(method.len() + path.len() + 64);
    fields.extend_from_slice(b",\"method\":");
    quote(&mut fields, method);
    fields.extend_from_slice(b",\"path\":");
    quote(&mut fields, path);
    fields
}

fn answered(fields: &mut Vec<u8>, status: u16, ms: f64) {
    let _ = write!(fields, ",\"status\":{status},\"ms\":{}", Json::from(ms));
}

pub fn served(mut fields: Vec<u8>, status: u16, ms: f64) {
    if enabled(INFO) {
        answered(&mut fields, status, ms);
        send(INFO, "served a request", &fields, true);
    }
}

fn send(level: usize, message: &str, fields: &[u8], hold: bool) {
    let request = current();
    let mut left = left();
    let millis = now();
    let time = stamp(millis);
    let request = request.as_deref();
    line(&mut left.lines, &time, level, message, request, fields);
    if hold && left.lines.len() < MOST {
        if HELD.load(Ordering::SeqCst) {
            return;
        }
        if millis.abs_diff(left.written) <= 1 && holds() {
            HELD.store(true, Ordering::SeqCst);
            WAKE.notify_one();
            return;
        }
    }
    left.written = millis;
    drop(left);
    flush();
}

fn flush() -> bool {
    let mut stderr = std::io::stderr().lock();
    let lines = std::mem::take(&mut left().lines);
    let _ = stderr.write_all(&lines);
    !lines.is_empty()
}

pub fn catch_up() {
    if HELD.load(Ordering::SeqCst) {
        flush();
    }
}

pub fn settle(most: Duration) {
    let start = Instant::now();
    while HELD.load(Ordering::SeqCst) && start.elapsed() < most {
        std::thread::sleep(HOLD);
    }
}

fn holds() -> bool {
    static HOLDS: OnceLock<bool> = OnceLock::new();
    *HOLDS.get_or_init(|| {
        let told = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            catch_up();
            told(panic);
        }));
        let thread = std::thread::Builder::new().name("khipu-log".to_string());
        !std::io::stderr().is_terminal() && thread.spawn(hold).is_ok()
    })
}

fn hold() {
    loop {
        let idle = |_: &mut Left| !HELD.load(Ordering::SeqCst);
        drop(WAKE.wait_while(left(), idle));
        std::thread::sleep(HOLD);
        let wrote = flush();
        let left = left();
        HELD.store(wrote || !left.lines.is_empty(), Ordering::SeqCst);
    }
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
    write(level, message, &fields);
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
