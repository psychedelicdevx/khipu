use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::compiler::{Code, Proto};
use crate::kernel::Place;
use crate::parser::{Op, Stmt};
use crate::value::{Closure, List, Value};
use crate::vm::Methods;

const CAP: usize = 4096;

struct Info {
    file: String,
    path: String,
    names: Vec<Option<(u32, String)>>,
}

#[derive(Default)]
struct Site {
    count: u64,
    types: Vec<(u64, u64, String)>,
    values: HashMap<u64, u64>,
    rest: HashMap<u64, u64>,
}

type Table = HashMap<(usize, u32, u32), Site>;

static PHASE: AtomicUsize = AtomicUsize::new(0);
static INFOS: Mutex<Vec<Info>> = Mutex::new(Vec::new());
static TABLES: Mutex<Vec<Arc<Mutex<Table>>>> = Mutex::new(Vec::new());

thread_local! {
    static FILE: RefCell<String> = RefCell::default();
    static TABLE: Arc<Mutex<Table>> = {
        let table = Arc::default();
        TABLES.lock().unwrap().push(Arc::clone(&table));
        table
    };
}

pub fn phase(now: usize) {
    PHASE.store(now, Ordering::Relaxed);
}

pub fn file(name: &str) -> String {
    let here = std::env::current_dir().unwrap_or_default();
    let name = name
        .strip_prefix(&format!("{}/", here.display()))
        .unwrap_or(name);
    FILE.with(|file| file.replace(name.to_string()))
}

fn mix(hash: u64, word: u64) -> u64 {
    let x = (hash.wrapping_mul(0xD6E8_FEB8_6659_FD93).rotate_left(23) ^ word)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^ (x >> 29)
}

fn text(text: &str) -> u64 {
    let bytes = text.as_bytes();
    bytes[..bytes.len().min(256)]
        .iter()
        .fold(bytes.len() as u64 + 7, |hash, byte| {
            mix(hash, u64::from(*byte))
        })
}

fn type_of(value: &Value) -> String {
    match value {
        Value::List(list) => match &*list.borrow() {
            List::Values(items) => match items.first() {
                Some(Value::List(_)) => "list<list>".to_string(),
                Some(item) => format!("list<{}>", type_of(item)),
                None => "list<values>".to_string(),
            },
            List::Numbers(_) => "list<number>".to_string(),
            List::Bools(_) => "list<bool>".to_string(),
            List::Range(..) => "range".to_string(),
        },
        Value::Record(record) => format!("{{{}}}", record.borrow().shape.join(",")),
        Value::Function(closure) => format!("fn/{}", closure.proto.arity),
        Value::Native(_) => "native".to_string(),
        Value::StructDef(def) => format!("struct type {}", def.name),
        Value::Instance(instance) => instance.def.name.to_string(),
        Value::EnumDef(def) => format!("enum type {}", def.name),
        Value::Enum(value) => value.def.name.to_string(),
        other => other.type_name().to_string(),
    }
}

fn type_hash(value: &Value) -> u64 {
    match value {
        Value::Number(_) => 1,
        Value::Bool(_) => 2,
        Value::None => 3,
        Value::Str(_) => 4,
        Value::Bytes(_) => 5,
        Value::Channel(_) => 6,
        Value::Cell(_) => 7,
        Value::Native(_) => 8,
        Value::Function(closure) => mix(9, u64::from(closure.proto.arity)),
        Value::List(list) => match &*list.borrow() {
            List::Numbers(_) => 10,
            List::Bools(_) => 11,
            List::Range(..) => 12,
            List::Values(items) => match items.first() {
                Some(Value::List(_)) => 13,
                Some(item) => mix(14, type_hash(item)),
                None => 15,
            },
        },
        Value::Record(record) => {
            let record = record.borrow();
            record
                .shape
                .iter()
                .fold(16, |hash, name| mix(hash, text(name)))
        }
        Value::Instance(instance) => mix(17, text(&instance.def.name)),
        Value::Enum(value) => mix(18, text(&value.def.name)),
        Value::StructDef(def) => mix(19, text(&def.name)),
        Value::EnumDef(def) => mix(20, text(&def.name)),
    }
}

