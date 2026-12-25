use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use super::request::{find_head_end, valid_header_name};
use super::response::SharedStream;
use super::server::{
    ACTIVE, Answering, Entry, Hub, Limits, MAX_REQUEST_HEAD, REQUEST_TIMEOUT, Ticket, lock,
    read_into, send_all,
};
use super::tls::{Patient, Stream, client_tls};
use super::{headers, text};
use crate::task::Channel;
use crate::value::Value;

pub(super) const WEBSOCKET_GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

pub(super) fn upgrade_key<S: AsRef<str>>(method: &str, found: &[(S, S)]) -> Option<String> {
    let header = |name: &str| {
        found
            .iter()
            .find(|(n, _)| n.as_ref().eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_ref().trim())
    };
    let key = header("sec-websocket-key")?;
    let upgrade = method == "GET"
        && header("upgrade")?.eq_ignore_ascii_case("websocket")
        && header("connection")?
            .split(',')
            .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
        && header("sec-websocket-version")? == "13"
        && key.len() == 24;
    upgrade.then(|| key.to_string())
}

pub(super) fn offered<S: AsRef<str>>(found: &[(S, S)], name: &str) -> Vec<String> {
    found
        .iter()
        .filter(|(header, _)| header.as_ref().eq_ignore_ascii_case(name))
        .flat_map(|(_, value)| value.as_ref().split(','))
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
        .collect()
}

pub fn websocket_protocols(args: &[Value]) -> Result<Value, String> {
    let names = offered(&headers(&args[0])?, "sec-websocket-protocol");
    Ok(Value::list(
        names.iter().map(|name| Value::str(name)).collect(),
    ))
}

pub fn websocket_request(args: &[Value]) -> Result<Value, String> {
    let method = text(&args[0], "Request.is_websocket")?;
    Ok(Value::Bool(
        upgrade_key(method, &headers(&args[1])?).is_some(),
    ))
}

pub(super) fn accept_key(key: &str) -> String {
    let digest = ring::digest::digest(
        &ring::digest::SHA1_FOR_LEGACY_USE_ONLY,
        format!("{key}{WEBSOCKET_GUID}").as_bytes(),
    );
    crate::encoding::base64(digest.as_ref())
}

#[derive(Debug, PartialEq)]
pub(super) struct Frame {
    fin: bool,
    pub(super) opcode: u8,
    compressed: bool,
    pub(super) payload: Vec<u8>,
}

pub(super) fn parse_frame(
    buf: &[u8],
    max: usize,
    deflate: bool,
    masked: bool,
) -> Result<Option<(Frame, usize)>, u16> {
    let [first, second, ..] = *buf else {
        return Ok(None);
    };
    let fin = first & 0x80 != 0;
    let opcode = first & 0x0f;
    let compressed = deflate && first & 0x70 == 0x40 && matches!(opcode, 0x1 | 0x2);
    if (first & 0x70 != 0 && !compressed)
        || !matches!(opcode, 0x0..=0x2 | 0x8..=0xa)
        || (second & 0x80 != 0) != masked
    {
        return Err(1002);
    }
    let (len, start) = match second & 0x7f {
        126 => match buf.get(2..4) {
            Some(bytes) => (u64::from(u16::from_be_bytes([bytes[0], bytes[1]])), 4),
            None => return Ok(None),
        },
        127 => match buf.get(2..10) {
            Some(bytes) => {
                let mut wide = [0u8; 8];
                wide.copy_from_slice(bytes);
                (u64::from_be_bytes(wide), 10)
            }
            None => return Ok(None),
        },
        short => (u64::from(short), 2),
    };
    if len >> 63 != 0 || (opcode >= 0x8 && (len > 125 || !fin)) {
        return Err(1002);
    }
    if len > max as u64 {
        return Err(1009);
    }
    let len = len as usize;
    let key_len = if masked { 4 } else { 0 };
    let Some(mask) = buf.get(start..start + key_len) else {
        return Ok(None);
    };
    let Some(sent) = buf.get(start + key_len..start + key_len + len) else {
        return Ok(None);
    };
    let payload = if masked {
        sent.iter()
            .zip(mask.iter().cycle())
            .map(|(byte, key)| byte ^ key)
            .collect()
    } else {
        sent.to_vec()
    };
    Ok(Some((
        Frame {
            fin,
            opcode,
            compressed,
            payload,
        },
        start + key_len + len,
    )))
}

pub(super) fn frame_bytes(opcode: u8, payload: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
    let mut out = vec![0x80 | opcode];
    let bit = if mask.is_some() { 0x80 } else { 0 };
    match payload.len() {
        len @ 0..=125 => out.push(bit | len as u8),
        len @ 126..=0xffff => {
            out.push(bit | 0x7e);
            out.extend_from_slice(&(len as u16).to_be_bytes());
        }
        len => {
            out.push(bit | 127);
            out.extend_from_slice(&(len as u64).to_be_bytes());
        }
    }
    match mask {
        Some(key) => {
            out.extend_from_slice(&key);
            out.extend(payload.iter().zip(key.iter().cycle()).map(|(b, k)| b ^ k));
        }
        None => out.extend_from_slice(payload),
    }
    out
}

pub(super) const DEFLATE_TAIL: [u8; 4] = [0x00, 0x00, 0xff, 0xff];
pub(super) const COMPRESS_FROM: usize = 64;
pub(super) const DEFLATE_ANSWER: &str =
    "permessage-deflate; server_no_context_takeover; client_no_context_takeover";

pub(super) fn offers_deflate(extensions: &str) -> bool {
    extensions.split(',').any(|offer| {
        let mut params = offer.split(';').map(str::trim);
        params.next() == Some("permessage-deflate")
            && params.all(|param| {
                let name = param.split('=').next().unwrap_or("").trim();
                matches!(
                    name,
                    "client_max_window_bits"
                        | "server_no_context_takeover"
                        | "client_no_context_takeover"
                )
            })
    })
}

