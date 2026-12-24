use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use khipu::interpreter::{Interpreter, Value};
use khipu::parser::{Expr, Type};

use crate::bank::{Bank, LARGEST_VALUE, Leaf, weight};
use crate::blocks::{World, items};
use crate::case::{Case, Known, agree, answer};
use crate::show;

const BYTES_KEPT: usize = 200_000_000;
const BYTES_KEPT_INSIDE: usize = 50_000_000;
const FRESH_START: usize = 20_000;
const LOOPS_WAIT: usize = 2;
const DEEPEST_INSIDE: usize = 5;
const PROBES: usize = 16;
const LONGEST: usize = 1000;
const SAME_MASK: u8 = 3;
const LARGEST: usize = 12;

pub struct Outcome {
    pub body: Option<String>,
    pub shape: &'static str,
    pub size: usize,
    pub tried: usize,
    pub kept: usize,
    pub time: Duration,
}

struct Arm {
    id: u32,
    size: usize,
    used: u16,
    mask: u64,
}

struct Finder<'a> {
    case: &'a Case,
    world: &'a World,
    answers: &'a [&'a Known],
    wanted: &'a mut dyn FnMut(&str) -> bool,
    interpreter: Interpreter,
    all: u16,
    full: u64,
    retry: HashSet<u64>,
    arms: Vec<Arm>,
    conditions: Vec<Arm>,
    masks: HashMap<(bool, u64, u16), u8>,
    found: Option<String>,
    more: usize,
    ends: Instant,
    ticks: u32,
    checked: usize,
}

impl Finder<'_> {
    fn late(&mut self) -> bool {
        self.ticks = self.ticks.wrapping_add(1);
        self.ticks.is_multiple_of(128) && Instant::now() > self.ends
    }

    fn passes(&mut self, body: String) -> bool {
        self.checked += 1;
        if self.checked.is_multiple_of(FRESH_START) {
            self.interpreter = Interpreter::new();
        }
        let good = self.case.passes(&body, &mut self.interpreter)
            && self
                .answers
                .iter()
                .all(|known| agree(&answer(&known.call, &mut self.interpreter), &known.answer))
            && (self.wanted)(&body);
        if good {
            self.found = Some(body);
        }
        good
    }

    fn see(&mut self, bank: &Bank, id: u32, key: u64, fresh: bool) -> bool {
        if self.late() {
            return true;
        }
        if !fresh && !self.retry.contains(&key) {
            return false;
        }
        let term = bank.terms[id as usize];
        let values = bank.values(id);
        let keeps = fresh && bank.has_room();
        if keeps
            && self.world.types[term.ty as usize] == Type::Bool
            && values.iter().all(Option::is_some)
        {
            let mask = bits(
                values
                    .iter()
                    .map(|value| matches!(value, Some(Value::Bool(true)))),
            );
            if mask != 0 && mask != self.full {
                self.keep(
                    true,
                    Arm {
                        id,
                        size: term.size as usize,
                        used: term.used,
                        mask,
                    },
                );
            }
        }
        if !self.world.fits(term.ty, &self.case.returns) {
            return false;
        }
        let mask = bits(values.iter().enumerate().map(|(at, value)| {
            value
                .as_ref()
                .is_some_and(|value| self.world.accepts(at, value))
        }));
        if mask == self.full && term.used == self.all {
            if self.passes(returned(&bank.expr(self.world, id))) {
                return true;
            }
            self.retry.insert(key);
        }
        if keeps && mask != 0 {
            self.keep(
                false,
                Arm {
                    id,
                    size: term.size as usize,
                    used: term.used,
                    mask,
                },
            );
        }
        false
    }

    fn keep(&mut self, condition: bool, arm: Arm) {
        let count = self
            .masks
            .entry((condition, arm.mask, arm.used))
            .or_default();
        if *count < SAME_MASK {
            *count += 1;
            if condition {
                &mut self.conditions
            } else {
                &mut self.arms
            }
            .push(arm);
        }
    }

    fn choices(&mut self, bank: &Bank, size: usize) -> bool {
        let conditions = std::mem::take(&mut self.conditions);
        let arms = std::mem::take(&mut self.arms);
        let mut stop = false;
        'all: for c in conditions.iter().filter(|c| c.size + 3 <= size) {
            for a in arms.iter().filter(|a| c.mask & !a.mask == 0) {
                if self.late() {
                    stop = true;
                    break 'all;
                }
                for b in &arms {
                    if c.size + a.size + b.size + 1 != size
                        || !c.mask & self.full & !b.mask != 0
                        || c.used | a.used | b.used != self.all
                    {
                        continue;
                    }
                    self.more += 1;
                    let text = |arm: &Arm| show::expr(&bank.expr(self.world, arm.id), 1);
                    let body = format!(
                        "{{\n    if {} {{\n        return {}\n    }}\n    return {}\n}}",
                        text(c),
                        text(a),
                        text(b)
                    );
                    if self.passes(body) {
                        stop = true;
                        break 'all;
                    }
                }
            }
        }
        self.conditions = conditions;
        self.arms = arms;
        stop
    }
}