fn hash(value: &Value, depth: usize) -> u64 {
    let kind = type_hash(value);
    let all = |items: &mut dyn Iterator<Item = Value>| {
        items.take(16).fold(kind, |sum, item| {
            mix(
                sum,
                if depth == 0 {
                    0
                } else {
                    hash(&item, depth - 1)
                },
            )
        })
    };
    match value {
        Value::Number(n) => mix(kind, n.to_bits()),
        Value::Bool(b) => mix(kind, u64::from(*b)),
        Value::Str(string) => mix(kind, text(string)),
        Value::Bytes(bytes) => mix(
            kind,
            bytes
                .iter()
                .take(256)
                .fold(bytes.len() as u64, |h, b| mix(h, u64::from(*b))),
        ),
        Value::Function(closure) => mix(kind, closure.proto.mark),
        Value::Native(native) => mix(kind, text(native.name)),
        Value::List(list) => {
            let list = list.borrow();
            mix(all(&mut list.iter()), list.len() as u64)
        }
        Value::Record(record) => all(&mut record.borrow().values.iter().cloned()),
        Value::Instance(instance) => all(&mut instance.made_fields().borrow().iter().cloned()),
        Value::Enum(value) => mix(all(&mut value.values.iter().cloned()), value.variant as u64),
        _ => kind,
    }
}

fn callee(value: Option<&Value>) -> (String, String) {
    match value {
        Some(Value::Function(closure)) => {
            let infos = INFOS.lock().unwrap();
            let info = &infos[closure.proto.uid as usize];
            (
                format!("fn/{}", closure.proto.arity),
                format!("{}:{}", info.file, info.path),
            )
        }
        Some(Value::Native(native)) => ("native".to_string(), native.name.to_string()),
        _ => ("nothing".to_string(), "nothing".to_string()),
    }
}

fn callee_hash(value: Option<&Value>) -> u64 {
    match value {
        Some(Value::Function(closure)) => mix(21, closure.proto.mark),
        Some(Value::Native(native)) => mix(22, text(native.name)),
        _ => 23,
    }
}

fn binary(code: Code) -> Option<Op> {
    Some(match code {
        Code::Add | Code::AddConst(_) | Code::LocalAddConst(..) => Op::Add,
        Code::Sub | Code::SubConst(_) | Code::LocalSubConst(..) => Op::Sub,
        Code::Mul => Op::Mul,
        Code::Div => Op::Div,
        Code::Rem => Op::Rem,
        Code::Less | Code::JumpUnlessLess(_) | Code::JumpUnlessLessConst(..) => Op::Less,
        Code::LessEqual | Code::JumpUnlessLessEqual(_) | Code::JumpUnlessLessEqualConst(..) => {
            Op::LessEqual
        }
        Code::Greater | Code::JumpUnlessGreater(_) | Code::JumpUnlessGreaterConst(..) => {
            Op::Greater
        }
        Code::GreaterEqual
        | Code::JumpUnlessGreaterEqual(_)
        | Code::JumpUnlessGreaterEqualConst(..) => Op::GreaterEqual,
        Code::Equal | Code::JumpUnlessEqual(_) | Code::JumpUnlessEqualConst(..) => Op::Equal,
        Code::NotEqual | Code::JumpUnlessNotEqual(_) | Code::JumpUnlessNotEqualConst(..) => {
            Op::NotEqual
        }
        Code::UpdateGlobal(_, op)
        | Code::UpdateGlobalConst(_, op, _)
        | Code::UpdateLocal(_, op)
        | Code::UpdateLocalConst(_, op, _)
        | Code::BinaryLocals(_, _, op)
        | Code::JumpUnlessLocals(_, _, op, _)
        | Code::JumpUnlessLocalConst(_, _, op, _)
        | Code::UpdateLocalWithLocal(_, _, op)
        | Code::UpdateGlobalWithGlobal(_, _, op)
        | Code::ReturnBinary(op) => op,
        _ => return None,
    })
}

