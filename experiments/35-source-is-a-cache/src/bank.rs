use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use khipu::interpreter::Value;
use khipu::parser::Expr;

use crate::blocks::{Signature, World};

const LEAF: u16 = u16::MAX;
pub const LARGEST_VALUE: usize = 5_000;

pub enum Leaf {
    Variable(String, usize),
    Constant(Expr, Value),
}

#[derive(Clone, Copy)]
pub struct Term {
    block: u16,
    args: [u32; 3],
    count: u8,
    pub ty: u8,
    pub size: u8,
    pub used: u16,
}

pub struct Bank {
    pub points: usize,
    pub terms: Vec<Term>,
    values: Vec<Option<Value>>,
    leaves: Vec<Leaf>,
    by: Vec<HashMap<u8, Vec<u32>>>,
    seen: HashSet<u64>,
    weight: usize,
    most: usize,
    pub built: usize,
}

fn hash_value(value: &Value, hasher: &mut DefaultHasher) {
    match value {
        Value::Number(n) => {
            0u8.hash(hasher);
            let n = if n.is_nan() { f64::NAN } else { *n + 0.0 };
            n.to_bits().hash(hasher);
        }
        Value::Bool(b) => (1u8, b).hash(hasher),
        Value::None => 2u8.hash(hasher),
        Value::Str(text) => (3u8, text.as_str()).hash(hasher),
        Value::Bytes(bytes) => (4u8, bytes.as_slice()).hash(hasher),
        Value::List(list) => {
            let list = list.borrow();
            (5u8, list.len()).hash(hasher);
            for item in list.iter() {
                hash_value(&item, hasher);
            }
        }
        Value::Record(record) => {
            for (name, value) in record.borrow().iter() {
                name.hash(hasher);
                hash_value(value, hasher);
            }
        }
        _ => 6u8.hash(hasher),
    }
}

pub fn weight(value: &Value) -> usize {
    16 + match value {
        Value::Str(text) => 48 + text.len(),
        Value::Bytes(bytes) => 48 + bytes.len(),
        Value::List(list) => {
            100 + list
                .borrow()
                .iter()
                .map(|item| weight(&item))
                .sum::<usize>()
        }
        _ => 0,
    }
}

impl Bank {
    pub fn new(points: usize, most: usize) -> Bank {
        Bank {
            points,
            terms: Vec::new(),
            values: Vec::new(),
            leaves: Vec::new(),
            by: vec![HashMap::new()],
            seen: HashSet::new(),
            weight: 0,
            most,
            built: 0,
        }
    }

    pub fn has_room(&self) -> bool {
        self.weight < self.most
    }

    pub fn values(&self, id: u32) -> &[Option<Value>] {
        let at = id as usize * self.points;
        &self.values[at..at + self.points]
    }

    pub fn sized(&self, size: usize, ty: u8) -> &[u32] {
        self.by
            .get(size)
            .and_then(|types| types.get(&ty))
            .map_or(&[], Vec::as_slice)
    }

    pub fn leaf(
        &mut self,
        leaf: Leaf,
        ty: u8,
        used: u16,
        values: Vec<Option<Value>>,
        see: &mut Seen,
    ) -> bool {
        self.leaves.push(leaf);
        let at = self.leaves.len() as u32 - 1;
        let term = Term {
            block: LEAF,
            args: [at, 0, 0],
            count: 0,
            ty,
            size: 1,
            used,
        };
        self.offer(term, values, see)
    }

