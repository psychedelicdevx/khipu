#![allow(clippy::cast_possible_truncation)] // A process id folded into a port range fits in u16.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const OLD: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
const NEW: &str = "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=";

const SERVER: &str = r#"Session.keys((Process.env("SESSION_KEYS") ?? "").split(","))
fn handle(request: Request) -> Response {
    if request.path == "/logout" {
        return Session.clear(Response.text("bye"), { max_age: 3600 })
    }
    let session = Session.read(request)
    let visits = 0
    if keys(session).contains("visits") {
        visits = session.visits
    }
    visits = visits + 1
    return Session.write(Response.text(visits.to_string()), { visits: visits }, { max_age: 3600 })
}
Http.serve((Process.env("PORT") ?? "").to_number() ?? 0, handle)
"#;

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start(path: &std::path::Path, port: u16, keys: &str) -> Server {
    let child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(path)
        .env("SESSION_KEYS", keys)
        .env("PORT", port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < deadline, "the server never listened");
        std::thread::sleep(Duration::from_millis(10));
    }
    Server { child, port }
}

#[derive(Default)]
struct Jar(BTreeMap<String, String>);

impl Jar {
    fn get(&mut self, server: &Server, path: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let cookies: Vec<String> = self
            .0
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        let cookie = if cookies.is_empty() {
            String::new()
        } else {
            format!("cookie: {}\r\n", cookies.join("; "))
        };
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nhost: x\r\n{cookie}connection: close\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        let (head, body) = response.split_once("\r\n\r\n").unwrap();
        for line in head.lines() {
            let Some(set) = line.strip_prefix("set-cookie: ") else {
                continue;
            };
            let pair = set.split(';').next().unwrap();
            let (name, value) = pair.split_once('=').unwrap();
            if set.contains("; Max-Age=0;") {
                self.0.remove(name);
            } else {
                self.0.insert(name.to_string(), value.to_string());
            }
        }
        body.to_string()
    }

    fn session(&self) -> String {
        self.0.get("session").cloned().unwrap_or_default()
    }
}

#[test]
fn a_visit_count_kept_in_the_session_survives_a_key_rotation() {
    let base: u16 = 23000 + (std::process::id() % 20000) as u16;
    let path = std::env::temp_dir().join(format!("khipu-session-{}.kp", std::process::id()));
    std::fs::write(&path, SERVER).unwrap();
    let mut jar = Jar::default();

    let first = start(&path, base, OLD);
    let counts: Vec<String> = (0..3).map(|_| jar.get(&first, "/")).collect();
    assert_eq!(counts, ["1", "2", "3"]);
    let under_old = jar.session();
    drop(first);

    let rotated = start(&path, base + 1, &format!("{NEW},{OLD}"));
    assert_eq!(jar.get(&rotated, "/"), "4");
    let under_new = jar.session();
    assert_ne!(under_new[..5], under_old[..5]);
    assert_eq!(jar.get(&rotated, "/"), "5");

    let mut stale = Jar::default();
    stale.0.insert("session".to_string(), under_old.clone());
    let mut tampered = Jar::default();
    let mut changed = under_new.clone().into_bytes();
    changed[20] = if changed[20] == b'A' { b'B' } else { b'A' };
    tampered
        .0
        .insert("session".to_string(), String::from_utf8(changed).unwrap());
    assert_eq!(tampered.get(&rotated, "/"), "1");
    drop(rotated);

    let retired = start(&path, base + 2, NEW);
    assert_eq!(stale.get(&retired, "/"), "1");
    assert_eq!(jar.get(&retired, "/"), "6");
    assert_eq!(jar.get(&retired, "/logout"), "bye");
    assert_eq!(jar.session(), "");
    assert_eq!(jar.get(&retired, "/"), "1");
    drop(retired);
    let _ = std::fs::remove_file(&path);
}
