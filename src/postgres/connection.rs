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
        let mut config = Config::read(url, ["postgres", "postgresql"], 5432)?;
        if config.database.is_empty() {
            config.database.clone_from(&config.user);
        }
        Ok(config)
    }

    pub fn read(url: &str, schemes: [&str; 2], port: u16) -> Result<Config, String> {
        let wanted = schemes[0];
        let (scheme, rest) = url.split_once("://").ok_or_else(|| {
            format!("the database URL has no scheme; it should start with {wanted}://")
        })?;
        if !schemes.contains(&scheme) {
            return Err(format!(
                "a database URL should start with {wanted}://, got '{scheme}'"
            ));
        }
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
        let (host, given) = host_port(address);
        if host.is_empty() {
            return Err("the database URL has no host".to_string());
        }
        let port = port_or(given, port)?;
        let mut config = Config {
            host: host.to_string(),
            port,
            database: decode(database),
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
    pub socket: Option<TcpStream>,
    pub broken: bool,
    pub status: u8,
}

impl Connection {
    pub fn open(config: &Config) -> Result<Connection, String> {
        let place = config.place();
        let unreachable =
            |error: std::io::Error| format!("cannot reach the database at {place}: {error}");
        let mut tcp = dial(&config.host, config.port, unreachable)?;
        let socket = tcp.try_clone().map_err(unreachable)?;
        let stream: Box<dyn Duplex> = if config.tls {
            tcp.write_all(&messages::SSL_REQUEST).map_err(unreachable)?;
            let mut answer = [0u8; 1];
            tcp.read_exact(&mut answer).map_err(unreachable)?;
            if answer[0] != b'S' {
                return Err(format!(
                    "the database at {place} does not accept TLS; add sslmode=disable to the URL to connect without it"
                ));
            }
            Box::new(secure(tcp, &config.host, config.root.clone(), |error| {
                format!("cannot start TLS with the database at {place}: {error}")
            })?)
        } else {
            Box::new(tcp)
        };
        use ring::rand::SecureRandom;
        let mut random = [0u8; 18];
        ring::rand::SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| "cannot make a random nonce to sign in with".to_string())?;
        let mut connection = Connection::over(stream, config, &crate::encoding::base64(&random))?;
        connection.socket = Some(socket);
        Ok(connection)
    }

    pub fn over(
        stream: Box<dyn Duplex>,
        config: &Config,
        nonce: &str,
    ) -> Result<Connection, String> {
        let mut connection = Connection {
            stream: BufReader::new(stream),
            socket: None,
            broken: false,
            status: b'I',
        };
        connection.send(&messages::startup(&config.user, &config.database))?;
        connection.authenticate(config, nonce)?;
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

    fn authenticate(&mut self, config: &Config, nonce: &str) -> Result<(), String> {
        const ONLY: &str = "khipu signs in only with SCRAM-SHA-256";
        let mechanisms = match self.receive()? {
            Backend::Authentication(10, data) => data,
            Backend::Error(message) => return Err(message),
            Backend::Authentication(0, _) => {
                return Err(format!(
                    "the server let khipu in without a password; {ONLY}"
                ));
            }
            Backend::Authentication(3, _) => {
                return Err(format!(
                    "the server asked for the password in clear text; {ONLY}"
                ));
            }
            Backend::Authentication(5, _) => {
                return Err(format!(
                    "the server asked for an MD5 password; set password_encryption to scram-sha-256 and set the password again, since {ONLY}"
                ));
            }
            Backend::Authentication(code, _) => {
                return Err(format!(
                    "the server asked for authentication method {code}, but {ONLY}"
                ));
            }
            _ => return Err("the server did not start authentication".to_string()),
        };
        if !mechanisms
            .split(|byte| *byte == 0)
            .any(|name| name == b"SCRAM-SHA-256")
        {
            let offered = String::from_utf8_lossy(&mechanisms).replace('\0', " ");
            return Err(format!("the server offered {}, but {ONLY}", offered.trim()));
        }
        let first = format!("n=,r={nonce}");
        self.send(&messages::sasl_initial(
            "SCRAM-SHA-256",
            format!("n,,{first}").as_bytes(),
        ))?;
        let server_first = self.sasl(11)?;
        let (last, signature) = scram(&config.password, &first, &server_first)?;
        self.send(&messages::sasl_response(last.as_bytes()))?;
        let server_last = self.sasl(12)?;
        if server_last != format!("v={}", crate::encoding::base64(&signature)) {
            return Err(
                "the server's SCRAM signature does not match, so it may not be the server it claims to be"
                    .to_string(),
            );
        }
        match self.receive()? {
            Backend::Authentication(0, _) => Ok(()),
            Backend::Error(message) => Err(message),
            _ => Err("the server did not finish authentication".to_string()),
        }
    }

    fn sasl(&mut self, step: u32) -> Result<String, String> {
        match self.receive()? {
            Backend::Authentication(code, data) if code == step => {
                Ok(String::from_utf8_lossy(&data).into_owned())
            }
            Backend::Error(message) => Err(message),
            _ => Err("the server broke off the SCRAM exchange".to_string()),
        }
    }

    pub fn run(&mut self, sql: &str, params: &[Option<String>]) -> Result<Outcome, String> {
        self.send(&messages::extended(sql, params))?;
        self.outcome(true)
    }

    pub fn script(&mut self, sql: &str) -> Result<(), String> {
        self.send(&messages::query(sql))?;
        self.outcome(false).map(|_| ())
    }

    fn outcome(&mut self, extended: bool) -> Result<Outcome, String> {
        let mut outcome = Outcome {
            columns: Vec::new(),
            rows: Vec::new(),
            tag: String::new(),
        };
        let mut failure = None;
        loop {
            let received = match self.receive() {
                Ok(received) => received,
                Err(lost) => return Err(failure.unwrap_or(lost)),
            };
            match received {
                Backend::RowDescription(columns) => outcome.columns = columns,
                Backend::DataRow(row) if extended => outcome.rows.push(row),
                Backend::CopyIn => {
                    self.send(&messages::refuse_copy())?;
                    if extended {
                        self.send(&messages::sync())?;
                    }
                }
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

pub fn host_port(address: &str) -> (&str, Option<&str>) {
    match address.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']').unwrap_or((v6, ""));
            (host, after.strip_prefix(':'))
        }
        None => match address.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (address, None),
        },
    }
}

pub fn port_or(port: Option<&str>, default: u16) -> Result<u16, String> {
    match port {
        None => Ok(default),
        Some(text) => match text.parse::<u16>() {
            Ok(port) if port > 0 => Ok(port),
            _ => Err(format!(
                "'port' should be a number from 1 to 65535, got '{text}'"
            )),
        },
    }
}

pub fn dial(
    host: &str,
    port: u16,
    unreachable: impl Fn(std::io::Error) -> String,
) -> Result<TcpStream, String> {
    let mut failure = std::io::Error::other("no address found");
    for address in (host, port).to_socket_addrs().map_err(&unreachable)? {
        match TcpStream::connect_timeout(&address, Duration::from_secs(10)) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(error) => failure = error,
        }
    }
    Err(unreachable(failure))
}

