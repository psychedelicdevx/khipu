use std::io::Write;
use std::rc::Rc;

use super::request::valid_header_name;
use super::server::{CONNECTIONS, id, lock, take};
use super::tls::Stream;
use super::{each_header, text};
use crate::library::Library;
use crate::value::{GlobalStore, Native, StructDef, Value};
use crate::vm::Vm;

pub(super) fn reason(status: u16) -> &'static str {
    match status {
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        426 => "Upgrade Required",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

pub fn respond(args: &[Value]) -> Result<Value, String> {
    let mut stream = take(&CONNECTIONS, id(&args[0])).ok_or("this request was already answered")?;
    let status = match &args[1] {
        Value::Number(n) if (100.0..=599.0).contains(n) => *n as u16,
        other => {
            return Err(format!(
                "a response status must be from 100 to 599, got {}",
                crate::value::brief(other)
            ));
        }
    };
    let body = text(&args[2], "Response")?;
    let request = crate::log::enter(None);
    let written = write_response(&mut stream, status, body.as_bytes(), &args[3], false);
    crate::log::enter(request);
    written.map(|()| Value::None)
}

#[derive(Clone, Copy)]
pub(super) enum Length {
    Known(usize),
    Chunked,
    Open,
}

pub(super) fn write_response<S: Write + ?Sized>(
    stream: &mut S,
    status: u16,
    body: &[u8],
    headers_value: &Value,
    keep_alive: bool,
) -> Result<(), String> {
    let mut response = Vec::with_capacity(256 + body.len());
    let length = Length::Known(body.len());
    write_head(&mut response, status, headers_value, length, keep_alive)?;
    response.extend_from_slice(body);
    let _ = stream.write_all(&response);
    Ok(())
}

pub(super) fn write_head(
    response: &mut Vec<u8>,
    status: u16,
    headers_value: &Value,
    length: Length,
    keep_alive: bool,
) -> Result<(), String> {
    let _ = write!(response, "HTTP/1.1 {status} {}\r\n", reason(status));
    let mut typed = matches!(status, 204 | 304);
    each_header(headers_value, |name, value| {
        if name.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
            return Err(format!("header '{}' contains a line break", name.trim()));
        }
        if !valid_header_name(name) {
            return Err(format!("header '{name}' is not a valid header name"));
        }
        if ["content-length", "connection", "transfer-encoding"]
            .iter()
            .any(|own| name.eq_ignore_ascii_case(own))
        {
            return Ok(());
        }
        typed |= name.eq_ignore_ascii_case("content-type");
        let _ = write!(response, "{name}: {value}\r\n");
        Ok(())
    })?;
    if !typed {
        response.extend_from_slice(b"content-type: text/plain; charset=utf-8\r\n");
    }
    request_id(response);
    match length {
        Length::Known(_) if matches!(status, 204 | 304) => {}
        Length::Known(length) => {
            let _ = write!(response, "content-length: {length}\r\n");
        }
        Length::Chunked => response.extend_from_slice(b"transfer-encoding: chunked\r\n"),
        Length::Open => {}
    }
    let _ = write!(
        response,
        "connection: {}\r\n\r\n",
        if keep_alive { "keep-alive" } else { "close" }
    );
    Ok(())
}

pub(super) fn send_file(
    stream: &SharedStream,
    path: &str,
    range: std::ops::Range<usize>,
) -> Result<(), String> {
    use std::os::unix::fs::FileExt;
    const PIECE: usize = 64 * 1024;
    let failed = |error: std::io::Error| format!("cannot read {path}: {error}");
    let file = std::fs::File::open(path).map_err(failed)?;
    let mut piece = vec![0; PIECE.min(range.len())];
    for at in range.clone().step_by(PIECE) {
        let piece = &mut piece[..PIECE.min(range.end - at)];
        file.read_exact_at(piece, at as u64).map_err(failed)?;
        if lock(stream).write_all(piece).is_err() {
            break;
        }
    }
    Ok(())
}

fn request_id(head: &mut Vec<u8>) {
    if let Some(id) = crate::log::current() {
        let _ = write!(head, "x-request-id: {id}\r\n");
    }
}

pub(super) const INTERNAL_ERROR: &str = "internal server error";

