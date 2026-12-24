use std::hash::{BuildHasher, DefaultHasher, Hasher, RandomState};
use std::sync::LazyLock;

use crate::value::{MAX_DEPTH, Nesting, Value, charge, equal};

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

#[cfg(test)]
mod tests;
