use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use super::{record, text};
use crate::task::Seat;
use crate::value::{StructDef, Value};
use crate::vm::Vm;

pub(super) const MAX_BODY: usize = 10 * 1024 * 1024;
pub(super) const MAX_REQUEST_HEAD: usize = 16 * 1024;
pub(super) const MAX_HEADER_LINE: usize = 8 * 1024;
pub(super) const MAX_HEADERS: usize = 100;
pub(super) const READ_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_TIMEOUT: Duration = Duration::from_secs(5);
pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const MAX_CONNECTIONS: usize = 10_000;
const MAX_HANDLERS: usize = 256;
const MAX_COPIES: usize = 256 * 1024 * 1024;
const WAIT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) max_body: usize,
    pub(super) max_request_head: usize,
    pub(super) max_header_line: usize,
    pub(super) max_headers: usize,
    pub(super) max_requests: usize,
    pub(super) max_connections: usize,
    pub(super) max_handlers: Option<usize>,
    pub(super) read_timeout: Duration,
    pub(super) idle_timeout: Duration,
    pub(super) request_timeout: Duration,
    pub(super) wait_timeout: Duration,
}

impl Limits {
    fn ahead(&self) -> usize {
        self.max_request_head + self.max_body.min(IN_MEMORY) + 4
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_body: MAX_BODY,
            max_request_head: MAX_REQUEST_HEAD,
            max_header_line: MAX_HEADER_LINE,
            max_headers: MAX_HEADERS,
            max_requests: usize::MAX,
            max_connections: MAX_CONNECTIONS,
            max_handlers: None,
            read_timeout: READ_TIMEOUT,
            idle_timeout: IDLE_TIMEOUT,
            request_timeout: REQUEST_TIMEOUT,
            wait_timeout: WAIT_TIMEOUT,
        }
    }
}

fn num(record: &crate::value::Record, name: &str, current: usize) -> usize {
    match record.get(name) {
        Some(Value::Number(n)) if n.fract() == 0.0 && n >= 0.0 => n as usize,
        _ => current,
    }
}

fn secs(record: &crate::value::Record, name: &str, current: Duration) -> Duration {
    match record.get(name) {
        Some(Value::Number(n)) if n >= 0.0 && n.is_finite() => Duration::from_secs_f64(n),
        _ => current,
    }
}

pub(super) fn client(peer: IpAddr, headers: &[(&str, &str)], trusted: &[IpAddr]) -> IpAddr {
    if !trusted.contains(&peer) {
        return peer;
    }
    let hops: Vec<&str> = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("x-forwarded-for"))
        .flat_map(|(_, value)| value.split(','))
        .map(str::trim)
        .filter(|hop| !hop.is_empty())
        .collect();
    let mut nearest = peer;
    for hop in hops.iter().rev() {
        match hop.parse::<IpAddr>() {
            Ok(address) if trusted.contains(&address) => nearest = address,
            Ok(address) => return address,
            Err(_) => return nearest,
        }
    }
    nearest
}

fn trusted_from(value: Option<&Value>) -> Result<Vec<IpAddr>, String> {
    let Some(Value::Record(record)) = value else {
        return Ok(Vec::new());
    };
    let Some(list) = record.borrow().get("trusted_proxies") else {
        return Ok(Vec::new());
    };
    let Value::List(items) = list else {
        return Err(format!(
            "'trusted_proxies' should be a list of addresses such as [\"10.0.0.1\"], got {}",
            list.type_name()
        ));
    };
    let items = items.borrow();
    items
        .iter()
        .map(|item| {
            item.to_string().parse::<IpAddr>().map_err(|_| {
                format!(
                    "'trusted_proxies' should hold addresses such as 10.0.0.1 or ::1, got '{item}'"
                )
            })
        })
        .collect()
}

fn limits_from(value: Option<&Value>) -> Limits {
    let base = Limits::default();
    let Some(Value::Record(record)) = value else {
        return base;
    };
    let record = record.borrow();
    let record = &*record;
    let read_timeout = secs(record, "read_timeout", base.read_timeout);
    Limits {
        max_body: num(record, "max_body", base.max_body),
        max_request_head: num(record, "max_request_head", base.max_request_head),
        max_header_line: num(record, "max_header_line", base.max_header_line),
        max_headers: num(record, "max_headers", base.max_headers),
        max_requests: num(record, "max_requests", base.max_requests),
        max_connections: num(record, "max_connections", base.max_connections),
        max_handlers: Some(num(record, "max_handlers", 0)).filter(|most| *most > 0),
        read_timeout,
        idle_timeout: secs(record, "idle_timeout", base.idle_timeout.min(read_timeout)),
        request_timeout: secs(record, "request_timeout", base.request_timeout),
        wait_timeout: secs(record, "wait_timeout", base.wait_timeout),
    }
}

static NEXT: AtomicU64 = AtomicU64::new(1);
static LISTENERS: Mutex<Option<HashMap<u64, TcpListener>>> = Mutex::new(None);
pub(super) static CONNECTIONS: Mutex<Option<HashMap<u64, TcpStream>>> = Mutex::new(None);

pub(super) fn store<T>(table: &Mutex<Option<HashMap<u64, T>>>, item: T) -> u64 {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    table
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashMap::new)
        .insert(id, item);
    id
}

pub(super) fn take<T>(table: &Mutex<Option<HashMap<u64, T>>>, id: u64) -> Option<T> {
    table
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()?
        .remove(&id)
}

pub(super) fn id(value: &Value) -> u64 {
    match value {
        Value::Number(n) => *n as u64,
        _ => 0,
    }
}

use super::body::{Filled, Filling, IN_MEMORY};
pub use super::client::{events, fetch};
use super::events::{HEARTBEAT, Listener};
pub use super::files::files;
use super::refusal::{refused, until};
pub(super) use super::request::{
    Parsed, Raw, build_request, parse_request, read_request, take_request,
};
pub(super) use super::response::{
    INTERNAL_ERROR, Length, SharedStream, marker, response_parts, send_file, stream_response,
    struct_def, write_head, write_response,
};
pub use super::response::{emit_chunk, respond};
pub(super) use super::tls::{Patient, Stream};
use super::websocket::{
    Open, SOCKET_QUEUE, Upgrade, offered, offers_deflate, upgrade_key, websocket,
};
pub use super::websocket::{websocket_connect, websocket_protocols, websocket_request};

pub fn listen(args: &[Value]) -> Result<Value, String> {
    let port = match &args[0] {
        Value::Number(n) if n.fract() == 0.0 && (1.0..=65535.0).contains(n) => *n as u16,
        other => {
            return Err(format!(
                "Http.serve needs a port from 1 to 65535, got {other}"
            ));
        }
    };
    let listener = bind(port)?;
    Ok(Value::Number(store(&LISTENERS, listener) as f64))
}

const BAD_REQUEST: &[u8] =
    b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
const CONTINUE: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";
const FAILED: &[u8] =
    b"HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
const BUSY: &[u8] = b"HTTP/1.1 503 Service Unavailable\r\nretry-after: 1\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

pub(super) fn lock<T: ?Sized>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) fn send_all(
    stream: &SharedStream,
    bytes: &[u8],
    timeout: Duration,
) -> std::io::Result<()> {
    let deadline = Instant::now() + timeout;
    let mut sent = 0;
    loop {
        let (result, fd) = {
            let mut stream = lock(stream);
            let result = if sent < bytes.len() {
                stream.write(&bytes[sent..]).map(Some)
            } else {
                stream.flush().map(|()| None)
            };
            (result, stream.tcp().as_raw_fd())
        };
        match result {
            Ok(Some(0)) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(Some(wrote)) => sent += wrote,
            Ok(None) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() || !crate::poll::writable(fd, left) {
                    return Err(std::io::ErrorKind::TimedOut.into());
                }
            }
            Err(error) => return Err(error),
        }
    }
}

