use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::encoding::base64;
use crate::value::{Showing, Value, address_of};

const WIDEST: usize = 80;
const LONGEST_NAME: usize = 100;

struct Snapshots {
    folder: PathBuf,
    update: bool,
    taken: HashMap<String, String>,
    written: Vec<String>,
}

static SNAPSHOTS: Mutex<Option<Snapshots>> = Mutex::new(None);

fn snapshots() -> MutexGuard<'static, Option<Snapshots>> {
    SNAPSHOTS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn beside(path: &str, update: bool) {
    let path = Path::new(path);
    let folder = path.with_file_name("snapshots");
    *snapshots() = Some(Snapshots {
        folder: folder.join(path.file_stem().unwrap_or_default()),
        update,
        taken: HashMap::new(),
        written: Vec::new(),
    });
}

pub fn written() -> Vec<String> {
    let mut snapshots = snapshots();
    snapshots
        .as_mut()
        .map(|snapshots| std::mem::take(&mut snapshots.written))
        .unwrap_or_default()
}

pub fn check(args: &[Value]) -> Result<Value, String> {
    let Value::Str(name) = &args[0] else {
        return Err(format!(
            "assert_snapshot needs a name, got {}",
            args[0].type_name()
        ));
    };
    let fits = |c: char| c.is_alphanumeric() || " -_.".contains(c);
    if name.starts_with(['.', ' '])
        || name.is_empty()
        || name.len() > LONGEST_NAME
        || !name.chars().all(fits)
    {
        return Err(format!(
            "'name' should be up to {LONGEST_NAME} letters, digits, spaces, '-', '_' and '.', got {name:?}"
        ));
    }
    let text = match &args[1] {
        Value::Str(text) => text.to_string(),
        other => shown(other, 0),
    };
    let mut snapshots = snapshots();
    let Some(snapshots) = snapshots.as_mut() else {
        return Err("assert_snapshot needs khipu test, which knows where snapshots are".into());
    };
    let path = snapshots.folder.join(format!("{name}.txt"));
    let place = path.display().to_string();
    crate::allow::file(&place)?;
    let failed = |verb: &str, error: std::io::Error| crate::stdlib::failed(verb, &place, error);
    let kept = match std::fs::read_to_string(&path) {
        Ok(kept) => Some(kept),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(failed("read", error)),
    };
    let kept = kept
        .as_ref()
        .map(|kept| kept.strip_suffix('\n').unwrap_or(kept));
    if snapshots.update {
        let before = snapshots.taken.insert(name.to_lowercase(), text.clone());
        if before.is_some_and(|before| before != text) {
            return Err(format!(
                "snapshot '{name}' is taken twice with different values"
            ));
        }
        if kept != Some(&text) {
            std::fs::create_dir_all(&snapshots.folder)
                .and_then(|()| std::fs::write(&path, format!("{text}\n")))
                .map_err(|error| failed("write", error))?;
            snapshots.written.push(place);
        }
        return Ok(Value::None);
    }
    match kept {
        None => Err(format!(
            "there is no snapshot '{name}' yet; khipu test --update writes {place}"
        )),
        Some(kept) if kept == text => Ok(Value::None),
        Some(kept) => Err(format!(
            "snapshot '{name}' differs: {}",
            crate::differ::texts(&text, kept)
        )),
    }
}

fn shown(value: &Value, indent: usize) -> String {
    let _showing = match address_of(value).map(Showing::enter) {
        Some(None) => return "...".to_string(),
        showing => showing,
    };
    let named = |(name, value): (&str, &Value)| format!("{name}: {}", shown(value, indent + 1));
    let (open, close, items) = match value {
        Value::Bytes(bytes) => return format!("bytes {}", base64(bytes)),
        Value::List(items) => {
            let items = items.borrow().to_vec();
            let items = items.iter().map(|item| shown(item, indent + 1)).collect();
            ("[".to_string(), "]", items)
        }
        Value::Record(record) => {
            let record = record.borrow();
            let mut fields: Vec<_> = record
                .iter()
                .map(|(name, value)| (&**name, value))
                .collect();
            fields.sort_by_key(|(name, _)| *name);
            let fields: Vec<String> = fields.into_iter().map(named).collect();
            ("{".to_string(), "}", fields)
        }
        Value::Instance(instance) => {
            let (names, values) = (instance.def.fields.iter(), instance.fields());
            let fields = names.map(|name| &**name).zip(values.iter()).map(named);
            (format!("{} {{", instance.def.name), "}", fields.collect())
        }
        Value::Enum(held) if !held.values.is_empty() => {
            let values = held.values.iter().map(|value| shown(value, indent + 1));
            let (variant, _) = &held.def.variants[held.variant];
            let open = format!("{}.{variant}(", held.def.name);
            (open, ")", values.collect::<Vec<_>>())
        }
        other => return format!("{other:?}"),
    };
    let line = format!("{open}{}{close}", items.join(", "));
    if indent * 4 + line.chars().count() <= WIDEST && !line.contains('\n') {
        return line;
    }
    let mut out = open;
    let pad = "    ".repeat(indent + 1);
    for item in items {
        let _ = write!(out, "\n{pad}{item},");
    }
    let _ = write!(out, "\n{}{close}", "    ".repeat(indent));
    out
}
