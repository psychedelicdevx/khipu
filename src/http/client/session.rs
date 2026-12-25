use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use ureq::http::{HeaderMap, Response, Uri};
use ureq::{Body, SendBody};

use super::jar::{Jar, now};
use super::{Answer, TIMEOUT, agent, ask, known};
use crate::http::server::lock;
use crate::http::{headers, left};
use crate::value::{Value, expect_text as text};

const OPTIONS: [&str; 5] = ["base", "headers", "timeout", "retries", "cookies"];
const ONCE: [&str; 6] = [
    "headers",
    "body",
    "timeout",
    "max_body",
    "truncate",
    "redirects",
];
const MOST_REDIRECTS: f64 = 20.0;
const MOST_BODY: u64 = 10 * 1024 * 1024;
const MOST_RETRIES: f64 = 20.0;
const LONGEST: f64 = 86400.0;
const REDIRECTS: usize = 10;
const FIRST_PAUSE: Duration = Duration::from_millis(500);
const LAST_PAUSE: Duration = Duration::from_secs(30);
const PATIENT: Duration = Duration::from_secs(60);
const AT_ONCE: usize = 8;
const PRIVATE: [&str; 3] = ["authorization", "cookie", "proxy-authorization"];

type Sent = Vec<(String, String)>;

struct Client {
    agent: ureq::Agent,
    slow: ureq::Agent,
    base: Option<String>,
    headers: Sent,
    retries: u32,
    jar: Option<Mutex<Jar>>,
}

static CLIENTS: RwLock<Option<HashMap<u64, Arc<Client>>>> = RwLock::new(None);
static NEXT: AtomicU64 = AtomicU64::new(1);