pub(super) fn read_into(stream: &SharedStream, buf: &mut Vec<u8>, cap: usize) -> bool {
    let mut scratch = [0u8; 16 * 1024];
    while buf.len() < cap {
        match lock(stream).read(&mut scratch) {
            Ok(0) => return false,
            Ok(read) => {
                buf.extend_from_slice(&scratch[..read]);
                if read < scratch.len() {
                    return true;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return true,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}

pub(super) struct Ticket(Arc<std::sync::atomic::AtomicUsize>);

impl Ticket {
    pub(super) fn new(open: &Arc<std::sync::atomic::AtomicUsize>) -> Ticket {
        open.fetch_add(1, Ordering::SeqCst);
        Ticket(Arc::clone(open))
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(super) struct Conn {
    _ticket: Ticket,
    peer: IpAddr,
    stream: SharedStream,
    fd: RawFd,
    buf: Vec<u8>,
    served: usize,
    since: Instant,
    started: Option<Instant>,
    filling: Option<Filling>,
    invited: bool,
}

impl Conn {
    fn new(ticket: Ticket, peer: IpAddr, stream: Box<dyn Stream>, fd: RawFd) -> Conn {
        Conn {
            _ticket: ticket,
            peer,
            stream: Arc::new(Mutex::new(stream)),
            fd,
            buf: Vec::new(),
            served: 0,
            since: Instant::now(),
            started: None,
            filling: None,
            invited: false,
        }
    }

    fn invite(&mut self, head: &super::request::Head) {
        let waits = head.headers.iter().any(|(name, value)| {
            self.buf[name.clone()].eq_ignore_ascii_case(b"expect")
                && self.buf[value.clone()].eq_ignore_ascii_case(b"100-continue")
        });
        if waits && !self.invited {
            let _ = lock(&self.stream).write_all(CONTINUE);
        }
        self.invited = true;
    }

    fn fail(self, error: &std::io::Error) {
        crate::log::write(
            crate::log::ERROR,
            &format!("could not keep a large request in a temporary file: {error}"),
            &[],
        );
        self.reject(FAILED);
    }

    fn reject(self, answer: &[u8]) {
        let mut stream = lock(&self.stream);
        let _ = stream.write_all(answer);
        let _ = stream.flush();
        stream.close();
    }
}

pub fn accept(args: &[Value]) -> Result<Value, String> {
    let server = id(&args[0]);
    let listener = take(&LISTENERS, server).ok_or("the server is not listening")?;
    let result = loop {
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) => break Err(format!("the server stopped: {error}")),
        };
        if let Some((method, target, found, body)) = read_request(&stream) {
            let (path, query) = super::request::split_target(&target);
            let (path, query) = (path.to_string(), query.to_string());
            let connection = store(&CONNECTIONS, stream);
            let found = found
                .into_iter()
                .map(|(name, value)| (name, Value::str(&value)))
                .collect();
            break Ok(Value::list(vec![
                Value::Number(connection as f64),
                Value::str(&method),
                Value::str(&path),
                Value::str(&query),
                record(found),
                Value::str(&String::from_utf8_lossy(&body)),
            ]));
        }
        let mut stream = stream;
        let _ = stream.write_all(BAD_REQUEST);
    };
    LISTENERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(Default::default)
        .insert(server, listener);
    result
}

fn tell(message: &str, fields: &[(String, serde_json::Value)]) {
    let _ = crate::record::ordered("log#", |_| {
        crate::log::write(
            crate::log::ERROR,
            &format!("in a request handler: {message}"),
            fields,
        );
        (Ok(Value::None), serde_json::Value::Null)
    });
}

pub(super) fn raised(error: &crate::error::Error) {
    tell(
        &error.message,
        &[
            crate::log::field("code", error.code().unwrap_or_default()),
            crate::log::field("line", crate::task::place(error)),
        ],
    );
}

struct Asked<'a> {
    conn: &'a Conn,
    keep_alive: bool,
    bare: bool,
    upgrade: Option<Upgrade>,
}

impl Asked<'_> {
    fn write(&self, status: u16, body: &[u8], headers: &Value) -> Result<(), String> {
        if self.bare || matches!(status, 204 | 304) {
            return self.begin(status, headers, Length::Known(body.len()));
        }
        let mut stream = lock(&self.conn.stream);
        write_response(stream.as_mut(), status, body, headers, self.keep_alive)
    }

    fn begin(&self, status: u16, headers: &Value, length: Length) -> Result<(), String> {
        let mut head = Vec::with_capacity(256);
        write_head(&mut head, status, headers, length, self.keep_alive)?;
        let mut stream = lock(&self.conn.stream);
        let _ = stream.write_all(&head);
        let _ = stream.flush();
        Ok(())
    }

    fn plain(&self, status: u16, body: &str) -> u16 {
        let _ = self.write(status, body.as_bytes(), &super::around::around());
        status
    }

    fn failed(&self, message: &str) -> u16 {
        tell(message, &[]);
        self.plain(500, INTERNAL_ERROR)
    }
}

fn answer(vm: &mut Vm, handler: &Value, request: Value, asked: Asked, hub: &Hub) -> u16 {
    super::around::begin();
    let returned = vm.call(handler.clone(), vec![request]);
    until(None);
    let returned = match returned {
        Ok(value) => value,
        Err(error) => {
            if let Some(status) = refused(&error.message) {
                if status >= 500 {
                    raised(&error);
                }
                return asked.plain(status, &error.message);
            }
            raised(&error);
            return asked.plain(500, INTERNAL_ERROR);
        }
    };
    let (status, body, headers) = match response_parts(&returned) {
        Ok(response) => response,
        Err(message) => return asked.failed(&message),
    };
    let written = match &body {
        Value::Str(text) => asked.write(status, text.as_bytes(), &headers),
        Value::Bytes(bytes) => asked.write(status, bytes, &headers),
        special => return answer_with(vm, special, status, &headers, asked, hub),
    };
    match written {
        Ok(()) => status,
        Err(message) => asked.failed(&message),
    }
}

fn answer_with(
    vm: &mut Vm,
    body: &Value,
    status: u16,
    headers: &Value,
    mut asked: Asked,
    hub: &Hub,
) -> u16 {
    let conn = asked.conn;
    let stream = &conn.stream;
    if let Some(handler) = marker(body, "khipu_websocket") {
        let protocol = match marker(body, "khipu_options").and_then(|o| marker(&o, "protocol")) {
            Some(Value::Str(name)) => Some(name.to_string()),
            _ => None,
        };
        let Some(upgrade) = asked.upgrade.take() else {
            let version = (Rc::from("sec-websocket-version"), Value::str("13"));
            let text = b"this address only speaks websockets";
            let _ = asked.write(426, text, &Value::record(vec![version]));
            return 426;
        };
        if let Some(name) = protocol
            .as_ref()
            .filter(|name| !upgrade.protocols.contains(name))
        {
            return asked.failed(&format!(
                "the client did not offer the websocket protocol '{name}'"
            ));
        }
        let stream = Arc::clone(stream);
        websocket(stream, conn.fd, handler, protocol, upgrade, hub);
        return 101;
    }
    if let Some(producer) = marker(body, "khipu_stream") {
        if let Err(message) = asked.begin(status, headers, Length::Chunked) {
            return asked.failed(&message);
        }
        return if asked.bare || stream_response(stream, vm, producer) {
            status
        } else {
            500
        };
    }
    if let Some(Value::Channel(events)) = marker(body, "khipu_events") {
        if asked.bare {
            let _ = asked.begin(status, headers, Length::Open);
            return status;
        }
        let begun = if crate::record::replaying() {
            Ok(())
        } else {
            let mut head = Vec::new();
            write_head(&mut head, status, headers, Length::Open, false).and_then(|()| {
                let ticket = Ticket::new(&hub.open);
                let (fd, wait) = (conn.fd, hub.limits.request_timeout);
                let listener = super::events::begin(stream, ticket, wait, &head, &events)?;
                hub.park(Entry::Events(fd, Arc::downgrade(&listener), Instant::now()));
                Ok(())
            })
        };
        return match begun {
            Ok(()) => status,
            Err(message) => asked.failed(&message),
        };
    }
    if let Some(Value::Str(path)) = marker(body, "khipu_file") {
        let place = |name: &str| match marker(body, name) {
            Some(Value::Number(place)) => place as usize,
            _ => 0,
        };
        let range = place("start")..place("end");
        let length = Length::Known(range.len());
        let begun = crate::allow::file(&path);
        if let Err(message) = begun.and_then(|()| asked.begin(status, headers, length)) {
            return asked.failed(&message);
        }
        if !asked.bare
            && !crate::record::replaying()
            && let Err(message) = send_file(stream, &path, range)
        {
            tell(&message, &[]);
            lock(stream).close();
        }
        return status;
    }
    asked.failed("a handler must return a Response with a string or bytes body")
}

fn scraped(conn: &Conn, keep_alive: bool) -> u16 {
    let headers = Value::record(vec![(
        Rc::from("content-type"),
        Value::str("text/plain; version=0.0.4; charset=utf-8"),
    )]);
    let body = crate::metrics::render();
    match write_response(
        lock(&conn.stream).as_mut(),
        200,
        body.as_bytes(),
        &headers,
        keep_alive,
    ) {
        Ok(()) => 200,
        Err(_) => 500,
    }
}

const NEXT_REQUEST: Duration = Duration::from_millis(1);

pub(super) struct Job {
    since: Instant,
    conn: Conn,
    incoming: Raw,
    keep_alive: bool,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Job>,
    taken: u64,
    coming: usize,
    idle: usize,
    least: usize,
    leaving: usize,
    parked: Vec<Sender<Turn>>,
    closed: bool,
}

struct Turn {
    task: u64,
    seat: Seat,
    packed: Arc<crate::task::Graph>,
}

#[derive(Default)]
pub(super) struct Jobs {
    queue: Mutex<Queue>,
    ready: Condvar,
    room: Condvar,
}

impl Jobs {
    fn put(&self, job: Job) {
        lock(&self.queue).waiting.push_back(job);
        self.ready.notify_one();
    }

    fn arrived(&self) {
        lock(&self.queue).coming -= 1;
    }

    fn take(&self) -> Option<Job> {
        let mut queue = lock(&self.queue);
        loop {
            queue.least = queue.least.min(queue.idle);
            if let Some(job) = queue.waiting.pop_front() {
                queue.taken += 1;
                drop(queue);
                self.room.notify_one();
                return Some(job);
            }
            if queue.closed {
                return None;
            }
            if queue.leaving > 0 {
                queue.leaving -= 1;
                return None;
            }
            queue.idle += 1;
            queue = self
                .ready
                .wait(queue)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            queue.idle -= 1;
        }
    }
}

struct Crew<'a> {
    handler: &'a Value,
    hub: &'a Arc<Hub>,
    jobs: Arc<Jobs>,
    packed: Option<Arc<crate::task::Graph>>,
    first: usize,
    size: usize,
    most: usize,
    full: Option<crate::task::Idle>,
    taken: (u64, Instant),
    used: Option<(Instant, Duration)>,
    copies: usize,
    quiet: Duration,
    counted: Instant,
}

impl<'a> Crew<'a> {
    fn new(handler: &'a Value, hub: &'a Arc<Hub>) -> Crew<'a> {
        Crew {
            handler,
            hub,
            jobs: Arc::default(),
            packed: None,
            first: 0,
            size: 0,
            most: 0,
            full: None,
            taken: (0, Instant::now()),
            used: None,
            copies: MAX_COPIES,
            quiet: QUIET,
            counted: Instant::now(),
        }
    }

    fn start(&mut self, tasks: &[u64]) -> std::io::Result<()> {
        let packed = self
            .packed
            .get_or_insert_with(|| Arc::new(Ready::pack(self.handler)));
        for &task in tasks {
            let turn = Turn {
                task,
                seat: Seat::reserve(),
                packed: Arc::clone(packed),
            };
            let parked = {
                let mut queue = lock(&self.jobs.queue);
                queue.coming += 1;
                queue.parked.pop()
            };
            if let Some(parked) = parked {
                parked.send(turn).expect("a parked thread waits");
            } else {
                let (jobs, hub) = (Arc::clone(&self.jobs), Arc::clone(self.hub));
                std::thread::Builder::new()
                    .name("khipu-http".to_string())
                    .stack_size(crate::STACK_SIZE)
                    .spawn(move || http_worker(turn, &jobs, &hub))
                    .inspect_err(|_| self.jobs.arrived())?;
            }
            self.size += 1;
        }
        Ok(())
    }

    fn settle(&mut self) {
        self.first = self.size;
        let copy = self.packed.take().map_or(0, |packed| packed.size());
        self.most = self.hub.limits.max_handlers.unwrap_or_else(|| {
            let more = (self.copies / copy.max(1)).saturating_sub(1);
            MAX_HANDLERS.max(self.size).min(self.size + more)
        });
        self.full = (self.size >= self.most).then(crate::task::Idle::begin);
    }

    fn missing(&mut self) -> usize {
        let now = Instant::now();
        let queue = lock(&self.jobs.queue);
        if queue.taken != self.taken.0 {
            self.taken = (queue.taken, now);
        }
        let late = queue
            .waiting
            .front()
            .is_some_and(|job| now >= job.since + PATIENCE);
        let short = queue
            .waiting
            .len()
            .saturating_sub(queue.idle + queue.coming);
        drop(queue);
        if !late || short == 0 {
            self.used = None;
            return 0;
        }
        if now >= self.taken.1 + PATIENCE {
            return short;
        }
        let Some((since, before)) = self.used else {
            self.used = Some((now, crate::poll::processor_time()));
            return 0;
        };
        let passed = now - since;
        if passed < TICK {
            return 0;
        }
        let used = crate::poll::processor_time();
        self.used = Some((now, used));
        let cores = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        if (used.saturating_sub(before)).as_secs_f64() < 0.8 * cores as f64 * passed.as_secs_f64() {
            short.min(self.size)
        } else {
            0
        }
    }

    fn wait_for_room(&mut self) {
        let queue = lock(&self.jobs.queue);
        if queue.taken != self.taken.0 {
            self.taken = (queue.taken, Instant::now());
        }
        let full = |queue: &mut Queue| queue.waiting.len() >= 2 * self.size;
        drop(self.jobs.room.wait_timeout_while(queue, PATIENCE, full));
    }

    fn grow(&mut self) {
        if self.size >= self.most {
            return;
        }
        let more = self.missing().min(self.most - self.size);
        if more == 0 {
            return;
        }
        let tasks: Vec<u64> = (0..more).map(|_| crate::task::next_id()).collect();
        let _ = crate::record::ordered("handlers", |_| {
            (
                Ok(Value::None),
                serde_json::json!({ "workers": tasks, "more": true }),
            )
        });
        if let Err(error) = self.start(&tasks) {
            self.most = self.size;
            crate::log::write(
                crate::log::ERROR,
                &format!("could not start more than {} handlers: {error}", self.size),
                &[],
            );
        }
        if self.size >= self.most {
            self.full = Some(crate::task::Idle::begin());
        }
    }

    fn shrink(&mut self) {
        if self.counted.elapsed() < self.quiet {
            return;
        }
        self.counted = Instant::now();
        let mut queue = lock(&self.jobs.queue);
        let leaving = queue.least.min(self.size - self.first);
        queue.leaving += leaving;
        queue.least = queue.idle - leaving.min(queue.idle);
        drop(queue);
        if leaving > 0 {
            self.size -= leaving;
            self.full = None;
            self.jobs.ready.notify_all();
        } else {
            self.packed = None;
        }
    }

    fn turn_away(&self) {
        let mut late = Vec::new();
        let now = Instant::now();
        let mut queue = lock(&self.jobs.queue);
        while let Some(job) = queue.waiting.front()
            && now > job.since + self.hub.limits.wait_timeout
        {
            late.extend(queue.waiting.pop_front());
        }
        drop(queue);
        if late.is_empty() {
            return;
        }
        self.hub.queued.fetch_sub(late.len(), Ordering::SeqCst);
        crate::log::write(
            crate::log::ERROR,
            &format!(
                "requests answered 503 because no handler was free within {} s: {}",
                self.hub.limits.wait_timeout.as_secs_f64(),
                late.len()
            ),
            &[],
        );
        let count = late.len();
        for job in late {
            if crate::metrics::recording() {
                crate::metrics::started();
                let method = job.incoming.text(&job.incoming.head.method);
                crate::metrics::finished(method, 503, (now - job.since).as_secs_f64());
            }
            job.conn.reject(BUSY);
        }
        ACTIVE.fetch_sub(count, Ordering::SeqCst);
    }

    fn finish(self, max: Duration) {
        {
            let mut queue = lock(&self.jobs.queue);
            queue.closed = true;
            queue.parked.clear();
        }
        self.jobs.ready.notify_all();
        drain(max);
    }
}

