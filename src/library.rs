use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{LazyLock, OnceLock};

use crate::compiler::{self, compile_script, mark_builtin};
use crate::error::Error;
use crate::lexer::lex_prelude;
use crate::parser::{Block, Expr, Import, Parser, Pattern, Stmt, Type};
use crate::property::{Node, visit_block};
use crate::stdlib::PRELUDE;
use crate::value::{Closure, GlobalStore, Globals, Native, Value};
use crate::vm::Vm;

const KINDS: [&str; 8] = [
    "list", "string", "number", "bool", "bytes", "channel", "map", "set",
];

struct Item {
    name: &'static str,
    line: usize,
    text: &'static str,
    parsed: OnceLock<(Block, Vec<usize>)>,
}

struct Items {
    list: Vec<Item>,
    called: HashMap<&'static str, Vec<usize>>,
}

static ITEMS: LazyLock<Items> = LazyLock::new(Items::split);

fn short(name: &str) -> &str {
    name.split_once('#').map_or(name, |(_, method)| method)
}

pub fn broken(error: Error) -> ! {
    panic!(
        "the built-in library failed on line {}: {}",
        error.line, error.message
    )
}

impl Items {
    fn split() -> Self {
        let mut starts = Vec::new();
        let mut at = 0;
        for (line, text) in PRELUDE.split_inclusive('\n').enumerate() {
            if let Some(rest) = text
                .strip_prefix("fn ")
                .or_else(|| text.strip_prefix("struct "))
            {
                let end = rest.find(['(', '<', ' ']).unwrap_or(rest.len());
                starts.push((at, line, &rest[..end]));
            }
            at += text.len();
        }
        let mut called: HashMap<_, Vec<usize>> = HashMap::new();
        let mut list = Vec::with_capacity(starts.len());
        for (index, &(start, line, name)) in starts.iter().enumerate() {
            let end = starts.get(index + 1).map_or(PRELUDE.len(), |next| next.0);
            called.entry(short(name)).or_default().push(index);
            list.push(Item {
                name,
                line,
                text: &PRELUDE[start..end],
                parsed: OnceLock::new(),
            });
        }
        Items { list, called }
    }

    fn called(&self, name: &str) -> &[usize] {
        self.called.get(short(name)).map_or(&[], Vec::as_slice)
    }

    fn parsed(&self, index: usize) -> &(Block, Vec<usize>) {
        let item = &self.list[index];
        item.parsed.get_or_init(|| {
            let short_examples: Vec<&str> = item
                .text
                .lines()
                .map(|line| match line.trim_start().strip_prefix("example ") {
                    Some(_) => "example true",
                    None => line,
                })
                .collect();
            let block: Block = lex_prelude(&short_examples.join("\n"))
                .map(|mut tokens| {
                    for (_, line) in &mut tokens {
                        *line += item.line;
                    }
                    tokens
                })
                .and_then(|tokens| Parser::new(tokens).parse_program())
                .unwrap_or_else(|error| broken(error))
                .into_iter()
                .filter(|(_, stmt)| !matches!(stmt, Stmt::Test(..)))
                .collect();
            let mut needs = Vec::new();
            mentions(&block, &mut |name| needs.extend(self.called(name)));
            (block, needs)
        })
    }

    fn gather(&self, mut wanted: Vec<usize>, mut fresh: impl FnMut(usize) -> bool) -> Block {
        let mut found = Vec::new();
        while let Some(index) = wanted.pop() {
            if fresh(index) {
                wanted.extend(&self.parsed(index).1);
                found.push(index);
            }
        }
        found.sort_unstable();
        found
            .into_iter()
            .flat_map(|index| self.parsed(index).0.iter().cloned())
            .collect()
    }
}

#[derive(Default)]
pub struct Loaded(HashSet<usize>);

impl Loaded {
    pub fn needed(&mut self, program: &Block) -> Block {
        let mut wanted = Vec::new();
        if mentions(program, &mut |name| wanted.extend(ITEMS.called(name))) {
            return self.rest();
        }
        ITEMS.gather(wanted, |index| self.0.insert(index))
    }

    pub fn rest(&mut self) -> Block {
        let all = (0..ITEMS.list.len()).collect();
        ITEMS.gather(all, |index| self.0.insert(index))
    }
}

#[must_use]
pub fn declares(name: &str) -> bool {
    let mut items = ITEMS.called(name).iter();
    items.any(|&index| ITEMS.list[index].name == name)
        || natives().any(|native| native.name == name)
}