pub(super) const DEFLATE_OFFER: &str =
    "permessage-deflate; server_no_context_takeover; client_no_context_takeover";

pub(super) fn answers_deflate(extensions: &str) -> bool {
    let mut params = extensions.split(';').map(str::trim);
    params.next() == Some("permessage-deflate")
        && params.all(|param| {
            let name = param.split('=').next().unwrap_or("").trim();
            matches!(
                name,
                "server_no_context_takeover"
                    | "client_no_context_takeover"
                    | "server_max_window_bits"
            )
        })
}

pub(super) fn deflate(data: &[u8]) -> Vec<u8> {
    let mut compress = flate2::Compress::new(flate2::Compression::fast(), false);
    let mut out = Vec::with_capacity(data.len() / 2 + 64);
    loop {
        let read = compress.total_in() as usize;
        let _ = compress.compress_vec(&data[read..], &mut out, flate2::FlushCompress::Sync);
        if compress.total_in() as usize == data.len() && out.len() < out.capacity() {
            break;
        }
        out.reserve(out.capacity().max(64));
    }
    if out.ends_with(&DEFLATE_TAIL) {
        out.truncate(out.len() - DEFLATE_TAIL.len());
    }
    out
}

pub(super) fn inflate(data: &[u8], max: usize) -> Result<Vec<u8>, u16> {
    let mut input = data.to_vec();
    input.extend_from_slice(&DEFLATE_TAIL);
    let mut decompress = flate2::Decompress::new(false);
    let mut out = Vec::with_capacity((data.len() * 4).clamp(64, max + 1));
    loop {
        let read = decompress.total_in() as usize;
        let wrote = decompress.total_out();
        let status = decompress
            .decompress_vec(&input[read..], &mut out, flate2::FlushDecompress::Sync)
            .map_err(|_| 1007u16)?;
        if out.len() > max {
            return Err(1009);
        }
        let done = decompress.total_in() as usize == input.len();
        if status == flate2::Status::StreamEnd || (done && out.len() < out.capacity()) {
            return Ok(out);
        }
        if out.len() < out.capacity() && decompress.total_out() == wrote && !done {
            return Err(1007);
        }
        if out.len() == out.capacity() {
            out.reserve(out.capacity().min(max + 1 - out.len()).max(1));
        }
    }
}

pub(super) fn close_reply(payload: &[u8]) -> Result<Vec<u8>, u16> {
    match payload {
        [] => Ok(Vec::new()),
        [_] => Err(1002),
        [high, low, reason @ ..] => {
            let code = u16::from_be_bytes([*high, *low]);
            if !matches!(code, 1000..=1003 | 1007..=1011 | 3000..=4999) {
                return Err(1002);
            }
            if std::str::from_utf8(reason).is_err() {
                return Err(1007);
            }
            Ok(code.to_be_bytes().to_vec())
        }
    }
}

pub(super) fn code(code: u16) -> Option<Vec<u8>> {
    Some(code.to_be_bytes().to_vec())
}

pub(super) const BUSY: Duration = Duration::from_millis(100);

pub(super) struct Socket {
    _ticket: Ticket,
    pub(super) stream: SharedStream,
    pub(super) fd: RawFd,
    writing: Mutex<()>,
    farewell: Mutex<Option<(Vec<u8>, Duration)>>,
    pub(super) closed: AtomicBool,
    ended: AtomicBool,
    pub(super) channel: Weak<Channel>,
    pub(super) timeout: Duration,
    pub(super) deflate: bool,
    client: bool,
    pub(super) protocol: Option<String>,
}

impl Socket {
    pub(super) fn write(&self, opcode: u8, payload: &[u8], patient: bool) -> std::io::Result<()> {
        let frame = frame_bytes(opcode, payload, self.client.then(random::<4>));
        let wait = if patient { self.timeout } else { BUSY };
        let sent = if patient {
            let _turn = lock(&self.writing);
            send_all(&self.stream, &frame, wait)
        } else {
            match self.writing.try_lock() {
                Ok(_turn) => send_all(&self.stream, &frame, wait),
                Err(_) => Err(std::io::ErrorKind::WouldBlock.into()),
            }
        };
        self.hang_up(wait);
        sent
    }

    pub(super) fn shut(&self, farewell: Option<&[u8]>, patient: bool) {
        let wait = if patient { self.timeout } else { BUSY };
        {
            let mut last = lock(&self.farewell);
            if !self.closed.swap(true, Ordering::SeqCst) {
                let frame = farewell.map_or_else(Vec::new, |payload| {
                    frame_bytes(0x8, payload, self.client.then(random::<4>))
                });
                *last = Some((frame, wait));
            }
        }
        self.hang_up(wait);
        if let Some(channel) = self.channel.upgrade() {
            crate::task::seal(&channel);
        }
    }

    fn hang_up(&self, wait: Duration) {
        std::sync::atomic::fence(Ordering::SeqCst);
        if !self.closed.load(Ordering::SeqCst) {
            return;
        }
        let _turn = match self.writing.try_lock() {
            Ok(turn) => turn,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return,
        };
        if let Some((frame, stored)) = lock(&self.farewell).take() {
            let _ = send_all(&self.stream, &frame, wait.min(stored));
            lock(&self.stream).close();
        }
    }
}

