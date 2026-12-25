use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use super::{Config, Connection};

struct Pool {
    config: Config,
    idle: Vec<(Connection, Instant)>,
    open: usize,
    waiting: usize,
    freed: Arc<Condvar>,
}

struct Lease {
    pool: usize,
    holder: ThreadId,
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
const PATIENCE: Duration = Duration::from_secs(30);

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
            waiting: 0,
            freed: Arc::default(),
        },
    );
    pools.next_pool
}

pub fn release(id: usize) {
    let pool = with(|pools| pools.pools.remove(&id));
    for (connection, _) in pool.into_iter().flat_map(|pool| pool.idle) {
        connection.close();
    }
}

const UNKNOWN: &str = "this database handle was not made by connect";

pub fn take(id: usize) -> Result<Connection, String> {
    let (idle, config) = reserve(id, PATIENCE)?;
    if let Some((mut connection, since)) = idle {
        if connection.alive(since.elapsed()) {
            return Ok(connection);
        }
        connection.close();
    }
    Connection::open(&config).inspect_err(|_| forget(id))
}

type Reserved = (Option<(Connection, Instant)>, Config);

fn reserve(id: usize, patience: Duration) -> Result<Reserved, String> {
    let deadline = Instant::now() + patience;
    let mut held = pools();
    let mut waited = false;
    loop {
        let pools = held.get_or_insert_with(Pools::default);
        let pool = pools.pools.get_mut(&id).ok_or(UNKNOWN)?;
        pool.waiting -= usize::from(waited);
        let me = std::thread::current().id();
        let mut leases = pools.leases.values();
        let stuck = crate::task::running().is_some()
            || leases.any(|lease| lease.pool == id && lease.holder == me);
        let free = pool.free();
        if free > 0 && (waited || stuck || pool.waiting == 0) {
            if free > 1 && pool.waiting > 0 {
                pool.freed.notify_one();
            }
            let idle = pool.idle.pop();
            pool.open += usize::from(idle.is_none());
            return Ok((idle, pool.config.clone()));
        }
        if stuck {
            return Err(pool.config.full());
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            let mut message = pool.config.full();
            message += &format!(", and none came free in {} seconds", patience.as_secs_f64());
            return Err(message);
        }
        pool.waiting += 1;
        waited = true;
        let freed = Arc::clone(&pool.freed);
        held = freed
            .wait_timeout(held, left)
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
    }
}

impl Pool {
    fn free(&self) -> usize {
        self.idle.len() + self.config.cap().saturating_sub(self.open)
    }
}

pub fn give(id: usize, mut connection: Connection) {
    let reusable = connection.reusable();
    let dropped = with(|pools| match pools.pools.get_mut(&id) {
        Some(pool) if reusable => {
            pool.idle.push((connection, Instant::now()));
            pool.freed.notify_one();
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
        pool.freed.notify_one();
    }
}

pub fn close(id: usize) -> Result<(), String> {
    let idle = with(|pools| {
        let pool = pools.pools.get_mut(&id).ok_or(UNKNOWN)?;
        pool.open -= pool.idle.len();
        Ok::<_, &str>(std::mem::take(&mut pool.idle))
    })?;
    for (connection, _) in idle {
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
            holder: std::thread::current().id(),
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
    fn send(&self, _: &crate::value::Value) -> Result<bool, String> {
        Err("a transaction cannot be sent values".to_string())
    }
    fn close(&self, _: u16, _: &str) {}
    fn protocol(&self) -> Option<String> {
        None
    }
}

pub struct Owner(pub usize);

impl crate::task::Endpoint for Owner {
    fn send(&self, _: &crate::value::Value) -> Result<bool, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> (Config, Connection) {
        let config = Config::Sqlite(crate::sqlite::MEMORY.to_string());
        let connection = Connection::open(&config).unwrap();
        (config, connection)
    }

    #[test]
    fn who_holds_a_connection_is_told_at_once_and_another_thread_waits_for_it() {
        let (config, connection) = memory();
        let full = config.full();
        let (id, busy) = lease(config, connection);
        assert_eq!(take(id).err(), Some(full.clone()));
        std::thread::scope(|scope| {
            let short = scope.spawn(|| reserve(id, Duration::from_millis(20)).err());
            assert_eq!(
                short.join().unwrap(),
                Some(format!("{full}, and none came free in 0.02 seconds"))
            );
            let patient = scope.spawn(|| take(id).map(|connection| give(id, connection)));
            std::thread::sleep(Duration::from_millis(50));
            assert!(!patient.is_finished());
            let _ = finish(busy, false);
            assert_eq!(patient.join().unwrap(), Ok(()));
        });
        assert_eq!(counts(id), (1, 1));
    }

    #[test]
    fn a_connection_that_comes_free_is_never_missed() {
        let (config, connection) = memory();
        let id = with(|pools| add(pools, config, 1));
        give(id, connection);
        std::thread::scope(|scope| {
            for _ in 0..40 {
                scope.spawn(|| {
                    for _ in 0..200 {
                        let held = take(id).unwrap();
                        std::thread::yield_now();
                        give(id, held);
                    }
                });
            }
        });
        let state = with(|pools| (pools.pools[&id].waiting, pools.pools[&id].open));
        assert_eq!(state, (0, 1));
    }

    #[test]
    fn a_connection_that_died_while_idle_is_replaced_before_it_is_used() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (id, _) = connect("redis", &format!("redis://127.0.0.1:{port}")).unwrap();
        let (first, _) = listener.accept().unwrap();
        give(id, take(id).unwrap());
        listener.set_nonblocking(true).unwrap();
        assert!(listener.accept().is_err());
        listener.set_nonblocking(false).unwrap();
        drop(first);
        std::thread::sleep(Duration::from_millis(50));
        let connection = take(id).unwrap();
        listener.accept().unwrap();
        assert_eq!(counts(id), (1, 0));
        give(id, connection);
        release(id);
    }
}
