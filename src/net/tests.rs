use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use crate::testing::{boolean, error, number, string};

const ECHO: &str = r#"
fn echo(c: Connection) uses Net {
    let line = c.read_line()
    while line != none {
        c.write("${line}!\n")
        line = c.read_line()
    }
}
let server = Net.listen(0)
spawn(fn() { server.serve(echo) })
let c = Net.connect("localhost", server.port)
"#;

fn with_echo(more: &str) -> String {
    string(&format!("{ECHO}{more}"))
}

fn against(peer: impl FnOnce(TcpStream) + Send + 'static, program: &str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = std::thread::spawn(move || peer(listener.accept().unwrap().0));
    let got = string(&format!(
        "let c = Net.connect(\"127.0.0.1\", {port})\n{program}"
    ))
    .replace(&port.to_string(), "PORT");
    peer.join().unwrap();
    got
}

#[test]
fn lines_go_to_a_server_and_come_back() {
    assert_eq!(
        with_echo(
            "c.write(\"one\\ntwo${bytes([13]).to_string()}\\nthree\\n\")\n\"${c.read_line()} ${c.read_line()} ${c.read_line()}\""
        ),
        "one! two! three!"
    );
    assert!(with_echo("c.peer").starts_with("localhost:"));
    assert_eq!(
        with_echo(
            "let far = channel()\nfn ask(n: number) uses Net {\n    let c = Net.connect(\"localhost\", server.port)\n    c.write(\"${n}\\n\")\n    send(far, [n, c.read_line()])\n}\nfor n in range(50) {\n    spawn(ask, n)\n}\nlet right = 0\nfor _ in range(50) {\n    let got = receive(far)\n    if got[1] == \"${got[0]}!\" {\n        right = right + 1\n    }\n}\n\"${right}\""
        ),
        "50"
    );
}

#[test]
fn bytes_are_read_as_they_come_or_as_many_as_asked_for() {
    let sent = |mut peer: TcpStream| {
        peer.write_all(b"\x00\x03abcrest\xff").unwrap();
    };
    assert_eq!(
        against(
            sent,
            "let head: any = c.read_exact(2)\nlet size = 0\nif head != none {\n    size = head[1]\n}\nlet body = c.read_exact(size)\nlet rest = c.read_exact(9)\nlet why = c.problem()\nlet left = c.read()\n\"${size} ${body} ${rest} ${why} ${left} ${c.read()} ${c.read()}\""
        ),
        "3 <3 bytes> none 127.0.0.1:PORT closed the connection after 5 of 9 bytes <5 bytes> none none"
    );
    assert_eq!(against(sent, "\"${c.read_exact(0)}\""), "<0 bytes>");
}

#[test]
fn a_last_line_without_an_end_is_given_too() {
    assert_eq!(
        against(
            |mut peer| peer.write_all(b"\nlast").unwrap(),
            "\"[${c.read_line()}] [${c.read_line()}] [${c.read_line()}] ${c.problem()}\""
        ),
        "[] [last] [none] none"
    );
}

#[test]
fn a_line_that_cannot_be_text_or_never_ends_gives_none_and_says_why() {
    assert_eq!(
        against(
            |mut peer| peer.write_all(b"\xff\xfe\nnext\n").unwrap(),
            "\"${c.read_line()}, ${c.problem()}, ${c.read_line()}, ${c.problem()}\""
        ),
        "none, 127.0.0.1:PORT sent a line that is not UTF-8, next, none"
    );
    let endless = |mut peer: TcpStream| {
        let block = [b'a'; 8192];
        while peer.write_all(&block).is_ok() {}
    };
    assert_eq!(
        against(
            endless,
            "let got = \"${c.read_line()}, ${c.problem()}\"\nc.close()\ngot"
        ),
        "none, 127.0.0.1:PORT sent a line longer than 65536 bytes"
    );
    assert_eq!(
        against(
            |mut peer| peer.write_all(b"12345\n123456\n").unwrap(),
            "c.max_line(5)\n\"${c.read_line()}, ${c.read_line()}, ${c.problem()}\""
        ),
        "12345, none, 127.0.0.1:PORT sent a line longer than 5 bytes"
    );
}

