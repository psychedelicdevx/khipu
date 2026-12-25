use std::io::{Error, Read, Result as Io};

const FULL: usize = 0xff_ffff;
const LARGEST: usize = 1 << 30;

const LONG_PASSWORD: u32 = 0x1;
const FOUND_ROWS: u32 = 0x2;
const LONG_FLAG: u32 = 0x4;
const WITH_DATABASE: u32 = 0x8;
const PROTOCOL_41: u32 = 0x200;
pub const TLS: u32 = 0x800;
const TRANSACTIONS: u32 = 0x2000;
const LONG_ANSWER: u32 = 0x8000;
const MANY_RESULTS: u32 = 0x2_0000;
const MANY_PREPARED: u32 = 0x4_0000;
const PLUGINS: u32 = 0x8_0000;

const UTF8MB4: u8 = 45;

pub const IN_TRANSACTION: u16 = 0x1;
pub const MORE_RESULTS: u16 = 0x8;
pub const NO_BACKSLASH: u16 = 0x200;

pub const QUERY: u8 = 0x03;
pub const PING: u8 = 0x0e;
pub const PREPARE: u8 = 0x16;
pub const EXECUTE: u8 = 0x17;
pub const CLOSE: u8 = 0x19;
pub const OPTION: u8 = 0x1b;
pub const QUIT: u8 = 0x01;

pub fn read(stream: &mut impl Read, sequence: &mut u8) -> Io<Vec<u8>> {
    let mut body = Vec::new();
    loop {
        let mut head = [0u8; 4];
        stream.read_exact(&mut head)?;
        let len = u32::from_le_bytes([head[0], head[1], head[2], 0]) as usize;
        if head[3] != *sequence {
            return Err(Error::other("the server sent its messages out of order"));
        }
        *sequence = sequence.wrapping_add(1);
        let start = body.len();
        if start + len > LARGEST {
            return Err(Error::other("the server sent a message of over 1 GB"));
        }
        body.resize(start + len, 0);
        stream.read_exact(&mut body[start..])?;
        if len < FULL {
            return Ok(body);
        }
    }
}

pub fn packets(body: &[u8], sequence: &mut u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    let mut rest = body;
    loop {
        let (now, later) = rest.split_at(rest.len().min(FULL));
        out.extend(&(now.len() as u32).to_le_bytes()[..3]);
        out.push(*sequence);
        *sequence = sequence.wrapping_add(1);
        out.extend(now);
        rest = later;
        if now.len() < FULL {
            return out;
        }
    }
}

pub struct Greeting {
    pub thread: u32,
    pub can: u32,
    pub nonce: Vec<u8>,
    pub plugin: String,
}

pub fn greeting(body: &[u8]) -> Result<Greeting, String> {
    if body.first() == Some(&0xff) {
        return Err(failure(body));
    }
    if body.first() != Some(&10) {
        return Err("the server does not speak the MySQL protocol, version 10".to_string());
    }
    read_greeting(&mut Cursor::new(&body[1..]))
        .ok_or_else(|| "the server sent a malformed greeting".to_string())
}

fn read_greeting(at: &mut Cursor) -> Option<Greeting> {
    at.text()?;
    let thread = at.u32()?;
    let mut nonce = at.take(8)?.to_vec();
    at.take(1)?;
    let low = at.u16()?;
    at.take(3)?;
    let can = u32::from(low) | u32::from(at.u16()?) << 16;
    let len = at.u8()?;
    at.take(10)?;
    nonce.extend(at.take(usize::from(len).saturating_sub(8).max(13))?);
    nonce.truncate(20);
    let plugin = at
        .text()
        .unwrap_or_else(|| "mysql_native_password".to_string());
    Some(Greeting {
        thread,
        can,
        nonce,
        plugin,
    })
}

fn wanted(database: &str, tls: bool) -> Vec<u8> {
    let mut want = LONG_PASSWORD
        | FOUND_ROWS
        | LONG_FLAG
        | PROTOCOL_41
        | TRANSACTIONS
        | LONG_ANSWER
        | MANY_RESULTS
        | MANY_PREPARED
        | PLUGINS;
    if !database.is_empty() {
        want |= WITH_DATABASE;
    }
    if tls {
        want |= TLS;
    }
    let mut out = want.to_le_bytes().to_vec();
    out.extend((LARGEST as u32).to_le_bytes());
    out.push(UTF8MB4);
    out.extend([0; 23]);
    out
}

pub fn ask_for_tls(database: &str) -> Vec<u8> {
    wanted(database, true)
}