fn site_name(proto: &Proto, code: Code) -> Option<String> {
    let name = |at: u32| proto.constants[at as usize].to_string();
    if let Some(op) = binary(code) {
        return Some(format!("binary {op:?}"));
    }
    Some(match code {
        Code::Call(argc) | Code::CallGlobal(_, argc) => format!("call /{argc}"),
        Code::CallGlobalLocal(..) => "call /1".to_string(),
        Code::Invoke(method, argc) => format!("call .{}/{argc}", name(method)),
        Code::GetField(field) | Code::GetLocalField(_, field) | Code::GetGlobalField(_, field) => {
            format!("field .{}", name(field))
        }
        Code::SetField(field) => format!("field .{} =", name(field)),
        Code::Index | Code::IndexLocals(..) => "field []".to_string(),
        Code::SetIndex => "field [] =".to_string(),
        Code::IterInit => "loop for".to_string(),
        Code::ForNext(..) => "loop item".to_string(),
        Code::Loop(index, _) if matches!(proto.loops[index as usize].stmt, Stmt::While(..)) => {
            "loop while".to_string()
        }
        _ => return None,
    })
}

pub fn register(proto: &mut Proto, path: String) {
    let mut seen: HashMap<(u32, String), u32> = HashMap::new();
    let mut names: Vec<Option<(u32, String)>> = proto
        .code
        .iter()
        .zip(&proto.lines)
        .map(|(code, line)| {
            let name = site_name(proto, *code)?;
            let nth = seen.entry((*line, name.clone())).or_default();
            *nth += 1;
            Some((*line, format!("{name} #{nth}")))
        })
        .collect();
    if let Some(source) = &proto.source {
        for (name, declared) in source.params.iter().zip(&source.param_types) {
            let declared = declared
                .as_ref()
                .map_or("untyped".to_string(), ToString::to_string);
            names.push(Some((proto.lines[0], format!("param {name}: {declared}"))));
        }
    }
    let mut infos = INFOS.lock().unwrap();
    proto.uid = infos.len() as u32;
    let file = FILE.with(|file| file.borrow().clone());
    proto.mark = text(&format!("{file}:{path}"));
    infos.push(Info { file, path, names });
}

fn note(uid: u32, at: usize, kind: u64, label: impl FnOnce() -> String, value: u64) {
    let phase = PHASE.load(Ordering::Relaxed);
    TABLE.with(|table| {
        let mut table = table.lock().unwrap();
        let site = table.entry((phase, uid, at as u32)).or_default();
        site.count += 1;
        match site.types.iter_mut().find(|(known, ..)| *known == kind) {
            Some((_, count, known)) => {
                *count += 1;
                if *count <= 16 || count.is_power_of_two() {
                    assert_eq!(*known, label(), "two types have one hash");
                }
            }
            None => site.types.push((kind, 1, label())),
        }
        if let Some(count) = site.values.get_mut(&value) {
            *count += 1;
        } else if site.values.len() < CAP {
            site.values.insert(value, 1);
        } else {
            *site.rest.entry(value >> 52).or_default() += 1;
        }
    });
}