#[test]
fn a_peer_that_says_nothing_is_given_up_on_and_can_still_be_read_later() {
    let started = Instant::now();
    assert_eq!(
        against(
            |mut peer| {
                peer.write_all(b"ha").unwrap();
                std::thread::sleep(Duration::from_millis(600));
                peer.write_all(b"lf\n").unwrap();
            },
            "c.timeout(0.2)\nlet first = \"${c.read_line()}, ${c.problem()}\"\nc.timeout(none)\n\"${first}, ${c.read_line()}, ${c.problem()}\""
        ),
        "none, nothing more came from 127.0.0.1:PORT within 0.2 s, half, none"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_peer_that_takes_nothing_is_given_up_on() {
    let got = against(
        |peer| {
            std::thread::sleep(Duration::from_millis(800));
            drop(peer);
        },
        "c.timeout(0.3)\nlet sent = c.write(\"x\".repeat(50000000))\n\"${sent}, ${c.problem()}, ${c.write(\"more\")}\"",
    );
    assert_eq!(
        got,
        "false, lost the connection to 127.0.0.1:PORT: it took no more within 0.3 s, false"
    );
}

#[test]
fn a_large_write_arrives_whole_while_the_other_side_reads() {
    let (sender, size) = std::sync::mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut all = Vec::new();
        listener.accept().unwrap().0.read_to_end(&mut all).unwrap();
        sender.send(all).unwrap();
    });
    assert!(boolean(&format!(
        "let done = channel()\nspawn(fn() {{\n    let c = Net.connect(\"127.0.0.1\", {port})\n    let sent = c.write(\"abc\".repeat(5000000))\n    c.close()\n    send(done, sent)\n}})\nreceive(done)"
    )));
    let all = size.recv().unwrap();
    assert_eq!(all.len(), 15_000_000);
    assert!(all.chunks(3).all(|chunk| chunk == b"abc"));
}

#[test]
fn a_connection_that_is_gone_takes_nothing_and_stops_no_one() {
    assert_eq!(
        against(
            drop,
            "let line = c.read_line()\nc.write(\"a\")\nlet n = 0\nwhile c.write(\"a\") && n < 100000 {\n    n = n + 1\n}\nlet gone = c.write(\"a\")\nc.close()\nc.close()\n\"${line} ${gone} ${c.read()} ${c.write(\"b\")}\""
        ),
        "none false none false"
    );
}

#[test]
fn tasks_that_wait_for_connections_hold_no_worker() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let silent = std::thread::spawn(move || {
        let peers: Vec<_> = (0..64).map(|_| listener.accept().unwrap().0).collect();
        let (asks, _) = listener.accept().unwrap();
        for mut peer in peers {
            peer.write_all(b"at last\n").unwrap();
        }
        drop(asks);
    });
    let total = number(&format!(
        r#"
let ready = channel()
let done = channel()
fn wait() {{
    let c = Net.connect("127.0.0.1", {port})
    send(ready, 1)
    let line = c.read_line()
    if line == "at last" {{
        send(done, 1)
    }} else {{
        send(done, 0)
    }}
}}
for _ in range(64) {{
    spawn(wait)
}}
for _ in range(64) {{
    receive(ready)
}}
let answers = channel()
spawn(fn() {{ send(answers, 41 + 1) }})
let sum = receive(answers)
let last = Net.connect("127.0.0.1", {port})
for _ in range(64) {{
    sum = sum + receive(done)
}}
sum
"#
    ));
    assert_eq!(total, 106.0);
    silent.join().unwrap();
}

#[test]
fn one_task_reads_while_another_writes_on_the_same_connection() {
    assert_eq!(
        with_echo(
            "let lines = channel()\nspawn(fn() {\n    let line = c.read_line()\n    while line != none {\n        send(lines, line)\n        line = c.read_line()\n    }\n    close(lines)\n})\nlet all = []\nfor n in range(5) {\n    c.write(\"${n}\\n\")\n    all.push(receive(lines))\n}\nc.close()\n\"${all.join(\" \")} ${receive(lines)}\""
        ),
        "0! 1! 2! 3! 4! none"
    );
    let two = error(&format!(
        "{ECHO}let tried = channel()\nspawn(fn() {{\n    send(tried, 1)\n    c.read()\n}})\nreceive(tried)\nlet n = 0\nwhile n < 3000000 {{\n    n = n + 1\n}}\nc.read()"
    ));
    assert!(
        two.message
            .starts_with("another task is already reading from localhost:"),
        "{}",
        two.message
    );
}