fn bits(each: impl Iterator<Item = bool>) -> u64 {
    each.enumerate()
        .fold(0, |mask, (at, on)| mask | u64::from(on) << at)
}

fn returned(value: &Expr) -> String {
    format!("{{\n    return {}\n}}", show::expr(value, 1))
}

fn constants(world: &World) -> Vec<(Expr, Value, u8)> {
    let mut found = Vec::new();
    for n in [0.0, 1.0, 2.0] {
        found.push((Expr::Number(n), Value::Number(n), Type::Number));
    }
    for text in ["", " "] {
        found.push((Expr::Str(text.to_string()), Value::str(text), Type::Str));
    }
    for b in [true, false] {
        found.push((Expr::Bool(b), Value::Bool(b), Type::Bool));
    }
    found.push((Expr::None, Value::None, Type::None));
    for ty in &world.types {
        if matches!(ty, Type::List(_)) {
            found.push((Expr::List(Vec::new()), Value::list(Vec::new()), ty.clone()));
        }
    }
    found
        .into_iter()
        .map(|(written, value, ty)| (written, value, world.type_of(&ty).unwrap()))
        .collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Find,
    Push,
    Fold,
}

struct Loops {
    inside: HashMap<u8, (Bank, usize)>,
}

struct Around<'a> {
    list: String,
    items: &'a [Vec<Value>],
    used: u16,
    item: u8,
}

