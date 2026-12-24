use std::cell::Cell;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use khipu::library::natives;
use khipu::value::{
    FieldCache, Instance, List, NativeFn, Record, Shape, StructDef, Value, append_text, equal,
    write_number,
};

fn native(name: &str) -> NativeFn {
    natives().find(|native| native.name == name).expect(name).function
}

fn call<const N: usize>(function: NativeFn, args: [&Value; N]) -> Value {
    // SAFETY: the copies are never dropped, and the originals outlive the call.
    let args = args.map(|value| ManuallyDrop::new(unsafe { std::ptr::read(value) }));
    // SAFETY: ManuallyDrop has the layout of what it holds.
    let args = unsafe { std::slice::from_raw_parts(args.as_ptr().cast::<Value>(), N) };
    function(args).unwrap()
}

fn shape(names: &[&str]) -> Shape {
    names.iter().map(|name| Rc::from(*name)).collect::<Vec<Rc<str>>>().into()
}

fn record(shape: &Shape, values: Vec<Value>) -> Value {
    Value::shaped(Record { shape: Rc::clone(shape), values })
}

struct Site {
    name: &'static str,
    seen: Cell<(*const Rc<str>, usize)>,
}

impl Site {
    fn new(name: &'static str) -> Site {
        Site { name, seen: Cell::new((std::ptr::null(), 0)) }
    }

    #[inline(always)]
    fn of<'a>(&self, target: &'a Value) -> &'a mut Value {
        let Value::Record(record) = target else { panic!("not a record") };
        // SAFETY: no program here holds a field while it changes the same record.
        let record = unsafe { &mut *record.as_ptr() };
        let (shape, at) = self.seen.get();
        if record.shape.as_ptr() == shape {
            // SAFETY: a record has as many values as its shape has names.
            return unsafe { record.values.get_unchecked_mut(at) };
        }
        self.slow(record)
    }

    #[cold]
    fn slow<'a>(&self, record: &'a mut Record) -> &'a mut Value {
        let at = record.position(self.name).unwrap();
        self.seen.set((record.shape.as_ptr(), at));
        &mut record.values[at]
    }
}

#[inline(always)]
fn items(list: &Value) -> &mut List {
    let Value::List(list) = list else { panic!("not a list") };
    // SAFETY: no program here steps through a list while it changes it.
    unsafe { &mut *list.as_ptr() }
}

#[inline(always)]
fn values(list: &Value) -> &mut Vec<Value> {
    let List::Values(items) = items(list) else { panic!("not a list of values") };
    items
}

#[inline(always)]
fn text(value: &Value) -> &Rc<String> {
    let Value::Str(text) = value else { panic!("not a string") };
    text
}

#[inline(always)]
fn number(value: &Value) -> f64 {
    let Value::Number(number) = value else { panic!("not a number") };
    *number
}

#[inline(always)]
fn holds(value: &Value) -> bool {
    matches!(value, Value::Bool(true))
}

fn length(value: &Value) -> f64 {
    text(value).chars().count() as f64
}

#[derive(Default)]
struct Spare(Option<Rc<String>>);

impl Spare {
    fn start(&mut self, first: &str, capacity: usize) -> Rc<String> {
        let mut built = match self.0.take() {
            Some(mut spare) if spare.capacity() <= 4 * capacity.max(16) => {
                let text = Rc::get_mut(&mut spare).unwrap();
                text.clear();
                text.reserve(capacity);
                spare
            }
            _ => Rc::new(String::with_capacity(capacity)),
        };
        Rc::get_mut(&mut built).unwrap().push_str(first);
        built
    }

    fn give(&mut self, value: Value) {
        if self.0.is_none()
            && let Value::Str(text) = value
            && Rc::strong_count(&text) == 1
            && text.capacity() <= 4096
        {
            self.0 = Some(text);
        }
    }
}

fn add(built: &mut Rc<String>, more: &str) {
    Rc::get_mut(built).unwrap().push_str(more);
}

