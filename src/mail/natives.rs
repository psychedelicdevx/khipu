use super::message::{Address, Message, Part, one_line, unstructured};
use crate::encoding::base64;
use crate::postgres::connection::{host_port, port_or};
use crate::value::{Value, expect_text};

const OWN: [&str; 9] = [
    "from",
    "to",
    "cc",
    "bcc",
    "reply-to",
    "subject",
    "date",
    "message-id",
    "mime-version",
];

fn field(value: &Value, name: &str) -> Value {
    let Value::Instance(instance) = value else {
        return Value::None;
    };
    let at = instance
        .def
        .fields
        .iter()
        .position(|field| **field == *name);
    at.and_then(|at| instance.field(at)).unwrap_or(Value::None)
}

fn text(value: &Value, what: &str) -> Result<Option<String>, String> {
    match value {
        Value::None => Ok(None),
        Value::Str(text) => Ok(Some(text.to_string())),
        other => Err(format!(
            "'{what}' should be a string, got {}",
            other.type_name()
        )),
    }
}

fn addresses(message: &Value, what: &str) -> Result<Vec<Address>, String> {
    let Value::List(items) = field(message, what) else {
        return Ok(Vec::new());
    };
    items
        .borrow()
        .iter()
        .map(|item| match &item {
            Value::Str(text) => Address::parse(what, text),
            other => Err(format!(
                "'{what}' should be a list of addresses, got {} in it",
                other.type_name()
            )),
        })
        .collect()
}

fn token(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$&^_.+-".contains(c))
}

fn part(value: &Value) -> Result<Part, String> {
    let name = text(&field(value, "name"), "name")?.unwrap_or_default();
    let name = one_line("name", &name)?.to_string();
    if name.is_empty() || name.len() > 255 {
        return Err(format!(
            "'name' should be the name of a file, got one of {} bytes",
            name.len()
        ));
    }
    let kind = text(&field(value, "kind"), "kind")?
        .unwrap_or_else(|| "application/octet-stream".to_string());
    if !kind
        .split_once('/')
        .is_some_and(|(kind, sub)| token(kind) && token(sub))
    {
        return Err(format!(
            "'kind' should be a type such as image/png, got {kind:?}"
        ));
    }
    let data = match field(value, "data") {
        Value::Str(text) => text.as_bytes().to_vec(),
        Value::Bytes(bytes) => bytes.to_vec(),
        other => {
            return Err(format!(
                "'data' should be a string or bytes, got {}",
                other.type_name()
            ));
        }
    };
    Ok(Part { name, kind, data })
}

fn written(found: &[Address]) -> String {
    let all: Vec<String> = found.iter().map(Address::written).collect();
    all.join(",\r\n ")
}

fn message(value: &Value) -> Result<Message, String> {
    let from = text(&field(value, "sender"), "sender")?.unwrap_or_default();
    let from = Address::parse("sender", &from)?;
    let subject = text(&field(value, "subject"), "subject")?.unwrap_or_default();
    let mut headers = vec![
        ("From".to_string(), from.written()),
        (
            "Subject".to_string(),
            unstructured("Subject", one_line("subject", &subject)?),
        ),
    ];
    for (name, what) in [("To", "to"), ("Cc", "cc")] {
        let found = addresses(value, what)?;
        if !found.is_empty() {
            headers.push((name.to_string(), written(&found)));
        }
    }
    addresses(value, "bcc")?;
    if let Some(reply) = text(&field(value, "reply_to"), "reply_to")? {
        let reply = Address::parse("reply_to", &reply)?;
        headers.push(("Reply-To".to_string(), reply.written()));
    }
    let now = crate::session::seconds(std::time::SystemTime::now())?;
    let date = crate::cookie::http_date(now).replace("GMT", "+0000");
    headers.push(("Date".to_string(), date));
    let mut id = [0u8; 16];
    crate::auth::random(&mut id)?;
    let id: String = id.iter().map(|byte| format!("{byte:02x}")).collect();
    let domain = from.place.rsplit_once('@').map_or("", |(_, domain)| domain);
    headers.push(("Message-ID".to_string(), format!("<{id}@{domain}>")));
    if let Value::Record(more) = field(value, "headers") {
        for (name, value) in more.borrow().iter() {
            let lower = name.to_ascii_lowercase();
            let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
            if name.is_empty()
                || name.len() > 60
                || !name.chars().all(plain)
                || OWN.contains(&lower.as_str())
                || lower.starts_with("content-")
            {
                return Err(format!(
                    "'headers' should name headers that Mail does not write itself, such as X-Campaign, got {name:?}"
                ));
            }
            let value = text(value, name)?.unwrap_or_default();
            headers.push((
                name.to_string(),
                unstructured(name, one_line(name, &value)?),
            ));
        }
    }
    let parts = match field(value, "attachments") {
        Value::List(items) => items
            .borrow()
            .iter()
            .map(|item| part(&item))
            .collect::<Result<_, _>>()?,
        _ => Vec::new(),
    };
    Ok(Message {
        headers,
        text: text(&field(value, "text"), "text")?,
        html: text(&field(value, "html"), "html")?,
        parts,
    })
}

