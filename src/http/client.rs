use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Duration;

use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use super::{headers, record, text};
use crate::value::Value;

const TIMEOUT: Duration = Duration::from_secs(30);
const SHOWN: usize = 300;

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
    let mut config = limits(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_idle_connections(256)
            .max_idle_connections_per_host(256)
            .max_idle_age(Duration::from_secs(4)),
    );
    if crate::allow::restricted() {
        config = config.proxy(None);
    }
    ureq::Agent::with_parts(
        config.build(),
        DefaultConnector::default(),
        Allowed(DefaultResolver::default()),
    )
}

fn ask(
    agent: &ureq::Agent,
    method: &str,
    url: &str,
    body: &str,
    sent: &[(String, String)],
) -> Result<ureq::http::Response<ureq::Body>, String> {
    let with_headers = |mut request: ureq::RequestBuilder<ureq::typestate::WithoutBody>| {
        for (name, value) in sent {
            request = request.header(name, value);
        }
        request.call()
    };
    let with_body = |mut request: ureq::RequestBuilder<ureq::typestate::WithBody>| {
        for (name, value) in sent {
            request = request.header(name, value);
        }
        request.send(body.as_bytes())
    };
    let response = match method.to_uppercase().as_str() {
        "GET" => with_headers(agent.get(url)),
        "DELETE" => with_headers(agent.delete(url)),
        "HEAD" => with_headers(agent.head(url)),
        "POST" => with_body(agent.post(url)),
        "PUT" => with_body(agent.put(url)),
        "PATCH" => with_body(agent.patch(url)),
        other => return Err(format!("unknown HTTP method '{other}'")),
    };
    response.map_err(|error| {
        let reason = error.to_string();
        match reason.find(crate::allow::REFUSED) {
            Some(at) => reason[at..].to_string(),
            None => format!("cannot reach {url}: {reason}"),
        }
    })
}

static AGENT: LazyLock<ureq::Agent> =
    LazyLock::new(|| agent(|config| config.timeout_global(Some(TIMEOUT))));

pub fn fetch(args: &[Value]) -> Result<Value, String> {
    let [method, url, body] = [0, 1, 2].map(|at| text(&args[at], "Http.request"));
    let (method, url, body) = (method?, url?, body?);
    let mut response = ask(&AGENT, method, url, body, &headers(&args[3])?)?;
    let status = response.status().as_u16();
    let found: Vec<(String, Value)> = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.to_string(),
                Value::str(&String::from_utf8_lossy(value.as_bytes())),
            )
        })
        .collect();
    let raw = response
        .body_mut()
        .read_to_vec()
        .map_err(|error| format!("cannot read the reply from {url}: {error}"))?;
    Ok(Value::list(vec![
        Value::Number(f64::from(status)),
        Value::str(&String::from_utf8_lossy(&raw)),
        record(found),
        Value::Bytes(Rc::new(raw)),
    ]))
}

pub fn events(args: &[Value]) -> Result<Value, String> {
    let [method, url, body] = [0, 1, 2].map(|at| text(&args[at], "Http.events"));
    let (method, url, body) = (method?, url?, body?);
    let mut sent = headers(&args[3])?;
    if !sent
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("accept"))
    {
        sent.push(("accept".to_string(), "text/event-stream".to_string()));
    }
    let agent = agent(|config| {
        config
            .timeout_connect(Some(TIMEOUT))
            .timeout_recv_response(Some(TIMEOUT))
            .input_buffer_size(16 * 1024)
            .output_buffer_size(16 * 1024)
    });
    let mut response = ask(&agent, method, url, body, &sent)?;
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