fn add_number(built: &mut Rc<String>, more: f64) {
    write_number(Rc::get_mut(built).unwrap(), more).unwrap();
}

struct Escape {
    replace: NativeFn,
    pairs: Vec<(Value, Value)>,
}

impl Escape {
    fn new() -> Escape {
        let pairs = [("&", "&amp;"), ("<", "&lt;"), (">", "&gt;"), ("\"", "&quot;"), ("'", "&#39;")];
        Escape {
            replace: native("replace#"),
            pairs: pairs.iter().map(|(from, to)| (Value::str(from), Value::str(to))).collect(),
        }
    }

    fn escape(&self, text: &Value) -> Value {
        let mut done = call(self.replace, [text, &self.pairs[0].0, &self.pairs[0].1]);
        for (from, to) in &self.pairs[1..] {
            done = call(self.replace, [&done, from, to]);
        }
        done
    }
}

fn page() -> Vec<Value> {
    let fields = shape(&["name", "role", "note"]);
    let people = Value::list(vec![]);
    for i in 0..500 {
        items(&people).push(record(&fields, vec![
            Value::str(&format!("Ada <{i}>")),
            Value::str("Engine & \"notes\""),
            Value::str("wrote the first program for a machine that was never built"),
        ]));
    }
    let escape = Escape::new();
    let mut spare = Spare::default();
    let cell = |spare: &mut Spare, text: &Value| {
        let mut built = Rc::new("<td>".to_string());
        let inner = escape.escape(text);
        append_text(&mut built, self::text(&inner));
        append_text(&mut built, "</td>");
        spare.give(inner);
        Value::Str(built)
    };
    let sites = [Site::new("name"), Site::new("role"), Site::new("note")];
    let (join, newline) = (native("join#"), Value::str("\n"));
    let mut size = 0.0;
    for _ in 0..140 {
        let rows = Value::list(vec![]);
        for person in values(&people) {
            let mut row = spare.start("<tr>", 57);
            for site in &sites {
                let made = cell(&mut spare, site.of(person));
                add(&mut row, text(&made));
                spare.give(made);
            }
            add(&mut row, "</tr>");
            items(&rows).push(Value::Str(row));
        }
        size += length(&call(join, [&rows, &newline]));
    }
    vec![Value::Number(size)]
}

fn slugs() -> Vec<Value> {
    let titles = ["The Quick Brown Fox", "  Über die Brücke  ", "Data, Types & Lists", "A long title that goes on for a while, as they do"].map(Value::str);
    let (trim, lower, replace, split, join) = (native("trim#"), native("lower#"), native("replace#"), native("split#"), native("join#"));
    let (starts, ends, contains) = (native("starts_with#"), native("ends_with#"), native("contains#"));
    let [comma, empty, and_sign, and, space, dash, the, does, types] = [",", "", "&", "and", " ", "-", "the", "do", "types"].map(Value::str);
    let (mut size, mut found) = (0.0, 0.0);
    for i in 0..100_000 {
        let slug = call(lower, [&call(trim, [&titles[i % 4]])]);
        let slug = call(replace, [&call(replace, [&slug, &comma, &empty]), &and_sign, &and]);
        let slug = call(join, [&call(split, [&slug, &space]), &dash]);
        if holds(&call(starts, [&slug, &the])) || holds(&call(ends, [&slug, &does])) || holds(&call(contains, [&slug, &types])) {
            found += 1.0;
        }
        size += length(&slug);
    }
    vec![Value::Number(size), Value::Number(found)]
}

