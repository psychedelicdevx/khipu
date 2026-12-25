use std::borrow::Cow;
use std::io::Read;
use std::net::TcpStream;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use super::body::Spool;
use super::server::{Limits, READ_TIMEOUT, REQUEST_TIMEOUT};
use crate::encoding::percent_decode;
use crate::value::{Instance, StructDef, Value};

pub(super) type Incoming = (String, String, Vec<(String, String)>, Vec<u8>);

type Span = std::ops::Range<usize>;

pub(super) struct Head {
    pub(super) method: Span,
    pub(super) target: Span,
    pub(super) headers: Vec<(Span, Span)>,
    pub(super) body: Span,
}

pub(super) struct Raw {
    pub(super) buf: Vec<u8>,
    pub(super) head: Head,
    pub(super) spool: Option<Arc<Spool>>,
}

impl Raw {
    pub(super) fn text(&self, span: &Span) -> &str {
        std::str::from_utf8(&self.buf[span.clone()]).unwrap_or("")
    }

    pub(super) fn headers(&self) -> Vec<(&str, &str)> {
        self.head
            .headers
            .iter()
            .map(|(name, value)| (self.text(name), self.text(value)))
            .collect()
    }

    pub(super) fn body(&self) -> Cow<'_, [u8]> {
        match &self.spool {
            Some(spool) => Cow::Owned(spool.whole()),
            None => Cow::Borrowed(&self.buf[self.head.body.clone()]),
        }
    }

    pub(super) fn whole(&self) -> Cow<'_, [u8]> {
        match &self.spool {
            Some(spool) => Cow::Owned([&self.buf[..], &spool.whole()].concat()),
            None => Cow::Borrowed(&self.buf),
        }
    }

    pub(super) fn owned(&self) -> Incoming {
        (
            self.text(&self.head.method).to_string(),
            self.text(&self.head.target).to_string(),
            self.headers()
                .into_iter()
                .map(|(name, value)| (name.to_ascii_lowercase(), value.to_string()))
                .collect(),
            self.body().into_owned(),
        )
    }
}
pub(super) fn take_request(buf: &mut Vec<u8>, used: usize) -> Vec<u8> {
    let rest = buf.split_off(used);
    std::mem::replace(buf, rest)
}
pub(super) fn find_head_end(received: &[u8]) -> Option<(usize, usize)> {
    let find = |needle: &[u8]| received.windows(needle.len()).position(|w| w == needle);
    find(b"\r\n\r\n")
        .map(|at| (at, 4))
        .or_else(|| find(b"\n\n").map(|at| (at, 2)))
}

pub(super) fn split_target(target: &str) -> (&str, &str) {
    target.split_once('?').unwrap_or((target, ""))
}

