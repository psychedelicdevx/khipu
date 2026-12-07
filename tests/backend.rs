use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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

struct Answer {
    status: u16,
    head: String,
    body: String,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name).then(|| value.trim())
        })
    }
}

fn send(server: &Server, method: &str, path: &str, headers: &str, body: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nhost: x\r\n{headers}content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    Answer {
        status: head[9..12].parse().unwrap(),
        head: head.to_string(),
        body: body.to_string(),
    }
}

fn run(source: &str, name: &str) {
    let path = std::env::temp_dir().join(format!("khipu-backend-{name}-{}.kp", std::process::id()));
    std::fs::write(&path, source).unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(&path)
        .status()
        .unwrap();
    let _ = std::fs::remove_file(&path);
    assert!(status.success(), "{name} failed");
}

fn start(port: u16, audit: &PathBuf) -> Server {
    let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/backend/main.kp");
    let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(example)
        .env("PORT", port.to_string())
        .env("AUDIT_DB", audit)
        .env("JWT_SECRET", "a secret of thirty-two bytes or more")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        if child.try_wait().unwrap().is_some() || Instant::now() >= deadline {
            let _ = child.kill();
            let mut said = String::new();
            let _ = child.stderr.take().unwrap().read_to_string(&mut said);
            panic!("the example never listened; it said:\n{said}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Server { child, port }
}

#[test]
fn the_example_backend_signs_up_signs_in_guards_its_routes_and_limits_guesses() {
    let (Ok(postgres), Ok(redis)) = (
        std::env::var("KHIPU_POSTGRES_URL"),
        std::env::var("KHIPU_REDIS_URL"),
    ) else {
        println!("skipped: set KHIPU_POSTGRES_URL and KHIPU_REDIS_URL to run the example backend");
        return;
    };
    run(
        &format!("Redis.connect(\"{redis}\").del(\"limit:signin:127.0.0.1\")\n"),
        "reset",
    );
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let audit = std::env::temp_dir().join(format!("khipu-backend-{}.sqlite", std::process::id()));
    let server = start(port, &audit);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let name = format!("ada{stamp}");
    let good = format!(r#"{{"name": "{name}", "password": "open sesame"}}"#);
    let bad = format!(r#"{{"name": "{name}", "password": "open sesame!"}}"#);
    let json = "content-type: application/json\r\n";

    let health = send(&server, "GET", "/health", "", "");
    assert_eq!(
        (health.status, health.body.as_str()),
        (
            200,
            r#"{"ok":true,"postgres":true,"redis":true,"sqlite":true}"#
        )
    );

    for (headers, body) in [
        (json, r#"{"name": "x", "password": "short"}"#),
        (json, r#"[1]"#),
        (json, r#"{"name": 5, "password": "longenough"}"#),
        (json, r#"{"name": "ada", "password": null}"#),
        ("", r#"{"name": "ada", "password": "open sesame"}"#),
    ] {
        assert_eq!(
            send(&server, "POST", "/signup", headers, body).status,
            400,
            "{body}"
        );
    }
    let signup = send(&server, "POST", "/signup", json, &good);
    assert_eq!(signup.status, 201, "{}", signup.body);
    assert!(
        signup.body.contains(&format!(r#""name":"{name}""#)),
        "{}",
        signup.body
    );
    assert_eq!(send(&server, "POST", "/signup", json, &good).status, 409);

    let wrong = send(&server, "POST", "/signin", json, &bad);
    assert_eq!(
        (wrong.status, wrong.body.as_str()),
        (401, "wrong name or password")
    );
    let signin = send(&server, "POST", "/signin", json, &good);
    assert_eq!(signin.status, 200, "{}", signin.body);
    assert!(signin.body.contains(r#""signins":1"#), "{}", signin.body);
    let token = signin
        .body
        .split(r#""token":""#)
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    assert_eq!(token.split('.').count(), 3);
    let cookie = signin.header("set-cookie").unwrap();
    assert!(
        cookie.starts_with("session=") && cookie.contains("; HttpOnly"),
        "{cookie}"
    );
    let session = format!("cookie: {}\r\n", cookie.split(';').next().unwrap());
    let bearer = format!("authorization: Bearer {token}\r\n");

    let none = send(&server, "GET", "/me", "", "");
    assert_eq!(
        (none.status, none.header("www-authenticate")),
        (401, Some("Bearer"))
    );
    let by_cookie = send(&server, "GET", "/me", &session, "");
    assert_eq!(by_cookie.status, 200);
    assert!(
        by_cookie
            .body
            .contains(&format!(r#""name":"{name}","signins":1"#)),
        "{}",
        by_cookie.body
    );
    assert_eq!(
        send(&server, "GET", "/me", &bearer, "").body,
        by_cookie.body
    );

    assert_eq!(send(&server, "GET", "/api/notes", "", "").status, 401);
    assert_eq!(send(&server, "GET", "/api/notes", &bearer, "").body, "[]");
    let note = send(&server, "POST", "/api/notes", &bearer, "buy milk");
    assert_eq!(note.status, 201, "{}", note.body);
    assert!(note.body.contains(r#""body":"buy milk""#), "{}", note.body);
    assert_eq!(
        send(&server, "POST", "/api/notes", &bearer, "   ").status,
        400
    );
    let notes = send(&server, "GET", "/api/notes", &session, "");
    assert!(
        notes.body.starts_with(r#"[{"body":"buy milk","created":""#),
        "{}",
        notes.body
    );

    let trail = send(&server, "GET", "/api/audit", &session, "");
    assert_eq!(trail.status, 200);
    for event in ["signed up", "sign-in refused", "signed in"] {
        assert!(
            trail.body.contains(&format!(r#""event":"{event}""#)),
            "{}",
            trail.body
        );
    }
    assert!(trail.body.contains(r#""ip":"127.0.0.1""#), "{}", trail.body);
    assert!(
        trail.body.contains(&format!(
            r#""request":"{}""#,
            signin.header("x-request-id").unwrap()
        )),
        "{}",
        trail.body
    );

    let signout = send(&server, "POST", "/signout", &session, "");
    assert!(
        signout
            .header("set-cookie")
            .unwrap()
            .starts_with("session=; Path=/; Max-Age=0"),
        "{}",
        signout.head
    );
    assert_eq!(send(&server, "GET", "/nothing", "", "").status, 404);

    let mut refused = 1;
    let limited = loop {
        let guess = send(&server, "POST", "/signin", json, &bad);
        if guess.status == 429 {
            break guess;
        }
        assert_eq!(guess.status, 401);
        refused += 1;
        assert!(refused <= 12, "the limit never tripped");
    };
    assert_eq!(limited.header("retry-after"), Some("1"));
    assert_eq!(limited.header("x-ratelimit-limit"), Some("5"));
    assert_eq!(limited.header("x-ratelimit-remaining"), Some("0"));

    let metrics = send(&server, "GET", "/metrics", "", "");
    assert_eq!(metrics.status, 200);
    for line in [
        r#"signins_total{outcome="ok"} 1"#,
        &format!(r#"signins_total{{outcome="refused"}} {refused}"#),
        "notes_total 1",
        r#"http_requests_total{method="POST",route="/signin",status="429"} 1"#,
        r#"http_requests_total{method="GET",route="/me",status="401"} 1"#,
    ] {
        assert!(
            metrics.body.contains(line),
            "{line} missing from\n{}",
            metrics.body
        );
    }

    drop(server);
    let _ = std::fs::remove_file(&audit);
    run(
        &format!(
            "let db = Postgres.connect(\"{postgres}\")\ndb.execute(\"delete from notes where user_id in (select id from users where name = $1)\", [\"{name}\"])\ndb.execute(\"delete from users where name = $1\", [\"{name}\"])\nRedis.connect(\"{redis}\").del(\"signins:{name}\")\n"
        ),
        "cleanup",
    );
}
