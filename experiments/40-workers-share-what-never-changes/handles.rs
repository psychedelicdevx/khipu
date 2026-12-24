use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Instant;

const ROWS: usize = 10_000;

#[derive(Clone)]
enum Value {
    Number(f64),
    Str(Rc<String>),
    Row(Rc<Row>),
    Fixed(&'static Frozen),
}

enum Frozen {
    Number(f64),
    Str(String),
    Row(Vec<Frozen>),
}

fn fixed(frozen: &'static Frozen) -> Value {
    match frozen {
        Frozen::Number(n) => Value::Number(*n),
        other => Value::Fixed(other),
    }
}

struct Row {
    fields: RefCell<Vec<Value>>,
    from: Option<(Rc<Reader>, usize)>,
}

enum Slot {
    Number(f64),
    Str(String),
}

struct Reader {
    graph: Arc<Vec<Vec<Slot>>>,
    alive: RefCell<HashMap<usize, Weak<Row>>>,
}

fn unpack(slot: &Slot) -> Value {
    match slot {
        Slot::Number(n) => Value::Number(*n),
        Slot::Str(text) => Value::Str(Rc::new(text.clone())),
    }
}

impl Reader {
    fn row(self: &Rc<Self>, at: usize) -> Value {
        let mut alive = self.alive.borrow_mut();
        if let Some(row) = alive.get(&at).and_then(Weak::upgrade) {
            return Value::Row(row);
        }
        let row = Rc::new(Row {
            fields: RefCell::new(Vec::new()),
            from: Some((Rc::clone(self), at)),
        });
        alive.insert(at, Rc::downgrade(&row));
        Value::Row(row)
    }
}

impl Drop for Row {
    fn drop(&mut self) {
        if let Some((reader, at)) = &self.from {
            reader.alive.borrow_mut().remove(at);
        }
    }
}

#[inline(never)]
fn field(value: &Value, at: usize) -> Value {
    let row = match value {
        Value::Row(row) => row,
        Value::Fixed(Frozen::Row(fields)) => return fixed(&fields[at]),
        _ => panic!("a row"),
    };
    match &row.from {
        Some((reader, row)) => unpack(&reader.graph[*row][at]),
        None => row.fields.borrow()[at].clone(),
    }
}

fn weigh(value: Value) -> f64 {
    match value {
        Value::Number(n) => n,
        Value::Str(text) => text.len() as f64,
        Value::Fixed(Frozen::Str(text)) => text.len() as f64,
        Value::Row(_) | Value::Fixed(_) => 0.0,
    }
}

fn scan(get: impl Fn(usize) -> Value) -> f64 {
    let mut total = 0.0;
    for at in 0..ROWS {
        let row = get(at);
        for name in [1, 2, 3, 4, 5] {
            total += weigh(field(&row, name));
        }
    }
    total
}

fn find(get: impl Fn(usize) -> Value, wanted: usize) -> f64 {
    let (mut low, mut high) = (0, ROWS - 1);
    loop {
        let middle = usize::midpoint(low, high);
        let row = get(middle);
        let found = weigh(field(&row, 0)) as usize;
        if found == wanted {
            return weigh(field(&row, 3));
        }
        if found < wanted {
            low = middle + 1;
        } else {
            high = middle - 1;
        }
    }
}

fn time(work: impl Fn() -> f64) -> (f64, f64, f64, f64) {
    let mut answer = 0.0;
    let mut times: Vec<f64> = (0..15)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..20 {
                answer = work();
            }
            start.elapsed().as_secs_f64() * 1e6 / 20.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (times[7], times[0], times[14], answer)
}

fn main() {
    let slots = |at: usize| {
        vec![
            Slot::Number(at as f64),
            Slot::Str(format!("P-{}-{at}", at * 7 % 90000)),
            Slot::Str(format!("steel bolt {} mm", at % 200)),
            Slot::Str("A bolt made of steel, 40 mm long, for wood. Sold in boxes of 50.".to_string()),
            Slot::Number(at as f64 / 100.0),
            Slot::Number((at % 1000) as f64),
        ]
    };
    let graph: Arc<Vec<Vec<Slot>>> = Arc::new((0..ROWS).map(slots).collect());
    let own: Vec<Value> = graph
        .iter()
        .map(|row| {
            Value::Row(Rc::new(Row {
                fields: RefCell::new(row.iter().map(unpack).collect()),
                from: None,
            }))
        })
        .collect();
    let still: &'static [Frozen] = Box::leak(
        graph
            .iter()
            .map(|row| {
                Frozen::Row(
                    row.iter()
                        .map(|slot| match slot {
                            Slot::Number(n) => Frozen::Number(*n),
                            Slot::Str(text) => Frozen::Str(text.clone()),
                        })
                        .collect(),
                )
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let reader = Rc::new(Reader { graph, alive: RefCell::default() });
    let finds = |get: &dyn Fn(usize) -> Value| (0..100).map(|at| find(get, at * 97)).sum::<f64>() / 100.0;
    for (name, own, read, frozen) in [
        (
            "read every row",
            time(|| scan(|at| own[at].clone())),
            time(|| scan(|at| reader.row(at))),
            time(|| scan(|at| fixed(&still[at]))),
        ),
        (
            "find 100 rows",
            time(|| finds(&|at| own[at].clone())),
            time(|| finds(&|at| reader.row(at))),
            time(|| finds(&|at| fixed(&still[at]))),
        ),
    ] {
        assert!(own.3 == read.3 && own.3 == frozen.3);
        println!("{name}: own copy {:.1} us ({:.1}-{:.1})", own.0, own.1, own.2);
        for (way, times) in [("read from the packed form", read), ("a kind that never changes", frozen)] {
            let (middle, low, high, _) = times;
            println!("    {way} {middle:.1} us ({low:.1}-{high:.1}), {:.2}x", middle / own.0);
        }
    }
}
