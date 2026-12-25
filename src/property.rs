use std::collections::{HashMap, HashSet};

use crate::compiler::Check;
use crate::error::Error;
use crate::interpreter::Interpreter;
use crate::parser::{
    Arm, ArmBody, Block, EnumDecl, Expr, MAP_OF, Pattern, Stmt, StructDecl, Type, clause, map_of,
    unwritten_functions,
};
use crate::value::write_number;

const CALLS: usize = 1000;
const FEWEST_CALLS: usize = 100;
const ATTEMPTS: usize = 10_000;
const SLICES: usize = 20;
const SLICES_IN_ALL: u64 = 200;
const TOO_LONG: usize = 10;
const SHRINKS: usize = 1000;
const SLICES_TO_SHRINK: u64 = 100;
const PATIENCE: usize = 100;
const LARGEST_ENDLESS: f64 = 1000.0;
const DEEPEST: usize = 4;
const LARGEST_CONSTANT: f64 = 1e6;
const LONGEST_CONSTANT: usize = 40;
const LARGEST_PART: usize = 200;

const PURE: [&str; 12] = [
    "Map",
    "Set",
    MAP_OF,
    "len",
    "push",
    "range",
    "keys",
    "assert",
    "assert_eq",
    "bytes",
    "Math",
    "Json",
];

const SET_FROM: &str = "set_from#";

mod costs;

pub use costs::{Cost, Measured, check_costs};

pub enum Outcome {
    Held(usize),
    Broke { call: String, error: Error },
    Needs(String),
    Skipped(String),
    TooLong(String),
}

pub fn check_contracts(
    program: &Block,
    interpreter: &mut Interpreter,
    wants: &dyn Fn(&str) -> bool,
    tried: &mut dyn FnMut(&str, Outcome),
) {
    let world = World::of(program);
    for target in world.with_contracts(program) {
        if wants(&target.name) {
            tried(&target.name, world.try_calls(target, interpreter));
        }
    }
}

#[must_use]
pub fn checked(program: &Block) -> Vec<String> {
    let world = World::of(program);
    let unwritten = unwritten_functions(program);
    let with_contracts = world.with_contracts(program);
    let names = with_contracts.map(|target| target.name.clone());
    let costly = world
        .targets
        .iter()
        .filter(|target| target.costs().is_some());
    names
        .chain(costly.map(|target| target.name.replace('#', ".")))
        .chain(unwritten.into_iter().map(|(_, name)| name))
        .collect()
}

struct Target<'a> {
    name: String,
    owner: Option<&'a str>,
    function: &'a Expr,
    type_params: Vec<String>,
    params: &'a [String],
    types: Vec<Option<Type>>,
    body: &'a Block,
}

struct World<'a> {
    targets: Vec<Target<'a>>,
    globals: HashMap<&'a str, Vec<&'a Expr>>,
    methods: HashMap<&'a str, Vec<&'a Expr>>,
    structs: HashMap<&'a str, &'a StructDecl>,
    enums: HashMap<&'a str, &'a EnumDecl>,
    changed: HashSet<&'a str>,
    library: HashSet<String>,
}

