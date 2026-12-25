use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Duration;

use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use super::{headers, record, text};
use crate::value::Value;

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

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    let mut config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .max_idle_connections(256)
        .max_idle_connections_per_host(256)
        .max_idle_age(Duration::from_secs(4));
    if crate::allow::restricted() {
        config = config.proxy(None);
    }
    ureq::Agent::with_parts(
        config.build(),
        DefaultConnector::default(),
        Allowed(DefaultResolver::default()),
    )
});

pub fn fetch(args: &[Value]) -> Result<Value, String> {
    let method = text(&args[0], "Http.request")?.to_uppercase();
    let url = text(&args[1], "Http.request")?;
    let body = text(&args[2], "Http.request")?;
    let failed = |error: ureq::Error| {
        let reason = error.to_string();
        match reason.find(crate::allow::REFUSED) {
            Some(at) => reason[at..].to_string(),
            None => format!("cannot reach {url}: {reason}"),
        }
    };
    let sent = headers(&args[3])?;
    let with_headers = |mut request: ureq::RequestBuilder<ureq::typestate::WithoutBody>| {
        for (name, value) in &sent {
            request = request.header(name, value);
        }
        request
    };
    let with_body_headers = |mut request: ureq::RequestBuilder<ureq::typestate::WithBody>| {
        for (name, value) in &sent {
            request = request.header(name, value);
        }
        request
    };
    let response = match method.as_str() {
        "GET" => with_headers(AGENT.get(url)).call(),
        "DELETE" => with_headers(AGENT.delete(url)).call(),
        "HEAD" => with_headers(AGENT.head(url)).call(),
        "POST" => with_body_headers(AGENT.post(url)).send(body.as_bytes()),
        "PUT" => with_body_headers(AGENT.put(url)).send(body.as_bytes()),
        "PATCH" => with_body_headers(AGENT.patch(url)).send(body.as_bytes()),
        other => return Err(format!("unknown HTTP method '{other}'")),
    };
    let mut response = response.map_err(failed)?;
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