fn table() -> Vec<Value> {
    let names = ["Prishtina", "Lima", "Cusco", "Oslo", "Kyoto"];
    let rows = Value::list(vec![]);
    for i in 0..20_000 {
        items(&rows).push(Value::text(format!("{i}, {} ,{}.5,{}", names[i % 5], i % 97, i % 13)));
    }
    let (join, lines, split, trim, to_number, sum) = (native("join#"), native("lines#"), native("split#"), native("trim#"), native("to_number#"), native("sum#"));
    let (keys, newline, comma, semicolon) = (native("keys"), Value::str("\n"), Value::str(","), Value::str(";"));
    let whole = call(join, [&rows, &newline]);
    let fields = shape(&names);
    let (read, write, shown) = (FieldCache::default(), FieldCache::default(), FieldCache::default());
    let or_zero = |value: Value| if let Value::Number(n) = value { n } else { 0.0 };
    let (mut total, mut report) = (0.0, Value::str(""));
    for _ in 0..14 {
        let sums = record(&fields, vec![Value::Number(0.0); 5]);
        let Value::Record(sums_of) = &sums else { unreachable!() };
        let units = Value::list(vec![]);
        for line in values(&call(lines, [&whole])) {
            let cells = call(split, [line, &comma]);
            let cells = values(&cells);
            let city = call(trim, [&cells[1]]);
            let price = or_zero(call(to_number, [&cells[2]]));
            let count = or_zero(call(to_number, [&cells[3]]));
            let mut record = sums_of.borrow_mut();
            let at = read.position(&record.shape, text(&city)).unwrap();
            let next = number(&record.values[at]) + price * count;
            let at = write.position(&record.shape, text(&city)).unwrap();
            record.values[at] = Value::Number(next);
            items(&units).push(Value::Number(count));
        }
        total += number(&call(sum, [&units]));
        let parts = Value::list(vec![]);
        for name in values(&call(keys, [&sums])) {
            let record = sums_of.borrow();
            let at = shown.position(&record.shape, text(name)).unwrap();
            let mut part = Rc::new(text(name).to_string());
            add(&mut part, "=");
            add_number(&mut part, number(&record.values[at]));
            items(&parts).push(Value::Str(part));
        }
        report = call(join, [&parts, &semicolon]);
    }
    vec![report, Value::Number(total)]
}

fn words() -> Vec<Value> {
    let whole = Value::str(&"the quick brown fox jumps over the lazy dog while the slow red hen sleeps in the warm sun ".repeat(60));
    let (trim, split, space) = (native("trim#"), native("split#"), Value::str(" "));
    let count = |words: &Value| {
        let table = Value::list(vec![]);
        for word in values(words) {
            let mut found = false;
            for entry in items_or_none(&table) {
                let entry = values(entry);
                if let Value::Str(known) = &entry[0]
                    && known == text(word)
                {
                    entry[1] = Value::Number(number(&entry[1]) + 1.0);
                    found = true;
                    break;
                }
            }
            if !found {
                items(&table).push(Value::list(vec![word.clone(), Value::Number(1.0)]));
            }
        }
        table
    };
    let mut last = Value::list(vec![]);
    for _ in 0..500 {
        last = count(&call(split, [&call(trim, [&whole]), &space]));
    }
    vec![last]
}

fn items_or_none(list: &Value) -> &mut [Value] {
    if let List::Values(items) = items(list) { items } else { &mut [] }
}

fn json() -> Vec<Value> {
    let fields = shape(&["id", "name", "active", "tags", "parent"]);
    let people = Value::list(vec![]);
    for i in 0..2000 {
        let id = Value::Number(f64::from(i));
        let tags = Value::list(vec![Value::str("a"), Value::str("b"), id.clone()]);
        items(&people).push(record(&fields, vec![id, Value::text(format!("person {i}")), Value::Bool(i % 2 == 0), tags, Value::None]));
    }
    let (stringify, parse) = (native("json_stringify#"), native("json_parse#"));
    let mut size = 0.0;
    for _ in 0..120 {
        let text = call(stringify, [&people]);
        let back = call(parse, [&text]);
        size += length(&text) + items(&back).len() as f64;
    }
    vec![Value::Number(size)]
}

