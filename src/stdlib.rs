use std::cell::{Cell, Ref};
use std::fmt::Write;
use std::rc::Rc;

use crate::places;
use crate::value::{
    List, Native, Value, brief, charge, equal, expect_number as number, expect_text as text,
};

pub const PRELUDE: &str = include_str!("prelude.kp");

pub static NATIVES: [Native; 52] = [
    native("snapshot#", crate::snapshot::check),
    native("upper#", upper),
    native("lower#", lower),
    native("trim#", trim),
    native("split#", split),
    native("chars#", chars),
    native("contains#", contains),
    native("starts_with#", starts_with),
    native("ends_with#", ends_with),
    native("replace#", replace),
    native("escape_html#", escape_html),
    native("index_of#", index_of),
    native("slice#", slice),
    native("repeat#", repeat),
    native("to_number#", to_number),
    native("to_string#", to_string),
    native("pop#", pop),
    native("insert#", insert),
    native("remove#", remove),
    native("join#", join),
    native("reversed#", reversed),
    native("sorted#", sorted),
    native("sort_by_keys#", sort_by_keys),
    native("concat#", concat),
    native("math#", math),
    native("math2#", math2),
    native("random#", random),
    native("sum#", sum),
    native("min#", min),
    native("max#", max),
    native("first#", first),
    native("last#", last),
    native("lines#", lines),
    native("read_file#", read_file),
    native("read_bytes#", read_bytes),
    native("bytes_text#", bytes_text),
    native("string_bytes#", string_bytes),
    native("write_file#", write_file),
    native("write_bytes#", write_bytes),
    native("bytes_from#", bytes_from),
    native("append_file#", append_file),
    native("file_exists#", file_exists),
    native("delete_file#", delete_file),
    native("list_dir#", list_dir),
    native("input#", input),
    native("args#", args),
    native("env#", env),
    native("now#", now),
    native("exit#", exit),
    native("contract#", contract),
    native("show#", show),
    native("items#", taken_apart),
];

static ARGS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();

pub fn set_args(args: Vec<String>) {
    let _ = ARGS.set(args);
}

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

pub(crate) fn whole(value: &Value, what: &str) -> Result<i64, String> {
    let n = number(value, what)?;
    if n.fract() != 0.0 {
        return Err(format!("{what} needs a whole number, got {n}"));
    }
    Ok(n as i64)
}

fn items<'a>(value: &'a Value, what: &str) -> Result<Ref<'a, List>, String> {
    match value {
        Value::List(items) => {
            let items = items.borrow();
            charge(items.len());
            Ok(items)
        }
        other => Err(format!("{what} needs a list, got {}", other.type_name())),
    }
}

fn strings(parts: impl Iterator<Item = String>) -> Value {
    Value::list(parts.map(Value::text).collect())
}

fn exact(mut text: String) -> Value {
    text.shrink_to_fit();
    Value::text(text)
}

fn upper(args: &[Value]) -> Result<Value, String> {
    Ok(Value::text(text(&args[0], "upper")?.to_uppercase()))
}

fn lower(args: &[Value]) -> Result<Value, String> {
    Ok(Value::text(text(&args[0], "lower")?.to_lowercase()))
}

fn trim(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "trim")?;
    let trimmed = whole.trim();
    if trimmed.len() == whole.len() {
        return Ok(args[0].clone());
    }
    Ok(Value::str(trimmed))
}

fn split(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "split")?;
    let separator = text(&args[1], "split")?;
    if separator.is_empty() {
        return Ok(strings(whole.chars().map(String::from)));
    }
    Ok(strings(whole.split(separator).map(String::from)))
}

fn chars(args: &[Value]) -> Result<Value, String> {
    Ok(strings(text(&args[0], "chars")?.chars().map(String::from)))
}

fn find(list: &Value, wanted: &Value, what: &str) -> Result<Option<usize>, String> {
    let items = items(list, what)?;
    Ok(match (&*items, wanted) {
        (List::Numbers(numbers), Value::Number(wanted)) => {
            numbers.iter().position(|number| number == wanted)
        }
        _ => items
            .iter()
            .position(|item| equal(&item, wanted) == Some(true)),
    })
}

