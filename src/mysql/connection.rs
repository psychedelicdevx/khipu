use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::TcpStream;

use super::messages::{self as wire, Column, Cursor, Done};
use super::types;
use crate::postgres::connection::{Config, Duplex, dial, secure};
use crate::value::Value;

const KEPT_STATEMENTS: usize = 64;
const LONGEST_KEPT: usize = 16 * 1024;

pub fn parse(url: &str) -> Result<Config, String> {
    Config::read(url, ["mysql", "mariadb"], 3306)
}

pub struct Outcome {
    pub rows: Vec<Value>,
    pub count: f64,
}

type Decode = fn(&[Column], &[u8]) -> Result<Value, String>;

struct Statement {
    id: u32,
    order: Vec<usize>,
}

pub struct Connection {
    stream: BufReader<Box<dyn Duplex>>,
    pub socket: Option<TcpStream>,
    sequence: u8,
    statements: HashMap<String, Statement>,
    in_transaction: bool,
    unsure: bool,
    pub broken: bool,
    pub status: u16,
}

impl Connection {
    pub fn open(config: &Config) -> Result<Connection, String> {
        let place = config.place();
        let unreachable =
            |error: std::io::Error| format!("cannot reach the database at {place}: {error}");
        let mut tcp = dial(&config.host, config.port, unreachable)?;
        let socket = tcp.try_clone().map_err(unreachable)?;
        let mut sequence = 0;
        let hello = wire::read(&mut tcp, &mut sequence).map_err(unreachable)?;
        let hello = wire::greeting(&hello)?;
        let stream: Box<dyn Duplex> = if config.tls {
            if hello.can & wire::TLS == 0 {
                return Err(format!(
                    "the database at {place} does not accept TLS; add sslmode=disable to the URL to connect without it"
                ));
            }
            let ask = wire::packets(&wire::ask_for_tls(&config.database), &mut sequence);
            tcp.write_all(&ask).map_err(unreachable)?;
            Box::new(secure(tcp, &config.host, config.root.clone(), |error| {
                format!("cannot start TLS with the database at {place}: {error}")
            })?)
        } else {
            Box::new(tcp)
        };
        let mut connection = Connection::over(stream, config, &hello, sequence)?;
        connection.socket = Some(socket);
        Ok(connection)
    }

    pub fn over(
        stream: Box<dyn Duplex>,
        config: &Config,
        hello: &wire::Greeting,
        sequence: u8,
    ) -> Result<Connection, String> {
        let mut connection = Connection {
            stream: BufReader::new(stream),
            socket: None,
            sequence,
            statements: HashMap::new(),
            in_transaction: false,
            unsure: false,
            broken: false,
            status: 0,
        };
        let known = [NATIVE, CACHING].into_iter().find(|p| *p == hello.plugin);
        let plugin = known.unwrap_or(CACHING);
        let answer = scramble(plugin, &config.password, &hello.nonce)?;
        connection.send(&wire::sign_in(
            &config.user,
            &config.database,
            config.tls,
            &answer,
            plugin,
        ))?;
        connection.finish_sign_in(config, hello.nonce.clone())?;
        connection.simple("set names utf8mb4")?;
        Ok(connection)
    }

    fn finish_sign_in(&mut self, config: &Config, mut nonce: Vec<u8>) -> Result<(), String> {
        const LONGEST: usize = 8;
        for _ in 0..LONGEST {
            let body = self.receive()?;
            match body.first() {
                Some(0x00) => return Ok(()),
                Some(0xff) => return Err(wire::failure(&body)),
                Some(0xfe) => {
                    let mut at = Cursor::new(&body[1..]);
                    let plugin = at.text().unwrap_or_default();
                    nonce = at.rest().to_vec();
                    nonce.truncate(20);
                    let answer = scramble(&plugin, &config.password, &nonce)?;
                    self.send(&answer)?;
                }
                Some(0x01) if body.get(1) == Some(&0x03) => {}
                Some(0x01) if body.get(1) == Some(&0x04) => {
                    let mut password = config.password.clone().into_bytes();
                    password.push(0);
                    if config.tls {
                        self.send(&password)?;
                    } else {
                        self.send(&[0x02])?;
                        let key = self.receive()?;
                        if key.first() == Some(&0xff) {
                            return Err(wire::failure(&key));
                        }
                        let pem = String::from_utf8_lossy(key.get(1..).unwrap_or_default());
                        self.send(&encrypt(password, &nonce, &pem)?)?;
                    }
                }
                _ => break,
            }
        }
        Err("the server did not finish authentication".to_string())
    }

