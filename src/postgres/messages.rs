use std::io::Read;

pub const SSL_REQUEST: [u8; 8] = [0, 0, 0, 8, 4, 210, 22, 47];

pub fn startup(user: &str, database: &str) -> Vec<u8> {
    let mut body = 196_608u32.to_be_bytes().to_vec();
    for (key, value) in [
        ("user", user),
        ("database", database),
        ("client_encoding", "UTF8"),
        ("DateStyle", "ISO"),
    ] {
        cstr(&mut body, key);
        cstr(&mut body, value);
    }
    body.push(0);
    let mut out = (body.len() as u32 + 4).to_be_bytes().to_vec();
    out.extend(body);
    out
}

pub fn sasl_initial(mechanism: &str, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    cstr(&mut body, mechanism);
    body.extend((data.len() as u32).to_be_bytes());
    body.extend(data);
    frame(b'p', &body)
}

pub fn sasl_response(data: &[u8]) -> Vec<u8> {
    frame(b'p', data)
}

pub fn extended(sql: &str, params: &[Option<String>]) -> Vec<u8> {
    let mut parse = Vec::new();
    cstr(&mut parse, "");
    cstr(&mut parse, sql);
    parse.extend(0u16.to_be_bytes());

    let mut bind = Vec::new();
    cstr(&mut bind, "");
    cstr(&mut bind, "");
    bind.extend(0u16.to_be_bytes());
    bind.extend((params.len() as u16).to_be_bytes());
    for param in params {
        match param {
            Some(text) => {
                bind.extend((text.len() as u32).to_be_bytes());
                bind.extend(text.as_bytes());
            }
            None => bind.extend((-1i32).to_be_bytes()),
        }
    }
    bind.extend(0u16.to_be_bytes());

    let mut out = frame(b'P', &parse);
    out.extend(frame(b'B', &bind));
    out.extend(frame(b'D', b"P\0"));
    out.extend(frame(b'E', &[0, 0, 0, 0, 0]));
    out.extend(sync());
    out
}

pub fn query(sql: &str) -> Vec<u8> {
    let mut body = Vec::new();
    cstr(&mut body, sql);
    frame(b'Q', &body)
}

pub fn refuse_copy() -> Vec<u8> {
    frame(b'f', b"khipu sends no rows to a copy statement\0")
}

pub fn sync() -> Vec<u8> {
    frame(b'S', &[])
}

pub fn terminate() -> Vec<u8> {
    frame(b'X', &[])
}

fn cstr(out: &mut Vec<u8>, text: &str) {
    out.extend(text.as_bytes());
    out.push(0);
}

fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 5);
    out.push(kind);
    out.extend((body.len() as u32 + 4).to_be_bytes());
    out.extend(body);
    out
}

pub struct Column {
    pub name: String,
    pub oid: u32,
}

pub enum Backend {
    Authentication(u32, Vec<u8>),
    Ready(u8),
    Error(String),
    RowDescription(Vec<Column>),
    DataRow(Vec<Option<Vec<u8>>>),
    CommandComplete(String),
    CopyIn,
    Other,
}

pub fn read(stream: &mut impl Read) -> std::io::Result<Backend> {
    let mut head = [0u8; 5];
    stream.read_exact(&mut head)?;
    let len = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if !(4..=1 << 30).contains(&len) {
        return Err(std::io::Error::other(format!(
            "the server sent a message of {len} bytes"
        )));
    }
    let mut body = vec![0u8; len - 4];
    stream.read_exact(&mut body)?;
    decode(head[0], &body).ok_or_else(|| {
        std::io::Error::other(format!(
            "the server sent a malformed '{}' message",
            head[0] as char
        ))
    })
}

fn decode(kind: u8, body: &[u8]) -> Option<Backend> {
    let mut at = Cursor { body, at: 0 };
    Some(match kind {
        b'R' => Backend::Authentication(at.u32()?, body.get(4..)?.to_vec()),
        b'Z' => Backend::Ready(*body.first()?),
        b'E' => Backend::Error(error_text(&mut at)?),
        b'T' => {
            let count = at.u16()?;
            let mut columns = Vec::with_capacity(count as usize);
            for _ in 0..count {
                let name = at.cstr()?;
                at.skip(6)?;
                let oid = at.u32()?;
                at.skip(8)?;
                columns.push(Column { name, oid });
            }
            Backend::RowDescription(columns)
        }
        b'D' => {
            let count = at.u16()?;
            let mut values = Vec::with_capacity(count as usize);
            for _ in 0..count {
                let len = at.u32()? as i32;
                values.push(if len < 0 {
                    None
                } else {
                    Some(at.take(len as usize)?.to_vec())
                });
            }
            Backend::DataRow(values)
        }
        b'C' => Backend::CommandComplete(at.cstr()?),
        b'G' => Backend::CopyIn,
        _ => Backend::Other,
    })
}

fn error_text(at: &mut Cursor) -> Option<String> {
    let (mut code, mut message) = (String::new(), String::new());
    loop {
        let field = *at.take(1)?.first()?;
        if field == 0 {
            break;
        }
        let value = at.cstr()?;
        match field {
            b'C' => code = value,
            b'M' => message = value,
            _ => {}
        }
    }
    Some(format!("postgres error {code}: {message}"))
}

struct Cursor<'a> {
    body: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let slice = self.body.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(slice)
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        self.take(n).map(|_| ())
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn cstr(&mut self) -> Option<String> {
        let rest = self.body.get(self.at..)?;
        let end = rest.iter().position(|b| *b == 0)?;
        self.at += end + 1;
        Some(String::from_utf8_lossy(&rest[..end]).into_owned())
    }
}
