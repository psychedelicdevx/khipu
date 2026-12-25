use super::testing::free_port;
use crate::testing::{boolean, error, error_within, number, run, string};
use crate::value::Value;

#[test]
fn failed_http_calls_name_what_failed() {
    fn handler(_: &[Value]) -> Result<Value, String> {
        Ok(Value::None)
    }
    static HANDLER: crate::value::Native = crate::value::Native {
        name: "handler",
        function: handler,
    };
    let held = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = held.local_addr().unwrap().port();
    let args = [Value::Number(f64::from(port)), Value::Native(&HANDLER)];
    let err = super::serve(&args).unwrap_err();
    assert!(
        err.starts_with(&format!("cannot listen on port {port}: ")),
        "{err}"
    );
    let missing = "/nonexistent/khipu-cert.pem";
    let err = super::tls::client_tls("localhost", Some(missing.to_string())).unwrap_err();
    assert!(
        err.starts_with(&format!("cannot read certificate {missing}: ")),
        "{err}"
    );
    let err = super::tls::client_tls("not a host!", None).unwrap_err();
    assert_eq!(err, "'not a host!' is not a valid host name");
    assert_eq!(
        super::accept(&[Value::Number(9_999_999.0)]).unwrap_err(),
        "the server is not listening"
    );
    assert_eq!(
        super::websocket_connect(&[Value::str("ws://localhost:bad/")]).unwrap_err(),
        "'bad' in ws://localhost:bad/ is not a port"
    );
    assert_eq!(
        super::respond(&[
            Value::Number(9_999_999.0),
            Value::Number(200.0),
            Value::str("x"),
            Value::record(Vec::new()),
        ])
        .unwrap_err(),
        "this request was already answered"
    );
}

#[test]
fn a_protocol_check_names_what_is_needed() {
    assert_eq!(
        super::websocket_protocol(&[Value::Number(1.0)]).unwrap_err(),
        "protocol needs a channel, got number"
    );
}

#[test]
fn the_http_natives_name_the_call_that_failed() {
    assert_eq!(
        super::serve(&[Value::Number(0.0)]).unwrap_err(),
        "Http.serve needs a port from 1 to 65535, got 0"
    );
    assert_eq!(
        super::serve(&[Value::Number(8080.0)]).unwrap_err(),
        "Http.serve needs a handler"
    );
    assert_eq!(
        super::serve(&[Value::Number(8080.0), Value::Number(1.0)]).unwrap_err(),
        "Http.serve needs a function to handle requests"
    );
    assert_eq!(
        super::serve_tls(&[Value::Number(0.0)]).unwrap_err(),
        "Http.serve_tls needs a port from 1 to 65535, got 0"
    );
    let tls = [
        Value::Number(8080.0),
        Value::str(""),
        Value::str(""),
        Value::Number(1.0),
    ];
    assert_eq!(
        super::serve_tls(&tls[..3]).unwrap_err(),
        "Http.serve_tls needs a handler"
    );
    assert_eq!(
        super::serve_tls(&tls).unwrap_err(),
        "Http.serve_tls needs a function to handle requests"
    );
}

#[test]
fn a_number_comes_back_from_json_as_it_was() {
    assert!(boolean(
        "range(1, 200).all(fn(n) { return range(1, 200).all(fn(d) { return Json.parse(Json.stringify(n / d)) == n / d }) })"
    ));
}

#[test]
fn numbers_use_one_formatter_in_text_json_and_interpolation() {
    assert_eq!(
        string("let n = 0.1 + 0.2\n\"${n}|${n.to_string()}|${Json.stringify(n)}\""),
        "0.30000000000000004|0.30000000000000004|0.30000000000000004"
    );
    assert_eq!(string("Json.stringify(10000000000000000.0)"), "1e+16");
    assert_eq!(string("Json.stringify(-0.0)"), "0");
    assert_eq!(string("Json.stringify(1.0 / 10000000000.0)"), "1e-10");
    assert_eq!(
        string("Json.stringify(9007199254740992.0)"),
        "9007199254740992.0"
    );
}