pub fn source(args: &[Value]) -> Result<Value, String> {
    message(&args[0]).map(|message| Value::text(message.written()))
}

pub fn address(args: &[Value]) -> Result<Value, String> {
    let what = expect_text(&args[1], "send")?;
    let found = Address::parse(what, expect_text(&args[0], what)?)?;
    Ok(Value::text(found.place))
}

pub fn encoded(args: &[Value]) -> Result<Value, String> {
    let Value::List(parts) = &args[0] else {
        return Err("internal error: nothing to encode".to_string());
    };
    let parts: Vec<String> = parts.borrow().iter().map(|part| part.to_string()).collect();
    Ok(Value::text(base64(parts.join("\0").as_bytes())))
}

pub fn fail(args: &[Value]) -> Result<Value, String> {
    Err(expect_text(&args[0], "send")?.to_string())
}

pub fn server(args: &[Value]) -> Result<Value, String> {
    let url = expect_text(&args[0], "Smtp.connect")?;
    let (from_the_start, rest) = match url.split_once("://") {
        Some(("smtp", rest)) => (false, rest),
        Some(("smtps", rest)) => (true, rest),
        _ => {
            return Err(
                "'url' should be a mail server such as smtp://user:password@smtp.example.com"
                    .to_string(),
            );
        }
    };
    let decode = |text: &str| crate::encoding::percent_decode(&text.replace('+', "%2B"));
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (user, address) = rest.rsplit_once('@').unwrap_or(("", rest));
    let (user, password) = user.split_once(':').unwrap_or((user, ""));
    let (host, port) = host_port(address.trim_end_matches('/'));
    if host.is_empty() || host.contains('/') {
        return Err("'url' should name the host of a mail server".to_string());
    }
    let port = port_or(port, if from_the_start { 465 } else { 587 })?;
    let mut tls = if from_the_start { "first" } else { "later" };
    let mut options = Vec::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=').unwrap_or((pair, "")) {
            ("sslmode", "require") => {}
            ("sslmode", "disable") if !from_the_start => tls = "never",
            ("sslmode", other) => {
                return Err(format!(
                    "'sslmode' should be disable, for smtp://, or require, got '{other}'"
                ));
            }
            ("sslrootcert", path) => {
                options.push(("certificate".into(), Value::text(decode(path))))
            }
            (other, _) => {
                return Err(format!(
                    "'{other}' should be a parameter Smtp knows, which are sslmode and sslrootcert"
                ));
            }
        }
    }
    Ok(Value::record(vec![
        ("host".into(), Value::str(host)),
        ("port".into(), Value::Number(f64::from(port))),
        ("user".into(), Value::text(decode(user))),
        ("password".into(), Value::text(decode(password))),
        ("tls".into(), Value::str(tls)),
        ("options".into(), Value::record(options)),
    ]))
}
