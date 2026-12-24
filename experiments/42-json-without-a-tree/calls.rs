use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use khipu::value::{Instance, List, NATIVES, Native, StructDef, Value, charged};

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grown(by: usize) {
    PEAK.fetch_max(LIVE.fetch_add(by, Relaxed) + by, Relaxed);
}

// SAFETY: every call is passed on to the system allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        grown(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(block, layout) }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        LIVE.fetch_sub(layout.size(), Relaxed);
        grown(size);
        unsafe { System.realloc(block, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn native(name: &str) -> &'static Native {
    khipu::http::NATIVES
        .iter()
        .find(|native| native.name == name)
        .unwrap()
}

fn peak(native: &Native, argument: &Value) -> (Value, usize, usize) {
    let before = LIVE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let made = native.call(std::slice::from_ref(argument)).unwrap();
    (made, PEAK.load(Relaxed) - before, LIVE.load(Relaxed) - before)
}

fn shown(value: &Value, out: &mut String) {
    match value {
        Value::List(items) => {
            let items = items.borrow();
            out.push_str(match &*items {
                List::Values(_) => "values[",
                List::Numbers(_) => "numbers[",
                List::Bools(_) => "bools[",
                List::Range(..) => "range[",
            });
            for item in items.iter() {
                shown(&item, out);
                out.push(' ');
            }
            out.push(']');
        }
        Value::Record(record) => {
            out.push('{');
            for (name, value) in record.borrow().iter() {
                write!(out, "{name:?}:").unwrap();
                shown(value, out);
                out.push(' ');
            }
            out.push('}');
        }
        other => write!(out, "{other:?}").unwrap(),
    }
}

fn told(native: &Native, argument: &Value) -> Option<Value> {
    let before = charged();
    let result = native.call(std::slice::from_ref(argument));
    let work = charged() - before;
    let mut line = String::new();
    match &result {
        Ok(value) => shown(value, &mut line),
        Err(message) => write!(line, "error: {message}").unwrap(),
    }
    println!("{work} {line}");
    result.ok()
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % bound as u64) as usize
    }
}

const NAMES: [&str; 8] = ["id", "name", "a", "b", "", "A", "é", "\"\n"];

fn made(rng: &mut Rng, def: &Rc<StructDef>, depth: usize) -> Value {
    match rng.below(if depth == 0 { 6 } else { 11 }) {
        0 => Value::None,
        1 => Value::Bool(rng.below(2) == 0),
        2 => Value::Number(rng.below(1_000_000) as f64 - 500_000.0),
        3 => Value::Number(f64::from_bits(
            (rng.below(1 << 31) as u64) << 33 | rng.below(1 << 31) as u64,
        )),
        4 => match rng.below(40) {
            0 => Value::Native(&NATIVES[0]),
            1 => Value::Number(f64::NAN),
            2 => Value::Bytes(Rc::new(vec![1])),
            _ => Value::range(0, rng.below(4) as i64),
        },
        5 => {
            let text: String = (0..rng.below(12))
                .map(|_| ['a', '"', '\\', '\n', '\u{1}', 'é', '織', '🧶', '/', '\u{7f}'][rng.below(10)])
                .collect();
            Value::str(&text)
        }
        6 | 7 => {
            let one = made(rng, def, depth - 1);
            let mut items = vec![one; rng.below(4)];
            items.push(made(rng, def, depth - 1));
            Value::list(items)
        }
        8 | 9 => {
            let first = rng.below(NAMES.len());
            Value::record(
                (0..rng.below(6))
                    .map(|at| {
                        let name = NAMES[(first + at * 3) % NAMES.len()];
                        (Rc::from(name), made(rng, def, depth - 1))
                    })
                    .collect(),
            )
        }
        _ => {
            let fields = (0..2).map(|_| made(rng, def, depth - 1)).collect();
            Value::instance(Instance::new(Rc::clone(def), fields))
        }
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let (parse, stringify) = (native("json_parse#"), native("json_stringify#"));
    match arguments[1].as_str() {
        "peak" => {
            for path in &arguments[2..] {
                let text = Value::text(std::fs::read_to_string(path).unwrap());
                let (value, read, kept) = peak(parse, &text);
                let (_text, written, held) = peak(stringify, &value);
                println!("{path} {read} {kept} {written} {held}");
            }
        }
        "time" => {
            let rounds: u32 = arguments[2].parse().unwrap();
            let text = Value::text(std::fs::read_to_string(&arguments[3]).unwrap());
            let start = Instant::now();
            for _ in 0..rounds {
                let _ = parse.call(std::slice::from_ref(&text));
            }
            println!("{}", start.elapsed().as_nanos() / u128::from(rounds));
        }
        "read" => {
            for text in std::fs::read_to_string(&arguments[2]).unwrap().split('\0') {
                if let Some(value) = told(parse, &Value::str(text)) {
                    told(stringify, &value);
                }
            }
        }
        _ => {
            let def = Rc::new(StructDef {
                name: "Item".into(),
                fields: ["size", "at"].map(Rc::from).into(),
                optional: Rc::new([]),
                methods: Vec::new(),
            });
            let mut rng = Rng(arguments[2].parse().unwrap());
            for _ in 0..arguments[3].parse().unwrap() {
                told(stringify, &made(&mut rng, &def, 5));
            }
        }
    }
}