impl crate::task::Endpoint for Socket {
    fn send(&self, value: &Value) -> Result<bool, String> {
        let (opcode, message) = match value {
            Value::Str(text) => (0x1, text.as_bytes()),
            Value::Bytes(bytes) => (0x2, bytes.as_slice()),
            other => {
                return Err(format!(
                    "a websocket can only send a string or bytes, got {}",
                    other.type_name()
                ));
            }
        };
        if self.ended.load(Ordering::SeqCst) {
            return Err("cannot send on a closed websocket".to_string());
        }
        if self.closed.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let sent = if self.deflate && message.len() >= COMPRESS_FROM {
            self.write(opcode | 0x40, &deflate(message), true)
        } else {
            self.write(opcode, message, true)
        };
        if sent.is_err() {
            self.shut(None, false);
        }
        Ok(sent.is_ok())
    }

    fn close(&self, code: u16, reason: &str) {
        let mut payload = code.to_be_bytes().to_vec();
        payload.extend_from_slice(reason.as_bytes());
        if !self.closed.load(Ordering::SeqCst) {
            self.ended.store(true, Ordering::SeqCst);
        }
        self.shut(Some(&payload), true);
    }

    fn protocol(&self) -> Option<String> {
        self.protocol.clone()
    }
}

pub(super) struct Reader {
    pub(super) buf: Vec<u8>,
    partial: Option<(u8, Vec<u8>, bool)>,
    pub(super) deflate: bool,
    client: bool,
    pub(super) max: usize,
    pub(super) timeout: Duration,
    pub(super) since: Instant,
    pub(super) pinged: bool,
}

impl Reader {
    pub(super) fn new(buf: Vec<u8>, limits: &Limits) -> Reader {
        Reader {
            buf,
            partial: None,
            deflate: false,
            client: false,
            max: limits.max_body,
            timeout: limits.idle_timeout.saturating_mul(12),
            since: Instant::now(),
            pinged: false,
        }
    }

    pub(super) fn take(
        &mut self,
        socket: &Socket,
        channel: &Channel,
    ) -> Result<(), Option<Vec<u8>>> {
        loop {
            let (frame, used) = match parse_frame(&self.buf, self.max, self.deflate, !self.client) {
                Err(error) => return Err(code(error)),
                Ok(None) => return Ok(()),
                Ok(Some(found)) => found,
            };
            self.buf.drain(..used);
            match frame.opcode {
                0x8 => return Err(Some(close_reply(&frame.payload).map_err(code)?)),
                0x9 => socket.write(0xa, &frame.payload, false).map_err(|_| None)?,
                0xa => {}
                opcode => {
                    let (kind, mut data, compressed) = match (opcode, self.partial.take()) {
                        (0x0, Some(started)) if !frame.compressed => started,
                        (0x1 | 0x2, None) => (opcode, Vec::new(), frame.compressed),
                        _ => return Err(code(1002)),
                    };
                    if data.len() + frame.payload.len() > self.max {
                        return Err(code(1009));
                    }
                    data.extend_from_slice(&frame.payload);
                    if !frame.fin {
                        self.partial = Some((kind, data, compressed));
                        continue;
                    }
                    if compressed {
                        data = inflate(&data, self.max).map_err(code)?;
                    }
                    let message = if kind == 0x2 {
                        crate::task::Slot::Bytes(data)
                    } else {
                        crate::task::Slot::Str(String::from_utf8(data).map_err(|_| code(1007))?)
                    };
                    crate::task::deliver(channel, message);
                }
            }
        }
    }
}

pub(super) const SOCKET_QUEUE: usize = 64;

pub(super) struct Open {
    pub(super) socket: Arc<Socket>,
    pub(super) channel: Arc<Channel>,
    pub(super) reader: Reader,
    pub(super) held: bool,
}

impl Open {
    pub(super) fn heard(mut self, hub: &Hub, open: bool) {
        match self.reader.take(&self.socket, &self.channel) {
            Err(farewell) => self.socket.shut(farewell.as_deref(), false),
            Ok(()) if !open => self.socket.shut(None, false),
            Ok(()) if self.socket.closed.load(Ordering::SeqCst) => {}
            Ok(()) if crate::task::pending(&self.channel) >= SOCKET_QUEUE => {
                self.held = true;
                let _ = hub.hold(Entry::Socket(self));
            }
            Ok(()) => hub.park(Entry::Socket(self)),
        }
    }
}

pub(super) fn websocket(
    stream: SharedStream,
    fd: RawFd,
    handler: Value,
    protocol: Option<String>,
    upgrade: Upgrade,
    hub: &Hub,
) {
    if crate::record::replaying() {
        let _ = crate::record::ordered("socket", |recorded| {
            if let Some(task) = recorded.as_u64() {
                let values = [handler, crate::record::channel()];
                crate::task::spawn_with(task, &values, Box::new(|_| ()));
            }
            (Ok(Value::None), serde_json::Value::Null)
        });
        return;
    }
    let mut head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-accept: {}\r\n",
        accept_key(&upgrade.key)
    );
    if let Some(protocol) = &protocol {
        head.push_str(&format!("sec-websocket-protocol: {protocol}\r\n"));
    }
    if upgrade.deflate {
        head.push_str(&format!("sec-websocket-extensions: {DEFLATE_ANSWER}\r\n"));
    }
    head.push_str("\r\n");
    {
        let mut out = lock(&stream);
        if out
            .write_all(head.as_bytes())
            .and_then(|()| out.flush())
            .is_err()
        {
            crate::record::did("socket");
            return;
        }
        out.wait(None);
    }
    let mut made = None;
    let channel = crate::task::endpoint(|channel| {
        let socket = Arc::new(Socket {
            _ticket: Ticket::new(&hub.open),
            stream,
            fd,
            writing: Mutex::new(()),
            farewell: Mutex::new(None),
            ended: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            channel,
            timeout: hub.limits.request_timeout,
            deflate: upgrade.deflate,
            client: false,
            protocol: protocol.clone(),
        });
        made = Some(Arc::clone(&socket));
        socket
    });
    let Some(socket) = made else { return };
    ACTIVE.fetch_add(1, Ordering::SeqCst);
    let answering = crate::log::current().map(Answering::new);
    let mut open = Open {
        socket: Arc::clone(&socket),
        channel: Arc::clone(&channel),
        reader: Reader::new(upgrade.leftover, &hub.limits),
        held: false,
    };
    open.reader.deflate = upgrade.deflate;
    open.heard(hub, true);
    let done = Box::new(move |ok| {
        let status: u16 = if ok { 1000 } else { 1011 };
        socket.shut(Some(&status.to_be_bytes()), true);
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
        drop(answering);
    });
    let _ = crate::record::ordered("socket", |recorded| {
        let task = crate::task::numbered(recorded);
        crate::task::spawn_with(task, &[handler, Value::Channel(channel)], done);
        (Ok(Value::None), task.into())
    });
}