#[test]
fn a_handler_that_fails_ends_its_connection_and_not_the_server() {
    assert_eq!(
        string(
            r#"
fn handle(c: Connection) uses Net {
    let line = c.read_line() ?? "0"
    c.write("${[1, 2][line.to_number() ?? 0]}\n")
}
let server = Net.listen(0)
spawn(fn() { server.serve(handle) })
fn ask(text: string) -> string? uses Net {
    let c = Net.connect("localhost", server.port)
    c.write("${text}\n")
    return c.read_line()
}
"${ask("0")} ${ask("7")} ${ask("1")}"
"#
        ),
        "1 none 2"
    );
}

#[test]
fn a_listener_gives_connections_one_by_one_until_it_is_closed() {
    assert_eq!(
        string(
            r#"
let server = Net.listen(0)
let c = Net.connect("127.0.0.1", server.port)
let there: any = server.accept()
let got = "nothing"
if there != none {
    there.write("welcome\n")
    got = c.read_line() ?? "nothing"
    there.close()
}
let done = channel()
spawn(fn() { send(done, server.accept() == none) })
server.close()
"${got} ${c.read()} ${receive(done)} ${server.accept()}"
"#
        ),
        "welcome none true none"
    );
}

const SECURE: &str = r#"
fn echo(c: Connection) uses Net {
    c.write("hello\n")
    let line = c.read_line()
    while line != none {
        c.write("${line}!\n")
        line = c.read_line()
    }
}
let server = Net.listen_tls(0, "tests/khipu-cert.pem", "tests/khipu-key.pem")
spawn(fn() { server.serve(echo) })
"#;

#[test]
fn a_connection_over_tls_trusts_only_what_it_is_told_to() {
    assert_eq!(
        string(&format!(
            "{SECURE}let c = Net.connect_tls_with(\"localhost\", server.port, {{ certificate: \"tests/khipu-cert.pem\" }})\nlet hello = c.read_line()\nlet long = \"y\".repeat(60000)\nc.write(\"${{long}}\\n\")\nlet same = c.read_line() == \"${{long}}!\"\nc.close()\n\"${{hello}} ${{same}}\""
        )),
        "hello true"
    );
    let stranger = error(&format!(
        "{SECURE}Net.connect_tls(\"localhost\", server.port)"
    ));
    assert!(
        stranger
            .message
            .starts_with("cannot start TLS with localhost:")
            && stranger.message.contains("invalid peer certificate"),
        "{}",
        stranger.message
    );
    let twice = error(&format!(
        "{SECURE}let c = Net.connect_tls_with(\"localhost\", server.port, {{ certificate: \"tests/khipu-cert.pem\" }})\nc.start_tls(\"localhost\", {{}})"
    ));
    assert!(
        twice.message.ends_with("the connection already uses it"),
        "{}",
        twice.message
    );
    let plain = error(&format!(
        "{ECHO}c.timeout(1)\nc.start_tls(\"localhost\", {{}})"
    ));
    assert!(
        plain.message.starts_with("cannot start TLS with"),
        "{}",
        plain.message
    );
}

#[test]
fn a_large_answer_over_tls_arrives_whole() {
    assert!(boolean(
        r#"
let server = Net.listen_tls(0, "tests/khipu-cert.pem", "tests/khipu-key.pem")
spawn(fn() {
    server.serve(fn(c: Connection) uses Net { c.write("abcd".repeat(1000000)) })
})
let c = Net.connect_tls_with("localhost", server.port, { certificate: "tests/khipu-cert.pem" })
let size = 0
let block: any = c.read()
while block != none {
    size = size + block.len()
    block = c.read()
}
size == 4000000 && c.problem() == none
"#
    ));
}

