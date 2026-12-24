use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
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

#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub(super) max_body: usize,
    pub(super) max_request_head: usize,
    pub(super) max_header_line: usize,
    pub(super) max_headers: usize,
    pub(super) max_requests: usize,
    pub(super) max_connections: usize,
    pub(super) read_timeout: Duration,
    pub(super) idle_timeout: Duration,
    pub(super) request_timeout: Duration,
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
            read_timeout: READ_TIMEOUT,
            idle_timeout: IDLE_TIMEOUT,
            request_timeout: REQUEST_TIMEOUT,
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
        read_timeout,
        idle_timeout: secs(record, "idle_timeout", base.idle_timeout.min(read_timeout)),
        request_timeout: secs(record, "request_timeout", base.request_timeout),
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

pub use super::client::fetch;
pub(super) use super::request::{
    Parsed, Raw, build_request, parse_request, read_request, take_request,
};
pub(super) use super::response::{
    INTERNAL_ERROR, SharedStream, marker, response_parts, stream_response, struct_def,
    write_response,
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
}

impl Conn {
    fn reject(self) {
        let mut stream = lock(&self.stream);
        let _ = stream.write_all(BAD_REQUEST);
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

fn answer(
    vm: &mut Vm,
    handler: &Value,
    request: Value,
    conn: &Conn,
    keep_alive: bool,
    upgrade: Option<Upgrade>,
    hub: &Hub,
) -> u16 {
    let stream = Arc::clone(&conn.stream);
    let returned = match vm.call(handler.clone(), vec![request]) {
        Ok(value) => value,
        Err(error) => {
            raised(&error);
            write_response(
                lock(&stream).as_mut(),
                500,
                INTERNAL_ERROR.as_bytes(),
                &Value::record(Vec::new()),
                keep_alive,
            )
            .ok();
            return 500;
        }
    };
    if let Some(socket_handler) = marker(&returned, "khipu_websocket") {
        let protocol = match marker(&returned, "khipu_options")
            .as_ref()
            .and_then(|o| marker(o, "protocol"))
        {
            Some(Value::Str(name)) => Some(name.to_string()),
            _ => None,
        };
        return match upgrade {
            Some(upgrade)
                if protocol
                    .as_ref()
                    .is_some_and(|name| !upgrade.protocols.contains(name)) =>
            {
                tell(
                    &format!(
                        "the client did not offer the websocket protocol '{}'",
                        protocol.unwrap_or_default()
                    ),
                    &[],
                );
                let _ = write_response(
                    lock(&stream).as_mut(),
                    500,
                    INTERNAL_ERROR.as_bytes(),
                    &Value::record(Vec::new()),
                    keep_alive,
                );
                500
            }
            Some(upgrade) => {
                websocket(stream, conn.fd, socket_handler, protocol, upgrade, hub);
                101
            }
            None => {
                let _ = write_response(
                    lock(&stream).as_mut(),
                    426,
                    b"this address only speaks websockets",
                    &Value::record(vec![(Rc::from("sec-websocket-version"), Value::str("13"))]),
                    keep_alive,
                );
                426
            }
        };
    }
    if let Some(producer) = marker(&returned, "khipu_stream") {
        return if stream_response(stream, vm, producer, keep_alive) {
            200
        } else {
            500
        };
    }
    let (status, response_body, response_headers) = match response_parts(&returned) {
        Ok(response) => response,
        Err(message) => {
            tell(&message, &[]);
            (500, Value::str(INTERNAL_ERROR), Value::record(Vec::new()))
        }
    };
    let response_body = match &response_body {
        Value::Str(text) => text.as_bytes(),
        Value::Bytes(bytes) => bytes,
        _ => &[],
    };
    if write_response(
        lock(&stream).as_mut(),
        status,
        response_body,
        &response_headers,
        keep_alive,
    )
    .is_err()
    {
        let _ = write_response(
            lock(&stream).as_mut(),
            500,
            INTERNAL_ERROR.as_bytes(),
            &Value::record(Vec::new()),
            keep_alive,
        );
        return 500;
    }
    status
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
    conn: Conn,
    incoming: Raw,
    keep_alive: bool,
}

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Job>,
    closed: bool,
}

pub(super) struct Jobs {
    queue: Mutex<Queue>,
    most: usize,
    ready: Condvar,
    room: Condvar,
}

impl Jobs {
    pub(super) fn new(most: usize) -> Jobs {
        Jobs {
            queue: Mutex::default(),
            most,
            ready: Condvar::new(),
            room: Condvar::new(),
        }
    }

