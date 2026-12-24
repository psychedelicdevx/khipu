#![cfg(unix)]

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const HANDLERS: &str = "fn handle(request: Request) -> Response {
    if request.path == \"/slow\" {
        print(\"slow\")
        return Response.text(Http.get(\"http://127.0.0.1:SLOW/\").body)
    }
    print(\"small\")
    return Response.text(\"small\")
}
Log.requests(true)
Http.serve_with(PORT, handle, OPTIONS)
print(\"after\")
";

struct Server {
    child: Child,
    port: u16,
    dir: PathBuf,
}

impl Server {
    fn start(name: &str, slow: &TcpListener, options: &str) -> Server {
        let port = common::free_port();
        let dir = std::env::temp_dir().join(format!("khipu-serve-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let source = HANDLERS
            .replace("SLOW", &slow.local_addr().unwrap().port().to_string())
            .replace("PORT", &port.to_string())
            .replace("OPTIONS", options);
        std::fs::write(dir.join("main.kp"), source).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .args(["--record", "run.tape", "main.kp"])
            .current_dir(&dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        common::wait_until_listening(&mut child, port);
        Server { child, port, dir }
    }

    fn ask(&self, path: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n"
        )
        .unwrap();
        stream
    }

    fn stop(self) -> Output {
        Command::new("kill")
            .args(["-TERM", &self.child.id().to_string()])
            .status()
            .unwrap();
        let output = self.child.wait_with_output().unwrap();
        std::fs::remove_dir_all(&self.dir).unwrap();
        output
    }
}

fn answer(mut stream: TcpStream) -> String {
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    text
}

fn let_go(mut upstream: TcpStream) {
    let _ = upstream.read(&mut [0; 1024]).unwrap();
    upstream
        .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\nlate")
        .unwrap();
}

fn first_threads() -> usize {
    std::thread::available_parallelism().map_or(4, std::num::NonZero::get) * 2
}

#[test]
fn a_small_request_is_answered_while_more_handlers_wait_than_threads_at_the_start() {
    let slow = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = Server::start("room", &slow, "{ max_handlers: 1000 }");
    let count = first_threads() + 30;
    let waiting: Vec<_> = (0..count).map(|_| server.ask("/slow")).collect();
    let upstream: Vec<_> = (0..count).map(|_| slow.accept().unwrap().0).collect();
    assert!(answer(server.ask("/small")).ends_with("small"));

    let id = server.child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-TERM", &id])
            .status()
            .unwrap()
            .success()
    );
    std::thread::sleep(Duration::from_millis(300));
    upstream.into_iter().for_each(let_go);
    for stream in waiting {
        let answer = answer(stream);
        assert!(answer.ends_with("late"), "{answer}");
    }
    let dir = server.dir.clone();
    let first = server.child.wait_with_output().unwrap();
    assert!(first.status.success());
    let shown = String::from_utf8(first.stdout).unwrap();
    assert_eq!(shown.matches("slow\n").count(), count);
    assert!(shown.ends_with("small\nafter\n"), "{shown}");
    let told = String::from_utf8(first.stderr).unwrap();
    assert_eq!(told.matches("served a request").count(), count + 1);
    let again = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(["replay", "run.tape"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(again.status.success());
    assert_eq!(String::from_utf8(again.stdout).unwrap(), shown);
    assert!(again.stderr.is_empty());
}

#[test]
fn past_the_most_handlers_a_request_waits_and_then_gets_a_503() {
    let slow = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = Server::start("busy", &slow, "{ max_handlers: 2, wait_timeout: 1 }");
    let waiting: Vec<_> = (0..2).map(|_| server.ask("/slow")).collect();
    let mut upstream: Vec<_> = (0..2).map(|_| slow.accept().unwrap().0).collect();

    let asked = Instant::now();
    let refused = answer(server.ask("/small"));
    assert!(asked.elapsed() >= Duration::from_secs(1));
    assert!(
        refused.starts_with("HTTP/1.1 503 Service Unavailable\r\nretry-after: 1\r\n"),
        "{refused}"
    );
    let patient = server.ask("/small");
    std::thread::sleep(Duration::from_millis(100));
    let_go(upstream.remove(0));
    assert!(answer(patient).ends_with("small"));
    let_go(upstream.remove(0));
    for stream in waiting {
        assert!(answer(stream).ends_with("late"));
    }
    let stopped = Instant::now();
    let output = server.stop();
    assert!(stopped.elapsed() < Duration::from_secs(5));
    let told = String::from_utf8(output.stderr).unwrap();
    assert!(
        told.contains("requests answered 503 because no handler was free within 1 s: 1"),
        "{told}"
    );
}

#[test]
fn khipu_test_ends_when_a_server_it_tried_has_started_more_handlers() {
    let port = common::free_port();
    let dir = std::env::temp_dir().join(format!("khipu-serve-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let many = 2 * std::thread::available_parallelism().map_or(4, std::num::NonZero::get) + 30;
    let program = r#"let gate = channel()
let done = channel()
let many = MANY
fn answer(request: Request) -> Response {
    if request.path == "/slow" {
        receive(gate)
    }
    return Response.text("ok")
}
fn serve() {
    Http.serve(PORT, answer)
}
fn ask() {
    send(done, Http.get("http://127.0.0.1:PORT/slow").body)
}
test "slow ones do not hold a small one up" {
    spawn(serve)
    let n = 0
    while n < 300000000 {
        n = n + 1
    }
    for _ in range(many) {
        spawn(ask)
    }
    n = 0
    while n < 300000000 {
        n = n + 1
    }
    assert_eq(Http.get("http://127.0.0.1:PORT/").body, "ok")
    close(gate)
    for _ in range(many) {
        assert_eq(receive(done), "ok")
    }
}
"#
    .replace("PORT", &port.to_string())
    .replace("MANY", &many.to_string());
    std::fs::write(dir.join("a.kp"), program).unwrap();
    let start = Instant::now();
    let output = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(["test", "a.kp"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
    assert_eq!(output.status.code(), Some(0));
    assert!(start.elapsed() < Duration::from_secs(30));
}
