use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value as Json, json};

const MODERN: &str = "2026-07-28";
const LEGACY: [&str; 3] = ["2025-11-25", "2025-06-18", "2024-11-05"];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const MOST_OUTPUT: u64 = 200_000;
const SECONDS: u64 = 30;
const MOST_SECONDS: u64 = 600;
const ABOUT: &str = "Khipu is a typed language in .kp files. Look a library function up with api before using it, run check after every change, and use rename, move and extract instead of editing names by hand. Paths are relative to folder, or to where this server was started.";

type Running = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

struct Failure {
    code: i32,
    message: String,
    data: Option<Json>,
}

struct Call {
    words: Vec<String>,
    folder: Option<String>,
    input: String,
    seconds: u64,
    edits: bool,
    reports: bool,
}

fn failure(code: i32, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
        data: None,
    }
}

fn tools() -> Json {
    let text = |about: &str| json!({ "type": "string", "description": about });
    let texts = |about: &str| json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "description": about });
    let whole = |about: &str| json!({ "type": "integer", "minimum": 1, "description": about });
    let dry = json!({ "type": "boolean", "description": "show the diff and change nothing" });
    let allow = json!({ "type": "array", "items": { "type": "string" }, "description": "what the program may reach, such as net=example.com, file=data, serve=8080, env=HOME or none; everything when left out" });
    let seconds = json!({ "type": "integer", "minimum": 1, "maximum": MOST_SECONDS, "description": "stop it after this long, 30 when left out" });
    let tool = |name: &str, about: &str, mut fields: Json, needed: &[&str], hints: Json| {
        fields["folder"] = text("the folder to work in");
        json!({
            "name": name,
            "description": about,
            "inputSchema": {
                "type": "object",
                "properties": fields,
                "required": needed,
                "additionalProperties": false,
            },
            "annotations": hints,
        })
    };
    let reads = json!({ "readOnlyHint": true, "openWorldHint": false });
    let runs = json!({ "readOnlyHint": false, "destructiveHint": true, "openWorldHint": true });
    let edits = json!({ "readOnlyHint": false, "destructiveHint": true, "openWorldHint": false });
    json!([
        tool(
            "check",
            "Type-check and compile files without running them. Every error and hole is one line of JSON with its code, line and column; no output means no errors.",
            json!({ "files": texts("the .kp files") }),
            &["files"],
            reads.clone(),
        ),
        tool(
            "test",
            "Run the tests, examples and contracts of files. One line of JSON for each, and the counts last. The top level of each file runs too.",
            json!({
                "files": texts("the .kp files or folders; the whole project when left out"),
                "only": text("run only the tests and functions with this in their name"),
                "allow": allow,
                "seconds": seconds,
            }),
            &[],
            runs.clone(),
        ),
        tool(
            "run",
            "Run a program and give back what it printed. An error is one line of JSON with the calls that led to it and their values.",
            json!({
                "file": text("the .kp file; the main file of the project when left out"),
                "args": { "type": "array", "items": { "type": "string" }, "description": "what Process.args() gives" },
                "input": text("what the program reads from its input"),
                "allow": allow,
                "seconds": seconds,
            }),
            &[],
            runs,
        ),
        tool(
            "api",
            "Print signatures with their contracts and examples: of the standard library, or of a file.",
            json!({ "name": text("only this function, struct or type, such as Http or string"), "file": text("a .kp file instead of the standard library") }),
            &[],
            reads,
        ),
        tool(
            "rename",
            "Rename a function, variable, struct, enum, field, method or variant everywhere it is used, and give the diff. Nothing is written when the meaning of any name would change.",
            json!({ "name": text("area, Point.x, shapes.kp:area, or main.kp:12:total for one inside a function"), "to": text("the new name"), "dry_run": dry }),
            &["name", "to"],
            edits.clone(),
        ),
        tool(
            "move",
            "Move top-level declarations to another file, putting every import right, and give the diff.",
            json!({ "names": texts("what to move, from one file"), "to": text("the .kp file to move to, made when it is not there"), "dry_run": dry }),
            &["names", "to"],
            edits.clone(),
        ),
        tool(
            "extract",
            "Make a function of whole lines of a file and call it in their place, and give the diff.",
            json!({ "file": text("the .kp file"), "first": whole("the first line"), "last": whole("the last line"), "name": text("the name of the new function"), "dry_run": dry }),
            &["file", "first", "last", "name"],
            edits,
        ),
    ])
}