fn upgrade(incoming: &Raw, leftover: impl FnOnce() -> Vec<u8>) -> Option<Upgrade> {
    let found = incoming.headers();
    upgrade_key(incoming.text(&incoming.head.method), &found).map(|key| Upgrade {
        key,
        leftover: leftover(),
        protocols: offered(&found, "sec-websocket-protocol"),
        deflate: offers_deflate(&offered(&found, "sec-websocket-extensions").join(",")),
    })
}

fn handle(job: Job, vm: &mut Vm, handler: &Value, request_def: Option<&Rc<StructDef>>, hub: &Hub) {
    let Job {
        mut conn,
        mut incoming,
        mut keep_alive,
        ..
    } = job;
    let limits = hub.limits;
    lock(&conn.stream).wait(Some(limits.request_timeout));
    loop {
        let (upgrade, id, ip) = {
            let found = incoming.headers();
            let ip = Value::text(client(conn.peer, &found, &hub.trusted).to_string());
            let id = crate::log::request_id(
                found
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("x-request-id"))
                    .map(|(_, value)| *value),
            );
            let upgrade = upgrade(&incoming, || std::mem::take(&mut conn.buf));
            (upgrade, id, ip)
        };
        let _spool = incoming.spool.clone();
        let method = incoming.text(&incoming.head.method);
        let path = super::request::split_target(incoming.text(&incoming.head.target)).0;
        let access =
            crate::log::requests().then(|| (crate::log::asked(method, path), Instant::now()));
        let scrape = method == "GET" && crate::metrics::exposed(path);
        let metered = (!scrape && crate::metrics::recording()).then(|| {
            crate::metrics::started();
            (method.to_string(), Instant::now())
        });
        crate::log::enter(Some(Arc::clone(&id)));
        let _answering = Answering::new(Arc::clone(&id));
        let more = keep_alive
            && upgrade.is_none()
            && conn.served + 1 < limits.max_requests
            && !is_shutdown();
        let status = if scrape {
            scraped(&conn, more)
        } else {
            crate::record::asked(|| {
                serde_json::json!({
                    "raw": crate::encoding::base64(&incoming.whole()),
                    "id": &*id,
                    "ip": ip.to_string(),
                })
            });
            let bare = method == "HEAD";
            let request = build_request(request_def, incoming, &id, ip);
            let asked = Asked {
                conn: &conn,
                keep_alive: more,
                bare,
                upgrade,
            };
            let status = answer(vm, handler, request, asked, hub);
            crate::record::did("answered");
            status
        };
        if let Some((method, started)) = metered {
            crate::metrics::finished(&method, status, started.elapsed().as_secs_f64());
        }
        if let Some((fields, started)) = access {
            let ms = (started.elapsed().as_secs_f64() * 1e6).round() / 1e3;
            crate::log::served(fields, status, ms);
        }
        crate::log::enter(None);
        conn.served += 1;
        if !more || Arc::strong_count(&conn.stream) > 1 {
            break;
        }
        if conn.buf.is_empty()
            && hub.queued.load(Ordering::SeqCst) == 0
            && (lock(&conn.stream).linger(NEXT_REQUEST)
                || crate::poll::readable(conn.fd, NEXT_REQUEST))
        {
            read_into(&conn.stream, &mut conn.buf, limits.ahead());
        }
        match parse_request(&conn.buf, &limits) {
            Parsed::Request(head, alive, used) => {
                incoming = Raw {
                    buf: take_request(&mut conn.buf, used),
                    head,
                    spool: None,
                };
                conn.invited = false;
                keep_alive = alive;
            }
            Parsed::Bad => {
                conn.reject(BAD_REQUEST);
                break;
            }
            begun => {
                if let Parsed::Begun(head, _) = begun {
                    conn.invite(&head);
                }
                lock(&conn.stream).wait(None);
                conn.since = Instant::now();
                conn.started = (!conn.buf.is_empty()).then_some(conn.since);
                hub.park(Entry::Http(conn));
                break;
            }
        }
    }
    ACTIVE.fetch_sub(1, Ordering::SeqCst);
}

