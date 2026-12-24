use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use ureq::http::{HeaderMap, Response, Uri};
use ureq::{Body, SendBody};

use super::jar::{Jar, now};
use super::{Answer, TIMEOUT, agent, ask, known};
use crate::http::server::lock;
use crate::http::{headers, left};
use crate::value::{Value, expect_text as text};

const OPTIONS: [&str; 5] = ["base", "headers", "timeout", "retries", "cookies"];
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
    let to = to.split('#').next().unwrap_or("");
    let scheme = from.scheme_str().unwrap_or("http");
    let place = from.authority().map_or("", |place| place.as_str());
    let path = from.path();
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let whole = if to.contains("://") {
        to.to_string()
    } else if to.starts_with("//") {
        format!("{scheme}:{to}")
    } else if to.starts_with('/') {
        format!("{scheme}://{place}{to}")
    } else if to.starts_with('?') || to.is_empty() {
        format!("{scheme}://{place}{path}{to}")
    } else {
        format!("{scheme}://{place}{folder}/{to}")
    };
    let whole = address(&whole)?;
    origin(&whole)?;
    Ok(whole)
}

struct Order {
    method: String,
    url: String,
    sent: Sent,
    body: Vec<u8>,
}

impl Client {
    fn order(
        &self,
        method: &str,
        url: &str,
        mut sent: Sent,
        body: Vec<u8>,
    ) -> Result<Order, String> {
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
            body,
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
        let mut url = address(&order.url)?;
        let first = origin(&url)?;
        let mut method = order.method.clone();
        let mut sent = order.sent.clone();
        let mut empty = false;
        for _ in 0..=REDIRECTS {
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
                let size = order.body.len();
                if !lines
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                {
                    lines.push(("content-length".to_string(), size.to_string()));
                }
                SendBody::from_owned_reader(Cursor::new(order.body.clone()))
            } else {
                SendBody::none()
            };
            let answer = ask(&self.agent, &method, &url.to_string(), body, &lines)?;
            if let Some(jar) = &self.jar {
                for line in answer.headers().get_all("set-cookie") {
                    if let Ok(line) = line.to_str() {
                        lock(jar).store(&url, line, now());
                    }
                }
            }
            let status = answer.status().as_u16();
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
            "cannot reach {}: more than {REDIRECTS} redirects",
            order.url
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

pub fn request(args: &[Value]) -> Result<Value, String> {
    let client = named(&args[0])?;
    let [method, url] = [1, 2].map(|at| text(&args[at], "request"));
    let body = text(&args[3], "request")?.as_bytes().to_vec();
    let order = client.order(method?, url?, headers(&args[4])?, body)?;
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
    let orders: Vec<Order> = urls
        .borrow()
        .iter()
        .map(|url| client.order("GET", text(&url, "get_all")?, Vec::new(), Vec::new()))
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
