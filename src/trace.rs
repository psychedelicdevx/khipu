use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};

use crate::compiler::{Code, Proto};
use crate::kernel::Place;
use crate::parser::Stmt;
use crate::value::{Closure, Value};

pub static MODE: AtomicU8 = AtomicU8::new(0);
static LINE: AtomicU32 = AtomicU32::new(0);
static DONE: AtomicBool = AtomicBool::new(false);

struct Looping {
    id: usize,
    header: usize,
    exit: usize,
    counter: Option<usize>,
    vars: Vec<(String, Place)>,
}

struct Trace {
    out: BufWriter<File>,
    names: BufWriter<File>,
    ids: HashMap<(*const Proto, usize, u32), u32>,
    loops: HashMap<(*const Proto, usize), Rc<Looping>>,
    kept: Vec<Rc<Proto>>,
    active: Vec<(Rc<Looping>, *const Proto, usize, Vec<usize>)>,
}

thread_local! {
    static TRACE: RefCell<Option<Trace>> = const { RefCell::new(None) };
    static SAMPLER: RefCell<Option<std::thread::JoinHandle<HashMap<u32, u64>>>> = const { RefCell::new(None) };
}

pub fn start() {
    let Ok(mode) = std::env::var("KHIPU_TRACE") else {
        return;
    };
    let path = std::env::var("KHIPU_TRACE_OUT").expect("KHIPU_TRACE_OUT names the output");
    if mode == "time" {
        SAMPLER.set(Some(std::thread::spawn(|| {
            let mut seen = HashMap::new();
            while !DONE.load(Relaxed) {
                std::thread::sleep(std::time::Duration::from_micros(50));
                *seen.entry(LINE.load(Relaxed)).or_insert(0) += 1;
            }
            seen
        })));
    } else {
        let create = |path: String| BufWriter::new(File::create(path).expect("trace file"));
        TRACE.set(Some(Trace {
            out: create(path.clone()),
            names: create(path + ".names"),
            ids: HashMap::new(),
            loops: HashMap::new(),
            kept: Vec::new(),
            active: Vec::new(),
        }));
    }
    MODE.store(
        ["", "instructions", "loops", "time"]
            .iter()
            .position(|m| *m == mode)
            .expect("a known mode") as u8,
        Relaxed,
    );
}

pub fn finish() {
    DONE.store(true, Relaxed);
    if let Some(sampler) = SAMPLER.take() {
        let mut text = String::new();
        for (line, count) in sampler.join().expect("sampler") {
            let _ = writeln!(text, "{line}\t{count}");
        }
        std::fs::write(std::env::var("KHIPU_TRACE_OUT").unwrap(), text).expect("times");
    }
    if let Some(mut trace) = TRACE.take() {
        trace.out.flush().expect("trace");
        trace.names.flush().expect("names");
    }
}

pub fn step(closure: &Closure, ip: usize, base: usize, stack: &[Value]) {
    match MODE.load(Relaxed) {
        3 if !closure.proto.builtin => LINE.store(closure.proto.lines[ip], Relaxed),
        1 => TRACE.with_borrow_mut(|trace| {
            trace
                .as_mut()
                .unwrap()
                .instruction(closure, ip, base, stack)
        }),
        2 => {
            TRACE.with_borrow_mut(|trace| trace.as_mut().unwrap().looping(closure, ip, base, stack))
        }
        _ => {}
    }
}

fn kind(value: &Value) -> u32 {
    match value {
        Value::Number(_) => 1,
        Value::Bool(_) => 2,
        Value::None => 3,
        Value::List(_) => 4,
        Value::Function(_) | Value::Native(_) => 5,
        _ => 6,
    }
}