struct Ready {
    vm: Vm,
    handler: Value,
    request_def: Option<Rc<StructDef>>,
}

impl Ready {
    fn pack(handler: &Value) -> crate::task::Graph {
        let request = match handler {
            Value::Function(closure) => struct_def(&closure.globals, "Request"),
            _ => None,
        };
        let request = request.map_or(Value::None, Value::StructDef);
        crate::task::pack(&[handler.clone(), request])
    }

    fn new(packed: &crate::task::Graph) -> Ready {
        let mut values = crate::task::unpack(packed);
        let request_def = match values.pop() {
            Some(Value::StructDef(def)) => Some(def),
            _ => None,
        };
        let handler = values.remove(0);
        let mut vm = Vm::task(&crate::task::program_dir());
        vm.preemptive = false;
        if let Value::Function(closure) = &handler {
            vm.globals = Rc::clone(&closure.globals);
        }
        Ready {
            vm,
            handler,
            request_def,
        }
    }

    fn end(self) {
        drop(self);
        crate::gc::collect();
    }
}

fn http_worker(mut turn: Turn, jobs: &Jobs, hub: &Arc<Hub>) {
    loop {
        take_part(turn, jobs, hub);
        if !crate::native::installed() {
            return;
        }
        crate::kept::forget_all();
        let (parked, next) = channel();
        {
            let mut queue = lock(&jobs.queue);
            if queue.closed {
                return;
            }
            queue.parked.push(parked);
        }
        turn = match next.recv() {
            Ok(turn) => turn,
            Err(_) => return,
        };
    }
}