fn contains(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Str(whole) => Ok(Value::Bool(whole.contains(text(&args[1], "contains")?))),
        list => Ok(Value::Bool(find(list, &args[1], "contains")?.is_some())),
    }
}

fn starts_with(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "starts_with")?;
    Ok(Value::Bool(
        whole.starts_with(text(&args[1], "starts_with")?),
    ))
}

fn ends_with(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "ends_with")?;
    Ok(Value::Bool(whole.ends_with(text(&args[1], "ends_with")?)))
}

fn replace(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "replace")?;
    let from = text(&args[1], "replace")?;
    let to = text(&args[2], "replace")?;
    if from.is_empty() || !whole.contains(from) {
        return Ok(args[0].clone());
    }
    Ok(exact(whole.replace(from, to)))
}

fn escape_html(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "escape")?;
    let mut escaped = String::new();
    let mut copied = 0;
    for (at, byte) in whole.bytes().enumerate() {
        let entity = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            b'"' => "&quot;",
            b'\'' => "&#39;",
            _ => continue,
        };
        if copied == 0 {
            escaped.reserve(whole.len() + 16);
        }
        escaped.push_str(&whole[copied..at]);
        escaped.push_str(entity);
        copied = at + 1;
    }
    if copied == 0 {
        return Ok(args[0].clone());
    }
    escaped.push_str(&whole[copied..]);
    Ok(exact(escaped))
}

fn index_of(args: &[Value]) -> Result<Value, String> {
    let found = match &args[0] {
        Value::Str(whole) => {
            let part = text(&args[1], "index_of")?;
            whole.find(part).map(|byte| whole[..byte].chars().count())
        }
        list => find(list, &args[1], "index_of")?,
    };
    Ok(found.map_or(Value::None, |at| Value::Number(at as f64)))
}

fn bounds(len: usize, start: &Value, end: &Value) -> Result<(usize, usize), String> {
    let clamp = |n: i64| {
        let n = if n < 0 { len as i64 + n } else { n };
        n.clamp(0, len as i64) as usize
    };
    let start = clamp(whole(start, "slice")?);
    let end = clamp(whole(end, "slice")?);
    Ok((start, end.max(start)))
}

fn slice(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Bytes(bytes) => {
            let (start, end) = bounds(bytes.len(), &args[1], &args[2])?;
            charge(end - start);
            Ok(Value::Bytes(Rc::new(bytes[start..end].to_vec())))
        }
        Value::Str(whole) => {
            let from_end = |at: &Value| matches!(at, Value::Number(n) if *n < 0.0);
            let len = if args[1..].iter().any(from_end) {
                places::count(whole)
            } else {
                whole.len()
            };
            let (start, end) = bounds(len, &args[1], &args[2])?;
            let (start, end) = places::bytes_of(whole, start, end);
            Ok(Value::str(&whole[start..end]))
        }
        list => {
            let items = items(list, "slice")?;
            let (start, end) = bounds(items.len(), &args[1], &args[2])?;
            charge(end - start);
            Ok(Value::from_list(items.part(start, end)))
        }
    }
}

fn repeat(args: &[Value]) -> Result<Value, String> {
    let count = whole(&args[1], "repeat")?;
    if count < 0 {
        return Err(format!("repeat needs a count of 0 or more, got {count}"));
    }
    if let Value::List(items) = &args[0] {
        let items = items.borrow();
        let len = (items.len() as u128) * (count as u128);
        if len > 100_000_000 {
            return Err("repeat would make a list of more than 100 million items".to_string());
        }
        let len = len as usize;
        charge(len);
        return Ok(Value::from_list(match &*items {
            List::Numbers(items) => {
                List::Numbers(items.iter().copied().cycle().take(len).collect())
            }
            items => List::from_values(items.values().iter().cycle().take(len).cloned().collect()),
        }));
    }
    let piece = text(&args[0], "repeat")?;
    if (piece.len() as u128) * (count as u128) > 1 << 30 {
        return Err("repeat would make a string longer than 1 GB".to_string());
    }
    Ok(Value::text(piece.repeat(count as usize)))
}

fn to_number(args: &[Value]) -> Result<Value, String> {
    let parsed = text(&args[0], "to_number")?.trim().parse::<f64>().ok();
    Ok(parsed
        .filter(|n| n.is_finite())
        .map_or(Value::None, Value::Number))
}