    fn put(&self, job: Job) {
        let mut queue = self
            .room
            .wait_while(lock(&self.queue), |queue| queue.waiting.len() >= self.most)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        queue.waiting.push_back(job);
        drop(queue);
        self.ready.notify_one();
    }

    fn take(&self) -> Option<Job> {
        let mut queue = self
            .ready
            .wait_while(lock(&self.queue), |queue| {
                queue.waiting.is_empty() && !queue.closed
            })
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let job = queue.waiting.pop_front();
        drop(queue);
        self.room.notify_one();
        job
    }

    fn close(&self) {
        lock(&self.queue).closed = true;
        self.ready.notify_all();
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
        let access = crate::log::requests().then(|| {
            let target = incoming.text(&incoming.head.target);
            (
                incoming.text(&incoming.head.method).to_string(),
                super::request::split_target(target).0.to_string(),
                Instant::now(),
            )
        });
        let method = incoming.text(&incoming.head.method);
        let scrape = method == "GET"
            && crate::metrics::exposed(
                super::request::split_target(incoming.text(&incoming.head.target)).0,
            );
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
                    "raw": crate::encoding::base64(&incoming.buf),
                    "id": &*id,
                    "ip": ip.to_string(),
                })
            });
            let request = build_request(request_def, incoming, &id, ip);
            let status = answer(vm, handler, request, &conn, more, upgrade, hub);
            crate::record::did("answered");
            status
        };
        if let Some((method, started)) = metered {
            crate::metrics::finished(&method, status, started.elapsed().as_secs_f64());
        }
        if let Some((method, path, started)) = access {
            let ms = (started.elapsed().as_secs_f64() * 1e6).round() / 1e3;
            crate::log::write(
                crate::log::INFO,
                "served a request",
                &[
                    crate::log::field("method", method),
                    crate::log::field("path", path),
                    crate::log::field("status", status),
                    crate::log::field("ms", ms),
                ],
            );
        }
        crate::log::enter(None);
        conn.served += 1;
        if !more {
            break;
        }
        if conn.buf.is_empty()
            && hub.queued.load(Ordering::SeqCst) == 0
            && (lock(&conn.stream).linger(NEXT_REQUEST)
                || crate::poll::readable(conn.fd, NEXT_REQUEST))
        {
            let cap = limits.max_request_head + limits.max_body + 4;
            read_into(&conn.stream, &mut conn.buf, cap);
        }
        match parse_request(&conn.buf, &limits) {
            Parsed::Request(head, alive, used) => {
                incoming = Raw {
                    buf: take_request(&mut conn.buf, used),
                    head,
                };
                keep_alive = alive;
            }
            Parsed::Bad => {
                conn.reject();
                break;
            }
            Parsed::Incomplete => {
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
}

fn http_worker(
    task: u64,
    seat: &Seat,
    packed: Arc<crate::task::Graph>,
    jobs: Arc<Jobs>,
    hub: Arc<Hub>,
) {
    seat.take();
    crate::record::serve_as(task);
    let mut ready = Ready::new(&packed);
    drop(packed);
    while let Some(job) = jobs.take() {
        hub.queued.fetch_sub(1, Ordering::SeqCst);
        handle(
            job,
            &mut ready.vm,
            &ready.handler,
            ready.request_def.as_ref(),
            &hub,
        );
    }
}

pub(super) enum Entry {
    Http(Conn),
    Socket(Open),
}

impl Entry {
    fn fd(&self) -> RawFd {
        match self {
            Entry::Http(conn) => conn.fd,
            Entry::Socket(open) => open.socket.fd,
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
        }
    }
}

pub(super) struct Hub {
    poller: crate::poll::Poller,
    pub(super) entries: Mutex<HashMap<u64, Entry>>,
    next: AtomicU64,
    queued: std::sync::atomic::AtomicUsize,
    pub(super) open: Arc<std::sync::atomic::AtomicUsize>,
    pub(super) limits: Limits,
    pub(super) trusted: Vec<IpAddr>,
}

const LISTENER: u64 = 0;
const TICK: Duration = Duration::from_millis(50);

impl Hub {
    pub(super) fn new(limits: Limits) -> Result<Hub, String> {
        Ok(Hub {
            poller: crate::poll::Poller::new()
                .map_err(|error| format!("cannot start the event loop: {error}"))?,
            entries: Mutex::new(HashMap::new()),
            next: AtomicU64::new(LISTENER + 1),
            queued: std::sync::atomic::AtomicUsize::new(0),
            open: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            limits,
            trusted: Vec::new(),
        })
    }

    pub(super) fn hold(&self, entry: Entry) {
        let token = self.next.fetch_add(1, Ordering::Relaxed);
        lock(&self.entries).insert(token, entry);
    }

    pub(super) fn park(&self, entry: Entry) {
        let token = self.next.fetch_add(1, Ordering::Relaxed);
        let fd = entry.fd();
        lock(&self.entries).insert(token, entry);
        if self.poller.arm(fd, token).is_err() {
            lock(&self.entries).remove(&token);
        }
    }

    pub(super) fn readable(&self, entry: Entry, jobs: &Jobs) {
        let now = Instant::now();
        match entry {
            Entry::Http(mut conn) => {
                let cap = self.limits.max_request_head + self.limits.max_body + 4;
                let before = conn.buf.len();
                let open = read_into(&conn.stream, &mut conn.buf, cap);
                if conn.buf.len() > before {
                    conn.since = now;
                    conn.started.get_or_insert(now);
                }
                match parse_request(&conn.buf, &self.limits) {
                    Parsed::Request(head, keep_alive, used) => {
                        let incoming = Raw {
                            buf: take_request(&mut conn.buf, used),
                            head,
                        };
                        conn.started = None;
                        ACTIVE.fetch_add(1, Ordering::SeqCst);
                        self.queued.fetch_add(1, Ordering::SeqCst);
                        jobs.put(Job {
                            conn,
                            incoming,
                            keep_alive,
                        });
                    }
                    Parsed::Bad => conn.reject(),
                    Parsed::Incomplete if open => self.park(Entry::Http(conn)),
                    Parsed::Incomplete if conn.buf.is_empty() => {}
                    Parsed::Incomplete => conn.reject(),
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
                Entry::Http(conn) => conn.reject(),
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
            self.park(Entry::Http(Conn {
                _ticket: Ticket::new(&self.open),
                peer,
                stream: Arc::new(Mutex::new(stream)),
                fd,
                buf: Vec::new(),
                served: 0,
                since: Instant::now(),
                started: None,
            }));
        }
    }

    fn run(
        &self,
        listener: &TcpListener,
        jobs: &Jobs,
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
            if self.poller.wait(&mut tokens, TICK).is_err() {
                std::thread::sleep(TICK);
            }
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
                    self.readable(entry, jobs);
                }
            }
            if swept.elapsed() >= TICK {
                self.sweep();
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
            if let Entry::Socket(open) = entry {
                open.socket.shut(Some(&1001u16.to_be_bytes()), false);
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
    TcpListener::bind(("127.0.0.1", port))
        .map_err(|error| format!("cannot listen on port {port}: {error}"))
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
        .clamp(MIN_WORKERS, MAX_WORKERS);
    let jobs = Arc::new(Jobs::new(workers.saturating_mul(2)));
    let tasks: Vec<u64> = (0..workers).map(|_| crate::task::next_id()).collect();
    crate::record::ordered("serve", |_| {
        (Ok(Value::None), serde_json::json!({ "workers": tasks }))
    })?;
    let packed = Arc::new(Ready::pack(&handler));
    for task in tasks {
        let packed = Arc::clone(&packed);
        let jobs = Arc::clone(&jobs);
        let hub = Arc::clone(&hub);
        let seat = Seat::reserve();
        std::thread::Builder::new()
            .name("khipu-http".to_string())
            .stack_size(crate::STACK_SIZE)
            .spawn(move || http_worker(task, &seat, packed, jobs, hub))
            .expect("could not start a request worker");
    }
    drop(packed);
    crate::task::while_others_run(|| hub.run(&listener, &jobs, tls.as_ref(), &flag));
    jobs.close();
    drain(DRAIN_TIMEOUT);
    crate::record::did("served");
    Ok(Value::None)
}

fn replay_pool(handler: &Value, limits: Limits, port: u16, scheme: &str) -> Result<Value, String> {
    let hub = Arc::new(Hub::new(limits)?);
    crate::record::serving(|detail| {
        println!("listening on {scheme}://localhost:{port}");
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
        let incoming = Raw { buf: raw, head };
        let conn = Conn {
            _ticket: Ticket::new(&hub.open),
            peer: IpAddr::from([127, 0, 0, 1]),
            stream: Arc::new(Mutex::new(Box::new(Nowhere))),
            fd: -1,
            buf: Vec::new(),
            served: 0,
            since: Instant::now(),
            started: None,
        };
        let id: Arc<str> = Arc::from(request["id"].as_str().unwrap_or_default());
        let ip = Value::str(request["ip"].as_str().unwrap_or_default());
        let upgrade = upgrade(&incoming, Vec::new);
        crate::log::enter(Some(Arc::clone(&id)));
        let request = build_request(ready.request_def.as_ref(), incoming, &id, ip);
        answer(
            &mut ready.vm,
            &ready.handler,
            request,
            &conn,
            false,
            upgrade,
            hub,
        );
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
        Job {
            conn: Conn {
                _ticket: Ticket::new(&Arc::default()),
                peer: IpAddr::from([127, 0, 0, 1]),
                stream: Arc::new(Mutex::new(Box::new(Nowhere))),
                fd: -1,
                buf: Vec::new(),
                served,
                since: Instant::now(),
                started: None,
            },
            incoming: Raw { buf: raw, head },
            keep_alive,
        }
    }

    #[test]
    fn a_request_counts_as_running_as_soon_as_it_waits_for_a_worker() {
        let hub = Hub::new(Limits::default()).unwrap();
        let jobs = Jobs::new(1);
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
    fn jobs_are_taken_in_order_held_back_when_full_and_all_done_before_the_end() {
        let jobs = Arc::new(Jobs::new(2));
        let putting = Arc::clone(&jobs);
        let (told, put) = std::sync::mpsc::channel();
        let putter = std::thread::spawn(move || {
            for served in 0..5 {
                putting.put(job(served));
                told.send(served).unwrap();
            }
            putting.close();
        });
        let wait = Duration::from_secs(5);
        assert_eq!(put.recv_timeout(wait), Ok(0));
        assert_eq!(put.recv_timeout(wait), Ok(1));
        assert!(put.recv_timeout(Duration::from_millis(50)).is_err());
        let mut taken = vec![jobs.take().unwrap().conn.served];
        assert_eq!(put.recv_timeout(wait), Ok(2));
        while let Some(job) = jobs.take() {
            taken.push(job.conn.served);
        }
        assert_eq!(taken, [0, 1, 2, 3, 4]);
        assert!(jobs.take().is_none());
        putter.join().unwrap();
    }
}
