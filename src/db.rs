#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

use crate::value::{Native, Value};

pub static NATIVES: [Native; 9] = [
    Native {
        name: "db_connect#",
        function: connect,
    },
    Native {
        name: "db_run#",
        function: run,
    },
    Native {
        name: "db_close#",
        function: close,
    },
    Native {
        name: "db_begin#",
        function: begin,
    },
    Native {
        name: "db_commit#",
        function: commit,
    },
    Native {
        name: "db_migrate#",
        function: migrate,
    },
    Native {
        name: "db_migrations#",
        function: migrations,
    },
    Native {
        name: "redis_run#",
        function: redis_run,
    },
    Native {
        name: "redis_subscribe#",
        function: redis_subscribe,
    },
];

#[cfg(target_arch = "wasm32")]
fn unavailable(_: &[Value]) -> Result<Value, String> {
    Err("Postgres, Mysql, Sqlite and Redis are not available in the playground".to_string())
}

#[cfg(target_arch = "wasm32")]
use unavailable as connect;
#[cfg(target_arch = "wasm32")]
use unavailable as run;
#[cfg(target_arch = "wasm32")]
use unavailable as close;
#[cfg(target_arch = "wasm32")]
use unavailable as begin;
#[cfg(target_arch = "wasm32")]
use unavailable as commit;
#[cfg(target_arch = "wasm32")]
use unavailable as migrate;
#[cfg(target_arch = "wasm32")]
use unavailable as migrations;
#[cfg(target_arch = "wasm32")]
use unavailable as redis_run;
#[cfg(target_arch = "wasm32")]
use unavailable as redis_subscribe;

#[cfg(not(target_arch = "wasm32"))]
use crate::{mysql, postgres, redis, sqlite};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone)]
pub enum Config {
    Postgres(postgres::connection::Config),
    Mysql(postgres::connection::Config),
    Sqlite(String),
    Redis(redis::Config),
}

#[cfg(not(target_arch = "wasm32"))]
pub enum Connection {
    Postgres(postgres::connection::Connection),
    Mysql(mysql::connection::Connection),
    Sqlite(rusqlite::Connection),
    Redis(redis::Connection),
}

#[cfg(not(target_arch = "wasm32"))]
pub enum Outcome {
    Postgres(postgres::connection::Outcome),
    Rows(Vec<Value>, f64),
}

#[cfg(not(target_arch = "wasm32"))]
const NOT_SQL: &str = "this handle was made by Redis.connect, and Redis does not run SQL";

#[cfg(not(target_arch = "wasm32"))]
const LONG_REST: Duration = Duration::from_secs(30);

#[cfg(not(target_arch = "wasm32"))]
const TIME_TO_ANSWER: Duration = Duration::from_secs(5);

#[cfg(not(target_arch = "wasm32"))]
const NOT_REDIS: &str = "this handle was made for a database, not by Redis.connect";

#[cfg(not(target_arch = "wasm32"))]
impl Config {
    pub fn parse(kind: &str, target: &str) -> Result<Config, String> {
        match kind {
            "postgres" => postgres::connection::Config::parse(target).map(Config::Postgres),
            "mysql" => mysql::connection::parse(target).map(Config::Mysql),
            "sqlite" if target.is_empty() || target.starts_with("file:") => Err(format!(
                "'path' should be a file path or :memory:, got '{target}'"
            )),
            "sqlite" => Ok(Config::Sqlite(target.to_string())),
            "redis" => redis::Config::parse(target).map(Config::Redis),
            other => Err(format!("there is no database called '{other}'")),
        }
    }

    pub fn place(&self) -> String {
        match self {
            Config::Postgres(config) | Config::Mysql(config) => config.place(),
            Config::Sqlite(path) => path.clone(),
            Config::Redis(config) => config.place(),
        }
    }

    pub fn shared(&self) -> bool {
        !matches!(self, Config::Sqlite(path) if path == sqlite::MEMORY)
    }

    pub fn cap(&self) -> usize {
        if self.shared() { pool::CAP } else { 1 }
    }

