use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use serde_json::{Value as Json, json};

use crate::encoding::{base64, base64_decode};
use crate::task::{self, Channel, Unfinished};
use crate::value::{Fields, Native, Value};

const RECORDING: u8 = 1;
const REPLAYING: u8 = 2;
const FORMAT: u64 = 2;

pub const TAKEN: [&str; 99] = [
    "accept#",
    "append_file#",
    "args#",
    "auth_hash#",
    "auth_token#",
    "channel_closed#",
    "copy_file#",
    "copy_folder#",
    "csv_part#",
    "cwd#",
    "db_begin#",
    "db_close#",
    "db_commit#",
    "db_connect#",
    "db_migrate#",
    "db_migrations#",
    "db_run#",
    "delete_file#",
    "delete_folder#",
    "emit#",
    "env#",
    "fetch#",
    "fetch_events#",
    "request_with#",
    "client#",
    "client_request#",
    "client_get_all#",
    "client_upload#",
    "client_download#",
    "file_exists#",
    "files#",
    "file_info#",
    "file_permissions#",
    "find_files#",
    "follow_file#",
    "hash_file#",
    "hostname#",
    "input#",
    "jwt_keypair#",
    "jwt_sign#",
    "jwt_verify#",
    "limit_allow#",
    "limit_shared#",
    "list_dir#",
    "listen#",
    "mail_source#",
    "make_folder#",
    "metrics_render#",
    "move_file#",
    "net_accept#",
    "net_close#",
    "net_connect#",
    "net_connect_unix#",
    "net_finish#",
    "net_listen#",
    "net_listen_unix#",
    "net_max_line#",
    "net_problem#",
    "net_read#",
    "net_read_exact#",
    "net_read_line#",
    "net_receive_from#",
    "net_resolve#",
    "net_send_to#",
    "net_serves#",
    "net_start_tls#",
    "net_timeout#",
    "net_udp#",
    "net_write#",
    "now#",
    "pid#",
    "platform#",
    "random#",
    "read_bytes#",
    "read_file#",
    "read_piece#",
    "redis_run#",
    "redis_subscribe#",
    "replace_file#",
    "respond#",
    "session_key#",
    "session_open#",
    "session_seal#",
    "snapshot#",
    "temporary#",
    "walk_folder#",
    "watch_files#",
    "time_steady#",
    "time_wall#",
    "timer#",
    "upload_save#",
    "uuid_v4#",
    "uuid_v7#",
    "websocket_connect#",
    "websocket_protocol#",
    "write_bytes#",
    "write_file#",
    "close",
    "send",
];
pub const SHOWN: [&str; 4] = ["print", "log#", "close", "send"];
pub const OWN: [&str; 7] = [
    "exit#",
    "net_handle#",
    "receive",
    "select#",
    "serve#",
    "serve_tls#",
    "spawn",
];

static MODE: AtomicU8 = AtomicU8::new(0);
static TAPE: Mutex<Option<File>> = Mutex::new(None);
static REEL: Mutex<Option<Reel>> = Mutex::new(None);
static TURNED: Condvar = Condvar::new();

thread_local! {
    static SERVER: Cell<u64> = const { Cell::new(0) };
    static CLOCK: Cell<Option<u64>> = const { Cell::new(None) };
}

struct Reel {
    events: Vec<Event>,
    next: usize,
    parked: HashMap<u64, usize>,
    modules: HashMap<(String, String), Result<(PathBuf, String), String>>,
    serving: HashSet<u64>,
}

struct Event {
    task: u64,
    name: String,
    detail: Json,
    clock: Option<u64>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[inline]
#[must_use]
pub fn on() -> bool {
    MODE.load(Ordering::Relaxed) != 0
}

#[must_use]
pub fn recording() -> bool {
    MODE.load(Ordering::Relaxed) == RECORDING
}

#[must_use]
pub fn replaying() -> bool {
    MODE.load(Ordering::Relaxed) == REPLAYING
}

pub fn start(place: &str, path: &str, source: &str, test: Option<usize>) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("cannot record to {place}: {error}");
    let mut options = File::options();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(place).map_err(failed)?;
    let mut first = [0; HEADER.len()];
    let read = file.read(&mut first).map_err(failed)?;
    if read > 0 && first[..read] != *HEADER {
        return Err(format!(
            "cannot record to {place}: it holds something else than a recording"
        ));
    }
    file.set_len(0).map_err(failed)?;
    std::io::Seek::rewind(&mut file).map_err(failed)?;
    writeln!(
        file,
        "{}{FORMAT},\"khipu\":{},\"test\":{},\"path\":{},\"source\":{}}}",
        String::from_utf8_lossy(HEADER),
        json!(env!("CARGO_PKG_VERSION")),
        json!(test),
        json!(path),
        json!(source)
    )
    .map_err(failed)?;
    *lock(&TAPE) = Some(file);
    MODE.store(RECORDING, Ordering::SeqCst);
    Ok(())
}