pub(super) enum Parsed {
    Incomplete,
    Begun(Head, bool),
    Bad,
    Request(Head, bool, usize),
}
fn span(whole: &str, part: &str) -> Span {
    let start = part.as_ptr() as usize - whole.as_ptr() as usize;
    start..start + part.len()
}
pub(super) fn parse_request(buf: &[u8], limits: &Limits) -> Parsed {
    let Some((head_len, term_len)) = find_head_end(buf) else {
        return if buf.len() > limits.max_request_head {
            Parsed::Bad
        } else {
            Parsed::Incomplete
        };
    };
    if head_len > limits.max_request_head {
        return Parsed::Bad;
    }
    let Ok(head) = std::str::from_utf8(&buf[..head_len]) else {
        return Parsed::Bad;
    };
    let mut lines = head.split('\n');
    let raw_request_line = lines.next().unwrap_or("");
    let request_line = raw_request_line
        .strip_suffix('\r')
        .unwrap_or(raw_request_line);
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Parsed::Bad;
    };
    let version = parts.next().unwrap_or("HTTP/1.1");
    let mut found = Vec::new();
    let mut length = 0usize;
    let mut seen_length = false;
    let mut count = 0usize;
    let (mut close, mut alive) = (false, false);
    for raw in lines {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.is_empty() {
            continue;
        }
        count += 1;
        if count > limits.max_headers || line.len() > limits.max_header_line {
            return Parsed::Bad;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Parsed::Bad;
        };
        let (name, value) = (name, value.trim());
        if !valid_header_name(name) {
            return Parsed::Bad;
        }
        if name.eq_ignore_ascii_case("transfer-encoding") && !value.eq_ignore_ascii_case("identity")
        {
            return Parsed::Bad;
        }
        if name.eq_ignore_ascii_case("content-length") {
            if seen_length || value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                return Parsed::Bad;
            }
            seen_length = true;
            length = match value.parse() {
                Ok(length) if length <= limits.max_body => length,
                _ => return Parsed::Bad,
            };
        }
        if name.eq_ignore_ascii_case("connection") {
            let has = |token: &str| {
                value
                    .split(',')
                    .any(|c| c.trim().eq_ignore_ascii_case(token))
            };
            (close, alive) = (has("close"), has("keep-alive"));
        }
        found.push((span(head, name), span(head, value)));
    }
    let body_start = head_len + term_len;
    let total = body_start + length;
    let keep_alive = !close && (alive || version != "HTTP/1.0");
    let head = Head {
        method: span(head, method),
        target: span(head, target),
        headers: found,
        body: body_start..total,
    };
    if buf.len() < total {
        return Parsed::Begun(head, keep_alive);
    }
    Parsed::Request(head, keep_alive, total)
}
pub(super) fn read_request(mut stream: &TcpStream) -> Option<Incoming> {
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    let deadline = Instant::now() + REQUEST_TIMEOUT;
    let limits = Limits::default();
    let mut buf = [0u8; 4096];
    let mut received = Vec::new();
    loop {
        match parse_request(&received, &limits) {
            Parsed::Request(head, _, used) => {
                received.truncate(used);
                return Some(
                    Raw {
                        buf: received,
                        head,
                        spool: None,
                    }
                    .owned(),
                );
            }
            Parsed::Bad => return None,
            Parsed::Incomplete | Parsed::Begun(..) if Instant::now() > deadline => return None,
            Parsed::Incomplete | Parsed::Begun(..) => {}
        }
        let read = stream.read(&mut buf).ok()?;
        if read == 0 {
            return None;
        }
        received.extend_from_slice(&buf[..read]);
    }
}
pub(super) fn valid_header_name(name: &str) -> bool {
    const TOKEN: &str = "!#$%&'*+-.^_`|~";
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || TOKEN.as_bytes().contains(&b))
}
fn parse_query(query: &str) -> Vec<(Rc<str>, Value)> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut pairs: Vec<(Rc<str>, Value)> = Vec::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let name = Rc::from(percent_decode(name).as_str());
        let value = Value::str(&percent_decode(value));
        match pairs.iter().position(|(existing, _)| *existing == name) {
            Some(at) => pairs[at] = (name, value),
            None => pairs.push((name, value)),
        }
    }
    pairs
}
pub(super) fn request_field(raw: &Raw, name: &str) -> Value {
    let target = raw.text(&raw.head.target);
    let (path, query) = split_target(target);
    match name {
        "method" => Value::str(raw.text(&raw.head.method)),
        "path" => Value::str(path),
        "query" => Value::str(query),
        "query_params" => Value::record(parse_query(query)),
        "headers" => Value::record(
            raw.headers()
                .into_iter()
                .map(|(name, value)| {
                    let name: Rc<str> = if name.bytes().any(|b| b.is_ascii_uppercase()) {
                        Rc::from(name.to_ascii_lowercase())
                    } else {
                        Rc::from(name)
                    };
                    (name, Value::str(value))
                })
                .collect(),
        ),
        "body" => Value::str(&String::from_utf8_lossy(&raw.body())),
        "bytes" => Value::Bytes(Rc::new(raw.body().into_owned())),
        "spool" => raw.spool.as_ref().map_or(Value::None, |spool| spool.id()),
        _ => Value::None,
    }
}
pub(super) fn build_request(
    request_def: Option<&Rc<StructDef>>,
    raw: Raw,
    id: &std::sync::Arc<str>,
    ip: Value,
) -> Value {
    let id = Value::str(id);
    match request_def {
        Some(def) => Value::instance(Instance::lazy(
            Rc::clone(def),
            Box::new(move |name| match name {
                "id" => id.clone(),
                "ip" => ip.clone(),
                _ => request_field(&raw, name),
            }),
        )),
        None => Value::record(
            [
                "method",
                "path",
                "query",
                "query_params",
                "headers",
                "body",
                "bytes",
            ]
            .into_iter()
            .map(|name| (Rc::from(name), request_field(&raw, name)))
            .chain([(Rc::from("id"), id), (Rc::from("ip"), ip)])
            .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::net::Shutdown;

    use std::rc::Rc;

    use super::super::server::{Limits, MAX_BODY, MAX_HEADER_LINE, MAX_HEADERS, MAX_REQUEST_HEAD};
    use super::{
        Incoming, Parsed, Raw, build_request, parse_request, read_request, split_target,
        take_request,
    };
    use crate::http::testing::pair;
    use crate::value::Value;

    fn read_request_bytes(raw: &[u8]) -> Option<Incoming> {
        let (mut client, server) = pair();
        let owned = raw.to_vec();
        let writer = std::thread::spawn(move || {
            let _ = client.write_all(&owned);
            let _ = client.shutdown(Shutdown::Write);
        });
        let result = read_request(&server);
        let _ = writer.join();
        result
    }

    #[test]
    fn splits_a_target_into_a_path_and_a_query() {
        assert_eq!(split_target("/a?x=1"), ("/a", "x=1"));
        assert_eq!(split_target("/a"), ("/a", ""));
        assert_eq!(split_target("/a?"), ("/a", ""));
    }

    #[test]
    fn a_request_is_spans_of_its_buffer_until_a_field_is_read() {
        use crate::value::{Instance, StructDef};
        let names = [
            "method",
            "path",
            "query",
            "query_params",
            "headers",
            "body",
            "bytes",
        ];
        let mut buf = b"POST /a?x=1 HTTP/1.1\r\nX-Mixed: Yes\r\nContent-Length: 3\r\n\r\nh\xffiGET / HTTP/1.1\r\n".to_vec();
        let Parsed::Request(head, keep_alive, used) = parse_request(&buf, &Limits::default())
        else {
            panic!("not parsed");
        };
        assert!(keep_alive);
        assert_eq!((head.method.clone(), head.target.clone()), (0..4, 5..11));
        assert_eq!(head.body, used - 3..used);
        let raw = Raw {
            buf: take_request(&mut buf, used),
            head,
            spool: None,
        };
        assert_eq!(buf, b"GET / HTTP/1.1\r\n");
        assert_eq!(raw.headers(), [("X-Mixed", "Yes"), ("Content-Length", "3")]);
        let def = Rc::new(StructDef {
            name: Rc::from("Request"),
            fields: names.iter().map(|name| Rc::from(*name)).collect(),
            defaults: std::sync::Arc::from([]),
            methods: Vec::new(),
        });
        let request = build_request(
            Some(&def),
            raw,
            &std::sync::Arc::from("7"),
            Value::str("127.0.0.1"),
        );
        let Value::Instance(instance) = &request else {
            panic!("not an instance");
        };
        let made = |instance: &Instance| -> Vec<bool> {
            instance
                .made_fields()
                .borrow()
                .iter()
                .map(|value| !matches!(value, Value::None))
                .collect()
        };
        assert_eq!(made(instance), [false; 7]);
        assert_eq!(instance.field(1).unwrap().to_string(), "/a");
        assert_eq!(
            made(instance),
            [false, true, false, false, false, false, false]
        );
        let Some(Value::Record(headers)) = instance.field(4) else {
            panic!("no headers");
        };
        assert_eq!(headers.borrow().get("x-mixed").unwrap().to_string(), "Yes");
        assert_eq!(instance.field(5).unwrap().to_string(), "h\u{fffd}i");
        let Some(Value::Bytes(bytes)) = instance.field(6) else {
            panic!("no bytes");
        };
        assert_eq!(bytes.as_slice(), b"h\xffi");
        instance.set(0, Value::str("PUT"));
        assert_eq!(instance.fields()[0].to_string(), "PUT");
        assert_eq!(made(instance), [true, true, true, true, true, true, true]);
    }

    #[test]
    fn reads_a_well_formed_request() {
        let raw = b"POST /submit?a=1&b=2 HTTP/1.1\r\nHost: localhost\r\nContent-Length: 5\r\nX-Test: yes\r\n\r\nhello";
        let (method, target, headers, body) = read_request_bytes(raw).unwrap();
        assert_eq!(method, "POST");
        assert_eq!(target, "/submit?a=1&b=2");
        assert_eq!(body, b"hello");
        assert!(headers.contains(&("host".to_string(), "localhost".to_string())));
        assert!(headers.contains(&("x-test".to_string(), "yes".to_string())));
        assert!(headers.contains(&("content-length".to_string(), "5".to_string())));
    }

    #[test]
    fn reads_headers_and_body_arriving_together_and_in_pieces() {
        let (mut client, server) = pair();
        let server_thread = std::thread::spawn(move || read_request(&server));
        let raw = b"GET /x HTTP/1.1\r\nHost: h\r\nContent-Length: 3\r\n\r\nabc";
        for byte in raw {
            client.write_all(&[*byte]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        client.shutdown(Shutdown::Write).unwrap();
        let (method, target, _, body) = server_thread.join().unwrap().unwrap();
        assert_eq!(
            (method.as_str(), target.as_str(), body.as_slice()),
            ("GET", "/x", &b"abc"[..])
        );
    }

    #[test]
    fn accepts_lf_only_line_endings() {
        let raw = b"GET /x HTTP/1.1\nHost: h\nContent-Length: 3\n\nabc";
        let (_, _, _, body) = read_request_bytes(raw).unwrap();
        assert_eq!(body, b"abc");
    }

    #[test]
    fn a_truncated_request_is_rejected() {
        assert!(read_request_bytes(b"GET / HTTP/1.1\r\nHost: h\r\n\r").is_none());
        assert!(read_request_bytes(b"").is_none());
        assert!(read_request_bytes(b"GET / HTTP/1.1\r\nHost: h\r\n").is_none());
        let raw = b"POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nab";
        assert!(read_request_bytes(raw).is_none());
    }

    #[test]
    fn a_malformed_request_is_rejected_never_a_crash() {
        for raw in [
            &b"garbage\r\n\r\n"[..],
            b"GET\r\n\r\n",
            b"GET / HTTP/1.1\r\nNoColonHere\r\n\r\n",
            b"GET / HTTP/1.1\r\n: value\r\n\r\n",
            b"GET / HTTP/1.1\r\nHost h\r\n\r\n",
        ] {
            assert!(read_request_bytes(raw).is_none(), "{raw:?}");
        }
    }

    #[test]
    fn invalid_utf8_in_headers_is_rejected_but_not_a_crash() {
        let mut raw = b"GET / HTTP/1.1\r\nX-Bad: ".to_vec();
        raw.push(0xff);
        raw.extend_from_slice(b"\r\n\r\n");
        assert!(read_request_bytes(&raw).is_none());
    }

    #[test]
    fn header_names_with_surrounding_whitespace_are_rejected() {
        let limits = Limits::default();
        let plain = b"GET / HTTP/1.1\r\nX-Name:   value  \r\n\r\n";
        let Parsed::Request(head, _, _) = parse_request(plain, &limits) else {
            panic!("the plain header name was rejected");
        };
        let raw = Raw {
            buf: plain.to_vec(),
            head,
            spool: None,
        };
        assert_eq!(raw.headers(), [("X-Name", "value")]);
        for bad in [
            &b"GET / HTTP/1.1\r\nX-Name : value\r\n\r\n"[..],
            b"GET / HTTP/1.1\r\nX-Name\t: value\r\n\r\n",
            b"GET / HTTP/1.1\r\n X-Name: value\r\n\r\n",
            b"GET / HTTP/1.1\r\n\tX-Name: value\r\n\r\n",
        ] {
            assert!(
                matches!(parse_request(bad, &limits), Parsed::Bad),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn request_smuggling_is_rejected() {
        let base = b"POST / HTTP/1.1\r\nHost: h\r\n";
        for head in [
            &b"Content-Length: 3\r\nContent-Length: 3\r\n"[..],
            b"Content-Length: 3\r\nContent-Length: 4\r\n",
            b"Content-Length: 3x\r\n",
            b"Content-Length: -1\r\n",
            b"Content-Length: \r\n",
            b"Content-Length: 3,3\r\n",
            b"Content-Length: +3\r\n",
            b"Transfer-Encoding: chunked\r\n",
            b"Transfer-Encoding: chunked\r\nContent-Length: 3\r\n",
            b"Transfer-Encoding: gzip\r\n",
        ] {
            let mut raw = base.to_vec();
            raw.extend_from_slice(head);
            raw.extend_from_slice(b"\r\nabc");
            assert!(read_request_bytes(&raw).is_none(), "{head:?}");
        }
    }

    #[test]
    fn transfer_encoding_identity_with_content_length_is_allowed() {
        let raw = b"POST / HTTP/1.1\r\nTransfer-Encoding: identity\r\nContent-Length: 3\r\n\r\nabc";
        let (_, _, _, body) = read_request_bytes(raw).unwrap();
        assert_eq!(body, b"abc");
    }

    #[test]
    fn body_past_content_length_is_left_aside() {
        let raw = b"POST / HTTP/1.1\r\nContent-Length: 3\r\n\r\nabcEXTRA";
        let (_, _, _, body) = read_request_bytes(raw).unwrap();
        assert_eq!(body, b"abc");
    }

    #[test]
    fn header_size_line_and_count_are_bounded() {
        let mut huge_head = b"GET / HTTP/1.1\r\n".to_vec();
        huge_head.extend(std::iter::repeat_n(b'a', MAX_REQUEST_HEAD + 1));
        assert!(read_request_bytes(&huge_head).is_none());

        let mut long_line = b"GET / HTTP/1.1\r\nX-Long: ".to_vec();
        long_line.extend(std::iter::repeat_n(b'a', MAX_HEADER_LINE + 1));
        long_line.extend_from_slice(b"\r\n\r\n");
        assert!(read_request_bytes(&long_line).is_none());

        let mut many = b"GET / HTTP/1.1\r\n".to_vec();
        for index in 0..=MAX_HEADERS {
            many.extend_from_slice(format!("X-H{index}: v\r\n").as_bytes());
        }
        many.extend_from_slice(b"\r\n");
        assert!(read_request_bytes(&many).is_none());
    }

    #[test]
    fn body_length_is_bounded() {
        let raw = format!(
            "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            MAX_BODY + 1
        );
        assert!(read_request_bytes(raw.as_bytes()).is_none());
    }

    #[test]
    fn a_slow_or_stalled_client_is_cut_off() {
        let (mut client, server) = pair();
        let server_thread = std::thread::spawn(move || read_request(&server));
        client.write_all(b"GET / HTTP/1.1\r\nHost:").unwrap();
        client.shutdown(Shutdown::Write).unwrap();
        assert!(server_thread.join().unwrap().is_none());
    }
}
