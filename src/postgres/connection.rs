use std::io::{BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use super::messages::{self, Backend, Column};

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub database: String,
    pub tls: bool,
    pub root: Option<String>,
}

impl Config {
    pub fn parse(url: &str) -> Result<Config, String> {
        let Some(rest) = url
            .strip_prefix("postgres://")
            .or_else(|| url.strip_prefix("postgresql://"))
        else {
            let scheme = url.split("://").next().unwrap_or(url);
            return Err(format!(
                "a database URL should start with postgres://, got '{scheme}'"
            ));
        };
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let Some((userinfo, rest)) = rest.rsplit_once('@') else {
            return Err("the database URL has no user name".to_string());
        };
        let decode = |text: &str| crate::encoding::percent_decode(&text.replace('+', "%2B"));
        let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
        let (user, password) = (decode(user), decode(password));
        if user.is_empty() {
            return Err("the database URL has no user name".to_string());
        }
        let (address, database) = rest.split_once('/').unwrap_or((rest, ""));
        let (host, port) = match address.strip_prefix('[') {
            Some(v6) => {
                let (host, after) = v6.split_once(']').unwrap_or((v6, ""));
                (host, after.strip_prefix(':'))
            }
            None => match address.rsplit_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (address, None),
            },
        };
        if host.is_empty() {
            return Err("the database URL has no host".to_string());
        }
        let port = match port {
            None => 5432,
            Some(text) => match text.parse::<u16>() {
                Ok(port) if port > 0 => port,
                _ => {
                    return Err(format!(
                        "'port' should be a number from 1 to 65535, got '{text}'"
                    ));
                }
            },
        };
        let mut config = Config {
            host: host.to_string(),
            port,
            database: if database.is_empty() {
                user.clone()
            } else {
                decode(database)
            },
            user,
            password,
            tls: true,
            root: None,
        };
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let value = decode(value);
            match key {
                "sslmode" => {
                    config.tls = match value.as_str() {
                        "disable" => false,
                        "require" => true,
                        other => {
                            return Err(format!(
                                "'sslmode' should be disable or require, got '{other}'"
                            ));
                        }
                    }
                }
                "sslrootcert" => config.root = Some(value),
                other => {
                    return Err(format!(
                        "the database URL has a parameter '{other}' that khipu does not know; it knows sslmode and sslrootcert"
                    ));
                }
            }
        }
        Ok(config)
    }

    pub fn place(&self) -> String {
        format!("{}:{}/{}", self.host, self.port, self.database)
    }
}

pub trait Duplex: Read + Write + Send {}
impl<T: Read + Write + Send> Duplex for T {}

pub struct Outcome {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Option<Vec<u8>>>>,
    pub tag: String,
}

pub struct Connection {
    stream: BufReader<Box<dyn Duplex>>,
    pub broken: bool,
    pub status: u8,
}

impl Connection {
    pub fn open(config: &Config) -> Result<Connection, String> {
        let place = config.place();
        let unreachable =
            |error: std::io::Error| format!("cannot reach the database at {place}: {error}");
        let address = (config.host.as_str(), config.port)
            .to_socket_addrs()
            .map_err(unreachable)?
            .next()
            .ok_or_else(|| format!("cannot reach the database at {place}: no address found"))?;
        let mut tcp =
            TcpStream::connect_timeout(&address, Duration::from_secs(10)).map_err(unreachable)?;
        let _ = tcp.set_nodelay(true);
        let stream: Box<dyn Duplex> = if config.tls {
            tcp.write_all(&messages::SSL_REQUEST).map_err(unreachable)?;
            let mut answer = [0u8; 1];
            tcp.read_exact(&mut answer).map_err(unreachable)?;
            if answer[0] != b'S' {
                return Err(format!(
                    "the database at {place} does not accept TLS; add sslmode=disable to the URL to connect without it"
                ));
            }
            let tls = crate::http::tls::client_tls(&config.host, config.root.clone())?;
            Box::new(rustls::StreamOwned::new(tls, tcp))
        } else {
            Box::new(tcp)
        };
        Connection::over(stream, config)
    }

    pub fn over(stream: Box<dyn Duplex>, config: &Config) -> Result<Connection, String> {
        let mut connection = Connection {
            stream: BufReader::new(stream),
            broken: false,
            status: b'I',
        };
        connection.send(&messages::startup(&config.user, &config.database))?;
        connection.authenticate(config)?;
        loop {
            match connection.receive()? {
                Backend::Ready(status) => {
                    connection.status = status;
                    return Ok(connection);
                }
                Backend::Error(message) => return Err(message),
                _ => {}
            }
        }
    }

    fn authenticate(&mut self, config: &Config) -> Result<(), String> {
        let _ = config;
        match self.receive()? {
            Backend::Authentication(0, _) => Ok(()),
            Backend::Error(message) => Err(message),
            Backend::Authentication(code, _) => Err(format!(
                "the server asked for authentication method {code}, but khipu signs in only with SCRAM-SHA-256"
            )),
            _ => Err("the server did not start authentication".to_string()),
        }
    }

    pub fn run(&mut self, sql: &str, params: &[Option<String>]) -> Result<Outcome, String> {
        self.send(&messages::extended(sql, params))?;
        let mut outcome = Outcome {
            columns: Vec::new(),
            rows: Vec::new(),
            tag: String::new(),
        };
        let mut failure = None;
        loop {
            match self.receive()? {
                Backend::RowDescription(columns) => outcome.columns = columns,
                Backend::DataRow(row) => outcome.rows.push(row),
                Backend::CommandComplete(tag) => outcome.tag = tag,
                Backend::Error(message) => failure = Some(message),
                Backend::Ready(status) => {
                    self.status = status;
                    return failure.map_or(Ok(outcome), Err);
                }
                _ => {}
            }
        }
    }

    pub fn close(mut self) {
        let _ = self.send(&messages::terminate());
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stream = self.stream.get_mut();
        let sent = stream.write_all(bytes).and_then(|()| stream.flush());
        sent.map_err(|error| self.lost(&error))
    }

    fn receive(&mut self) -> Result<Backend, String> {
        messages::read(&mut self.stream).map_err(|error| self.lost(&error))
    }

    fn lost(&mut self, error: &std::io::Error) -> String {
        self.broken = true;
        format!("lost the connection to the database: {error}")
    }
}

pub fn affected(tag: &str) -> f64 {
    tag.rsplit(' ')
        .next()
        .and_then(|count| count.parse().ok())
        .unwrap_or(0.0)
}
