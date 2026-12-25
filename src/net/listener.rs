use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::lock;
use super::socket::{Socket, Ticket};
use super::wait::{Gate, Turn, Want};
use crate::value::Value;

const MOST: usize = 10_000;
const LAST_WORDS: Duration = Duration::from_secs(10);

pub enum Door {
    Tcp(TcpListener),
    Unix(UnixListener, String),
}

impl Door {
    pub fn unix(path: &str) -> std::io::Result<Door> {
        let bound = UnixListener::bind(path).or_else(|error| {
            let left_behind = error.kind() == ErrorKind::AddrInUse
                && std::fs::symlink_metadata(path).is_ok_and(|found| found.file_type().is_socket())
                && UnixStream::connect(path)
                    .is_err_and(|error| error.kind() == ErrorKind::ConnectionRefused);
            if !left_behind {
                return Err(error);
            }
            std::fs::remove_file(path)?;
            UnixListener::bind(path)
        })?;
        Ok(Door::Unix(bound, path.to_string()))
    }

    fn ready(&self) -> std::io::Result<RawFd> {
        match self {
            Door::Tcp(door) => door.set_nonblocking(true).map(|()| door.as_raw_fd()),
            Door::Unix(door, _) => door.set_nonblocking(true).map(|()| door.as_raw_fd()),
        }
    }

    fn accept(&self) -> std::io::Result<(TcpStream, String)> {
        match self {
            Door::Tcp(door) => door.accept().map(|(wire, peer)| (wire, peer.to_string())),
            Door::Unix(door, path) => door
                .accept()
                .map(|(wire, _)| (OwnedFd::from(wire).into(), path.clone())),
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        if let Door::Unix(_, path) = self {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub struct Listener {
    door: Mutex<Option<Door>>,
    tls: Option<Arc<rustls::ServerConfig>>,
    gate: Arc<Gate>,
    open: Arc<AtomicUsize>,
    handlers: AtomicUsize,
    full: AtomicBool,
}

impl Listener {
    pub fn new(door: Door, tls: Option<Arc<rustls::ServerConfig>>) -> std::io::Result<Listener> {
        Ok(Listener {
            gate: Gate::new(door.ready()?, true),
            door: Mutex::new(Some(door)),
            tls,
            open: Arc::default(),
            handlers: AtomicUsize::new(0),
            full: AtomicBool::new(false),
        })
    }

    fn welcome(&self, wire: TcpStream, peer: String) -> Result<Socket, String> {
        let tls = match &self.tls {
            Some(config) => Some(
                rustls::ServerConnection::new(Arc::clone(config))
                    .map_err(|error| error.to_string())?
                    .into(),
            ),
            None => None,
        };
        let ticket = Ticket::new(&self.open, &self.gate);
        Socket::new(wire, peer, tls, Some(ticket)).map_err(|error| error.to_string())
    }

    pub fn accept(&self) -> Result<Option<(Socket, String)>, String> {
        self.gate.wait(None, |turn| {
            loop {
                let door = lock(&self.door);
                let Some(door) = &*door else {
                    return Ok(None);
                };
                if turn == Turn::Stopping {
                    return Ok(None);
                }
                if self.open.load(Ordering::SeqCst) >= MOST {
                    return Err(Want::default());
                }
                let error = match door.accept() {
                    Ok((wire, peer)) => match self.welcome(wire, peer.clone()) {
                        Ok(socket) => {
                            self.full.store(false, Ordering::Relaxed);
                            return Ok(Some((socket, peer)));
                        }
                        Err(error) => error,
                    },
                    Err(error) => match error.kind() {
                        ErrorKind::WouldBlock => {
                            return Err(Want {
                                read: true,
                                write: false,
                            });
                        }
                        ErrorKind::Interrupted | ErrorKind::ConnectionAborted => continue,
                        _ => error.to_string(),
                    },
                };
                if !self.full.swap(true, Ordering::Relaxed) {
                    crate::log::write(
                        crate::log::ERROR,
                        &format!("could not accept a connection: {error}"),
                        &[],
                    );
                }
                return Err(Want::default());
            }
        })
    }

    pub fn port(&self) -> u16 {
        match &*lock(&self.door) {
            Some(Door::Tcp(door)) => door.local_addr().map_or(0, |address| address.port()),
            _ => 0,
        }
    }

    pub fn handling(&self) {
        self.handlers.fetch_add(1, Ordering::SeqCst);
    }

    pub fn handled(&self) {
        self.handlers.fetch_sub(1, Ordering::SeqCst);
        self.gate.release();
    }

    pub fn finish(&self) -> Result<(), String> {
        if !crate::http::is_shutdown() {
            return Ok(());
        }
        self.gate.wait(Some(LAST_WORDS), |turn| {
            if turn == Turn::Late || self.handlers.load(Ordering::SeqCst) == 0 {
                Ok(())
            } else {
                Err(Want::default())
            }
        })
    }

    pub fn close(&self) {
        self.gate.shut();
        drop(lock(&self.door).take());
        self.gate.release();
    }
}

impl crate::task::Endpoint for Listener {
    fn send(&self, _: &Value) -> Result<bool, String> {
        Err("a listener cannot be sent values; use accept or serve".to_string())
    }

    fn close(&self, _: u16, _: &str) {
        self.close();
    }

    fn protocol(&self) -> Option<String> {
        None
    }
}