fn take_part(turn: Turn, jobs: &Jobs, hub: &Arc<Hub>) {
    let Turn { task, seat, packed } = turn;
    seat.take();
    crate::record::serve_as(task);
    let mut ready = Ready::new(&packed);
    drop(packed);
    jobs.arrived();
    while let Some(job) = jobs.take() {
        hub.queued.fetch_sub(1, Ordering::SeqCst);
        handle(
            job,
            &mut ready.vm,
            &ready.handler,
            ready.request_def.as_ref(),
            hub,
        );
    }
    ready.end();
}

pub(super) enum Entry {
    Http(Conn),
    Socket(Open),
    Events(RawFd, Weak<Listener>, Instant),
}

impl Entry {
    fn fd(&self) -> RawFd {
        match self {
            Entry::Http(conn) => conn.fd,
            Entry::Socket(open) => open.socket.fd,
            Entry::Events(fd, ..) => *fd,
        }
    }

    fn expired(&self, now: Instant, limits: &Limits) -> bool {
        match self {
            Entry::Http(conn) => match conn.started {
                None if conn.served == 0 => now > conn.since + limits.read_timeout,
                None => now > conn.since + limits.idle_timeout,
                Some(started) => {
                    now > started + limits.request_timeout || now > conn.since + limits.read_timeout
                }
            },
            Entry::Socket(open) if open.held => {
                open.socket.closed.load(Ordering::SeqCst)
                    || crate::task::pending(&open.channel) < SOCKET_QUEUE / 2
            }
            Entry::Socket(open) => now > open.reader.since + open.reader.timeout,
            Entry::Events(_, listener, since) => {
                now > *since + HEARTBEAT || listener.upgrade().is_none_or(|l| l.gone())
            }
        }
    }
}

pub(super) struct Hub {
    poller: crate::poll::Poller,
    pub(super) entries: Mutex<HashMap<u64, Entry>>,
    next: AtomicU64,
    again: Mutex<Vec<u64>>,
    queued: std::sync::atomic::AtomicUsize,
    pub(super) open: Arc<std::sync::atomic::AtomicUsize>,
    pub(super) limits: Limits,
    pub(super) trusted: Vec<IpAddr>,
}

const LISTENER: u64 = 0;
const WAITING: libc::c_int = 4096;
const TICK: Duration = Duration::from_millis(50);
const PATIENCE: Duration = Duration::from_millis(5);
const QUIET: Duration = Duration::from_secs(10);

impl Hub {
    pub(super) fn new(limits: Limits) -> Result<Hub, String> {
        Ok(Hub {
            poller: crate::poll::Poller::new()
                .map_err(|error| format!("cannot start the event loop: {error}"))?,
            entries: Mutex::new(HashMap::new()),
            next: AtomicU64::new(LISTENER + 1),
            again: Mutex::default(),
            queued: std::sync::atomic::AtomicUsize::new(0),
            open: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            limits,
            trusted: Vec::new(),
        })
    }

    pub(super) fn hold(&self, entry: Entry) -> u64 {
        let token = self.next.fetch_add(1, Ordering::Relaxed);
        lock(&self.entries).insert(token, entry);
        token
    }

    pub(super) fn park(&self, entry: Entry) {
        let token = self.next.fetch_add(1, Ordering::Relaxed);
        let fd = entry.fd();
        lock(&self.entries).insert(token, entry);
        if self.poller.arm(fd, token).is_err() {
            lock(&self.entries).remove(&token);
        }
    }

    fn queue(&self, mut conn: Conn, incoming: Raw, keep_alive: bool, jobs: &Jobs) {
        conn.started = None;
        conn.invited = false;
        ACTIVE.fetch_add(1, Ordering::SeqCst);
        self.queued.fetch_add(1, Ordering::SeqCst);
        jobs.put(Job {
            since: Instant::now(),
            conn,
            incoming,
            keep_alive,
        });
    }

    fn fill(&self, mut conn: Conn, jobs: &Jobs) {
        let Some(mut filling) = conn.filling.take() else {
            return;
        };
        let filled = filling.read(&conn.stream);
        conn.since = Instant::now();
        match filled {
            Ok(Filled::Whole) => {
                let (head, keep_alive, spool) = filling.done();
                let incoming = Raw {
                    buf: std::mem::take(&mut conn.buf),
                    head,
                    spool: Some(spool),
                };
                self.queue(conn, incoming, keep_alive, jobs);
            }
            Ok(Filled::Gone) => conn.reject(BAD_REQUEST),
            Ok(Filled::Later) => {
                conn.filling = Some(filling);
                self.park(Entry::Http(conn));
            }
            Ok(Filled::Again) => {
                conn.filling = Some(filling);
                let token = self.hold(Entry::Http(conn));
                lock(&self.again).push(token);
            }
            Err(error) => conn.fail(&error),
        }
    }

    pub(super) fn readable(&self, entry: Entry, jobs: &Jobs) {
        let now = Instant::now();
        match entry {
            Entry::Http(conn) if conn.filling.is_some() => self.fill(conn, jobs),
            Entry::Http(mut conn) => {
                let before = conn.buf.len();
                let open = read_into(&conn.stream, &mut conn.buf, self.limits.ahead());
                if conn.buf.len() > before {
                    conn.since = now;
                    conn.started.get_or_insert(now);
                }
                match parse_request(&conn.buf, &self.limits) {
                    Parsed::Request(head, keep_alive, used) => {
                        let incoming = Raw {
                            buf: take_request(&mut conn.buf, used),
                            head,
                            spool: None,
                        };
                        self.queue(conn, incoming, keep_alive, jobs);
                    }
                    Parsed::Bad => conn.reject(BAD_REQUEST),
                    Parsed::Begun(head, keep_alive) if open => {
                        conn.invite(&head);
                        if head.body.len() <= IN_MEMORY {
                            return self.park(Entry::Http(conn));
                        }
                        match Filling::start(&mut conn.buf, head, keep_alive) {
                            Ok(filling) => {
                                conn.filling = Some(filling);
                                self.fill(conn, jobs);
                            }
                            Err(error) => conn.fail(&error),
                        }
                    }
                    Parsed::Begun(..) => conn.reject(BAD_REQUEST),
                    Parsed::Incomplete if open => self.park(Entry::Http(conn)),
                    Parsed::Incomplete if conn.buf.is_empty() => {}
                    Parsed::Incomplete => conn.reject(BAD_REQUEST),
                }
            }
            Entry::Events(fd, listener, since) => {
                if let Some(open) = listener.upgrade() {
                    match open.heard() {
                        Some(_held) => self.park(Entry::Events(fd, listener, since)),
                        None => open.leave(),
                    }
                }
            }
            Entry::Socket(mut open) => {
                let before = open.reader.buf.len();
                let cap = open.reader.max + 14;
                let alive = read_into(&open.socket.stream, &mut open.reader.buf, cap);
                if open.reader.buf.len() > before {
                    open.reader.since = now;
                    open.reader.pinged = false;
                }
                open.heard(self, alive);
            }
        }
    }

