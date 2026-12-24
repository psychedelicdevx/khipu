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
