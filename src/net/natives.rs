use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::{Arc, Once};
use std::time::Duration;

use super::listener::{Door, Listener};
use super::socket::Socket;
use super::udp::Udp;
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

pub fn connect_unix(args: &[Value]) -> Result<Value, String> {
    let path = expect_text(&args[0], "Net.connect_unix")?;
    crate::allow::file(path)?;
    let unreachable = |error: std::io::Error| format!("cannot reach {path}: {error}");
    let wire = UnixStream::connect(path).map_err(unreachable)?;
    let wire = TcpStream::from(OwnedFd::from(wire));
    let socket = Socket::new(wire, path.to_string(), None, None).map_err(unreachable)?;
    Ok(sealed(socket))
}

fn addresses(host: &str) -> Vec<IpAddr> {
    let mut found = Vec::new();
    for address in (host, 0).to_socket_addrs().into_iter().flatten() {
        if !found.contains(&address.ip()) {
            found.push(address.ip());
        }
    }
    found
}

pub fn resolve(args: &[Value]) -> Result<Value, String> {
    let host = expect_text(&args[0], "Net.resolve")?.to_string();
    crate::allow::host(&host)?;
    let found = aside(move || addresses(&host))?;
    Ok(Value::list(
        found
            .iter()
            .map(|address| Value::text(address.to_string()))
            .collect(),
    ))
}

pub fn udp(args: &[Value]) -> Result<Value, String> {
    let port = port_of(&args[0], "Net.udp", 0.0)?;
    if port != 0 {
        crate::allow::serve(port)?;
    }
    let udp = Udp::new(port).map_err(|error| format!("cannot listen on port {port}: {error}"))?;
    if port != 0 {
        stop_on_interrupt();
    }
    let port = Value::Number(f64::from(udp.port()));
    Ok(Value::list(vec![sealed(udp), port]))
}

pub fn send_to(args: &[Value]) -> Result<Value, String> {
    let host = expect_text(&args[1], "send_to")?.to_string();
    let port = port_of(&args[2], "send_to", 1.0)?;
    let bytes = data(&args[3])?;
    crate::allow::net(&host, port)?;
    let found = match host.parse::<IpAddr>() {
        Ok(address) => vec![address],
        Err(_) => aside(move || addresses(&host))?,
    };
    let Some(address) = found.into_iter().find(IpAddr::is_ipv4) else {
        return Ok(Value::Bool(false));
    };
    let sent = self::port::<Udp>(&args[0])?.send(bytes, SocketAddr::new(address, port))?;
    Ok(Value::Bool(sent))
}

pub fn receive_from(args: &[Value]) -> Result<Value, String> {
    let found = port::<Udp>(&args[0])?.receive()?;
    Ok(found.map_or(Value::None, |(data, from)| {
        Value::list(vec![
            Value::Bytes(Rc::new(data)),
            Value::text(from.ip().to_string()),
            Value::Number(f64::from(from.port())),
        ])
    }))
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
    match channel(&args[0])?.port::<Udp>() {
        Some(udp) => udp.set_limit(limit),
        None => port::<Socket>(&args[0])?.set_limit(limit),
    }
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
    let channel = channel(&args[0])?;
    if let Some(socket) = channel.port::<Socket>() {
        socket.close();
    } else if let Some(udp) = channel.port::<Udp>() {
        udp.close();
    } else {
        port::<Listener>(&args[0])?.close();
    }
    Ok(Value::None)
}

fn stop_on_interrupt() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let flag = crate::http::shutdown_flag();
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            let _ = signal_hook::flag::register_conditional_shutdown(
                signal,
                128 + signal,
                Arc::clone(&flag),
            );
            let _ = signal_hook::flag::register(signal, Arc::clone(&flag));
        }
    });
}

pub fn listen(args: &[Value]) -> Result<Value, String> {
    let port = port_of(&args[0], "Net.listen", 0.0)?;
    let tls = match &args[1..] {
        [Value::Str(cert), Value::Str(key)] => Some(crate::http::tls::server_tls(cert, key)?),
        _ => None,
    };
    crate::allow::serve(port)?;
    let failed = |error: std::io::Error| format!("cannot listen on port {port}: {error}");
    let door = TcpListener::bind(("127.0.0.1", port))
        .or_else(|error| {
            if crate::http::skipped() {
                TcpListener::bind(("127.0.0.1", 0))
            } else {
                Err(error)
            }
        })
        .map_err(failed)?;
    let listener = Listener::new(Door::Tcp(door), tls).map_err(failed)?;
    stop_on_interrupt();
    let port = if port == 0 { listener.port() } else { port };
    Ok(Value::list(vec![
        sealed(listener),
        Value::Number(f64::from(port)),
    ]))
}

pub fn listen_unix(args: &[Value]) -> Result<Value, String> {
    let path = expect_text(&args[0], "Net.listen_unix")?;
    crate::allow::file(path)?;
    let listener = Door::unix(path)
        .and_then(|door| Listener::new(door, None))
        .map_err(|error| format!("cannot listen on {path}: {error}"))?;
    stop_on_interrupt();
    Ok(sealed(listener))
}

pub fn accept(args: &[Value]) -> Result<Value, String> {
    Ok(match port::<Listener>(&args[0])?.accept()? {
        Some((socket, peer)) => Value::list(vec![sealed(socket), Value::text(peer)]),
        None => Value::None,
    })
}

pub fn serves(args: &[Value]) -> Result<Value, String> {
    let listener = port::<Listener>(&args[0])?;
    if crate::http::skipped() {
        eprintln!(
            "not serving on port {}: khipu test does not start servers",
            args[1]
        );
        listener.close();
        return Ok(Value::Bool(false));
    }
    Ok(Value::Bool(true))
}

pub fn handle(args: &[Value]) -> Result<Value, String> {
    let [handler, connection, socket, listener] = args else {
        return Err("internal error: a handler needs a connection".to_string());
    };
    let (socket, listener) = (Arc::clone(channel(socket)?), Arc::clone(channel(listener)?));
    if let Some(listener) = listener.port::<Listener>() {
        listener.handling();
    }
    let done = Box::new(move |_| {
        if let Some(socket) = socket.port::<Socket>() {
            socket.close();
        }
        if let Some(listener) = listener.port::<Listener>() {
            listener.handled();
        }
    });
    crate::record::ordered("net_handle#", |recorded| {
        let task = crate::task::numbered(recorded);
        crate::task::spawn_with(task, &[handler.clone(), connection.clone()], done);
        (Ok(Value::None), task.into())
    })
}

pub fn finish(args: &[Value]) -> Result<Value, String> {
    port::<Listener>(&args[0])?.finish()?;
    Ok(Value::None)
}