#[test]
fn wrong_arguments_are_errors_that_name_them() {
    for (program, message) in [
        (
            "Net.connect(\"localhost\", 0)",
            "Net.connect needs a port from 1 to 65535, got 0",
        ),
        (
            "Net.listen(70000)",
            "Net.listen needs a port from 0 to 65535, got 70000",
        ),
        (
            "Net.connect(\"localhost\", 1)",
            "cannot reach localhost:1: ",
        ),
        (
            "Net.listen_tls(0, \"no.pem\", \"no.pem\")",
            "cannot read certificate no.pem: ",
        ),
        (
            "let s = Net.listen(0)\nNet.connect(\"localhost\", s.port).write(1)",
            "'data' should be a string or bytes, got number",
        ),
        (
            "let s = Net.listen(0)\nNet.connect(\"localhost\", s.port).read_exact(1.5)",
            "'count' should be a whole number of 0 or more, got 1.5",
        ),
        (
            "let s = Net.listen(0)\nNet.connect(\"localhost\", s.port).timeout(0)",
            "'seconds' should be a number above 0 or none, got 0",
        ),
        (
            "let s = Net.listen(0)\nNet.connect(\"localhost\", s.port).start_tls(\"localhost\", { trust: true })",
            "'trust' should be an option TLS has, which is certificate",
        ),
        (
            "Connection { handle: channel(), peer: \"\" }.read()",
            "'handle' should be a connection made by Net, got another channel",
        ),
    ] {
        let error = error(program);
        assert!(error.message.starts_with(message), "{}", error.message);
        assert!(error.code().is_some(), "{message}");
    }
}

#[test]
fn datagrams_go_both_ways() {
    assert_eq!(
        string(
            r#"
let port = Net.udp(0)
let here = port.port
port.close()
let server = Net.udp(here)
spawn(fn() {
    let got: any = server.receive_from()
    while got != none {
        server.send_to(got.host, got.port, "${got.data.to_string()}!")
        got = server.receive_from()
    }
})
let client = Net.udp(0)
let sent = client.send_to("localhost", server.port, "one")
let first: any = client.receive_from()
client.send_to("127.0.0.1", server.port, bytes([116, 119, 111]))
let second: any = client.receive_from()
client.timeout(0.1)
let nothing = client.receive_from()
let text = "nothing"
if first != none && second != none {
    text = "${first.data.to_string()} ${second.data.to_string()} ${first.host} ${first.port == here}"
}
client.close()
"${sent} ${text} ${nothing} ${client.receive_from()} ${client.send_to("127.0.0.1", here, "x")}"
"#
        ),
        "true one! two! 127.0.0.1 true none none false"
    );
    let large = error("Net.udp(0).send_to(\"127.0.0.1\", 9, \"x\".repeat(70000))");
    assert_eq!(
        large.message,
        "cannot send 70000 bytes in one datagram: it can hold 65507"
    );
}

#[test]
fn a_host_gives_its_addresses_and_an_unknown_one_none() {
    assert!(boolean(
        "Net.resolve(\"localhost\").contains(\"127.0.0.1\")"
    ));
    assert_eq!(
        string(
            "let far = channel()\nspawn(fn() { send(far, Net.resolve(\"127.0.0.1\")) })\n\"${receive(far)}\""
        ),
        "[\"127.0.0.1\"]"
    );
    assert!(boolean("Net.resolve(\"no such host\").is_empty()"));
}

#[test]
fn a_unix_socket_speaks_like_any_other_and_leaves_no_file() {
    let path = std::env::temp_dir().join(format!("khipu-net-{}.sock", std::process::id()));
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    assert!(path.exists());
    let shown = path.display();
    assert_eq!(
        string(&format!(
            r#"
let server = Net.listen_unix("{shown}")
spawn(fn() {{
    server.serve(fn(c: Connection) uses Net {{ c.write("${{c.read_line()}} from ${{c.peer}}\n") }})
}})
let c = Net.connect_unix("{shown}")
c.write("hello\n")
let got = c.read_line()
server.close()
"${{got}} ${{server.port}}"
"#
        )),
        format!("hello from {shown} 0")
    );
    assert!(!path.exists());
    let taken = format!("{shown}.txt");
    std::fs::write(&taken, "kept").unwrap();
    let refused = error(&format!("Net.listen_unix(\"{taken}\")"));
    assert!(
        refused.message.starts_with("cannot listen on "),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "kept");
    std::fs::remove_file(&taken).unwrap();
    assert!(
        error(&format!("Net.connect_unix(\"{shown}\")"))
            .message
            .starts_with("cannot reach ")
    );
}