    pub(super) fn sweep(&self) {
        let now = Instant::now();
        let expired: Vec<Entry> = {
            let mut entries = lock(&self.entries);
            let tokens: Vec<u64> = entries
                .iter()
                .filter(|(_, entry)| entry.expired(now, &self.limits))
                .map(|(token, _)| *token)
                .collect();
            tokens
                .iter()
                .filter_map(|token| entries.remove(token))
                .collect()
        };
        for entry in expired {
            match entry {
                Entry::Http(conn) if conn.buf.is_empty() => {}
                Entry::Http(conn) => conn.reject(BAD_REQUEST),
                Entry::Events(fd, listener, _) => {
                    if let Some(open) = listener.upgrade() {
                        open.beat();
                        if let Some(_held) = open.stream() {
                            self.park(Entry::Events(fd, listener, now));
                        }
                    }
                }
                Entry::Socket(open) if open.socket.closed.load(Ordering::SeqCst) => {}
                Entry::Socket(mut open) if open.held => {
                    open.held = false;
                    open.reader.since = now;
                    open.heard(self, true);
                }
                Entry::Socket(open) if open.reader.pinged => {
                    open.socket.shut(Some(&1001u16.to_be_bytes()), false);
                }
                Entry::Socket(mut open) => {
                    if open.socket.write(0x9, b"", false).is_err() {
                        open.socket.shut(None, false);
                        continue;
                    }
                    open.reader.pinged = true;
                    open.reader.since = now;
                    self.park(Entry::Socket(open));
                }
            }
        }
    }

    fn full(&self) -> bool {
        self.open.load(Ordering::SeqCst) >= self.limits.max_connections
    }

    fn accept(&self, listener: &TcpListener, tls: Option<&Arc<rustls::ServerConfig>>) {
        while !self.full() {
            let (tcp, peer) = match listener.accept() {
                Ok((tcp, peer)) => (tcp, peer.ip()),
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => return,
                Err(error) => {
                    crate::log::write(
                        crate::log::ERROR,
                        &format!("could not accept a connection: {error}"),
                        &[],
                    );
                    std::thread::sleep(Duration::from_millis(1));
                    return;
                }
            };
            if is_shutdown() || tcp.set_nonblocking(true).is_err() {
                continue;
            }
            let fd = tcp.as_raw_fd();
            let tcp = Patient {
                tcp,
                wait: None,
                lingers: None,
            };
            let stream: Box<dyn Stream> = match tls {
                Some(config) => match rustls::ServerConnection::new(Arc::clone(config)) {
                    Ok(conn) => Box::new(rustls::StreamOwned::new(conn, tcp)),
                    Err(error) => {
                        crate::log::write(
                            crate::log::ERROR,
                            &format!("TLS handshake setup failed: {error}"),
                            &[],
                        );
                        continue;
                    }
                },
                None => Box::new(tcp),
            };
            let ticket = Ticket::new(&self.open);
            self.park(Entry::Http(Conn::new(ticket, peer, stream, fd)));
        }
    }

    fn run(
        &self,
        listener: &TcpListener,
        crew: &mut Crew,
        tls: Option<&Arc<rustls::ServerConfig>>,
        flag: &AtomicBool,
    ) {
        let listening = listener.as_raw_fd();
        let _ = self.poller.arm(listening, LISTENER);
        let mut tokens = Vec::new();
        let mut swept = Instant::now();
        let mut accepting = true;
        while !flag.load(Ordering::SeqCst) {
            tokens.clear();
            let again = std::mem::take(&mut *lock(&self.again));
            let wait = if !again.is_empty() {
                Duration::ZERO
            } else if self.queued.load(Ordering::SeqCst) > 0 {
                PATIENCE
            } else {
                TICK
            };
            if self.poller.wait(&mut tokens, wait).is_err() {
                std::thread::sleep(TICK);
            }
            tokens.extend(again);
            for &token in &tokens {
                if token == LISTENER {
                    self.accept(listener, tls);
                    accepting = !self.full();
                    if accepting {
                        let _ = self.poller.arm(listening, LISTENER);
                    }
                    continue;
                }
                let entry = lock(&self.entries).remove(&token);
                if let Some(entry) = entry {
                    self.readable(entry, &crew.jobs);
                }
            }
            if self.queued.load(Ordering::SeqCst) > 0 {
                crew.wait_for_room();
                crew.grow();
            }
            if swept.elapsed() >= TICK {
                self.sweep();
                crew.shrink();
                crew.turn_away();
                swept = Instant::now();
                if !accepting && !self.full() {
                    accepting = true;
                    let _ = self.poller.arm(listening, LISTENER);
                }
            }
        }
        let left: Vec<Entry> = lock(&self.entries)
            .drain()
            .map(|(_, entry)| entry)
            .collect();
        for entry in left {
            match entry {
                Entry::Socket(open) => open.socket.shut(Some(&1001u16.to_be_bytes()), false),
                Entry::Events(_, listener, _) => {
                    if let Some(listener) = listener.upgrade() {
                        listener.leave();
                    }
                }
                Entry::Http(_) => {}
            }
        }
    }
}

pub fn serve(args: &[Value]) -> Result<Value, String> {
    let port = match &args[0] {
        Value::Number(n) if n.fract() == 0.0 && (1.0..=65535.0).contains(n) => *n as u16,
        other => {
            return Err(format!(
                "Http.serve needs a port from 1 to 65535, got {other}"
            ));
        }
    };
    let handler = args
        .get(1)
        .cloned()
        .ok_or("Http.serve needs a handler".to_string())?;
    match &handler {
        Value::Function(_) | Value::Native(_) => {}
        _ => return Err("Http.serve needs a function to handle requests".to_string()),
    }
    let trusted = trusted_from(args.get(2))?;
    let limits = limits_from(args.get(2));
    start_pool(|| Ok(None), handler, limits, trusted, port, "http")
}

fn bind(port: u16) -> Result<TcpListener, String> {
    crate::allow::serve(port)?;
    let failed = |error| format!("cannot listen on port {port}: {error}");
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(failed)?;
    // SAFETY: the descriptor belongs to `listener`, which is alive; a second `listen` only
    // changes how many connections may wait, std asks for 128.
    if unsafe { libc::listen(listener.as_raw_fd(), WAITING) } != 0 {
        return Err(failed(std::io::Error::last_os_error()));
    }
    Ok(listener)
}

pub fn serve_tls(args: &[Value]) -> Result<Value, String> {
    let port = match &args[0] {
        Value::Number(n) if n.fract() == 0.0 && (1.0..=65535.0).contains(n) => *n as u16,
        other => {
            return Err(format!(
                "Http.serve_tls needs a port from 1 to 65535, got {other}"
            ));
        }
    };
    let cert_path = text(&args[1], "Http.serve_tls")?.to_string();
    let key_path = text(&args[2], "Http.serve_tls")?.to_string();
    let handler = args
        .get(3)
        .cloned()
        .ok_or("Http.serve_tls needs a handler".to_string())?;
    match &handler {
        Value::Function(_) | Value::Native(_) => {}
        _ => return Err("Http.serve_tls needs a function to handle requests".to_string()),
    }
    let tls = || {
        crate::allow::file(&cert_path)?;
        crate::allow::file(&key_path)?;
        let certs = {
            use rustls::pki_types::pem::PemObject;
            rustls::pki_types::CertificateDer::pem_file_iter(&cert_path)
                .map_err(|error| format!("cannot read certificate {cert_path}: {error}"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|error| format!("cannot read certificate {cert_path}: {error}"))?
        };
        let key = {
            use rustls::pki_types::pem::PemObject;
            rustls::pki_types::PrivateKeyDer::from_pem_file(&key_path)
                .map_err(|error| format!("cannot read key {key_path}: {error}"))?
        };
        let config = rustls::ServerConfig::builder_with_provider(super::tls::crypto())
            .with_safe_default_protocol_versions()
            .map_err(|error| format!("cannot build TLS config: {error}"))?
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|error| format!("cannot build TLS config: {error}"))?;
        Ok(Some(Arc::new(config)))
    };
    start_pool(tls, handler, Limits::default(), Vec::new(), port, "https")
}

