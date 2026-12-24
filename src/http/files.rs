use std::collections::HashMap;
use std::fs::Metadata;
use std::io::Write;
use std::ops::Range;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use super::body::IN_MEMORY;
use super::form::header;
use super::server::lock;
use crate::cookie::http_date;
use crate::encoding::percent_decode;
use crate::value::{Value, expect_text as text};

const COMPRESS_FROM: usize = 1024;
const KEPT: usize = 16 * 1024 * 1024;

type Headers = Vec<(Rc<str>, Value)>;
type Compressed = HashMap<PathBuf, (String, Vec<u8>)>;

static COMPRESSED: Mutex<Option<Compressed>> = Mutex::new(None);

pub fn files(args: &[Value]) -> Result<Value, String> {
    let folder = text(&args[0], "Http.files")?;
    let method = text(&args[1], "Http.files")?;
    let path = text(&args[2], "Http.files")?;
    crate::allow::file(folder)?;
    let folder = Path::new(folder)
        .canonicalize()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => format!("cannot read {folder}: it does not exist"),
            _ => format!("cannot read {folder}: {error}"),
        })?;
    if !matches!(method, "GET" | "HEAD") {
        let allowed = vec![field("allow", "GET, HEAD")];
        return Ok(plain(405, "method not allowed", allowed));
    }
    let answer = match find(&folder, path) {
        Some(Found::File(file)) => send(&folder, &file, &args[3]),
        Some(Found::Folder) => {
            let there = vec![field("location", &format!("{path}/"))];
            Some(plain(301, "moved permanently", there))
        }
        None => None,
    };
    Ok(answer.unwrap_or_else(|| plain(404, "not found", Vec::new())))
}

fn field(name: &str, value: &str) -> (Rc<str>, Value) {
    (Rc::from(name), Value::str(value))
}

fn answer(status: u16, body: Value, headers: Headers) -> Value {
    Value::list(vec![
        Value::Number(f64::from(status)),
        body,
        Value::record(headers),
    ])
}

fn plain(status: u16, body: &str, mut headers: Headers) -> Value {
    headers.push(field("content-type", "text/plain; charset=utf-8"));
    answer(status, Value::str(body), headers)
}

struct Entry {
    path: PathBuf,
    about: Metadata,
}

enum Found {
    File(Entry),
    Folder,
}

fn find(folder: &Path, path: &str) -> Option<Found> {
    let decoded = percent_decode(&path.replace('+', "%2B"));
    let inner = decoded.strip_prefix('/')?;
    let (inner, listed) = match inner.strip_suffix('/') {
        Some(inner) => (inner, true),
        None => (inner, inner.is_empty()),
    };
    let mut wanted = folder.to_path_buf();
    if !inner.is_empty() {
        for part in inner.split('/') {
            let hidden = part.starts_with('.') && part != ".well-known";
            if part.is_empty() || hidden || part.contains(['\\', '\0']) {
                return None;
            }
            wanted.push(part);
        }
    }
    let entry = inside(folder, &wanted)?;
    match (entry.about.is_dir(), listed) {
        (true, true) => inside(folder, &wanted.join("index.html"))
            .filter(|index| index.about.is_file())
            .map(Found::File),
        (true, false) => inside(folder, &wanted.join("index.html")).map(|_| Found::Folder),
        (false, false) if entry.about.is_file() => Some(Found::File(entry)),
        (false, _) => None,
    }
}

fn inside(folder: &Path, wanted: &Path) -> Option<Entry> {
    let path = wanted.canonicalize().ok()?;
    if !path.starts_with(folder) {
        return None;
    }
    let about = path.metadata().ok()?;
    Some(Entry { path, about })
}

