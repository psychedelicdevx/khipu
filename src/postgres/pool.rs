use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use super::connection::{Config, Connection};

struct Pool {
    config: Config,
    idle: Vec<Connection>,
    open: usize,
}

struct Lease {
    pool: usize,
    connection: Option<Connection>,
}

#[derive(Default)]
struct Pools {
    by_url: HashMap<String, usize>,
    pools: Vec<Pool>,
    leases: HashMap<u64, Lease>,
    next_lease: u64,
}

pub const CAP: usize = 20;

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
        let pool = pools.pools.get_mut(id).ok_or(UNKNOWN.to_string())?;
        Ok(match pool.idle.pop() {
            Some(connection) => Ok(connection),
            None if pool.open >= CAP => {
                return Err(format!(
                    "the pool for {} already has {CAP} connections open and all are in use",
                    pool.config.place()
                ));
            }
            None => {
                pool.open += 1;
                Err(pool.config.clone())
            }
        })
    })?;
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

pub fn begin(id: usize) -> Result<u64, String> {
    let mut connection = take(id)?;
    if let Err(error) = connection.run("begin", &[]) {
        give(id, connection);
        return Err(error);
    }
    Ok(with(|pools| {
        pools.next_lease += 1;
        let lease = pools.next_lease;
        pools.leases.insert(
            lease,
            Lease {
                pool: id,
                connection: Some(connection),
            },
        );
        lease
    }))
}

const FINISHED: &str = "this transaction has already finished";

pub fn leased<T>(lease: u64, f: impl FnOnce(&mut Connection) -> T) -> Result<T, String> {
    let mut connection = with(|pools| match pools.leases.get_mut(&lease) {
        None => Err(FINISHED),
        Some(held) => held
            .connection
            .take()
            .ok_or("this transaction is in use by another task"),
    })?;
    let result = f(&mut connection);
    let orphan = with(|pools| match pools.leases.get_mut(&lease) {
        Some(held) => {
            held.connection = Some(connection);
            None
        }
        None => Some(connection),
    });
    if let Some(mut connection) = orphan {
        let _ = connection.run("rollback", &[]);
        connection.broken = true;
        connection.close();
    }
    Ok(result)
}

pub fn finish(lease: u64, sql: &str) -> Result<(), String> {
    let (id, connection) = with(|pools| {
        let held = pools.leases.remove(&lease).ok_or(FINISHED)?;
        Ok::<_, &str>((held.pool, held.connection))
    })?;
    let Some(mut connection) = connection else {
        with(|pools| pools.pools[id].open -= 1);
        return Err("this transaction is in use by another task".to_string());
    };
    let result = connection.run(sql, &[]);
    give(id, connection);
    match result {
        Ok(outcome) if sql == "commit" && outcome.tag != "COMMIT" => {
            Err("the transaction was rolled back because a statement in it failed".to_string())
        }
        result => result.map(|_| ()),
    }
}

pub struct Guard(pub u64);

impl crate::task::Endpoint for Guard {
    fn send(&self, _: &crate::value::Value) -> Result<(), String> {
        Err("a transaction cannot be sent values".to_string())
    }
    fn close(&self, _: u16, _: &str) {}
    fn protocol(&self) -> Option<String> {
        None
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = finish(self.0, "rollback");
    }
}

#[cfg(test)]
pub fn counts(id: usize) -> (usize, usize) {
    with(|pools| (pools.pools[id].open, pools.pools[id].idle.len()))
}

#[cfg(test)]
pub fn full(url: &str) -> (usize, u64) {
    let config = Config::parse(url).unwrap();
    with(|pools| {
        pools.pools.push(Pool {
            config,
            idle: Vec::new(),
            open: CAP,
        });
        let id = pools.pools.len() - 1;
        pools.next_lease += 1;
        pools.leases.insert(
            pools.next_lease,
            Lease {
                pool: id,
                connection: None,
            },
        );
        (id, pools.next_lease)
    })
}

#[cfg(test)]
pub fn lease(url: &str, connection: Connection) -> (usize, u64) {
    let config = Config::parse(url).unwrap();
    with(|pools| {
        pools.pools.push(Pool {
            config,
            idle: Vec::new(),
            open: 1,
        });
        let id = pools.pools.len() - 1;
        pools.next_lease += 1;
        pools.leases.insert(
            pools.next_lease,
            Lease {
                pool: id,
                connection: Some(connection),
            },
        );
        (id, pools.next_lease)
    })
}
