use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::lock;
use super::wait::{Gate, Turn, Want, me};
use crate::value::Value;

const LIMIT: Duration = Duration::from_secs(30);
const LINE: usize = 64 * 1024;
const AT_ONCE: usize = 64 * 1024;
const TURN: usize = 1024 * 1024;

pub struct Socket {
    line: Mutex<Line>,
    gate: Arc<Gate>,
    peer: String,
    _ticket: Option<Ticket>,
}

struct Line {
    wire: TcpStream,
    tls: Option<Box<rustls::Connection>>,
    starting: bool,
    limit: Option<Duration>,
    longest: usize,
    inbox: Vec<u8>,
    seen: usize,
    outbox: Vec<u8>,
    sent: usize,
    queued: u64,
    writers: HashMap<u64, u64>,
    reader: Option<u64>,
    over: bool,
    broken: bool,
    problem: Option<String>,
}

pub struct Ticket {
    open: Arc<AtomicUsize>,
    gate: Arc<Gate>,
}

impl Ticket {
    pub fn new(open: &Arc<AtomicUsize>, gate: &Arc<Gate>) -> Ticket {
        open.fetch_add(1, Ordering::SeqCst);
        Ticket {
            open: Arc::clone(open),
            gate: Arc::clone(gate),
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.open.fetch_sub(1, Ordering::SeqCst);
        self.gate.release();
    }
}

enum Moved {
    Some(usize),
    Waits,
    End,
    Broke(String),
}

fn moved(result: std::io::Result<usize>) -> Option<Moved> {
    Some(match result {
        Ok(0) => Moved::End,
        Ok(count) => Moved::Some(count),
        Err(error) if error.kind() == ErrorKind::Interrupted => return None,
        Err(error) if error.kind() == ErrorKind::WouldBlock => Moved::Waits,
        Err(error) => Moved::Broke(error.to_string()),
    })
}

fn again(mut run: impl FnMut() -> std::io::Result<usize>) -> Moved {
    loop {
        if let Some(moved) = moved(run()) {
            return moved;
        }
    }
}

impl Line {
    fn lose(&mut self, peer: &str, error: &str) {
        self.over = true;
        self.broken = true;
        self.outbox = Vec::new();
        self.sent = 0;
        self.problem = Some(format!("lost the connection to {peer}: {error}"));
    }

    fn handshaking(&self) -> bool {
        self.tls.as_ref().is_some_and(|tls| tls.is_handshaking())
    }

    fn unsent(&self) -> bool {
        self.sent < self.outbox.len() || self.tls.as_ref().is_some_and(|tls| tls.wants_write())
    }

    fn want(&self, read: bool) -> Want {
        Want {
            read: read || self.handshaking(),
            write: self.unsent() && (!self.handshaking() || self.tls_waits_to_write()),
        }
    }

    fn tls_waits_to_write(&self) -> bool {
        self.tls.as_ref().is_some_and(|tls| tls.wants_write())
    }

    fn flush(&mut self, peer: &str) {
        while !self.broken && self.unsent() {
            let wire = &mut self.wire;
            let step = match &mut self.tls {
                None => {
                    let step = again(|| wire.write(&self.outbox[self.sent..]));
                    if let Moved::Some(count) = step {
                        self.sent += count;
                    }
                    step
                }
                Some(tls) => {
                    if !tls.is_handshaking() && self.sent < self.outbox.len() {
                        let taken = tls.writer().write(&self.outbox[self.sent..]);
                        self.sent += taken.unwrap_or(0);
                    }
                    if !tls.wants_write() {
                        return;
                    }
                    again(|| tls.write_tls(wire))
                }
            };
            match step {
                Moved::Some(_) => {}
                Moved::Waits => break,
                Moved::End => self.lose(peer, "it takes nothing more"),
                Moved::Broke(error) => self.lose(peer, &error),
            }
        }
        if self.sent == self.outbox.len() {
            self.outbox.clear();
            self.outbox.shrink_to(AT_ONCE);
            self.sent = 0;
        } else if self.sent > TURN {
            self.outbox.drain(..self.sent);
            self.sent = 0;
        }
    }

    fn written(&self, upto: u64) -> bool {
        let left = (self.outbox.len() - self.sent) as u64;
        self.queued - left >= upto && !self.tls_waits_to_write()
    }

