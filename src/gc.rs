use std::cell::RefCell;
use std::rc::{Rc, Weak};

use crate::map::Map;
use crate::value::{Closure, EnumValue, Globals, Instance, List, Record, StructDef, Value};

pub enum Tracked {
    List(Weak<RefCell<List>>),
    Record(Weak<RefCell<Record>>),
    Instance(Weak<Instance>),
    Closure(Weak<Closure>),
    Enum(Weak<EnumValue>),
    Struct(Weak<StructDef>),
    Cell(Weak<RefCell<Value>>),
    Globals(Weak<RefCell<Globals>>),
    Map(Weak<RefCell<Map>>),
}

enum Live {
    List(Rc<RefCell<List>>),
    Record(Rc<RefCell<Record>>),
    Instance(Rc<Instance>),
    Closure(Rc<Closure>),
    Enum(Rc<EnumValue>),
    Struct(Rc<StructDef>),
    Cell(Rc<RefCell<Value>>),
    Globals(Rc<RefCell<Globals>>),
    Map(Rc<RefCell<Map>>),
}

const MIN_THRESHOLD: usize = 32_768;
const PRUNE_EVERY: usize = 4_096;

impl Tracked {
    fn alive(&self) -> bool {
        match self {
            Tracked::List(weak) => weak.strong_count() > 0,
            Tracked::Record(weak) => weak.strong_count() > 0,
            Tracked::Instance(weak) => weak.strong_count() > 0,
            Tracked::Closure(weak) => weak.strong_count() > 0,
            Tracked::Enum(weak) => weak.strong_count() > 0,
            Tracked::Struct(weak) => weak.strong_count() > 0,
            Tracked::Cell(weak) => weak.strong_count() > 0,
            Tracked::Globals(weak) => weak.strong_count() > 0,
            Tracked::Map(weak) => weak.strong_count() > 0,
        }
    }
}

#[derive(Default)]
struct Heap {
    objects: Vec<Tracked>,
    since: usize,
    threshold: usize,
    prune_at: usize,
}

thread_local! {
    static HEAP: RefCell<Heap> = const {
        RefCell::new(Heap {
            objects: Vec::new(),
            since: 0,
            threshold: MIN_THRESHOLD,
            prune_at: PRUNE_EVERY,
        })
    };
}

fn next_prune(kept: usize) -> usize {
    kept + (kept / 2).max(PRUNE_EVERY)
}

pub fn track(object: Tracked) {
    let weight = match &object {
        Tracked::Globals(_) => upgrade(&object).map_or(1, |live| live.weight()),
        _ => 1,
    };
    let due = HEAP.with(|heap| {
        let mut heap = heap.borrow_mut();
        heap.objects.push(object);
        heap.since += weight;
        if heap.objects.len() >= heap.prune_at {
            heap.objects.retain(Tracked::alive);
            heap.prune_at = next_prune(heap.objects.len());
        }
        heap.since >= heap.threshold
    });
    if due {
        collect();
    }
}

#[must_use]
pub fn tracked() -> usize {
    HEAP.with(|heap| heap.borrow().objects.len())
}

fn address<T: ?Sized>(rc: &Rc<T>) -> usize {
    Rc::as_ptr(rc).cast::<u8>() as usize
}

impl Live {
    fn address(&self) -> usize {
        match self {
            Live::List(rc) => address(rc),
            Live::Record(rc) => address(rc),
            Live::Instance(rc) => address(rc),
            Live::Closure(rc) => address(rc),
            Live::Enum(rc) => address(rc),
            Live::Struct(rc) => address(rc),
            Live::Cell(rc) => address(rc),
            Live::Globals(rc) => address(rc),
            Live::Map(rc) => address(rc),
        }
    }

