use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use khipu::interpreter::Interpreter;
use khipu::library::natives;
use khipu::parser::{Block, Parser};
use khipu::value::{List, Value};

struct Counting;

static CALLS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size() as u64, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        unsafe { System.dealloc(block, layout) }
    }
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size as u64, Relaxed);
        unsafe { System.realloc(block, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn ascii(size: usize) -> Value {
    let text = "the Quick, brown Fox jumps over the lazy dog, twice\n".repeat(size / 52 + 1);
    Value::str(&text[..size])
}

fn wide(size: usize) -> Value {
    Value::str(&"dër Brücke, ".repeat(size / 12 + 1).chars().take(size).collect::<String>())
}

fn s(text: &str) -> Value {
    Value::str(text)
}

fn n(number: f64) -> Value {
    Value::Number(number)
}

fn mixed_up(size: usize) -> impl Iterator<Item = usize> {
    (0..size).map(move |at| at * 7919 % size)
}

fn numbers(size: usize) -> Value {
    Value::list(mixed_up(size).map(|at| n(at as f64)).collect())
}

fn words(size: usize) -> Value {
    Value::list(mixed_up(size).map(|at| s(&format!("word {at}"))).collect())
}

fn records(size: usize) -> Value {
    let row = |at| Value::record(vec![("id".into(), n(at as f64)), ("name".into(), s("Ada"))]);
    Value::list((0..size).map(row).collect())
}

fn fields(size: usize) -> Value {
    Value::record((0..size).map(|at| (format!("f{at}").into(), n(at as f64))).collect())
}

fn data(size: usize) -> Value {
    Value::Bytes(Rc::new((0..size).map(|at| (at % 128) as u8).collect()))
}

fn small_numbers(size: usize) -> Value {
    Value::list((0..size).map(|at| n((at % 256) as f64)).collect())
}

type Make = fn(usize, usize) -> Vec<Value>;

const NATIVE: &[(&str, &str, Make)] = &[
    ("upper", "upper#", |t, _| vec![ascii(t)]),
    ("upper, not ASCII", "upper#", |t, _| vec![wide(t)]),
    ("lower", "lower#", |t, _| vec![ascii(t)]),
    ("lower, not ASCII", "lower#", |t, _| vec![wide(t)]),
    ("trim", "trim#", |t, _| vec![ascii(t)]),
    ("split by a comma", "split#", |t, _| vec![ascii(t), s(",")]),
    ("split by nothing", "split#", |t, _| vec![ascii(t), s("")]),
    ("lines", "lines#", |t, _| vec![ascii(t)]),
    ("chars", "chars#", |t, _| vec![ascii(t)]),
    ("contains, text", "contains#", |t, _| vec![ascii(t), s("cat")]),
    ("starts_with", "starts_with#", |t, _| vec![ascii(t), s("the")]),
    ("ends_with", "ends_with#", |t, _| vec![ascii(t), s("dog")]),
    ("replace, found", "replace#", |t, _| vec![ascii(t), s(" "), s("-")]),
    ("replace, longer", "replace#", |t, _| vec![ascii(t), s(","), s(" and")]),
    ("replace, not found", "replace#", |t, _| vec![ascii(t), s("<"), s("&lt;")]),
    ("index_of, text", "index_of#", |t, _| vec![ascii(t), s("cat")]),
    ("slice, text, start", "slice#", |t, _| vec![ascii(t), n(0.0), n(8.0)]),
    ("slice, text, end", "slice#", |t, _| vec![ascii(t), n(-8.0), n(t as f64)]),
    ("slice, not ASCII, start", "slice#", |t, _| vec![wide(t), n(0.0), n(8.0)]),
    ("slice, not ASCII, end", "slice#", |t, _| vec![wide(t), n(-8.0), n(t as f64)]),
    ("repeat", "repeat#", |t, _| vec![s("ab"), n((t / 2) as f64)]),
    ("to_number", "to_number#", |t, _| vec![s(&format!("{}1.5", " ".repeat(t - 3)))]),
    ("to_string, number", "to_string#", |_, _| vec![n(12345.0)]),
    ("to_string, fraction", "to_string#", |_, _| vec![n(12345.5)]),
    ("len, text", "len", |t, _| vec![ascii(t)]),
    ("len, not ASCII", "len", |t, _| vec![wide(t)]),
    ("to_bytes", "string_bytes#", |t, _| vec![ascii(t)]),
    ("bytes, to_string", "bytes_text#", |t, _| vec![data(t)]),
    ("bytes, slice", "slice#", |t, _| vec![data(t), n(1.0), n(-1.0)]),
    ("bytes, from a list", "bytes_from#", |_, l| vec![small_numbers(l)]),
    ("match_path", "match_path#", |_, _| vec![s("/users/:id"), s("/users/7")]),
    ("show, text", "show#", |t, _| vec![ascii(t)]),
    ("show, numbers", "show#", |_, l| vec![numbers(l)]),
    ("to_string, strings", "to_string#", |_, l| vec![words(l)]),
    ("to_string, records", "to_string#", |_, l| vec![records(l)]),
    ("keys", "keys", |_, l| vec![fields(l)]),
    ("contains, numbers", "contains#", |_, l| vec![numbers(l), n(-1.0)]),
    ("contains, strings", "contains#", |_, l| vec![words(l), s("none")]),
    ("contains, first item", "contains#", |_, l| vec![words(l), s("word 0")]),
    ("index_of, numbers", "index_of#", |_, l| vec![numbers(l), n(-1.0)]),
    ("index_of, strings", "index_of#", |_, l| vec![words(l), s("none")]),
    ("slice, numbers", "slice#", |_, l| vec![numbers(l), n(1.0), n(5.0)]),
    ("slice, strings", "slice#", |_, l| vec![words(l), n(1.0), n(5.0)]),
    ("concat, numbers", "concat#", |_, l| vec![numbers(l), numbers(l)]),
    ("concat, strings", "concat#", |_, l| vec![words(l), words(l)]),
    ("reversed, numbers", "reversed#", |_, l| vec![numbers(l)]),
    ("reversed, strings", "reversed#", |_, l| vec![words(l)]),
    ("sorted, numbers", "sorted#", |_, l| vec![numbers(l)]),
    ("sorted, strings", "sorted#", |_, l| vec![words(l)]),
    ("sort_by, number keys", "sort_by_keys#", |_, l| vec![words(l), numbers(l)]),
    ("sort_by, string keys", "sort_by_keys#", |_, l| vec![numbers(l), words(l)]),
    ("join, strings", "join#", |_, l| vec![words(l), s(", ")]),
    ("join, numbers", "join#", |_, l| vec![numbers(l), s(", ")]),
    ("sum", "sum#", |_, l| vec![numbers(l)]),
    ("sum of a range", "sum#", |_, l| vec![Value::range(0, l as i64)]),
    ("min", "min#", |_, l| vec![numbers(l)]),
    ("max", "max#", |_, l| vec![numbers(l)]),
    ("first", "first#", |_, l| vec![words(l)]),
    ("last", "last#", |_, l| vec![words(l)]),
    ("math, sqrt", "math#", |_, _| vec![s("sqrt"), n(2.0)]),
    ("math, pow", "math2#", |_, _| vec![s("pow"), n(2.0), n(0.5)]),
    ("File.read", "read_file#", |_, _| vec![s("audit.tmp")]),
    ("File.read_bytes", "read_bytes#", |_, _| vec![s("audit.tmp")]),
    ("File.write", "write_file#", |t, _| vec![s("audit.tmp"), ascii(t)]),
    ("File.exists", "file_exists#", |_, _| vec![s("audit.tmp")]),
    ("print, text", "print", |t, _| vec![ascii(t)]),
    ("print, two numbers", "print", |_, _| vec![n(1.0), n(2.5)]),
];

const PAIRS: &[(&str, &str, Make, &str, Make)] = &[
    ("push and pop", "push", |_, _| vec![n(1.0)], "pop#", |_, _| vec![]),
    ("insert and remove, start", "insert#", |_, _| vec![n(0.0), n(1.0)], "remove#", |_, _| vec![n(0.0)]),
];

const LIBRARY: &[(&str, &str)] = &[
    ("text[i], start", "t[1]"),
    ("text[i], end", "t[t_last]"),
    ("text[i], not ASCII, end", "w[t_last]"),
    ("for c in text", "for c in t { }"),
    ("map", "xs.map(double)"),
    ("filter", "xs.filter(positive)"),
    ("reduce", "xs.reduce(0, add)"),
    ("find", "xs.find(negative)"),
    ("any", "xs.any(negative)"),
    ("all", "xs.all(positive)"),
    ("count", "xs.count(positive)"),
    ("sort_by", "xs.sort_by(negated)"),
    ("Html.escape, nothing", "Html.escape(t)"),
    ("Html.escape, tags", "Html.escape(h)"),
    ("template, two parts", "\"${t_last}: ${t}\""),
];

fn blocks(value: &Value) -> u64 {
    match value {
        Value::Str(text) if Rc::strong_count(text) == 1 => 2,
        Value::Bytes(bytes) if Rc::strong_count(bytes) == 1 => 2,
        Value::List(list) if Rc::strong_count(list) == 1 => match &*list.borrow() {
            List::Range(..) => 1,
            List::Values(items) => 2 + items.iter().map(blocks).sum::<u64>(),
            List::Numbers(_) | List::Bools(_) => 2,
        },
        _ => 0,
    }
}

fn counted(calls: u64, mut call: impl FnMut()) -> (u64, u64) {
    call();
    let before = (CALLS.load(Relaxed), BYTES.load(Relaxed));
    (0..calls).for_each(|_| call());
    let after = (CALLS.load(Relaxed), BYTES.load(Relaxed));
    ((after.0 - before.0) / calls, (after.1 - before.1) / calls)
}

fn timed(mut run: impl FnMut(u64)) -> f64 {
    let mut calls = 1;
    loop {
        let start = Instant::now();
        run(calls);
        let took = start.elapsed();
        if took >= Duration::from_micros(1500) {
            return took.as_nanos() as f64 / calls as f64;
        }
        calls *= 2;
    }
}

fn native(name: &str) -> impl Fn(&[Value]) -> Value + use<'_> {
    let function = natives().find(|native| native.name == name).expect(name).function;
    move |args| function(args).unwrap()
}

fn parse(source: &str) -> Block {
    Parser::parse(source).unwrap()
}

fn library(size: usize, items: usize, row: &mut impl FnMut(&str, u64, (u64, u64), f64)) {
    let mut khipu = Interpreter::new();
    let setup = format!(
        "let t = \"the Quick, brown Fox jumps over the lazy dog, twice; \".repeat({size}).slice(0, {size})
let h = \"<b>A & B</b> \".repeat({size}).slice(0, {size})
let w = \"dër Brücke, \".repeat({size}).slice(0, {size})
let t_last = {size} - 1
let xs: list<number> = []
for i in range({items}) {{ push(xs, i * 7919 % {items} + 1) }}
fn double(v: number) -> number {{ return v * 2 }}
fn negated(v: number) -> any {{ return 0 - v }}
fn add(a: number, b: number) -> number {{ return a + b }}
fn positive(v: number) -> bool {{ return v > 0 }}
fn negative(v: number) -> bool {{ return v < 0 }}
");
    khipu.run(&parse(&setup)).unwrap();
    for (name, code) in LIBRARY {
        let result = khipu.run(&parse(&format!("{code}\n"))).unwrap();
        let least = result.as_ref().map_or(0, blocks);
        let mut run = |calls: u64| {
            khipu.run(&parse(&format!("for _ in range({calls}) {{ {code} }}\n"))).unwrap();
        };
        let few = counted(1, || run(8));
        let many = counted(1, || run(40));
        let made = ((many.0 - few.0) / 32, (many.1 - few.1) / 32);
        row(name, least, made, timed(run));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut out = String::new();
    for (size, items) in args[2..].iter().map(|pair| pair.split_once(':').unwrap()) {
        let (size, items): (usize, usize) = (size.parse().unwrap(), items.parse().unwrap());
        std::fs::write("audit.tmp", ascii(size).to_string()).unwrap();
        let mut row = |name: &str, least: u64, made: (u64, u64), nanos: f64| {
            writeln!(out, "{name}\t{size}\t{least}\t{}\t{}\t{nanos:.2}", made.0, made.1).unwrap();
        };
        for (name, function, make) in NATIVE {
            let args = make(size, items);
            let call = native(function);
            let least = blocks(&call(&args));
            let made = counted(32, || drop(call(&args)));
            let nanos = timed(|calls| (0..calls).for_each(|_| drop(std::hint::black_box(call(&args)))));
            row(name, least, made, nanos);
        }
        for (name, first, first_args, second, second_args) in PAIRS {
            let list = numbers(items);
            let with = |make: &Make| [vec![list.clone()], make(size, items)].concat();
            let (one, two) = (with(first_args), with(second_args));
            let (put, take) = (native(first), native(second));
            let mut both = || {
                put(&one);
                drop(take(&two));
            };
            let made = counted(32, &mut both);
            row(name, 0, made, timed(|calls| (0..calls).for_each(|_| both())));
        }
        library(size, items, &mut row);
    }
    std::fs::remove_file("audit.tmp").unwrap();
    std::fs::write(&args[1], out).unwrap();
}