pub(super) fn random<const N: usize>() -> [u8; N] {
    use ring::rand::SecureRandom;
    let mut out = [0u8; N];
    let _ = ring::rand::SystemRandom::new().fill(&mut out);
    out
}
pub(super) const PING_INTERVAL: Duration = Duration::from_secs(30);
pub(super) const PING_TIMEOUT: Duration = Duration::from_secs(30);

pub fn websocket_connect(args: &[Value]) -> Result<Value, String> {
    let url = text(&args[0], "Http.websocket")?.to_string();
    let options = match args.get(1) {
        Some(Value::Record(record)) => Some(record.borrow()),
        _ => None,
    };
    let option = |name: &str| options.as_ref().and_then(|record| record.get(name));
    let seconds = |name: &str, default: Duration| match option(name) {
        None => Ok(default),
        Some(Value::Number(n)) if n > 0.0 && n.is_finite() => Ok(Duration::from_secs_f64(n)),
        Some(other) => Err(format!(
            "the websocket option {name} must be a number of seconds above 0, got {}",
            crate::value::brief(format_args!("{other:?}"))
        )),
    };
    let ping_interval = seconds("ping_interval", PING_INTERVAL)?;
    let ping_timeout = seconds("ping_timeout", PING_TIMEOUT)?;
    let (secure, rest) = match (url.strip_prefix("wss://"), url.strip_prefix("ws://")) {
        (Some(rest), _) => (true, rest),
        (_, Some(rest)) => (false, rest),
        _ => {
            return Err(format!(
                "Http.websocket needs a ws:// or wss:// address, got {url}"
            ));
        }
    };
    if rest.bytes().any(|byte| byte <= b' ' || byte == 0x7f) {
        return Err(format!(
            "Http.websocket cannot use an address with spaces or control characters, got {url:?}"
        ));
    }
    let (authority, path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, format!("/{path}")),
        None => (rest, "/".to_string()),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (
            host,
            port.parse::<u16>()
                .map_err(|_| format!("'{port}' in {url} is not a port"))?,
        ),
        None => (authority, if secure { 443 } else { 80 }),
    };
    let protocols = match option("protocols") {
        Some(Value::List(protocols)) => {
            let names: Vec<String> = protocols.borrow().iter().map(|p| p.to_string()).collect();
            if let Some(bad) = names.iter().find(|name| !valid_header_name(name)) {
                return Err(format!("a websocket protocol must be a token, got {bad:?}"));
            }
            Some(names)
        }
        _ => None,
    };
    let failed = |error: std::io::Error| format!("cannot reach {url}: {error}");
    crate::allow::net(host, port)?;
    let tcp = TcpStream::connect((host, port)).map_err(failed)?;
    let fd = tcp.as_raw_fd();
    tcp.set_read_timeout(Some(REQUEST_TIMEOUT))
        .map_err(failed)?;
    let tcp = Patient {
        tcp,
        wait: Some(REQUEST_TIMEOUT),
        lingers: None,
    };
    let mut stream: Box<dyn Stream> = if secure {
        let certificate = match option("certificate") {
            Some(Value::Str(path)) => Some(path.to_string()),
            _ => None,
        };
        Box::new(rustls::StreamOwned::new(
            client_tls(host, certificate)?,
            tcp,
        ))
    } else {
        Box::new(tcp)
    };
    let key = crate::encoding::base64(&random::<16>());
    let mut request = format!(
        "GET {path} HTTP/1.1\r\nhost: {authority}\r\nupgrade: websocket\r\nconnection: Upgrade\r\nsec-websocket-key: {key}\r\nsec-websocket-version: 13\r\n"
    );
    if let Some(names) = &protocols {
        request.push_str(&format!("sec-websocket-protocol: {}\r\n", names.join(", ")));
    }
    request.push_str(&format!(
        "sec-websocket-extensions: {DEFLATE_OFFER}\r\n\r\n"
    ));
    stream
        .write_all(request.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(failed)?;
    let mut buf = Vec::new();
    let mut scratch = [0u8; 4096];
    let (head_len, term_len) = loop {
        if let Some(found) = find_head_end(&buf) {
            break found;
        }
        if buf.len() > MAX_REQUEST_HEAD {
            return Err(format!("the answer from {url} is too long"));
        }
        match stream.read(&mut scratch).map_err(failed)? {
            0 => return Err(format!("{url} closed the connection")),
            read => buf.extend_from_slice(&scratch[..read]),
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_len]).into_owned();
    let leftover = buf[head_len + term_len..].to_vec();
    let status = head.lines().next().unwrap_or("").trim().to_string();
    let answered: Vec<(String, String)> = head
        .lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
        .collect();
    let accepted = answered
        .iter()
        .any(|(name, value)| name == "sec-websocket-accept" && *value == accept_key(&key));
    if status
        .split_whitespace()
        .nth(1)
        .is_none_or(|code| code != "101")
        || !accepted
    {
        return Err(format!("{url} did not accept the websocket: {status}"));
    }
    let extensions = offered(&answered, "sec-websocket-extensions");
    let deflate = match extensions.as_slice() {
        [] => false,
        [answer] if answers_deflate(answer) => true,
        _ => {
            return Err(format!(
                "{url} answered with an extension it was not offered: {}",
                extensions.join(", ")
            ));
        }
    };
    let chosen = offered(&answered, "sec-websocket-protocol");
    let protocol = match chosen.as_slice() {
        [] => None,
        [name] if protocols.as_ref().is_some_and(|names| names.contains(name)) => {
            Some(name.clone())
        }
        _ => {
            return Err(format!(
                "{url} chose a websocket protocol it was not offered: {}",
                chosen.join(", ")
            ));
        }
    };
    stream.tcp().set_nonblocking(true).map_err(failed)?;
    stream.wait(None);
    let mut made = None;
    let channel = crate::task::endpoint(|channel| {
        let socket = Arc::new(Socket {
            stream: Arc::new(Mutex::new(stream)),
            fd,
            writing: Mutex::new(()),
            farewell: Mutex::new(None),
            ended: AtomicBool::new(false),
            closed: AtomicBool::new(false),
            channel,
            timeout: REQUEST_TIMEOUT,
            deflate,
            client: true,
            protocol,
            _ticket: Ticket::new(&Arc::default()),
        });
        made = Some(Arc::clone(&socket));
        socket
    });
    let Some(socket) = made else {
        return Err("cannot open the websocket".to_string());
    };
    let mut open = Open {
        socket,
        channel: Arc::clone(&channel),
        reader: Reader::new(leftover, &Limits::default()),
        held: false,
    };
    open.reader.client = true;
    open.reader.deflate = deflate;
    std::thread::Builder::new()
            .name("khipu-websocket".to_string())
            .spawn(move || {
                loop {
                    match open.reader.take(&open.socket, &open.channel) {
                        Err(farewell) => return open.socket.shut(farewell.as_deref(), true),
                        Ok(()) if open.socket.closed.load(Ordering::SeqCst) => return,
                        Ok(()) => {}
                    }
                    let silent = open.reader.since.elapsed();
                    if silent >= ping_interval + ping_timeout {
                        crate::task::fail(
                            &open.channel,
                            format!(
                                "the websocket to {url} timed out: no answer to a ping within {} seconds",
                                Value::Number(ping_timeout.as_secs_f64())
                            ),
                        );
                        return open.socket.shut(code(1001).as_deref(), false);
                    }
                    if silent >= ping_interval && !open.reader.pinged {
                        open.reader.pinged = true;
                        let _ = open.socket.write(0x9, b"", false);
                    }
                    let wait = if open.reader.pinged {
                        ping_interval + ping_timeout
                    } else {
                        ping_interval
                    };
                    if !crate::poll::readable(open.socket.fd, wait.saturating_sub(silent)) {
                        continue;
                    }
                    let cap = open.reader.max + 14;
                    let before = open.reader.buf.len();
                    if !read_into(&open.socket.stream, &mut open.reader.buf, cap)
                        && open.reader.buf.len() == before
                    {
                        return open.socket.shut(None, true);
                    }
                    if open.reader.buf.len() > before {
                        open.reader.since = Instant::now();
                        open.reader.pinged = false;
                    }
                }
            })
            .map_err(|error| format!("cannot start the websocket reader: {error}"))?;
    Ok(Value::Channel(channel))
}