    fn strong_count(&self) -> usize {
        match self {
            Live::List(rc) => Rc::strong_count(rc),
            Live::Record(rc) => Rc::strong_count(rc),
            Live::Instance(rc) => Rc::strong_count(rc),
            Live::Closure(rc) => Rc::strong_count(rc),
            Live::Enum(rc) => Rc::strong_count(rc),
            Live::Struct(rc) => Rc::strong_count(rc),
            Live::Cell(rc) => Rc::strong_count(rc),
            Live::Globals(rc) => Rc::strong_count(rc),
            Live::Map(rc) => Rc::strong_count(rc),
        }
    }

    fn weak(&self) -> Tracked {
        match self {
            Live::List(rc) => Tracked::List(Rc::downgrade(rc)),
            Live::Record(rc) => Tracked::Record(Rc::downgrade(rc)),
            Live::Instance(rc) => Tracked::Instance(Rc::downgrade(rc)),
            Live::Closure(rc) => Tracked::Closure(Rc::downgrade(rc)),
            Live::Enum(rc) => Tracked::Enum(Rc::downgrade(rc)),
            Live::Struct(rc) => Tracked::Struct(Rc::downgrade(rc)),
            Live::Cell(rc) => Tracked::Cell(Rc::downgrade(rc)),
            Live::Globals(rc) => Tracked::Globals(Rc::downgrade(rc)),
            Live::Map(rc) => Tracked::Map(Rc::downgrade(rc)),
        }
    }

    fn weight(&self) -> usize {
        match self {
            Live::Globals(rc) => 1 + rc.try_borrow().map_or(0, |globals| globals.values.len()),
            _ => 1,
        }
    }

    fn children(&self, visit: &mut impl FnMut(usize)) {
        match self {
            Live::List(list) => {
                if let Ok(list) = list.try_borrow() {
                    list.visit(&mut |value| visit_value(value, visit));
                }
            }
            Live::Record(record) => {
                if let Ok(record) = record.try_borrow() {
                    visit_values(record.values.iter(), visit);
                }
            }
            Live::Instance(instance) => {
                visit(address(&instance.def));
                if let Ok(fields) = instance.made_fields().try_borrow() {
                    visit_values(fields.iter(), visit);
                }
            }
            Live::Closure(closure) => {
                for cell in &closure.captures {
                    visit(address(cell));
                }
                visit(address(&closure.globals));
            }
            Live::Enum(variant) => visit_values(variant.values.iter(), visit),
            Live::Struct(def) => visit_values(def.methods.iter().map(|(_, value)| value), visit),
            Live::Cell(cell) => {
                if let Ok(inner) = cell.try_borrow() {
                    visit_value(&inner, visit);
                }
            }
            Live::Globals(globals) => {
                if let Ok(globals) = globals.try_borrow() {
                    visit_values(globals.values.iter().flatten(), visit);
                }
            }
            Live::Map(map) => {
                if let Ok(map) = map.try_borrow() {
                    visit_values(map.iter().map(|(_, value)| value), visit);
                }
            }
        }
    }

    fn clear(&self) {
        match self {
            Live::List(list) => {
                if let Ok(mut list) = list.try_borrow_mut() {
                    *list = List::default();
                }
            }
            Live::Record(record) => {
                if let Ok(mut record) = record.try_borrow_mut() {
                    record.values.clear();
                }
            }
            Live::Instance(instance) => {
                if let Ok(mut fields) = instance.made_fields().try_borrow_mut() {
                    fields.clear();
                }
            }
            Live::Cell(cell) => {
                if let Ok(mut inner) = cell.try_borrow_mut() {
                    *inner = Value::None;
                }
            }
            Live::Globals(globals) => {
                if let Ok(mut globals) = globals.try_borrow_mut() {
                    globals.values.clear();
                }
            }
            Live::Map(map) => {
                if let Ok(mut map) = map.try_borrow_mut() {
                    map.clear();
                }
            }
            Live::Closure(_) | Live::Enum(_) | Live::Struct(_) => {}
        }
    }
}

fn visit_value(value: &Value, visit: &mut impl FnMut(usize)) {
    if let Some(address) = heap_address(value) {
        visit(address);
    }
}