pub(super) type SharedStream = std::sync::Arc<std::sync::Mutex<Box<dyn Stream>>>;

thread_local! {
    static STREAM_OUT: std::cell::RefCell<Option<SharedStream>> = const { std::cell::RefCell::new(None) };
}

pub fn emit_chunk(args: &[Value]) -> Result<Value, String> {
    let chunk = match args.first() {
        Some(Value::Bytes(bytes)) => bytes.to_vec(),
        Some(other) => other.to_string().into_bytes(),
        None => Vec::new(),
    };
    if chunk.is_empty() {
        return Ok(Value::None);
    }
    STREAM_OUT.with(|out| {
        if let Some(stream) = out.borrow().as_ref() {
            let mut stream = stream
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let _ = stream.write_all(format!("{:x}\r\n", chunk.len()).as_bytes());
            let _ = stream.write_all(&chunk);
            let _ = stream.write_all(b"\r\n");
            let _ = stream.flush();
        }
        Ok(Value::None)
    })
}

pub(super) fn marker(value: &Value, name: &str) -> Option<Value> {
    let Value::Record(record) = value else {
        return None;
    };
    let record = record.borrow();
    if record.iter().any(|(field, _)| &**field == name) {
        record.get(name)
    } else {
        None
    }
}

pub(super) fn stream_response(stream: &SharedStream, vm: &mut Vm, producer: Value) -> bool {
    STREAM_OUT.with(|out| *out.borrow_mut() = Some(std::sync::Arc::clone(stream)));
    let result = vm.call(producer, vec![Value::Native(&EMIT_NATIVE)]);
    STREAM_OUT.with(|out| *out.borrow_mut() = None);
    match result {
        Ok(_) => {
            let mut stream = lock(stream);
            let _ = stream.write_all(b"0\r\n\r\n");
            let _ = stream.flush();
            true
        }
        Err(error) => {
            super::server::raised(&error);
            lock(stream).close();
            false
        }
    }
}

pub(super) static EMIT_NATIVE: Native = Native {
    name: "emit#",
    function: emit_chunk,
};

pub(super) fn struct_def(globals: &GlobalStore, name: &str) -> Option<Rc<StructDef>> {
    match Library::over(Rc::clone(globals)).find(name)? {
        Value::StructDef(def) => Some(def),
        _ => None,
    }
}

