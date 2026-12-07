#![allow(clippy::cast_possible_truncation)] // A process id folded into a port range fits in u16.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn get(port: u16) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(
        stream,
        "GET /api HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
}

fn header(response: &str, name: &str) -> Option<String> {
    response.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name)
            .then(|| value.trim().to_string())
    })
}

#[test]
fn a_limited_route_answers_429_with_retry_after_and_allows_again_after_it() {
    let port: u16 = 21000 + (std::process::id() % 20000) as u16 + 12;
    let path = std::env::temp_dir().join(format!("khipu-limit-{}.kp", std::process::id()));
    std::fs::write(
        &path,
        format!(
            "fn handle(request: Request) -> Response {{\n    return Limit.check(request, \"api\", 0.5, 3) ?? Response.text(\"ok\")\n}}\nHttp.serve({port}, handle)\n"
        ),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(&path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while TcpStream::connect(("127.0.0.1", port)).is_err() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let burst: Vec<String> = (0..3).map(|_| get(port)).collect();
    let limited = get(port);
    let retry_after = header(&limited, "retry-after");
    if let Some(seconds) = retry_after.as_ref().and_then(|s| s.parse::<u64>().ok()) {
        std::thread::sleep(Duration::from_secs(seconds));
    }
    let after = get(port);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&path);

    for response in &burst {
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.ends_with("ok"), "{response}");
    }
    assert!(limited.starts_with("HTTP/1.1 429"), "{limited}");
    assert_eq!(retry_after.as_deref(), Some("2"), "{limited}");
    assert_eq!(header(&limited, "x-ratelimit-limit").as_deref(), Some("3"));
    assert_eq!(
        header(&limited, "x-ratelimit-remaining").as_deref(),
        Some("0")
    );
    assert_eq!(
        header(&limited, "content-type").as_deref(),
        Some("text/plain; charset=utf-8")
    );
    assert!(after.starts_with("HTTP/1.1 200"), "{after}");
}
