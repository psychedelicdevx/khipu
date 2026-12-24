use std::cell::RefCell;
use std::hint::black_box;
use std::rc::{Rc, Weak};
use std::time::Instant;

const PRUNE_EVERY: usize = 4_096;
const KEPT: usize = 100_000;
const MADE: usize = 1_000_000;
const PASSES: usize = 10;
const ROUNDS: usize = 11;

enum Value<L: Layout> {
    Number(f64),
    #[allow(dead_code)]
    Text(Rc<String>),
    Object(Rc<RefCell<L>>),
    None,
}

impl<L: Layout> Clone for Value<L> {
    fn clone(&self) -> Self {
        match self {
            Value::Number(n) => Value::Number(*n),
            Value::Text(text) => Value::Text(Rc::clone(text)),
            Value::Object(object) => Value::Object(Rc::clone(object)),
            Value::None => Value::None,
        }
    }
}

trait Layout: Sized + 'static {
    type Shape: Clone;
    const FIELDS: usize;
    fn shape(names: Vec<Rc<str>>) -> Self::Shape;
    fn take(shape: &Self::Shape, stack: &mut Vec<Value<Self>>) -> Self;
    fn fields(&self) -> &[Value<Self>];
    fn fields_mut(&mut self) -> &mut [Value<Self>];
}

struct Two<const N: usize> {
    _shape: Rc<[Rc<str>]>,
    values: Vec<Value<Self>>,
}

impl<const N: usize> Layout for Two<N> {
    type Shape = Rc<[Rc<str>]>;
    const FIELDS: usize = N;
    fn shape(names: Vec<Rc<str>>) -> Self::Shape {
        names.into()
    }
    fn take(shape: &Self::Shape, stack: &mut Vec<Value<Self>>) -> Self {
        Two {
            _shape: Rc::clone(shape),
            values: stack.split_off(stack.len() - N),
        }
    }
    fn fields(&self) -> &[Value<Self>] {
        &self.values
    }
    fn fields_mut(&mut self) -> &mut [Value<Self>] {
        &mut self.values
    }
}

struct One<const N: usize> {
    _shape: Rc<Vec<Rc<str>>>,
    values: [Value<Self>; N],
}

impl<const N: usize> Layout for One<N> {
    type Shape = Rc<Vec<Rc<str>>>;
    const FIELDS: usize = N;
    fn shape(names: Vec<Rc<str>>) -> Self::Shape {
        Rc::new(names)
    }
    fn take(shape: &Self::Shape, stack: &mut Vec<Value<Self>>) -> Self {
        let mut last = stack.drain(stack.len() - N..);
        One {
            _shape: Rc::clone(shape),
            values: std::array::from_fn(|_| last.next().unwrap_or(Value::None)),
        }
    }
    fn fields(&self) -> &[Value<Self>] {
        &self.values
    }
    fn fields_mut(&mut self) -> &mut [Value<Self>] {
        &mut self.values
    }
}

struct Machine<L: Layout> {
    shape: L::Shape,
    text: Rc<String>,
    stack: Vec<Value<L>>,
    tracked: Vec<Weak<RefCell<L>>>,
    prune_at: usize,
}

impl<L: Layout> Machine<L> {
    fn new() -> Self {
        Machine {
            shape: L::shape((0..L::FIELDS).map(|at| Rc::from(format!("f{at}"))).collect()),
            text: Rc::new("p".to_string()),
            stack: Vec::with_capacity(64),
            tracked: Vec::new(),
            prune_at: PRUNE_EVERY,
        }
    }

    #[inline(never)]
    fn make(&mut self, first: f64) -> Value<L> {
        for at in 1..L::FIELDS {
            self.stack.push(Value::Number(first + at as f64));
        }
        self.stack.push(Value::Text(Rc::clone(&self.text)));
        let object = Rc::new(RefCell::new(L::take(&self.shape, &mut self.stack)));
        self.tracked.push(Rc::downgrade(&object));
        if self.tracked.len() >= self.prune_at {
            self.tracked.retain(|weak| weak.strong_count() > 0);
            let kept = self.tracked.len();
            self.prune_at = kept + (kept / 2).max(PRUNE_EVERY);
        }
        Value::Object(object)
    }
}

fn nanoseconds(start: Instant, times: usize) -> f64 {
    start.elapsed().as_secs_f64() * 1e9 / times as f64
}

fn round<L: Layout>() -> [f64; 5] {
    let mut machine = Machine::<L>::new();

    let start = Instant::now();
    for at in 0..MADE {
        drop(black_box(machine.make(at as f64)));
    }
    let churn = nanoseconds(start, MADE);

    let mut kept = Vec::with_capacity(KEPT);
    let start = Instant::now();
    for at in 0..KEPT {
        kept.push(machine.make(at as f64));
    }
    let make = nanoseconds(start, KEPT);

    let mut total = 0.0;
    let start = Instant::now();
    for _ in 0..PASSES {
        for at in 0..L::FIELDS {
            let at = black_box(at);
            for object in &kept {
                if let Value::Object(object) = object
                    && let Some(Value::Number(n)) = object.borrow().fields().get(at).cloned()
                {
                    total += n;
                }
            }
        }
    }
    let read = nanoseconds(start, KEPT * PASSES * L::FIELDS);
    black_box(total);

    let start = Instant::now();
    for pass in 0..PASSES {
        for at in 0..L::FIELDS {
            let at = black_box(at);
            for object in &kept {
                if let Value::Object(object) = object {
                    object.borrow_mut().fields_mut()[at] = Value::Number(pass as f64);
                }
            }
        }
    }
    let write = nanoseconds(start, KEPT * PASSES * L::FIELDS);

    let start = Instant::now();
    drop(kept);
    machine.tracked.clear();
    let gone = nanoseconds(start, KEPT);

    [churn, make, read, write, gone]
}

fn compare<A: Layout, B: Layout>() {
    let (mut two, mut one) = (Vec::new(), Vec::new());
    round::<A>();
    round::<B>();
    for at in 0..ROUNDS {
        if at % 2 == 0 {
            two.push(round::<A>());
            one.push(round::<B>());
        } else {
            one.push(round::<B>());
            two.push(round::<A>());
        }
    }
    let middle = |rows: &[[f64; 5]], column: usize| {
        let mut values: Vec<f64> = rows.iter().map(|row| row[column]).collect();
        values.sort_by(f64::total_cmp);
        (values[ROUNDS / 2], values[0], values[ROUNDS - 1])
    };
    for (column, what) in ["made and dropped", "made", "read a field", "write a field", "dropped"]
        .into_iter()
        .enumerate()
    {
        let (a, a_low, a_high) = middle(&two, column);
        let (b, b_low, b_high) = middle(&one, column);
        println!(
            "{} fields, {what:16}  two {a:6.2} ns ({a_low:.2} to {a_high:.2})  one {b:6.2} ns ({b_low:.2} to {b_high:.2})  {:.2}x",
            A::FIELDS,
            a / b
        );
    }
}

fn main() {
    compare::<Two<3>, One<3>>();
    compare::<Two<5>, One<5>>();
}