pub fn client(args: &[Value]) -> Result<Value, String> {
    let Value::Record(options) = &args[0] else {
        return Err(format!(
            "'options' should be a record, got {}",
            args[0].type_name()
        ));
    };
    let (mut base, mut own, mut retries, mut cookies) = (None, Vec::new(), 0, false);
    let mut timeout = TIMEOUT;
    for (name, value) in options.borrow().iter() {
        match (&**name, value) {
            ("base", Value::Str(url)) => {
                origin(&address(url)?)?;
                base = Some(url.trim_end_matches('/').to_string());
            }
            ("base", value) => {
                return Err(format!(
                    "'base' should be a string, got {}",
                    value.type_name()
                ));
            }
            ("headers", value @ Value::Record(_)) => own = headers(value)?,
            ("headers", value) => {
                return Err(format!(
                    "'headers' should be a record, got {}",
                    value.type_name()
                ));
            }
            ("timeout", Value::Number(seconds)) if *seconds > 0.0 && *seconds <= LONGEST => {
                timeout = Duration::from_secs_f64(*seconds);
            }
            ("timeout", value) => {
                return Err(format!(
                    "'timeout' should be a number of seconds above 0 and up to 86400, got {value:?}"
                ));
            }
            ("retries", Value::Number(n))
                if n.fract() == 0.0 && (0.0..=MOST_RETRIES).contains(n) =>
            {
                retries = *n as u32;
            }
            ("retries", value) => {
                return Err(format!(
                    "'retries' should be a whole number from 0 to 20, got {value:?}"
                ));
            }
            ("cookies", Value::Bool(on)) => cookies = *on,
            ("cookies", value) => {
                return Err(format!(
                    "'cookies' should be a bool, got {}",
                    value.type_name()
                ));
            }
            (other, _) => {
                return Err(format!(
                    "Http.client has no option '{other}', the options are {}",
                    OPTIONS.join(", ")
                ));
            }
        }
    }
    let made = Client {
        agent: agent(|config| {
            config
                .timeout_global(Some(timeout))
                .max_redirects(0)
                .max_redirects_will_error(false)
        }),
        slow: agent(|config| {
            config
                .timeout_connect(Some(timeout))
                .timeout_recv_response(Some(timeout))
                .timeout_per_read(Some(timeout))
                .timeout_per_write(Some(timeout))
                .max_redirects(0)
                .max_redirects_will_error(false)
        }),
        base,
        headers: own,
        retries,
        jar: cookies.then(Mutex::default),
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut clients = CLIENTS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    clients
        .get_or_insert_with(HashMap::new)
        .insert(id, Arc::new(made));
    drop(clients);
    let owner = crate::task::endpoint(|_| Arc::new(Owner(id)));
    Ok(Value::list(vec![
        Value::Number(id as f64),
        Value::Channel(owner),
    ]))
}

struct Owner(u64);

impl crate::task::Endpoint for Owner {
    fn send(&self, _: &Value) -> Result<bool, String> {
        Err("a client cannot be sent values".to_string())
    }

    fn close(&self, _: u16, _: &str) {}

    fn protocol(&self) -> Option<String> {
        None
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        let mut clients = CLIENTS
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let left = clients.as_mut().and_then(|clients| clients.remove(&self.0));
        drop(clients);
        drop(left);
    }
}

fn named(id: &Value) -> Result<Arc<Client>, String> {
    let clients = CLIENTS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let found = match id {
        Value::Number(id) => clients
            .as_ref()
            .and_then(|clients| clients.get(&(*id as u64))),
        _ => None,
    };
    found
        .cloned()
        .ok_or_else(|| "a client needs to be made with Http.client".to_string())
}

fn address(url: &str) -> Result<Uri, String> {
    url.parse()
        .map_err(|error| format!("cannot reach {url}: bad uri: {error}"))
}

fn origin(url: &Uri) -> Result<(String, String, u16), String> {
    match (url.scheme_str(), url.host()) {
        (Some(scheme @ ("http" | "https")), Some(host)) => {
            let usual = if scheme == "https" { 443 } else { 80 };
            Ok((
                scheme.to_string(),
                host.to_ascii_lowercase(),
                url.port_u16().unwrap_or(usual),
            ))
        }
        _ => Err(format!(
            "cannot reach {url}: bad uri: {url} is missing scheme"
        )),
    }
}

fn next_address(from: &Uri, to: &str) -> Result<Uri, String> {
    let whole = crate::http::address::joined(&from.to_string(), to)?;
    let whole = address(whole.split('#').next().unwrap_or(""))?;
    origin(&whole)?;
    Ok(whole)
}

enum Part {
    Bytes(Vec<u8>),
    File(String),
}

#[derive(Default)]
struct Load {
    parts: Vec<Part>,
}

impl Load {
    fn open(&self) -> Result<(Box<dyn Read>, u64), String> {
        let mut all: Box<dyn Read> = Box::new(std::io::empty());
        let mut size = 0;
        for part in &self.parts {
            match part {
                Part::Bytes(bytes) => {
                    size += bytes.len() as u64;
                    all = Box::new(all.chain(Cursor::new(bytes.clone())));
                }
                Part::File(path) => {
                    let failed = |error| format!("cannot read {path}: {error}");
                    let file = std::fs::File::open(path).map_err(failed)?;
                    let length = file.metadata().map_err(failed)?.len();
                    size += length;
                    all = Box::new(all.chain(file.take(length)));
                }
            }
        }
        Ok((all, size))
    }
}

struct Order<'a> {
    method: String,
    url: String,
    sent: Sent,
    load: &'a Load,
    slow: bool,
    redirects: usize,
    until: Option<Instant>,
}