fn send(folder: &Path, file: &Entry, asked: &Value) -> Option<Value> {
    let asked = |name: &str| header(asked, name);
    let name = file.path.extension().and_then(|name| name.to_str());
    let (kind, compressible) = kind(&name.unwrap_or("").to_ascii_lowercase());
    let range = asked("range");
    let accepted = asked("accept-encoding").filter(|_| range.is_none());
    let accepts = |encoding: &str| {
        let accepted = accepted.as_deref();
        accepted.is_some_and(|accepted| accepts(accepted, encoding))
    };
    let beside = |encoding: &str, ending: &str| {
        let mut path = file.path.clone().into_os_string();
        path.push(ending);
        let entry = inside(folder, Path::new(&path)).filter(|entry| entry.about.is_file())?;
        Some((encoding.to_string(), entry))
    };
    let ready = [("br", ".br"), ("gzip", ".gz")]
        .into_iter()
        .filter(|(encoding, _)| accepts(encoding))
        .find_map(|(encoding, ending)| beside(encoding, ending));
    let (encoding, chosen) = match &ready {
        Some((encoding, entry)) => (Some(encoding.as_str()), entry),
        None => (None, file),
    };
    let size = usize::try_from(chosen.about.len()).ok()?;
    let compress = ready.is_none()
        && compressible
        && (COMPRESS_FROM..=IN_MEMORY).contains(&size)
        && accepts("gzip");
    let mut tag = tag(&chosen.about, encoding.unwrap_or(""));
    let compressed = compress
        .then(|| compressed(&chosen.path, &tag))
        .flatten()
        .filter(|bytes| bytes.len() < size);
    let encoding = if compressed.is_some() {
        tag.insert_str(tag.len() - 1, "-gzip");
        Some("gzip")
    } else {
        encoding
    };
    let modified = http_date(u64::try_from(chosen.about.mtime()).unwrap_or(0));
    let mut headers = vec![
        field("etag", &tag),
        field("last-modified", &modified),
        field("cache-control", "no-cache"),
        field("vary", "accept-encoding"),
    ];
    let fresh = match asked("if-none-match") {
        Some(known) => known.split(',').any(|known| {
            let known = known.trim();
            known == "*" || known.strip_prefix("W/").unwrap_or(known) == tag
        }),
        None => asked("if-modified-since").is_some_and(|since| since.trim() == modified),
    };
    if fresh {
        return Some(answer(304, Value::str(""), headers));
    }
    headers.push(field("content-type", kind));
    headers.push(field("x-content-type-options", "nosniff"));
    if let Some(encoding) = encoding {
        headers.push(field("content-encoding", encoding));
    } else {
        headers.push(field("accept-ranges", "bytes"));
    }
    if let Some(compressed) = compressed {
        return Some(answer(200, Value::Bytes(Rc::new(compressed)), headers));
    }
    let still = asked("if-range").is_none_or(|known| known == tag || known == modified);
    let part = range
        .filter(|_| still)
        .and_then(|range| part_of(&range, size));
    let (status, range) = match part {
        None => (200, 0..size),
        Some(None) => {
            headers.push(field("content-range", &format!("bytes */{size}")));
            return Some(answer(416, Value::str(""), headers));
        }
        Some(Some(part)) => {
            let place = format!("bytes {}-{}/{size}", part.start, part.end - 1);
            headers.push(field("content-range", &place));
            (206, part)
        }
    };
    Some(answer(status, body(&chosen.path, range, size)?, headers))
}

fn body(path: &Path, range: Range<usize>, size: usize) -> Option<Value> {
    let path = path.to_str()?;
    if range.len() <= IN_MEMORY && size <= IN_MEMORY {
        let bytes = crate::kept::read(path).ok()?;
        return if range.len() == bytes.len() {
            Some(Value::Bytes(bytes))
        } else {
            let part = bytes.get(range)?;
            Some(Value::Bytes(Rc::new(part.to_vec())))
        };
    }
    Some(Value::record(vec![
        field("khipu_file", path),
        (Rc::from("start"), Value::Number(range.start as f64)),
        (Rc::from("end"), Value::Number(range.end as f64)),
    ]))
}