fn visit_values<'a>(values: impl Iterator<Item = &'a Value>, visit: &mut impl FnMut(usize)) {
    for value in values {
        visit_value(value, visit);
    }
}

fn heap_address(value: &Value) -> Option<usize> {
    Some(match value {
        Value::List(rc) => address(rc),
        Value::Record(rc) => address(rc),
        Value::Function(rc) => address(rc),
        Value::Instance(rc) => address(rc),
        Value::Enum(rc) => address(rc),
        Value::StructDef(rc) => address(rc),
        Value::Cell(rc) => address(rc),
        Value::Map(rc) => address(rc),
        Value::Number(_)
        | Value::Bool(_)
        | Value::None
        | Value::Str(_)
        | Value::Bytes(_)
        | Value::Native(_)
        | Value::EnumDef(_)
        | Value::Channel(_)
        | Value::Set(_) => return None,
    })
}

fn upgrade(tracked: &Tracked) -> Option<Live> {
    Some(match tracked {
        Tracked::List(weak) => Live::List(weak.upgrade()?),
        Tracked::Record(weak) => Live::Record(weak.upgrade()?),
        Tracked::Instance(weak) => Live::Instance(weak.upgrade()?),
        Tracked::Closure(weak) => Live::Closure(weak.upgrade()?),
        Tracked::Enum(weak) => Live::Enum(weak.upgrade()?),
        Tracked::Struct(weak) => Live::Struct(weak.upgrade()?),
        Tracked::Cell(weak) => Live::Cell(weak.upgrade()?),
        Tracked::Globals(weak) => Live::Globals(weak.upgrade()?),
        Tracked::Map(weak) => Live::Map(weak.upgrade()?),
    })
}

const FREE: u32 = u32::MAX;

struct Places<'a> {
    live: &'a [Live],
    table: Vec<u32>,
    shift: u32,
}

impl<'a> Places<'a> {
    fn new(live: &'a [Live]) -> Self {
        let size = (live.len() * 2).next_power_of_two().max(2);
        let mut places = Places {
            live,
            table: vec![FREE; size],
            shift: usize::BITS - size.trailing_zeros(),
        };
        for (at, object) in live.iter().enumerate() {
            let slot = places.slot(object.address());
            places.table[slot] = u32::try_from(at).expect("too many objects");
        }
        places
    }

    fn slot(&self, address: usize) -> usize {
        let mut slot = address.wrapping_mul(0x9E37_79B9_7F4A_7C15_u64 as usize) >> self.shift;
        while self.table[slot] != FREE && self.live[self.table[slot] as usize].address() != address
        {
            slot = (slot + 1) & (self.table.len() - 1);
        }
        slot
    }

    fn of(&self, address: usize) -> Option<usize> {
        let at = self.table[self.slot(address)];
        (at != FREE).then_some(at as usize)
    }
}

