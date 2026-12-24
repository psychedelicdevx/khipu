use std::net::TcpStream;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use super::socket::Socket;
use super::wait::aside;
use crate::task::{Channel, Endpoint};
use crate::value::{Value, expect_number, expect_text};

fn port_of(value: &Value, what: &str, least: f64) -> Result<u16, String> {
    match value {
        Value::Number(n) if n.fract() == 0.0 && (least..=65535.0).contains(n) => Ok(*n as u16),
        other => Err(format!(
            "{what} needs a port from {least} to 65535, got {other}"
        )),
    }
}

fn channel(value: &Value) -> Result<&Arc<Channel>, String> {
    match value {
        Value::Channel(channel) => Ok(channel),
        other => Err(format!(
            "'handle' should be a connection made by Net, got {}",
            other.type_name()
        )),
    }
}

fn port<T: Endpoint>(value: &Value) -> Result<&T, String> {
    channel(value)?.port().ok_or_else(|| {
        "'handle' should be a connection made by Net, got another channel".to_string()
    })
}

fn whole(value: &Value, name: &str, least: f64) -> Result<usize, String> {
    let n = expect_number(value, name)?;
    if n.fract() != 0.0 || !(least..=9e15).contains(&n) {
        return Err(format!(
            "'{name}' should be a whole number of {least} or more, got {n}"
        ));
    }
    Ok(n as usize)
}

fn sealed(endpoint: impl Endpoint) -> Value {
    let channel = crate::task::endpoint(|_| Arc::new(endpoint));
    crate::task::seal(&channel);
    Value::Channel(channel)
}

pub fn connect(args: &[Value]) -> Result<Value, String> {
    let host = expect_text(&args[0], "Net.connect")?.to_string();
    let port = port_of(&args[1], "Net.connect", 1.0)?;
    crate::allow::net(&host, port)?;
    let peer = format!("{host}:{port}");
    let unreachable = |error: std::io::Error| format!("cannot reach {host}:{port}: {error}");
    let dialed = {
        let (host, peer) = (host.clone(), peer.clone());
        aside(move || {
            crate::postgres::connection::dial(&host, port, |error| {
                format!("cannot reach {peer}: {error}")
            })
        })??
    };
    let socket = Socket::new(dialed, peer.clone(), None, None).map_err(unreachable)?;
    Ok(Value::list(vec![sealed(socket), Value::text(peer)]))
}

pub fn start_tls(args: &[Value]) -> Result<Value, String> {
    let host = expect_text(&args[1], "start_tls")?;
    let mut certificate = None;
    if let Value::Record(options) = &args[2] {
        for (name, value) in options.borrow().iter() {
            match (&**name, value) {
                ("certificate", Value::Str(path)) => certificate = Some(path.to_string()),
                ("certificate", other) => {
                    return Err(format!(
                        "'certificate' should be a file path, got {}",
                        other.type_name()
                    ));
                }
                (other, _) => {
                    return Err(format!(
                        "'{other}' should be an option TLS has, which is certificate"
                    ));
                }
            }
        }
    }
    port::<Socket>(&args[0])?.start_tls(|| crate::http::tls::client_tls(host, certificate))?;
    Ok(Value::None)
}

fn bytes(found: Option<Vec<u8>>) -> Value {
    found.map_or(Value::None, |found| Value::Bytes(Rc::new(found)))
}

pub fn read(args: &[Value]) -> Result<Value, String> {
    port::<Socket>(&args[0])?.read().map(bytes)
}

pub fn read_exact(args: &[Value]) -> Result<Value, String> {
    let count = whole(&args[1], "count", 0.0)?;
    port::<Socket>(&args[0])?.read_exact(count).map(bytes)
}

pub fn read_line(args: &[Value]) -> Result<Value, String> {
    let line = port::<Socket>(&args[0])?.read_line()?;
    Ok(line.map_or(Value::None, Value::text))
}

fn data(value: &Value) -> Result<&[u8], String> {
    match value {
        Value::Str(text) => Ok(text.as_bytes()),
        Value::Bytes(bytes) => Ok(bytes),
        other => Err(format!(
            "'data' should be a string or bytes, got {}",
            other.type_name()
        )),
    }
}

pub fn write(args: &[Value]) -> Result<Value, String> {
    let sent = port::<Socket>(&args[0])?.write(data(&args[1])?)?;
    Ok(Value::Bool(sent))
}

pub fn timeout(args: &[Value]) -> Result<Value, String> {
    let limit = match &args[1] {
        Value::None => None,
        value => {
            let seconds = expect_number(value, "timeout")?;
            let limit = Duration::try_from_secs_f64(seconds)
                .ok()
                .filter(|limit| !limit.is_zero());
            Some(limit.ok_or_else(|| {
                format!("'seconds' should be a number above 0 or none, got {seconds}")
            })?)
        }
    };
    port::<Socket>(&args[0])?.set_limit(limit);
    Ok(Value::None)
}

pub fn max_line(args: &[Value]) -> Result<Value, String> {
    let longest = whole(&args[1], "count", 1.0)?;
    port::<Socket>(&args[0])?.set_longest(longest);
    Ok(Value::None)
}

pub fn problem(args: &[Value]) -> Result<Value, String> {
    let problem = port::<Socket>(&args[0])?.problem();
    Ok(problem.map_or(Value::None, Value::text))
}

pub fn close(args: &[Value]) -> Result<Value, String> {
    port::<Socket>(&args[0])?.close();
    Ok(Value::None)
}
