#![allow(clippy::cast_possible_truncation)] // A process id folded into a port range fits in u16.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ring::hmac;

const SECRET: &str = "a secret of thirty-two bytes or more";

const SERVER: &str = r#"let key = { hs256: Process.env("JWT_SECRET") ?? "" }
let stored = Auth.hash("open sesame")

fn login(request: Request, params: list<list<string>>) -> Response {
    let form = request.json()
    if form.user != "ada" || !Auth.verify(form.password, stored) {
        return Response.error(401, "wrong user or password")
    }
    return Response.from_json({ token: Jwt.sign({ sub: form.user, exp: Process.now() + 3600 }, key) })
}

fn me(request: Request, params: list<list<string>>) -> Response {
    let user = Auth.bearer(request, key)
    if user == {} {
        return Response.unauthorized()
    }
    return Response.text("hello ${user.sub}")
}

fn missing(request: Request) -> Response {
    return Response.error(404, "not found")
}

Http.serve((Process.env("PORT") ?? "").to_number() ?? 0, Http.router([
    Route { method: "POST", pattern: "/login", handler: login },
    Route { method: "GET", pattern: "/me", handler: me },
], missing))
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

fn start(path: &std::path::Path, port: u16) -> Server {
    let child = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .arg(path)
        .env("JWT_SECRET", SECRET)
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

struct Answer {
    status: u16,
    head: String,
    body: String,
}

fn send(server: &Server, method: &str, path: &str, headers: &str, body: &str) -> Answer {
    let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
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
        head: head.to_lowercase(),
        body: body.to_string(),
    }
}

fn me(server: &Server, authorization: &str) -> Answer {
    send(
        server,
        "GET",
        "/me",
        &format!("authorization: {authorization}\r\n"),
        "",
    )
}

fn url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn handmade(header: &str, claims: &str) -> String {
    let signed = format!("{}.{}", url(header.as_bytes()), url(claims.as_bytes()));
    let tag = hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, SECRET.as_bytes()),
        signed.as_bytes(),
    );
    format!("{signed}.{}", url(tag.as_ref()))
}

#[test]
fn a_login_gives_a_token_that_opens_me_and_nothing_else_does() {
    let port: u16 = 26000 + (std::process::id() % 20000) as u16;
    let path = std::env::temp_dir().join(format!("khipu-auth-{}.kp", std::process::id()));
    std::fs::write(&path, SERVER).unwrap();
    let server = start(&path, port);

    let wrong = send(
        &server,
        "POST",
        "/login",
        "",
        r#"{"user": "ada", "password": "open sesame!"}"#,
    );
    assert_eq!(wrong.status, 401);
    assert_eq!(wrong.body, "wrong user or password");

    let login = send(
        &server,
        "POST",
        "/login",
        "",
        r#"{"user": "ada", "password": "open sesame"}"#,
    );
    assert_eq!(login.status, 200);
    let token = login.body.split('"').nth(3).unwrap().to_string();
    assert_eq!(token.split('.').count(), 3);

    let ok = me(&server, &format!("Bearer {token}"));
    assert_eq!((ok.status, ok.body.as_str()), (200, "hello ada"));

    let none = send(&server, "GET", "/me", "", "");
    assert_eq!(none.status, 401);
    assert!(none.head.contains("\r\nwww-authenticate: bearer"));

    let mut changed = token.clone().into_bytes();
    let at = token.find('.').unwrap() + 5;
    changed[at] = if changed[at] == b'A' { b'B' } else { b'A' };
    let tampered = String::from_utf8(changed).unwrap();
    assert_eq!(me(&server, &format!("Bearer {tampered}")).status, 401);
    assert_eq!(me(&server, &format!("Basic {token}")).status, 401);
    assert_eq!(me(&server, "Bearer").status, 401);

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let fresh = handmade(
        r#"{"alg":"HS256"}"#,
        &format!(r#"{{"sub":"eve","exp":{}}}"#, now + 600),
    );
    assert_eq!(me(&server, &format!("Bearer {fresh}")).body, "hello eve");
    let expired = handmade(
        r#"{"alg":"HS256"}"#,
        &format!(r#"{{"sub":"eve","exp":{}}}"#, now - 120),
    );
    assert_eq!(me(&server, &format!("Bearer {expired}")).status, 401);
    let unsigned = format!(
        "{}.{}.",
        url(br#"{"alg":"none"}"#),
        url(format!(r#"{{"sub":"eve","exp":{}}}"#, now + 600).as_bytes())
    );
    assert_eq!(me(&server, &format!("Bearer {unsigned}")).status, 401);

    drop(server);
    let _ = std::fs::remove_file(&path);
}