#[must_use]
pub fn slot(names: &[String], name: &str, for_library: bool) -> Option<usize> {
    let kept = |known: &String| known.strip_prefix('#') == Some(name);
    for_library
        .then(|| names.iter().position(kept))
        .flatten()
        .or_else(|| names.iter().position(|known| known == name))
}

pub fn natives() -> impl Iterator<Item = &'static Native> {
    crate::value::NATIVES
        .iter()
        .chain(&crate::stdlib::NATIVES)
        .chain(&crate::ranges::NATIVES)
        .chain(&crate::map::NATIVES)
        .chain(&crate::arguments::NATIVES)
        .chain(&crate::http::NATIVES)
        .chain(&crate::db::NATIVES)
        .chain(&crate::log::NATIVES)
        .chain(&crate::metrics::NATIVES)
        .chain(&crate::cookie::NATIVES)
        .chain(&crate::session::NATIVES)
        .chain(&crate::auth::NATIVES)
        .chain(&crate::jwt::NATIVES)
        .chain(&crate::limit::NATIVES)
        .chain(&crate::net::NATIVES)
        .chain(&crate::mail::NATIVES)
        .chain(crate::process::NATIVES)
        .chain(crate::files::NATIVES)
        .chain(&crate::encoding::NATIVES)
        .chain(&crate::digest::NATIVES)
        .chain(&crate::csv::NATIVES)
        .chain(&crate::regex::NATIVES)
        .chain(&crate::time::NATIVES)
        .chain(crate::lists::NATIVES)
        .chain(crate::text::NATIVES)
        .chain(crate::number::NATIVES)
        .chain(crate::records::NATIVES)
        .chain(crate::bigint::NATIVES)
        .chain(crate::decimal::NATIVES)
}

fn mentions(program: &Block, see: &mut dyn FnMut(&str)) -> bool {
    let mut hole = false;
    visit_block(program, &mut |node| {
        match node {
            Node::Stmt(stmt) => match stmt {
                Stmt::Let(name, ty, _) => {
                    see(name);
                    types(ty.iter(), see);
                }
                Stmt::Assign(name, _) | Stmt::For(name, ..) => see(name),
                Stmt::Import(_, Import::Module(name)) => see(name),
                Stmt::Import(_, Import::Names(names)) => names.iter().for_each(|name| see(name)),
                Stmt::Struct(decl) => {
                    see(&decl.name);
                    types(decl.fields.iter().map(|(_, ty)| ty), see);
                }
                Stmt::Enum(decl) => {
                    see(&decl.name);
                    types(decl.variants.iter().flat_map(|(_, payload)| payload), see);
                }
                Stmt::SetIndex(..)
                | Stmt::SetField(..)
                | Stmt::If(..)
                | Stmt::While(..)
                | Stmt::Break
                | Stmt::Continue
                | Stmt::Return(_)
                | Stmt::Test(..)
                | Stmt::Expr(_) => {}
            },
            Node::Expr(expr) => match expr {
                Expr::Variable(name)
                | Expr::StructLit(name, _)
                | Expr::Field(_, name, _)
                | Expr::OptionalField(_, name, _) => see(name),
                Expr::Function {
                    param_types,
                    returns,
                    ..
                } => types(param_types.iter().flatten().chain(returns), see),
                Expr::Hole(..) => hole = true,
                Expr::Number(_)
                | Expr::Bool(_)
                | Expr::Str(_)
                | Expr::Template(_)
                | Expr::List(_)
                | Expr::Index(..)
                | Expr::Record(_)
                | Expr::None
                | Expr::Negate(_)
                | Expr::Not(_)
                | Expr::Binary(..)
                | Expr::Call(..)
                | Expr::Match(..)
                | Expr::Named(..)
                | Expr::Line(..) => {}
            },
            Node::Pattern(
                Pattern::Variant {
                    enum_name: Some(name),
                    ..
                }
                | Pattern::Fields(Some(name), _),
            ) => see(name),
            Node::Pattern(_) => {}
        }
        true
    });
    hole
}

