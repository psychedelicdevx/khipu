use std::hash::{BuildHasher, DefaultHasher, Hasher, RandomState};
use std::sync::LazyLock;

use crate::value::{MAX_DEPTH, Native, Nesting, Value, charge, equal, expected};

pub type Map = Table<Value>;
pub type Set = Table<()>;

static SECRET: LazyLock<RandomState> = LazyLock::new(RandomState::new);

const EMPTY: u64 = u64::MAX;
const PLACE: u64 = 0xffff_ffff;

/// The entries stand in the order they were added. A slot holds the upper half of a key's hash and
/// the place of its entry; a key is looked for from the slot its hash names up to the next empty one.
#[derive(Clone)]
pub struct Table<T> {
    slots: Vec<u64>,
    entries: Vec<Option<(Value, T)>>,
    live: usize,
}

impl<T> Default for Table<T> {
    fn default() -> Self {
        Table {
            slots: Vec::new(),
            entries: Vec::new(),
            live: 0,
        }
    }
}

fn hash(key: &Value) -> Result<u64, String> {
    let mut state = SECRET.build_hasher();
    feed(key, &mut state)?;
    Ok(state.finish() & !PLACE)
}

fn feed(key: &Value, state: &mut DefaultHasher) -> Result<(), String> {
    match key {
        Value::Number(n) if n.is_nan() => {
            return Err("NaN cannot be a key, since it is not equal to itself".to_string());
        }
        Value::Number(n) => state.write_u64((n + 0.0).to_bits()),
        Value::Str(text) => {
            charge(text.len());
            state.write(text.as_bytes());
            state.write_u8(0xff);
        }
        Value::Bool(b) => state.write_u8(u8::from(*b)),
        Value::Enum(value) => {
            let _guard = Nesting::enter().ok_or_else(|| {
                format!("cannot use values nested more than {MAX_DEPTH} levels deep as a key")
            })?;
            charge(1);
            state.write_usize(value.variant);
            for held in &value.values {
                match held {
                    Value::None => state.write_u8(2),
                    held => feed(held, state)?,
                }
            }
        }
        other => {
            return Err(format!(
                "a key must be a number, a string, a bool or an enum variant, got {}",
                other.type_name()
            ));
        }
    }
    Ok(())
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::Str(a), Value::Str(b)) => a == b,
        _ => equal(a, b) == Some(true),
    }
}

fn place(slot: u64) -> usize {
    (slot & PLACE) as usize
}

fn home(slot: u64) -> usize {
    (slot >> 32) as usize
}

impl<T> Table<T> {
    #[must_use]
    pub fn len(&self) -> usize {
        self.live
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Value, &T)> {
        self.entries.iter().flatten().map(|(key, held)| (key, held))
    }

    pub fn keys(&self) -> impl Iterator<Item = &Value> {
        self.iter().map(|(key, _)| key)
    }

    pub fn clear(&mut self) {
        *self = Table::default();
    }

    fn slot(&self, hash: u64, key: &Value) -> Result<usize, usize> {
        let mask = self.slots.len() - 1;
        let mut at = home(hash) & mask;
        loop {
            let slot = self.slots[at];
            if slot == EMPTY {
                return Err(at);
            }
            if slot & !PLACE == hash
                && let Some((held, _)) = &self.entries[place(slot)]
                && same(held, key)
            {
                return Ok(at);
            }
            at = (at + 1) & mask;
        }
    }

    pub fn get(&self, key: &Value) -> Result<Option<&T>, String> {
        let hash = hash(key)?;
        if self.live == 0 {
            return Ok(None);
        }
        let found = self.slot(hash, key).ok();
        let entry = found.and_then(|at| self.entries[place(self.slots[at])].as_ref());
        Ok(entry.map(|(_, held)| held))
    }

    pub fn has(&self, key: &Value) -> Result<bool, String> {
        Ok(self.get(key)?.is_some())
    }

    pub fn insert(&mut self, key: Value, value: T) -> Result<Option<T>, String> {
        let hash = hash(&key)?;
        if (self.entries.len() + 1) * 4 > self.slots.len() * 3 {
            self.rebuild();
        }
        match self.slot(hash, &key) {
            Ok(at) => {
                let entry = self.entries[place(self.slots[at])].as_mut();
                Ok(entry.map(|(_, held)| std::mem::replace(held, value)))
            }
            Err(at) => {
                let key = match key {
                    Value::Number(n) => Value::Number(n + 0.0),
                    key => key,
                };
                self.slots[at] = hash | self.entries.len() as u64;
                self.entries.push(Some((key, value)));
                self.live += 1;
                Ok(None)
            }
        }
    }

    pub fn remove(&mut self, key: &Value) -> Result<Option<T>, String> {
        let hash = hash(key)?;
        if self.live == 0 {
            return Ok(None);
        }
        let Ok(at) = self.slot(hash, key) else {
            return Ok(None);
        };
        let taken = self.entries[place(self.slots[at])].take();
        self.vacate(at);
        self.live -= 1;
        if self.entries.len() > 2 * self.live + 8 {
            self.rebuild();
        }
        Ok(taken.map(|(_, held)| held))
    }

    fn vacate(&mut self, mut hole: usize) {
        let mask = self.slots.len() - 1;
        let mut at = hole;
        loop {
            at = (at + 1) & mask;
            let slot = self.slots[at];
            if slot == EMPTY {
                break;
            }
            let from_home = at.wrapping_sub(home(slot)) & mask;
            if from_home >= at.wrapping_sub(hole) & mask {
                self.slots[hole] = slot;
                hole = at;
            }
        }
        self.slots[hole] = EMPTY;
    }