    fn fill(&mut self, peer: &str) -> usize {
        let mut scratch = [0u8; 16 * 1024];
        loop {
            self.flush(peer);
            if self.over {
                return 0;
            }
            let wire = &mut self.wire;
            let step = match &mut self.tls {
                None => again(|| wire.read(&mut scratch)),
                Some(tls) => match tls.reader().read(&mut scratch) {
                    Ok(0) => Moved::End,
                    Ok(count) => Moved::Some(count),
                    Err(_) => match again(|| tls.read_tls(wire)) {
                        Moved::Some(_) => match tls.process_new_packets() {
                            Ok(_) => continue,
                            Err(error) => {
                                let _ = tls.write_tls(wire);
                                Moved::Broke(error.to_string())
                            }
                        },
                        Moved::End => Moved::Broke("it closed without ending TLS".to_string()),
                        other => other,
                    },
                },
            };
            match step {
                Moved::Some(count) => {
                    self.inbox.extend_from_slice(&scratch[..count]);
                    return count;
                }
                Moved::Waits => return 0,
                Moved::End => self.over = true,
                Moved::Broke(error) => self.lose(peer, &error),
            }
            return 0;
        }
    }

    fn take(&mut self, count: usize) -> Vec<u8> {
        self.seen = 0;
        if count == self.inbox.len() {
            return std::mem::take(&mut self.inbox);
        }
        self.inbox.drain(..count).collect()
    }
}

fn seconds(limit: Option<Duration>) -> Value {
    Value::Number(limit.unwrap_or_default().as_secs_f64())
}

impl Socket {
    pub fn new(
        wire: TcpStream,
        peer: String,
        tls: Option<rustls::Connection>,
        ticket: Option<Ticket>,
    ) -> std::io::Result<Socket> {
        wire.set_nonblocking(true)?;
        let _ = wire.set_nodelay(true);
        Ok(Socket {
            gate: Gate::new(wire.as_raw_fd(), ticket.is_some()),
            line: Mutex::new(Line {
                wire,
                tls: tls.map(Box::new),
                starting: false,
                limit: Some(LIMIT),
                longest: LINE,
                inbox: Vec::new(),
                seen: 0,
                outbox: Vec::new(),
                sent: 0,
                queued: 0,
                writers: HashMap::new(),
                reader: None,
                over: false,
                broken: false,
                problem: None,
            }),
            peer,
            _ticket: ticket,
        })
    }

    fn limit(&self) -> Option<Duration> {
        lock(&self.line).limit
    }

    pub fn set_limit(&self, limit: Option<Duration>) {
        lock(&self.line).limit = limit;
    }

    pub fn set_longest(&self, longest: usize) {
        lock(&self.line).longest = longest;
    }

    pub fn problem(&self) -> Option<String> {
        lock(&self.line).problem.clone()
    }

    fn receive<T>(
        &self,
        mut found: impl FnMut(&mut Line) -> Option<Option<T>>,
    ) -> Result<Option<T>, String> {
        let (me, limit, peer) = (me(), self.limit(), &self.peer);
        self.gate.wait(limit, |turn| {
            let line = &mut *lock(&self.line);
            match line.reader {
                None => {
                    line.reader = Some(me);
                    if !line.over {
                        line.problem = None;
                    }
                }
                Some(reader) if reader == me => {}
                Some(_) => {
                    return Ok(Err(format!("another task is already reading from {peer}")));
                }
            }
            let mut read = 0;
            let answer = loop {
                if let Some(answer) = found(line) {
                    break answer;
                }
                if line.over {
                    break None;
                }
                let count = if read < TURN { line.fill(peer) } else { 0 };
                read += count;
                if count > 0 || line.over {
                    continue;
                }
                match turn {
                    Turn::Early => return Err(line.want(true)),
                    Turn::Stopping => {
                        line.problem = Some("the program was asked to stop".to_string());
                    }
                    Turn::Late => {
                        line.problem = Some(format!(
                            "nothing more came from {peer} within {} s",
                            seconds(limit)
                        ));
                    }
                }
                break None;
            };
            line.reader = None;
            Ok(Ok(answer))
        })?
    }

    pub fn read(&self) -> Result<Option<Vec<u8>>, String> {
        self.receive(|line| {
            let some = line.inbox.len().min(AT_ONCE);
            (some > 0).then(|| Some(line.take(some)))
        })
    }

    pub fn read_exact(&self, count: usize) -> Result<Option<Vec<u8>>, String> {
        self.receive(|line| {
            if line.inbox.len() >= count {
                return Some(Some(line.take(count)));
            }
            if line.over && !line.inbox.is_empty() && line.problem.is_none() {
                line.problem = Some(format!(
                    "{} closed the connection after {} of {count} bytes",
                    self.peer,
                    line.inbox.len()
                ));
            }
            None
        })
    }