    pub fn run(&mut self, sql: &str, params: &[Value]) -> Result<Outcome, String> {
        self.still_open()?;
        let statement = match self.prepare(sql) {
            Err(error) if params.is_empty() && error.starts_with(NOT_PREPARED) => {
                self.still_open()?;
                return self.simple(sql);
            }
            statement => statement?,
        };
        let result = self.execute(&statement, params, 0);
        self.keep(sql, statement)?;
        result
    }

    pub fn simple(&mut self, sql: &str) -> Result<Outcome, String> {
        let mut body = vec![wire::QUERY];
        body.extend(sql.as_bytes());
        self.command(&body)?;
        self.results(types::text_row)
    }

    pub fn begin(&mut self) -> Result<(), String> {
        self.simple("start transaction")?;
        self.in_transaction = true;
        Ok(())
    }

    pub fn finish(&mut self, commit: bool) -> Result<(), String> {
        if commit {
            let open = self.still_open();
            self.in_transaction = false;
            open?;
        }
        self.in_transaction = false;
        self.simple(if commit { "commit" } else { "rollback" })?;
        Ok(())
    }

    pub fn reusable(&mut self) -> bool {
        self.settle().is_ok() && !self.broken && self.status & wire::IN_TRANSACTION == 0
    }

    fn still_open(&mut self) -> Result<(), String> {
        if !self.in_transaction {
            return Ok(());
        }
        if self.broken {
            return Err(
                "lost the connection to the database earlier in this transaction".to_string(),
            );
        }
        self.settle()?;
        if self.status & wire::IN_TRANSACTION == 0 {
            return Err(ENDED.to_string());
        }
        Ok(())
    }

    fn settle(&mut self) -> Result<(), String> {
        if !self.unsure || self.broken {
            return Ok(());
        }
        self.command(&[wire::PING])?;
        let answer = self.receive()?;
        if answer.first() != Some(&0x00) {
            return Err(self.stray());
        }
        self.done(&answer).map(|_| ())
    }

    pub fn close(mut self) {
        let _ = self.command(&[wire::QUIT]);
    }

    fn prepare(&mut self, sql: &str) -> Result<Statement, String> {
        if let Some(kept) = self.statements.remove(sql) {
            return Ok(kept);
        }
        let backslash = self.status & wire::NO_BACKSLASH == 0;
        let (text, order) = types::translate(sql, backslash)?;
        let mut body = vec![wire::PREPARE];
        body.extend(text.as_bytes());
        self.command(&body)?;
        let answer = self.answer()?;
        let mut at = Cursor::new(answer.get(1..).unwrap_or_default());
        let head = (|| Some((at.u32()?, at.u16()?, at.u16()?)))();
        let (id, columns, places) = head.ok_or_else(|| self.stray())?;
        for count in [places, columns] {
            for _ in 0..count {
                self.receive()?;
            }
            if count > 0 {
                self.receive()?;
            }
        }
        if usize::from(places) != order.len() {
            self.forget(id)?;
            return Err(format!(
                "the query has {places} parameters for the server and {} written $1, $2 and so on",
                order.len()
            ));
        }
        Ok(Statement { id, order })
    }

