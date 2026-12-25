#![cfg(unix)]

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const ECHO: &str = r#"
fn echo(c: Connection) uses Net {
    c.timeout(LIMIT)
    let line = c.read_line()
    while line != none {
        print(line)
        c.write("${line}!\n")
        line = c.read_line()
    }
    c.write("bye\n")
}
Net.listen(PORT).serve(echo)
print("after")
"#;

struct Program {
    child: Option<Child>,
    port: u16,
    dir: PathBuf,
}

impl Program {
    fn start(name: &str, source: &str, args: &[&str]) -> Program {
        let port = common::free_port();
        let dir = std::env::temp_dir().join(format!("khipu-net-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("main.kp"),
            source.replace("PORT", &port.to_string()),
        )
        .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .args(args)
            .arg("main.kp")
            .current_dir(&dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        common::wait_until_listening(&mut child, port);
        Program {
            child: Some(child),
            port,
            dir,
        }
    }

    fn connect(&self) -> BufReader<TcpStream> {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        BufReader::new(stream)
    }

    fn stop(mut self) -> Output {
        let child = self.child.take().unwrap();
        Command::new("kill")
            .args(["-TERM", &child.id().to_string()])
            .status()
            .unwrap();
        child.wait_with_output().unwrap()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn ask(stream: &mut BufReader<TcpStream>, line: &str) -> String {
    writeln!(stream.get_mut(), "{line}").unwrap();
    let mut answer = String::new();
    stream.read_line(&mut answer).unwrap();
    answer
}

fn rest(mut stream: BufReader<TcpStream>) -> String {
    let mut text = String::new();
    stream.read_to_string(&mut text).unwrap();
    text
}

#[test]
fn an_interrupt_lets_the_handlers_finish_and_a_recording_plays_it_again() {
    let server = Program::start(
        "stop",
        &ECHO.replace("LIMIT", "none"),
        &["--record", "run.tape"],
    );
    let mut idle = server.connect();
    assert_eq!(ask(&mut idle, "one"), "one!\n");
    let mut other = server.connect();
    assert_eq!(ask(&mut other, "two"), "two!\n");
    let dir = server.dir.clone();
    let asked = Instant::now();
    let first = server.stop();
    assert!(asked.elapsed() < Duration::from_secs(8));
    assert_eq!((rest(idle), rest(other)), ("bye\n".into(), "bye\n".into()));
    assert!(first.status.success());
    assert_eq!(String::from_utf8_lossy(&first.stdout), "one\ntwo\nafter\n");
    assert_eq!(String::from_utf8_lossy(&first.stderr), "");
    let again = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(["replay", "run.tape"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(String::from_utf8_lossy(&again.stderr), "");
    assert_eq!(again.stdout, first.stdout);
    assert!(again.status.success());
}

#[test]
fn many_silent_connections_do_not_hold_up_one_that_speaks() {
    let server = Program::start("many", &ECHO.replace("LIMIT", "2"), &[]);
    let silent: Vec<_> = (0..200).map(|_| server.connect()).collect();
    let mut slow = server.connect();
    slow.get_mut().write_all(b"never en").unwrap();
    let asked = Instant::now();
    let mut one = server.connect();
    for n in 0..20 {
        assert_eq!(ask(&mut one, &n.to_string()), format!("{n}!\n"));
    }
    assert!(asked.elapsed() < Duration::from_secs(2));
    assert_eq!(rest(slow), "bye\n");
    for stream in silent {
        assert_eq!(rest(stream), "bye\n");
    }
    let dir = server.dir.clone();
    assert!(server.stop().status.success());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_program_connects_and_listens_only_where_it_may() {
    let dir = std::env::temp_dir().join(format!("khipu-net-allow-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let run = |allow: &str, source: &str| {
        std::fs::write(dir.join("main.kp"), source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_khipu"))
            .args(["--allow", allow, "main.kp"])
            .current_dir(&dir)
            .output()
            .unwrap();
        (
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    for (allow, source, refused) in [
        (
            "net=localhost:1",
            "Net.connect(\"localhost\", 2)",
            "net=localhost:2",
        ),
        ("none", "Net.resolve(\"localhost\")", "net=localhost"),
        (
            "net=localhost:1",
            "Net.udp(0).send_to(\"127.0.0.1\", 1, \"x\")",
            "net=127.0.0.1:1",
        ),
        ("serve=1", "Net.listen(2)", "serve=2"),
        ("net", "Net.udp(9)", "serve=9"),
        ("net", "Net.connect_unix(\"a.sock\")", "file=a.sock"),
        ("serve", "Net.listen_unix(\"a.sock\")", "file=a.sock"),
        (
            "serve",
            "Net.listen_tls(0, \"a.pem\", \"b.pem\")",
            "file=a.pem",
        ),
    ] {
        let (_, told) = run(allow, source);
        assert!(
            told.starts_with(&format!(
                "error[K804]: the program was not given {refused}, --allow gives {allow}\n"
            )),
            "{told}"
        );
    }
    let (said, told) = run(
        "serve=0,net=localhost",
        "let server = Net.listen(0)\nlet c = Net.connect(\"localhost\", server.port)\nprint(Net.resolve(\"localhost\").len() > 0, c.write(\"x\"))",
    );
    assert_eq!((said.as_str(), told.as_str()), ("true true\n", ""));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn khipu_test_does_not_serve_at_the_top_but_does_in_a_test() {
    let dir = std::env::temp_dir().join(format!("khipu-net-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.kp"),
        r#"
fn shout(c: Connection) uses Net {
    c.write("${(c.read_line() ?? "").upper()}\n")
}
test "it shouts" {
    let server = Net.listen(0)
    spawn(fn() { server.serve(shout) })
    let c = Net.connect("localhost", server.port)
    c.write("quiet\n")
    assert_eq(c.read_line(), "QUIET")
}
Net.listen(0).serve(shout)
"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(["test", "main.kp"])
        .current_dir(&dir)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let told = String::from_utf8(output.stderr).unwrap();
    assert!(
        told.starts_with("not serving on port ")
            && told.ends_with(": khipu test does not start servers\n"),
        "{told}"
    );
    assert!(output.status.success());
}

fn example(name: &str) -> Program {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples/net")
        .join(name);
    let source = std::fs::read_to_string(path)
        .unwrap()
        .replace("8080", "PORT");
    Program::start(name, &source, &[])
}

fn line(stream: &mut BufReader<TcpStream>) -> String {
    let mut line = String::new();
    stream.read_line(&mut line).unwrap();
    line.trim_end().to_string()
}

#[test]
fn the_chat_passes_each_line_to_everybody_else() {
    let server = example("chat.kp");
    let join = |name: &str| {
        let mut stream = server.connect();
        assert_eq!(line(&mut stream), "your name?");
        writeln!(stream.get_mut(), "{name}").unwrap();
        stream
    };
    let mut ada = join("ada");
    assert_eq!(line(&mut ada), "* here:");
    let mut bob = join("bob");
    assert_eq!(line(&mut bob), "* here: ada");
    assert_eq!(line(&mut ada), "* bob joined");
    assert_eq!(rest(join("ada")), "* the name ada is taken\n");
    writeln!(ada.get_mut(), "hello").unwrap();
    assert_eq!(line(&mut bob), "ada: hello");
    writeln!(bob.get_mut(), "hi").unwrap();
    assert_eq!(line(&mut ada), "bob: hi");
    drop(bob);
    assert_eq!(line(&mut ada), "* bob left");
    let dir = server.dir.clone();
    assert!(server.stop().status.success());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_store_keeps_values_for_every_connection() {
    let server = example("store.kp");
    let (mut one, mut two) = (server.connect(), server.connect());
    assert_eq!(ask(&mut one, "SET color blue"), "ok\n");
    assert_eq!(ask(&mut two, "GET color"), "= blue\n");
    assert_eq!(ask(&mut two, "SET animal cat"), "ok\n");
    assert_eq!(ask(&mut one, "KEYS"), "= animal color\n");
    assert_eq!(ask(&mut one, "GET none"), "none\n");
    assert_eq!(
        ask(&mut one, ""),
        "error: write GET key, SET key value or KEYS\n"
    );
    let dir = server.dir.clone();
    assert!(server.stop().status.success());
    std::fs::remove_dir_all(&dir).unwrap();
}

fn khipu(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_khipu"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("khipu-net-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn post_office() -> (u16, JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let heard = std::thread::spawn(move || {
        let mut stream = BufReader::new(listener.accept().unwrap().0);
        drop(listener);
        let (mut heard, mut in_data, mut answer) = (Vec::new(), false, "220 ready\r\n");
        loop {
            stream.get_mut().write_all(answer.as_bytes()).unwrap();
            let from = heard.len();
            if stream.read_until(b'\n', &mut heard).unwrap() == 0 {
                return heard;
            }
            let line = &heard[from..];
            answer = match line {
                b".\r\n" if in_data => {
                    in_data = false;
                    "250 queued as 7\r\n"
                }
                _ if in_data => "",
                b"DATA\r\n" => {
                    in_data = true;
                    "354 go on\r\n"
                }
                b"QUIT\r\n" => return heard,
                _ => "250 ok\r\n",
            };
        }
    });
    (port, heard)
}

#[test]
fn a_replay_gives_back_datagrams_tls_and_mail_without_a_network() {
    let dir = folder("tape");
    let (port, heard) = post_office();
    let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let source = r#"
let clock = Net.udp(0)
spawn(fn() {
    let asked: any = clock.receive_from()
    clock.send_to(asked.host, asked.port, "${asked.data.to_string()} tock")
})
let one = Net.udp(0)
one.send_to("127.0.0.1", clock.port, "tick")
let told: any = one.receive_from()
print(told.data.to_string(), told.port == clock.port, clock.port)

let server = Net.listen_tls(0, "TESTS/khipu-cert.pem", "TESTS/khipu-key.pem")
spawn(fn() {
    server.serve(fn(c: Connection) uses Net { c.write("${c.read_line()} over TLS\n") })
})
let c = Net.connect_tls_with("localhost", server.port, { certificate: "TESTS/khipu-cert.pem" })
c.write("hello\n")
print(c.read_line(), c.read_line(), c.problem())
server.close()

let mail = Mail { sender: "ada@example.com", to: ["bob@example.com"], subject: "Hi", text: "Hello" }
for d in Smtp.connect("smtp://localhost:PORT?sslmode=disable").send(mail) {
    print(d.address, d.accepted, d.answer)
}
print(mail.source())
Net.connect_tls("localhost", clock.port)
"#
    .replace("TESTS", tests)
    .replace("PORT", &port.to_string());
    std::fs::write(dir.join("main.kp"), source).unwrap();
    let first = khipu(&dir, &["--record", "run.tape", "main.kp"]);
    assert!(
        first
            .1
            .contains(" true ")
            && first.1.contains("\nhello over TLS none none\nbob@example.com true 250 queued as 7\nFrom: ada@example.com\r\n"),
        "{first:?}"
    );
    assert!(
        first.2.starts_with("error[K901]: cannot reach localhost:"),
        "{first:?}"
    );
    assert!(!heard.join().unwrap().is_empty());
    std::fs::remove_file(dir.join("main.kp")).unwrap();
    assert_eq!(khipu(&dir, &["replay", "run.tape"]), first);
    assert_eq!(khipu(&dir, &["replay", "run.tape"]), first);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_text_cannot_end_the_message_or_give_the_mail_server_orders() {
    let dir = folder("dots");
    let (port, heard) = post_office();
    let source = r#"
let cr = bytes([13]).to_string()
let tricks = ".\n..\n.${cr}\n.${cr}.${cr}\nMAIL FROM:<eve@example.com>\n${".".repeat(300)}\n"
let mail = Mail {
    sender: "Ada <ada@example.com>",
    to: ["bob@example.com"],
    subject: ". . .",
    text: tricks,
    html: tricks,
    attachments: [Attachment { name: ".", data: tricks }],
}
print(Smtp.connect("smtp://localhost:PORT?sslmode=disable").send(mail)[0].accepted)
"#
    .replace("PORT", &port.to_string());
    std::fs::write(dir.join("main.kp"), source).unwrap();
    assert_eq!(
        khipu(&dir, &["main.kp"]),
        (true, "true\n".to_string(), String::new())
    );
    let heard = String::from_utf8(heard.join().unwrap()).unwrap();
    let (orders, rest) = heard.split_once("DATA\r\n").unwrap();
    assert_eq!(
        orders,
        "EHLO localhost\r\nMAIL FROM:<ada@example.com>\r\nRCPT TO:<bob@example.com>\r\n"
    );
    let message = rest.strip_suffix("\r\n.\r\nQUIT\r\n").unwrap();
    for line in message.split("\r\n") {
        assert!(!line.starts_with('.'), "{line:?}");
        assert!(!line.contains(['\r', '\n']) && line.len() <= 76, "{line:?}");
    }
    assert!(
        message.contains("\r\n=2E\r\n=2E.\r\n=2E\r\n=2E=0D.\r\nMAIL FROM:<eve@example.com>\r\n")
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_line_end_in_any_field_of_a_mail_stops_it_before_the_server_hears_of_it() {
    let dir = folder("lines");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let fields = [
        ("subject", r#"subject: "Hi${end}Bcc: eve@example.com""#),
        (
            "sender",
            r#"sender: "Ada${end}Bcc: eve@example.com <ada@example.com>""#,
        ),
        (
            "sender",
            r#"sender: "ada@example.com>${end}RCPT TO:<eve@example.com""#,
        ),
        ("to", r#"to: ["bob@example.com${end}"]"#),
        (
            "to",
            r#"to: ["Bob${end}Cc: eve@example.com <bob@example.com>"]"#,
        ),
        (
            "cc",
            r#"cc: ["bob@example.com>${end}DATA${end}<bob@example.com"]"#,
        ),
        ("bcc", r#"bcc: ["${end}bob@example.com"]"#),
        (
            "reply_to",
            r#"reply_to: "Ada${end}Cc: eve@example.com <ada@example.com>""#,
        ),
        (
            "X-Note",
            r#"headers: { "X-Note": "a${end}Bcc: eve@example.com" }"#,
        ),
        (
            "name",
            r#"attachments: [Attachment { name: "a.txt${end}Bcc: eve@example.com", data: "" }]"#,
        ),
        (
            "kind",
            r#"attachments: [Attachment { name: "a", data: "", kind: "text/plain${end}X: y" }]"#,
        ),
    ];
    for (name, field) in fields {
        for end in ["[10]", "[13]", "[13, 10]"] {
            let mut all = String::new();
            for (other, value) in [
                ("sender", r#"sender: "ada@example.com""#),
                ("to", r#"to: ["bob@example.com"]"#),
                ("subject", r#"subject: "Hi""#),
            ] {
                all += if other == name { field } else { value };
                all += ", ";
            }
            if !["sender", "to", "subject"].contains(&name) {
                all += field;
            }
            let source = format!(
                "let end = bytes({end}).to_string()\nSmtp.connect(\"smtp://localhost:{port}?sslmode=disable\").send(Mail {{ {} }})",
                all.trim_end_matches(", ")
            );
            std::fs::write(dir.join("main.kp"), &source).unwrap();
            let (_, _, told) = khipu(&dir, &["main.kp"]);
            assert!(
                told.starts_with(&format!("error[K402]: '{name}' should be ")),
                "{source}\n{told}"
            );
        }
    }
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