pub(super) fn response_parts(value: &Value) -> Result<(u16, Value, Value), String> {
    let Value::Instance(instance) = value else {
        return Err(format!(
            "a handler must return a Response, got {}",
            value.type_name()
        ));
    };
    let field = |name: &str| -> Option<Value> {
        instance
            .def
            .fields
            .iter()
            .position(|f| &**f == name)
            .and_then(|at| instance.field(at))
    };
    let Some(Value::Number(status)) = field("status") else {
        return Err("a handler must return a Response with a number status".to_string());
    };
    if !(100.0..=599.0).contains(&status) || status.fract() != 0.0 {
        return Err(format!(
            "a response status must be from 100 to 599, got {status}"
        ));
    }
    let Some(body @ (Value::Str(_) | Value::Bytes(_) | Value::Record(_))) = field("body") else {
        return Err("a handler must return a Response with a string or bytes body".to_string());
    };
    let headers = field("headers").unwrap_or_else(|| Value::record(Vec::new()));
    Ok((status as u16, body, headers))
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::rc::Rc;

    use super::super::server::{CONNECTIONS, store};
    use super::respond;
    use crate::http::testing::pair;
    use crate::value::Value;

    fn respond_once(
        status: f64,
        body: &str,
        headers: Vec<(Rc<str>, Value)>,
    ) -> Result<Vec<u8>, String> {
        let (mut client, server) = pair();
        let id = store(&CONNECTIONS, server);
        let result = respond(&[
            Value::Number(id as f64),
            Value::Number(status),
            Value::str(body),
            Value::record(headers),
        ]);
        let mut out = Vec::new();
        let _ = client.read_to_end(&mut out);
        result.map(|_| out)
    }

    #[test]
    fn a_response_is_one_well_formed_message_with_safe_headers() {
        let out = respond_once(
            200.0,
            "hi",
            vec![
                (Rc::from("x-test"), Value::str("1")),
                (Rc::from("content-length"), Value::str("999")),
                (Rc::from("connection"), Value::str("keep-alive")),
                (Rc::from("transfer-encoding"), Value::str("chunked")),
            ],
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{text}");
        assert!(text.contains("x-test: 1\r\n"), "{text}");
        assert!(!text.contains("999"), "{text}");
        assert!(!text.to_lowercase().contains("keep-alive"), "{text}");
        assert!(!text.to_lowercase().contains("transfer-encoding"), "{text}");
        assert!(text.contains("connection: close\r\n"), "{text}");
        assert_eq!(text.matches("content-length:").count(), 1, "{text}");
        assert!(text.contains("content-length: 2\r\n"), "{text}");
        assert!(
            text.contains("content-type: text/plain; charset=utf-8\r\n"),
            "{text}"
        );
        assert!(text.ends_with("\r\n\r\nhi"), "{text}");
    }

    #[test]
    fn a_connection_answered_by_hand_never_carries_the_id_of_the_request_running() {
        crate::log::enter(Some(std::sync::Arc::from("running-request")));
        let out = respond_once(200.0, "hi", Vec::new());
        let still = crate::log::enter(None);
        let text = String::from_utf8(out.unwrap()).unwrap();
        assert!(!text.contains("x-request-id"), "{text}");
        assert_eq!(still.as_deref(), Some("running-request"));
    }

    #[test]
    fn response_header_injection_and_bad_names_are_rejected() {
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from("x"), Value::str("a\r\nb"))]).unwrap_err(),
            "header 'x' contains a line break"
        );
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from("x\r\ny"), Value::str("a"))]).unwrap_err(),
            "header 'x\r\ny' contains a line break"
        );
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from("x y"), Value::str("a"))]).unwrap_err(),
            "header 'x y' is not a valid header name"
        );
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from("x:"), Value::str("a"))]).unwrap_err(),
            "header 'x:' is not a valid header name"
        );
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from(""), Value::str("a"))]).unwrap_err(),
            "header '' is not a valid header name"
        );
    }

    #[test]
    fn a_header_holding_a_list_is_written_as_one_line_per_item() {
        let cookies = Value::list(vec![Value::str("a=1"), Value::str("b=2")]);
        let text = String::from_utf8(
            respond_once(200.0, "", vec![(Rc::from("set-cookie"), cookies)]).unwrap(),
        )
        .unwrap();
        assert!(
            text.contains("set-cookie: a=1\r\nset-cookie: b=2\r\n"),
            "{text}"
        );
        let nested = Value::list(vec![Value::list(vec![Value::str("a=1")])]);
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from("set-cookie"), nested)]).unwrap_err(),
            "header 'set-cookie' is a list, so each item must be a string, got list"
        );
        let number = Value::list(vec![Value::Number(1.0)]);
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from("x-n"), number)]).unwrap_err(),
            "header 'x-n' is a list, so each item must be a string, got number"
        );
        let broken = Value::list(vec![Value::str("a=1\r\nx: y")]);
        assert_eq!(
            respond_once(200.0, "", vec![(Rc::from("set-cookie"), broken)]).unwrap_err(),
            "header 'set-cookie' contains a line break"
        );
    }

    #[test]
    fn content_type_is_kept_and_status_is_checked() {
        let out = respond_once(
            201.0,
            "{}",
            vec![(Rc::from("Content-Type"), Value::str("application/json"))],
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 201 Created\r\n"), "{text}");
        assert_eq!(
            text.to_lowercase().matches("content-type").count(),
            1,
            "{text}"
        );
        assert!(
            text.contains("Content-Type: application/json\r\n"),
            "{text}"
        );
        assert!(!text.contains("text/plain"), "{text}");
        assert_eq!(
            respond_once(99.0, "", vec![]).unwrap_err(),
            "a response status must be from 100 to 599, got 99"
        );
        assert_eq!(
            respond_once(600.0, "", vec![]).unwrap_err(),
            "a response status must be from 100 to 599, got 600"
        );
        assert_eq!(
            super::response_parts(&Value::Number(1.0)).unwrap_err(),
            "a handler must return a Response, got number"
        );
    }
}
