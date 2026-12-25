use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};

use crate::encoding::base64_decode;
use crate::testing::{error, string};

fn source(fields: &str) -> String {
    string(&format!(
        "(Mail {{ sender: \"ada@example.com\", to: [\"bob@example.com\"], {fields} }}).source()"
    ))
}

fn header(source: &str, name: &str) -> Option<String> {
    let head = source.split("\r\n\r\n").next().unwrap();
    head.replace("\r\n ", "\n ")
        .split("\r\n")
        .find_map(|line| Some(line.strip_prefix(name)?.strip_prefix(": ")?.to_string()))
}

fn decoded(text: &str) -> String {
    let bytes: Vec<u8> = text
        .split("\n ")
        .flat_map(|word| {
            assert!(word.len() <= 75, "{word}");
            base64_decode(
                word.strip_prefix("=?UTF-8?B?")
                    .unwrap()
                    .strip_suffix("?=")
                    .unwrap(),
            )
            .unwrap()
        })
        .collect();
    String::from_utf8(bytes).unwrap()
}

fn unquoted(text: &str) -> Vec<u8> {
    let text = text.replace("=\r\n", "");
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'=' {
            out.push(u8::from_str_radix(&text[at + 1..at + 3], 16).unwrap());
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    out
}

#[test]
fn a_plain_message_has_the_headers_it_needs() {
    let mail = source("subject: \"Hi\", text: \"Hello Bob,\\nall is well.\\n\"");
    assert_eq!(header(&mail, "From").unwrap(), "ada@example.com");
    assert_eq!(header(&mail, "To").unwrap(), "bob@example.com");
    assert_eq!(header(&mail, "Subject").unwrap(), "Hi");
    assert_eq!(header(&mail, "MIME-Version").unwrap(), "1.0");
    let date = header(&mail, "Date").unwrap();
    assert!(date.ends_with(" +0000") && date.len() == 31, "{date}");
    let id = header(&mail, "Message-ID").unwrap();
    assert!(
        id.starts_with('<') && id.ends_with("@example.com>") && id.len() == 46,
        "{id}"
    );
    assert!(
        mail.ends_with("\r\n\r\nHello Bob,\r\nall is well.\r\n"),
        "{mail}"
    );
}

#[test]
fn text_of_every_kind_survives_and_no_line_is_too_long() {
    let texts = [
        "a = b".to_string(),
        "x".repeat(500),
        "word ".repeat(100),
        "ends in a space \n.\n..dots\n\ttab\t\nFrom here".to_string(),
        "caf\u{e9} ".to_string() + &"plain words and more of them ".repeat(20),
    ];
    for text in texts {
        let quoted = super::message::Message {
            text: Some(text.clone()),
            ..Default::default()
        }
        .written();
        let (_, body) = quoted.split_once("\r\n\r\n").unwrap();
        assert!(quoted.contains("quoted-printable"));
        for line in body.split("\r\n") {
            assert!(line.len() <= 76, "{line}");
            assert!(
                !line.starts_with('.') && !line.ends_with([' ', '\t']),
                "{line}"
            );
        }
        assert_eq!(
            String::from_utf8(unquoted(body)).unwrap(),
            text.replace('\n', "\r\n") + "\r\n"
        );
    }
    let greek = super::message::Message {
        text: Some("καλημέρα\nκόσμε".to_string()),
        ..Default::default()
    }
    .written();
    let (_, body) = greek.split_once("\r\n\r\n").unwrap();
    assert!(greek.contains("Transfer-Encoding: base64"));
    assert_eq!(
        String::from_utf8(base64_decode(&body.replace("\r\n", "")).unwrap()).unwrap(),
        "καλημέρα\r\nκόσμε"
    );
}

#[test]
fn headers_are_folded_and_what_is_not_ascii_is_encoded() {
    let long = "a subject that goes on for longer than one line of a message may be long, and on";
    let mail = source(&format!("subject: \"{long}\""));
    let subject = header(&mail, "Subject").unwrap();
    assert!(subject.contains("\n "));
    assert_eq!(subject.replace("\n ", " "), long);
    for text in [
        "Gr\u{fc}\u{df}e \u{1f600} ".repeat(12).trim().to_string(),
        "=?UTF-8?B?aGk=?=".to_string(),
        "x".repeat(300),
    ] {
        let mail = source(&format!("subject: \"{text}\""));
        assert_eq!(decoded(&header(&mail, "Subject").unwrap()), text);
        assert!(mail.split("\r\n").all(|line| line.len() <= 76));
    }
    let named = string(
        "(Mail { sender: \"Ada Lovelace <ada@example.com>\", to: [\"\\\"Babbage, C.\\\" <c@example.com>\", \"J\u{f8}rn <j@example.com>\"], subject: \"\", cc: [\"d@example.com\"], bcc: [\"hidden@example.com\"], reply_to: \"r@example.com\", headers: { \"X-Campaign\": \"spring\" } }).source()",
    );
    assert_eq!(
        header(&named, "From").unwrap(),
        "Ada Lovelace <ada@example.com>"
    );
    assert_eq!(
        header(&named, "To").unwrap(),
        "\"Babbage, C.\" <c@example.com>,\n =?UTF-8?B?SsO4cm4=?=\n <j@example.com>"
    );
    assert_eq!(header(&named, "Cc").unwrap(), "d@example.com");
    assert_eq!(header(&named, "Reply-To").unwrap(), "r@example.com");
    assert_eq!(header(&named, "X-Campaign").unwrap(), "spring");
    assert!(!named.contains("hidden"));
}

#[test]
fn both_bodies_and_attachments_are_parts_of_one_message() {
    let mail = source(
        "subject: \"Report\", text: \"see it\", html: \"<b>see it</b>\", attachments: [Attachment { name: \"a \\\"b\\\".txt\", data: \"text\", kind: \"text/plain\" }, Attachment { name: \"\u{fc}ber.bin\", data: bytes(range(0, 200).map(fn(n: number) -> number { return n })) }]",
    );
    assert_eq!(
        header(&mail, "Content-Type").unwrap(),
        "multipart/mixed;\n boundary=\"=_khipu_all\""
    );
    let parts: Vec<&str> = mail.split("--=_khipu_all").collect();
    assert_eq!(parts.len(), 5);
    assert!(parts[1].contains("multipart/alternative"));
    let either: Vec<&str> = parts[1].split("--=_khipu_either").collect();
    assert_eq!(either.len(), 4);
    assert!(either[1].contains("text/plain; charset=utf-8") && either[1].contains("see it"));
    assert!(either[2].contains("text/html; charset=utf-8") && either[2].contains("<b>see it</b>"));
    assert!(parts[2].contains("filename=\"a \\\"b\\\".txt\"") && parts[2].contains("dGV4dA=="));
    assert!(
        parts[3].contains("application/octet-stream")
            && parts[3].contains("filename*=UTF-8''%C3%BCber.bin")
    );
    let (_, data) = parts[3].split_once("\r\n\r\n").unwrap();
    let data = base64_decode(&data.replace("\r\n", "")).unwrap();
    assert_eq!(data, (0..200).collect::<Vec<u8>>());
    assert_eq!(parts[4], "--\r\n");
}

#[test]
fn nothing_can_add_a_header() {
    for (fields, message) in [
        (
            "subject: \"Hi\\nBcc: x@example.com\"",
            "'subject' should be one line without control characters, got \"Hi\\nBcc: x@example.com\"",
        ),
        (
            "subject: \"\", cc: [\"a@example.com\\nBcc: x@example.com\"]",
            "'cc' should be one line without control characters, got \"a@example.com\\nBcc: x@example.com\"",
        ),
        (
            "subject: \"\", reply_to: \"a@example.com> RCPT <b@example.com\"",
            "'reply_to' should be an address such as",
        ),
        (
            "subject: \"\", bcc: [\"nobody\"]",
            "'bcc' should be an address such as ada@example.com or Ada <ada@example.com>, got \"nobody\"",
        ),
        (
            "subject: \"\", headers: { Bcc: \"x@example.com\" }",
            "'headers' should name headers that Mail does not write itself, such as X-Campaign, got \"Bcc\"",
        ),
        (
            "subject: \"\", headers: { \"X-A: b\\nBcc\": \"x\" }",
            "'headers' should name headers",
        ),
        (
            "subject: \"\", headers: { \"X-A\": \"b\\nBcc: x\" }",
            "'X-A' should be one line",
        ),
        (
            "subject: \"\", attachments: [Attachment { name: \"a\\nb\", data: \"\" }]",
            "'name' should be one line",
        ),
        (
            "subject: \"\", attachments: [Attachment { name: \"a\", data: \"\", kind: \"a/b\\nX: y\" }]",
            "'kind' should be a type such as image/png",
        ),
        (
            "subject: \"\", attachments: [Attachment { name: \"a\", data: 1 }]",
            "'data' should be a string or bytes, got number",
        ),
    ] {
        let error = error(&format!(
            "(Mail {{ sender: \"ada@example.com\", to: [\"bob@example.com\"], {fields} }}).source()"
        ));
        assert!(error.message.starts_with(message), "{}", error.message);
        assert_eq!(error.code(), Some("K402"));
    }
}

#[test]
fn a_carriage_return_alone_is_refused_too() {
    let line = "Hi\rBcc: x@example.com";
    assert!(super::message::one_line("subject", line).is_err());
    assert!(super::message::Address::parse("to", "a@example.com\r").is_err());
}

#[test]
fn a_mail_server_is_named_by_a_url() {
    for (url, message) in [
        (
            "http://example.com",
            "'url' should be a mail server such as smtp://user:password@smtp.example.com",
        ),
        (
            "smtp://user:pw@",
            "'url' should name the host of a mail server",
        ),
        (
            "smtp://a:0",
            "'port' should be a number from 1 to 65535, got '0'",
        ),
        (
            "smtps://a?sslmode=disable",
            "'sslmode' should be disable, for smtp://, or require, got 'disable'",
        ),
        (
            "smtp://a?tls=no",
            "'tls' should be a parameter Smtp knows, which are sslmode and sslrootcert",
        ),
    ] {
        let error = error(&format!("Smtp.connect(\"{url}\")"));
        assert_eq!(error.message, message);
        assert!(error.code().is_some());
    }
    assert!(!string("\"${Smtp.connect(\"smtp://ada:secret@localhost\")}\"").contains("secret"));
}

trait Both: Read + Write + Send {}
impl<T: Read + Write + Send> Both for T {}

struct Desk {
    stream: BufReader<Box<dyn Both>>,
    said: Vec<String>,
}

impl Desk {
    fn tell(&mut self, text: &str) {
        let _ = self.stream.get_mut().write_all(text.as_bytes());
        let _ = self.stream.get_mut().flush();
    }

    fn hear(&mut self) -> Option<String> {
        let mut line = String::new();
        self.stream.read_line(&mut line).ok()?;
        let line = line.strip_suffix("\r\n")?.to_string();
        self.said.push(line.clone());
        Some(line)
    }

    fn run(mut self, offers: &str, end: &str) -> Vec<String> {
        while let Some(line) = self.hear() {
            let word = line.split([' ', ':']).next().unwrap().to_string();
            match word.as_str() {
                "EHLO" => self.tell(&format!("250-hello\r\n{offers}250 SIZE 1000000\r\n")),
                "MAIL" => self.tell("250 ok\r\n"),
                "RCPT" if line.contains("full") => {
                    self.tell("452-4.2.2 the mailbox\r\n452 4.2.2 is full\r\n");
                }
                "RCPT" if line.contains("unknown") => self.tell("550 5.1.1 no such user\r\n"),
                "RCPT" => self.tell("250 2.1.5 ok\r\n"),
                "DATA" => {
                    self.tell("354 go on\r\n");
                    while self.hear().is_some_and(|line| line != ".") {}
                    self.tell(end);
                }
                "AUTH" if line.starts_with("AUTH PLAIN ") => {
                    self.tell(if line.ends_with("AGFkYQBwQHNz") {
                        "235 2.7.0 signed in\r\n"
                    } else {
                        "535 5.7.8 wrong password\r\n"
                    })
                }
                "AUTH" => {
                    self.tell("334 VXNlcm5hbWU6\r\n");
                    self.hear();
                    self.tell("334 UGFzc3dvcmQ6\r\n");
                    self.hear();
                    self.tell("235 2.7.0 signed in\r\n");
                }
                _ => return self.said,
            }
        }
        self.said
    }
}

fn secured(tcp: TcpStream) -> Box<dyn Both> {
    let config =
        crate::http::tls::server_tls("tests/khipu-cert.pem", "tests/khipu-key.pem").unwrap();
    let tls = rustls::ServerConnection::new(config).unwrap();
    Box::new(rustls::StreamOwned::new(tls, tcp))
}

fn post_office(
    from_the_start: bool,
    first: &'static str,
    later: &'static str,
    end: &'static str,
) -> (u16, Receiver<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, heard) = channel();
    std::thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        let again = tcp.try_clone().unwrap();
        let stream: Box<dyn Both> = if from_the_start {
            secured(tcp)
        } else {
            Box::new(tcp)
        };
        let mut desk = Desk {
            stream: BufReader::new(stream),
            said: Vec::new(),
        };
        desk.tell("220 localhost ready\r\n");
        let mut said = Vec::new();
        if first.contains("STARTTLS") {
            said.push(desk.hear().unwrap());
            desk.tell(&format!("250-hello\r\n{first}250 SIZE 1000000\r\n"));
            said.push(desk.hear().unwrap());
            desk.tell("220 go on\r\n");
            desk = Desk {
                stream: BufReader::new(secured(again)),
                said,
            };
        }
        let _ = sender.send(desk.run(later, end));
    });
    (port, heard)
}