fn operands(op: Code) -> (usize, Vec<u32>, Vec<u32>) {
    use Code as C;
    match op {
        C::Add
        | C::Sub
        | C::Mul
        | C::Div
        | C::Rem
        | C::Less
        | C::LessEqual
        | C::Greater
        | C::GreaterEqual
        | C::Equal
        | C::NotEqual
        | C::JumpUnlessLess(_)
        | C::JumpUnlessLessEqual(_)
        | C::JumpUnlessGreater(_)
        | C::JumpUnlessGreaterEqual(_)
        | C::JumpUnlessEqual(_)
        | C::JumpUnlessNotEqual(_)
        | C::ReturnBinary(_)
        | C::Index => (2, vec![], vec![]),
        C::SetIndex => (3, vec![], vec![]),
        C::Negate
        | C::Not
        | C::AddConst(_)
        | C::SubConst(_)
        | C::JumpIfFalse(..)
        | C::JumpIfFalseKeep(..)
        | C::JumpIfTrueKeep(..)
        | C::CheckBool(_)
        | C::Return
        | C::SetLocal(_)
        | C::DefineGlobal(_)
        | C::SetGlobal(_)
        | C::IterInit
        | C::Pop
        | C::JumpUnlessLessConst(..)
        | C::JumpUnlessLessEqualConst(..)
        | C::JumpUnlessGreaterConst(..)
        | C::JumpUnlessGreaterEqualConst(..)
        | C::JumpUnlessEqualConst(..)
        | C::JumpUnlessNotEqualConst(..) => (1, vec![], vec![]),
        C::GetLocal(a)
        | C::UpdateLocalConst(a, ..)
        | C::ReturnLocal(a)
        | C::LocalAddConst(a, _)
        | C::LocalSubConst(a, _)
        | C::JumpUnlessLocalConst(a, ..)
        | C::MoveLocal(a, _) => (0, vec![a], vec![]),
        C::UpdateLocal(a, _) => (1, vec![a], vec![]),
        C::BinaryLocals(a, b, _)
        | C::JumpUnlessLocals(a, b, ..)
        | C::UpdateLocalWithLocal(a, b, _)
        | C::IndexLocals(a, b) => (0, vec![a, b], vec![]),
        C::ForNext(a, _) => (0, vec![a, a + 1], vec![]),
        C::GetGlobal(a) | C::UpdateGlobalConst(a, ..) => (0, vec![], vec![a]),
        C::UpdateGlobal(a, _) => (1, vec![], vec![a]),
        C::UpdateGlobalWithGlobal(a, b, _) => (0, vec![], vec![a, b]),
        C::CallGlobal(a, count) => (count as usize, vec![], vec![a]),
        C::CallGlobalLocal(a, b) => (0, vec![b], vec![a]),
        _ => (0, vec![], vec![]),
    }
}

fn address<T: ?Sized>(rc: &Rc<T>) -> f64 {
    Rc::as_ptr(rc).cast::<u8>() as usize as f64
}

impl Trace {
    fn instruction(&mut self, closure: &Closure, ip: usize, base: usize, stack: &[Value]) {
        let proto = &closure.proto;
        let op = proto.code[ip];
        let (popped, locals, globals) = operands(op);
        let mut kinds = 0;
        for value in stack[stack.len() - popped..]
            .iter()
            .chain(locals.iter().map(|slot| &stack[base + *slot as usize]))
        {
            kinds = kinds * 8 + kind(value);
        }
        if !globals.is_empty() {
            let store = closure.globals.borrow();
            for slot in globals {
                kinds = kinds * 8 + store.values[slot as usize].as_ref().map_or(7, kind);
            }
        }
        let next = self.ids.len() as u32;
        let id = *self
            .ids
            .entry((Rc::as_ptr(proto), ip, kinds))
            .or_insert(next);
        if id == next {
            self.kept.push(Rc::clone(proto));
            let place = if proto.builtin { "prelude" } else { "program" };
            writeln!(
                self.names,
                "{place}.{}@{ip}\t{}\t{op:?}\t{kinds:o}",
                proto.label(),
                proto.lines[ip]
            )
            .expect("names");
        }
        self.out.write_all(&id.to_le_bytes()).expect("trace");
    }

    fn emit(&mut self, words: &[f64]) {
        for word in words {
            self.out.write_all(&word.to_le_bytes()).expect("trace");
        }
    }

    fn looping(&mut self, closure: &Closure, ip: usize, base: usize, stack: &[Value]) {
        let proto = &closure.proto;
        let at = Rc::as_ptr(proto);
        while let Some((top, owner, its_base, _)) = self.active.last()
            && (*its_base > base || (*its_base == base && (*owner != at || ip == top.exit)))
        {
            let id = top.id as f64;
            self.active.pop();
            self.emit(&[2.0, id]);
        }
        if let Some((top, owner, its_base, others)) = self.active.last()
            && *owner == at
            && *its_base == base
            && ip == top.header
        {
            let (row, _) = snapshot(closure, base, stack, top, others, false);
            let id = top.id as f64;
            self.emit(&[3.0, id, row.len() as f64]);
            self.emit(&row);
        }
        if let Code::Loop(index, exit) = proto.code[ip] {
            self.enter(closure, (ip, index as usize, exit as usize), base, stack);
        } else if !self.active.is_empty() {
            self.memory(closure, ip, base, stack);
        }
    }