fn to_string(args: &[Value]) -> Result<Value, String> {
    Ok(Value::text(args[0].to_string()))
}

fn pop(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::List(items) => Ok(items.borrow_mut().pop().unwrap_or(Value::None)),
        other => Err(format!("pop needs a list, got {}", other.type_name())),
    }
}

fn position(list: &Value, index: &Value, extra: usize, what: &str) -> Result<usize, String> {
    let len = match list {
        Value::List(items) => items.borrow().len(),
        other => return Err(format!("{what} needs a list, got {}", other.type_name())),
    };
    let at = whole(index, what)?;
    if at < 0 || at as usize >= len + extra {
        return Err(format!(
            "{what} index {at} is outside a list of length {len}"
        ));
    }
    Ok(at as usize)
}

fn insert(args: &[Value]) -> Result<Value, String> {
    let at = position(&args[0], &args[1], 1, "insert")?;
    if let Value::List(items) = &args[0] {
        charge(items.borrow().len() - at);
        items.borrow_mut().insert(at, args[2].clone());
    }
    Ok(Value::None)
}

fn remove(args: &[Value]) -> Result<Value, String> {
    let at = position(&args[0], &args[1], 0, "remove")?;
    match &args[0] {
        Value::List(items) => {
            charge(items.borrow().len() - at);
            Ok(items.borrow_mut().remove(at))
        }
        _ => Ok(Value::None),
    }
}

fn join(args: &[Value]) -> Result<Value, String> {
    let separator = text(&args[1], "join")?;
    let mut joined = String::new();
    for (at, item) in items(&args[0], "join")?.iter().enumerate() {
        if at > 0 {
            joined.push_str(separator);
        }
        match &item {
            Value::Str(text) => joined.push_str(text),
            other => {
                let _ = write!(joined, "{other}");
            }
        }
    }
    Ok(exact(joined))
}

fn reversed(args: &[Value]) -> Result<Value, String> {
    let items = items(&args[0], "reversed")?;
    charge(items.len());
    Ok(Value::from_list(match items.numbers() {
        Some(mut numbers) => {
            numbers.reverse();
            List::Numbers(numbers)
        }
        None => List::from_values(items.values().iter().rev().cloned().collect()),
    }))
}

#[inline]
pub(crate) fn order(
    a: &Value,
    b: &Value,
    work: &Cell<usize>,
) -> Result<std::cmp::Ordering, String> {
    if let (Value::List(x), Value::List(y)) = (a, b) {
        let (x, y) = (x.borrow(), y.borrow());
        for (a, b) in x.iter().zip(y.iter()) {
            let found = order_plain(&a, &b, work)?;
            if found.is_ne() {
                return Ok(found);
            }
        }
        return Ok(x.len().cmp(&y.len()));
    }
    order_plain(a, b, work)
}

#[inline]
fn order_plain(a: &Value, b: &Value, work: &Cell<usize>) -> Result<std::cmp::Ordering, String> {
    work.set(work.get() + 1);
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => Ok(x.total_cmp(y)),
        (Value::Str(x), Value::Str(y)) => {
            work.set(work.get() + x.len().min(y.len()));
            Ok(x.cmp(y))
        }
        (x, y) => Err(format!(
            "can only sort numbers or strings, got {} and {}",
            x.type_name(),
            y.type_name()
        )),
    }
}

fn sortable(values: &[Value], work: &Cell<usize>) -> Result<(), String> {
    if values.len() < 2 {
        return Ok(());
    }
    let mut keys: Vec<Value> = Vec::new();
    for value in values {
        let (Value::List(_), Value::List(items)) = (&values[0], value) else {
            order(&values[0], value, work)?;
            continue;
        };
        for (at, item) in items.borrow().iter().enumerate() {
            if at == keys.len() {
                keys.push(item.clone());
            }
            order_plain(&keys[at], &item, work)?;
        }
    }
    Ok(())
}

fn sort_values(values: &mut [Value]) -> Result<(), String> {
    let work = Cell::new(0);
    sortable(values, &work)?;
    values.sort_by(|a, b| order(a, b, &work).unwrap_or(std::cmp::Ordering::Equal));
    charge(work.get());
    Ok(())
}

fn sorted(args: &[Value]) -> Result<Value, String> {
    let mut items = items(&args[0], "sorted")?.to_vec();
    sort_values(&mut items)?;
    Ok(Value::list(items))
}

