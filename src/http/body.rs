use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::ops::Range;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use super::request::Head;
use super::server::{SharedStream, lock, store, take};
use crate::value::{Instance, Value};

pub(super) const IN_MEMORY: usize = 1024 * 1024;
const PIECE: usize = 64 * 1024;
const PIECES: usize = 16;

static SPOOLS: Mutex<Option<HashMap<u64, Weak<Spool>>>> = Mutex::new(None);

pub(super) struct Spool {
    file: File,
    size: usize,
    id: u64,
}

impl Drop for Spool {
    fn drop(&mut self) {
        take(&SPOOLS, self.id);
    }
}

impl Spool {
    fn keep(file: File, size: usize) -> Arc<Spool> {
        Arc::new_cyclic(|spool| Spool {
            file,
            size,
            id: store(&SPOOLS, Weak::clone(spool)),
        })
    }

    pub(super) fn id(&self) -> Value {
        Value::Number(self.id as f64)
    }

    fn named(id: f64) -> Option<Arc<Spool>> {
        lock(&SPOOLS).as_ref()?.get(&(id as u64))?.upgrade()
    }

    pub(super) fn read(&self, range: Range<usize>) -> Result<Vec<u8>, String> {
        let mut bytes = vec![0; range.len()];
        self.file
            .read_exact_at(&mut bytes, range.start as u64)
            .map(|()| bytes)
            .map_err(broken)
    }

    pub(super) fn whole(&self) -> Vec<u8> {
        self.read(0..self.size).unwrap_or_else(|error| {
            crate::log::write(crate::log::ERROR, &error, &[]);
            Vec::new()
        })
    }
}

fn broken(error: std::io::Error) -> String {
    format!("cannot read the request from its temporary file: {error}")
}

pub(super) struct Filling {
    file: File,
    got: usize,
    pub(super) head: Head,
    pub(super) keep_alive: bool,
}

pub(super) enum Filled {
    Whole,
    Later,
    Again,
    Gone,
}

impl Filling {
    pub(super) fn start(
        buf: &mut Vec<u8>,
        head: Head,
        keep_alive: bool,
    ) -> std::io::Result<Filling> {
        let mut file = temporary()?;
        let got = buf.len() - head.body.start;
        file.write_all(&buf[head.body.start..])?;
        buf.truncate(head.body.start);
        buf.shrink_to_fit();
        Ok(Filling {
            file,
            got,
            head,
            keep_alive,
        })
    }

    pub(super) fn read(&mut self, stream: &SharedStream) -> std::io::Result<Filled> {
        let mut piece = [0; PIECE];
        for _ in 0..PIECES {
            let left = self.head.body.len() - self.got;
            if left == 0 {
                return Ok(Filled::Whole);
            }
            match lock(stream).read(&mut piece[..left.min(PIECE)]) {
                Ok(0) => return Ok(Filled::Gone),
                Ok(read) => {
                    self.file.write_all(&piece[..read])?;
                    self.got += read;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    return Ok(Filled::Later);
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return Ok(Filled::Gone),
            }
        }
        Ok(Filled::Again)
    }

    pub(super) fn done(self) -> (Head, bool, Arc<Spool>) {
        let mut head = self.head;
        let spool = Spool::keep(self.file, head.body.len());
        head.body.end = head.body.start;
        (head, self.keep_alive, spool)
    }
}

fn temporary() -> std::io::Result<File> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let path = std::env::temp_dir().join(format!(
            "khipu-body-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let made = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        match made {
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
            Ok(file) => return std::fs::remove_file(&path).map(|()| file),
        }
    }
}

pub(super) enum Body {
    Memory(Rc<Vec<u8>>),
    Spooled(Arc<Spool>),
}

impl Body {
    pub(super) fn of(request: &Instance) -> Body {
        if let Value::Number(id) = request.beyond("spool")
            && let Some(spool) = Spool::named(id)
        {
            return Body::Spooled(spool);
        }
        let named = |name: &str| {
            let at = request.def.fields.iter().position(|f| &**f == name)?;
            request.field(at)
        };
        Body::Memory(match (named("bytes"), named("body")) {
            (Some(Value::Bytes(bytes)), _) if !bytes.is_empty() => bytes,
            (_, Some(Value::Str(text))) => Rc::new(text.as_bytes().to_vec()),
            _ => Rc::default(),
        })
    }

    pub(super) fn len(&self) -> usize {
        match self {
            Body::Memory(bytes) => bytes.len(),
            Body::Spooled(spool) => spool.size,
        }
    }

    pub(super) fn read(&self, range: Range<usize>) -> Result<Cow<'_, [u8]>, String> {
        match self {
            Body::Memory(bytes) => Ok(Cow::Borrowed(&bytes[range])),
            Body::Spooled(spool) => spool.read(range).map(Cow::Owned),
        }
    }

    pub(super) fn find(&self, wanted: &[u8], from: usize) -> Result<Option<usize>, String> {
        let mut at = from;
        while at + wanted.len() <= self.len() {
            let end = match self {
                Body::Memory(bytes) => bytes.len(),
                Body::Spooled(_) => (at + PIECE).min(self.len()),
            };
            if let Some(found) = position(&self.read(at..end)?, wanted) {
                return Ok(Some(at + found));
            }
            if end == self.len() {
                break;
            }
            at = end + 1 - wanted.len();
        }
        Ok(None)
    }

    pub(super) fn hold(&self, range: Range<usize>) -> Value {
        match self {
            Body::Memory(bytes) => Value::Bytes(Rc::new(bytes[range].to_vec())),
            Body::Spooled(spool) => Value::list(vec![
                spool.id(),
                Value::Number(range.start as f64),
                Value::Number(range.end as f64),
            ]),
        }
    }
}

pub(super) enum Held {
    Memory(Rc<Vec<u8>>),
    Spooled(Arc<Spool>, Range<usize>),
}

impl Held {
    pub(super) fn of(value: &Value) -> Result<Held, String> {
        let place = match value {
            Value::Bytes(bytes) => return Ok(Held::Memory(Rc::clone(bytes))),
            Value::List(place) => place.borrow().to_vec(),
            _ => Vec::new(),
        };
        let [Value::Number(id), Value::Number(start), Value::Number(end)] = place[..] else {
            return Err(format!(
                "'held' should be bytes or what a form gave, got {}",
                value.type_name()
            ));
        };
        let spool = Spool::named(id)
            .ok_or("an upload can only be read until its request is answered".to_string())?;
        let end = (end as usize).min(spool.size);
        Ok(Held::Spooled(spool, (start as usize).min(end)..end))
    }

    pub(super) fn bytes(self) -> Result<Rc<Vec<u8>>, String> {
        match self {
            Held::Memory(bytes) => Ok(bytes),
            Held::Spooled(spool, range) => spool.read(range).map(Rc::new),
        }
    }

    pub(super) fn save(self, path: &str) -> Result<(), String> {
        let failed = |error: std::io::Error| format!("cannot write {path}: {error}");
        match self {
            Held::Memory(bytes) => std::fs::write(path, bytes.as_slice()).map_err(failed),
            Held::Spooled(spool, range) => {
                let mut file = File::create(path).map_err(failed)?;
                for at in range.clone().step_by(PIECE) {
                    let piece = spool.read(at..(at + PIECE).min(range.end))?;
                    file.write_all(&piece).map_err(failed)?;
                }
                Ok(())
            }
        }
    }
}

fn position(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = bytes[from..].iter().position(|byte| *byte == wanted[0]) {
        if bytes[from + at..].starts_with(wanted) {
            return Some(from + at);
        }
        from += at + 1;
    }
    None
}
