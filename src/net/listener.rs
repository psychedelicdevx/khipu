use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::lock;
use super::socket::{Socket, Ticket};
use super::wait::{Gate, Turn, Want};
use crate::value::Value;

const MOST: usize = 10_000;
const LAST_WORDS: Duration = Duration::from_secs(10);

pub struct Listener {
    door: Mutex<Option<TcpListener>>,
    tls: Option<Arc<rustls::ServerConfig>>,
    gate: Arc<Gate>,
    open: Arc<AtomicUsize>,
    handlers: AtomicUsize,
    full: AtomicBool,
}

impl Listener {
    pub fn new(
        door: TcpListener,
        tls: Option<Arc<rustls::ServerConfig>>,
    ) -> std::io::Result<Listener> {
        door.set_nonblocking(true)?;
        Ok(Listener {
            gate: Gate::new(door.as_raw_fd(), true),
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
                    Ok((wire, peer)) => match self.welcome(wire, peer.to_string()) {
                        Ok(socket) => {
                            self.full.store(false, Ordering::Relaxed);
                            return Ok(Some((socket, peer.to_string())));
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
        lock(&self.door)
            .as_ref()
            .and_then(|door| door.local_addr().ok())
            .map_or(0, |address| address.port())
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
    fn send(&self, _: &Value) -> Result<(), String> {
        Err("a listener cannot be sent values; use accept or serve".to_string())
    }

    fn close(&self, _: u16, _: &str) {
        self.close();
    }

    fn protocol(&self) -> Option<String> {
        None
    }
}