impl<'a> World<'a> {
    fn with_contracts(&self, program: &Block) -> impl Iterator<Item = &Target<'a>> {
        let unwritten: HashSet<String> = unwritten_functions(program)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        self.targets
            .iter()
            .filter(move |target| has_contract(target.body) && !unwritten.contains(&target.name))
    }

    fn of(program: &'a Block) -> Self {
        let mut world = World {
            targets: Vec::new(),
            globals: HashMap::new(),
            methods: HashMap::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            changed: HashSet::new(),
            library: crate::api::outline(crate::stdlib::PRELUDE)
                .into_iter()
                .filter(|item| !item.text.starts_with(&format!("fn {}.", item.name)))
                .map(|item| item.name)
                .chain(
                    crate::api::BUILTINS
                        .iter()
                        .map(|(name, _)| (*name).to_string()),
                )
                .collect(),
        };
        for (_, stmt) in program {
            match stmt {
                Stmt::Let(name, _, value) => {
                    world.globals.entry(name).or_default().push(value);
                    world.target(name.clone(), None, value);
                }
                Stmt::Struct(decl) => {
                    world.structs.insert(&decl.name, decl);
                    for (method, function) in &decl.methods {
                        world.methods.entry(method).or_default().push(function);
                        let name = format!("{}.{method}", decl.name);
                        world.target(name, Some(decl), function);
                    }
                }
                Stmt::Enum(decl) => {
                    world.enums.insert(&decl.name, decl);
                }
                _ => {}
            }
        }
        for (_, stmt) in program {
            match stmt {
                Stmt::Let(_, _, value) => world.changed.extend(changes(value)),
                Stmt::Struct(decl) => {
                    for (_, function) in &decl.methods {
                        world.changed.extend(changes(function));
                    }
                }
                Stmt::Test(..) => {}
                other => visit_stmt(other, &mut |node| {
                    if let Node::Stmt(Stmt::Assign(name, _)) = node {
                        world.changed.insert(name);
                    }
                    true
                }),
            }
        }
        world
    }

    fn target(&mut self, name: String, owner: Option<&'a StructDecl>, function: &'a Expr) {
        let Expr::Function {
            type_params,
            params,
            param_types,
            body,
            ..
        } = function
        else {
            return;
        };
        let mut types = param_types.clone();
        if let (Some(owner), Some(first), Some(None)) = (owner, params.first(), types.first())
            && first == "self"
        {
            types[0] = Some(owner.whole());
        }
        let shared = owner.map_or(&[][..], |owner| &owner.type_params);
        self.targets.push(Target {
            name,
            owner: owner.map(|owner| owner.name.as_str()),
            function,
            type_params: [shared, type_params].concat(),
            params,
            types,
            body,
        });
    }

    fn typed<'t>(&self, target: &'t Target<'a>) -> Result<Vec<&'t Type>, String> {
        let mut types = Vec::new();
        for (param, ty) in target.params.iter().zip(&target.types) {
            let Some(ty) = ty else {
                return Err(format!("parameter '{param}' has no type"));
            };
            types.push(ty);
        }
        match self.effect(target.function, &mut Vec::new()) {
            Some(effect) if !target.name.contains('#') => Err(effect),
            _ => Ok(types),
        }
    }

    fn making<'t>(&'t self, target: &'t Target<'t>) -> Making<'t> {
        let mut reached = Vec::new();
        self.effect(target.function, &mut reached);
        let mut making = Making {
            world: self,
            type_params: &target.type_params,
            rng: Rng::seeded(&target.name),
            numbers: Vec::new(),
            bounds: Vec::new(),
            strings: Vec::new(),
            parts: Vec::new(),
            size: 0,
        };
        for function in reached {
            making.learn_constants(function);
        }
        making
    }

    fn try_calls(&self, target: &Target<'a>, interpreter: &mut Interpreter) -> Outcome {
        let types = match self.typed(target) {
            Ok(types) => types,
            Err(reason) => return Outcome::Skipped(reason),
        };
        let mut making = self.making(target);
        for (param, ty) in target.params.iter().zip(&types) {
            if making.value(ty, 0).is_none() {
                return Outcome::Skipped(format!("parameter '{param}' has the type {ty}"));
            }
        }

        let wanted = if types.is_empty() { 1 } else { CALLS };
        let (mut held, mut slow, mut refused) = (0, 0, false);
        let (mut most, mut stopped): (u64, Option<Vec<Expr>>) = (0, None);
        let begun = interpreter.slices();
        for attempt in 0..ATTEMPTS {
            let long = interpreter.slices() - begun > SLICES_IN_ALL;
            if held == wanted || slow == TOO_LONG || long && held >= FEWEST_CALLS {
                break;
            }
            making.size = 2 + attempt / 4;
            let Some(args) = types
                .iter()
                .map(|ty| making.value(ty, 0))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let before = interpreter.slices();
            match target.call(&args, interpreter) {
                Called::Held => {
                    held += 1;
                    most = most.max(interpreter.slices() - before);
                    if refused {
                        for (ty, arg) in types.iter().zip(&args) {
                            making.keep(ty, arg);
                        }
                    }
                }
                Called::NotAllowed => refused = true,
                Called::TooLong(_) => {
                    slow += 1;
                    if stopped.as_ref().is_none_or(|smallest| {
                        target.shown(&args).len() < target.shown(smallest).len()
                    }) {
                        stopped = Some(args);
                    }
                }
                Called::Untyped(message) => return Outcome::Skipped(message),
                Called::Broke(error) => {
                    return self.broke(target, &types, args, error, interpreter);
                }
            }
        }
        match (held, stopped) {
            (0, None) => Outcome::Skipped("no random input met its 'requires'".to_string()),
            (0, _) => Outcome::Skipped("every random call ran too long".to_string()),
            (_, None) => Outcome::Held(held),
            (_, Some(args)) => {
                let call = target.shown(&args);
                match self.stopped(target, &types, args, most, interpreter) {
                    Ok(true) if slow < TOO_LONG => Outcome::Held(held),
                    Ok(_) => Outcome::TooLong(call),
                    Err(outcome) => outcome,
                }
            }
        }
    }

    fn broke(
        &self,
        target: &Target,
        types: &[&Type],
        args: Vec<Expr>,
        mut error: Error,
        interpreter: &mut Interpreter,
    ) -> Outcome {
        if let Some(needed) = error.needs() {
            return Outcome::Needs(needed);
        }
        let args = self.shrink(types, args, |tried| {
            let found = match target.call(tried, interpreter) {
                Called::Broke(found) if found.line == error.line => found,
                _ => return false,
            };
            let same = found.needs().is_none();
            if same {
                error = found;
            }
            same
        });
        Outcome::Broke {
            call: target.shown(&args),
            error,
        }
    }

    fn stopped(
        &self,
        target: &Target,
        types: &[&Type],
        args: Vec<Expr>,
        most: u64,
        interpreter: &mut Interpreter,
    ) -> Result<bool, Outcome> {
        let last = interpreter.slices() + SLICES_TO_SHRINK;
        let mut broken = None;
        let args = self.shrink(types, args, |tried| {
            if broken.is_some() || interpreter.slices() > last {
                return false;
            }
            match target.call_within(tried, 1, interpreter) {
                Called::TooLong(_) => return true,
                Called::Broke(error) => broken = Some((tried.to_vec(), error)),
                _ => {}
            }
            false
        });
        if let Some((args, error)) = broken {
            return Err(self.broke(target, types, args, error, interpreter));
        }
        let call = target.shown(&args);
        if interpreter.slices() > last || args.iter().map(size).sum::<f64>() > LARGEST_ENDLESS {
            return Ok(false);
        }
        let enough = PATIENCE * (most as usize + 2);
        match target.call_within(&args, enough, interpreter) {
            Called::TooLong(mut error) => {
                error.message = format!(
                    "{} had not ended after {PATIENCE} times the work of any call that did",
                    target.name
                );
                Err(Outcome::Broke { call, error })
            }
            Called::Broke(error) => Err(self.broke(target, types, args, error, interpreter)),
            _ => Ok(true),
        }
    }

    fn shrink(
        &self,
        types: &[&Type],
        mut args: Vec<Expr>,
        mut still: impl FnMut(&[Expr]) -> bool,
    ) -> Vec<Expr> {
        let mut left = SHRINKS;
        'smaller: loop {
            for (index, ty) in types.iter().enumerate() {
                for simpler in self.simpler(ty, &args[index]) {
                    if left == 0 {
                        return args;
                    }
                    left -= 1;
                    let mut tried = args.clone();
                    tried[index] = simpler;
                    if still(&tried) {
                        args = tried;
                        continue 'smaller;
                    }
                }
            }
            return args;
        }
    }

    fn simpler(&self, ty: &Type, value: &Expr) -> Vec<Expr> {
        let again = |ty: &Type, value: &Expr| self.simpler(ty, value);
        match (ty.plain(), value) {
            (Type::Optional(_), Expr::None) => Vec::new(),
            (Type::Optional(inner), _) => {
                let mut found = vec![Expr::None];
                found.extend(again(inner, value));
                found
            }
            (Type::Bool, Expr::Bool(true)) => vec![Expr::Bool(false)],
            (_, Expr::Number(_) | Expr::Negate(_)) => simpler_numbers(value),
            (_, Expr::Str(text)) => simpler_strings(text),
            (Type::List(inner), Expr::List(items)) => {
                let mut found: Vec<Expr> = shorter(items).into_iter().map(Expr::List).collect();
                for (index, item) in items.iter().enumerate() {
                    for simpler in again(inner, item) {
                        let mut items = items.clone();
                        items[index] = simpler;
                        found.push(Expr::List(items));
                    }
                }
                found
            }
            (Type::Bytes, Expr::Call(bytes, values)) => {
                again(&Type::List(Box::new(Type::Number)), &values[0])
                    .into_iter()
                    .map(|values| Expr::Call(bytes.clone(), vec![values]))
                    .collect()
            }
            (Type::Set(item), Expr::Call(set, items)) => {
                again(&Type::List(item.clone()), &items[0])
                    .into_iter()
                    .map(|items| Expr::Call(set.clone(), vec![items]))
                    .collect()
            }
            (Type::Map(key, held), Expr::Call(_, entries)) => {
                let pairs: Vec<&[Expr]> = entries.chunks(2).collect();
                let mut found: Vec<Expr> = shorter(&pairs)
                    .into_iter()
                    .map(|pairs| map_of(pairs.concat()))
                    .collect();
                for (index, entry) in entries.iter().enumerate() {
                    for simpler in again(if index % 2 == 0 { key } else { held }, entry) {
                        let mut entries = entries.clone();
                        entries[index] = simpler;
                        found.extend(distinct(entries));
                    }
                }
                found
            }
            (Type::Named(name, args), Expr::StructLit(_, fields)) => {
                let Some(decl) = self.structs.get(name.as_str()) else {
                    return Vec::new();
                };
                let mut found = Vec::new();
                for (index, (_, ty)) in decl.fields.iter().enumerate() {
                    for simpler in again(&ty.filled(&decl.type_params, args), &fields[index].1) {
                        let mut fields = fields.clone();
                        fields[index].1 = simpler;
                        found.push(Expr::StructLit(name.clone(), fields));
                    }
                }
                found
            }
            (Type::Named(name, args), Expr::Call(variant, payload)) => {
                let (Some(decl), Expr::Field(_, chosen, _)) =
                    (self.enums.get(name.as_str()), &**variant)
                else {
                    return Vec::new();
                };
                let mut found: Vec<Expr> = decl
                    .variants
                    .iter()
                    .filter(|(_, payload)| payload.is_empty())
                    .map(|(variant, _)| variant_of(name, variant))
                    .collect();
                let types = decl.variants.iter().find(|(name, _)| name == chosen);
                for (index, ty) in types.iter().flat_map(|(_, types)| types).enumerate() {
                    for simpler in again(&ty.filled(&decl.type_params, args), &payload[index]) {
                        let mut payload = payload.clone();
                        payload[index] = simpler;
                        found.push(Expr::Call(variant.clone(), payload));
                    }
                }
                found
            }
            _ => Vec::new(),
        }
    }

    fn effect(&self, function: &'a Expr, seen: &mut Vec<&'a Expr>) -> Option<String> {
        if seen.iter().any(|known| std::ptr::eq(*known, function)) {
            return None;
        }
        seen.push(function);
        let bound = bound_in(function);
        let params = match function {
            Expr::Function { params, .. } => params.as_slice(),
            _ => &[],
        };
        let mut found = None;
        let mut reached: Vec<&'a Expr> = Vec::new();
        visit_expr(function, &mut |node| {
            match node {
                Node::Expr(Expr::Variable(name)) if params.contains(name) => {}
                Node::Expr(Expr::Variable(name)) => {
                    let name = name.as_str();
                    if let Some(values) = self.globals.get(name) {
                        if self.changed.contains(name) && !bound.contains(name) {
                            found.get_or_insert_with(|| {
                                format!("it uses {name}, which the program changes")
                            });
                        }
                        reached.extend(values.iter().copied());
                    } else if !(self.structs.contains_key(name)
                        || self.enums.contains_key(name)
                        || PURE.contains(&name)
                        || matches!(name, "contract#" | "show#" | "items#" | "result#" | "key#")
                        || crate::ranges::NATIVES
                            .iter()
                            .any(|native| native.name == name)
                        || bound.contains(name) && !self.library.contains(name))
                    {
                        found.get_or_insert_with(|| format!("it uses {name}"));
                    }
                }
                Node::Expr(Expr::StructLit(name, _))
                    if !self.structs.contains_key(name.as_str()) =>
                {
                    found.get_or_insert_with(|| format!("it uses {name}"));
                }
                Node::Expr(Expr::Field(_, name, _) | Expr::OptionalField(_, name, _)) => {
                    if let Some(methods) = self.methods.get(name.as_str()) {
                        reached.extend(methods.iter().copied());
                    } else if name.starts_with("random") {
                        found.get_or_insert_with(|| format!("it uses Math.{name}"));
                    }
                }
                Node::Stmt(Stmt::Assign(name, _)) if !bound.contains(name.as_str()) => {
                    found.get_or_insert_with(|| format!("it changes {name}"));
                }
                _ => {}
            }
            true
        });
        found.or_else(|| {
            reached
                .into_iter()
                .find_map(|value| self.effect(value, seen))
        })
    }
}