fn fits(value: &Json, schema: &Json) -> bool {
    match schema["type"].as_str() {
        Some("string") => value.is_string(),
        Some("boolean") => value.is_boolean(),
        Some("integer") => value.as_u64().is_some_and(|n| {
            n >= schema["minimum"].as_u64().unwrap_or(0)
                && n <= schema["maximum"].as_u64().unwrap_or(u64::MAX)
        }),
        _ => value.as_array().is_some_and(|items| {
            items.iter().all(Json::is_string)
                && items.len() as u64 >= schema["minItems"].as_u64().unwrap_or(0)
        }),
    }
}

fn wrong(tool: &Json, args: &Json) -> Option<String> {
    let schema = &tool["inputSchema"];
    let fields = schema["properties"].as_object()?;
    for (name, value) in args.as_object()? {
        let Some(field) = fields.get(name) else {
            let known: Vec<&str> = fields.keys().map(String::as_str).collect();
            return Some(format!(
                "no argument '{name}', there is {}",
                known.join(", ")
            ));
        };
        if !fits(value, field) {
            let about = field["description"].as_str().unwrap_or_default();
            return Some(format!("'{name}' does not fit: {about}"));
        }
    }
    schema["required"]
        .as_array()?
        .iter()
        .filter_map(Json::as_str)
        .find(|name| args.get(name).is_none())
        .map(|name| format!("'{name}' is missing"))
}

fn call_for(name: &str, args: &Json) -> Result<Call, String> {
    let text = |key: &str| args[key].as_str().map(str::to_string);
    let list = |key: &str| -> Vec<String> {
        let items = args[key].as_array().into_iter().flatten();
        items.filter_map(Json::as_str).map(str::to_string).collect()
    };
    let is_program = |path: &str| {
        let plain = path.ends_with(".kp") && !path.starts_with('-');
        plain
            .then_some(())
            .ok_or_else(|| format!("'{path}' is not a .kp file"))
    };
    let mut words = Vec::new();
    if matches!(name, "check" | "test" | "run") {
        words.push("--json".to_string());
    }
    if matches!(name, "run" | "test") {
        let asked = list("allow").join(",");
        let limit = match (crate::allow::given(), asked.is_empty()) {
            (Some(_), false) => {
                return Err(
                    "this server was started with --allow, which a call cannot change".to_string(),
                );
            }
            (Some(given), true) => Some(given?),
            (None, false) => Some(asked),
            (None, true) => None,
        };
        if let Some(limit) = limit {
            words.extend(["--allow".to_string(), limit]);
        }
    }
    let edits = matches!(name, "rename" | "move" | "extract");
    match name {
        "check" => {
            words.push(name.to_string());
            for file in list("files") {
                is_program(&file)?;
                words.push(file);
            }
        }
        "test" => {
            words.push(name.to_string());
            if let Some(only) = text("only") {
                words.extend(["--only".to_string(), only]);
            }
            for place in list("files") {
                if place.starts_with('-') {
                    return Err(format!("'{place}' is not a .kp file or a folder"));
                }
                words.push(place);
            }
        }
        "run" => {
            words.push(match text("file") {
                Some(file) => {
                    is_program(&file)?;
                    file
                }
                None => {
                    let folder = text("folder").unwrap_or_else(|| ".".to_string());
                    let main = crate::package::main_file(Path::new(&folder))?;
                    main.display().to_string()
                }
            });
            words.extend(list("args"));
        }
        "api" => {
            words.push(name.to_string());
            if let Some(file) = text("file") {
                is_program(&file)?;
                words.push(file);
            }
            words.extend(text("name"));
        }
        _ => {
            words.push(name.to_string());
            if args["dry_run"] == json!(true) {
                words.push("--dry-run".to_string());
            }
            if name == "extract" {
                let file = text("file").unwrap_or_default();
                words.push(format!("{file}:{}-{}", args["first"], args["last"]));
                words.extend(text("name"));
            } else {
                words.extend(text("name"));
                words.extend(list("names"));
                words.extend(text("to"));
            }
        }
    }
    Ok(Call {
        words,
        folder: text("folder"),
        input: text("input").unwrap_or_default(),
        seconds: args["seconds"].as_u64().unwrap_or(SECONDS),
        edits,
        reports: matches!(name, "check" | "test" | "run"),
    })
}

