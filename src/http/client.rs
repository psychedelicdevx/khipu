mod jar;
mod session;

use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use ureq::ResponseExt;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use super::{headers, record, text};
pub use session::{client, download, get_all, request, request_with, upload};

use crate::value::Value;

const TIMEOUT: Duration = Duration::from_secs(30);
const SHOWN: usize = 300;
const INPUT: usize = 32 * 1024;
const OUTPUT: usize = 16 * 1024;

type Reply = ureq::http::Response<ureq::Body>;

#[derive(Debug)]
struct Allowed(DefaultResolver);

impl Resolver for Allowed {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let port = uri.port_u16().unwrap_or(match uri.scheme_str() {
            Some("https") => 443,
            _ => 80,
        });
        crate::allow::net(uri.host().unwrap_or_default(), port)
            .map_err(|refused| ureq::Error::Other(refused.into()))?;
        self.0.resolve(uri, config, timeout)
    }
}

type Config = ureq::config::ConfigBuilder<ureq::typestate::AgentScope>;

fn agent(limits: impl FnOnce(Config) -> Config) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .input_buffer_size(INPUT)
        .output_buffer_size(OUTPUT)
        .max_idle_connections(256)
        .max_idle_connections_per_host(256)
        .max_idle_age(Duration::from_secs(4));
    let mut config = limits(config);
    if crate::allow::restricted() {
        config = config.proxy(None);
    }
    ureq::Agent::with_parts(
        config.build(),
        DefaultConnector::default(),
        Allowed(DefaultResolver::default()),
    )
}

fn known(method: &str) -> Result<String, String> {
    let method = method.to_uppercase();
    match method.as_str() {
        "GET" | "DELETE" | "HEAD" | "POST" | "PUT" | "PATCH" => Ok(method),
        other => Err(format!("unknown HTTP method '{other}'")),
    }
}

fn ask(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    body: ureq::SendBody<'static>,
    sent: &[(String, String)],
    until: Option<Instant>,
) -> Result<Reply, String> {
    let mut request = ureq::http::Request::builder().method(method).uri(url);
    for (name, value) in sent {
        request = request.header(name, value);
    }
    request
        .body(body)
        .map_err(ureq::Error::Http)
        .and_then(|request| {
            let own = until.map(|until| until.saturating_duration_since(Instant::now()));
            let Some(left) = super::left().into_iter().chain(own).min() else {
                return agent.run(request);
            };
            let most = agent.config().timeouts().global.unwrap_or(left);
            let left = left.clamp(Duration::from_millis(1), most.max(Duration::from_millis(1)));
            let request = agent.configure_request(request);
            agent.run(request.timeout_global(Some(left)).build())
        })
        .map_err(|error| reason(url, &error))
}

fn reason(url: &str, error: &ureq::Error) -> String {
    let reason = error.to_string();
    match reason.find(crate::allow::REFUSED) {
        Some(at) => reason[at..].to_string(),
        None => format!("cannot reach {url}: {reason}"),
    }
}

fn once(agent: &ureq::Agent, args: &[Value], accept: Option<&str>) -> Result<Reply, String> {
    let [method, url, body] = [0, 1, 2].map(|at| text(&args[at], "Http.request"));
    let (method, url, body) = (known(method?)?, url?, body?);
    let mut sent = headers(&args[3])?;
    if let Some(kind) = accept
        && !sent
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("accept"))
    {
        sent.push(("accept".to_string(), kind.to_string()));
    }
    let body = if matches!(method.as_str(), "POST" | "PUT" | "PATCH") {
        sent.push(("content-length".to_string(), body.len().to_string()));
        ureq::SendBody::from_owned_reader(std::io::Cursor::new(body.as_bytes().to_vec()))
    } else {
        ureq::SendBody::none()
    };
    ask(agent, &method, url, body, &sent, None)
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    url: String,
}

impl Answer {
    fn read(mut reply: Reply, url: &str) -> Result<Answer, String> {
        let headers = reply.headers().iter().map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.to_string(), value)
        });
        Ok(Answer {
            status: reply.status().as_u16(),
            url: reply.get_uri().to_string(),
            headers: headers.collect(),
            body: reply
                .body_mut()
                .read_to_vec()
                .map_err(|error| format!("cannot read the reply from {url}: {error}"))?,
        })
    }

    fn value(self) -> Value {
        let headers = self.headers.into_iter();
        Value::list(vec![
            Value::Number(f64::from(self.status)),
            Value::str(&String::from_utf8_lossy(&self.body)),
            record(headers.map(|(n, v)| (n, Value::str(&v))).collect()),
            Value::Bytes(Rc::new(self.body)),
            Value::str(&self.url),
        ])
    }
}

static AGENT: LazyLock<ureq::Agent> =
    LazyLock::new(|| agent(|config| config.timeout_global(Some(TIMEOUT))));

pub fn fetch(args: &[Value]) -> Result<Value, String> {
    let reply = once(&AGENT, args, None)?;
    Answer::read(reply, text(&args[1], "Http.request")?).map(Answer::value)
}

pub fn events(args: &[Value]) -> Result<Value, String> {
    let agent = agent(|config| {
        config
            .timeout_connect(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
    });
    let mut response = once(&agent, args, Some("text/event-stream"))?;
    let url = text(&args[1], "Http.events")?;
    let status = response.status().as_u16();
    let kind = response.headers().get("content-type");
    let kind = kind.map_or_else(String::new, |kind| {
        String::from_utf8_lossy(kind.as_bytes()).to_ascii_lowercase()
    });
    if status != 200 || !kind.starts_with("text/event-stream") {
        let said = response.body_mut().read_to_string().unwrap_or_default();
        let said: String = said.chars().take(SHOWN).collect();
        return Err(format!(
            "{url} did not answer with events: status {status}, type '{kind}': {said}"
        ));
    }
    let body = response.into_body();
    let body = body.into_with_config().limit(u64::MAX).reader();
    super::events::read(url.to_string(), body, move || agent.shutdown())
}