enum Called {
    Held,
    NotAllowed,
    TooLong(Error),
    Untyped(String),
    Broke(Error),
}

impl Target<'_> {
    fn has_self(&self) -> bool {
        self.owner.is_some() && self.params.first().is_some_and(|first| first == "self")
    }

    fn call_of(&self, args: &[Expr]) -> Expr {
        match self.owner {
            Some(owner) => {
                let method = self.name[owner.len() + 1..].to_string();
                let (target, args) = if self.has_self() {
                    (args[0].clone(), &args[1..])
                } else {
                    (Expr::Variable(owner.to_string()), args)
                };
                Expr::Call(
                    Box::new(Expr::Field(Box::new(target), method, 0)),
                    args.to_vec(),
                )
            }
            None => Expr::Call(Box::new(Expr::Variable(self.name.clone())), args.to_vec()),
        }
    }

    fn call(&self, args: &[Expr], interpreter: &mut Interpreter) -> Called {
        self.call_within(args, SLICES, interpreter)
    }

    fn call_within(&self, args: &[Expr], slices: usize, interpreter: &mut Interpreter) -> Called {
        let call = vec![(0, Stmt::Expr(self.call_of(args)))];
        match interpreter.run_with_budget(&call, slices) {
            Ok(_) => Called::Held,
            Err(error) if error.stage.is_some() => Called::Untyped(error.message),
            Err(error) if error.message == crate::interpreter::OUT_OF_TIME => {
                Called::TooLong(error)
            }
            Err(error)
                if error
                    .calls
                    .as_ref()
                    .is_none_or(|calls| calls.shown.is_empty())
                    && error.needs().is_none() =>
            {
                Called::NotAllowed
            }
            Err(error) => Called::Broke(error),
        }
    }

    fn shown(&self, args: &[Expr]) -> String {
        let shown: Vec<String> = args.iter().map(source).collect();
        if self.has_self() {
            let receiver = match &args[0] {
                Expr::StructLit(..) => format!("({})", shown[0]),
                _ => shown[0].clone(),
            };
            let method = &self.name[self.owner.map_or(0, str::len) + 1..];
            return format!("{receiver}.{method}({})", shown[1..].join(", "));
        }
        format!("{}({})", self.name, shown.join(", "))
    }
}