pub fn secure(
    mut tcp: TcpStream,
    host: &str,
    root: Option<String>,
    failed: impl Fn(std::io::Error) -> String,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, TcpStream>, String> {
    let mut tls = crate::http::tls::client_tls(host, root)?;
    while tls.is_handshaking() {
        tls.complete_io(&mut tcp).map_err(&failed)?;
    }
    Ok(rustls::StreamOwned::new(tls, tcp))
}

pub fn affected(tag: &str) -> f64 {
    tag.rsplit(' ')
        .next()
        .and_then(|count| count.parse().ok())
        .unwrap_or(0.0)
}

pub fn scram(password: &str, first: &str, server_first: &str) -> Result<(String, Vec<u8>), String> {
    use ring::{digest, hmac, pbkdf2};
    let malformed = || format!("the server sent a malformed SCRAM message '{server_first}'");
    let field = |key: &str| {
        server_first
            .split(',')
            .find_map(|part| part.strip_prefix(key))
            .ok_or_else(malformed)
    };
    let nonce = field("r=")?;
    let salt = crate::encoding::base64_decode(field("s=")?).ok_or_else(malformed)?;
    let rounds = field("i=")?
        .parse::<u32>()
        .ok()
        .and_then(std::num::NonZeroU32::new)
        .ok_or_else(malformed)?;
    let ours = first.split("r=").nth(1).unwrap_or_default();
    if !nonce.starts_with(ours) || nonce.len() == ours.len() {
        return Err("the server's SCRAM nonce does not extend ours".to_string());
    }
    let mut salted = [0u8; 32];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        &salt,
        password.as_bytes(),
        &mut salted,
    );
    let salted = hmac::Key::new(hmac::HMAC_SHA256, &salted);
    let client_key = hmac::sign(&salted, b"Client Key");
    let stored = digest::digest(&digest::SHA256, client_key.as_ref());
    let without_proof = format!("c=biws,r={nonce}");
    let message = format!("{first},{server_first},{without_proof}");
    let signature = hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, stored.as_ref()),
        message.as_bytes(),
    );
    let proof: Vec<u8> = client_key
        .as_ref()
        .iter()
        .zip(signature.as_ref())
        .map(|(a, b)| a ^ b)
        .collect();
    let server_key = hmac::sign(&salted, b"Server Key");
    let server_signature = hmac::sign(
        &hmac::Key::new(hmac::HMAC_SHA256, server_key.as_ref()),
        message.as_bytes(),
    );
    Ok((
        format!("{without_proof},p={}", crate::encoding::base64(&proof)),
        server_signature.as_ref().to_vec(),
    ))
}
