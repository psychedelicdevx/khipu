use std::rc::Rc;
use std::time::Duration;

use super::{headers, record, text};
use crate::value::Value;

pub fn fetch(args: &[Value]) -> Result<Value, String> {
    let method = text(&args[0], "Http.request")?.to_uppercase();
    let url = text(&args[1], "Http.request")?;
    let body = text(&args[2], "Http.request")?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let failed = |error: ureq::Error| format!("cannot reach {url}: {error}");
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
        "GET" => with_headers(agent.get(&url)).call(),
        "DELETE" => with_headers(agent.delete(&url)).call(),
        "HEAD" => with_headers(agent.head(&url)).call(),
        "POST" => with_body_headers(agent.post(&url)).send(body.as_bytes()),
        "PUT" => with_body_headers(agent.put(&url)).send(body.as_bytes()),
        "PATCH" => with_body_headers(agent.patch(&url)).send(body.as_bytes()),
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