pub fn collect() {
    let objects = HEAP.with(|heap| std::mem::take(&mut heap.borrow_mut().objects));
    let live: Vec<Live> = objects
        .into_iter()
        .filter_map(|object| upgrade(&object))
        .collect();
    let places = Places::new(&live);

    let mut internal = vec![0u32; live.len()];
    for object in &live {
        object.children(&mut |child| {
            if let Some(at) = places.of(child) {
                internal[at] = internal[at].saturating_add(1);
            }
        });
    }

    let mut marked = vec![false; live.len()];
    let mut pending = Vec::new();
    let mut work = 0;
    for root in 0..live.len() {
        if live[root].strong_count() - 1 > internal[root] as usize {
            pending.push(root as u32);
        }
        while let Some(at) = pending.pop() {
            let at = at as usize;
            if std::mem::replace(&mut marked[at], true) {
                continue;
            }
            work += live[at].weight();
            live[at].children(&mut |child| {
                work += 1;
                if let Some(next) = places.of(child)
                    && !marked[next]
                {
                    pending.push(next as u32);
                }
            });
        }
    }
    drop((places, internal, pending));

    for (object, _) in live.iter().zip(&marked).filter(|(_, marked)| !**marked) {
        object.clear();
    }
    let mut marks = marked.into_iter();
    let mut survivors: Vec<Tracked> = live
        .into_iter()
        .filter(|_| marks.next().unwrap_or(true))
        .map(|object| object.weak())
        .collect();

    HEAP.with(|heap| {
        let mut heap = heap.borrow_mut();
        survivors.append(&mut heap.objects);
        heap.objects = survivors;
        heap.since = 0;
        heap.prune_at = next_prune(heap.objects.len());
        heap.threshold = work.max(MIN_THRESHOLD);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interpreter::Interpreter;
    use crate::lexer::lex;
    use crate::parser::Parser;
    use crate::value::Value;

    fn run(source: &str) {
        let program = Parser::new(lex(source).unwrap()).parse_program().unwrap();
        Interpreter::new().run_main(&program).unwrap();
    }

    #[test]
    fn frees_cycles_a_program_leaves_behind() {
        run(
            "let i = 0\nwhile i < 1000 {\n    let r = { me: none, pad: [1, 2, 3] }\n    r.me = r\n    i = i + 1\n}",
        );
        collect();
        let records = tracked();
        assert!(
            records < 400,
            "{records} objects survived, the cycles leaked"
        );

        run(
            "fn outer() {\n    fn inner(n: number) -> number {\n        if n == 0 {\n            return 0\n        }\n        return inner(n - 1)\n    }\n    return inner(2)\n}\nlet j = 0\nwhile j < 1000 {\n    outer()\n    j = j + 1\n}",
        );
        collect();
        let closures = tracked();
        assert!(
            closures < 400,
            "{closures} objects survived, the closures leaked"
        );
    }

    #[test]
    fn prunes_less_often_as_more_is_kept() {
        assert_eq!(next_prune(0), PRUNE_EVERY);
        assert_eq!(next_prune(PRUNE_EVERY), 2 * PRUNE_EVERY);
        assert_eq!(next_prune(1_000_000), 1_500_000);
    }

    #[test]
    fn drops_the_entries_of_dead_objects_before_a_collection() {
        collect();
        let before = tracked();
        for _ in 0..3 * PRUNE_EVERY {
            drop(Value::list(vec![Value::Number(1.0)]));
        }
        assert!(tracked() < before + 2 * PRUNE_EVERY);
    }

    #[test]
    fn counts_the_room_of_a_modules_globals() {
        collect();
        let since = || HEAP.with(|heap| heap.borrow().since);
        let kept: Vec<_> = (0..40)
            .map(|_| {
                Globals {
                    values: vec![None; 1000],
                    ..Globals::default()
                }
                .store()
            })
            .collect();
        assert!(
            since() < 40 * 1000,
            "no collection ran for 40000 empty places"
        );
        collect();
        assert!(HEAP.with(|heap| heap.borrow().threshold) >= 40 * 1000);
        drop(kept);
    }

    #[test]
    fn frees_a_record_that_holds_itself() {
        let record = Value::record(vec![(Rc::from("me"), Value::None)]);
        let Value::Record(fields) = &record else {
            unreachable!()
        };
        fields.borrow_mut().values[0] = record.clone();
        let weak = Rc::downgrade(fields);
        drop(record);
        assert!(weak.upgrade().is_some(), "the cycle keeps it alive");
        collect();
        assert!(weak.upgrade().is_none(), "the collector broke the cycle");
    }

    #[test]
    fn keeps_what_is_still_in_use() {
        let list = Value::list(vec![Value::Number(1.0)]);
        let record = Value::record(vec![(Rc::from("items"), list.clone())]);
        let Value::List(items) = &list else {
            unreachable!()
        };
        items.borrow_mut().push(record.clone());
        drop(record);
        collect();
        let Value::List(items) = &list else {
            unreachable!()
        };
        assert_eq!(items.borrow().len(), 2, "a reachable cycle is left alone");
    }
}