struct Rng(u64);

impl Rng {
    fn seeded(name: &str) -> Self {
        let seed = name.bytes().fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Rng(seed.max(1))
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % n.max(1) as u64) as usize
    }
}

struct Making<'a> {
    world: &'a World<'a>,
    type_params: &'a [String],
    rng: Rng,
    numbers: Vec<f64>,
    bounds: Vec<f64>,
    strings: Vec<String>,
    parts: Vec<(Type, Expr)>,
    size: usize,
}

impl Making<'_> {
    fn learn_constants(&mut self, function: &Expr) {
        visit_expr(function, &mut |node| {
            let node = match node {
                Node::Pattern(Pattern::Literal(value)) => Node::Expr(value),
                Node::Pattern(Pattern::Range(from, to, _)) => {
                    self.numbers.extend([*from, *to]);
                    return false;
                }
                node => node,
            };
            match node {
                Node::Expr(Expr::Call(callee, _)) if matches!(&**callee, Expr::Variable(name) if name == "contract#") =>
                {
                    return false;
                }
                Node::Stmt(Stmt::If(condition, _, otherwise))
                    if matches!(clause(otherwise.as_ref()), Some(Check::Requires)) =>
                {
                    self.learn_bounds(condition);
                }
                Node::Expr(Expr::Number(n)) if n.abs() <= LARGEST_CONSTANT => {
                    self.numbers.push(*n);
                }
                Node::Expr(Expr::Str(text)) if !text.is_empty() => {
                    self.strings.push(text.clone());
                }
                _ => {}
            }
            true
        });
    }

    fn learn_bounds(&mut self, condition: &Expr) {
        visit_expr(condition, &mut |node| {
            if let Node::Expr(Expr::Number(n)) = node
                && *n >= 2.0
            {
                self.bounds.push(*n);
            }
            true
        });
    }

    fn value(&mut self, ty: &Type, depth: usize) -> Option<Expr> {
        Some(match ty.plain() {
            Type::Number => self.number(),
            Type::Bool => Expr::Bool(self.rng.below(2) == 0),
            Type::Str => Expr::Str(self.string()),
            Type::None => Expr::None,
            Type::Bytes => {
                let size = self.rng.below(self.size.min(12));
                let values = (0..size).map(|_| number(self.rng.below(256) as f64));
                Expr::Call(
                    Box::new(Expr::Variable("bytes".to_string())),
                    vec![Expr::List(values.collect())],
                )
            }
            Type::Optional(inner) => {
                let made = self.value(inner, depth + 1);
                if self.rng.below(4) == 0 {
                    Expr::None
                } else {
                    made.or((depth >= DEEPEST).then_some(Expr::None))?
                }
            }
            Type::List(inner) => {
                self.value(inner, depth + 1)
                    .or((depth >= DEEPEST).then_some(Expr::None))?;
                let most = if depth == 0 { 6 } else { 4 };
                let items = if depth >= DEEPEST {
                    0
                } else {
                    self.rng.below(most)
                };
                Expr::List(
                    (0..items)
                        .filter_map(|_| self.part(inner).or_else(|| self.value(inner, depth + 1)))
                        .collect(),
                )
            }
            Type::Set(item) => {
                let items = self.value(&Type::List(item.clone()), depth)?;
                set_of(items)
            }
            Type::Map(key, held) => {
                let Expr::List(keys) = self.value(&Type::List(key.clone()), depth)? else {
                    return None;
                };
                let mut entries: Vec<Expr> = Vec::new();
                for key in keys {
                    let known = entries
                        .iter()
                        .step_by(2)
                        .any(|known| source(known) == source(&key));
                    if !known {
                        entries.extend([key, self.value(held, depth + 1)?]);
                    }
                }
                map_of(entries)
            }
            Type::Named(name, _) if self.type_params.contains(name) => self.number(),
            Type::Named(name, args) => {
                if depth > DEEPEST {
                    return None;
                }
                let world = self.world;
                if let Some(decl) = world.structs.get(name.as_str()) {
                    let fields = decl
                        .fields
                        .iter()
                        .map(|(field, ty)| {
                            let ty = ty.filled(&decl.type_params, args);
                            Some((field.clone(), self.value(&ty, depth + 1)?))
                        })
                        .collect::<Option<_>>()?;
                    Expr::StructLit(name.clone(), fields)
                } else {
                    let decl = world.enums.get(name.as_str())?;
                    let first = self.rng.below(decl.variants.len());
                    (0..decl.variants.len()).find_map(|step| {
                        let (variant, payload) =
                            &decl.variants[(first + step) % decl.variants.len()];
                        let made = variant_of(name, variant);
                        if payload.is_empty() {
                            return Some(made);
                        }
                        let payload = payload
                            .iter()
                            .map(|ty| self.value(&ty.filled(&decl.type_params, args), depth + 1))
                            .collect::<Option<_>>()?;
                        Some(Expr::Call(Box::new(made), payload))
                    })?
                }
            }
            _ => return None,
        })
    }

    fn keep(&mut self, ty: &Type, value: &Expr) {
        match (ty.plain(), value) {
            (Type::Optional(inner), _) => self.keep(inner, value),
            (Type::List(inner), Expr::List(items)) => {
                for item in items {
                    if source(item).len() <= LARGEST_PART {
                        self.parts.push(((**inner).clone(), item.clone()));
                    }
                }
            }
            (Type::Set(item), Expr::Call(_, items)) => {
                self.keep(&Type::List(item.clone()), &items[0]);
            }
            (Type::Map(key, _), Expr::Call(_, entries)) => {
                let keys = entries.iter().step_by(2).cloned().collect();
                self.keep(&Type::List(key.clone()), &Expr::List(keys));
            }
            (Type::Named(name, args), Expr::StructLit(_, fields)) => {
                let world = self.world;
                if let Some(decl) = world.structs.get(name.as_str()) {
                    for ((_, ty), (_, value)) in decl.fields.iter().zip(fields) {
                        self.keep(&ty.filled(&decl.type_params, args), value);
                    }
                }
            }
            _ => {}
        }
    }

    fn part(&mut self, ty: &Type) -> Option<Expr> {
        if self.parts.is_empty() || self.rng.below(2) == 0 {
            return None;
        }
        let fitting: Vec<usize> = (0..self.parts.len())
            .filter(|&at| self.parts[at].0 == *ty)
            .collect();
        let at = *fitting.get(self.rng.below(fitting.len()))?;
        Some(self.parts[at].1.clone())
    }

    fn number(&mut self) -> Expr {
        let spread = self.size.min(100);
        let around = |rng: &mut Rng, most: usize| rng.below(2 * most + 1) as f64 - most as f64;
        number(match self.rng.below(10) {
            0 | 1 if !self.numbers.is_empty() => {
                let known = self.numbers[self.rng.below(self.numbers.len())];
                known + around(&mut self.rng, 1)
            }
            2 => around(&mut self.rng, 1),
            3 => around(&mut self.rng, spread) / 4.0,
            4 | 5 if !self.bounds.is_empty() => {
                let bound = self.bounds[self.rng.below(self.bounds.len())];
                let inside = self.rng.below(bound as usize) as f64;
                let beside = bound + around(&mut self.rng, 1);
                [inside, inside, -inside, beside][self.rng.below(4)]
            }
            4 => around(&mut self.rng, 1000),
            _ => around(&mut self.rng, spread),
        })
    }

    fn string(&mut self) -> String {
        const LETTERS: [char; 12] = ['a', 'b', 'z', 'A', 'Z', '0', '7', ' ', ',', '-', 'é', '\n'];
        if self.rng.below(4) == 0
            && let Some(known) = self.known_string()
            && known.len() <= LONGEST_CONSTANT
        {
            return known;
        }
        (0..self.rng.below(self.size.min(12)))
            .map(|_| {
                let known = (self.rng.below(3) == 0).then(|| self.known_string());
                let letters: Vec<char> = known.flatten().unwrap_or_default().chars().collect();
                let letters = if letters.is_empty() {
                    &LETTERS[..]
                } else {
                    &letters
                };
                letters[self.rng.below(letters.len())]
            })
            .collect()
    }

    fn known_string(&mut self) -> Option<String> {
        let at = self.rng.below(self.strings.len());
        self.strings.get(at).cloned()
    }
}