fn inventory() -> Vec<Value> {
    let names = ["bolt", "nut", "washer", "screw", "nail"].map(Value::str);
    let fields = shape(&["id", "name", "price", "count", "note"]);
    let stock = Value::list(vec![]);
    for i in 0..5000 {
        items(&stock).push(record(&fields, vec![
            Value::Number(i as f64),
            names[i % 5].clone(),
            Value::Number((i % 90) as f64 + 0.5),
            Value::Number(100.0),
            Value::None,
        ]));
    }
    let (name, count, price, note) = (Site::new("name"), Site::new("count"), Site::new("price"), Site::new("note"));
    let restocked = Value::str("restocked");
    let sell = |item: &Value, wanted: &Value| {
        if let Value::Str(held) = name.of(item)
            && held != text(wanted)
        {
            return 0.0;
        }
        if number(count.of(item)) < 1.0 {
            *count.of(item) = Value::Number(100.0);
            *note.of(item) = restocked.clone();
        }
        *count.of(item) = Value::Number(number(count.of(item)) - 1.0);
        number(price.of(item))
    };
    let mut total = 0.0;
    for round in 0..1000 {
        for item in values(&stock) {
            total += sell(item, &names[round % 5]);
        }
    }
    vec![Value::Number(total), values(&stock)[7].clone()]
}

fn tree() -> Vec<Value> {
    fn build(shape: &Shape, depth: f64) -> Value {
        if depth == 0.0 {
            return Value::None;
        }
        let (left, right) = (build(shape, depth - 1.0), build(shape, depth - 1.0));
        record(shape, vec![left, right, Value::Number(depth)])
    }
    fn walk(sites: &[Site; 3], node: &Value) -> f64 {
        if matches!(node, Value::None) {
            return 0.0;
        }
        walk(sites, sites[0].of(node)) + walk(sites, sites[1].of(node)) + number(sites[2].of(node))
    }
    let fields = shape(&["left", "right", "value"]);
    let sites = [Site::new("left"), Site::new("right"), Site::new("value")];
    let mut total = 0.0;
    for _ in 0..60 {
        let tree = build(&fields, 14.0);
        total += walk(&sites, &tree) + walk(&sites, &tree);
    }
    vec![Value::Number(total)]
}

fn definition(name: &str, fields: &[&str]) -> Rc<StructDef> {
    let def = StructDef { name: name.into(), fields: shape(fields), optional: Rc::new([]), methods: vec![] };
    let Value::StructDef(def) = Value::struct_def(def) else { unreachable!() };
    def
}

