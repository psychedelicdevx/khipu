#![allow(clippy::cast_possible_truncation)] // A process id folded into a port range fits in u16.

use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value as Json;

fn program(name: &str, source: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("khipu-log-{name}-{}.kp", std::process::id()));
    std::fs::write(&path, source).unwrap();
    path
}

fn parsed(stderr: &str) -> Vec<Json> {
    stderr
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("not JSON: {line}")))
        .collect()
}

#[test]
fn two_threads_writing_at_once_never_split_a_line() {
    let path = program(
        "threads",
        "let padding = \"x\".repeat(4000)\nlet done = channel()\nfor writer in range(2) {\n    spawn(fn() {\n        for i in range(1000) {\n            Log.info(\"line\", { writer: writer, i: i, padding: padding })\n        }\n        send(done, writer)\n    })\n}\nreceive(done)\nreceive(done)\n",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(&path)
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    let stderr = String::from_utf8(output.stderr).unwrap();
    let lines = parsed(&stderr);
    assert_eq!(lines.len(), 2000);
    for writer in 0..2 {
        let seen: Vec<f64> = lines
            .iter()
            .filter(|line| line["writer"] == writer)
            .map(|line| line["i"].as_f64().unwrap())
            .collect();
        assert_eq!(seen, (0..1000).map(f64::from).collect::<Vec<_>>());
    }
    assert!(
        lines
            .iter()
            .all(|line| line["padding"].as_str().unwrap().len() == 4000)
    );
}

fn get(port: u16, path: &str, offered: Option<&str>) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let extra = offered.map_or(String::new(), |id| format!("x-request-id: {id}\r\n"));
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nhost: x\r\n{extra}connection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
        .lines()
        .find_map(|line| line.strip_prefix("x-request-id: "))
        .unwrap_or_else(|| panic!("no request id in {response}"))
        .to_string()
}

#[test]
fn every_line_of_a_request_carries_the_id_sent_back_in_its_header() {
    let port: u16 = 21000 + (std::process::id() % 20000) as u16 + 7;
    let path = program(
        "http",
        &format!(
            "fn deeper(n: number) {{\n    Log.warn(\"deeper\", {{ n: n }})\n}}\nfn handle(request: Request) -> Response {{\n    Log.info(\"handled\", {{ path: request.path, id: request.id }})\n    deeper(2)\n    if request.path == \"/fail\" {{\n        let x = [1][3]\n    }}\n    if request.path == \"/stream\" {{\n        return Response.stream(fn(emit) {{\n            emit(\"part\")\n            let y = [1][4]\n        }})\n    }}\n    return Response.text(\"ok\")\n}}\nLog.requests(true)\nHttp.serve({port}, handle)\n"
        ),
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(&path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let (sender, written) = std::sync::mpsc::channel();
    let stderr = std::io::BufReader::new(child.stderr.take().unwrap());
    std::thread::spawn(move || {
        for line in stderr.lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    while TcpStream::connect(("127.0.0.1", port)).is_err() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let minted = get(port, "/a", None);
    let kept = get(port, "/b", Some("trace-42"));
    let refused = get(port, "/fail", Some("not ok!"));
    let streamed = get(port, "/stream", None);
    let mut received = Vec::new();
    let mut served = 0;
    while served < 4 {
        let Ok(line) = written.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        else {
            break;
        };
        served += usize::from(line.contains("\"served a request\""));
        received.push(line);
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&path);
    let lines = parsed(&received.join("\n"));

    assert_eq!(minted.len(), 16);
    assert_eq!(kept, "trace-42");
    assert_eq!(refused.len(), 16);
    assert_ne!(streamed, refused);
    let of =
        |id: &str| -> Vec<&Json> { lines.iter().filter(|line| line["request"] == id).collect() };
    for (id, path, status) in [
        (&minted, "/a", 200),
        (&kept, "/b", 200),
        (&refused, "/fail", 500),
        (&streamed, "/stream", 500),
    ] {
        let mine = of(id);
        let messages: Vec<&str> = mine
            .iter()
            .map(|line| line["message"].as_str().unwrap())
            .collect();
        let mut expected = vec!["handled", "deeper"];
        if path == "/fail" {
            expected.push("in a request handler: index 3 is out of range, the length is 1");
        }
        if path == "/stream" {
            expected.push("in a request handler: index 4 is out of range, the length is 1");
        }
        expected.push("served a request");
        assert_eq!(messages, expected, "{lines:?}");
        assert_eq!(mine[0]["id"], id.as_str());
        assert_eq!(mine[0]["path"], path);
        assert_eq!(mine[1]["level"], "warn");
        let served = mine.last().unwrap();
        assert_eq!(
            (&served["method"], &served["path"], &served["status"]),
            (&Json::from("GET"), &Json::from(path), &Json::from(status))
        );
        assert!(served["ms"].as_f64().unwrap() >= 0.0);
    }
    let failed = of(&refused)[2];
    assert_eq!(failed["level"], "error");
    assert!(
        failed["line"].as_str().unwrap().ends_with(".kp:8"),
        "{failed}"
    );
}
