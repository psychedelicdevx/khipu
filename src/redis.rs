use std::io::{BufRead, BufReader, Read, Write};
use std::rc::Rc;

use crate::postgres::connection::{Duplex, dial, host_port, port_or, secure};
use crate::value::{Fields, Value};

pub const MAX: usize = 512 * 1024 * 1024;

const LINE: u64 = 1024 * 1024;

const DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: Option<u32>,
    pub tls: bool,
    pub root: Option<String>,
}

impl Config {
    pub fn parse(url: &str) -> Result<Config, String> {
        let (tls, rest) = match (url.strip_prefix("rediss://"), url.strip_prefix("redis://")) {
            (Some(rest), _) => (true, rest),
            (None, Some(rest)) => (false, rest),
            (None, None) => {
                return Err(match url.split_once("://") {
                    Some((scheme, _)) => format!(
                        "a Redis URL should start with redis:// or rediss://, got '{scheme}'"
                    ),
                    None => {
                        "the Redis URL has no scheme; it should start with redis:// or rediss://"
                            .to_string()
                    }
                });
            }
        };
        let (userinfo, rest) = rest.rsplit_once('@').unwrap_or(("", rest));
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let decode = |text: &str| crate::encoding::percent_decode(&text.replace('+', "%2B"));
        let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
        let (address, database) = rest.split_once('/').unwrap_or((rest, ""));
        let (host, port) = host_port(address);
        if host.is_empty() {
            return Err("the Redis URL has no host".to_string());
        }
        let port = port_or(port, 6379)?;
        let database = match database {
            "" => None,
            text => Some(
                text.parse::<u32>()
                    .map_err(|_| format!("'database' should be a whole number, got '{text}'"))?,
            ),
        };
        let mut root = None;
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            match pair.split_once('=').unwrap_or((pair, "")) {
                ("sslrootcert", value) => root = Some(decode(value)),
                (other, _) => {
                    return Err(format!(
                        "the Redis URL has a parameter '{other}' that khipu does not know; it knows sslrootcert"
                    ));
                }
            }
        }
        Ok(Config {
            host: host.to_string(),
            port,
            user: decode(user),
            password: decode(password),
            database,
            tls,
            root,
        })
    }

    pub fn place(&self) -> String {
        format!("{}:{}/{}", self.host, self.port, self.database.unwrap_or(0))
    }
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    Status(String),
    Error(String),
    Integer(i64),
    Bulk(Option<Vec<u8>>),
    Array(Option<Vec<Reply>>),
}

pub fn encode(args: &[Vec<u8>]) -> Vec<u8> {
    let mut out = format!("*{}\r\n", args.len()).into_bytes();
    for arg in args {
        out.extend(format!("${}\r\n", arg.len()).as_bytes());
        out.extend(arg);
        out.extend(b"\r\n");
    }
    out
}

pub fn read(stream: &mut impl BufRead, depth: usize) -> std::io::Result<Reply> {
    let mut line = Vec::new();
    stream.take(LINE).read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "the server closed the connection",
        ));
    }
    if line.len() < 3 || !line.ends_with(b"\r\n") {
        return Err(std::io::Error::other(
            "the server sent a reply that breaks off or has no end",
        ));
    }
    let text = String::from_utf8_lossy(&line[1..line.len() - 2]).into_owned();
    let malformed = || {
        std::io::Error::other(format!(
            "the server sent a malformed reply '{}'",
            text.trim()
        ))
    };
    match line[0] {
        b'+' => Ok(Reply::Status(text)),
        b'-' => Ok(Reply::Error(text)),
        b':' => text.parse().map(Reply::Integer).map_err(|_| malformed()),
        b'$' => match length(&text).ok_or_else(malformed)?? {
            None => Ok(Reply::Bulk(None)),
            Some(len) => {
                let mut body = Vec::new();
                stream.take(len as u64 + 2).read_to_end(&mut body)?;
                if body.len() < len + 2 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "the server closed the connection in the middle of a reply",
                    ));
                }
                if !body.ends_with(b"\r\n") {
                    return Err(malformed());
                }
                body.truncate(len);
                Ok(Reply::Bulk(Some(body)))
            }
        },
        b'*' => match length(&text).ok_or_else(malformed)?? {
            None => Ok(Reply::Array(None)),
            Some(_) if depth >= DEPTH => Err(std::io::Error::other(format!(
                "the server sent arrays nested more than {DEPTH} deep"
            ))),
            Some(count) => (0..count)
                .map(|_| read(stream, depth + 1))
                .collect::<std::io::Result<_>>()
                .map(|items| Reply::Array(Some(items))),
        },
        _ => Err(malformed()),
    }
}

fn length(text: &str) -> Option<std::io::Result<Option<usize>>> {
    match text.parse::<i64>().ok()? {
        -1 => Some(Ok(None)),
        len if (0..=MAX as i64).contains(&len) => Some(Ok(Some(len as usize))),
        len if len > MAX as i64 => Some(Err(std::io::Error::other(format!(
            "the server sent a length of {len}, more than the {MAX} khipu accepts"
        )))),
        _ => None,
    }
}