const HEADER: &[u8; 13] = b"{\"recording\":";

pub struct Recorded {
    pub path: String,
    pub source: String,
    pub test: Option<usize>,
}

pub fn load(place: &str) -> Result<Recorded, String> {
    let text = std::fs::read_to_string(place)
        .map_err(|error| format!("could not read {place}: {error}"))?;
    let broken = || format!("{place} is not a recording made with khipu --record");
    let mut lines = text.lines();
    let head: Json = lines
        .next()
        .and_then(|line| serde_json::from_str(line).ok())
        .ok_or_else(broken)?;
    let (Some(format), Some(path), Some(source)) = (
        head["recording"].as_u64(),
        head["path"].as_str(),
        head["source"].as_str(),
    ) else {
        return Err(broken());
    };
    if format > FORMAT {
        return Err(format!(
            "{place} was made by khipu {}, which records in another way than this one",
            head["khipu"].as_str().unwrap_or("of another version")
        ));
    }
    let mut reel = Reel {
        events: Vec::new(),
        next: 0,
        parked: HashMap::new(),
        modules: HashMap::new(),
        serving: HashSet::new(),
    };
    for line in lines {
        let Ok(mut line) = serde_json::from_str::<Json>(line) else {
            break;
        };
        if let Some(from) = line["module"].as_array() {
            let text = |value: &Json| value.as_str().unwrap_or_default().to_string();
            let key = (text(&from[0]), text(&from[1]));
            let found = match line["error"].as_str() {
                Some(error) => Err(error.to_string()),
                None => Ok((text(&line["file"]).into(), text(&line["source"]))),
            };
            reel.modules.insert(key, found);
            continue;
        }
        let (Some(task), Some(name)) = (line["task"].as_u64(), line["did"].as_str()) else {
            return Err(broken());
        };
        reel.events.push(Event {
            task,
            name: name.to_string(),
            clock: line["clock"].as_u64(),
            detail: line["with"].take(),
        });
    }
    let recorded = Recorded {
        path: path.to_string(),
        source: source.to_string(),
        test: head["test"].as_u64().map(|test| test as usize),
    };
    *lock(&REEL) = Some(reel);
    MODE.store(REPLAYING, Ordering::SeqCst);
    Ok(recorded)
}

fn me() -> u64 {
    task::running().map_or_else(|| SERVER.get(), |(_, task)| task)
}

pub fn serve_as(task: u64) {
    SERVER.set(task);
}

#[must_use]
pub fn hold() -> Option<MutexGuard<'static, Option<File>>> {
    recording().then(|| lock(&TAPE))
}

fn write(tape: &mut Option<File>, line: &Json) {
    let Some(file) = tape else { return };
    if let Err(error) = file.write_all(format!("{line}\n").as_bytes()) {
        crate::log::catch_up();
        eprintln!("error: cannot go on recording: {error}");
        std::process::exit(1);
    }
}

pub fn put(tape: &mut Option<File>, name: &str, detail: Json) {
    put_for(tape, me(), name, detail);
}

fn put_for(tape: &mut Option<File>, task: u64, name: &str, detail: Json) {
    let mut line = json!({ "task": task, "did": name });
    if !detail.is_null() {
        line["with"] = detail;
    }
    if let Some(clock) = CLOCK.take() {
        line["clock"] = json!(clock);
    }
    write(tape, &line);
}

fn turn(name: &str) -> Result<Json, String> {
    turn_of(&[name])
}

fn turn_of(names: &[&str]) -> Result<Json, String> {
    turn_for(me(), task::running().map(|(worker, _)| worker), names)
}

fn turn_for(task: u64, worker: Option<usize>, names: &[&str]) -> Result<Json, String> {
    let mut reel = lock(&REEL);
    loop {
        let Some(tape) = reel.as_mut() else {
            return Err("internal error: there is no recording to replay".to_string());
        };
        match tape.events.get_mut(tape.next) {
            None if names == ["request"] => {}
            None => {
                let _ = std::io::stdout().flush();
                crate::log::catch_up();
                eprintln!("the recording ends here, while the program was still running");
                std::process::exit(0);
            }
            Some(event) if event.task == task => {
                if !names.contains(&event.name.as_str()) {
                    return Err(format!(
                        "internal error: the replay came to {} where the recording has {}",
                        names[0], event.name
                    ));
                }
                CLOCK.set(event.clock);
                return Ok(event.detail.take());
            }
            Some(_) => {
                if let Some(worker) = worker {
                    tape.parked.insert(task, worker);
                    return Err(task::BLOCKED.to_string());
                }
            }
        }
        reel = TURNED.wait(reel).unwrap_or_else(PoisonError::into_inner);
    }
}

