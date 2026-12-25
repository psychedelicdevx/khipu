use std::io::{Read, Seek, SeekFrom};

use crate::stdlib::failed;
use crate::value::{Value, charge};

const PIECE: usize = 1 << 16;
const LONGEST: usize = 1 << 24;
const MARK: &str = "\u{feff}";

pub(crate) struct Place {
    pub start: u64,
    pub line: usize,
}

impl Place {
    pub fn of(state: &[Value]) -> Place {
        let count = |at: usize, first: u64| match state.get(at) {
            Some(Value::Number(n)) => *n as u64,
            _ => first,
        };
        Place {
            start: count(0, 0),
            line: count(1, 1) as usize,
        }
    }
}

pub(crate) struct Taken<T> {
    pub found: T,
    pub bytes: usize,
    pub line: usize,
}

pub(crate) fn next<T>(
    path: &str,
    place: &Place,
    what: &str,
    mut take: impl FnMut(&str, bool) -> Result<Taken<T>, String>,
) -> Result<(T, Option<Place>), String> {
    crate::allow::file(path)?;
    let cannot = |error| failed("read", path, error);
    let wrong = |reason: String| format!("cannot read {path}: {reason}");
    let mut file = std::fs::File::open(path).map_err(cannot)?;
    file.seek(SeekFrom::Start(place.start)).map_err(cannot)?;
    let mut held = Vec::new();
    let mut want = PIECE;
    loop {
        let missing = (want - held.len()) as u64;
        let read = (&mut file)
            .take(missing)
            .read_to_end(&mut held)
            .map_err(cannot)?;
        let last = (read as u64) < missing;
        let text = match std::str::from_utf8(&held) {
            Ok(text) => text,
            Err(error) => {
                let before = &held[..error.valid_up_to()];
                if last || error.error_len().is_some() {
                    let lines = before.iter().filter(|&&byte| byte == b'\n').count();
                    let line = place.line + lines;
                    return Err(wrong(format!("line {line} is not UTF-8 text")));
                }
                std::str::from_utf8(before).unwrap_or_default()
            }
        };
        let plain = text.strip_prefix(MARK).filter(|_| place.start == 0);
        let plain = plain.unwrap_or(text);
        let taken = take(plain, last).map_err(wrong)?;
        charge(taken.bytes);
        if last {
            return Ok((taken.found, None));
        }
        if taken.bytes > 0 {
            let bytes = text.len() - plain.len() + taken.bytes;
            let next = Place {
                start: place.start + bytes as u64,
                line: taken.line,
            };
            return Ok((taken.found, Some(next)));
        }
        if want >= LONGEST {
            return Err(wrong(format!(
                "the {what} at line {} is longer than {} MB",
                place.line,
                LONGEST >> 20
            )));
        }
        want *= 2;
    }
}