    fn enter(
        &mut self,
        closure: &Closure,
        (ip, index, exit): (usize, usize, usize),
        base: usize,
        stack: &[Value],
    ) {
        let proto = &closure.proto;
        let at = Rc::as_ptr(proto);
        let others: Vec<usize> = {
            let globals = closure.globals.borrow();
            (0..globals.values.len())
                .filter(|slot| match &globals.values[*slot] {
                    None | Some(Value::Native(_)) => false,
                    Some(Value::Function(f)) => !f.proto.builtin && !f.captures.is_empty(),
                    Some(_) => true,
                })
                .collect()
        };
        let next = self.loops.len();
        let new = !self.loops.contains_key(&(at, ip));
        let found = Rc::clone(self.loops.entry((at, ip)).or_insert_with(|| {
            let source = &proto.loops[index];
            let counted = matches!(source.stmt, Stmt::For(..));
            let header = if counted {
                (ip..)
                    .find(|i| matches!(proto.code[*i], Code::ForNext(..)))
                    .unwrap()
            } else {
                ip + 1
            };
            let counter = match proto.code[header] {
                Code::ForNext(slot, _) if counted => Some(slot as usize + 1),
                _ => None,
            };
            Rc::new(Looping {
                id: next,
                header,
                exit,
                counter,
                vars: source.vars.clone(),
            })
        }));
        if new {
            self.kept.push(Rc::clone(proto));
            let (_, names) = snapshot(closure, base, stack, &found, &others, true);
            writeln!(
                self.names,
                "{next}\t{}\t{}\t{}",
                proto.label(),
                proto.lines[ip],
                names.join(",")
            )
            .expect("names");
        }
        self.emit(&[1.0, found.id as f64]);
        self.active.push((found, at, base, others));
    }

    fn memory(&mut self, closure: &Closure, ip: usize, base: usize, stack: &[Value]) {
        let proto = &closure.proto;
        let top = |back: usize| &stack[stack.len() - back];
        let local = |slot: u32| &stack[base + slot as usize];
        let element = |list: &Value, index: &Value| match (list, index) {
            (Value::List(list), Value::Number(n)) => Some((address(list), *n)),
            _ => None,
        };
        let field = |target: &Value, name: u32| {
            let Value::Str(name) = &proto.constants[name as usize] else {
                return None;
            };
            let hash = name
                .bytes()
                .fold(7u64, |h, b| (h * 131 + u64::from(b)) % 1_000_000_007);
            let key = -1.0 - hash as f64;
            match target {
                Value::Record(record) => Some((address(record), key)),
                Value::Instance(instance) => Some((address(instance), key)),
                _ => None,
            }
        };
        let globals = closure.globals.borrow();
        let (tag, place) = match proto.code[ip] {
            Code::Index => (4.0, element(top(2), top(1))),
            Code::IndexLocals(list, index) => (4.0, element(local(list), local(index))),
            Code::ForNext(slot, _) => (4.0, element(local(slot), local(slot + 1))),
            Code::SetIndex => (5.0, element(top(3), top(2))),
            Code::GetField(name) => (4.0, field(top(1), name)),
            Code::GetLocalField(slot, name) => (4.0, field(local(slot), name)),
            Code::GetGlobalField(slot, name) => (
                4.0,
                globals.values[slot as usize]
                    .as_ref()
                    .and_then(|v| field(v, name)),
            ),
            Code::SetField(name) => (5.0, field(top(2), name)),
            Code::CallGlobal(slot, 2) => match (&globals.values[slot as usize], top(2)) {
                (Some(Value::Native(native)), Value::List(list)) if native.name == "push" => {
                    (6.0, Some((address(list), list.borrow().len() as f64)))
                }
                _ => return,
            },
            _ => return,
        };
        drop(globals);
        if let Some((object, key)) = place {
            self.emit(&[tag, object, key]);
        }
    }
}

fn snapshot(
    closure: &Closure,
    base: usize,
    stack: &[Value],
    looping: &Looping,
    others: &[usize],
    naming: bool,
) -> (Vec<f64>, Vec<String>) {
    let mut row = Vec::new();
    let mut names = Vec::new();
    let globals = closure.globals.borrow();
    let mut add = |name: &str, value: Option<&Value>| match value {
        Some(Value::Number(n)) => {
            row.push(*n);
            if naming {
                names.push(name.to_string())
            };
        }
        Some(Value::Bool(b)) => {
            row.push(f64::from(u8::from(*b)));
            if naming {
                names.push(name.to_string())
            };
        }
        Some(Value::List(list)) => {
            row.push(address(list));
            row.push(list.borrow().len() as f64);
            if naming {
                names.push(name.to_string())
            };
            if naming {
                names.push(format!("len({name})"))
            };
        }
        Some(Value::Function(f)) => {
            for (at, cell) in f.captures.iter().enumerate() {
                row.push(match &*cell.borrow() {
                    Value::Number(n) => *n,
                    _ => 0.0,
                });
                if naming {
                    names.push(format!("{name}^{at}"))
                };
            }
        }
        _ => {
            row.push(0.0);
            if naming {
                names.push(name.to_string())
            };
        }
    };
    if let Some(slot) = looping.counter {
        add("counter", stack.get(base + slot));
    }
    for (name, place) in &looping.vars {
        match place {
            Place::Local(slot) => add(name, stack.get(base + *slot as usize)),
            Place::Global(slot) => add(name, globals.values[*slot as usize].as_ref()),
        }
    }
    for slot in others {
        let known = looping
            .vars
            .iter()
            .any(|(_, place)| matches!(place, Place::Global(s) if *s as usize == *slot));
        if !known {
            add(&globals.names[*slot], globals.values[*slot].as_ref());
        }
    }
    (row, names)
}