pub fn sign_in(user: &str, database: &str, tls: bool, answer: &[u8], plugin: &str) -> Vec<u8> {
    let mut out = wanted(database, tls);
    cstr(&mut out, user);
    out.push(answer.len() as u8);
    out.extend(answer);
    if !database.is_empty() {
        cstr(&mut out, database);
    }
    cstr(&mut out, plugin);
    out
}

fn cstr(out: &mut Vec<u8>, text: &str) {
    out.extend(text.as_bytes());
    out.push(0);
}

pub fn failure(body: &[u8]) -> String {
    let code = match body.get(1..3) {
        Some(code) => u16::from_le_bytes([code[0], code[1]]),
        None => 0,
    };
    let rest = body.get(3..).unwrap_or_default();
    let text = match rest.first() {
        Some(b'#') => rest.get(6..).unwrap_or_default(),
        _ => rest,
    };
    format!("mysql error {code}: {}", String::from_utf8_lossy(text))
}

#[derive(Clone, Debug)]
pub struct Column {
    pub name: std::rc::Rc<str>,
    pub kind: u8,
    pub charset: u16,
    pub length: u32,
    pub unsigned: bool,
}

pub fn column(body: &[u8]) -> Option<Column> {
    let mut at = Cursor::new(body);
    for _ in 0..4 {
        at.bytes()?;
    }
    let name = String::from_utf8_lossy(at.bytes()?).into_owned();
    at.bytes()?;
    at.take(1)?;
    Some(Column {
        name: name.into(),
        charset: at.u16()?,
        length: at.u32()?,
        kind: at.u8()?,
        unsigned: at.u16()? & 32 != 0,
    })
}

pub struct Done {
    pub affected: u64,
    pub status: u16,
}

pub fn done(body: &[u8]) -> Option<Done> {
    let mut at = Cursor::new(body.get(1..)?);
    let affected = at.length()?;
    at.length()?;
    Some(Done {
        affected,
        status: at.u16()?,
    })
}

pub fn end_of_rows(body: &[u8]) -> Option<u16> {
    match body {
        [0xfe, _, _, low, high, ..] if body.len() < 9 => Some(u16::from_le_bytes([*low, *high])),
        _ => None,
    }
}

pub fn put_length(out: &mut Vec<u8>, n: usize) {
    match n {
        0..=250 => out.push(n as u8),
        251..=0xffff => {
            out.push(0xfc);
            out.extend((n as u16).to_le_bytes());
        }
        0x1_0000..=0xff_ffff => {
            out.push(0xfd);
            out.extend(&(n as u32).to_le_bytes()[..3]);
        }
        _ => {
            out.push(0xfe);
            out.extend((n as u64).to_le_bytes());
        }
    }
}

pub struct Cursor<'a> {
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    pub fn new(rest: &'a [u8]) -> Cursor<'a> {
        Cursor { rest }
    }
    pub fn rest(&self) -> &'a [u8] {
        self.rest
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(n)?;
        self.rest = rest;
        Some(taken)
    }
    pub fn fixed<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    pub fn u8(&mut self) -> Option<u8> {
        self.fixed().map(u8::from_le_bytes)
    }
    pub fn u16(&mut self) -> Option<u16> {
        self.fixed().map(u16::from_le_bytes)
    }
    pub fn u32(&mut self) -> Option<u32> {
        self.fixed().map(u32::from_le_bytes)
    }
    pub fn u64(&mut self) -> Option<u64> {
        self.fixed().map(u64::from_le_bytes)
    }
    pub fn length(&mut self) -> Option<u64> {
        Some(match self.u8()? {
            small @ 0..=250 => u64::from(small),
            0xfc => u64::from(self.u16()?),
            0xfd => {
                let b = self.fixed::<3>()?;
                u64::from(u32::from_le_bytes([b[0], b[1], b[2], 0]))
            }
            0xfe => self.u64()?,
            _ => return None,
        })
    }
    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.length()?;
        self.take(usize::try_from(len).ok()?)
    }
    pub fn maybe_bytes(&mut self) -> Option<Option<&'a [u8]>> {
        if self.rest.first() == Some(&0xfb) {
            self.rest = &self.rest[1..];
            return Some(None);
        }
        self.bytes().map(Some)
    }
    pub fn text(&mut self) -> Option<String> {
        let end = self.rest.iter().position(|byte| *byte == 0)?;
        let text = String::from_utf8_lossy(&self.rest[..end]).into_owned();
        self.rest = &self.rest[end + 1..];
        Some(text)
    }
}