    fn offer(&mut self, term: Term, values: Vec<Option<Value>>, see: &mut Seen) -> bool {
        self.built += 1;
        if values.iter().all(Option::is_none) {
            return false;
        }
        let mut hasher = DefaultHasher::new();
        (term.ty, term.used).hash(&mut hasher);
        for value in &values {
            match value {
                Some(value) => hash_value(value, &mut hasher),
                None => 9u8.hash(&mut hasher),
            }
        }
        let key = hasher.finish();
        let fresh = !self.seen.contains(&key);
        let weight = 100 + values.iter().flatten().map(weight).sum::<usize>();
        let id = self.terms.len() as u32;
        self.terms.push(term);
        self.values.extend(values);
        let stop = see(self, id, key, fresh);
        if fresh && self.has_room() {
            self.seen.insert(key);
            self.weight += weight;
            let size = term.size as usize;
            while self.by.len() <= size {
                self.by.push(HashMap::new());
            }
            self.by[size].entry(term.ty).or_default().push(id);
        } else {
            self.terms.pop();
            self.values.truncate(id as usize * self.points);
        }
        stop
    }

    pub fn grow(
        &mut self,
        world: &World,
        signatures: &[Signature],
        size: usize,
        see: &mut Seen,
    ) -> bool {
        for signature in signatures {
            let own = world.blocks[signature.block as usize].size() as usize;
            if signature.args.is_empty() {
                if size == own && self.build(world, signature, &[], see) {
                    return true;
                }
            } else if size >= own + signature.args.len()
                && self.fill(world, signature, size - own, &mut Vec::new(), see)
            {
                return true;
            }
        }
        false
    }

    fn fill(
        &mut self,
        world: &World,
        signature: &Signature,
        left: usize,
        args: &mut Vec<u32>,
        see: &mut Seen,
    ) -> bool {
        let after = signature.args.len() - args.len() - 1;
        let ty = signature.args[args.len()];
        let sizes = if after == 0 {
            left..=left
        } else {
            1..=left - after
        };
        for size in sizes {
            for at in 0..self.sized(size, ty).len() {
                args.push(self.by[size][&ty][at]);
                let stop = if after == 0 {
                    self.build(world, signature, args, see)
                } else {
                    self.fill(world, signature, left - size, args, see)
                };
                args.pop();
                if stop {
                    return true;
                }
            }
        }
        false
    }

    fn build(
        &mut self,
        world: &World,
        signature: &Signature,
        args: &[u32],
        see: &mut Seen,
    ) -> bool {
        let mut given = [const { None }; 3];
        let values = (0..self.points)
            .map(|point| {
                for (slot, id) in given.iter_mut().zip(args) {
                    *slot = self.values[*id as usize * self.points + point].clone();
                }
                world
                    .apply(signature.block, &given[..args.len()])
                    .filter(|value| weight(value) < LARGEST_VALUE)
            })
            .collect();
        let mut term = Term {
            block: signature.block,
            args: [0; 3],
            count: args.len() as u8,
            ty: signature.result,
            size: world.blocks[signature.block as usize].size(),
            used: 0,
        };
        for (at, id) in args.iter().enumerate() {
            term.args[at] = *id;
            term.size += self.terms[*id as usize].size;
            term.used |= self.terms[*id as usize].used;
        }
        self.offer(term, values, see)
    }

    pub fn eval(&self, world: &World, id: u32, scope: &[Value]) -> Option<Value> {
        let term = &self.terms[id as usize];
        if term.block == LEAF {
            return Some(match &self.leaves[term.args[0] as usize] {
                Leaf::Variable(_, at) => scope[*at].clone(),
                Leaf::Constant(_, value) => value.clone(),
            });
        }
        let mut given = [const { None }; 3];
        for (slot, id) in given.iter_mut().zip(&term.args[..term.count as usize]) {
            *slot = self.eval(world, *id, scope);
        }
        world.apply(term.block, &given[..term.count as usize])
    }

    pub fn expr(&self, world: &World, id: u32) -> Expr {
        let term = &self.terms[id as usize];
        if term.block == LEAF {
            return match &self.leaves[term.args[0] as usize] {
                Leaf::Variable(name, _) => Expr::Variable(name.clone()),
                Leaf::Constant(written, _) => written.clone(),
            };
        }
        let args = term.args[..term.count as usize]
            .iter()
            .map(|id| self.expr(world, *id))
            .collect();
        world.written(term.block, args)
    }
}

pub type Seen<'a> = dyn FnMut(&Bank, u32, u64, bool) -> bool + 'a;