fn advance() {
    CLOCK.set(None);
    let mut reel = lock(&REEL);
    let Some(tape) = reel.as_mut() else { return };
    tape.next += 1;
    let next = tape.events.get(tape.next).map(|event| event.task);
    let woken: Vec<(u64, usize)> = match next {
        Some(task) => tape.parked.remove_entry(&task).into_iter().collect(),
        None => tape.parked.drain().collect(),
    };
    drop(reel);
    TURNED.notify_all();
    for (task, worker) in woken {
        task::wake(worker, task);
    }
}

pub fn call(native: &Native, args: &[Value]) -> Result<Value, String> {
    let run = || (native.function)(args);
    let outside = || matches!(args.first(), Some(Value::Channel(channel)) if channel.outside());
    if OWN.contains(&native.name) {
        return run();
    }
    if SHOWN.contains(&native.name) && !outside() {
        return ordered(native.name, |detail| {
            let given = (!detail.is_null()).then(|| outcome(detail));
            (given.unwrap_or_else(run), Json::Null)
        });
    }
    if TAKEN.contains(&native.name) {
        let result = taken(native.name, run)?;
        if native.name == "input#" && replaying() {
            print!("{}", args[0]);
        }
        return Ok(result);
    }
    run()
}

pub fn taken(name: &str, run: impl FnOnce() -> Result<Value, String>) -> Result<Value, String> {
    if replaying() {
        let detail = turn(name)?;
        advance();
        return outcome(&detail);
    }
    let result = run();
    if matches!(&result, Err(message) if message == task::BLOCKED) {
        return result;
    }
    if let Some(mut tape) = hold() {
        put(&mut tape, name, written(&result)?);
    }
    result
}

pub fn ordered(
    name: &str,
    run: impl FnOnce(&Json) -> (Result<Value, String>, Json),
) -> Result<Value, String> {
    if replaying() {
        let detail = turn(name)?;
        let result = run(&detail).0;
        advance();
        return result;
    }
    let mut tape = hold();
    let (result, detail) = run(&Json::Null);
    if let Some(tape) = &mut tape {
        put(tape, name, detail);
    }
    result
}

pub fn did(name: &str) {
    let _ = ordered(name, |_| (Ok(Value::None), Json::Null));
}

pub fn asked(detail: impl FnOnce() -> Json) -> Json {
    if replaying() {
        let detail = turn("request").unwrap_or_default();
        advance();
        return detail;
    }
    if let Some(mut tape) = hold() {
        put(&mut tape, "request", detail());
    }
    Json::Null
}

pub fn last(name: &str, detail: Json) -> Result<Json, String> {
    if replaying() {
        return turn(name);
    }
    if let Some(mut tape) = hold() {
        put(&mut tape, name, detail.clone());
        std::mem::forget(tape);
    }
    Ok(detail)
}

pub fn ending(left: Unfinished) -> Unfinished {
    let names = |tasks: &[Arc<str>]| tasks.iter().map(|name| json!(&**name)).collect::<Json>();
    let written = json!({ "waiting": names(&left.waiting), "running": names(&left.running) });
    match last("end", written) {
        Ok(recorded) if replaying() => {
            let names = |tasks: &Json| {
                let tasks = tasks.as_array().into_iter().flatten();
                tasks
                    .filter_map(|name| name.as_str().map(Arc::from))
                    .collect()
            };
            Unfinished {
                waiting: names(&recorded["waiting"]),
                running: names(&recorded["running"]),
            }
        }
        _ => left,
    }
}

pub fn failing(task: u64, worker: usize, goes_on: bool) -> Result<(), String> {
    if replaying() {
        turn_for(task, Some(worker), &["fail"])?;
        if goes_on {
            advance();
        }
    }
    if let Some(mut tape) = hold() {
        put_for(&mut tape, task, "fail", Json::Null);
        if !goes_on {
            std::mem::forget(tape);
        }
    }
    Ok(())
}

pub fn received(
    tape: Option<MutexGuard<'static, Option<File>>>,
    channels: &[Arc<Channel>],
    index: usize,
    value: Result<Value, String>,
) -> Result<(usize, Value), String> {
    if let Some(mut tape) = tape {
        let detail = match &value {
            Ok(_) if !channels[index].outside() => json!({ "at": index }),
            result => {
                let mut detail = written(result)?;
                detail["at"] = json!(index);
                detail
            }
        };
        put(&mut tape, "receive", detail);
    }
    value.map(|value| (index, value))
}

pub fn receive(channels: &[Arc<Channel>]) -> Result<(usize, Value), String> {
    let detail = turn("receive")?;
    let index = detail["at"].as_u64().unwrap_or(0) as usize;
    let value = if detail.get("value").is_some() || detail.get("error").is_some() {
        outcome(&detail)
    } else {
        channels
            .get(index)
            .map(|channel| channel.next())
            .ok_or_else(|| "internal error: the recording names a channel that is not there".into())
    };
    advance();
    value.map(|value| (index, value))
}