#[test]
fn speaks_json_and_http() {
    assert_eq!(
        string("Json.stringify({ a: [1, 2.5, \"x\", true, none], b: { c: 1 } })"),
        "{\"a\":[1,2.5,\"x\",true,null],\"b\":{\"c\":1}}"
    );
    assert_eq!(
        number("let data = Json.parse(\"{\\\"n\\\": [1, 2, 3]}\")\nlen(data.n)"),
        3.0
    );
    assert!(
        error("Json.parse(\"{oops\")")
            .message
            .starts_with("invalid JSON")
    );
    assert_eq!(
        error("Json.stringify(print)").message,
        "a function cannot be written as JSON"
    );

    let port = free_port();
    let server = format!(
        "fn handle(request: Request) -> Response {{\n    if request.path == \"/sum\" {{\n        let numbers = request.json()\n        return Response.from_json({{ total: numbers[0] + numbers[1] }})\n    }}\n    return Response.error(404, \"missing \" + request.path)\n}}\nHttp.serve({port}, handle)"
    );
    std::thread::spawn(move || {
        let _ = run(&server);
    });
    let client = format!(
        "let url = \"http://localhost:{port}\"\nlet sum = Http.post_json(url + \"/sum\", [2, 3])\nlet missing = Http.get(url + \"/nope\")\n\"${{sum.status}} ${{sum.json().total}} ${{missing.status}} ${{missing.body}}\""
    );
    let mut answer = String::new();
    for _ in 0..50 {
        match run(&client) {
            Ok(Some(Value::Str(text))) => {
                answer = text.to_string();
                break;
            }
            _ => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    assert_eq!(answer, "200 5 404 missing /nope");

    for handler in [
        "Response.error(42, \"x\")",
        "Response { status: 200, body: \"x\", headers: { \"x-bad\": \"a\\nb\" } }",
    ] {
        let port = free_port();
        let server = format!(
            "fn handle(request: Request) -> Response {{\n    return {handler}\n}}\nHttp.serve({port}, handle)"
        );
        std::thread::spawn(move || {
            let _ = run(&server);
        });
        let send = |port: u16| -> String {
            use std::io::{Read, Write};
            for _ in 0..50 {
                if let Ok(mut stream) = std::net::TcpStream::connect(format!("localhost:{port}")) {
                    let _ = stream.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                    let mut out = Vec::new();
                    let _ = stream.read_to_end(&mut out);
                    if !out.is_empty() {
                        return String::from_utf8_lossy(&out).into_owned();
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            String::new()
        };
        let first = send(port);
        assert!(
            first.starts_with("HTTP/1.1 500 Internal Server Error"),
            "{first}"
        );
        assert!(first.ends_with("internal server error"), "{first}");
        let next = send(port);
        assert!(
            next.starts_with("HTTP/1.1 500 Internal Server Error"),
            "{next}"
        );
    }
}

#[test]
fn malformed_http_requests_get_400_and_the_server_keeps_serving() {
    let port = free_port();
    let server = format!(
        "fn handle(request: Request) -> Response {{\n    return Response.text(\"ok\")\n}}\nHttp.serve({port}, handle)"
    );
    std::thread::spawn(move || {
        let _ = run(&server);
    });
    let send = |raw: &[u8]| -> String {
        use std::io::{Read, Write};
        for _ in 0..50 {
            if let Ok(mut stream) = std::net::TcpStream::connect(format!("localhost:{port}")) {
                let _ = stream.write_all(raw);
                let _ = stream.shutdown(std::net::Shutdown::Write);
                let mut out = Vec::new();
                let _ = stream.read_to_end(&mut out);
                if !out.is_empty() {
                    return String::from_utf8_lossy(&out).into_owned();
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        String::new()
    };
    let bad_request = "HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
    assert_eq!(send(b"garbage\r\n\r\n"), bad_request);
    assert_eq!(
        send(b"POST / HTTP/1.1\r\nContent-Length: 999\r\n\r\nx"),
        bad_request
    );
    assert_eq!(send(b"GET / HTTP/1.1\r\nNoColon\r\n\r\n"), bad_request);
    assert_eq!(
        send(b"GET / HTTP/1.1\r\nX-Name : value\r\n\r\n"),
        bad_request
    );
    assert_eq!(
        send(b"GET / HTTP/1.1\r\n X-Name: value\r\n\r\n"),
        bad_request
    );
    assert_eq!(
        send(b"GET / HTTP/1.1\r\n\tX-Name: value\r\n\r\n"),
        bad_request
    );
    let good = send(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(good.starts_with("HTTP/1.1 200 OK"), "{good}");
    assert!(good.ends_with("ok"), "{good}");
}

#[test]
fn a_throwing_handler_answers_500_and_the_server_keeps_serving() {
    let port = free_port();
    let server = format!(
        "fn handle(request: Request) -> Response {{\n    if request.path == \"/boom\" {{\n        assert(false)\n    }}\n    return Response.text(\"ok\")\n}}\nHttp.serve({port}, handle)"
    );
    std::thread::spawn(move || {
        let _ = run(&server);
    });
    let send = |path: &str| -> String {
        use std::io::{Read, Write};
        for _ in 0..50 {
            if let Ok(mut stream) = std::net::TcpStream::connect(format!("localhost:{port}")) {
                let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n");
                let _ = stream.write_all(request.as_bytes());
                let _ = stream.shutdown(std::net::Shutdown::Write);
                let mut out = Vec::new();
                let _ = stream.read_to_end(&mut out);
                if !out.is_empty() {
                    return String::from_utf8_lossy(&out).into_owned();
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        String::new()
    };
    let boom = send("/boom");
    assert!(
        boom.starts_with("HTTP/1.1 500 Internal Server Error"),
        "{boom}"
    );
    assert!(boom.ends_with("internal server error"), "{boom}");
    let good = send("/");
    assert!(good.starts_with("HTTP/1.1 200 OK"), "{good}");
    assert!(good.ends_with("ok"), "{good}");
}

fn raw_get(port: u16, path: &str) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

fn ready(port: u16) {
    for _ in 0..100 {
        if std::net::TcpStream::connect(format!("localhost:{port}")).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("server never came up");
}

fn start_server(port: u16, body: &str) {
    let source = format!("{body}\nHttp.serve({port}, handle)");
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
}

#[test]
fn many_parallel_connections_are_all_answered() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.text(\"ok\")\n}",
    );
    let _ = raw_get(port, "/");
    let mut tasks = Vec::new();
    for _ in 0..64 {
        tasks.push(std::thread::spawn(move || raw_get(port, "/")));
    }
    for task in tasks {
        let response = task.join().unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.ends_with("ok"), "{response}");
    }
}

#[test]
fn a_handler_waits_for_a_value_another_handler_holds() {
    let port = free_port();
    start_server(
        port,
        "let shared = channel()\nsend(shared, 0)\nfn handle(request: Request) -> Response {\n    let count = receive(shared) + 1\n    let i = 0\n    while i < 200000 {\n        i = i + 1\n    }\n    send(shared, count)\n    return Response.text(\"${count}\")\n}",
    );
    let tasks: Vec<_> = (0..64)
        .map(|_| std::thread::spawn(move || raw_get(port, "/")))
        .collect();
    let mut counts: Vec<usize> = tasks
        .into_iter()
        .map(|task| {
            let response = task.join().unwrap();
            assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
            response.rsplit("\r\n").next().unwrap().parse().unwrap()
        })
        .collect();
    counts.sort_unstable();
    assert_eq!(counts, (counts[0]..counts[0] + 64).collect::<Vec<_>>());
}

#[test]
fn a_slow_handler_does_not_delay_the_others() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    if request.path == \"/slow\" {\n        let i = 0\n        while i < 100000000 {\n            i = i + 1\n        }\n    }\n    return Response.text(\"ok\")\n}",
    );
    let slow = std::thread::spawn(move || raw_get(port, "/slow"));
    std::thread::sleep(std::time::Duration::from_millis(100));
    let fast = raw_get(port, "/fast");
    assert!(
        fast.starts_with("HTTP/1.1 200 OK"),
        "fast was delayed by a slow handler: {fast}"
    );
    let _ = slow.join();
}

#[test]
fn one_worker_throwing_while_the_rest_serve() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    if request.path == \"/boom\" {\n        assert(false)\n    }\n    return Response.text(\"ok\")\n}",
    );
    let _ = raw_get(port, "/");
    let mut tasks = Vec::new();
    for index in 0..32 {
        let path = if index % 2 == 0 { "/boom" } else { "/ok" };
        tasks.push(std::thread::spawn(move || (path, raw_get(port, path))));
    }
    for task in tasks {
        let (path, response) = task.join().unwrap();
        if path == "/boom" {
            assert!(
                response.starts_with("HTTP/1.1 500 Internal Server Error"),
                "{response}"
            );
        } else {
            assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
            assert!(response.ends_with("ok"), "{response}");
        }
    }
}

#[test]
fn more_connections_than_the_bound_all_eventually_get_answers() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.text(\"ok\")\n}",
    );
    let _ = raw_get(port, "/");
    let workers = std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .max(1);
    let bound = workers.saturating_mul(2).max(1);
    let total = bound + 50;
    let mut sockets = Vec::new();
    for _ in 0..total {
        let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
        use std::io::Write;
        stream
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let _ = stream.shutdown(std::net::Shutdown::Write);
        sockets.push(stream);
    }
    let mut answered = 0;
    for mut stream in sockets {
        use std::io::Read;
        let mut out = Vec::new();
        stream.read_to_end(&mut out).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
        answered += 1;
    }
    assert_eq!(answered, total);
}

#[test]
fn request_exposes_parsed_query_parameters_and_the_raw_query() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    let p = request.query_params\n    return Response.text(\"raw=${request.query}|a=${p.a ?? \"\"}|b=${p.b ?? \"\"}|c=${p.c ?? \"\"}|d=${p.d ?? \"X\"}|e=${p.e ?? \"\"}|bad=${p.bad ?? \"\"}|space=${p.space ?? \"\"}|has_missing=${keys(p).contains(\"missing\")}\")\n}",
    );
    let response = raw_get(
        port,
        "/search?a=1&b=hello+world&c=%41&d&e=x%3Dy&bad=%zz&space=a+b%20c",
    );
    assert!(response.ends_with("raw=a=1&b=hello+world&c=%41&d&e=x%3Dy&bad=%zz&space=a+b%20c|a=1|b=hello world|c=A|d=|e=x=y|bad=%zz|space=a b c|has_missing=false"), "{response}");
}

#[test]
fn response_file_serves_a_file() {
    let dir = std::env::temp_dir().join(format!("khipu-response-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("served.txt");
    std::fs::write(&path, "file-contents").unwrap();
    let port = free_port();
    let handler = format!(
        "fn handle(request: Request) -> Response {{\n    return Response.file(\"{}\")\n}}",
        path.display()
    );
    start_server(port, &handler);
    let response = raw_get(port, "/");
    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(
        response.contains("content-type: application/octet-stream"),
        "{response}"
    );
    assert!(response.ends_with("file-contents"), "{response}");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn read_available(stream: &mut std::net::TcpStream) -> String {
    use std::io::Read;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(300)));
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(read) => out.extend_from_slice(&buf[..read]),
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn keep_alive_reuses_a_connection_and_pipelining_is_answered_in_order() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.text(request.path)\n}",
    );
    let _ = raw_get(port, "/");
    use std::io::Write;
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    stream
        .write_all(b"GET /a HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let first = read_available(&mut stream);
    assert!(
        first.contains("HTTP/1.1 200 OK") && first.ends_with("/a"),
        "{first}"
    );
    assert!(first.contains("connection: keep-alive"), "{first}");
    stream
        .write_all(b"GET /b HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let second = read_available(&mut stream);
    assert!(second.ends_with("/b"), "{second}");
    let mut pipelined = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    pipelined
        .write_all(b"GET /1 HTTP/1.1\r\nHost: x\r\n\r\nGET /2 HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let both = read_available(&mut pipelined);
    let one = both.find("/1").expect("first response present");
    let two = both.find("/2").expect("second response present");
    assert!(one < two, "pipelined responses out of order: {both}");
    assert_eq!(both.matches("HTTP/1.1 200 OK").count(), 2, "{both}");
}

#[test]
fn connection_close_and_http10_close_the_connection() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.text(\"ok\")\n}",
    );
    let _ = raw_get(port, "/");
    use std::io::{Read, Write};
    let mut closing = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    closing
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut out = Vec::new();
    closing.read_to_end(&mut out).unwrap();
    let text = String::from_utf8_lossy(&out);
    assert!(text.contains("connection: close"), "{text}");
    let mut old = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    old.write_all(b"GET / HTTP/1.0\r\nHost: x\r\n\r\n").unwrap();
    let mut out10 = Vec::new();
    old.read_to_end(&mut out10).unwrap();
    assert!(
        String::from_utf8_lossy(&out10).contains("connection: close"),
        "{out10:?}"
    );
}

#[test]
fn limits_are_changeable_from_the_program() {
    let port = free_port();
    let source = format!(
        "fn handle(request: Request) -> Response {{\n    return Response.text(\"ok\")\n}}\nHttp.serve_with({port}, handle, {{ max_body: 4, max_headers: 100 }})"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
    use std::io::{Read, Write};
    let _ = raw_get(port, "/");
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    stream
        .write_all(b"POST / HTTP/1.1\r\nHost: x\r\nContent-Length: 5\r\n\r\nhello")
        .unwrap();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut out = Vec::new();
    let _ = stream.read_to_end(&mut out);
    assert!(
        String::from_utf8_lossy(&out).starts_with("HTTP/1.1 400 Bad Request"),
        "{out:?}"
    );
    let ok = raw_get(port, "/");
    assert!(ok.starts_with("HTTP/1.1 200 OK"), "{ok}");
}

#[test]
fn idle_connections_do_not_starve_new_requests() {
    let port = free_port();
    let source = format!(
        "fn handle(request: Request) -> Response {{\n    return Response.text(\"ok\")\n}}\nHttp.serve_with({port}, handle, {{ read_timeout: 0.2, idle_timeout: 0.2 }})"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
    let idle: Vec<_> = (0..200)
        .filter_map(|_| std::net::TcpStream::connect(format!("localhost:{port}")).ok())
        .collect();
    assert!(idle.len() > 150, "{}", idle.len());
    let started = std::time::Instant::now();
    let ok = raw_get(port, "/");
    assert!(ok.starts_with("HTTP/1.1 200 OK"), "{ok}");
    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    drop(idle);
}

#[test]
fn routing_matches_method_path_and_parameters() {
    let port = free_port();
    let source = format!(
        "fn show(request: Request, params: list<list<string>>) -> Response {{\n    let id = \"\"\n    for pair in params {{\n        if pair[0] == \"id\" {{\n            id = pair[1]\n        }}\n    }}\n    return Response.text(\"user \" + id)\n}}\nfn create(request: Request, params: list<list<string>>) -> Response {{\n    return Response.text(\"made\")\n}}\nfn not_found(request: Request) -> Response {{\n    return Response.error(404, \"nope\")\n}}\nlet routes = [\n    Route {{ method: \"GET\", pattern: \"/users/:id\", handler: show }},\n    Route {{ method: \"POST\", pattern: \"/users\", handler: create }},\n]\nHttp.serve({port}, Http.router(routes, not_found))"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
    let _ = raw_get(port, "/");
    assert!(raw_get(port, "/users/42").ends_with("user 42"));
    assert!(raw_get(port, "/users/7").ends_with("user 7"));
    assert!(raw_get(port, "/users").ends_with("nope") || raw_get(port, "/users").contains("404"));
    let post = {
        use std::io::{Read, Write};
        let mut s = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
        s.write_all(b"POST /users HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
        let _ = s.shutdown(std::net::Shutdown::Write);
        let mut o = Vec::new();
        let _ = s.read_to_end(&mut o);
        String::from_utf8_lossy(&o).into_owned()
    };
    assert!(post.ends_with("made"), "{post}");
    assert!(
        raw_get(port, "/nope").contains("404"),
        "{}",
        raw_get(port, "/nope")
    );
}

#[test]
fn response_stream_is_chunked_with_no_content_length() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.stream(fn(emit) {\n        let i = 0\n        while i < 5000 {\n            emit(\"x\")\n            i = i + 1\n        }\n    })\n}",
    );
    let _ = raw_get(port, "/");
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    let text = String::from_utf8_lossy(&out);
    let lower = text.to_lowercase();
    assert!(lower.contains("transfer-encoding: chunked"), "{text}");
    assert!(!lower.contains("content-length"), "{text}");
    assert!(
        text.ends_with("0\r\n\r\n"),
        "...{}",
        &text[text.len().saturating_sub(20)..]
    );
    assert!(
        text.matches("1\r\nx\r\n").count() >= 5000 || text.contains('x'),
        "no chunks"
    );
    let body_len = text.len();
    assert!(
        body_len > 8192,
        "body smaller than write buffer test needs chunking"
    );
}

#[test]
fn an_empty_chunk_does_not_end_a_stream_and_bytes_are_sent_as_they_are() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.stream(fn(emit) {\n        emit(\"one\")\n        emit(\"\")\n        emit(bytes([]))\n        emit(bytes([104, 105]))\n    })\n}",
    );
    ready(port);
    let answer = raw_get(port, "/");
    assert!(
        answer.ends_with("\r\n\r\n3\r\none\r\n2\r\nhi\r\n0\r\n\r\n"),
        "{answer}"
    );
}

#[test]
fn a_handler_throwing_mid_stream_closes_without_a_zero_chunk_or_500() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.stream(fn(emit) {\n        emit(\"before\")\n        assert(false)\n    })\n}",
    );
    let _ = raw_get(port, "/");
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    stream
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut out = Vec::new();
    let _ = stream.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
    assert!(
        text.to_lowercase().contains("transfer-encoding: chunked"),
        "{text}"
    );
    assert!(text.contains("before"), "{text}");
    assert!(
        !text.contains("0\r\n\r\n"),
        "zero chunk sent after mid-stream error: {text}"
    );
    assert!(
        !text.contains("HTTP/1.1 500"),
        "500 after bytes went out: {text}"
    );
}

const ECHO_SERVER: &str = "fn chat(socket: channel) {\n    let message = receive(socket)\n    while message != none {\n        send(socket, \"echo: \" + message)\n        message = receive(socket)\n    }\n}\nfn handle(request: Request) -> Response {\n    if request.path == \"/refuse\" {\n        return Response.text(\"no sockets here\")\n    }\n    if request.is_websocket() || request.path == \"/only\" {\n        return Response.websocket(chat)\n    }\n    return Response.text(\"plain\")\n}";

const WEBSOCKET_CLIENT: &str = r#"
const port = process.argv[1];
const sent = ["hello", "a".repeat(300), "b".repeat(70000)];
const got = [];
const ws = new WebSocket(`ws://127.0.0.1:${port}/`);
const fail = (why) => { console.log(why); process.exit(1); };
setTimeout(() => fail("TIMEOUT"), 10000);
ws.onerror = () => fail("ERROR");
ws.onopen = async () => {
  const plain = await (await fetch(`http://127.0.0.1:${port}/`)).text();
  if (plain !== "plain") fail("PLAIN " + plain);
  for (const message of sent) ws.send(message);
};
ws.onmessage = (event) => {
  got.push(event.data);
  if (got.length === sent.length) {
    if (!got.every((message, i) => message === "echo: " + sent[i])) fail("WRONG");
    ws.close(1000);
  }
};
ws.onclose = (event) => {
  if (event.code !== 1000 || !event.wasClean || got.length !== sent.length) fail("CLOSE " + event.code);
  console.log("OK");
  process.exit(0);
};
"#;

#[test]
fn a_websocket_echoes_messages_of_every_length_to_node() {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("node is not installed, skipping the WebSocket check");
        return;
    }
    let port = free_port();
    start_server(port, ECHO_SERVER);
    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(WEBSOCKET_CLIENT)
        .arg(port.to_string())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "OK",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn upgrade(port: u16, path: &str) -> (std::net::TcpStream, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() == 1 {
        head.push(byte[0]);
    }
    (stream, String::from_utf8_lossy(&head).into_owned())
}

#[test]
fn plain_http_is_answered_while_a_websocket_is_open() {
    use std::io::{Read, Write};
    let port = free_port();
    start_server(port, ECHO_SERVER);
    let (mut socket, head) = upgrade(port, "/");
    assert!(
        head.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
        "{head}"
    );
    assert!(
        head.contains("sec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"),
        "{head}"
    );

    let plain = raw_get(port, "/");
    assert!(plain.starts_with("HTTP/1.1 200 OK"), "{plain}");
    assert!(plain.ends_with("plain"), "{plain}");

    socket
        .write_all(&[0x81, 0x82, 0, 0, 0, 0, b'h', b'i'])
        .unwrap();
    let mut echo = [0u8; 10];
    socket.read_exact(&mut echo).unwrap();
    assert_eq!(&echo, b"\x81\x08echo: hi");
    socket
        .write_all(&[0x88, 0x82, 0, 0, 0, 0, 0x03, 0xe8])
        .unwrap();
    let mut rest = Vec::new();
    socket.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, [0x88, 0x02, 0x03, 0xe8]);

    let only = raw_get(port, "/only");
    assert!(only.starts_with("HTTP/1.1 426 Upgrade Required"), "{only}");

    let (mut refused, head) = upgrade(port, "/refuse");
    assert!(head.starts_with("HTTP/1.1 200 OK"), "{head}");
    assert!(head.contains("connection: close"), "{head}");
    let mut body = Vec::new();
    refused.read_to_end(&mut body).unwrap();
    assert_eq!(body, b"no sockets here");
}

#[test]
fn open_sockets_and_idle_connections_hold_no_worker() {
    use std::io::{Read, Write};
    let port = free_port();
    start_server(port, ECHO_SERVER);
    let idle: Vec<_> = (0..2000)
        .filter_map(|_| std::net::TcpStream::connect(format!("localhost:{port}")).ok())
        .collect();
    assert!(idle.len() > 1900, "{}", idle.len());
    let mut sockets: Vec<_> = (0..200).map(|_| upgrade(port, "/").0).collect();
    let started = std::time::Instant::now();
    let plain = raw_get(port, "/");
    assert!(plain.ends_with("plain"), "{plain}");
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    for socket in &mut sockets {
        socket
            .write_all(&[0x81, 0x82, 0, 0, 0, 0, b'h', b'i'])
            .unwrap();
    }
    for socket in &mut sockets {
        let mut echo = [0u8; 10];
        socket.read_exact(&mut echo).unwrap();
        assert_eq!(&echo, b"\x81\x08echo: hi");
    }
    drop(idle);
}

fn http_exchange(port: u16, request: &[u8]) -> (String, Vec<u8>) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    stream.write_all(request).unwrap();
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut out = Vec::new();
    stream.read_to_end(&mut out).unwrap();
    let split = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let body = out.split_off(split);
    (String::from_utf8_lossy(&out).into_owned(), body)
}

#[test]
fn binary_bodies_and_files_pass_through_untouched() {
    let dir = std::env::temp_dir().join(format!("khipu-binary-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("all.bin");
    let every: Vec<u8> = (0..=255).collect();
    std::fs::write(&path, &every).unwrap();
    let port = free_port();
    let handler = format!(
        "fn handle(request: Request) -> Response {{\n    if request.path == \"/file\" {{\n        return Response.file(\"{}\")\n    }}\n    return Response {{ status: 200, body: request.bytes, headers: {{ \"x-length\": \"${{request.bytes.len()}}\" }} }}\n}}",
        path.display()
    );
    start_server(port, &handler);
    let (head, body) = http_exchange(port, b"GET /file HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(
        head.contains("content-type: application/octet-stream"),
        "{head}"
    );
    assert_eq!(body, every);
    let mut post = b"POST /echo HTTP/1.1\r\nHost: x\r\nContent-Length: 256\r\n\r\n".to_vec();
    post.extend_from_slice(&every);
    let (head, body) = http_exchange(port, &post);
    assert!(head.contains("x-length: 256\r\n"), "{head}");
    assert_eq!(body, every);
    let copy = dir.join("copy.bin");
    let client = format!(
        "let reply = Http.get(\"http://127.0.0.1:{port}/file\")\nlet data = reply.bytes ?? bytes([])\nFile.write_bytes(\"{}\", data)\nlet posted = Http.request(\"POST\", \"http://127.0.0.1:{port}/echo\", \"h\u{e9}\", {{}})\n\"${{len(data)}} ${{data[0]}} ${{data[255]}} ${{data == File.read_bytes(\"{}\")}} ${{posted.bytes == \"h\u{e9}\".to_bytes()}} ${{posted.body}}\"",
        copy.display(),
        path.display()
    );
    assert_eq!(string(&client), "256 0 255 true true h\u{e9}");
    assert_eq!(std::fs::read(&copy).unwrap(), every);
    std::fs::remove_dir_all(&dir).unwrap();
}

const BINARY_ECHO: &str = "fn chat(socket: channel) {\n    let message = receive(socket)\n    while message != none {\n        send(socket, message)\n        message = receive(socket)\n    }\n}\nfn handle(request: Request) -> Response {\n    return Response.websocket(chat)\n}";

#[test]
fn websocket_binary_frames_go_both_ways() {
    use std::io::{Read, Write};
    let port = free_port();
    start_server(port, BINARY_ECHO);
    let (mut socket, head) = upgrade(port, "/");
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    socket
        .write_all(&[0x82, 0x83, 0, 0, 0, 0, 0xff, 0x00, 0x80])
        .unwrap();
    let mut echo = [0u8; 5];
    socket.read_exact(&mut echo).unwrap();
    assert_eq!(echo, [0x82, 0x03, 0xff, 0x00, 0x80]);
    socket
        .write_all(&[0x82, 0x82, 0, 0, 0, 0, b'o', b'k'])
        .unwrap();
    let mut binary = [0u8; 4];
    socket.read_exact(&mut binary).unwrap();
    assert_eq!(&binary, b"\x82\x02ok");
    socket
        .write_all(&[0x81, 0x82, 0, 0, 0, 0, b'h', b'i'])
        .unwrap();
    let mut text = [0u8; 4];
    socket.read_exact(&mut text).unwrap();
    assert_eq!(&text, b"\x81\x02hi");
}

const BINARY_CLIENT: &str = r#"
const port = process.argv[1];
const ws = new WebSocket(`ws://127.0.0.1:${port}/`);
ws.binaryType = "arraybuffer";
const fail = (why) => { console.log(why); process.exit(1); };
setTimeout(() => fail("TIMEOUT"), 10000);
ws.onerror = () => fail("ERROR");
ws.onopen = () => ws.send(new Uint8Array([0, 255, 128, 7]));
ws.onmessage = (event) => {
  const got = Array.from(new Uint8Array(event.data));
  if (!(event.data instanceof ArrayBuffer) || got.join() !== "0,255,128,7") fail("WRONG " + got);
  console.log("OK");
  process.exit(0);
};
"#;

#[test]
fn a_websocket_echoes_binary_messages_to_node() {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("node is not installed, skipping the WebSocket check");
        return;
    }
    let port = free_port();
    start_server(port, BINARY_ECHO);
    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(BINARY_CLIENT)
        .arg(port.to_string())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "OK",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

const SELECT_SERVER: &str = "let news = channel()\nfn chat(socket: channel) {\n    while true {\n        select {\n            message = receive(socket) => {\n                if message == none {\n                    return\n                }\n                if message == \"bye\" {\n                    close(socket, 4000, \"see you\")\n                    return\n                }\n                send(socket, \"heard \" + message)\n            }\n            item = receive(news) => send(socket, \"news \" + item)\n        }\n    }\n}\nfn handle(request: Request) -> Response {\n    return Response.websocket(chat)\n}";

#[test]
fn select_waits_on_sockets_and_close_sends_the_program_code() {
    use std::io::{Read, Write};
    let port = free_port();
    start_server(port, SELECT_SERVER);
    let (mut socket, head) = upgrade(port, "/");
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    socket
        .write_all(&[0x81, 0x82, 0, 0, 0, 0, b'h', b'i'])
        .unwrap();
    let mut heard = [0u8; 10];
    socket.read_exact(&mut heard).unwrap();
    assert_eq!(&heard, b"\x81\x08heard hi");
    socket
        .write_all(&[0x81, 0x83, 0, 0, 0, 0, b'b', b'y', b'e'])
        .unwrap();
    let mut rest = Vec::new();
    socket.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, b"\x88\x09\x0f\xa0see you");
    assert_eq!(
        error("close(channel(), 1000)").message,
        "close on a channel takes no code or reason"
    );
    assert_eq!(
        error("close(1)").message,
        "close needs a channel or a websocket, got number"
    );
}

const CLOSE_CLIENT: &str = r#"
const port = process.argv[1];
const ws = new WebSocket(`ws://127.0.0.1:${port}/`);
const fail = (why) => { console.log(why); process.exit(1); };
setTimeout(() => fail("TIMEOUT"), 10000);
ws.onerror = () => fail("ERROR");
ws.onopen = () => ws.send("bye");
ws.onclose = (event) => {
  if (event.code !== 4000 || event.reason !== "see you" || !event.wasClean) fail("CLOSE " + event.code + " " + event.reason + " " + event.wasClean);
  console.log("OK");
  process.exit(0);
};
"#;

#[test]
fn a_close_from_the_program_reaches_node_with_its_code_and_reason() {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("node is not installed, skipping the WebSocket check");
        return;
    }
    let port = free_port();
    start_server(port, SELECT_SERVER);
    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(CLOSE_CLIENT)
        .arg(port.to_string())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "OK",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn past_max_connections_new_ones_wait_in_the_backlog() {
    use std::io::{Read, Write};
    let port = free_port();
    let source = format!(
        "fn handle(request: Request) -> Response {{\n    return Response.text(\"ok\")\n}}\nHttp.serve_with({port}, handle, {{ max_connections: 5 }})"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
    std::thread::sleep(std::time::Duration::from_millis(100));
    let mut idle: Vec<_> = (0..5)
        .map(|_| std::net::TcpStream::connect(format!("localhost:{port}")).unwrap())
        .collect();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let mut waiting = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    waiting
        .write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    waiting
        .set_read_timeout(Some(std::time::Duration::from_millis(300)))
        .unwrap();
    let mut first = [0u8; 1];
    assert!(waiting.read(&mut first).is_err(), "answered past the limit");
    idle.pop();
    waiting
        .set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    let mut out = Vec::new();
    waiting.read_to_end(&mut out).unwrap();
    assert!(String::from_utf8_lossy(&out).starts_with("HTTP/1.1 200 OK"));
}

const PROTOCOL_SERVER: &str = "fn echo(socket: channel) {\n    let message = receive(socket)\n    while message != none {\n        send(socket, \"echo: \" + message)\n        message = receive(socket)\n    }\n}\nfn handle(request: Request) -> Response {\n    if request.path == \"/wrong\" {\n        return Response.websocket_with(echo, { protocol: \"never.offered\" })\n    }\n    let protocol = request.protocol([\"chat.v2\", \"chat.v1\"])\n    return Response.websocket_with(echo, { protocol: protocol })\n}";

fn upgrade_with(port: u16, path: &str, extra: &str) -> (std::net::TcpStream, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() == 1 {
        head.push(byte[0]);
    }
    (stream, String::from_utf8_lossy(&head).into_owned())
}

fn raw_deflate(data: &[u8]) -> Vec<u8> {
    let mut compress = flate2::Compress::new(flate2::Compression::default(), false);
    let mut out = Vec::with_capacity(data.len() + 64);
    compress
        .compress_vec(data, &mut out, flate2::FlushCompress::Sync)
        .unwrap();
    out.truncate(out.len() - 4);
    out
}

fn raw_inflate(data: &[u8]) -> Vec<u8> {
    let mut input = data.to_vec();
    input.extend_from_slice(&[0, 0, 0xff, 0xff]);
    let mut out = Vec::with_capacity(100_000);
    flate2::Decompress::new(false)
        .decompress_vec(&input, &mut out, flate2::FlushDecompress::Sync)
        .unwrap();
    out
}

fn masked_frame(first: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![first];
    match payload.len() {
        len @ 0..=125 => out.push(0x80 | len as u8),
        len => {
            out.push(0x80 | 0x7e);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
    }
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(payload);
    out
}

#[test]
fn subprotocols_are_chosen_from_the_program_list_and_messages_are_compressed() {
    use std::io::{Read, Write};
    let port = free_port();
    start_server(port, PROTOCOL_SERVER);
    let (mut socket, head) = upgrade_with(
        port,
        "/",
        "Sec-WebSocket-Protocol: chat.v1, chat.v2\r\nSec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n",
    );
    assert!(head.starts_with("HTTP/1.1 101"), "{head}");
    assert!(
        head.contains("sec-websocket-protocol: chat.v2\r\n"),
        "{head}"
    );
    assert!(
            head.contains("sec-websocket-extensions: permessage-deflate; server_no_context_takeover; client_no_context_takeover\r\n"),
            "{head}"
        );
    socket
        .write_all(&masked_frame(
            0xc1,
            &[0xf2, 0x48, 0xcd, 0xc9, 0xc9, 0x07, 0x00],
        ))
        .unwrap();
    let mut short = [0u8; 13];
    socket.read_exact(&mut short).unwrap();
    assert_eq!(&short, b"\x81\x0becho: Hello");
    let long = "a".repeat(5000);
    socket
        .write_all(&masked_frame(0xc1, &raw_deflate(long.as_bytes())))
        .unwrap();
    let mut top = [0u8; 2];
    socket.read_exact(&mut top).unwrap();
    assert_eq!(top[0], 0xc1, "a long reply is compressed");
    let len = usize::from(top[1] & 0x7f);
    assert!(len < 126, "{len}");
    let mut body = vec![0u8; len];
    socket.read_exact(&mut body).unwrap();
    assert_eq!(raw_inflate(&body), format!("echo: {long}").into_bytes());

    let (_, plain) = upgrade_with(port, "/", "");
    assert!(plain.starts_with("HTTP/1.1 101"), "{plain}");
    assert!(!plain.contains("sec-websocket-protocol"), "{plain}");
    assert!(!plain.contains("sec-websocket-extensions"), "{plain}");

    let (_, wrong) = upgrade_with(port, "/wrong", "Sec-WebSocket-Protocol: chat.v1\r\n");
    assert!(wrong.starts_with("HTTP/1.1 500"), "{wrong}");
}

const PROTOCOL_CLIENT: &str = r#"
const port = process.argv[1];
const ws = new WebSocket(`ws://127.0.0.1:${port}/`, ["chat.v1", "chat.v2"]);
const long = "b".repeat(70000);
const fail = (why) => { console.log(why); process.exit(1); };
setTimeout(() => fail("TIMEOUT"), 10000);
ws.onerror = () => fail("ERROR");
ws.onopen = () => {
  if (ws.protocol !== "chat.v2") fail("PROTOCOL " + ws.protocol);
  ws.send(long);
};
ws.onmessage = (event) => {
  if (event.data !== "echo: " + long) fail("WRONG");
  console.log("OK " + ws.extensions);
  process.exit(0);
};
"#;

#[test]
fn node_gets_the_chosen_protocol_and_long_messages_back() {
    if std::process::Command::new("node")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("node is not installed, skipping the WebSocket check");
        return;
    }
    let port = free_port();
    start_server(port, PROTOCOL_SERVER);
    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(PROTOCOL_CLIENT)
        .arg(port.to_string())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.starts_with("OK"),
        "{stdout} {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains("permessage-deflate"), "{stdout}");
}

#[test]
fn the_websocket_client_talks_to_the_server_like_a_channel() {
    let port = free_port();
    start_server(port, ECHO_SERVER);
    let client = format!(
        "let ws = Http.websocket(\"ws://127.0.0.1:{port}/\")\nsend(ws, \"hi\")\nlet first = receive(ws)\nlet long = \"z\".repeat(70000)\nsend(ws, long)\nlet second = receive(ws) ?? \"\"\nclose(ws)\nlet after = receive(ws)\n\"${{first}} ${{len(second)}} ${{after}}\""
    );
    assert_eq!(string(&client), "echo: hi 70006 none");

    let binary_port = free_port();
    start_server(binary_port, BINARY_ECHO);
    let client = format!(
        "let ws = Http.websocket(\"ws://localhost:{binary_port}/data\")\nlet quiet = channel()\nsend(ws, \"\u{e9}\".to_bytes().slice(0, 1))\nlet got = none\nselect {{\n    message = receive(ws) => got = message\n    receive(quiet) => got = \"wrong\"\n}}\nclose(ws, 4001, \"done\")\n\"${{got}} ${{got == \"\u{e9}\".to_bytes().slice(0, 1)}}\""
    );
    assert_eq!(string(&client), "<1 bytes> true");
}

#[test]
fn the_websocket_client_speaks_wss_and_names_what_went_wrong() {
    let port = free_port();
    let source = format!(
        "{ECHO_SERVER}\nHttp.serve_tls({port}, \"tests/khipu-cert.pem\", \"tests/khipu-key.pem\", handle)"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
    let client = format!(
        "let ws = Http.websocket_with(\"wss://localhost:{port}/\", {{ certificate: \"tests/khipu-cert.pem\", protocols: [\"chat.v1\"] }})\nsend(ws, \"secret\")\nlet got = receive(ws)\nclose(ws)\ngot"
    );
    assert_eq!(string(&client), "echo: secret");
    let untrusted = error(&format!("Http.websocket(\"wss://localhost:{port}/\")")).message;
    assert!(
        untrusted.starts_with(&format!("cannot reach wss://localhost:{port}/:")),
        "{untrusted}"
    );
    assert!(untrusted.contains("certificate"), "{untrusted}");
    assert_eq!(
        error("Http.websocket(\"http://localhost/\")").message,
        "Http.websocket needs a ws:// or wss:// address, got http://localhost/"
    );
    assert_eq!(
        error("Http.websocket(\"ws://localhost/a\\nx-evil: 1\")").message,
        "Http.websocket cannot use an address with spaces or control characters, got \"ws://localhost/a\\nx-evil: 1\""
    );
    assert_eq!(
        error("Http.websocket_with(\"ws://localhost/\", { protocols: [\"a\\nb\"] })").message,
        "a websocket protocol must be a token, got \"a\\nb\""
    );
    let plain = free_port();
    start_server(
        plain,
        "fn handle(request: Request) -> Response {\n    return Response.text(\"no\")\n}",
    );
    assert_eq!(
        error(&format!("Http.websocket(\"ws://localhost:{plain}/\")")).message,
        format!("ws://localhost:{plain}/ did not accept the websocket: HTTP/1.1 200 OK")
    );
}

fn read_client_frame(stream: &mut std::net::TcpStream) -> (u8, Vec<u8>) {
    use std::io::Read;
    let mut head = [0u8; 2];
    stream.read_exact(&mut head).unwrap();
    let len = match head[1] & 0x7f {
        126 => {
            let mut wide = [0u8; 2];
            stream.read_exact(&mut wide).unwrap();
            u16::from_be_bytes(wide) as usize
        }
        short => short as usize,
    };
    let mut mask = [0u8; 4];
    stream.read_exact(&mut mask).unwrap();
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).unwrap();
    for (at, byte) in payload.iter_mut().enumerate() {
        *byte ^= mask[at % 4];
    }
    (head[0], payload)
}

fn raw_websocket_peer(
    answer: &'static str,
    talk: impl FnOnce(std::net::TcpStream) + Send + 'static,
) -> (u16, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, heads) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap() == 1 {
            head.push(byte[0]);
        }
        let head = String::from_utf8_lossy(&head).into_owned();
        let key = head
            .lines()
            .find_map(|line| line.strip_prefix("sec-websocket-key: "))
            .unwrap()
            .trim()
            .to_string();
        let digest = ring::digest::digest(
            &ring::digest::SHA1_FOR_LEGACY_USE_ONLY,
            format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes(),
        );
        let accept = crate::encoding::base64(digest.as_ref());
        stream
                .write_all(
                    format!(
                        "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {accept}\r\n{answer}\r\n"
                    )
                    .as_bytes(),
                )
                .unwrap();
        let _ = sender.send(head);
        talk(stream);
    });
    (port, heads)
}

#[test]
fn the_websocket_client_reads_the_chosen_protocol() {
    let port = free_port();
    start_server(port, PROTOCOL_SERVER);
    let client = format!(
        "let ws = Http.websocket_with(\"ws://127.0.0.1:{port}/\", {{ protocols: [\"chat.v1\", \"chat.v2\"] }})\nlet long = \"y\".repeat(70000)\nsend(ws, long)\nlet back = receive(ws) ?? \"\"\nlet plain = Http.websocket(\"ws://127.0.0.1:{port}/\")\nlet chosen = \"${{ws.protocol()}} ${{plain.protocol()}} ${{channel().protocol()}} ${{len(back)}}\"\nclose(ws)\nclose(plain)\nchosen"
    );
    assert_eq!(string(&client), "chat.v2 none none 70006");
    let (wrong, _) = raw_websocket_peer("sec-websocket-protocol: chat.v9\r\n", drop);
    assert_eq!(
        error(&format!(
            "Http.websocket_with(\"ws://127.0.0.1:{wrong}/\", {{ protocols: [\"chat.v1\"] }})"
        ))
        .message,
        format!("ws://127.0.0.1:{wrong}/ chose a websocket protocol it was not offered: chat.v9")
    );
    let (odd, _) = raw_websocket_peer("sec-websocket-extensions: x-unknown\r\n", drop);
    assert_eq!(
        error(&format!("Http.websocket(\"ws://127.0.0.1:{odd}/\")")).message,
        format!("ws://127.0.0.1:{odd}/ answered with an extension it was not offered: x-unknown")
    );
}

#[test]
fn the_websocket_client_compresses_and_answers_pings_kept_alive() {
    use std::io::Write;
    let (port, heads) = raw_websocket_peer(
        "sec-websocket-extensions: permessage-deflate; server_no_context_takeover; client_no_context_takeover\r\n",
        |mut stream| {
            stream
                .set_read_timeout(Some(std::time::Duration::from_millis(100)))
                .unwrap();
            let quiet_until = std::time::Instant::now() + std::time::Duration::from_millis(1200);
            let mut pings = 0;
            while std::time::Instant::now() < quiet_until {
                let mut head = [0u8; 2];
                if std::io::Read::read_exact(&mut stream, &mut head).is_err() {
                    continue;
                }
                assert_eq!(head, [0x89, 0x80]);
                let mut mask = [0u8; 4];
                std::io::Read::read_exact(&mut stream, &mut mask).unwrap();
                stream.write_all(&[0x8a, 0x00]).unwrap();
                pings += 1;
            }
            assert!(pings >= 2, "{pings} pings");
            stream.set_read_timeout(None).unwrap();
            let message = "late ".repeat(40);
            let mut frame = vec![0xc1, 0];
            let packed = raw_deflate(message.as_bytes());
            frame[1] = packed.len() as u8;
            frame.extend_from_slice(&packed);
            stream.write_all(&frame).unwrap();
            let (first, payload) = loop {
                let frame = read_client_frame(&mut stream);
                if frame.0 != 0x89 {
                    break frame;
                }
            };
            assert_eq!(first, 0xc1);
            assert_eq!(raw_inflate(&payload), "reply ".repeat(30).into_bytes());
            let _ = std::io::Read::read_to_end(&mut stream, &mut Vec::new());
        },
    );
    let client = format!(
        "let ws = Http.websocket_with(\"ws://127.0.0.1:{port}/\", {{ ping_interval: 0.2, ping_timeout: 0.3 }})\nlet got = receive(ws) ?? \"\"\nsend(ws, \"reply \".repeat(30))\nclose(ws)\n\"${{len(got)}} ${{got.slice(0, 5)}}\""
    );
    assert_eq!(string(&client), "200 late ");
    let head = heads.recv().unwrap();
    assert!(
            head.contains("sec-websocket-extensions: permessage-deflate; server_no_context_takeover; client_no_context_takeover\r\n"),
            "{head}"
        );
}

#[test]
fn the_websocket_client_times_out_on_a_silent_peer() {
    let (port, _) = raw_websocket_peer("", |mut stream| {
        let mut seen = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stream, &mut seen);
        assert_eq!(seen.get(..2), Some(&[0x89, 0x80][..]), "{seen:?}");
    });
    let source: &'static str = Box::leak(
            format!(
                "let ws = Http.websocket_with(\"ws://127.0.0.1:{port}/\", {{ ping_interval: 0.2, ping_timeout: 0.3 }})\nlet quiet = channel()\n\nselect {{\n    message = receive(ws) => print(message)\n    receive(quiet) => print(\"wrong\")\n}}"
            )
            .into_boxed_str(),
        );
    let started = std::time::Instant::now();
    let timed_out = error_within(source, 10);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(
        (timed_out.line, timed_out.message),
        (
            4,
            format!(
                "the websocket to ws://127.0.0.1:{port}/ timed out: no answer to a ping within 0.3 seconds"
            )
        )
    );
    assert_eq!(
        error("Http.websocket_with(\"ws://127.0.0.1:1/\", { ping_timeout: 0 })").message,
        "the websocket option ping_timeout must be a number of seconds above 0, got 0"
    );
}

#[test]
fn https_serving_with_a_checked_in_self_signed_cert() {
    let port = free_port();
    let source = format!(
        "fn handle(request: Request) -> Response {{\n    return Response.text(\"secure\")\n}}\nHttp.serve_tls({port}, \"tests/khipu-cert.pem\", \"tests/khipu-key.pem\", handle)"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    let mut up = false;
    for _ in 0..100 {
        if std::net::TcpStream::connect(format!("localhost:{port}")).is_ok() {
            up = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(up, "tls server never came up");

    use rustls::pki_types::pem::PemObject;
    let cert = rustls::pki_types::CertificateDer::from_pem_file("tests/khipu-cert.pem").unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(cert).unwrap();
    let config = rustls::ClientConfig::builder_with_provider(super::tls::crypto())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from("localhost".to_string()).unwrap();
    let conn = rustls::ClientConnection::new(std::sync::Arc::new(config), name).unwrap();
    let sock = std::net::TcpStream::connect(format!("localhost:{port}")).unwrap();
    let mut tls = rustls::StreamOwned::new(conn, sock);
    use std::io::{Read, Write};
    tls.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut out = Vec::new();
    let _ = tls.read_to_end(&mut out);
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
    assert!(text.ends_with("secure"), "{text}");
}

#[test]
fn request_ip_is_the_peer_address_and_forwarded_for_only_from_a_trusted_proxy() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.text(\"ip=${request.ip ?? \"none\"}\")\n}",
    );
    let plain = raw_get(port, "/");
    assert!(plain.ends_with("ip=127.0.0.1"), "{plain}");
    let forwarded = http_exchange(
        port,
        b"GET / HTTP/1.1\r\nHost: x\r\nX-Forwarded-For: 203.0.113.7\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(forwarded.1, b"ip=127.0.0.1", "{forwarded:?}");

    let trusting = free_port();
    let source = format!(
        "fn handle(request: Request) -> Response {{\n    return Response.text(\"ip=${{request.ip ?? \"none\"}}\")\n}}\nHttp.serve_with({trusting}, handle, {{ trusted_proxies: [\"127.0.0.1\", \"10.0.0.2\"] }})"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(trusting);
    let forwarded = http_exchange(
        trusting,
        b"GET / HTTP/1.1\r\nHost: x\r\nX-Forwarded-For: 6.6.6.6, 203.0.113.7\r\nX-Forwarded-For: 10.0.0.2\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(forwarded.1, b"ip=203.0.113.7", "{forwarded:?}");
}

#[test]
fn the_client_address_walks_forwarded_for_from_the_right_past_trusted_proxies() {
    use super::server::client;
    let local: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    let proxy: std::net::IpAddr = "10.0.0.2".parse().unwrap();
    let trusted = [local, proxy];
    let header = |value| [("x-forwarded-for", value)];
    assert_eq!(client(local, &header("1.2.3.4"), &[]), local);
    assert_eq!(
        client(local, &header("6.6.6.6, 1.2.3.4, 10.0.0.2"), &trusted).to_string(),
        "1.2.3.4"
    );
    assert_eq!(client(local, &header("10.0.0.2"), &trusted), proxy);
    assert_eq!(client(local, &header("junk, 10.0.0.2"), &trusted), proxy);
    assert_eq!(
        client(local, &header("203.0.113.7,"), &trusted).to_string(),
        "203.0.113.7"
    );
    assert_eq!(
        client(local, &header("203.0.113.7, , 10.0.0.2,  "), &trusted).to_string(),
        "203.0.113.7"
    );
    assert_eq!(client(local, &[], &trusted), local);
    assert_eq!(
        client(local, &header(" 2001:db8::1 "), &trusted).to_string(),
        "2001:db8::1"
    );
}

#[test]
fn trusted_proxies_must_be_addresses() {
    let message = error(
        "fn handle(request: Request) -> Response {\n    return Response.text(\"\")\n}\nHttp.serve_with(20999, handle, { trusted_proxies: [\"proxy.local\"] })",
    )
    .message;
    assert!(
        message.contains(
            "'trusted_proxies' should hold addresses such as 10.0.0.1 or ::1, got 'proxy.local'"
        ),
        "{message}"
    );
}

#[test]
fn a_path_matches_a_pattern_piece_by_piece_and_is_charged_for_its_length() {
    for (pattern, path, matched) in [
        ("/", "/", "[]"),
        ("/a/b", "/a/b", "[]"),
        ("/a/b", "/a/c", "none"),
        ("/a", "/a/", "none"),
        ("/a/", "/a", "none"),
        ("", "", "[]"),
        ("/:x/é/:y", "/1/é/", "[[\"x\", \"1\"], [\"y\", \"\"]]"),
        ("/:/a", "/b/a", "[[\"\", \"b\"]]"),
        ("/a:b", "/axb", "none"),
    ] {
        assert_eq!(
            string(&format!("\"${{match_path(\"{pattern}\", \"{path}\")}}\"")),
            matched,
            "{pattern} {path}"
        );
    }
    assert_eq!(
        super::match_path(&[Value::str("/"), Value::Number(1.0)]).unwrap_err(),
        "match_path needs a string, got number"
    );
    let work = |length: usize| {
        let args = [Value::str("/a"), Value::str(&"b".repeat(length))];
        let before = crate::value::charged();
        super::match_path(&args).unwrap();
        crate::value::charged() - before
    };
    assert_eq!(work(1000) - work(10), 990);
}

#[test]
fn a_large_upload_goes_through_a_temporary_file_and_not_through_memory() {
    use std::io::{Read, Write};
    let port = free_port();
    let dir = std::env::temp_dir().join(format!("khipu-large-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let saved = dir.join("saved");
    start_server(
        port,
        &format!(
            "fn handle(request: Request) -> Response {{\n    if request.path == \"/size\" {{\n        return Response.text(\"${{request.bytes.len()}} ${{request.body.len()}}\")\n    }}\n    let form = request.form()\n    let file = form.files[0]\n    file.save(\"{}\")\n    return Response.text(\"${{form.get(\"a\")}} ${{file.size}} ${{file.held.len()}} ${{file.bytes().len()}} ${{form.get(\"b\")}}\")\n}}",
            saved.display()
        ),
    );
    let content: Vec<u8> = (0..3_000_000u32)
        .map(|n| (n.wrapping_mul(n) >> 7) as u8)
        .collect();
    let mut body = b"--cut\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--cut\r\nContent-Disposition: form-data; name=\"f\"; filename=\"f\"\r\n\r\n".to_vec();
    body.extend_from_slice(&content);
    body.extend_from_slice(
        b"\r\n--cut\r\nContent-Disposition: form-data; name=\"b\"\r\n\r\n2\r\n--cut--\r\n",
    );
    let head = |path: &str, more: &str| {
        format!(
            "POST {path} HTTP/1.1\r\nContent-Type: multipart/form-data; boundary=cut\r\nContent-Length: {}\r\n{more}\r\n",
            body.len()
        )
    };
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let mut both = head("/", "").into_bytes();
    both.extend_from_slice(&body);
    both.extend_from_slice(head("/size", "Expect: 100-continue\r\n").as_bytes());
    stream.write_all(&both).unwrap();
    let answer = read_available(&mut stream);
    assert!(answer.contains("\r\n\r\n1 3000000 3 3000000 2"), "{answer}");
    let mut all = answer;
    while !all.ends_with("HTTP/1.1 100 Continue\r\n\r\n") {
        all += &read_available(&mut stream);
    }
    assert!(std::fs::read(&saved).unwrap() == content);
    stream.write_all(&body).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(
        answer.contains(&format!("\r\n\r\n{} ", body.len())),
        "{answer}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_form_that_cannot_be_read_is_the_mistake_of_the_client() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.text(\"${request.form().fields.len()}\")\n}",
    );
    let answer = raw_get(port, "/");
    assert!(
        answer.starts_with("HTTP/1.1 415 Unsupported Media Type\r\n"),
        "{answer}"
    );
    assert!(
        answer.ends_with("the request does not hold a form, its content type is ''"),
        "{answer}"
    );
}

const EVENTS: &str = "fn ticks(client: channel) {
    send(client, \"first\")
    send(client, { id: \"2\", event: \"tick\", data: { n: [1, 2] }, retry: 1.5 })
    close(client)
}

fn forever(client: channel, left: channel) {
    let n = 0
    while !client.is_closed() {
        send(client, \"${n}\")
        n = n + 1
        let quiet = channel()
        spawn(fn() { close(quiet) })
        receive(quiet)
    }
    send(left, send(client, \"nobody hears this\"))
}

let left = channel()

fn handle(request: Request) -> Response {
    let client = channel()
    if request.path == \"/left\" {
        return Response.text(\"heard: ${receive(left)}\")
    }
    if request.path == \"/forever\" {
        spawn(forever, client, left)
        return Response.events(client)
    }
    if request.path == \"/queued\" {
        ticks(client)
        return Response.events(client)
    }
    if request.path == \"/wrong\" {
        send(client, 7)
        return Response.events(client)
    }
    if request.path == \"/quiet\" {
        return Response.events(client)
    }
    spawn(ticks, client)
    return Response.events(client)
}
";

#[test]
fn events_are_sent_as_they_happen_and_read_back_by_the_client() {
    let port = free_port();
    start_server(port, EVENTS);
    for path in ["/", "/queued"] {
        let mut client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        std::io::Write::write_all(
            &mut client,
            format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes(),
        )
        .unwrap();
        let mut raw = String::new();
        std::io::Read::read_to_string(&mut client, &mut raw).unwrap();
        assert!(
            raw.starts_with("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n"),
            "{raw}"
        );
        assert!(raw.contains("connection: close\r\n\r\n"), "{raw}");
        assert!(!raw.contains("content-length"), "{raw}");
        assert!(
            raw.ends_with(
                "\r\n\r\ndata: first\n\nid: 2\nevent: tick\ndata: {\"n\":[1,2]}\nretry: 1500\n\n"
            ),
            "{raw}"
        );
        assert_eq!(
            string(&format!(
                "let events = Http.events(\"http://localhost:{port}{path}\")\n\"${{receive(events)}} ${{receive(events)}} ${{receive(events)}} ${{events.is_closed()}}\""
            )),
            "{data: \"first\", event: \"message\", id: none, retry: none} {data: \"{\"n\":[1,2]}\", event: \"tick\", id: \"2\", retry: 1.5} none true"
                .replace("{\"n\"", "{\\\"n\\\"")
        );
    }
    let raw = raw_get(port, "/wrong");
    assert!(raw.contains("internal server error"), "{raw}");
}

#[test]
fn a_client_that_leaves_ends_its_events_and_harms_nobody() {
    let port = free_port();
    start_server(port, EVENTS);
    let count = number(&format!(
        "let events = Http.events(\"http://localhost:{port}/forever\")\nlet first = receive(events)\nlet second = receive(events)\nclose(events)\nfirst.data.to_number() + second.data.to_number()"
    ));
    assert_eq!(count, 1.0);
    assert!(raw_get(port, "/left").ends_with("heard: false"));
    let mut quiet = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    std::io::Write::write_all(&mut quiet, b"GET /quiet HTTP/1.1\r\n\r\n").unwrap();
    assert!(read_available(&mut quiet).contains("text/event-stream"));
}

#[test]
fn an_answer_that_is_not_events_is_an_error_that_shows_it() {
    let port = free_port();
    start_server(
        port,
        "fn handle(request: Request) -> Response {\n    return Response.error(401, \"no key\")\n}",
    );
    assert_eq!(
        error(&format!("Http.events(\"http://localhost:{port}/\")")).message,
        format!(
            "http://localhost:{port}/ did not answer with events: status 401, type 'text/plain; charset=utf-8': no key"
        )
    );
}

#[test]
fn a_folder_is_served_in_one_call_with_large_files_in_pieces() {
    let port = free_port();
    let dir = std::env::temp_dir().join(format!("khipu-folder-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    let content: Vec<u8> = (0..3_000_000u32)
        .map(|n| (n.wrapping_mul(n) >> 7) as u8)
        .collect();
    std::fs::write(dir.join("large.bin"), &content).unwrap();
    std::fs::write(dir.join("index.html"), "home").unwrap();
    let folder = dir.display().to_string();
    let source = format!(
        "fn hello(request: Request, params: list<list<string>>) -> Response {{\n    return Response.text(\"hello\")\n}}\nHttp.serve({port}, Http.router([Route {{ method: \"GET\", pattern: \"/hello\", handler: hello }}], Http.files(\"{folder}\")))"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
    assert!(raw_get(port, "/hello").ends_with("hello"));
    assert!(raw_get(port, "/").ends_with("home"));
    let (head, body) = http_exchange(
        port,
        b"GET /large.bin HTTP/1.1\r\nConnection: close\r\n\r\n",
    );
    assert!(head.contains("content-length: 3000000\r\n"), "{head}");
    assert!(body == content);
    let (head, body) = http_exchange(
        port,
        b"GET /large.bin HTTP/1.1\r\nRange: bytes=1000000-2500000\r\nConnection: close\r\n\r\n",
    );
    assert!(
        head.starts_with("HTTP/1.1 206 Partial Content\r\n"),
        "{head}"
    );
    assert!(body == content[1_000_000..=2_500_000]);
    let (head, body) = http_exchange(
        port,
        b"HEAD /large.bin HTTP/1.1\r\nConnection: close\r\n\r\n",
    );
    assert!(head.contains("content-length: 3000000\r\n"), "{head}");
    assert!(body.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

const AROUND: &str = "fn note(request: Request, params: list<list<string>>) -> Response {
    return Response.text(\"${request.param_number(\"id\") + (request.query_number(\"more\") ?? 0)}\")
}
fn wrong(request: Request, params: list<list<string>>) -> Response {
    return Response.text(request.param(\"name\"))
}
fn json(request: Request, params: list<list<string>>) -> Response {
    return Response.from_json(request.json())
}
fn wait(request: Request, params: list<list<string>>) -> Response {
    receive(channel())
    return Response.no_content()
}
fn work(request: Request, params: list<list<string>>) -> Response {
    let text = \"\"
    while true {
        text = \"${text.len()}\"
    }
    return Response.text(text)
}
fn moved(request: Request, params: list<list<string>>) -> Response {
    return Response.redirect(\"/notes/7\")
}
fn empty(request: Request, params: list<list<string>>) -> Response {
    return Response.no_content()
}
let routes = [
    Route { method: \"GET\", pattern: \"/notes/:id\", handler: note },
    Route { method: \"GET\", pattern: \"/wrong\", handler: wrong },
    Route { method: \"POST\", pattern: \"/json\", handler: json, max_body: 10 },
    Route { method: \"GET\", pattern: \"/wait\", handler: wait, timeout: 0.2 },
    Route { method: \"GET\", pattern: \"/work\", handler: work, timeout: 0.2 },
    Route { method: \"GET\", pattern: \"/moved\", handler: moved },
    Route { method: \"GET\", pattern: \"/empty\", handler: empty },
]
fn missing(request: Request) -> Response {
    return Response.error(404, \"not found\")
}
";

fn around_server() -> u16 {
    let port = free_port();
    let source = format!(
        "{AROUND}let handler = Http.router(routes, missing)\nHttp.serve({port}, Http.secure(Http.cors(handler, {{ origins: [\"https://a.example\"], credentials: true, exposes: [\"x-total\"] }}), {{ \"x-frame-options\": \"SAMEORIGIN\", \"referrer-policy\": none }}))"
    );
    std::thread::spawn(move || {
        let _ = run(&source);
    });
    ready(port);
    port
}

fn asked(port: u16, request: &str) -> (String, String) {
    let (head, body) = http_exchange(port, request.as_bytes());
    (head, String::from_utf8(body).unwrap())
}

#[test]
fn a_parameter_that_is_wrong_is_the_mistake_of_the_client_and_is_named() {
    let port = around_server();
    for (request, status, body) in [
        ("GET /notes/7", 200, "7"),
        ("GET /notes/7?more=2.5", 200, "9.5"),
        (
            "GET /notes/x",
            400,
            "the parameter 'id' should be a number, got 'x'",
        ),
        (
            "GET /notes/inf",
            400,
            "the parameter 'id' should be a number, got 'inf'",
        ),
        (
            "GET /notes/7?more=",
            400,
            "the parameter 'more' should be a number, got ''",
        ),
        ("GET /wrong", 500, "internal server error"),
        ("GET /moved", 303, ""),
        ("GET /empty", 204, ""),
    ] {
        let (head, got) = asked(
            port,
            &format!("{request} HTTP/1.1\r\nConnection: close\r\n\r\n"),
        );
        assert!(
            head.starts_with(&format!("HTTP/1.1 {status} ")),
            "{request}: {head}"
        );
        assert_eq!(got, body, "{request}");
        assert!(head.contains("x-frame-options: SAMEORIGIN\r\n"), "{head}");
        assert_eq!(head.contains("content-length"), status != 204, "{head}");
    }
    let (head, _) = asked(port, "GET /moved HTTP/1.1\r\nConnection: close\r\n\r\n");
    assert!(head.contains("location: /notes/7\r\n"), "{head}");
}

#[test]
fn a_route_has_limits_of_its_own_for_size_and_time() {
    let port = around_server();
    let post = |body: &str| {
        format!(
            "POST /json HTTP/1.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    };
    assert_eq!(asked(port, &post("[1]")).1, "[1]");
    let (head, body) = asked(port, &post("[1,2,3,4,5,6]"));
    assert!(head.starts_with("HTTP/1.1 413 "), "{head}");
    assert_eq!(body, "the body may have at most 10 bytes, got 13");
    let (head, _) = asked(port, &post("[1"));
    assert!(head.starts_with("HTTP/1.1 400 "), "{head}");
    for path in ["/wait", "/work"] {
        let (head, body) = asked(
            port,
            &format!("GET {path} HTTP/1.1\r\nConnection: close\r\n\r\n"),
        );
        assert!(
            head.starts_with("HTTP/1.1 504 Gateway Timeout\r\n"),
            "{head}"
        );
        assert_eq!(
            body,
            "the request took longer than the 0.2 s its route allows"
        );
    }
    assert_eq!(
        asked(port, "GET /notes/1 HTTP/1.1\r\nConnection: close\r\n\r\n").1,
        "1"
    );
}

#[test]
fn a_page_from_an_allowed_origin_may_read_answers_and_errors_and_no_other() {
    let port = around_server();
    let from = |method: &str, path: &str, origin: &str, more: &str| {
        let request = format!(
            "{method} {path} HTTP/1.1\r\nOrigin: {origin}\r\n{more}Connection: close\r\n\r\n"
        );
        asked(port, &request).0
    };
    for path in ["/notes/7", "/notes/x", "/wrong", "/none"] {
        let head = from("GET", path, "https://a.example", "");
        for line in [
            "access-control-allow-origin: https://a.example\r\n",
            "access-control-allow-credentials: true\r\n",
            "access-control-expose-headers: x-total\r\n",
            "vary: origin\r\n",
            "x-content-type-options: nosniff\r\n",
        ] {
            assert!(head.contains(line), "{path}: {head}");
        }
        assert!(!head.contains("referrer-policy"), "{head}");
    }
    let head = from("GET", "/notes/7", "https://b.example", "");
    assert!(
        head.contains("vary: origin\r\n") && !head.contains("access-control"),
        "{head}"
    );
    let ask = "Access-Control-Request-Method: PUT\r\nAccess-Control-Request-Headers: x-key\r\n";
    let head = from("OPTIONS", "/notes/7", "https://a.example", ask);
    assert!(head.starts_with("HTTP/1.1 204 No Content\r\n"), "{head}");
    assert!(
        head.contains("access-control-allow-headers: x-key\r\n"),
        "{head}"
    );
    assert!(
        head.contains("access-control-allow-methods: GET, HEAD, POST, PUT, PATCH, DELETE\r\n"),
        "{head}"
    );
    assert!(head.contains("access-control-max-age: 600\r\n"), "{head}");
    let head = from("OPTIONS", "/notes/7", "https://b.example", ask);
    assert!(
        head.starts_with("HTTP/1.1 204 ") && !head.contains("access-control"),
        "{head}"
    );
}

#[test]
fn options_for_other_origins_are_checked_before_the_server_starts() {
    let handler = "fn(request: Request) -> Response { return Response.text(\"hi\") }";
    for (options, message) in [
        (
            "{}",
            "Http.cors needs the option origins, a list of origins or \"*\"",
        ),
        (
            "{ origins: \"*\", credentials: true }",
            "Http.cors needs a list of origins to allow credentials, \"*\" is not enough",
        ),
        (
            "{ origins: [\"example.com\"] }",
            "'origins' should hold origins such as https://example.com, got 'example.com'",
        ),
        (
            "{ origins: [\"https://example.com/\"] }",
            "'origins' should hold origins such as https://example.com, got 'https://example.com/'",
        ),
        (
            "{ origins: \"*\", age: 1 }",
            "Http.cors has no option 'age', the options are origins, methods, headers, exposes, credentials, max_age",
        ),
        (
            "{ origins: \"*\", max_age: -1 }",
            "'max_age' should be a number of seconds from 0 up, got -1",
        ),
        (
            "{ origins: \"*\", methods: \"GET\" }",
            "'methods' should be a list of strings, got string",
        ),
    ] {
        assert_eq!(
            error(&format!("Http.cors({handler}, {options})")).message,
            message
        );
    }
}

const REMOTE: &str = "let tries = channel()
send(tries, 0)
fn handle(request: Request) -> Response {
    let headers = request.headers
    let cookie = \"\"
    if keys(headers).contains(\"cookie\") {
        cookie = headers.cookie
    }
    if request.path == \"/login\" {
        return Cookie.set(Response.redirect(\"me?x=1\"), \"sid\", \"7\", { secure: false })
    }
    if request.path == \"/me\" {
        return Response.text(\"${request.method} ${cookie} ${request.query} ${keys(headers).contains(\"content-type\")}\")
    }
    if request.path == \"/away\" {
        return Response.redirect(\"http://127.0.0.1:${request.query}/secret\")
    }
    if request.path == \"/secret\" {
        return Response.text(\"${keys(headers).contains(\"authorization\")} ${keys(headers).contains(\"x-own\")}\")
    }
    if request.path == \"/loop\" {
        return Response.redirect(\"/loop\")
    }
    if request.path == \"/busy\" {
        let n = (receive(tries) ?? 0) + 1
        send(tries, n)
        if n % 3 != 0 {
            return Response { status: 503, body: \"busy\", headers: { \"retry-after\": \"0\" } }
        }
        return Response.text(\"try ${n} ${request.body}\")
    }
    if request.path == \"/form\" {
        let form = request.form_with({ max_file: 5000000 })
        let file = form.files[0]
        return Response.text(\"${form.get(\"name\")} ${form.get(\"age\")} ${file.name} ${file.file_name} ${file.type} ${file.size}\")
    }
    if request.path == \"/large\" {
        return Response { status: 200, body: \"x\".repeat(12000000), headers: {} }
    }
    return Response.text(\"${request.method} ${request.path} ${request.body}\")
}";

fn remote() -> u16 {
    let port = free_port();
    start_server(port, REMOTE);
    port
}

#[test]
fn a_client_keeps_its_base_headers_and_cookies_between_calls() {
    let (port, other) = (remote(), remote());
    let client = format!(
        "let api = Http.client({{ base: \"http://localhost:{port}/\", headers: {{ authorization: \"Bearer x\", \"x-own\": \"1\" }}, cookies: true }})\n"
    );
    for (program, expected) in [
        ("api.get(\"/notes\").body".to_string(), "GET /notes "),
        (
            "api.post(\"notes\", \"hello\").body".to_string(),
            "POST /notes hello",
        ),
        ("api.get(\"\").body".to_string(), "GET / "),
        (
            "api.post_json(\"/login\", 1).body".to_string(),
            "GET sid=7 x=1 false",
        ),
        (
            "api.get(\"/login\").status\nlet reply = api.get(\"/me\")\nreply.body".to_string(),
            "GET sid=7  false",
        ),
        ("api.get(\"/secret\").body".to_string(), "true true"),
        (format!("api.get(\"/away?{other}\").body"), "false true"),
        (
            format!("api.get(\"http://127.0.0.1:{other}/secret\").body"),
            "false false",
        ),
    ] {
        assert_eq!(string(&format!("{client}{program}")), expected, "{program}");
    }
    assert_eq!(
        error(&format!("{client}api.get(\"/loop\")")).message,
        format!("cannot reach http://localhost:{port}/loop: more than 10 redirects")
    );
    assert_eq!(
        string(&format!(
            "Http.client({{}}).get(\"http://localhost:{port}/login\").body"
        )),
        "GET  x=1 false"
    );
}

#[test]
fn a_client_tries_again_when_the_server_is_busy() {
    let port = remote();
    let ask = |retries: u32| {
        string(&format!(
            "let reply = Http.client({{ base: \"http://localhost:{port}\", retries: {retries} }}).post(\"/busy\", \"x\")\n\"${{reply.status}} ${{reply.body}}\""
        ))
    };
    assert_eq!(ask(0), "503 busy");
    assert_eq!(ask(1), "200 try 3 x");
    assert_eq!(ask(1), "503 busy");
    let gone = free_port();
    let started = std::time::Instant::now();
    let message = error(&format!(
        "Http.client({{ retries: 1 }}).get(\"http://localhost:{gone}/\")"
    ))
    .message;
    assert!(
        message.starts_with(&format!("cannot reach http://localhost:{gone}/: ")),
        "{message}"
    );
    assert!(started.elapsed() >= std::time::Duration::from_millis(250));
}

#[test]
fn a_client_asks_for_several_pages_at_once_and_gives_them_in_order() {
    let port = remote();
    assert_eq!(
        string(&format!(
            "let urls: list<string> = []\nfor n in range(20) {{\n    urls.push(\"/${{n}}\")\n}}\nlet bodies: list<string> = []\nfor reply in Http.client({{ base: \"http://localhost:{port}\" }}).get_all(urls) {{\n    bodies.push(reply.body.trim())\n}}\nbodies.join(\",\")"
        )),
        (0..20)
            .map(|n| format!("GET /{n}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let gone = free_port();
    let message = error(&format!(
        "Http.client({{}}).get_all([\"http://localhost:{port}/\", \"http://localhost:{gone}/\"])"
    ))
    .message;
    assert!(
        message.starts_with(&format!("cannot reach http://localhost:{gone}/: ")),
        "{message}"
    );
}

#[test]
fn a_client_sends_files_and_saves_large_answers_without_holding_them() {
    let port = remote();
    let dir = std::env::temp_dir().join(format!("khipu-client-{port}"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("photo.png"), vec![9; 3_000_000]).unwrap();
    let folder = dir.display();
    let client = format!("let api = Http.client({{ base: \"http://localhost:{port}\" }})\n");
    assert_eq!(
        string(&format!(
            "{client}api.upload(\"/form\", {{ name: \"Ada\", age: 36 }}, {{ photo: \"{folder}/photo.png\" }}).body"
        )),
        "Ada 36 photo photo.png image/png 3000000"
    );
    assert_eq!(
        string(&format!(
            "{client}let reply = api.download(\"/large\", \"{folder}/large\")\n\"${{reply.status}} ${{reply.body.len()}} ${{File.read_bytes(\"{folder}/large\").len()}}\""
        )),
        "200 0 12000000"
    );
    assert_eq!(
        string(&format!(
            "{client}let reply = api.download(\"/busy\", \"{folder}/none\")\n\"${{reply.status}} ${{reply.body}} ${{File.exists(\"{folder}/none\")}}\""
        )),
        "503 busy false"
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    assert_eq!(
        error(&format!(
            "{client}api.upload(\"/form\", {{}}, {{ photo: \"/nonexistent/x\" }})"
        ))
        .message,
        "cannot read /nonexistent/x: No such file or directory (os error 2)"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_is_wrong_with_the_options_of_a_client_is_said() {
    for (options, message) in [
        ("{ base: 1 }", "'base' should be a string, got number"),
        (
            "{ base: \"example.com\" }",
            "cannot reach example.com: bad uri: example.com is missing scheme",
        ),
        ("{ headers: [] }", "'headers' should be a record, got list"),
        (
            "{ timeout: 0 }",
            "'timeout' should be a number of seconds above 0 and up to 86400, got 0",
        ),
        (
            "{ retries: 1.5 }",
            "'retries' should be a whole number from 0 to 20, got 1.5",
        ),
        ("{ cookies: 1 }", "'cookies' should be a bool, got number"),
        (
            "{ retry: 1 }",
            "Http.client has no option 'retry', the options are base, headers, timeout, retries, cookies",
        ),
    ] {
        assert_eq!(error(&format!("Http.client({options})")).message, message);
    }
}

#[test]
fn a_task_that_sends_to_a_socket_whose_client_left_does_not_stop_the_server() {
    let port = free_port();
    start_server(
        port,
        "let news = channel()
fn chat(socket: channel) {
    let outbox = channel()
    spawn(fn() {
        let heard = true
        while heard {
            heard = send(socket, receive(outbox))
        }
        send(news, \"the client left\")
    })
    receive(socket)
    receive(socket)
    send(outbox, \"one\")
}
fn handle(request: Request) -> Response {
    if request.path == \"/news\" {
        return Response.text(receive(news))
    }
    return Response.websocket(chat)
}",
    );
    number(&format!(
        "let socket = Http.websocket(\"ws://localhost:{port}/\")\nsend(socket, \"hello\")\nclose(socket)\n1"
    ));
    assert!(raw_get(port, "/news").ends_with("the client left"));
}

#[test]
fn the_client_asks_again_on_the_connection_it_has() {
    use std::io::{BufRead, Write};

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for connection in 1..=9 {
            let (stream, _) = listener.accept().unwrap();
            let mut lines = std::io::BufReader::new(stream.try_clone().unwrap()).lines();
            while let Some(Ok(line)) = lines.next() {
                if line.is_empty() {
                    let mut answer = &stream;
                    write!(
                        answer,
                        "HTTP/1.1 200 OK\r\ncontent-length: 1\r\n\r\n{connection}"
                    )
                    .unwrap();
                }
            }
        }
    });
    let ask = format!("Http.get(\"http://127.0.0.1:{port}/\").body");
    assert_eq!(string(&format!("{ask} + {ask} + {ask}")), "111");
}

#[test]
fn a_request_with_options_says_what_it_sends_and_how_much_it_takes() {
    let port = remote();
    let site = format!("http://localhost:{port}");
    let ask = |method: &str, path: &str, options: &str, show: &str| {
        string(&format!(
            "let reply = Http.request_with(\"{method}\", \"{site}{path}\", {options})\n\"{show}\""
        ))
    };
    for (method, path, options, show, expected) in [
        (
            "post",
            "/a",
            "{ body: \"hi\" }",
            "${reply.body}",
            "POST /a hi".to_string(),
        ),
        (
            "PUT",
            "/a",
            "{ body: bytes([104]) }",
            "${reply.body}",
            "PUT /a h".to_string(),
        ),
        (
            "GET",
            "/secret",
            "{ headers: { \"x-own\": \"1\" } }",
            "${reply.body}",
            "false true".to_string(),
        ),
        (
            "GET",
            "/login",
            "{}",
            "${reply.status} ${reply.url}",
            format!("200 {site}/me?x=1"),
        ),
        (
            "GET",
            "/login",
            "{ redirects: 0 }",
            "${reply.status} ${reply.url} ${reply.headers.location}",
            format!("303 {site}/login me?x=1"),
        ),
        (
            "GET",
            "/large",
            "{ max_body: 5, truncate: true }",
            "${reply.body}",
            "xxxxx".to_string(),
        ),
        (
            "GET",
            "/me",
            "{ max_body: 11 }",
            "${reply.bytes.len()}",
            "11".to_string(),
        ),
        (
            "GET",
            "/large",
            "{ max_body: 12000000 }",
            "${reply.body.len()}",
            "12000000".to_string(),
        ),
    ] {
        assert_eq!(
            ask(method, path, options, show),
            expected,
            "{path} {options}"
        );
    }
    assert_eq!(
        string(&format!("Http.get(\"{site}/login\").url ?? \"\"")),
        format!("{site}/me?x=1")
    );
    for (method, path, options, message) in [
        (
            "GET",
            "/loop",
            "{ redirects: 2 }",
            format!("cannot reach {site}/loop: more than 2 redirects"),
        ),
        (
            "GET",
            "/me",
            "{ max_body: 10 }",
            format!("the reply from {site}/me has more than 10 bytes"),
        ),
        (
            "GET",
            "/me",
            "{ body: \"x\" }",
            "'body' needs POST, PUT or PATCH, got GET".to_string(),
        ),
        (
            "GET",
            "/me",
            "{ follow: false }",
            "Http.request_with has no option 'follow', the options are headers, body, timeout, max_body, truncate, redirects".to_string(),
        ),
        (
            "GET",
            "/me",
            "{ redirects: 21 }",
            "'redirects' should be a whole number from 0 to 20, got 21".to_string(),
        ),
        (
            "GET",
            "/me",
            "{ truncate: 1 }",
            "'truncate' should be a bool, got number".to_string(),
        ),
    ] {
        assert_eq!(
            error(&format!(
                "Http.request_with(\"{method}\", \"{site}{path}\", {options})"
            ))
            .message,
            message
        );
    }
}

#[test]
fn a_request_with_a_timeout_does_not_wait_longer() {
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = silent.local_addr().unwrap().port();
    let started = std::time::Instant::now();
    let message = error(&format!(
        "Http.request_with(\"GET\", \"http://127.0.0.1:{port}/\", {{ timeout: 0.3 }})"
    ))
    .message;
    assert!(
        message.starts_with(&format!("cannot reach http://127.0.0.1:{port}/: timeout")),
        "{message}"
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}