fn sort_by_keys(args: &[Value]) -> Result<Value, String> {
    let items = items(&args[0], "sort_by")?;
    let keys = self::items(&args[1], "sort_by")?;
    let keys = keys.values();
    let work = Cell::new(0);
    sortable(&keys, &work)?;
    let mut order_of: Vec<usize> = (0..items.len()).collect();
    order_of
        .sort_by(|&a, &b| order(&keys[a], &keys[b], &work).unwrap_or(std::cmp::Ordering::Equal));
    charge(work.get());
    Ok(Value::list(
        order_of
            .into_iter()
            .map(|at| items.get(at).unwrap_or(Value::None))
            .collect(),
    ))
}

fn concat(args: &[Value]) -> Result<Value, String> {
    let (first, second) = (items(&args[0], "concat")?, items(&args[1], "concat")?);
    charge(first.len() + second.len());
    Ok(Value::from_list(match (&*first, &*second) {
        (List::Numbers(first), List::Numbers(second)) => {
            List::Numbers([first.as_slice(), second].concat())
        }
        (first, second) => List::from_values([first.values(), second.values()].concat()),
    }))
}

fn math(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "math")?;
    let x = number(&args[1], name)?;
    let result = match name {
        "sqrt" if x < 0.0 => return Err(format!("sqrt needs a number of 0 or more, got {x}")),
        "sqrt" => x.sqrt(),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        "round" => x.round(),
        "abs" => x.abs(),
        "sin" => x.sin(),
        "cos" => x.cos(),
        "tan" => x.tan(),
        "asin" | "acos" if x.abs() > 1.0 => {
            return Err(format!("{name} needs a number from -1 to 1, got {x}"));
        }
        "asin" => x.asin(),
        "acos" => x.acos(),
        "atan" => x.atan(),
        "sinh" => x.sinh(),
        "cosh" => x.cosh(),
        "tanh" => x.tanh(),
        "asinh" => x.asinh(),
        "acosh" if x < 1.0 => return Err(format!("acosh needs a number of 1 or more, got {x}")),
        "acosh" => x.acosh(),
        "atanh" if x.abs() >= 1.0 => {
            return Err(format!("atanh needs a number between -1 and 1, got {x}"));
        }
        "atanh" => x.atanh(),
        "log" | "log2" | "log10" if x <= 0.0 => {
            return Err(format!("{name} needs a number above 0, got {x}"));
        }
        "log" => x.ln(),
        "log2" => x.log2(),
        "log10" => x.log10(),
        "exp" => x.exp(),
        "cbrt" => x.cbrt(),
        "trunc" => x.trunc(),
        other => return Err(format!("unknown math function '{other}'")),
    };
    Ok(Value::Number(result))
}

fn math2(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "math")?;
    let x = number(&args[1], name)?;
    let y = number(&args[2], name)?;
    let result = match name {
        "pow" => x.powf(y),
        "atan2" => x.atan2(y),
        "hypot" => x.hypot(y),
        "min" => x.min(y),
        "max" => x.max(y),
        other => return Err(format!("unknown math function '{other}'")),
    };
    Ok(Value::Number(result))
}

thread_local! {
    static SEED: Cell<u64> = Cell::new({
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos() as u64);
        let here = &raw const nanos as u64;
        (nanos ^ here.rotate_left(32)) | 1
    });
}

fn random(_: &[Value]) -> Result<Value, String> {
    let next = SEED.with(|seed| {
        let mut x = seed.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        seed.set(x);
        x
    });
    Ok(Value::Number((next >> 11) as f64 / (1u64 << 53) as f64))
}

fn reduce(
    value: &Value,
    what: &str,
    join: impl Fn(f64, f64) -> f64,
) -> Result<Option<f64>, String> {
    let items = items(value, what)?;
    if let List::Numbers(numbers) = &*items {
        return Ok(numbers.iter().copied().reduce(join));
    }
    let mut total = None;
    for item in items.iter() {
        let n = number(&item, what)?;
        total = Some(total.map_or(n, |total| join(total, n)));
    }
    Ok(total)
}

fn sum(args: &[Value]) -> Result<Value, String> {
    let total = reduce(&args[0], "sum", |a, b| a + b)?;
    Ok(Value::Number(0.0 + total.unwrap_or(0.0)))
}