pub fn serving(mut begin: impl FnMut(&Json)) -> Result<Value, String> {
    let task = me();
    let started = |change: fn(&mut HashSet<u64>, u64) -> bool| {
        lock(&REEL)
            .as_mut()
            .is_some_and(|reel| change(&mut reel.serving, task))
    };
    if !started(|tasks, task| tasks.contains(&task)) {
        let detail = turn("serve")?;
        if detail.get("error").is_some() {
            advance();
            return outcome(&detail);
        }
        begin(&detail);
        started(HashSet::insert);
        advance();
    }
    loop {
        let more = turn_of(&["served", "handlers"])?;
        if more.is_null() {
            break;
        }
        begin(&more);
        advance();
    }
    started(|tasks, task| tasks.remove(&task));
    advance();
    Ok(Value::None)
}

pub fn clock(real: impl FnOnce() -> u64) -> u64 {
    if let Some(clock) = CLOCK.get().filter(|_| replaying()) {
        return clock;
    }
    let real = real();
    if recording() {
        CLOCK.set(Some(real));
    }
    real
}

pub fn module(
    dir: &Path,
    path: &str,
    find: impl FnOnce() -> Result<(PathBuf, String), String>,
) -> Result<(PathBuf, String), String> {
    let from = dir.display().to_string();
    if replaying() {
        return lock(&REEL)
            .as_ref()
            .and_then(|reel| reel.modules.get(&(from, path.to_string())).cloned())
            .unwrap_or_else(|| Err(format!("internal error: {path} is not in the recording")));
    }
    let found = find();
    if let Some(mut tape) = hold() {
        let line = match &found {
            Ok((file, source)) => {
                json!({ "module": [from, path], "file": file.display().to_string(), "source": source })
            }
            Err(error) => json!({ "module": [from, path], "error": error }),
        };
        write(&mut tape, &line);
    }
    found
}

fn written(result: &Result<Value, String>) -> Result<Json, String> {
    Ok(match result {
        Ok(value) => json!({ "value": encode(value)? }),
        Err(error) => json!({ "error": error }),
    })
}

fn outcome(detail: &Json) -> Result<Value, String> {
    match detail["error"].as_str() {
        Some(error) => Err(error.to_string()),
        None => decode(&detail["value"])
            .ok_or_else(|| "internal error: the recording holds a value of no known kind".into()),
    }
}

fn encode(value: &Value) -> Result<Json, String> {
    Ok(match value {
        Value::None => Json::Null,
        Value::Bool(b) => json!(b),
        Value::Number(n) => json!({ "number": format!("{n:?}") }),
        Value::Str(text) => json!(text.as_str()),
        Value::Bytes(bytes) => json!({ "bytes": base64(bytes) }),
        Value::Channel(_) => json!({ "channel": true }),
        Value::List(items) => {
            let items = items.borrow().to_vec();
            Json::Array(items.iter().map(encode).collect::<Result<_, _>>()?)
        }
        Value::Record(record) => {
            let fields = record
                .borrow()
                .iter()
                .map(|(name, value)| Ok(json!([&**name, encode(value)?])))
                .collect::<Result<Vec<_>, String>>()?;
            json!({ "record": fields })
        }
        other => {
            return Err(format!(
                "internal error: a {} cannot be recorded",
                other.type_name()
            ));
        }
    })
}

fn decode(json: &Json) -> Option<Value> {
    Some(match json {
        Json::Null => Value::None,
        Json::Bool(b) => Value::Bool(*b),
        Json::String(text) => Value::str(text),
        Json::Array(items) => Value::list(items.iter().map(decode).collect::<Option<_>>()?),
        Json::Object(fields) => {
            let (kind, held) = fields.iter().next()?;
            match kind.as_str() {
                "number" => Value::Number(held.as_str()?.parse().ok()?),
                "bytes" => Value::Bytes(std::rc::Rc::new(base64_decode(held.as_str()?)?)),
                "channel" => Value::Channel(task::endpoint(|_| Arc::new(Replayed))),
                "record" => Value::record(
                    held.as_array()?
                        .iter()
                        .map(|field| Some((field[0].as_str()?.into(), decode(&field[1])?)))
                        .collect::<Option<Fields>>()?,
                ),
                _ => return None,
            }
        }
        Json::Number(_) => return None,
    })
}

#[must_use]
pub fn channel() -> Value {
    Value::Channel(task::endpoint(|_| Arc::new(Replayed)))
}

struct Replayed;

impl task::Endpoint for Replayed {
    fn send(&self, _: &Value) -> Result<bool, String> {
        Ok(true)
    }

    fn close(&self, _: u16, _: &str) {}

    fn protocol(&self) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests;