pub fn see(
    stack: &[Value],
    base: usize,
    code: Code,
    closure: &Closure,
    ip: usize,
    methods: &Methods,
) {
    let proto = &closure.proto;
    let uid = proto.uid;
    if ip == 0 {
        for (at, value) in stack[base..base + proto.arity as usize].iter().enumerate() {
            note(
                uid,
                proto.code.len() + at,
                type_hash(value),
                || type_of(value),
                hash(value, 2),
            );
        }
    }
    let top = |back: usize| stack[stack.len() - back].clone();
    let local = |slot: u32| stack[base + slot as usize].clone();
    let constant = |at: u32| proto.constants[at as usize].clone();
    let global = |slot: u32| closure.globals.borrow().values[slot as usize].clone();
    if binary(code).is_some() {
        let (a, b) = match code {
            Code::AddConst(c)
            | Code::SubConst(c)
            | Code::JumpUnlessLessConst(c, _)
            | Code::JumpUnlessLessEqualConst(c, _)
            | Code::JumpUnlessGreaterConst(c, _)
            | Code::JumpUnlessGreaterEqualConst(c, _)
            | Code::JumpUnlessEqualConst(c, _)
            | Code::JumpUnlessNotEqualConst(c, _) => (Some(top(1)), Some(constant(c))),
            Code::LocalAddConst(slot, c)
            | Code::LocalSubConst(slot, c)
            | Code::UpdateLocalConst(slot, _, c)
            | Code::JumpUnlessLocalConst(slot, c, ..) => (Some(local(slot)), Some(constant(c))),
            Code::UpdateGlobal(slot, _) => (global(slot), Some(top(1))),
            Code::UpdateGlobalConst(slot, _, c) => (global(slot), Some(constant(c))),
            Code::UpdateGlobalWithGlobal(slot, from, _) => (global(slot), global(from)),
            Code::UpdateLocal(slot, _) => (Some(local(slot)), Some(top(1))),
            Code::BinaryLocals(a, b, _)
            | Code::JumpUnlessLocals(a, b, ..)
            | Code::UpdateLocalWithLocal(a, b, _) => (Some(local(a)), Some(local(b))),
            _ => (Some(top(2)), Some(top(1))),
        };
        let (Some(a), Some(b)) = (a, b) else { return };
        let label = || format!("{}, {}", type_of(&a), type_of(&b));
        note(
            uid,
            ip,
            mix(type_hash(&a), type_hash(&b)),
            label,
            mix(hash(&a, 1), hash(&b, 1)),
        );
        return;
    }
    let called = |value: Option<&Value>, receiver: Option<&Value>, argc: u32| {
        let on = receiver.map_or(0, type_hash);
        let label = || {
            let (kind, name) = callee(value);
            format!(
                "{}{kind}({argc})\t{name}",
                receiver.map_or(String::new(), |r| type_of(r) + ".")
            )
        };
        note(
            uid,
            ip,
            mix(mix(on, callee_hash(value)), u64::from(argc)),
            label,
            mix(on, callee_hash(value)),
        );
    };
    let field = |target: &Value, key: &Value, value: Option<Value>| {
        let label = || format!("{}, {}", type_of(target), type_of(key));
        let value = value.map_or(0, |value| hash(&value, 1));
        note(
            uid,
            ip,
            mix(type_hash(target), type_hash(key)),
            label,
            value,
        );
    };
    let read = |target: &Value, name: &str| match target {
        Value::Record(record) => record.borrow().get(name),
        Value::Instance(instance) => instance
            .def
            .fields
            .iter()
            .position(|f| **f == *name)
            .and_then(|at| instance.field(at)),
        _ => None,
    };
    match code {
        Code::Call(argc) => called(Some(&top(argc as usize + 1)), None, argc),
        Code::CallGlobal(slot, argc) => called(global(slot).as_ref(), None, argc),
        Code::CallGlobalLocal(slot, _) => called(global(slot).as_ref(), None, 1),
        Code::Invoke(name, argc) => {
            let Value::Str(name) = constant(name) else {
                return;
            };
            let target = top(argc as usize + 1);
            let kind = match &target {
                Value::List(_) => Some(0),
                Value::Str(_) => Some(1),
                Value::Number(_) => Some(2),
                Value::Bool(_) => Some(3),
                Value::Bytes(_) => Some(4),
                Value::Channel(_) => Some(5),
                _ => None,
            };
            let found = match (&target, kind) {
                (_, Some(kind)) => methods[kind].get(name.as_str()).cloned(),
                (Value::Instance(instance), _) => instance
                    .def
                    .methods
                    .iter()
                    .find(|(m, _)| **m == **name)
                    .map(|(_, f)| f.clone())
                    .or_else(|| read(&target, &name)),
                (Value::StructDef(def), _) => def
                    .methods
                    .iter()
                    .find(|(m, _)| **m == **name)
                    .map(|(_, f)| f.clone()),
                _ => read(&target, &name),
            };
            called(found.as_ref(), Some(&target), argc);
        }
        Code::GetField(name) | Code::GetLocalField(_, name) | Code::GetGlobalField(_, name) => {
            let target = match code {
                Code::GetLocalField(slot, _) => Some(local(slot)),
                Code::GetGlobalField(slot, _) => global(slot),
                _ => Some(top(1)),
            };
            let (Some(target), Value::Str(name)) = (target, constant(name)) else {
                return;
            };
            field(&target, &Value::None, read(&target, &name));
        }
        Code::SetField(_) => field(&top(2), &Value::None, Some(top(1))),
        Code::SetIndex => field(&top(3), &top(2), Some(top(1))),
        Code::Index | Code::IndexLocals(..) => {
            let (target, key) = match code {
                Code::IndexLocals(a, b) => (local(a), local(b)),
                _ => (top(2), top(1)),
            };
            let value = match (&target, &key) {
                (Value::List(items), Value::Number(n)) => items.borrow().get(*n as usize),
                (Value::Str(s), Value::Number(n)) => s
                    .chars()
                    .nth(*n as usize)
                    .map(|c| Value::str(&c.to_string())),
                (Value::Bytes(b), Value::Number(n)) => {
                    b.get(*n as usize).map(|b| Value::Number(f64::from(*b)))
                }
                (_, Value::Str(name)) => read(&target, name),
                _ => None,
            };
            field(&target, &key, value);
        }
        Code::IterInit => {
            let items = top(1);
            let length = match &items {
                Value::List(list) => list.borrow().len(),
                Value::Str(s) => s.chars().count(),
                _ => 0,
            };
            note(
                uid,
                ip,
                type_hash(&items),
                || type_of(&items),
                length as u64,
            );
        }
        Code::ForNext(slot, _) => {
            let (Value::List(items), Value::Number(at)) = (local(slot), local(slot + 1)) else {
                return;
            };
            let item = items.borrow().get(at as usize);
            if let Some(item) = item {
                note(uid, ip, type_hash(&item), || type_of(&item), hash(&item, 1));
            }
        }
        Code::Loop(index, _) => {
            let source = Rc::clone(&proto.loops[index as usize]);
            if !matches!(source.stmt, Stmt::While(..)) {
                return;
            }
            let values: Vec<Value> = source
                .vars
                .iter()
                .filter_map(|(_, place)| match place {
                    Place::Local(slot) => Some(local(*slot)),
                    Place::Global(slot) => global(*slot),
                })
                .collect();
            let kinds = values.iter().fold(24, |h, v| mix(h, type_hash(v)));
            let label = || values.iter().map(type_of).collect::<Vec<_>>().join(", ");
            note(
                uid,
                ip,
                kinds,
                label,
                values.iter().fold(24, |h, v| mix(h, hash(v, 1))),
            );
        }
        _ => {}
    }
}

extern "C" fn dump() {
    let Ok(place) = std::env::var("KHIPU_PROBE") else {
        return;
    };
    let mut out =
        std::io::BufWriter::new(std::fs::File::create(place).expect("the probe file opens"));
    for table in TABLES.lock().unwrap().iter() {
        for ((phase, uid, at), site) in table.lock().unwrap().iter() {
            let infos = INFOS.lock().unwrap();
            let info = &infos[*uid as usize];
            let Some((line, name)) = &info.names[*at as usize] else {
                continue;
            };
            let types: Vec<_> = site
                .types
                .iter()
                .map(|(_, count, label)| (label, count))
                .collect();
            let values: Vec<_> = site
                .values
                .iter()
                .map(|(value, count)| (format!("{value:x}"), count))
                .collect();
            let row = serde_json::json!({ "phase": phase, "file": info.file, "path": info.path, "line": line, "site": name,
                "count": site.count, "types": types, "values": values, "rest": site.rest.values().collect::<Vec<_>>() });
            writeln!(out, "{row}").expect("the probe file is written");
        }
    }
}

pub fn at_exit() {
    unsafe { libc::atexit(dump) };
}