fn handler() -> Vec<Value> {
    let fields = shape(&["id", "name", "price", "tags"]);
    let stock = Value::list(vec![]);
    for i in 0..50 {
        let tags = Value::list(vec![Value::str("new"), Value::str("sale")]);
        items(&stock).push(record(&fields, vec![Value::Number(f64::from(i)), Value::text(format!("item {i}")), Value::Number(f64::from(i) * 1.5), tags]));
    }
    let request = definition("Request", &["method", "path", "query", "query_params", "headers", "body", "bytes", "id", "ip"]);
    let response = definition("Response", &["status", "body", "headers", "bytes"]);
    let content = shape(&["content-type"]);
    let [plain, html, as_json] = ["text/plain; charset=utf-8", "text/html; charset=utf-8", "application/json"].map(Value::str);
    let answer = |status: f64, body: Value, kind: &Value| {
        let headers = record(&content, vec![kind.clone()]);
        Value::instance(Instance::new(Rc::clone(&response), vec![Value::Number(status), body, headers, Value::None]))
    };
    let (stringify, parse, matches_path, seen) = (native("json_stringify#"), native("json_parse#"), native("match_path#"), native("metrics_route#"));
    let (trim, to_number) = (native("trim#"), native("to_number#"));
    let escape = Escape::new();
    let id = Site::new("id");
    let find = |params: &Value| {
        let wanted = call(to_number, [&values(&values(params)[0])[1]]);
        let wanted = if let Value::Number(n) = wanted { n } else { -1.0 };
        for item in values(&stock) {
            if number(id.of(item)) == wanted {
                return answer(200.0, call(stringify, [item]), &as_json);
            }
        }
        let mut message = Rc::new("no item ".to_string());
        add_number(&mut message, wanted);
        answer(404.0, Value::Str(message), &plain)
    };
    let caches: [FieldCache; 3] = Default::default();
    let create = |body: &Value| {
        let form = call(parse, [body]);
        let Value::Record(form) = &form else { panic!() };
        let form = form.borrow();
        let field = |cache: usize, name: &str| &form.values[caches[cache].position(&form.shape, name).unwrap()];
        let name = call(trim, [field(0, "name")]);
        if length(&name) == 0.0 || number(field(1, "price")) < 0.0 {
            return answer(400.0, Value::str("an item needs a name and a price"), &plain);
        }
        let made = vec![Value::Number(values(&stock).len() as f64), name, field(1, "price").clone(), field(2, "tags").clone()];
        answer(200.0, call(stringify, [&record(&fields, made)]), &as_json)
    };
    let name = Site::new("name");
    let greet = |query: &Value| {
        let who = escape.escape(name.of(query));
        let mut page = Rc::new(String::with_capacity(60));
        add(&mut page, "<h1>Hello ");
        add(&mut page, text(&who));
        add(&mut page, "</h1><p>");
        add_number(&mut page, values(&stock).len() as f64);
        add(&mut page, " items</p>");
        answer(200.0, Value::Str(page), &html)
    };
    let asked = |method: &str, path: &str, query: Value, body: &str| {
        let headers = Value::record(vec![("accept".into(), Value::str("*/*"))]);
        let bytes = Value::Bytes(Rc::new(body.as_bytes().to_vec()));
        let fields = vec![Value::str(method), Value::str(path), Value::str(""), query, headers, Value::str(body), bytes, Value::None, Value::None];
        Value::instance(Instance::new(Rc::clone(&request), fields))
    };
    let routes = [("GET", "/greet"), ("GET", "/items/:id"), ("POST", "/items")].map(|(method, pattern)| (Value::str(method), Value::str(pattern)));
    let requests = [
        asked("GET", "/greet", Value::record(vec![("name".into(), Value::str("Ada & Bob"))]), ""),
        asked("GET", "/items/20", Value::record(vec![]), ""),
        asked("POST", "/items", Value::record(vec![]), "{\"name\": \" lamp \", \"price\": 12.5, \"tags\": [\"new\"]}"),
        asked("GET", "/nothing", Value::record(vec![]), ""),
    ];
    let handle = |request: &Value| {
        let Value::Instance(request) = request else { panic!() };
        let request = request.fields();
        for (at, (method, pattern)) in routes.iter().enumerate() {
            if equal(method, &request[0]) != Some(true) {
                continue;
            }
            let params = call(matches_path, [pattern, &request[1]]);
            if !matches!(params, Value::None) {
                call(seen, [pattern]);
                return match at {
                    0 => greet(&request[3]),
                    1 => find(&params),
                    _ => create(&request[5]),
                };
            }
        }
        answer(404.0, Value::str("not found"), &plain)
    };
    let mut size = 0.0;
    for i in 0..100_000 {
        let Value::Instance(response) = handle(&requests[i % 4]) else { panic!() };
        let response = response.fields();
        size += number(&response[0]) + length(&response[1]);
    }
    vec![Value::Number(size)]
}

fn main() {
    let program: fn() -> Vec<Value> = match std::env::args().nth(1).as_deref() {
        Some("page") => page,
        Some("slugs") => slugs,
        Some("table") => table,
        Some("words") => words,
        Some("json") => json,
        Some("inventory") => inventory,
        Some("tree") => tree,
        Some("handler") => handler,
        _ => Vec::new,
    };
    call_print(&program());
    std::process::exit(0);
}

fn call_print(values: &[Value]) {
    if !values.is_empty() {
        native("print")(values).unwrap();
    }
}
