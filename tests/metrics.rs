#![allow(clippy::cast_possible_truncation)] // A process id folded into a port range fits in u16.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn send(port: u16, method: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nhost: x\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
}

#[test]
fn the_server_counts_requests_by_route_and_status_and_answers_the_metrics_path() {
    let port: u16 = 21000 + (std::process::id() % 20000) as u16 + 11;
    let path = std::env::temp_dir().join(format!("khipu-metrics-{}.kp", std::process::id()));
    std::fs::write(
        &path,
        format!(
            "fn user(request: Request, params: list<list<string>>) -> Response {{\n    return Response.text(\"user\")\n}}\nfn order(request: Request, params: list<list<string>>) -> Response {{\n    Metrics.counter(\"orders_total\", {{ kind: \"new\" }})\n    return Response.text(\"made\")\n}}\nlet routes = [\n    Route {{ method: \"GET\", pattern: \"/users/:id\", handler: user }},\n    Route {{ method: \"POST\", pattern: \"/orders\", handler: order }},\n]\nMetrics.expose(\"/metrics\")\nHttp.serve({port}, Http.router(routes, fn(request: Request) -> Response {{\n    return Response.error(404, \"not found\")\n}}))\n"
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
    assert!(send(port, "GET", "/users/1").contains("user"));
    assert!(send(port, "GET", "/users/2?full=1").contains("user"));
    assert!(send(port, "POST", "/orders").contains("made"));
    assert!(send(port, "GET", "/missing").starts_with("HTTP/1.1 404"));
    let last = "http_requests_total{method=\"GET\",route=\"other\",status=\"404\"} 1\n";
    let mut scraped = send(port, "GET", "/metrics");
    while !scraped.contains(last) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        scraped = send(port, "GET", "/metrics");
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_file(&path);

    assert!(
        scraped.contains("content-type: text/plain; version=0.0.4; charset=utf-8\r\n"),
        "{scraped}"
    );
    for line in [
        "# TYPE http_requests_total counter\n",
        "http_requests_total{method=\"GET\",route=\"/users/:id\",status=\"200\"} 2\n",
        "http_requests_total{method=\"POST\",route=\"/orders\",status=\"200\"} 1\n",
        last,
        "# TYPE http_requests_in_flight gauge\nhttp_requests_in_flight 0\n",
        "# TYPE http_request_duration_seconds histogram\n",
        "http_request_duration_seconds_bucket{method=\"GET\",route=\"/users/:id\",le=\"+Inf\"} 2\n",
        "http_request_duration_seconds_count{method=\"GET\",route=\"/users/:id\"} 2\n",
        "http_request_duration_seconds_count{method=\"POST\",route=\"/orders\"} 1\n",
        "http_request_duration_seconds_count{method=\"GET\",route=\"other\"} 1\n",
        "# TYPE orders_total counter\norders_total{kind=\"new\"} 1\n",
    ] {
        assert!(scraped.contains(line), "no {line:?} in {scraped}");
    }
    assert!(!scraped.contains("/users/1"), "{scraped}");
    assert!(!scraped.contains("route=\"/metrics\""), "{scraped}");
}