impl Client {
    fn order<'a>(
        &self,
        method: &str,
        url: &str,
        mut sent: Sent,
        load: &'a Load,
        slow: bool,
    ) -> Result<Order<'a>, String> {
        let method = known(method)?;
        let whole = url.starts_with("http://") || url.starts_with("https://");
        let url = match &self.base {
            Some(base) if !whole => {
                let slash = if url.is_empty() || url.starts_with(['/', '?']) {
                    ""
                } else {
                    "/"
                };
                format!("{base}{slash}{url}")
            }
            _ => url.split('#').next().unwrap_or("").to_string(),
        };
        let home = match &self.base {
            Some(base) => origin(&address(base)?)? == origin(&address(&url)?)?,
            None => true,
        };
        if home {
            for (name, value) in &self.headers {
                if !sent.iter().any(|(own, _)| own.eq_ignore_ascii_case(name)) {
                    sent.push((name.clone(), value.clone()));
                }
            }
        }
        Ok(Order {
            method,
            url,
            sent,
            load,
            slow,
            redirects: REDIRECTS,
            until: None,
        })
    }

    fn send(&self, order: &Order) -> Result<Response<Body>, String> {
        let again = !matches!(order.method.as_str(), "POST" | "PATCH");
        let mut tries = 0;
        loop {
            let answer = self.follow(order);
            let wanted = match &answer {
                Ok(answer) => match answer.status().as_u16() {
                    429 | 503 => Some(retry_after(answer.headers())),
                    502 | 504 if again => Some(retry_after(answer.headers())),
                    _ => None,
                },
                Err(message) if again && !message.contains(crate::allow::REFUSED) => Some(None),
                Err(_) => None,
            };
            let Some(asked) = wanted.filter(|_| tries < self.retries) else {
                return answer;
            };
            let pause = asked.unwrap_or_else(|| {
                let [chance] = crate::http::websocket::random::<1>();
                let pause = (FIRST_PAUSE * 2u32.pow(tries.min(10))).min(LAST_PAUSE);
                pause.mul_f64(0.5 + f64::from(chance) / 512.0)
            });
            if pause > PATIENT || left().is_some_and(|left| pause >= left) {
                return answer;
            }
            drop(answer);
            std::thread::sleep(pause);
            tries += 1;
        }
    }

    fn follow(&self, order: &Order) -> Result<Response<Body>, String> {
        let agent = if order.slow { &self.slow } else { &self.agent };
        let mut url = address(&order.url)?;
        let first = origin(&url)?;
        let mut method = order.method.clone();
        let mut sent = order.sent.clone();
        let mut empty = false;
        for _ in 0..=order.redirects {
            let mut lines = sent.clone();
            if let Some(jar) = &self.jar
                && !lines
                    .iter()
                    .any(|(name, _)| name.eq_ignore_ascii_case("cookie"))
                && let Some(cookies) = lock(jar).header(&url, now())
            {
                lines.push(("cookie".to_string(), cookies));
            }
            let bodied = !empty && matches!(method.as_str(), "POST" | "PUT" | "PATCH");
            let body = if bodied {
                let (reader, size) = order.load.open()?;
                if !lines
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                {
                    lines.push(("content-length".to_string(), size.to_string()));
                }
                SendBody::from_owned_reader(reader)
            } else {
                SendBody::none()
            };
            let answer = ask(agent, &method, &url.to_string(), body, &lines, order.until)?;
            if let Some(jar) = &self.jar {
                for line in answer.headers().get_all("set-cookie") {
                    if let Ok(line) = line.to_str() {
                        lock(jar).store(&url, line, now());
                    }
                }
            }
            let status = answer.status().as_u16();
            if order.redirects == 0 {
                return Ok(answer);
            }
            let there = answer.headers().get("location");
            let Some(there) = there.and_then(|there| there.to_str().ok()) else {
                return Ok(answer);
            };
            match status {
                303 if method != "HEAD" => (method, empty) = ("GET".to_string(), true),
                301 | 302 if method == "POST" => (method, empty) = ("GET".to_string(), true),
                301..=303 | 307 | 308 => {}
                _ => return Ok(answer),
            }
            url = next_address(&url, there)?;
            if empty {
                sent.retain(|(name, _)| !name.to_ascii_lowercase().starts_with("content-"));
            }
            if origin(&url)? != first {
                sent.retain(|(name, _)| !PRIVATE.iter().any(|own| name.eq_ignore_ascii_case(own)));
            }
        }
        Err(format!(
            "cannot reach {}: more than {} redirects",
            order.url, order.redirects
        ))
    }
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let value = headers.get("retry-after")?.to_str().ok()?.trim();
    let seconds = value
        .parse()
        .ok()
        .or_else(|| Some(crate::cookie::from_http_date(value)?.saturating_sub(now())))?;
    Some(Duration::from_secs(seconds))
}

static PLAIN: LazyLock<Client> = LazyLock::new(|| {
    let agent = agent(|config| config.max_redirects(0).max_redirects_will_error(false));
    Client {
        slow: agent.clone(),
        agent,
        base: None,
        headers: Vec::new(),
        retries: 0,
        jar: None,
    }
});

