use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use crate::testing::{boolean, number, string};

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