    fn keep(&mut self, sql: &str, statement: Statement) -> Result<(), String> {
        if sql.len() > LONGEST_KEPT {
            return self.forget(statement.id);
        }
        if self.statements.len() >= KEPT_STATEMENTS {
            for (_, old) in std::mem::take(&mut self.statements) {
                self.forget(old.id)?;
            }
        }
        self.statements.insert(sql.to_string(), statement);
        Ok(())
    }

    fn forget(&mut self, id: u32) -> Result<(), String> {
        let mut body = vec![wire::CLOSE];
        body.extend(id.to_le_bytes());
        self.command(&body)
    }

    fn execute(
        &mut self,
        statement: &Statement,
        params: &[Value],
        flags: u8,
    ) -> Result<Outcome, String> {
        types::expect(&statement.order, params.len())?;
        let params = types::params(params, &statement.order)?;
        let mut body = vec![wire::EXECUTE];
        body.extend(statement.id.to_le_bytes());
        body.push(flags);
        body.extend(1u32.to_le_bytes());
        if !statement.order.is_empty() {
            body.extend(params.nulls);
            body.push(1);
            body.extend(params.kinds);
            body.extend(params.values);
        }
        self.command(&body)?;
        self.results(types::binary_row)
    }

    fn results(&mut self, decode: Decode) -> Result<Outcome, String> {
        let (first, mut unreadable) = self.result(decode)?;
        while self.status & wire::MORE_RESULTS != 0 {
            unreadable = unreadable.or(self.result(decode)?.1);
        }
        unreadable.map_or(Ok(first), Err)
    }

    fn result(&mut self, decode: Decode) -> Result<(Outcome, Option<String>), String> {
        let answer = self.answer()?;
        if answer.first() == Some(&0x00) {
            let outcome = Outcome {
                rows: Vec::new(),
                count: self.done(&answer)?.affected as f64,
            };
            return Ok((outcome, None));
        }
        let columns = self.columns(&answer)?;
        let mut rows = Vec::new();
        let mut unreadable = None;
        loop {
            let body = self.answer()?;
            if let Some(status) = wire::end_of_rows(&body) {
                self.told(status);
                let count = rows.len() as f64;
                return Ok((Outcome { rows, count }, unreadable));
            }
            if unreadable.is_none() {
                match decode(&columns, &body) {
                    Ok(row) => rows.push(row),
                    Err(error) => unreadable = Some(error),
                }
            }
        }
    }

    pub fn script(&mut self, sql: &str) -> Result<(), (usize, String)> {
        let first = |error| (0, error);
        self.command(&[wire::OPTION, 0, 0]).map_err(first)?;
        self.answer().map_err(first)?;
        let mut body = vec![wire::QUERY];
        body.extend(sql.as_bytes());
        self.command(&body).map_err(first)?;
        let mut ran = 0;
        loop {
            match self.result(|_, _| Ok(Value::None)) {
                Err(error) if error.starts_with(NOTHING_LEFT) => return Ok(()),
                Err(error) => return Err((ran, error)),
                Ok(_) => ran += 1,
            }
            if self.status & wire::MORE_RESULTS == 0 {
                return Ok(());
            }
        }
    }

    fn columns(&mut self, answer: &[u8]) -> Result<Vec<Column>, String> {
        if answer.first() == Some(&0xfb) {
            self.broken = true;
            return Err("the server asked for a local file, which khipu never sends".to_string());
        }
        let count = Cursor::new(answer).length().ok_or_else(|| self.stray())?;
        let mut columns = Vec::new();
        for _ in 0..count {
            let body = self.receive()?;
            columns.push(wire::column(&body).ok_or_else(|| self.stray())?);
        }
        let body = self.receive()?;
        let status = wire::end_of_rows(&body).ok_or_else(|| self.stray())?;
        self.told(status);
        Ok(columns)
    }

    fn done(&mut self, body: &[u8]) -> Result<Done, String> {
        let done = wire::done(body).ok_or_else(|| self.stray())?;
        self.told(done.status);
        Ok(done)
    }