    #[cold]
    fn rebuild(&mut self) {
        let size = ((self.live + 1) * 2).next_power_of_two().max(8);
        let mask = size - 1;
        let moved: Option<Vec<u64>> = (self.live < self.entries.len()).then(|| {
            let mut next = 0;
            let places = self.entries.iter().map(|entry| {
                let to = next;
                next += u64::from(entry.is_some());
                to
            });
            places.collect()
        });
        if moved.is_some() {
            self.entries.retain(Option::is_some);
        }
        let old = std::mem::replace(&mut self.slots, vec![EMPTY; size]);
        for slot in old.into_iter().filter(|slot| *slot != EMPTY) {
            let mut at = home(slot) & mask;
            while self.slots[at] != EMPTY {
                at = (at + 1) & mask;
            }
            let to = moved.as_ref().map_or(slot & PLACE, |to| to[place(slot)]);
            self.slots[at] = slot & !PLACE | to;
        }
    }
}

pub static NATIVES: [Native; 13] = [
    native("map_of#", map_of),
    native("map_from#", map_from),
    native("map_get#", get),
    native("map_get_or#", get_or),
    native("map_remove#", map_remove),
    native("map_values#", values),
    native("map_entries#", entries),
    native("set_from#", set_from),
    native("set_add#", add),
    native("set_remove#", set_remove),
    native("table_has#", has),
    native("table_keys#", keys),
    native("table_clear#", clear),
];

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

pub fn map_of(args: &[Value]) -> Result<Value, String> {
    let mut map = Map::default();
    for [key, value] in args.as_chunks().0 {
        map.insert(key.clone(), value.clone())?;
    }
    charge(args.len());
    Ok(Value::map(map))
}

fn map_from(args: &[Value]) -> Result<Value, String> {
    let mut map = Map::default();
    match &args[0] {
        Value::Map(other) => map.clone_from(&other.borrow()),
        Value::Record(record) => {
            for (name, value) in record.borrow().iter() {
                map.insert(Value::str(name), value.clone())?;
            }
        }
        Value::List(pairs) => {
            for (at, pair) in pairs.borrow().iter().enumerate() {
                let found = match &pair {
                    Value::List(pair) => match &*pair.borrow().values() {
                        [key, value] => {
                            map.insert(key.clone(), value.clone())?;
                            continue;
                        }
                        items => format!("a list of {}", items.len()),
                    },
                    other => other.type_name().to_string(),
                };
                return Err(format!(
                    "Map.from needs pairs like [key, value], got {found} at index {at}"
                ));
            }
        }
        other => {
            let wanted = "a list of pairs, a record or a map";
            return Err(expected("Map.from", wanted, other.type_name()));
        }
    }
    charge(map.len());
    Ok(Value::map(map))
}

fn set_from(args: &[Value]) -> Result<Value, String> {
    let mut set = Set::default();
    match &args[0] {
        Value::Set(other) => set.clone_from(&other.borrow()),
        Value::List(items) => {
            for item in items.borrow().iter() {
                set.insert(item, ())?;
            }
        }
        other => return Err(expected("Set.from", "a list or a set", other.type_name())),
    }
    charge(set.len());
    Ok(Value::set(set))
}

fn no_map(what: &str, found: &Value) -> Result<Value, String> {
    Err(expected(what, "a map", found.type_name()))
}

fn no_set(what: &str, found: &Value) -> Result<Value, String> {
    Err(expected(what, "a set", found.type_name()))
}

fn get(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Map(map) => Ok(map.borrow().get(&args[1])?.cloned().unwrap_or(Value::None)),
        other => no_map("get", other),
    }
}

fn get_or(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Map(map) => Ok(map.borrow().get(&args[1])?.unwrap_or(&args[2]).clone()),
        other => no_map("get_or", other),
    }
}

fn map_remove(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Map(map) => Ok(map.borrow_mut().remove(&args[1])?.unwrap_or(Value::None)),
        other => no_map("remove", other),
    }
}

fn values(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Map(map) => {
            let map = map.borrow();
            charge(map.len());
            Ok(Value::list(
                map.iter().map(|(_, held)| held.clone()).collect(),
            ))
        }
        other => no_map("values", other),
    }
}

fn entries(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Map(map) => {
            let map = map.borrow();
            charge(map.len());
            let pair = |(key, held): (&Value, &Value)| Value::list(vec![key.clone(), held.clone()]);
            Ok(Value::list(map.iter().map(pair).collect()))
        }
        other => no_map("entries", other),
    }
}

fn add(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Set(set) => {
            let known = set.borrow_mut().insert(args[1].clone(), ())?;
            Ok(Value::Bool(known.is_none()))
        }
        other => no_set("add", other),
    }
}

fn set_remove(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Set(set) => Ok(Value::Bool(set.borrow_mut().remove(&args[1])?.is_some())),
        other => no_set("remove", other),
    }
}

fn has(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Map(map) => Ok(Value::Bool(map.borrow().has(&args[1])?)),
        Value::Set(set) => Ok(Value::Bool(set.borrow().has(&args[1])?)),
        other => no_map("has", other),
    }
}

#[must_use]
pub fn all_keys(value: &Value) -> Option<Value> {
    let keys: Vec<Value> = match value {
        Value::Map(map) => map.borrow().keys().cloned().collect(),
        Value::Set(set) => set.borrow().keys().cloned().collect(),
        _ => return None,
    };
    charge(keys.len());
    Some(Value::list(keys))
}

fn keys(args: &[Value]) -> Result<Value, String> {
    all_keys(&args[0]).map_or_else(|| no_map("keys", &args[0]), Ok)
}

fn clear(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Map(map) => map.borrow_mut().clear(),
        Value::Set(set) => set.borrow_mut().clear(),
        other => return no_map("clear", other),
    }
    Ok(Value::None)
}

#[cfg(test)]
mod tests;