fn number(n: f64) -> Expr {
    if n < 0.0 {
        Expr::Negate(Box::new(Expr::Number(-n)))
    } else {
        Expr::Number(n + 0.0)
    }
}

fn variant_of(name: &str, variant: &str) -> Expr {
    Expr::Field(
        Box::new(Expr::Variable(name.to_string())),
        variant.to_string(),
        0,
    )
}

fn size(value: &Expr) -> f64 {
    let mut size = 0.0;
    visit_expr(value, &mut |node| {
        size += match node {
            Node::Expr(Expr::Number(n)) => 1.0 + n,
            Node::Expr(Expr::Str(text)) => 1.0 + text.len() as f64,
            _ => 1.0,
        };
        true
    });
    size
}

fn simpler_numbers(value: &Expr) -> Vec<Expr> {
    let n = match value {
        Expr::Number(n) => *n,
        Expr::Negate(inner) => match **inner {
            Expr::Number(n) => -n,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    if n == 0.0 {
        return Vec::new();
    }
    let mut found = vec![0.0];
    if n < 0.0 {
        found.push(-n);
    }
    if n.fract() != 0.0 {
        found.push(n.trunc());
    }
    let mut step = (n / 2.0).trunc();
    while step != 0.0 {
        found.push(n - step);
        step = (step / 2.0).trunc();
    }
    if n.abs() > 1.0 {
        found.push(n - n.signum());
    }
    found.into_iter().map(number).collect()
}

fn simpler_strings(text: &str) -> Vec<Expr> {
    let letters: Vec<char> = text.chars().collect();
    let mut found = shorter(&letters);
    for (index, letter) in letters.iter().enumerate() {
        if *letter != 'a' {
            let mut letters = letters.clone();
            letters[index] = 'a';
            found.push(letters);
        }
    }
    found
        .into_iter()
        .map(|letters| Expr::Str(letters.into_iter().collect()))
        .collect()
}

fn shorter<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
    let mut found = Vec::new();
    if items.is_empty() {
        return found;
    }
    found.push(Vec::new());
    if items.len() > 2 {
        let (first, second) = items.split_at(items.len() / 2);
        found.push(first.to_vec());
        found.push(second.to_vec());
    }
    if items.len() > 1 {
        for index in 0..items.len() {
            let mut fewer = items.to_vec();
            fewer.remove(index);
            found.push(fewer);
        }
    }
    found
}

fn set_of(items: Expr) -> Expr {
    Expr::Call(Box::new(Expr::Variable(SET_FROM.to_string())), vec![items])
}

fn distinct(entries: Vec<Expr>) -> Option<Expr> {
    let keys: HashSet<String> = entries.iter().step_by(2).map(source).collect();
    (keys.len() * 2 == entries.len()).then(|| map_of(entries))
}

fn source(value: &Expr) -> String {
    let list = |items: &[Expr]| items.iter().map(source).collect::<Vec<_>>().join(", ");
    match value {
        Expr::Number(n) => {
            let mut out = String::new();
            let _ = write_number(&mut out, *n);
            out
        }
        Expr::Negate(inner) => format!("-{}", source(inner)),
        Expr::Bool(b) => b.to_string(),
        Expr::Str(text) => {
            let text = text
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
                .replace('\t', "\\t")
                .replace("${", "\\${");
            format!("\"{text}\"")
        }
        Expr::List(items) => format!("[{}]", list(items)),
        Expr::StructLit(name, fields) if fields.is_empty() => format!("{name} {{}}"),
        Expr::StructLit(name, fields) => {
            let fields: Vec<String> = fields
                .iter()
                .map(|(field, value)| format!("{field}: {}", source(value)))
                .collect();
            format!("{name} {{ {} }}", fields.join(", "))
        }
        Expr::Variable(name) => name.clone(),
        Expr::Field(target, name, _) => format!("{}.{name}", source(target)),
        Expr::Call(callee, args) => match &**callee {
            Expr::Variable(name) if name == MAP_OF && args.is_empty() => "[:]".to_string(),
            Expr::Variable(name) if name == MAP_OF => {
                let entry = |[key, held]: &[Expr; 2]| format!("{}: {}", source(key), source(held));
                let entries: Vec<String> = args.as_chunks().0.iter().map(entry).collect();
                format!("[{}]", entries.join(", "))
            }
            Expr::Variable(name) if name == SET_FROM => format!("Set.from({})", list(args)),
            callee => format!("{}({})", source(callee), list(args)),
        },
        _ => "none".to_string(),
    }
}

pub(crate) enum Node<'a> {
    Expr(&'a Expr),
    Stmt(&'a Stmt),
    Pattern(&'a Pattern),
}

fn has_contract(body: &Block) -> bool {
    let mut found = false;
    visit_block(body, &mut |node| {
        found |= matches!(node, Node::Expr(Expr::Variable(name)) if name == "contract#");
        !matches!(node, Node::Expr(Expr::Function { .. }))
    });
    found
}

fn bound_in(function: &Expr) -> HashSet<&str> {
    let mut bound = HashSet::new();
    visit_expr(function, &mut |node| {
        bind(node, &mut bound);
        true
    });
    bound
}

fn changes(function: &Expr) -> HashSet<&str> {
    let bound = bound_in(function);
    let mut changed = HashSet::new();
    visit_expr(function, &mut |node| {
        if let Node::Stmt(Stmt::Assign(name, _)) = node
            && !bound.contains(name.as_str())
        {
            changed.insert(name.as_str());
        }
        true
    });
    changed
}

pub(crate) fn bind<'a>(node: Node<'a>, bound: &mut HashSet<&'a str>) {
    match node {
        Node::Expr(Expr::Function { params, .. }) => {
            bound.extend(params.iter().map(String::as_str));
        }
        Node::Stmt(Stmt::Let(name, ..) | Stmt::For(name, ..))
        | Node::Pattern(Pattern::Bind(name)) => {
            bound.insert(name);
        }
        _ => {}
    }
}

pub(crate) fn visit_block<'a>(block: &'a Block, see: &mut dyn FnMut(Node<'a>) -> bool) {
    for (_, stmt) in block {
        visit_stmt(stmt, see);
    }
}

fn visit_stmt<'a>(stmt: &'a Stmt, see: &mut dyn FnMut(Node<'a>) -> bool) {
    if see(Node::Stmt(stmt)) {
        match stmt {
            Stmt::Let(_, _, value) | Stmt::Assign(_, value) | Stmt::Expr(value) => {
                visit_expr(value, see);
            }
            Stmt::SetIndex(a, b, c) => {
                visit_expr(a, see);
                visit_expr(b, see);
                visit_expr(c, see);
            }
            Stmt::SetField(a, _, b, _) => {
                visit_expr(a, see);
                visit_expr(b, see);
            }
            Stmt::If(condition, then, otherwise) => {
                visit_expr(condition, see);
                visit_block(then, see);
                if let Some(otherwise) = otherwise {
                    visit_block(otherwise, see);
                }
            }
            Stmt::While(value, body) | Stmt::For(_, value, body) => {
                visit_expr(value, see);
                visit_block(body, see);
            }
            Stmt::Return(value) => {
                if let Some(value) = value {
                    visit_expr(value, see);
                }
            }
            Stmt::Struct(decl) => {
                for (_, function) in &decl.methods {
                    visit_expr(function, see);
                }
            }
            Stmt::Test(_, body) => visit_block(body, see),
            Stmt::Break | Stmt::Continue | Stmt::Import(..) | Stmt::Enum(_) => {}
        }
    }
}

fn visit_pattern<'a>(pattern: &'a Pattern, see: &mut dyn FnMut(Node<'a>) -> bool) {
    if see(Node::Pattern(pattern)) {
        for part in pattern.parts() {
            visit_pattern(part, see);
        }
    }
}

pub(crate) fn visit_expr<'a>(expr: &'a Expr, see: &mut dyn FnMut(Node<'a>) -> bool) {
    if !see(Node::Expr(expr)) {
        return;
    }
    match expr {
        Expr::Template(items) | Expr::List(items) => {
            for item in items {
                visit_expr(item, see);
            }
        }
        Expr::Index(a, b) | Expr::Binary(a, _, b) => {
            visit_expr(a, see);
            visit_expr(b, see);
        }
        Expr::Record(fields) | Expr::StructLit(_, fields) => {
            for (_, value) in fields {
                visit_expr(value, see);
            }
        }
        Expr::Field(inner, ..)
        | Expr::OptionalField(inner, ..)
        | Expr::Negate(inner)
        | Expr::Not(inner)
        | Expr::Named(_, inner)
        | Expr::Line(_, inner) => visit_expr(inner, see),
        Expr::Function { body, .. } => visit_block(body, see),
        Expr::Call(callee, args) => {
            visit_expr(callee, see);
            for arg in args {
                visit_expr(arg, see);
            }
        }
        Expr::Match(value, arms) => {
            visit_expr(value, see);
            for Arm {
                pattern,
                guard,
                body,
                ..
            } in arms
            {
                visit_pattern(pattern, see);
                if let Some(guard) = guard {
                    visit_expr(guard, see);
                }
                match body {
                    ArmBody::Expr(value) => visit_expr(value, see),
                    ArmBody::Block(body) => visit_block(body, see),
                }
            }
        }
        Expr::Number(_)
        | Expr::Bool(_)
        | Expr::Str(_)
        | Expr::None
        | Expr::Hole(..)
        | Expr::Variable(_) => {}
    }
}

#[cfg(test)]
mod tests;