pub fn request_with(args: &[Value]) -> Result<Value, String> {
    let method = known(text(&args[0], "Http.request_with")?)?;
    let url = text(&args[1], "Http.request_with")?;
    let Value::Record(options) = &args[2] else {
        return Err(format!(
            "'options' should be a record, got {}",
            args[2].type_name()
        ));
    };
    let (mut sent, mut load) = (Vec::new(), Load::default());
    let (mut timeout, mut most, mut truncate) = (TIMEOUT, MOST_BODY, false);
    let mut redirects = REDIRECTS;
    for (name, value) in options.borrow().iter() {
        match (&**name, value) {
            ("headers", value @ Value::Record(_)) => sent = headers(value)?,
            ("headers", value) => {
                return Err(format!(
                    "'headers' should be a record, got {}",
                    value.type_name()
                ));
            }
            ("body", Value::Str(_) | Value::Bytes(_))
                if !matches!(method.as_str(), "POST" | "PUT" | "PATCH") =>
            {
                return Err(format!("'body' needs POST, PUT or PATCH, got {method}"));
            }
            ("body", Value::Str(body)) => load.parts = vec![Part::Bytes(body.as_bytes().to_vec())],
            ("body", Value::Bytes(body)) => load.parts = vec![Part::Bytes(body.to_vec())],
            ("body", value) => {
                return Err(format!(
                    "'body' should be a string or bytes, got {}",
                    value.type_name()
                ));
            }
            ("timeout", Value::Number(seconds)) if *seconds > 0.0 && *seconds <= LONGEST => {
                timeout = Duration::from_secs_f64(*seconds);
            }
            ("timeout", value) => {
                return Err(format!(
                    "'timeout' should be a number of seconds above 0 and up to 86400, got {value:?}"
                ));
            }
            ("max_body", Value::Number(bytes)) if *bytes >= 0.0 && bytes.fract() == 0.0 => {
                most = *bytes as u64;
            }
            ("max_body", value) => {
                return Err(format!(
                    "'max_body' should be a whole number from 0 up, got {value:?}"
                ));
            }
            ("truncate", Value::Bool(on)) => truncate = *on,
            ("truncate", value) => {
                return Err(format!(
                    "'truncate' should be a bool, got {}",
                    value.type_name()
                ));
            }
            ("redirects", Value::Number(n))
                if n.fract() == 0.0 && (0.0..=MOST_REDIRECTS).contains(n) =>
            {
                redirects = *n as usize;
            }
            ("redirects", value) => {
                return Err(format!(
                    "'redirects' should be a whole number from 0 to 20, got {value:?}"
                ));
            }
            (other, _) => {
                return Err(format!(
                    "Http.request_with has no option '{other}', the options are {}",
                    ONCE.join(", ")
                ));
            }
        }
    }
    let mut order = PLAIN.order(&method, url, sent, &load, false)?;
    order.redirects = redirects;
    order.until = Some(Instant::now() + timeout);
    let (parts, body) = PLAIN.send(&order)?.into_parts();
    let mut found = Vec::new();
    body.into_with_config()
        .limit(u64::MAX)
        .reader()
        .take(most.saturating_add(u64::from(!truncate)))
        .read_to_end(&mut found)
        .map_err(|error| format!("cannot read the reply from {url}: {error}"))?;
    if found.len() as u64 > most {
        return Err(format!("the reply from {url} has more than {most} bytes"));
    }
    let mut answer = Answer::read(Response::from_parts(parts, nothing()), url)?;
    answer.body = found;
    Ok(answer.value())
}

fn nothing() -> Body {
    Body::builder().data(Vec::new())
}

pub fn request(args: &[Value]) -> Result<Value, String> {
    let client = named(&args[0])?;
    let [method, url] = [1, 2].map(|at| text(&args[at], "request"));
    let load = Load {
        parts: vec![Part::Bytes(text(&args[3], "request")?.as_bytes().to_vec())],
    };
    let order = client.order(method?, url?, headers(&args[4])?, &load, false)?;
    Answer::read(client.send(&order)?, &order.url).map(Answer::value)
}

pub fn get_all(args: &[Value]) -> Result<Value, String> {
    let client = named(&args[0])?;
    let Value::List(urls) = &args[1] else {
        return Err(format!(
            "get_all needs a list of addresses, got {}",
            args[1].type_name()
        ));
    };
    let load = Load::default();
    let orders: Vec<Order> = urls
        .borrow()
        .iter()
        .map(|url| client.order("GET", text(&url, "get_all")?, Vec::new(), &load, false))
        .collect::<Result<_, _>>()?;
    let left = left();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let answers: Vec<Mutex<Option<Result<Answer, String>>>> =
        orders.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(orders.len()) {
            scope.spawn(|| {
                crate::http::refusal::until(left);
                while let at = next.fetch_add(1, Ordering::SeqCst)
                    && let Some(order) = orders.get(at)
                {
                    let answer = client.send(order).and_then(|a| Answer::read(a, &order.url));
                    if answer.is_err() {
                        next.store(orders.len(), Ordering::SeqCst);
                    }
                    *lock(&answers[at]) = Some(answer);
                }
            });
        }
    });
    let answers: Vec<Answer> = {
        let mut found = Vec::new();
        for answer in &answers {
            match lock(answer).take() {
                Some(Err(message)) => return Err(message),
                Some(Ok(answer)) => found.push(answer),
                None => {}
            }
        }
        found
    };
    Ok(Value::list(
        answers.into_iter().map(Answer::value).collect(),
    ))
}