fn collect(source: impl Read + Send + 'static) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut source = source;
        let mut kept = Vec::new();
        let _ = source.by_ref().take(MOST_OUTPUT).read_to_end(&mut kept);
        let rest = io::copy(&mut source, &mut io::sink()).unwrap_or(0);
        let mut text = String::from_utf8_lossy(&kept).into_owned();
        if rest > 0 {
            text.push_str(&format!("\n({rest} more bytes are left out)"));
        }
        text
    })
}

fn start(program: &Path, call: &Call) -> io::Result<Child> {
    let mut command = Command::new(program);
    command
        .args(&call.words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(folder) = &call.folder {
        command.current_dir(folder);
    }
    command.spawn()
}

fn perform(program: &Path, call: Call, stop: &AtomicBool) -> (Vec<String>, bool) {
    static EDITING: Mutex<()> = Mutex::new(());
    let _one = call
        .edits
        .then(|| EDITING.lock().unwrap_or_else(PoisonError::into_inner));
    let mut child = match start(program, &call) {
        Ok(child) => child,
        Err(error) => {
            let place = call
                .folder
                .map_or(String::new(), |folder| format!(" in {folder}"));
            return (vec![format!("could not start khipu{place}: {error}")], true);
        }
    };
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        unreachable!("all three are piped")
    };
    let (printed, errors) = (collect(stdout), collect(stderr));
    thread::spawn(move || stdin.write_all(call.input.as_bytes()));
    let until = Instant::now() + Duration::from_secs(call.seconds);
    let mut stopped = None;
    let status = loop {
        match child.try_wait() {
            Ok(None) if stopped.is_none() => {
                if stop.load(Ordering::Relaxed) || Instant::now() >= until {
                    let s = if call.seconds == 1 { "" } else { "s" };
                    stopped = Some(format!("stopped after {} second{s}", call.seconds));
                    let _ = child.kill();
                }
                thread::sleep(Duration::from_millis(5));
            }
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Ok(Some(status)) => break status.code(),
            Err(_) => break None,
        }
    };
    let mut said: Vec<String> = [printed, errors]
        .into_iter()
        .filter_map(|reader| reader.join().ok())
        .filter(|text| !text.is_empty())
        .collect();
    let failed = match (stopped, status) {
        (Some(why), _) => {
            said.push(why);
            true
        }
        (None, Some(0)) => {
            if said.is_empty() {
                said.push(if call.words.contains(&"check".to_string()) {
                    "no errors".to_string()
                } else {
                    "it printed nothing and ended with status 0".to_string()
                });
            }
            false
        }
        (None, status) => {
            said.push(
                status.map_or("it was ended by a signal".to_string(), |code| {
                    format!("it ended with status {code}")
                }),
            );
            !(call.reports && status.is_some_and(|code| code != 2))
        }
    };
    (said, failed)
}

fn result(modern: bool, mut body: Json) -> Json {
    if modern {
        body["resultType"] = json!("complete");
        body["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": about() });
    }
    body
}

fn about() -> Json {
    json!({ "name": "khipu", "version": env!("CARGO_PKG_VERSION") })
}

fn supported() -> Vec<&'static str> {
    std::iter::once(MODERN).chain(LEGACY).collect()
}