    fn told(&mut self, status: u16) {
        self.status = status;
        self.unsure = false;
    }

    fn answer(&mut self) -> Result<Vec<u8>, String> {
        let body = self.receive()?;
        match body.first() {
            Some(0xff) => Err(self.failed(&body)),
            Some(_) => Ok(body),
            None => Err(self.stray()),
        }
    }

    fn failed(&mut self, body: &[u8]) -> String {
        self.unsure = true;
        wire::failure(body)
    }

    fn stray(&mut self) -> String {
        self.broken = true;
        "the server sent a malformed answer".to_string()
    }

    fn command(&mut self, body: &[u8]) -> Result<(), String> {
        self.sequence = 0;
        self.send(body)
    }

    fn send(&mut self, body: &[u8]) -> Result<(), String> {
        let bytes = wire::packets(body, &mut self.sequence);
        let stream = self.stream.get_mut();
        let sent = stream.write_all(&bytes).and_then(|()| stream.flush());
        sent.map_err(|error| self.lost(&error))
    }

    fn receive(&mut self) -> Result<Vec<u8>, String> {
        wire::read(&mut self.stream, &mut self.sequence).map_err(|error| self.lost(&error))
    }

    fn lost(&mut self, error: &std::io::Error) -> String {
        self.broken = true;
        format!("lost the connection to the database: {error}")
    }
}

const NOTHING_LEFT: &str = "mysql error 1065:";
const NOT_PREPARED: &str = "mysql error 1295:";
const ENDED: &str = "the transaction had already ended: MySQL ends one at some errors, such as a deadlock, and at a statement such as create, alter or drop";

const NATIVE: &str = "mysql_native_password";
const CACHING: &str = "caching_sha2_password";

fn scramble(plugin: &str, password: &str, nonce: &[u8]) -> Result<Vec<u8>, String> {
    use ring::digest::{SHA1_FOR_LEGACY_USE_ONLY, SHA256, digest};
    let password = password.as_bytes();
    let mixed = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a ^ b).collect();
    match plugin {
        NATIVE | CACHING if password.is_empty() => Ok(Vec::new()),
        NATIVE => {
            let hash = |data: &[u8]| digest(&SHA1_FOR_LEGACY_USE_ONLY, data);
            let once = hash(password);
            let twice = hash(once.as_ref());
            let salted = hash(&[nonce, twice.as_ref()].concat());
            Ok(mixed(once.as_ref(), salted.as_ref()))
        }
        CACHING => {
            let hash = |data: &[u8]| digest(&SHA256, data);
            let once = hash(password);
            let twice = hash(once.as_ref());
            let salted = hash(&[twice.as_ref(), nonce].concat());
            Ok(mixed(once.as_ref(), salted.as_ref()))
        }
        other => Err(format!(
            "the server asked for the sign-in method {other}, but khipu signs in only with {CACHING} and {NATIVE}"
        )),
    }
}

fn encrypt(mut password: Vec<u8>, nonce: &[u8], pem: &str) -> Result<Vec<u8>, String> {
    use aws_lc_rs::rsa::{OAEP_SHA1_MGF1SHA1, OaepPublicEncryptingKey, PublicEncryptingKey};
    let text: String = pem.lines().filter(|line| !line.starts_with('-')).collect();
    let key = crate::encoding::base64_decode(text.trim_end_matches('\0'))
        .and_then(|der| PublicEncryptingKey::from_der(&der).ok())
        .and_then(|key| OaepPublicEncryptingKey::new(key).ok())
        .ok_or("the server sent a public key that cannot be read")?;
    for (byte, salt) in password.iter_mut().zip(nonce.iter().cycle()) {
        *byte ^= salt;
    }
    let mut out = vec![0; key.ciphertext_size()];
    let len = key
        .encrypt(&OAEP_SHA1_MGF1SHA1, &password, &mut out, None)
        .map_err(|_| "the password is too long to send to the server without TLS")?
        .len();
    out.truncate(len);
    Ok(out)
}