thread_local! {
    static SKIPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn skip_serving(skip: bool) {
    SKIPPED.set(skip);
}

const WORKERS_PER_CORE: usize = 2;
const MIN_WORKERS: usize = 4;
const MAX_WORKERS: usize = 64;
const DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

static SHUTDOWN_ARC: std::sync::OnceLock<std::sync::Arc<std::sync::atomic::AtomicBool>> =
    std::sync::OnceLock::new();
pub(super) static ACTIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn shutdown_flag() -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    SHUTDOWN_ARC
        .get_or_init(|| std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)))
        .clone()
}

#[must_use]
pub fn is_shutdown() -> bool {
    SHUTDOWN_ARC
        .get()
        .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::SeqCst))
}

pub fn forget_shutdown() {
    shutdown_flag().store(false, std::sync::atomic::Ordering::SeqCst);
}

pub fn begin_shutdown() {
    shutdown_flag().store(true, std::sync::atomic::Ordering::SeqCst);
}

static ANSWERING: Mutex<Vec<Arc<str>>> = Mutex::new(Vec::new());
static EXITING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(super) struct Answering(Arc<str>);

impl Answering {
    pub(super) fn new(id: Arc<str>) -> Self {
        lock(&ANSWERING).push(Arc::clone(&id));
        Answering(id)
    }
}

impl Drop for Answering {
    fn drop(&mut self) {
        let mut answering = lock(&ANSWERING);
        if let Some(at) = answering.iter().position(|id| Arc::ptr_eq(id, &self.0)) {
            answering.swap_remove(at);
        }
    }
}

pub fn drain(max: Duration) {
    wait_until(max, || 0);
}

pub fn drain_for_exit(max: Duration) {
    let own = crate::log::current()
        .is_some_and(|own| lock(&ANSWERING).iter().any(|id| Arc::ptr_eq(id, &own)));
    EXITING.fetch_add(usize::from(own), std::sync::atomic::Ordering::SeqCst);
    wait_until(max, || EXITING.load(std::sync::atomic::Ordering::SeqCst));
}

fn wait_until(max: Duration, left: impl Fn() -> usize) {
    let start = Instant::now();
    while ACTIVE.load(std::sync::atomic::Ordering::SeqCst) > left() && start.elapsed() < max {
        std::thread::sleep(Duration::from_millis(10));
    }
    crate::log::settle(max.saturating_sub(start.elapsed()));
}

fn start_pool(
    tls: impl FnOnce() -> Result<Option<Arc<rustls::ServerConfig>>, String>,
    handler: Value,
    limits: Limits,
    trusted: Vec<IpAddr>,
    port: u16,
    scheme: &str,
) -> Result<Value, String> {
    if crate::record::replaying() {
        return replay_pool(&handler, limits, port, scheme);
    }
    if SKIPPED.get() {
        eprintln!("not serving {scheme} on port {port}: khipu test does not start servers");
        return Ok(Value::None);
    }
    let opened = tls().and_then(|tls| {
        let listener = bind(port)?;
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("cannot listen on port {port}: {error}"))?;
        Ok((tls, listener))
    });
    let (tls, listener) = match opened {
        Ok(opened) => opened,
        Err(error) => return crate::record::taken("serve", || Err(error)),
    };
    let mut hub = Hub::new(limits)?;
    hub.trusted = trusted;
    let hub = Arc::new(hub);
    let flag = shutdown_flag();
    let _ = signal_hook::flag::register(signal_hook::consts::SIGINT, flag.clone());
    let _ = signal_hook::flag::register(signal_hook::consts::SIGTERM, flag.clone());
    println!("listening on {scheme}://localhost:{port}");
    let workers = std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .saturating_mul(WORKERS_PER_CORE)
        .clamp(MIN_WORKERS, MAX_WORKERS)
        .min(limits.max_handlers.unwrap_or(MAX_HANDLERS));
    let tasks: Vec<u64> = (0..workers).map(|_| crate::task::next_id()).collect();
    crate::record::ordered("serve", |_| {
        (Ok(Value::None), serde_json::json!({ "workers": tasks }))
    })?;
    let mut crew = Crew::new(&handler, &hub);
    crew.start(&tasks)
        .expect("could not start a request worker");
    crew.settle();
    crate::task::serving(|| hub.run(&listener, &mut crew, tls.as_ref(), &flag));
    crew.finish(DRAIN_TIMEOUT);
    crate::record::did("served");
    Ok(Value::None)
}

fn replay_pool(handler: &Value, limits: Limits, port: u16, scheme: &str) -> Result<Value, String> {
    let hub = Arc::new(Hub::new(limits)?);
    crate::record::serving(|detail| {
        if detail["more"].is_null() {
            println!("listening on {scheme}://localhost:{port}");
        }
        let tasks = detail["workers"].as_array().into_iter().flatten();
        let packed = Arc::new(Ready::pack(handler));
        for task in tasks.filter_map(serde_json::Value::as_u64) {
            let packed = Arc::clone(&packed);
            let hub = Arc::clone(&hub);
            let seat = Seat::reserve();
            std::thread::Builder::new()
                .name("khipu-http".to_string())
                .stack_size(crate::STACK_SIZE)
                .spawn(move || replay_worker(task, &seat, packed, &hub))
                .expect("could not start a request worker");
        }
    })
}

struct Nowhere;

impl std::io::Read for Nowhere {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        Ok(0)
    }
}

impl std::io::Write for Nowhere {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Stream for Nowhere {
    fn tcp(&self) -> &std::net::TcpStream {
        unreachable!("a replayed request has no socket")
    }

    fn close(&mut self) {}