    pub fn full(&self) -> String {
        if self.shared() {
            format!(
                "the pool for {} already has {} connections open and all are in use",
                self.place(),
                pool::CAP
            )
        } else {
            "a memory database has one connection and a transaction or another task is using it"
                .to_string()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Connection {
    pub fn open(config: &Config) -> Result<Connection, String> {
        match config {
            Config::Postgres(config) => {
                crate::allow::net(&config.host, config.port)?;
                postgres::connection::Connection::open(config).map(Connection::Postgres)
            }
            Config::Mysql(config) => {
                crate::allow::net(&config.host, config.port)?;
                mysql::connection::Connection::open(config).map(Connection::Mysql)
            }
            Config::Sqlite(path) => sqlite::open(path).map(Connection::Sqlite),
            Config::Redis(config) => {
                crate::allow::net(&config.host, config.port)?;
                redis::Connection::open(config).map(Connection::Redis)
            }
        }
    }

    pub fn run(&mut self, sql: &str, params: &[Value]) -> Result<Outcome, String> {
        match self {
            Connection::Postgres(connection) => {
                let params = postgres::types::params(params)?;
                connection.run(sql, &params).map(Outcome::Postgres)
            }
            Connection::Mysql(connection) => {
                let outcome = connection.run(sql, params)?;
                Ok(Outcome::Rows(outcome.rows, outcome.count))
            }
            Connection::Sqlite(connection) => {
                let (rows, count) = sqlite::run(connection, sql, params)?;
                Ok(Outcome::Rows(rows, count))
            }
            Connection::Redis(_) => Err(NOT_SQL.to_string()),
        }
    }

    fn script(&mut self, sql: &str) -> Result<(), (usize, String)> {
        let whole = |error| (0, error);
        match self {
            Connection::Postgres(connection) => connection.script(sql).map_err(whole),
            Connection::Mysql(connection) => connection.script(sql),
            Connection::Sqlite(connection) => connection
                .execute_batch(sql)
                .map_err(|error| whole(sqlite::failed(error))),
            Connection::Redis(_) => Err(whole(NOT_SQL.to_string())),
        }
    }

    pub fn begin(&mut self) -> Result<(), String> {
        match self {
            Connection::Postgres(connection) => connection.run("begin", &[]).map(|_| ()),
            Connection::Mysql(connection) => connection.begin(),
            Connection::Sqlite(connection) => connection
                .execute_batch("begin immediate")
                .map_err(sqlite::failed),
            Connection::Redis(_) => Err(NOT_SQL.to_string()),
        }
    }

    pub fn finish(&mut self, commit: bool) -> Result<(), String> {
        match self {
            Connection::Postgres(connection) => {
                let outcome = connection.run(if commit { "commit" } else { "rollback" }, &[])?;
                if commit && outcome.tag != "COMMIT" {
                    return Err(
                        "the transaction was rolled back because a statement in it failed"
                            .to_string(),
                    );
                }
                Ok(())
            }
            Connection::Mysql(connection) => connection.finish(commit),
            Connection::Sqlite(connection) => sqlite::finish(connection, commit),
            Connection::Redis(_) => Err(NOT_SQL.to_string()),
        }
    }

    pub fn reusable(&mut self) -> bool {
        match self {
            Connection::Postgres(connection) => !connection.broken && connection.status == b'I',
            Connection::Mysql(connection) => connection.reusable(),
            Connection::Sqlite(connection) => connection.is_autocommit(),
            Connection::Redis(connection) => !connection.broken,
        }
    }

    fn socket(&self) -> Option<&std::net::TcpStream> {
        match self {
            Connection::Postgres(connection) => connection.socket.as_ref(),
            Connection::Mysql(connection) => connection.socket.as_ref(),
            Connection::Redis(connection) => connection.socket.as_ref(),
            Connection::Sqlite(_) => None,
        }
    }

    pub fn alive(&mut self, rested: Duration) -> bool {
        use std::os::fd::AsRawFd;
        let Some(socket) = self.socket() else {
            return true;
        };
        if crate::poll::readable(socket.as_raw_fd(), Duration::ZERO) {
            return false;
        }
        if rested < LONG_REST {
            return true;
        }
        let _ = socket.set_read_timeout(Some(TIME_TO_ANSWER));
        let answered = match self {
            Connection::Redis(connection) => connection.call(&[b"PING".to_vec()]).is_ok(),
            _ => self.run("select 1", &[]).is_ok(),
        };
        if let Some(socket) = self.socket() {
            let _ = socket.set_read_timeout(None);
        }
        answered
    }

    pub fn close(self) {
        match self {
            Connection::Postgres(connection) => connection.close(),
            Connection::Mysql(connection) => connection.close(),
            Connection::Sqlite(connection) => drop(connection),
            Connection::Redis(connection) => drop(connection),
        }
    }

    pub fn command(&mut self, args: &[Vec<u8>]) -> Result<redis::Reply, String> {
        match self {
            Connection::Redis(connection) => connection.call(args),
            _ => Err(NOT_REDIS.to_string()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Outcome {
    fn count(&self) -> f64 {
        match self {
            Outcome::Postgres(outcome) => postgres::connection::affected(&outcome.tag),
            Outcome::Rows(_, count) => *count,
        }
    }

    fn rows(self) -> Result<Vec<Value>, String> {
        match self {
            Outcome::Postgres(outcome) => postgres::types::rows(&outcome),
            Outcome::Rows(rows, _) => Ok(rows),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn pool_id(value: &Value) -> Result<usize, String> {
    match value {
        Value::Number(n) if n.fract() == 0.0 && *n >= 0.0 => Ok(*n as usize),
        other => Err(format!(
            "a database handle should be a number, got {}",
            other.type_name()
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn connect(args: &[Value]) -> Result<Value, String> {
    let kind = crate::value::expect_text(&args[0], "connect")?;
    let target = crate::value::expect_text(&args[1], "connect")?;
    let (id, owned) = pool::connect(kind, target)?;
    let owner = if owned {
        Value::Channel(crate::task::endpoint(|_| {
            std::sync::Arc::new(pool::Owner(id))
        }))
    } else {
        Value::None
    };
    Ok(Value::list(vec![Value::Number(id as f64), owner]))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn run(args: &[Value]) -> Result<Value, String> {
    let id = pool_id(&args[0])?;
    let sql = crate::value::expect_text(&args[2], "query")?;
    let params = match &args[3] {
        Value::List(items) => items.borrow().to_vec(),
        other => {
            return Err(format!(
                "'params' should be a list, got {}",
                other.type_name()
            ));
        }
    };
    let outcome = match &args[1] {
        Value::Number(lease) => pool::leased(*lease as u64, |held| match held {
            Connection::Sqlite(connection) if connection.is_autocommit() => {
                Err(sqlite::ENDED.to_string())
            }
            _ => held.run(sql, &params),
        })?,
        _ => {
            let mut connection = pool::take(id)?;
            let outcome = connection.run(sql, &params);
            pool::give(id, connection);
            outcome
        }
    };
    shape(outcome?, &args[4])
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn begin(args: &[Value]) -> Result<Value, String> {
    if !matches!(args[1], Value::None) {
        return Err("a transaction cannot start inside another".to_string());
    }
    let lease = pool::begin(pool_id(&args[0])?)?;
    let guard = crate::task::endpoint(|_| std::sync::Arc::new(pool::Guard(lease)));
    Ok(Value::list(vec![
        Value::Number(lease as f64),
        Value::Channel(guard),
    ]))
}

#[cfg(not(target_arch = "wasm32"))]
fn commit(args: &[Value]) -> Result<Value, String> {
    let lease = crate::value::expect_number(&args[0], "transaction")?;
    pool::finish(lease as u64, true)?;
    Ok(Value::None)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn shape(outcome: Outcome, mode: &Value) -> Result<Value, String> {
    match mode {
        Value::Str(mode) if mode.as_str() == "count" => Ok(Value::Number(outcome.count())),
        Value::Str(mode) if mode.as_str() == "one" => {
            let mut rows = outcome.rows()?;
            if rows.len() != 1 {
                return Err(format!("one expected exactly one row, got {}", rows.len()));
            }
            Ok(rows.remove(0))
        }
        _ => Ok(Value::list(outcome.rows()?)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn redis_run(args: &[Value]) -> Result<Value, String> {
    let id = pool_id(&args[0])?;
    let name = crate::value::expect_text(&args[1], "command")?;
    let command = redis::arguments(name, &args[2], "args")?;
    let mut connection = pool::take(id)?;
    let reply = connection.command(&command);
    pool::give(id, connection);
    match &args[3] {
        Value::Str(mode) if mode.as_str() == "record" => redis::record(reply?),
        _ => redis::value(reply?),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn redis_subscribe(args: &[Value]) -> Result<Value, String> {
    let id = pool_id(&args[0])?;
    let command = redis::arguments("SUBSCRIBE", &args[1], "channels")?;
    if command.len() < 2 {
        return Err("'channels' should name at least one channel, got an empty list".to_string());
    }
    match pool::take(id)? {
        Connection::Redis(connection) => {
            pool::forget(id);
            redis::subscribe(connection, &command).map(Value::Channel)
        }
        other => {
            pool::give(id, other);
            Err(NOT_REDIS.to_string())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn close(args: &[Value]) -> Result<Value, String> {
    pool::close(pool_id(&args[0])?)?;
    Ok(Value::None)
}

#[cfg(not(target_arch = "wasm32"))]
mod migrate;
#[cfg(not(target_arch = "wasm32"))]
use migrate::{run as migrate, status as migrations};

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod pool;