impl Loops {
    fn bank<'a>(
        &'a mut self,
        finder: &mut Finder,
        base: &Bank,
        around: &Around,
        size: usize,
    ) -> &'a Bank {
        let world = finder.world;
        let (bank, grown) = self.inside.entry(around.item).or_insert_with(|| {
            let params = finder.case.params.len();
            let outs: Vec<Vec<Value>> = (0..base.points)
                .map(|point| {
                    let ids = (0..base.terms.len() as u32)
                        .filter(|id| world.fits(base.terms[*id as usize].ty, &finder.case.returns));
                    let mut keys = HashSet::new();
                    ids.filter_map(|id| base.values(id)[point].clone())
                        .filter(|value| keys.insert(format!("{value:?}")))
                        .take(5)
                        .collect()
                })
                .collect();
            let mut scopes: Vec<Vec<Value>> = Vec::new();
            for at in 0..PROBES * 4 {
                let point = at % base.points;
                let (items, outs) = (&around.items[point], &outs[point]);
                if scopes.len() == PROBES || items.is_empty() || outs.is_empty() {
                    continue;
                }
                let round = at / base.points;
                let mut scope = world.points[point].args.clone();
                scope.push(items[(round + point) % items.len()].clone());
                scope.push(outs[(round + round / items.len() + point) % outs.len()].clone());
                scopes.push(scope);
            }
            let mut bank = Bank::new(scopes.len(), BYTES_KEPT_INSIDE);
            let mut variables: Vec<(String, u8)> = finder
                .case
                .params
                .iter()
                .map(|(name, ty)| (name.clone(), world.type_of(ty).unwrap()))
                .collect();
            variables.push(("each".to_string(), around.item));
            variables.push((
                "out".to_string(),
                world.type_of(&finder.case.returns).unwrap(),
            ));
            let mut ignore = |_: &Bank, _: u32, _: u64, _: bool| false;
            for (at, (name, ty)) in variables.into_iter().enumerate() {
                let values = scopes.iter().map(|scope| Some(scope[at].clone())).collect();
                bank.leaf(Leaf::Variable(name, at), ty, 1 << at, values, &mut ignore);
            }
            for (written, value, ty) in constants(world) {
                let values = vec![Some(value.clone()); scopes.len()];
                bank.leaf(Leaf::Constant(written, value), ty, 0, values, &mut ignore);
            }
            bank.grow(world, &world.inner, 1, &mut ignore);
            debug_assert_eq!(params + 2, scopes.first().map_or(params + 2, Vec::len));
            (bank, 1)
        });
        while *grown < size.min(DEEPEST_INSIDE) {
            *grown += 1;
            let before = bank.built;
            if bank.grow(world, &world.inner, *grown, &mut |_, _, _, _| finder.late()) {
                break;
            }
            finder.more += bank.built - before;
        }
        bank
    }

    fn all(&mut self, finder: &mut Finder, base: &Bank, level: usize) -> bool {
        let world = finder.world;
        if !world.loops || finder.case.returns == Type::Any || world.points.is_empty() {
            return false;
        }
        let number = world.type_of(&Type::Number).unwrap();
        for id in 0..base.terms.len() as u32 {
            let term = base.terms[id as usize];
            if term.size as usize > level + 1 {
                break;
            }
            let written = || show::expr(&base.expr(world, id), 1);
            let values: Option<Vec<&Value>> = base.values(id).iter().map(Option::as_ref).collect();
            let Some(values) = values else { continue };
            let around = match &world.types[term.ty as usize] {
                Type::List(inner) => {
                    let lists: Vec<Vec<Value>> = values.iter().map(|value| items(value)).collect();
                    Some((written(), lists, term.size as usize, world.type_of(inner)))
                }
                Type::Number if term.size as usize <= level => {
                    let whole = |value: &&Value| matches!(value, Value::Number(n) if n.fract() == 0.0 && n.abs() < LONGEST as f64);
                    values.iter().all(whole).then(|| {
                        let lists = values
                            .iter()
                            .map(|value| match value {
                                Value::Number(n) => {
                                    (0..*n as i64).map(|n| Value::Number(n as f64)).collect()
                                }
                                _ => unreachable!(),
                            })
                            .collect();
                        (
                            format!("range({})", written()),
                            lists,
                            term.size as usize + 1,
                            Some(number),
                        )
                    })
                }
                _ => None,
            };
            let Some((list, lists, size, Some(item))) = around else {
                continue;
            };
            if lists.iter().all(Vec::is_empty) {
                continue;
            }
            let around = Around {
                list,
                items: &lists,
                used: term.used,
                item,
            };
            if self.over(finder, base, &around, level + 1 - size) {
                return true;
            }
        }
        false
    }

    fn over(&mut self, finder: &mut Finder, base: &Bank, around: &Around, level: usize) -> bool {
        let world = finder.world;
        let bank = self.bank(finder, base, around, level + 1);
        let params = finder.case.params.len();
        let (each, out) = (1u16 << params, 1u16 << (params + 1));
        let returns = &finder.case.returns;
        let truth = world.type_of(&Type::Bool).unwrap();
        for shape in [Shape::Find, Shape::Push, Shape::Fold] {
            let item = match (shape, returns) {
                (Shape::Push, Type::List(inner)) => &**inner,
                (Shape::Push, _) => continue,
                _ => returns,
            };
            for condition in 0..=level {
                if condition == 0 && shape == Shape::Find {
                    continue;
                }
                for first in 1..=level + 1 - condition {
                    if shape == Shape::Push && first > 1 {
                        break;
                    }
                    let last = level + 2 - condition - first;
                    let conditions: Vec<Option<u32>> = if condition == 0 {
                        vec![None]
                    } else {
                        bank.sized(condition, truth)
                            .iter()
                            .copied()
                            .map(Some)
                            .collect()
                    };
                    let steps: Vec<u32> = (0..world.types.len() as u8)
                        .filter(|ty| world.fits(*ty, item))
                        .flat_map(|ty| bank.sized(last, ty).iter().copied())
                        .collect();
                    let firsts: Vec<Option<u32>> = if shape == Shape::Push {
                        vec![None]
                    } else {
                        (0..world.types.len() as u8)
                            .filter(|ty| world.fits(*ty, returns))
                            .flat_map(|ty| base.sized(first, ty).iter().copied())
                            .filter(|id| base.values(*id).iter().all(Option::is_some))
                            .map(Some)
                            .collect()
                    };
                    for first in &firsts {
                        for condition in &conditions {
                            let asks = condition.map_or(0, |id| bank.terms[id as usize].used);
                            if condition.is_some() && asks & (each | out) == 0 {
                                continue;
                            }
                            for step in &steps {
                                let uses = bank.terms[*step as usize].used;
                                let start = first.map_or(0, |id| base.terms[id as usize].used);
                                let every = around.used | asks | uses | start;
                                if every & finder.all != finder.all
                                    || (asks | uses) & each == 0 && shape != Shape::Fold
                                    || shape == Shape::Find && (asks | uses) & out != 0
                                    || shape == Shape::Fold && uses & (each | out) == 0
                                {
                                    continue;
                                }
                                if finder.late() {
                                    return true;
                                }
                                finder.more += 1;
                                let parts = Parts {
                                    shape,
                                    first: *first,
                                    condition: *condition,
                                    step: *step,
                                };
                                if parts.fits(world, base, bank, around)
                                    && finder
                                        .passes(parts.written(world, base, bank, around, returns))
                                {
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
        }
        false
    }
}

struct Parts {
    shape: Shape,
    first: Option<u32>,
    condition: Option<u32>,
    step: u32,
}

impl Parts {
    fn fits(&self, world: &World, base: &Bank, bank: &Bank, around: &Around) -> bool {
        (0..world.points.len()).all(|point| {
            self.run(world, base, bank, &around.items[point], point)
                .is_some_and(|result| world.accepts(point, &result))
        })
    }

    fn run(
        &self,
        world: &World,
        base: &Bank,
        bank: &Bank,
        items: &[Value],
        point: usize,
    ) -> Option<Value> {
        let mut scope = world.points[point].args.clone();
        let each = scope.len();
        let start = match self.first {
            Some(id) => base.values(id)[point].clone()?,
            None => Value::list(Vec::new()),
        };
        scope.push(Value::None);
        scope.push(start);
        for item in items.iter().take(LONGEST) {
            scope[each] = item.clone();
            if let Some(condition) = self.condition {
                match bank.eval(world, condition, &scope)? {
                    Value::Bool(true) => {}
                    Value::Bool(false) => continue,
                    _ => return None,
                }
            }
            let value = bank.eval(world, self.step, &scope)?;
            if weight(&value) > LARGEST_VALUE {
                return None;
            }
            match self.shape {
                Shape::Find => return Some(value),
                Shape::Fold => scope[each + 1] = value,
                Shape::Push => match &scope[each + 1] {
                    Value::List(list) => list.borrow_mut().push(value),
                    _ => return None,
                },
            }
        }
        scope.pop()
    }

    fn written(
        &self,
        world: &World,
        base: &Bank,
        bank: &Bank,
        around: &Around,
        returns: &Type,
    ) -> String {
        let step = show::expr(&bank.expr(world, self.step), 2);
        let line = match self.shape {
            Shape::Find => format!("return {step}"),
            Shape::Push => format!("out.push({step})"),
            Shape::Fold => format!("out = {step}"),
        };
        let line = match self.condition {
            Some(condition) => {
                let condition = show::expr(&bank.expr(world, condition), 2);
                format!("        if {condition} {{\n            {line}\n        }}\n")
            }
            None => format!("        {line}\n"),
        };
        let first = self
            .first
            .map_or("[]".to_string(), |id| show::expr(&base.expr(world, id), 1));
        let head = if self.shape == Shape::Find {
            String::new()
        } else {
            format!("    let out: {returns} = {first}\n")
        };
        let end = if self.shape == Shape::Find {
            first
        } else {
            "out".to_string()
        };
        format!(
            "{{\n{head}    for each in {} {{\n{line}    }}\n    return {end}\n}}",
            around.list
        )
    }
}

pub fn search(
    case: &Case,
    world: &World,
    answers: &[&Known],
    wanted: &mut dyn FnMut(&str) -> bool,
    started: Instant,
    budget: Duration,
) -> Outcome {
    let count = world.points.len();
    let mut finder = Finder {
        case,
        world,
        answers,
        wanted,
        interpreter: Interpreter::new(),
        all: (1 << case.params.len()) - 1,
        full: if count == 64 {
            u64::MAX
        } else {
            (1 << count) - 1
        },
        retry: HashSet::new(),
        arms: Vec::new(),
        conditions: Vec::new(),
        masks: HashMap::new(),
        found: None,
        more: 0,
        ends: started + budget,
        ticks: 0,
        checked: 0,
    };
    let mut base = Bank::new(count, BYTES_KEPT);
    let mut loops = Loops {
        inside: HashMap::new(),
    };
    let mut shape = "none";
    let mut size = 1;
    while count > 0 && size <= LARGEST {
        let mut see =
            |bank: &Bank, id: u32, key: u64, fresh: bool| finder.see(bank, id, key, fresh);
        let mut stop = false;
        if size == 1 {
            for (at, (name, ty)) in case.params.iter().enumerate() {
                let values = world
                    .points
                    .iter()
                    .map(|point| Some(point.args[at].clone()))
                    .collect();
                let leaf = Leaf::Variable(name.clone(), at);
                stop =
                    stop || base.leaf(leaf, world.type_of(ty).unwrap(), 1 << at, values, &mut see);
            }
            for (written, value, ty) in constants(world) {
                let values = vec![Some(value.clone()); count];
                stop = stop || base.leaf(Leaf::Constant(written, value), ty, 0, values, &mut see);
            }
        }
        shape = "expression";
        if stop || base.grow(world, &world.signatures, size, &mut see) {
            break;
        }
        shape = "if";
        if finder.choices(&base, size) {
            break;
        }
        shape = "loop";
        if size >= LOOPS_WAIT && loops.all(&mut finder, &base, size - LOOPS_WAIT) {
            break;
        }
        size += 1;
    }
    Outcome {
        shape: if finder.found.is_some() { shape } else { "" },
        body: finder.found,
        size,
        tried: base.built + finder.more,
        kept: base.terms.len(),
        time: started.elapsed(),
    }
}