pub fn download(args: &[Value]) -> Result<Value, String> {
    let client = named(&args[0])?;
    let url = text(&args[1], "download")?;
    let path = text(&args[2], "download")?;
    crate::allow::file(path)?;
    let load = Load::default();
    let order = client.order("GET", url, Vec::new(), &load, true)?;
    let answer = client.send(&order)?;
    if !answer.status().is_success() {
        return Answer::read(answer, &order.url).map(Answer::value);
    }
    let (parts, body) = answer.into_parts();
    let mut body = body.into_with_config().limit(u64::MAX).reader();
    let part = format!(
        "{path}.{:08x}.part",
        u32::from_ne_bytes(crate::http::websocket::random())
    );
    let saved = std::fs::File::create(&part)
        .map_err(|error| format!("cannot write {path}: {error}"))
        .and_then(|mut file| {
            let mut piece = vec![0; 64 * 1024];
            loop {
                let read = body.read(&mut piece).map_err(|error| {
                    format!("cannot read the reply from {}: {error}", order.url)
                })?;
                if read == 0 {
                    return Ok(());
                }
                std::io::Write::write_all(&mut file, &piece[..read])
                    .map_err(|error| format!("cannot write {path}: {error}"))?;
                if let Some(late) = crate::http::late() {
                    return Err(late);
                }
            }
        })
        .and_then(|()| {
            std::fs::rename(&part, path).map_err(|error| format!("cannot write {path}: {error}"))
        });
    if let Err(message) = saved {
        let _ = std::fs::remove_file(&part);
        return Err(message);
    }
    let empty = Response::from_parts(parts, nothing());
    Answer::read(empty, &order.url).map(Answer::value)
}

pub fn upload(args: &[Value]) -> Result<Value, String> {
    let client = named(&args[0])?;
    let url = text(&args[1], "upload")?;
    let boundary: String = crate::http::websocket::random::<16>()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut parts = Vec::new();
    let begin = |line: String| {
        let head = format!("--{boundary}\r\nContent-Disposition: form-data; {line}\r\n\r\n");
        Part::Bytes(head.into_bytes())
    };
    for (name, value) in pairs(&args[2], "fields")? {
        parts.push(begin(format!("name=\"{}\"", quoted(&name))));
        parts.push(match value {
            Value::Str(text) => Part::Bytes(text.as_bytes().to_vec()),
            Value::Number(_) | Value::Bool(_) => Part::Bytes(value.to_string().into_bytes()),
            other => {
                return Err(format!(
                    "'{name}' should be text, a number or a bool to be sent in a form, got {}",
                    other.type_name()
                ));
            }
        });
        parts.push(Part::Bytes(b"\r\n".to_vec()));
    }
    for (name, value) in pairs(&args[3], "files")? {
        let path = match &value {
            Value::Str(path) => path.to_string(),
            other => {
                return Err(format!(
                    "'{name}' should be the path of a file, got {}",
                    other.type_name()
                ));
            }
        };
        crate::allow::file(&path)?;
        let own = path.rsplit('/').next().unwrap_or("");
        let ending = own.rsplit_once('.').map_or("", |(_, ending)| ending);
        let kind = crate::http::files::kind(&ending.to_ascii_lowercase()).0;
        parts.push(begin(format!(
            "name=\"{}\"; filename=\"{}\"\r\nContent-Type: {kind}",
            quoted(&name),
            quoted(own)
        )));
        parts.push(Part::File(path));
        parts.push(Part::Bytes(b"\r\n".to_vec()));
    }
    parts.push(Part::Bytes(format!("--{boundary}--\r\n").into_bytes()));
    let kind = format!("multipart/form-data; boundary={boundary}");
    let sent = vec![("content-type".to_string(), kind)];
    let load = Load { parts };
    let order = client.order("POST", url, sent, &load, true)?;
    Answer::read(client.send(&order)?, &order.url).map(Answer::value)
}

fn quoted(name: &str) -> String {
    name.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

fn pairs(value: &Value, what: &str) -> Result<Vec<(String, Value)>, String> {
    let Value::Record(record) = value else {
        return Err(format!(
            "'{what}' should be a record, got {}",
            value.type_name()
        ));
    };
    let record = record.borrow();
    Ok(record
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect())
}
