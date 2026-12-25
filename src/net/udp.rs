use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::os::fd::AsRawFd;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::lock;
use super::wait::{Gate, Turn, Want};
use crate::value::Value;

const LIMIT: Duration = Duration::from_secs(30);
const LARGEST: usize = 65_507;

pub struct Udp {
    socket: Mutex<Option<UdpSocket>>,
    gate: Arc<Gate>,
    limit: Mutex<Option<Duration>>,
}

impl Udp {
    pub fn new(port: u16) -> std::io::Result<Udp> {
        let from = if port == 0 {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        };
        let socket = UdpSocket::bind((from, port))?;
        socket.set_nonblocking(true)?;
        Ok(Udp {
            gate: Gate::new(socket.as_raw_fd(), port != 0),
            socket: Mutex::new(Some(socket)),
            limit: Mutex::new((port == 0).then_some(LIMIT)),
        })
    }

    pub fn port(&self) -> u16 {
        lock(&self.socket)
            .as_ref()
            .and_then(|socket| socket.local_addr().ok())
            .map_or(0, |address| address.port())
    }

    pub fn set_limit(&self, limit: Option<Duration>) {
        *lock(&self.limit) = limit;
    }

    pub fn send(&self, bytes: &[u8], to: SocketAddr) -> Result<bool, String> {
        let too_large = |why: &str| {
            Err(format!(
                "cannot send {} bytes in one datagram: {why}",
                bytes.len()
            ))
        };
        if bytes.len() > LARGEST {
            return too_large(&format!("it can hold {LARGEST}"));
        }
        let socket = lock(&self.socket);
        let Some(socket) = &*socket else {
            return Ok(false);
        };
        match socket.send_to(bytes, to) {
            Err(error) if error.raw_os_error() == Some(libc::EMSGSIZE) => {
                too_large("the system sends no datagram that large")
            }
            sent => Ok(sent.is_ok()),
        }
    }

    pub fn receive(&self) -> Result<Option<(Vec<u8>, SocketAddr)>, String> {
        let limit = *lock(&self.limit);
        self.gate.wait(limit, |turn| {
            let socket = lock(&self.socket);
            let Some(socket) = &*socket else {
                return Ok(None);
            };
            let mut buffer = [0u8; LARGEST];
            match socket.recv_from(&mut buffer) {
                Ok((count, from)) => Ok(Some((buffer[..count].to_vec(), from))),
                Err(_) if turn != Turn::Early => Ok(None),
                Err(_) => Err(Want {
                    read: true,
                    write: false,
                }),
            }
        })
    }

    pub fn close(&self) {
        self.gate.shut();
        drop(lock(&self.socket).take());
        self.gate.release();
    }
}

impl crate::task::Endpoint for Udp {
    fn send(&self, _: &Value) -> Result<bool, String> {
        Err("a datagram socket cannot be sent values; use send_to".to_string())
    }

    fn close(&self, _: u16, _: &str) {
        self.close();
    }

    fn protocol(&self) -> Option<String> {
        None
    }
}