const MESSAGE: &str = "Mail { sender: \"Ada <ada@example.com>\", to: [\"bob@example.com\", \"full@example.com\"], cc: [\"unknown@example.com\"], bcc: [\"Eve <eve@example.com>\", \"bob@example.com\"], subject: \"Hi\", text: \".hidden\\nend\" }";

#[test]
fn a_message_goes_out_over_starttls_and_each_recipient_has_an_answer() {
    let (port, heard) = post_office(
        false,
        "250-STARTTLS\r\n",
        "250-AUTH LOGIN PLAIN\r\n",
        "250 2.0.0 queued as 7\r\n",
    );
    assert_eq!(
        string(&format!(
            "let post = Smtp.connect(\"smtp://ada:p%40ss@localhost:{port}?sslrootcert=tests/khipu-cert.pem\")\npost.send({MESSAGE}).map(fn(d: Delivery) -> string {{ return \"${{d.address}} ${{d.accepted}} ${{d.answer}}\" }}).join(\"|\")"
        )),
        "bob@example.com true 250 2.0.0 queued as 7|full@example.com false 452 4.2.2 the mailbox 4.2.2 is full|unknown@example.com false 550 5.1.1 no such user|eve@example.com true 250 2.0.0 queued as 7"
    );
    let said = heard.recv().unwrap();
    assert_eq!(
        said[..9],
        [
            "EHLO localhost",
            "STARTTLS",
            "EHLO localhost",
            "AUTH PLAIN AGFkYQBwQHNz",
            "MAIL FROM:<ada@example.com>",
            "RCPT TO:<bob@example.com>",
            "RCPT TO:<full@example.com>",
            "RCPT TO:<unknown@example.com>",
            "RCPT TO:<eve@example.com>",
        ]
    );
    assert_eq!(said[said.len() - 4..], ["=2Ehidden", "end", ".", "QUIT"]);
}