    fn wait(&mut self, _: Option<Duration>) {}
}

fn replay_worker(task: u64, seat: &Seat, packed: Arc<crate::task::Graph>, hub: &Hub) {
    seat.take();
    crate::record::serve_as(task);
    let mut ready = Ready::new(&packed);
    drop(packed);
    loop {
        let request = crate::record::asked(|| serde_json::Value::Null);
        let raw = request["raw"]
            .as_str()
            .and_then(crate::encoding::base64_decode)
            .unwrap_or_default();
        let Parsed::Request(head, ..) = parse_request(&raw, &hub.limits) else {
            return;
        };
        let incoming = Raw {
            buf: raw,
            head,
            spool: None,
        };
        let peer = IpAddr::from([127, 0, 0, 1]);
        let conn = Conn::new(Ticket::new(&hub.open), peer, Box::new(Nowhere), -1);
        let id: Arc<str> = Arc::from(request["id"].as_str().unwrap_or_default());
        let ip = Value::str(request["ip"].as_str().unwrap_or_default());
        let asked = Asked {
            conn: &conn,
            keep_alive: false,
            bare: false,
            upgrade: upgrade(&incoming, Vec::new),
        };
        crate::log::enter(Some(Arc::clone(&id)));
        let request = build_request(ready.request_def.as_ref(), incoming, &id, ip);
        answer(&mut ready.vm, &ready.handler, request, asked, hub);
        crate::record::did("answered");
        crate::log::enter(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(served: usize) -> Job {
        let raw = b"GET / HTTP/1.1\r\n\r\n".to_vec();
        let Parsed::Request(head, keep_alive, _) = parse_request(&raw, &Limits::default()) else {
            panic!("not parsed");
        };
        let peer = IpAddr::from([127, 0, 0, 1]);
        let mut conn = Conn::new(Ticket::new(&Arc::default()), peer, Box::new(Nowhere), -1);
        conn.served = served;
        Job {
            since: Instant::now(),
            conn,
            incoming: Raw {
                buf: raw,
                head,
                spool: None,
            },
            keep_alive,
        }
    }

    #[test]
    fn a_request_counts_as_running_as_soon_as_it_waits_for_a_worker() {
        let hub = Hub::new(Limits::default()).unwrap();
        let jobs = Jobs::default();
        let mut waiting = job(0).conn;
        waiting.buf = b"GET / HTTP/1.1\r\n\r\n".to_vec();
        hub.readable(Entry::Http(waiting), &jobs);
        assert_eq!(lock(&jobs.queue).waiting.len(), 1);
        let start = Instant::now();
        drain(Duration::from_millis(60));
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
        assert!(start.elapsed() >= Duration::from_millis(60));
    }

    #[test]
    fn jobs_are_taken_in_order_and_all_done_before_the_end() {
        let jobs = Jobs::default();
        (0..5).for_each(|served| jobs.put(job(served)));
        lock(&jobs.queue).closed = true;
        let taken: Vec<usize> = std::iter::from_fn(|| jobs.take())
            .map(|job| job.conn.served)
            .collect();
        assert_eq!(taken, [0, 1, 2, 3, 4]);
        assert!(jobs.take().is_none());
    }

    #[test]
    fn handlers_that_had_nothing_to_do_leave_until_the_first_ones_are_left() {
        let hub = Arc::new(Hub::new(Limits::default()).unwrap());
        let mut crew = Crew::new(&Value::None, &hub);
        crew.quiet = Duration::from_millis(20);
        crew.start(&[1, 2, 3]).unwrap();
        crew.settle();
        crew.start(&[4, 5, 6, 7, 8]).unwrap();
        assert_eq!(crew.size, 8);
        let settled = |crew: &mut Crew, count: usize| {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                crew.shrink();
                let queue = lock(&crew.jobs.queue);
                if crew.size == count && queue.idle == count && queue.leaving == 0 {
                    return;
                }
                drop(queue);
                assert!(Instant::now() < deadline, "{} are left", crew.size);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        settled(&mut crew, 3);
        std::thread::sleep(Duration::from_millis(100));
        settled(&mut crew, 3);
        assert!(crew.packed.is_none());
        assert_eq!(lock(&crew.jobs.queue).parked.len(), 0);
        crew.finish(Duration::ZERO);
    }

    #[test]
    fn a_handler_that_compiled_a_loop_parks_and_is_the_next_to_start() {
        let handler = crate::testing::run(
            "fn handle(r: any) -> any {\n    let total = 0\n    let i = 0\n    while i < 100000 {\n        total = total + i\n        i = i + 1\n    }\n    return total\n}\nhandle",
        );
        let handler = handler.unwrap().unwrap();
        let hub = Arc::new(Hub::new(Limits::default()).unwrap());
        let mut crew = Crew::new(&handler, &hub);
        let wait = |crew: &Crew, done: &dyn Fn(&Queue) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !done(&lock(&crew.jobs.queue)) {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        crew.start(&[1]).unwrap();
        ACTIVE.fetch_add(1, Ordering::SeqCst);
        hub.queued.fetch_add(1, Ordering::SeqCst);
        crew.jobs.put(job(0));
        wait(&crew, &|queue| queue.taken == 1 && queue.idle == 1);
        lock(&crew.jobs.queue).leaving = 1;
        crew.jobs.ready.notify_all();
        wait(&crew, &|queue| queue.parked.len() == 1);
        crew.start(&[2]).unwrap();
        assert_eq!(lock(&crew.jobs.queue).parked.len(), 0);
        wait(&crew, &|queue| queue.idle == 1);
        crew.finish(Duration::ZERO);
    }

    #[test]
    fn large_values_allow_fewer_handlers_wherever_they_are_held() {
        let most = |handler: &Value, max_handlers| {
            let limits = Limits {
                max_handlers,
                ..Limits::default()
            };
            let hub = Arc::new(Hub::new(limits).unwrap());
            let mut crew = Crew::new(handler, &hub);
            crew.copies = 1024 * 1024;
            crew.start(&[1]).unwrap();
            crew.settle();
            let most = crew.most;
            crew.finish(Duration::ZERO);
            most
        };
        let run = |program: &str| crate::testing::run(program).unwrap().unwrap();
        let text = "let kind = \"x\"\nlet large = kind.repeat(2000000)\n";
        let nothing = run("fn handle(r: any) -> any {\n    return r\n}\nhandle");
        assert_eq!(most(&nothing, None), MAX_HANDLERS);
        let root = Value::str(&"x".repeat(2_000_000));
        let global = run(&format!(
            "{text}fn handle(r: any) -> any {{\n    return large\n}}\nhandle"
        ));
        let captured = run(
            "fn make(kind: string) -> any {\n    let large = kind.repeat(2000000)\n    return fn(r: any) -> any {\n        large = large\n        return large\n    }\n}\nmake(\"x\")",
        );
        let some = Value::str(&"x".repeat(100_000));
        for large in [&root, &global, &captured] {
            assert_eq!(most(large, None), 1);
            assert_eq!(most(large, Some(100)), 100);
        }
        assert_eq!(most(&some, None), 10);
    }

    #[test]
    fn a_handler_that_ends_leaves_nothing_of_its_copy() {
        let handler = crate::testing::run(
            "let large = [[1], [2], [3]]\nfn other() -> any {\n    return handle\n}\nfn handle(r: any) -> any {\n    return [other, large]\n}\nhandle",
        );
        let packed = Ready::pack(&handler.unwrap().unwrap());
        std::thread::spawn(move || {
            let ready = Ready::new(&packed);
            assert!(crate::gc::tracked() > 5);
            ready.end();
            assert_eq!(crate::gc::tracked(), 1, "only the built-ins of the thread");
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_stuck_queue_gets_a_handler_for_every_request_that_waits() {
        let hub = Arc::new(Hub::new(Limits::default()).unwrap());
        let mut crew = Crew::new(&Value::None, &hub);
        (0..7).for_each(|_| crew.jobs.put(job(0)));
        crew.wait_for_room();
        std::thread::sleep(2 * PATIENCE);
        assert_eq!(crew.missing(), 7);
    }

    #[test]
    fn a_queue_that_moves_gets_more_handlers_only_while_the_cores_have_time() {
        let hub = Arc::new(Hub::new(Limits::default()).unwrap());
        let mut crew = Crew::new(&Value::None, &hub);
        let deadline = Instant::now() + Duration::from_secs(60);
        crew.size = 1;
        assert_eq!(crew.missing(), 0);
        let mut turns = 0;
        loop {
            crew.jobs.put(job(0));
            crew.jobs.put(job(0));
            std::thread::sleep(Duration::from_millis(1));
            crew.jobs.take().unwrap();
            turns += 1;
            let missing = crew.missing();
            assert!(missing <= 1, "{missing}");
            if missing > 0 {
                break;
            }
            assert!(Instant::now() < deadline);
        }
        assert!(turns > 5, "asked for more after {turns} turns");
    }
}