pub(super) struct Upgrade {
    pub(super) key: String,
    pub(super) leftover: Vec<u8>,
    pub(super) protocols: Vec<String>,
    pub(super) deflate: bool,
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::os::fd::AsRawFd;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use std::sync::atomic::AtomicBool;

    use super::super::server::{Entry, Hub, Limits, MAX_BODY, Patient};
    use super::{
        Frame, Open, Reader, Socket, Stream, accept_key, deflate, frame_bytes, inflate,
        offers_deflate, parse_frame, upgrade_key,
    };
    use crate::http::testing::pair;
    use crate::task::Endpoint;
    use crate::value::Value;

    fn masked(first: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![first];
        match payload.len() {
            len @ 0..=125 => out.push(0x80 | len as u8),
            len @ 126..=0xffff => {
                out.push(0x80 | 0x7e);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            }
            len => {
                out.push(0x80 | 127);
                out.extend_from_slice(&(len as u64).to_be_bytes());
            }
        }
        let key = [0x37, 0xfa, 0x21, 0x3d];
        out.extend_from_slice(&key);
        out.extend(payload.iter().zip(key.iter().cycle()).map(|(b, k)| b ^ k));
        out
    }

    fn text_frame(payload: &[u8]) -> Vec<u8> {
        masked(0x81, payload)
    }

    fn parsed(bytes: &[u8]) -> Frame {
        let (frame, used) = parse_frame(bytes, MAX_BODY, false, true).unwrap().unwrap();
        assert_eq!(used, bytes.len());
        frame
    }