fn min(args: &[Value]) -> Result<Value, String> {
    Ok(reduce(&args[0], "min", f64::min)?.map_or(Value::None, Value::Number))
}

fn max(args: &[Value]) -> Result<Value, String> {
    Ok(reduce(&args[0], "max", f64::max)?.map_or(Value::None, Value::Number))
}

fn first(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::List(items) => Ok(items.borrow().get(0).unwrap_or(Value::None)),
        other => Err(format!("first needs a list, got {}", other.type_name())),
    }
}

fn last(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::List(items) => {
            let items = items.borrow();
            let at = items.len().wrapping_sub(1);
            Ok(items.get(at).unwrap_or(Value::None))
        }
        other => Err(format!("last needs a list, got {}", other.type_name())),
    }
}

fn lines(args: &[Value]) -> Result<Value, String> {
    Ok(strings(text(&args[0], "lines")?.lines().map(String::from)))
}

pub(crate) fn failed(action: &str, path: &str, error: std::io::Error) -> String {
    let reason = match error.kind() {
        std::io::ErrorKind::NotFound => "it does not exist".to_string(),
        std::io::ErrorKind::PermissionDenied => "permission denied".to_string(),
        std::io::ErrorKind::Unsupported => "files are not available here".to_string(),
        _ => error.to_string(),
    };
    format!("cannot {action} {path}: {reason}")
}

fn outside(action: &str, path: &str) -> Result<(), String> {
    unpacked(action, path)?;
    crate::allow::file(path)
}

fn unpacked(action: &str, path: &str) -> Result<(), String> {
    if crate::pack::file(path).is_some() {
        return Err(format!(
            "cannot {action} {path}: it is inside the program and cannot change"
        ));
    }
    Ok(())
}

fn read_file(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "File.read")?;
    if let Some(contents) = crate::pack::file(path) {
        return String::from_utf8(contents.to_vec())
            .map(Value::text)
            .map_err(|_| failed("read", path, std::io::ErrorKind::InvalidData.into()));
    }
    crate::allow::file(path)?;
    std::fs::read_to_string(path)
        .map(Value::text)
        .map_err(|error| failed("read", path, error))
}

fn read_bytes(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "File.read_bytes")?;
    if let Some(contents) = crate::pack::file(path) {
        return Ok(Value::Bytes(Rc::new(contents.to_vec())));
    }
    crate::allow::file(path)?;
    let contents = match args.get(1) {
        #[cfg(unix)]
        Some(_) => crate::kept::read(path),
        _ => std::fs::read(path).map(Rc::new),
    };
    contents
        .map(Value::Bytes)
        .map_err(|error| failed("read", path, error))
}

fn bytes_text(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Bytes(bytes) => Ok(std::str::from_utf8(bytes).map_or(Value::None, Value::str)),
        other => Err(format!("to_string needs bytes, got {}", other.type_name())),
    }
}

fn string_bytes(args: &[Value]) -> Result<Value, String> {
    let text = text(&args[0], "to_bytes")?;
    Ok(Value::Bytes(Rc::new(text.as_bytes().to_vec())))
}

fn write_file(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "File.write")?;
    outside("write", path)?;
    let contents = text(&args[1], "File.write")?;
    std::fs::write(path, contents.as_bytes())
        .map(|()| Value::None)
        .map_err(|error| failed("write", path, error))
}

fn write_bytes(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "File.write_bytes")?;
    outside("write", path)?;
    let Value::Bytes(contents) = &args[1] else {
        return Err(format!(
            "File.write_bytes needs bytes, got {}",
            args[1].type_name()
        ));
    };
    std::fs::write(path, contents.as_slice())
        .map(|()| Value::None)
        .map_err(|error| failed("write", path, error))
}

fn bytes_from(args: &[Value]) -> Result<Value, String> {
    let Value::List(items) = &args[0] else {
        return Err(format!(
            "bytes needs a list of numbers, got {}",
            args[0].type_name()
        ));
    };
    let items = items.borrow();
    charge(items.len());
    let mut data = Vec::with_capacity(items.len());
    for (at, item) in items.iter().enumerate() {
        match item {
            Value::Number(n) if n.fract() == 0.0 && (0.0..=255.0).contains(&n) => {
                data.push(n as u8);
            }
            other => {
                return Err(format!(
                    "bytes needs whole numbers from 0 to 255, got {} at index {at}",
                    brief(format_args!("{other:?}"))
                ));
            }
        }
    }
    Ok(Value::Bytes(Rc::new(data)))
}

