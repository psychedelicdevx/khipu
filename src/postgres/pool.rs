use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use super::connection::{Config, Connection};

struct Pool {
    config: Config,
    idle: Vec<Connection>,
    open: usize,
}

#[derive(Default)]
struct Pools {
    by_url: HashMap<String, usize>,
    pools: Vec<Pool>,
}

static POOLS: Mutex<Option<Pools>> = Mutex::new(None);

fn pools() -> MutexGuard<'static, Option<Pools>> {
    POOLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn with<T>(f: impl FnOnce(&mut Pools) -> T) -> T {
    f(pools().get_or_insert_with(Pools::default))
}

pub fn connect(url: &str) -> Result<usize, String> {
    let config = Config::parse(url)?;
    let id = with(|pools| {
        if let Some(id) = pools.by_url.get(url) {
            return *id;
        }
        pools.pools.push(Pool {
            config,
            idle: Vec::new(),
            open: 0,
        });
        let id = pools.pools.len() - 1;
        pools.by_url.insert(url.to_string(), id);
        id
    });
    give(id, take(id)?);
    Ok(id)
}

const UNKNOWN: &str = "this database handle was not made by connect";

pub fn take(id: usize) -> Result<Connection, String> {
    let config = with(|pools| {
        let pool = pools.pools.get_mut(id).ok_or(UNKNOWN)?;
        Ok(match pool.idle.pop() {
            Some(connection) => Ok(connection),
            None => {
                pool.open += 1;
                Err(pool.config.clone())
            }
        })
    })
    .map_err(str::to_string)?;
    match config {
        Ok(connection) => Ok(connection),
        Err(config) => Connection::open(&config).inspect_err(|_| {
            with(|pools| pools.pools[id].open -= 1);
        }),
    }
}

pub fn give(id: usize, connection: Connection) {
    let dropped = with(|pools| {
        let pool = &mut pools.pools[id];
        if connection.broken || connection.status != b'I' {
            pool.open -= 1;
            Some(connection)
        } else {
            pool.idle.push(connection);
            None
        }
    });
    if let Some(connection) = dropped {
        connection.close();
    }
}

pub fn close(id: usize) -> Result<(), String> {
    let idle = with(|pools| {
        let pool = pools.pools.get_mut(id).ok_or(UNKNOWN)?;
        pool.open -= pool.idle.len();
        Ok::<_, &str>(std::mem::take(&mut pool.idle))
    })?;
    for connection in idle {
        connection.close();
    }
    Ok(())
}