fn answer(program: &Path, method: &str, params: &Json, stop: &AtomicBool) -> Result<Json, Failure> {
    let version = params["_meta"][VERSION_KEY].as_str();
    if let Some(asked) = version
        && !supported().contains(&asked)
    {
        return Err(Failure {
            data: Some(json!({ "supported": supported(), "requested": asked })),
            ..failure(-32022, "Unsupported protocol version")
        });
    }
    let modern = version == Some(MODERN);
    let kept = |mut body: Json| {
        if modern {
            body["ttlMs"] = json!(3_600_000);
            body["cacheScope"] = json!("public");
        }
        result(modern, body)
    };
    match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = LEGACY.iter().find(|one| **one == asked);
            Ok(json!({
                "protocolVersion": version.unwrap_or(&LEGACY[0]),
                "capabilities": { "tools": {} },
                "serverInfo": about(),
                "instructions": ABOUT,
            }))
        }
        "server/discover" => Ok(kept(json!({
            "supportedVersions": supported(),
            "capabilities": { "tools": {} },
            "instructions": ABOUT,
        }))),
        "ping" if !modern => Ok(json!({})),
        "tools/list" if params.get("cursor").is_some_and(|cursor| !cursor.is_null()) => {
            Err(failure(-32602, "Invalid cursor"))
        }
        "tools/list" => Ok(kept(json!({ "tools": tools() }))),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let tools = tools();
            let tool = tools
                .as_array()
                .and_then(|all| all.iter().find(|tool| tool["name"] == name))
                .ok_or_else(|| failure(-32602, format!("Unknown tool: {name}")))?;
            let nothing = json!({});
            let args = params.get("arguments").unwrap_or(&nothing);
            if !args.is_object() {
                return Err(failure(-32602, "'arguments' must be an object"));
            }
            let made = wrong(tool, args).map_or_else(|| call_for(name, args), Err);
            let (said, failed) = match made {
                Ok(call) => perform(program, call, stop),
                Err(message) => (vec![message], true),
            };
            let content: Vec<Json> = said
                .iter()
                .map(|text| json!({ "type": "text", "text": text }))
                .collect();
            Ok(result(
                modern,
                json!({ "content": content, "isError": failed }),
            ))
        }
        _ => Err(failure(-32601, format!("{method} is not supported"))),
    }
}

fn send(message: &Json) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

fn refused(id: &Json, failure: Failure) -> Json {
    let mut error = json!({ "code": failure.code, "message": failure.message });
    if let Some(data) = failure.data {
        error["data"] = data;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}

pub fn serve() -> io::Result<()> {
    let program: Arc<Path> = std::env::current_exe()?.into();
    let running = Running::default();
    let locked = |running: &Running| {
        let calls = running.lock().unwrap_or_else(PoisonError::into_inner);
        calls.values().cloned().collect::<Vec<_>>()
    };
    let mut threads: Vec<thread::JoinHandle<()>> = Vec::new();
    for line in io::stdin().lock().split(b'\n') {
        let line = line?;
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Json>(&line) else {
            send(&refused(&Json::Null, failure(-32700, "Parse error")));
            continue;
        };
        let id = message.get("id").cloned();
        let Some(method) = message["method"].as_str().map(str::to_string) else {
            if message.get("result").is_none() && message.get("error").is_none() {
                let id = id.unwrap_or_default();
                send(&refused(&id, failure(-32600, "Invalid Request")));
            }
            continue;
        };
        let params = message["params"].clone();
        let Some(id) = id else {
            if method == "notifications/cancelled" {
                let calls = running.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(stop) = calls.get(&params["requestId"].to_string()) {
                    stop.store(true, Ordering::Relaxed);
                }
            }
            continue;
        };
        let stop = Arc::new(AtomicBool::new(false));
        running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_string(), Arc::clone(&stop));
        let (program, running) = (Arc::clone(&program), Arc::clone(&running));
        threads.retain(|thread| !thread.is_finished());
        threads.push(thread::spawn(move || {
            let reply = match answer(&program, &method, &params, &stop) {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(failure) => refused(&id, failure),
            };
            running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&id.to_string());
            if !stop.load(Ordering::Relaxed) {
                send(&reply);
            }
        }));
    }
    for stop in locked(&running) {
        stop.store(true, Ordering::Relaxed);
    }
    for thread in threads {
        let _ = thread.join();
    }
    Ok(())
}