#[test]
fn a_server_that_speaks_tls_from_the_start_and_knows_only_login_works_too() {
    let (port, heard) = post_office(
        true,
        "",
        "250-AUTH LOGIN\r\n",
        "554 5.7.1 looks like spam\r\n",
    );
    assert_eq!(
        string(&format!(
            "let post = Smtp.connect(\"smtps://ada:p%40ss@localhost:{port}?sslrootcert=tests/khipu-cert.pem\")\nlet sent = post.send(Mail {{ sender: \"ada@example.com\", to: [\"bob@example.com\"], subject: \"\" }})\n\"${{sent[0].accepted}} ${{sent[0].answer}}\""
        )),
        "false 554 5.7.1 looks like spam"
    );
    let said = heard.recv().unwrap();
    assert_eq!(said[1..4], ["AUTH LOGIN", "YWRh", "cEBzcw=="]);
}

#[test]
fn a_server_that_cannot_be_trusted_or_refuses_is_an_error_that_says_so() {
    let send = |url: String| error(&format!("Smtp.connect(\"{url}\").send({MESSAGE})")).message;
    let (port, _heard) = post_office(false, "", "250-AUTH PLAIN\r\n", "");
    assert_eq!(
        send(format!("smtp://ada:pw@localhost:{port}")),
        format!(
            "the mail server at localhost:{port} does not offer TLS; add ?sslmode=disable to the URL to send without it"
        )
    );
    let (port, _heard) = post_office(false, "", "250-AUTH PLAIN\r\n", "");
    assert_eq!(
        send(format!("smtp://ada:pw@localhost:{port}?sslmode=disable")),
        format!("the mail server at localhost:{port} refused: 535 5.7.8 wrong password")
    );
    let (port, _heard) = post_office(false, "", "250-AUTH CRAM-MD5\r\n", "");
    assert_eq!(
        send(format!("smtp://ada:pw@localhost:{port}?sslmode=disable")),
        format!(
            "the mail server at localhost:{port} offers neither PLAIN nor LOGIN to sign in with"
        )
    );
    assert_eq!(
        error("Smtp.connect(\"smtp://localhost\").send(Mail { sender: \"a@example.com\", to: [], subject: \"\" })").message,
        "'to' should name at least one address, got an empty list"
    );
}