pub fn failed(text: &str) -> String {
    let text = text.trim();
    match text.split_once(' ') {
        Some((code, message)) if code.bytes().all(|byte| byte.is_ascii_uppercase()) => {
            format!("redis error {code}: {message}")
        }
        _ => format!("redis error: {text}"),
    }
}

pub struct Connection {
    stream: BufReader<Box<dyn Duplex>>,
    pub broken: bool,
}

impl Connection {
    pub fn open(config: &Config) -> Result<Connection, String> {
        let place = config.place();
        let tcp = dial(&config.host, config.port, |error| {
            format!("cannot reach Redis at {place}: {error}")
        })?;
        let stream: Box<dyn Duplex> = if config.tls {
            Box::new(secure(tcp, &config.host, config.root.clone(), |error| {
                format!("cannot start TLS with Redis at {place}: {error}")
            })?)
        } else {
            Box::new(tcp)
        };
        Connection::over(stream, config)
    }

    pub fn over(stream: Box<dyn Duplex>, config: &Config) -> Result<Connection, String> {
        let mut connection = Connection {
            stream: BufReader::new(stream),
            broken: false,
        };
        if !config.password.is_empty() {
            let mut auth = vec![b"AUTH".to_vec()];
            if !config.user.is_empty() {
                auth.push(config.user.clone().into_bytes());
            }
            auth.push(config.password.clone().into_bytes());
            connection.call(&auth)?;
        }
        if let Some(database) = config.database {
            connection.call(&[b"SELECT".to_vec(), database.to_string().into_bytes()])?;
        }
        Ok(connection)
    }

    pub fn call(&mut self, args: &[Vec<u8>]) -> Result<Reply, String> {
        self.send(args)?;
        match self.receive()? {
            Reply::Error(text) => Err(failed(&text)),
            reply => Ok(reply),
        }
    }

    fn send(&mut self, args: &[Vec<u8>]) -> Result<(), String> {
        let stream = self.stream.get_mut();
        let sent = stream
            .write_all(&encode(args))
            .and_then(|()| stream.flush());
        sent.map_err(|error| self.lost(&error))
    }

    fn receive(&mut self) -> Result<Reply, String> {
        read(&mut self.stream, 0).map_err(|error| self.lost(&error))
    }

    fn lost(&mut self, error: &std::io::Error) -> String {
        self.broken = true;
        format!("lost the connection to Redis: {error}")
    }
}

pub fn arguments(name: &str, args: &Value, list: &str) -> Result<Vec<Vec<u8>>, String> {
    let mut out: Vec<Vec<u8>> = name
        .split_whitespace()
        .map(|word| word.as_bytes().to_vec())
        .collect();
    if out.is_empty() {
        return Err("'name' should be a Redis command, got ''".to_string());
    }
    let mut add = |value: &Value, label: &str| -> Result<(), String> {
        out.push(match value {
            Value::Str(text) => text.as_bytes().to_vec(),
            Value::Number(_) => value.to_string().into_bytes(),
            Value::Bytes(bytes) => bytes.to_vec(),
            other => {
                return Err(format!(
                    "'{label}' should be a string or a number, got {}",
                    other.type_name()
                ));
            }
        });
        Ok(())
    };
    match args {
        Value::Record(fields) => {
            for (label, value) in fields.borrow().iter() {
                add(value, label)?;
            }
        }
        Value::List(items) => {
            for (index, value) in items.borrow().iter().enumerate() {
                add(&value, &format!("{list}[{index}]"))?;
            }
        }
        other => {
            return Err(format!(
                "'{list}' should be a list, got {}",
                other.type_name()
            ));
        }
    }
    Ok(out)
}

fn text_or_bytes(bytes: Vec<u8>) -> Value {
    match String::from_utf8(bytes) {
        Ok(text) => Value::Str(Rc::new(text)),
        Err(error) => Value::Bytes(Rc::new(error.into_bytes())),
    }
}

pub fn value(reply: Reply) -> Result<Value, String> {
    Ok(match reply {
        Reply::Status(text) => Value::Str(Rc::new(text)),
        Reply::Error(text) => return Err(failed(&text)),
        Reply::Integer(n) => Value::Number(n as f64),
        Reply::Bulk(None) | Reply::Array(None) => Value::None,
        Reply::Bulk(Some(bytes)) => text_or_bytes(bytes),
        Reply::Array(Some(items)) => Value::list(
            items
                .into_iter()
                .map(value)
                .collect::<Result<Vec<_>, _>>()?,
        ),
    })
}

pub fn record(reply: Reply) -> Result<Value, String> {
    let Value::List(items) = value(reply)? else {
        return Ok(Value::record(Vec::new()));
    };
    let items = items.borrow().to_vec();
    let fields: Fields = items
        .chunks(2)
        .map(|pair| {
            let name = match &pair[0] {
                Value::Bytes(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                other => other.to_string(),
            };
            (
                Rc::from(name.as_str()),
                pair.get(1).cloned().unwrap_or(Value::None),
            )
        })
        .collect();
    Ok(Value::record(fields))
}

#[cfg(test)]
mod tests;