fn append_file(args: &[Value]) -> Result<Value, String> {
    use std::io::Write as _;
    let path = text(&args[0], "File.append")?;
    outside("append to", path)?;
    let contents = text(&args[1], "File.append")?;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| file.write_all(contents.as_bytes()))
        .map(|()| Value::None)
        .map_err(|error| failed("append to", path, error))
}

fn file_exists(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "File.exists")?;
    if crate::pack::file(path).is_some() || crate::pack::list(path).is_some() {
        return Ok(Value::Bool(true));
    }
    crate::allow::file(path)?;
    Ok(Value::Bool(std::path::Path::new(path).exists()))
}

fn delete_file(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "File.delete")?;
    unpacked("delete", path)?;
    crate::allow::entry(path)?;
    std::fs::remove_file(path)
        .map(|()| Value::None)
        .map_err(|error| failed("delete", path, error))
}

fn list_dir(args: &[Value]) -> Result<Value, String> {
    let path = text(&args[0], "File.list")?;
    if let Some(names) = crate::pack::list(path) {
        return Ok(strings(names.into_iter()));
    }
    crate::allow::file(path)?;
    let entries = std::fs::read_dir(path).map_err(|error| failed("list", path, error))?;
    let mut names: Vec<String> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(strings(names.into_iter()))
}

fn input(args: &[Value]) -> Result<Value, String> {
    use std::io::Write as _;
    let prompt = text(&args[0], "input")?;
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => Ok(Value::None),
        Ok(_) => Ok(Value::str(line.trim_end_matches(['\n', '\r']))),
    }
}

fn args(_: &[Value]) -> Result<Value, String> {
    Ok(strings(ARGS.get().cloned().unwrap_or_default().into_iter()))
}

fn env(args: &[Value]) -> Result<Value, String> {
    let name = text(&args[0], "Process.env")?;
    crate::allow::env(name)?;
    Ok(std::env::var(name).map_or(Value::None, Value::text))
}

#[cfg(target_arch = "wasm32")]
fn now(_: &[Value]) -> Result<Value, String> {
    Err("Process.now is not available in the playground".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn now(_: &[Value]) -> Result<Value, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| Value::Number(time.as_secs() as f64))
        .map_err(|_| {
            "the clock reads before 1970, so Process.now has no Unix time to give".to_string()
        })
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn exit(_: &[Value]) -> Result<Value, String> {
    Err("Process.exit is not available in the playground".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn exit(args: &[Value]) -> Result<Value, String> {
    use std::io::Write as _;
    let code = whole(&args[0], "Process.exit")?;
    let _ = std::io::stdout().flush();
    if !crate::record::replaying() {
        crate::http::begin_shutdown();
        crate::http::drain_for_exit(std::time::Duration::from_secs(10));
    }
    crate::record::last("exit#", serde_json::Value::Null)?;
    std::process::exit(code.clamp(0, 255) as i32)
}

fn contract(args: &[Value]) -> Result<Value, String> {
    Err(text(&args[0], "contract")?.to_string())
}

fn taken_apart(args: &[Value]) -> Result<Value, String> {
    let Value::List(items) = &args[0] else {
        return Err(format!(
            "cannot take {} apart as a list",
            args[0].type_name()
        ));
    };
    let (len, named) = (items.borrow().len(), number(&args[1], "let")? as usize);
    let open = matches!(args[2], Value::Bool(true));
    if len == named || open && len > named {
        return Ok(args[0].clone());
    }
    let (more, plural) = (
        if open { " or more" } else { "" },
        if named == 1 && !open { "" } else { "s" },
    );
    Err(format!(
        "the pattern takes {named}{more} item{plural} apart, but the list has {len}"
    ))
}

fn show(args: &[Value]) -> Result<Value, String> {
    let shown = brief(format_args!("{:?}", args[0]));
    charge(shown.len());
    Ok(Value::Str(shown.into()))
}

#[cfg(test)]
mod tests;
