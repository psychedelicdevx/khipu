use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use super::{Config, Connection};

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
    by_target: HashMap<String, usize>,
    pools: HashMap<usize, Pool>,
    next_pool: usize,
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

pub fn connect(kind: &str, target: &str) -> Result<(usize, bool), String> {
    let config = Config::parse(kind, target)?;
    let shared = config.shared();
    let key = shared.then(|| format!("{kind} {target}"));
    let id = with(|pools| {
        if let Some(id) = key.as_ref().and_then(|key| pools.by_target.get(key)) {
            return *id;
        }
        let id = add(pools, config, 0);
        if let Some(key) = key {
            pools.by_target.insert(key, id);
        }
        id
    });
    match take(id) {
        Ok(connection) => give(id, connection),
        Err(error) if shared => return Err(error),
        Err(error) => {
            release(id);
            return Err(error);
        }
    }
    Ok((id, !shared))
}

fn add(pools: &mut Pools, config: Config, open: usize) -> usize {
    pools.next_pool += 1;
    pools.pools.insert(
        pools.next_pool,
        Pool {
            config,
            idle: Vec::new(),
            open,
        },
    );
    pools.next_pool
}

pub fn release(id: usize) {
    let pool = with(|pools| pools.pools.remove(&id));
    for connection in pool.into_iter().flat_map(|pool| pool.idle) {
        connection.close();
    }
}

const UNKNOWN: &str = "this database handle was not made by connect";

pub fn take(id: usize) -> Result<Connection, String> {
    let config = with(|pools| {
        let pool = pools.pools.get_mut(&id).ok_or(UNKNOWN.to_string())?;
        Ok(match pool.idle.pop() {
            Some(connection) => Ok(connection),
            None if pool.open >= pool.config.cap() => return Err(pool.config.full()),
            None => {
                pool.open += 1;
                Err(pool.config.clone())
            }
        })
    })?;
    match config {
        Ok(connection) => Ok(connection),
        Err(config) => Connection::open(&config).inspect_err(|_| {
            with(|pools| shrink(pools, id));
        }),
    }
}

pub fn give(id: usize, connection: Connection) {
    let dropped = with(|pools| match pools.pools.get_mut(&id) {
        Some(pool) if connection.reusable() => {
            pool.idle.push(connection);
            None
        }
        _ => {
            shrink(pools, id);
            Some(connection)
        }
    });
    if let Some(connection) = dropped {
        connection.close();
    }
}

pub fn forget(id: usize) {
    with(|pools| shrink(pools, id));
}

fn shrink(pools: &mut Pools, id: usize) {
    if let Some(pool) = pools.pools.get_mut(&id) {
        pool.open -= 1;
    }
}

pub fn close(id: usize) -> Result<(), String> {
    let idle = with(|pools| {
        let pool = pools.pools.get_mut(&id).ok_or(UNKNOWN)?;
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
    if let Err(error) = connection.begin() {
        give(id, connection);
        return Err(error);
    }
    Ok(with(|pools| hold(pools, id, Some(connection))))
}

fn hold(pools: &mut Pools, id: usize, connection: Option<Connection>) -> u64 {
    pools.next_lease += 1;
    pools.leases.insert(
        pools.next_lease,
        Lease {
            pool: id,
            connection,
        },
    );
    pools.next_lease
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
        let _ = connection.finish(false);
        connection.close();
    }
    Ok(result)
}

pub fn finish(lease: u64, commit: bool) -> Result<(), String> {
    let (id, connection) = with(|pools| {
        let held = pools.leases.remove(&lease).ok_or(FINISHED)?;
        Ok::<_, &str>((held.pool, held.connection))
    })?;
    let Some(mut connection) = connection else {
        with(|pools| shrink(pools, id));
        return Err("this transaction is in use by another task".to_string());
    };
    let result = connection.finish(commit);
    give(id, connection);
    result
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

pub struct Owner(pub usize);

impl crate::task::Endpoint for Owner {
    fn send(&self, _: &crate::value::Value) -> Result<(), String> {
        Err("a database cannot be sent values".to_string())
    }
    fn close(&self, _: u16, _: &str) {}
    fn protocol(&self) -> Option<String> {
        None
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        release(self.0);
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = finish(self.0, false);
    }
}

#[cfg(test)]
pub fn counts(id: usize) -> (usize, usize) {
    with(|pools| (pools.pools[&id].open, pools.pools[&id].idle.len()))
}

#[cfg(test)]
pub fn live() -> usize {
    with(|pools| pools.pools.len())
}

#[cfg(test)]
pub fn full(config: Config) -> (usize, u64) {
    with(|pools| {
        let id = add(pools, config, CAP);
        (id, hold(pools, id, None))
    })
}

#[cfg(test)]
pub fn lease(config: Config, connection: Connection) -> (usize, u64) {
    with(|pools| {
        let id = add(pools, config, 1);
        (id, hold(pools, id, Some(connection)))
    })
}