    pub fn read_line(&self) -> Result<Option<String>, String> {
        self.receive(|line| {
            let end = line.inbox[line.seen..]
                .iter()
                .position(|byte| *byte == b'\n')
                .map(|at| line.seen + at);
            let length = end.unwrap_or(line.inbox.len());
            if length > line.longest {
                line.problem = Some(format!(
                    "{} sent a line longer than {} bytes",
                    self.peer, line.longest
                ));
                return Some(None);
            }
            let mut text = match end {
                Some(end) => line.take(end + 1),
                None if line.over && line.problem.is_none() && length > 0 => line.take(length),
                None => {
                    line.seen = length;
                    return None;
                }
            };
            if text.last() == Some(&b'\n') {
                text.pop();
            }
            if text.last() == Some(&b'\r') {
                text.pop();
            }
            Some(match String::from_utf8(text) {
                Ok(text) => Some(text),
                Err(_) => {
                    line.problem = Some(format!("{} sent a line that is not UTF-8", self.peer));
                    None
                }
            })
        })
    }

    pub fn write(&self, bytes: &[u8]) -> Result<bool, String> {
        let (me, limit, peer) = (me(), self.limit(), &self.peer);
        self.gate.wait(limit, |turn| {
            let line = &mut *lock(&self.line);
            let upto = match line.writers.get(&me) {
                Some(upto) => *upto,
                None if line.broken => return Ok(false),
                None => {
                    line.outbox.extend_from_slice(bytes);
                    line.queued += bytes.len() as u64;
                    line.writers.insert(me, line.queued);
                    line.queued
                }
            };
            if line.handshaking() {
                line.fill(peer);
            }
            line.flush(peer);
            let done = !line.broken && line.written(upto);
            if !done && !line.broken {
                if turn != Turn::Late {
                    return Err(line.want(false));
                }
                let late = format!("it took no more within {} s", seconds(limit));
                line.lose(peer, &late);
                let _ = line.wire.shutdown(Shutdown::Both);
            }
            line.writers.remove(&me);
            Ok(done)
        })
    }

    pub fn start_tls(
        &self,
        client: impl FnOnce() -> Result<rustls::ClientConnection, String>,
    ) -> Result<(), String> {
        let (limit, peer) = (self.limit(), &self.peer);
        let failed = |why: &str| Err(format!("cannot start TLS with {peer}: {why}"));
        let mut client = Some(client);
        self.gate.wait(limit, |turn| {
            let line = &mut *lock(&self.line);
            if !line.starting {
                if line.tls.is_some() {
                    return Ok(failed("the connection already uses it"));
                }
                if !line.inbox.is_empty() {
                    return Ok(failed("it sent more before TLS began"));
                }
                match client.take().map(|client| client()) {
                    Some(Ok(tls)) => line.tls = Some(Box::new(tls.into())),
                    Some(Err(error)) => return Ok(Err(error)),
                    None => {}
                }
                line.starting = true;
            }
            while line.handshaking() && line.fill(peer) > 0 {}
            line.flush(peer);
            let done = if line.over || line.broken {
                let lost = format!("lost the connection to {peer}: ");
                let why = line.problem.clone().unwrap_or_default();
                failed(why.strip_prefix(&lost).unwrap_or(&why))
            } else if !line.handshaking() && !line.unsent() {
                Ok(())
            } else if turn == Turn::Late {
                line.lose(peer, "TLS did not start in time");
                failed(&format!("it did not answer within {} s", seconds(limit)))
            } else {
                return Err(line.want(true));
            };
            line.starting = false;
            Ok(done)
        })?
    }

    pub fn close(&self) {
        {
            let line = &mut *lock(&self.line);
            if let Some(tls) = &mut line.tls {
                tls.send_close_notify();
            }
            line.flush(&self.peer);
            line.over = true;
            line.broken = true;
            let _ = line.wire.shutdown(Shutdown::Both);
        }
        self.gate.release();
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.close();
    }
}

impl crate::task::Endpoint for Socket {
    fn send(&self, _: &Value) -> Result<bool, String> {
        Err("a connection cannot be sent values; use write".to_string())
    }

    fn close(&self, _: u16, _: &str) {
        self.close();
    }

    fn protocol(&self) -> Option<String> {
        None
    }
}