fn types<'a>(all: impl Iterator<Item = &'a Type>, see: &mut dyn FnMut(&str)) {
    for ty in all {
        match ty {
            Type::Param(name) => see(name),
            Type::StructDef(name) | Type::EnumDef(name) => see(&name.text),
            Type::Named(name, args) => {
                see(name);
                types(args.iter(), see);
            }
            Type::Struct(name, args) | Type::Enum(name, args) => {
                see(&name.text);
                types(args.iter(), see);
            }
            Type::List(inner)
            | Type::Optional(inner)
            | Type::Set(inner)
            | Type::Alias(_, inner) => {
                types([&**inner].into_iter(), see);
            }
            Type::Map(key, value) => types([&**key, &**value].into_iter(), see),
            Type::Function(params, returns) => {
                types(params.iter(), see);
                types([&**returns].into_iter(), see);
            }
            Type::Any
            | Type::Number
            | Type::Bool
            | Type::Str
            | Type::None
            | Type::Record
            | Type::Bytes
            | Type::Channel => {}
        }
    }
}

type Recent = Option<(Rc<String>, usize, Rc<Closure>)>;

const RECENT: usize = 64;

pub struct Library {
    pub globals: GlobalStore,
    methods: RefCell<[HashMap<String, Value>; KINDS.len()]>,
    recent: RefCell<[Recent; RECENT]>,
}

#[must_use]
pub fn kind(target: &Value) -> Option<usize> {
    Some(match target {
        Value::List(_) => 0,
        Value::Str(_) => 1,
        Value::Number(_) => 2,
        Value::Bool(_) => 3,
        Value::Bytes(_) => 4,
        Value::Channel(_) => 5,
        Value::Map(_) => 6,
        Value::Set(_) => 7,
        _ => return None,
    })
}

impl Library {
    #[must_use]
    pub fn new() -> Rc<Self> {
        let (names, values): (Vec<_>, _) = natives()
            .map(|native| (native.name.to_string(), Some(Value::Native(native))))
            .unzip();
        Library::over(
            Globals {
                values,
                names: names.into(),
            }
            .store(),
        )
    }

    #[must_use]
    pub fn over(globals: GlobalStore) -> Rc<Self> {
        Rc::new(Library {
            globals,
            methods: RefCell::default(),
            recent: RefCell::new([const { None }; RECENT]),
        })
    }

    pub fn define(self: &Rc<Self>, block: &Block, names: &mut compiler::Globals) {
        names.for_library = true;
        let (mut proto, _) =
            compile_script(block, names, false).unwrap_or_else(|error| broken(error));
        names.for_library = false;
        mark_builtin(&mut proto);
        let mut vm = Vm::over(Rc::clone(self));
        vm.sync_globals(&names.names);
        if let Err(error) = vm.run(Rc::new(proto)) {
            broken(error);
        }
    }

    fn defined(&self, name: &str) -> Option<Value> {
        let globals = self.globals.borrow();
        let slot = slot(&globals.names, name, true)?;
        globals.values[slot].clone()
    }

    #[must_use]
    pub fn find(self: &Rc<Self>, name: &str) -> Option<Value> {
        self.defined(name).or_else(|| {
            let wanted = ITEMS
                .called(name)
                .iter()
                .copied()
                .find(|&index| ITEMS.list[index].name == name)?;
            let mut seen = HashSet::new();
            let block = ITEMS.gather(vec![wanted], |index| {
                seen.insert(index) && self.defined(ITEMS.list[index].name).is_none()
            });
            let mut names = compiler::Globals::default();
            names.follow(&self.globals.borrow().names);
            self.define(&block, &mut names);
            self.defined(name)
        })
    }

    #[must_use]
    pub fn called(self: &Rc<Self>, kind: usize, name: &Rc<String>) -> Option<Rc<Closure>> {
        let place = (Rc::as_ptr(name) as usize / 16 + kind) % RECENT;
        if let Some((known, of, method)) = &self.recent.borrow()[place]
            && Rc::ptr_eq(known, name)
            && *of == kind
        {
            return Some(Rc::clone(method));
        }
        let Some(Value::Function(method)) = self.method(kind, name) else {
            return None;
        };
        self.recent.borrow_mut()[place] = Some((Rc::clone(name), kind, Rc::clone(&method)));
        Some(method)
    }

    #[must_use]
    pub fn method(self: &Rc<Self>, kind: usize, name: &str) -> Option<Value> {
        if let Some(method) = self.methods.borrow()[kind].get(name) {
            return Some(method.clone());
        }
        self.first_use(kind, name)
    }

    #[cold]
    fn first_use(self: &Rc<Self>, kind: usize, name: &str) -> Option<Value> {
        let method = self.find(&format!("{}#{name}", KINDS[kind]))?;
        self.methods.borrow_mut()[kind].insert(name.to_string(), method.clone());
        Some(method)
    }
}

#[cfg(test)]
mod tests;