fn tag(about: &Metadata, encoding: &str) -> String {
    let changed = about
        .mtime()
        .wrapping_mul(1_000_000_000)
        .wrapping_add(about.mtime_nsec());
    let dash = if encoding.is_empty() { "" } else { "-" };
    format!("\"{:x}-{changed:x}{dash}{encoding}\"", about.len())
}

fn part_of(range: &str, size: usize) -> Option<Option<Range<usize>>> {
    let (first, last) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    if [first, last]
        .iter()
        .any(|text| !text.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return None;
    }
    let number = |text: &str| text.parse::<usize>().unwrap_or(usize::MAX);
    let part = match (first, last) {
        ("", "") => return None,
        ("", last) => size - number(last).min(size)..size,
        (first, "") => number(first)..size,
        (first, last) if number(last) < number(first) => return None,
        (first, last) => number(first)..number(last).saturating_add(1).min(size),
    };
    Some((part.start < part.end).then_some(part))
}

pub(super) fn accepts(accepted: &str, encoding: &str) -> bool {
    let quality = |wanted: &str| {
        accepted.split(',').find_map(|item| {
            let mut parts = item.split(';').map(str::trim);
            if !parts.next()?.eq_ignore_ascii_case(wanted) {
                return None;
            }
            let quality = parts.find_map(|part| part.strip_prefix("q="));
            Some(quality.is_none_or(|q| q.parse::<f64>().is_ok_and(|q| q > 0.0)))
        })
    };
    quality(encoding).or_else(|| quality("*")).unwrap_or(false)
}

fn compressed(path: &Path, tag: &str) -> Option<Vec<u8>> {
    if let Some(kept) = lock(&COMPRESSED).as_ref()
        && let Some((known, bytes)) = kept.get(path)
        && known == tag
    {
        return Some(bytes.clone());
    }
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&std::fs::read(path).ok()?).ok()?;
    let bytes = encoder.finish().ok()?;
    let mut kept = lock(&COMPRESSED);
    let kept = kept.get_or_insert_with(HashMap::new);
    let size: usize = kept.values().map(|(_, bytes)| bytes.len()).sum();
    if size + bytes.len() > KEPT {
        kept.clear();
    }
    kept.insert(path.to_path_buf(), (tag.to_string(), bytes.clone()));
    Some(bytes)
}

pub(super) fn kind(ending: &str) -> (&'static str, bool) {
    match ending {
        "html" | "htm" => ("text/html; charset=utf-8", true),
        "css" => ("text/css; charset=utf-8", true),
        "js" | "mjs" => ("text/javascript; charset=utf-8", true),
        "json" | "map" => ("application/json", true),
        "webmanifest" => ("application/manifest+json", true),
        "txt" => ("text/plain; charset=utf-8", true),
        "md" => ("text/markdown; charset=utf-8", true),
        "csv" => ("text/csv; charset=utf-8", true),
        "xml" => ("application/xml", true),
        "svg" => ("image/svg+xml", true),
        "wasm" => ("application/wasm", true),
        "ttf" => ("font/ttf", true),
        "otf" => ("font/otf", true),
        "ico" => ("image/x-icon", true),
        "woff" => ("font/woff", false),
        "woff2" => ("font/woff2", false),
        "png" => ("image/png", false),
        "jpg" | "jpeg" => ("image/jpeg", false),
        "gif" => ("image/gif", false),
        "webp" => ("image/webp", false),
        "avif" => ("image/avif", false),
        "pdf" => ("application/pdf", false),
        "zip" => ("application/zip", false),
        "gz" => ("application/gzip", false),
        "mp4" => ("video/mp4", false),
        "webm" => ("video/webm", false),
        "mp3" => ("audio/mpeg", false),
        "ogg" => ("audio/ogg", false),
        "wav" => ("audio/wav", false),
        _ => ("application/octet-stream", false),
    }
}

#[cfg(test)]
mod tests;