    #[test]
    fn the_accept_key_matches_rfc_6455() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
    }

    #[test]
    fn an_upgrade_needs_every_websocket_header() {
        let headers = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect()
        };
        let good = [
            ("upgrade", "WebSocket"),
            ("connection", "keep-alive, Upgrade"),
            ("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ=="),
            ("sec-websocket-version", "13"),
        ];
        assert_eq!(
            upgrade_key("GET", &headers(&good)).as_deref(),
            Some("dGhlIHNhbXBsZSBub25jZQ==")
        );
        assert!(upgrade_key("POST", &headers(&good)).is_none());
        for missing in 0..good.len() {
            let mut partial = good.to_vec();
            partial.remove(missing);
            assert!(upgrade_key("GET", &headers(&partial)).is_none());
        }
        let mut old = good.to_vec();
        old[3] = ("sec-websocket-version", "8");
        assert!(upgrade_key("GET", &headers(&old)).is_none());
        let mut short = good.to_vec();
        short[2] = ("sec-websocket-key", "abc");
        assert!(upgrade_key("GET", &headers(&short)).is_none());
        let mut plain = good.to_vec();
        plain[1] = ("connection", "keep-alive");
        assert!(upgrade_key("GET", &headers(&plain)).is_none());
    }

    #[test]
    fn a_masked_frame_is_unmasked() {
        let rfc = [
            0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58,
        ];
        assert_eq!(
            parsed(&rfc),
            Frame {
                fin: true,
                opcode: 0x1,
                compressed: false,
                payload: b"Hello".to_vec()
            }
        );
        assert_eq!(
            parse_frame(
                &[0x81, 0x05, b'H', b'e', b'l', b'l', b'o'],
                MAX_BODY,
                false,
                true
            ),
            Err(1002)
        );
    }

    #[test]
    fn every_length_form_is_read_and_partial_frames_wait() {
        for len in [0, 125, 126, 300, 0xffff, 0x10000, 70000] {
            let payload = vec![b'x'; len];
            let bytes = text_frame(&payload);
            let header = match len {
                0..=125 => 6,
                126..=0xffff => 8,
                _ => 14,
            };
            assert_eq!(bytes.len(), header + len);
            assert_eq!(parsed(&bytes).payload, payload);
            for cut in [0, 1, 2, 3, header - 1, header, bytes.len() - 1] {
                if cut < bytes.len() {
                    assert_eq!(
                        parse_frame(&bytes[..cut], MAX_BODY, false, true),
                        Ok(None),
                        "{len} {cut}"
                    );
                }
            }
        }
    }

    #[test]
    fn server_frames_are_unmasked_with_the_shortest_length() {
        for (len, header) in [(5, 2), (126, 4), (0xffff, 4), (0x10000, 10)] {
            let bytes = frame_bytes(0x1, &vec![b'y'; len], None);
            assert_eq!(bytes[0], 0x81);
            assert_eq!(bytes[1] & 0x80, 0);
            assert_eq!(bytes.len(), header + len);
        }
    }

    #[test]
    fn frames_the_parser_does_not_understand_are_refused_with_the_right_code() {
        assert_eq!(
            parse_frame(&masked(0xc1, b"x"), MAX_BODY, false, true),
            Err(1002)
        );
        assert_eq!(
            parse_frame(&masked(0x91, b"x"), MAX_BODY, false, true),
            Err(1002)
        );
        assert_eq!(
            parse_frame(&masked(0x83, b"x"), MAX_BODY, false, true),
            Err(1002)
        );
        assert_eq!(
            parse_frame(&masked(0x8b, b"x"), MAX_BODY, false, true),
            Err(1002)
        );
        assert_eq!(
            parse_frame(&masked(0x09, b"x"), MAX_BODY, false, true),
            Err(1002)
        );
        assert_eq!(
            parse_frame(&masked(0x89, &[0; 126]), MAX_BODY, false, true),
            Err(1002)
        );
        let mut huge = vec![0x81, 0x80 | 127];
        huge.extend_from_slice(&(1u64 << 63).to_be_bytes());
        assert_eq!(parse_frame(&huge, MAX_BODY, false, true), Err(1002));
        assert_eq!(
            parse_frame(&text_frame(&[0; 11]), 10, false, true),
            Err(1009)
        );
    }

    fn socket(frames: &[u8], max: usize) -> (Open, TcpStream) {
        let (client, server) = pair();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        server.set_nonblocking(true).unwrap();
        let fd = server.as_raw_fd();
        let limits = Limits {
            max_body: max,
            ..Limits::default()
        };
        let mut made = None;
        let channel = crate::task::endpoint(|channel| {
            let socket = Arc::new(Socket {
                _ticket: super::Ticket::new(&Arc::default()),
                stream: Arc::new(Mutex::new(Box::new(Patient {
                    tcp: server,
                    wait: None,
                    lingers: None,
                }) as Box<dyn Stream>)),
                fd,
                writing: Mutex::new(()),
                farewell: Mutex::new(None),
                ended: AtomicBool::new(false),
                closed: AtomicBool::new(false),
                channel,
                timeout: Duration::from_secs(5),
                deflate: false,
                client: false,
                protocol: None,
            });
            made = Some(Arc::clone(&socket));
            socket
        });
        let open = Open {
            socket: made.unwrap(),
            channel,
            reader: Reader::new(frames.to_vec(), &limits),
            held: false,
        };
        (open, client)
    }

    fn receive(open: &Open) -> Value {
        crate::task::receive(&[Value::Channel(Arc::clone(&open.channel))]).unwrap()
    }

    fn server_frame(client: &mut TcpStream) -> (u8, Vec<u8>) {
        let mut head = [0u8; 2];
        client.read_exact(&mut head).unwrap();
        assert_eq!(head[1] & 0x80, 0, "server frames are not masked");
        let mut payload = vec![0u8; usize::from(head[1] & 0x7f)];
        client.read_exact(&mut payload).unwrap();
        (head[0], payload)
    }

    fn closes_with(frames: &[u8], max: usize, code: u16) {
        let (mut open, mut client) = socket(frames, max);
        let farewell = open.reader.take(&open.socket, &open.channel).unwrap_err();
        open.socket.shut(farewell.as_deref(), false);
        assert!(matches!(receive(&open), Value::None));
        assert_eq!(
            server_frame(&mut client),
            (0x88, code.to_be_bytes().to_vec())
        );
        assert!(matches!(receive(&open), Value::None));
    }

    #[test]
    fn the_farewell_waits_for_a_writer_instead_of_being_dropped() {
        let (open, mut client) = socket(&[], MAX_BODY);
        let turn = super::lock(&open.socket.writing);
        open.socket.shut(Some(&1000u16.to_be_bytes()), false);
        client.set_nonblocking(true).unwrap();
        let early = client.read(&mut [0u8; 4]).map_err(|error| error.kind());
        assert_eq!(early, Err(std::io::ErrorKind::WouldBlock));
        drop(turn);
        open.socket.write(0xa, b"", true).unwrap();
        client.set_nonblocking(false).unwrap();
        assert_eq!(server_frame(&mut client), (0x8a, Vec::new()));
        assert_eq!(
            server_frame(&mut client),
            (0x88, 1000u16.to_be_bytes().to_vec())
        );
        let mut rest = Vec::new();
        client.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty());
    }

    struct Stuck(TcpStream);

    impl Read for Stuck {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(buf)
        }
    }

    impl Write for Stuck {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::WouldBlock.into())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Stream for Stuck {
        fn tcp(&self) -> &TcpStream {
            &self.0
        }
        fn close(&mut self) {}
        fn wait(&mut self, _: Option<Duration>) {}
    }

    #[test]
    fn an_impatient_writer_sends_a_patient_farewell_within_its_own_bound() {
        let (open, _client) = socket(&[], MAX_BODY);
        {
            let mut stream = super::lock(&open.socket.stream);
            *stream = Box::new(Stuck(stream.tcp().try_clone().unwrap()));
        }
        let turn = super::lock(&open.socket.writing);
        open.socket.shut(Some(&1000u16.to_be_bytes()), true);
        drop(turn);
        let started = std::time::Instant::now();
        assert!(open.socket.write(0x9, b"", false).is_err());
        assert!(
            started.elapsed() < open.socket.timeout / 2,
            "{:?}",
            started.elapsed()
        );
        assert!(super::lock(&open.socket.farewell).is_none());
    }

    fn received(value: Value) -> String {
        match value {
            Value::Str(text) => text.to_string(),
            other => panic!("expected a string, got {other:?}"),
        }
    }

    #[test]
    fn fragments_are_reassembled_around_a_ping_that_gets_its_pong() {
        let mut frames = masked(0x01, b"Hel");
        frames.extend(masked(0x89, b"are you there"));
        frames.extend(masked(0x8a, b"unsolicited"));
        frames.extend(masked(0x00, b"lo, "));
        frames.extend(masked(0x80, b"world"));
        frames.extend(masked(0x82, b"binary text"));
        let (mut open, mut client) = socket(&frames, MAX_BODY);
        open.reader.take(&open.socket, &open.channel).unwrap();
        assert_eq!(received(receive(&open)), "Hello, world");
        assert_eq!(server_frame(&mut client), (0x8a, b"are you there".to_vec()));
        assert!(matches!(receive(&open), Value::Bytes(b) if b.as_slice() == b"binary text"));
        open.socket.send(&Value::str("back")).unwrap();
        assert_eq!(server_frame(&mut client), (0x81, b"back".to_vec()));
    }

    #[test]
    fn each_protocol_error_closes_with_its_code() {
        closes_with(&masked(0x81, &[0xff, 0xfe]), MAX_BODY, 1007);
        closes_with(&[0x81, 0x01, b'x'], MAX_BODY, 1002);
        closes_with(&masked(0xc1, b"x"), MAX_BODY, 1002);
        closes_with(&masked(0x83, b"x"), MAX_BODY, 1002);
        closes_with(&masked(0x80, b"x"), MAX_BODY, 1002);
        let mut twice = masked(0x01, b"a");
        twice.extend(masked(0x81, b"b"));
        closes_with(&twice, MAX_BODY, 1002);
        closes_with(&text_frame(&[b'x'; 11]), 10, 1009);
        let mut growing = masked(0x01, &[b'x'; 6]);
        growing.extend(masked(0x80, &[b'x'; 6]));
        closes_with(&growing, 10, 1009);
        closes_with(&masked(0x88, &[0x03]), MAX_BODY, 1002);
        closes_with(&masked(0x88, &999u16.to_be_bytes()), MAX_BODY, 1002);
        let mut bad_reason = 1000u16.to_be_bytes().to_vec();
        bad_reason.push(0xff);
        closes_with(&masked(0x88, &bad_reason), MAX_BODY, 1007);
    }

    #[test]
    fn a_close_from_the_peer_is_echoed_and_receive_returns_none() {
        let mut frames = text_frame(b"last");
        frames.extend(masked(0x88, &[0x03, 0xe8, b'b', b'y', b'e']));
        let (mut open, mut client) = socket(&frames, MAX_BODY);
        let farewell = open.reader.take(&open.socket, &open.channel).unwrap_err();
        assert_eq!(farewell, Some(vec![0x03, 0xe8]));
        open.socket.shut(farewell.as_deref(), false);
        assert_eq!(received(receive(&open)), "last");
        assert!(matches!(receive(&open), Value::None));
        assert_eq!(server_frame(&mut client), (0x88, vec![0x03, 0xe8]));
        let mut rest = Vec::new();
        client.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, [] as [u8; 0]);
        assert_eq!(open.socket.send(&Value::str("late")), Ok(false));
        open.socket.close(1000, "");
        assert_eq!(open.socket.send(&Value::str("later")), Ok(false));
        assert_eq!(
            open.socket.send(&Value::Number(1.0)).unwrap_err(),
            "a websocket can only send a string or bytes, got number"
        );
    }

    #[test]
    fn a_message_that_arrived_is_sent_even_if_the_socket_closed_meanwhile() {
        const SIZE: usize = 16 << 20;
        let (open, mut client) = socket(&[], MAX_BODY);
        let socket = Arc::clone(&open.socket);
        let sending = std::thread::spawn(move || socket.send(&Value::str(&"x".repeat(SIZE))));
        let mut start = [0u8; 1];
        client.read_exact(&mut start).unwrap();
        open.socket.shut(None, false);
        let mut rest = Vec::new();
        client.read_to_end(&mut rest).unwrap();
        assert_eq!(rest.len(), 9 + SIZE);
        assert_eq!(sending.join().unwrap(), Ok(true));
    }

    #[test]
    fn a_socket_whose_handler_falls_behind_stops_being_read() {
        let hub = Hub::new(Limits::default()).unwrap();
        let frames: Vec<u8> = (0..70).flat_map(|_| text_frame(b"m")).collect();
        let (open, _client) = socket(&frames, MAX_BODY);
        let channel = Arc::clone(&open.channel);
        open.heard(&hub, true);
        let held = |hub: &Hub| {
            super::lock(&hub.entries)
                .values()
                .any(|entry| matches!(entry, Entry::Socket(open) if open.held))
        };
        assert!(held(&hub));
        for _ in 0..40 {
            crate::task::receive(&[Value::Channel(Arc::clone(&channel))]).unwrap();
        }
        hub.sweep();
        assert!(!held(&hub));
        assert_eq!(super::lock(&hub.entries).len(), 1);
        let frames: Vec<u8> = (0..70).flat_map(|_| text_frame(b"m")).collect();
        let (open, _other) = socket(&frames, MAX_BODY);
        let socket = Arc::clone(&open.socket);
        open.heard(&hub, true);
        assert!(held(&hub));
        socket.shut(None, false);
        hub.sweep();
        assert!(
            !held(&hub),
            "a held socket whose handler finished is let go"
        );
    }

    #[test]
    fn permessage_deflate_is_offered_read_and_bounded() {
        assert!(offers_deflate("permessage-deflate; client_max_window_bits"));
        assert!(offers_deflate(
            "permessage-deflate; server_max_window_bits=10, permessage-deflate"
        ));
        assert!(!offers_deflate(
            "permessage-deflate; server_max_window_bits=10"
        ));
        assert!(!offers_deflate("x-webkit-deflate-frame"));
        let rfc = masked(0xc1, &[0xf2, 0x48, 0xcd, 0xc9, 0xc9, 0x07, 0x00]);
        let (mut open, _client) = socket(&rfc, MAX_BODY);
        open.reader.deflate = true;
        open.reader.take(&open.socket, &open.channel).unwrap();
        assert_eq!(received(receive(&open)), "Hello");
        let long: Vec<u8> = (0..20_000u32).map(|n| (n % 251) as u8).collect();
        assert_eq!(inflate(&deflate(&long), MAX_BODY), Ok(long));
        assert_eq!(inflate(&deflate(&vec![0; 1_000_000]), 1000), Err(1009));
        assert_eq!(inflate(&[0xff, 0xff, 0xff], MAX_BODY), Err(1007));
        assert_eq!(parse_frame(&rfc, MAX_BODY, false, true), Err(1002));
        let mut continued = masked(0x41, b"x");
        continued.extend(masked(0xc0, b"y"));
        let (mut open, _client) = socket(&continued, MAX_BODY);
        open.reader.deflate = true;
        assert_eq!(
            open.reader.take(&open.socket, &open.channel),
            Err(Some(1002u16.to_be_bytes().to_vec()))
        );
    }

    #[test]
    fn a_silent_peer_is_pinged_then_closed_with_1001() {
        let hub = Hub::new(Limits::default()).unwrap();
        let (mut open, mut client) = socket(&[], MAX_BODY);
        open.reader.timeout = Duration::from_millis(100);
        let channel = Arc::clone(&open.channel);
        hub.park(Entry::Socket(open));
        std::thread::sleep(Duration::from_millis(150));
        hub.sweep();
        assert_eq!(server_frame(&mut client), (0x89, Vec::new()));
        std::thread::sleep(Duration::from_millis(150));
        hub.sweep();
        assert_eq!(
            server_frame(&mut client),
            (0x88, 1001u16.to_be_bytes().to_vec())
        );
        assert!(matches!(
            crate::task::receive(&[Value::Channel(channel)]).unwrap(),
            Value::None
        ));
    }

    #[test]
    fn a_peer_that_answers_the_ping_stays_open() {
        let hub = Hub::new(Limits::default()).unwrap();
        let jobs = super::super::server::Jobs::default();
        let (mut open, mut client) = socket(&[], MAX_BODY);
        open.reader.timeout = Duration::from_millis(100);
        let fd = open.socket.fd;
        let channel = Arc::clone(&open.channel);
        hub.park(Entry::Socket(open));
        std::thread::sleep(Duration::from_millis(150));
        hub.sweep();
        assert_eq!(server_frame(&mut client), (0x89, Vec::new()));
        client.write_all(&masked(0x8a, b"")).unwrap();
        client.write_all(&text_frame(b"awake")).unwrap();
        while crate::task::pending(&channel) == 0 {
            assert!(crate::poll::readable(fd, Duration::from_secs(5)));
            let entry = super::lock(&hub.entries).drain().next().unwrap().1;
            hub.readable(entry, &jobs);
        }
        hub.sweep();
        let Some(Entry::Socket(open)) = super::lock(&hub.entries).drain().next().map(|e| e.1)
        else {
            panic!("the socket was closed");
        };
        assert!(!open.reader.pinged);
        assert_eq!(received(receive(&open)), "awake");
    }
}
