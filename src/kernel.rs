mod ranges;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::compiler::Proto;
use crate::native::{Tier, Woven};

use crate::parser::{Block, Expr as Ast, Op, Stmt as AstStmt, Type};
use crate::ranges::{KEY, RANGE, TURNS};
use crate::value::BIT_OPS;
use ranges::{arith, walked};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Num,
    Bool,
    Struct(u32),
    List(Elem),
    Closure,
    Text,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elem {
    Num,
    Bool,
    List,
    Struct(u32),
}

impl Elem {
    #[must_use]
    pub fn kind(self) -> Kind {
        match self {
            Elem::Num => Kind::Num,
            Elem::Bool => Kind::Bool,
            Elem::List => Kind::List(Elem::Num),
            Elem::Struct(layout) => Kind::Struct(layout),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Builtins {
    pub range: bool,
    pub len: bool,
    pub push: bool,
}

impl Builtins {
    pub const NAMES: [&str; 3] = ["range", "len", "push"];
    pub const ALL: Builtins = Builtins {
        range: true,
        len: true,
        push: true,
    };
    const NONE: Builtins = Builtins {
        range: false,
        len: false,
        push: false,
    };
}

pub type GlobalKinds<'a> = dyn Fn(&str) -> Option<Kind> + 'a;

pub type Layout = (String, Vec<(String, Kind)>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    Global(String),
    Captured(u32, u32),
}

pub struct ClosureVar {
    pub name: String,
    pub var: u32,
    pub source: Rc<Source>,
    pub kinds: Vec<Option<Kind>>,
}

#[derive(Clone)]
pub struct Guard(pub Rc<Proto>);

impl std::fmt::Debug for Guard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Guard({})", self.0.name)
    }
}

pub struct Outer<'a> {
    builtins: Builtins,
    kind: &'a GlobalKinds<'a>,
    used: RefCell<Vec<(Slot, Kind)>>,
    written: Cell<bool>,
    layouts: RefCell<Vec<Layout>>,
    closures: &'a [ClosureVar],
    strings: bool,
    native: bool,
}

impl<'a> Outer<'a> {
    pub fn new(builtins: Builtins, kind: &'a GlobalKinds<'a>, structs: &[Layout]) -> Self {
        Outer {
            builtins,
            kind,
            used: RefCell::new(Vec::new()),
            written: Cell::new(false),
            layouts: RefCell::new(structs.to_vec()),
            closures: &[],
            strings: false,
            native: false,
        }
    }

    fn closure(&self, source: &Source) -> Option<&ClosureVar> {
        self.closures
            .iter()
            .find(|closure| std::ptr::eq(&*closure.source, source))
    }

    fn layout(&self, layout: Layout) -> u32 {
        let mut layouts = self.layouts.borrow_mut();
        let index = layouts.iter().position(|known| *known == layout);
        index.unwrap_or_else(|| {
            layouts.push(layout);
            layouts.len() - 1
        }) as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Bool(bool),
    Local(u32),
    Global(u32),
    Struct(u32, u32),
    GetField(u32, u32),
    ListLen(u32),
    IndexList(u32, Elem, Box<Expr>, Option<u32>),
    IndexRow(u32, Box<Expr>, Box<Expr>, Option<u32>, u32),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    IsWhole(Box<Expr>),
    Arith(Arith, Box<Expr>, Box<Expr>),
    Bits(Op, Box<Expr>, Box<Expr>, u32),
    Compare(Cmp, Kind, Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Call(u32, Vec<Expr>),
    TextLen(u32),
    ItemField(u32, Box<Expr>, u32, Option<u32>),
}

#[derive(Debug, Clone)]
pub enum Part {
    Literal(String),
    Number(Expr),
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Set(u32, Expr),
    SetGlobal(u32, Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    Whole(Vec<u32>, u32),
    Begin {
        counter: u32,
        limit: Option<u32>,
        fresh: Vec<Stmt>,
    },
    For {
        counter: u32,
        limit: u32,
        var: u32,
        body: Vec<Stmt>,
    },
    ForList {
        list: u32,
        elem: Elem,
        counter: u32,
        var: u32,
        body: Vec<Stmt>,
    },
    Push(u32, Elem, Expr),
    Break,
    Continue,
    Return(Expr),
    Discard(Expr),
    MakeStruct(u32, Vec<Expr>),
    SetField(u32, u32, Expr),
    SetIndexList(u32, Elem, Box<Expr>, Expr, Option<u32>),
    SetItemField(u32, Box<Expr>, u32, Expr, Option<u32>),
    Text(u32, Vec<Part>),
    BrokenContract,
}

#[derive(Debug, Clone)]
pub struct Signature {
    pub params: Vec<Kind>,
    pub returns: Kind,
    pub defaults: Vec<(String, Option<Ast>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDef {
    pub base: u32,
    pub layout: u32,
    pub fields: Vec<(String, Kind)>,
}

#[derive(Debug, Clone)]
pub struct Kernel {
    pub name: String,
    pub called: Option<String>,
    pub signature: Signature,
    pub locals: Vec<Kind>,
    pub body: Vec<Stmt>,
    pub loop_vars: usize,
    pub leaves: bool,
    pub small: bool,
    pub stays: bool,
    pub structs: Vec<StructDef>,
    pub layouts: Vec<(String, Vec<(String, Kind)>)>,
    pub param_bases: Vec<u32>,
    pub globals: Vec<(Slot, Kind)>,
    pub writes_globals: bool,
    pub slots: Vec<u32>,
    pub returned: Option<u32>,
    pub closures: Vec<(u32, Guard)>,
}

#[must_use]
pub fn one_level(body: &[Stmt], inside: bool) -> bool {
    body.iter().all(|stmt| match stmt {
        Stmt::While(_, body) | Stmt::For { body, .. } | Stmt::ForList { body, .. } => {
            !inside && one_level(body, true)
        }
        Stmt::If(_, then, otherwise) => one_level(then, inside) && one_level(otherwise, inside),
        _ => true,
    })
}

impl Kernel {
    #[must_use]
    pub fn enters_cheaply(&self) -> bool {
        !self
            .signature
            .params
            .iter()
            .any(|kind| matches!(kind, Kind::List(Elem::List | Elem::Struct(_))))
    }

    #[must_use]
    pub fn one_level(&self) -> bool {
        one_level(&self.body, false)
    }

    #[must_use]
    pub fn arity(&self) -> usize {
        self.signature.params.len()
    }

    #[must_use]
    pub fn struct_fields(&self, base: u32) -> Option<&[(String, Kind)]> {
        self.structs
            .iter()
            .find(|s| s.base == base)
            .map(|s| s.fields.as_slice())
    }

    #[must_use]
    pub fn flat_params(&self) -> Vec<Kind> {
        let mut out = Vec::new();
        for kind in &self.signature.params {
            match *kind {
                Kind::Struct(index) => {
                    out.extend(self.layouts[index as usize].1.iter().map(|(_, kind)| *kind));
                }
                Kind::List(elem) => out.extend([Kind::List(elem), Kind::List(elem), Kind::Num]),
                Kind::Closure => {}
                kind => out.push(kind),
            }
        }
        out
    }

    #[must_use]
    pub fn flat_returns(&self) -> Vec<Kind> {
        match self.signature.returns {
            Kind::Struct(index) => self.layouts[index as usize]
                .1
                .iter()
                .map(|(_, kind)| *kind)
                .collect(),
            Kind::List(_) => unreachable!("a list cannot be returned from a kernel"),
            Kind::Closure => unreachable!("a closure cannot be returned from a kernel"),
            kind => vec![kind],
        }
    }

    #[must_use]
    pub fn param_offsets(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.signature.params.len());
        let mut offset = 0;
        for kind in &self.signature.params {
            out.push(offset);
            offset += match *kind {
                Kind::Struct(index) => self.layouts[index as usize].1.len(),
                Kind::List(_) => 3,
                Kind::Closure => 0,
                _ => 1,
            };
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Local(u32),
    Global(u32),
}

pub struct LoopSource {
    pub owner: String,
    pub line: usize,
    pub index: u32,
    pub stmt: AstStmt,
    pub vars: Vec<(String, Place)>,
    pub tier: Cell<Tier>,
    pub woven: Cell<Woven>,
}

impl LoopSource {
    #[must_use]
    pub fn list(&self) -> Option<Place> {
        let AstStmt::For(_, items, _) = &self.stmt else {
            return None;
        };
        let list = walked(items)?;
        self.vars
            .iter()
            .find(|(name, _)| name == list)
            .map(|(_, place)| *place)
    }

    pub fn key(&self) -> String {
        format!("{}\u{0}{}\u{0}{}", self.owner, self.line, self.index)
    }
}

#[must_use]
pub fn loop_names(stmt: &AstStmt) -> (Vec<String>, Vec<String>) {
    let mut used = Vec::new();
    let mut called = Vec::new();
    let mut bound = Vec::new();
    walk_stmt(stmt, &mut used, &mut called, &mut bound);
    used.retain(|name| !called.contains(name));
    (used, called)
}

fn remember(names: &mut Vec<String>, name: &str) {
    if !names.iter().any(|n| n == name) {
        names.push(name.to_string());
    }
}

type Names<'a> = (
    &'a mut Vec<String>,
    &'a mut Vec<String>,
    &'a mut Vec<String>,
);

fn walk_block(
    block: &Block,
    used: &mut Vec<String>,
    called: &mut Vec<String>,
    bound: &mut Vec<String>,
) {
    let outer = bound.len();
    for (_, stmt) in block {
        walk_stmt(stmt, used, called, bound);
    }
    bound.truncate(outer);
}

fn walk_stmt(
    stmt: &AstStmt,
    used: &mut Vec<String>,
    called: &mut Vec<String>,
    bound: &mut Vec<String>,
) {
    match stmt {
        AstStmt::Let(name, _, value) => {
            walk_expr(value, (used, called, bound));
            bound.push(name.clone());
        }
        AstStmt::Expr(value) => walk_expr(value, (used, called, bound)),
        AstStmt::Assign(name, value) => {
            if !bound.contains(name) {
                remember(used, name);
            }
            walk_expr(value, (used, called, bound));
        }
        AstStmt::SetIndex(a, b, c) => {
            walk_expr(a, (used, called, bound));
            walk_expr(b, (used, called, bound));
            walk_expr(c, (used, called, bound));
        }
        AstStmt::SetField(a, _, b, _) => {
            walk_expr(a, (used, called, bound));
            walk_expr(b, (used, called, bound));
        }
        AstStmt::If(condition, then, otherwise) => {
            walk_expr(condition, (used, called, bound));
            walk_block(then, used, called, bound);
            if let Some(otherwise) = otherwise {
                walk_block(otherwise, used, called, bound);
            }
        }
        AstStmt::While(condition, body) => {
            walk_expr(condition, (used, called, bound));
            walk_block(body, used, called, bound);
        }
        AstStmt::For(name, iterable, body) => {
            walk_expr(iterable, (used, called, bound));
            bound.push(name.clone());
            walk_block(body, used, called, bound);
            bound.pop();
        }
        AstStmt::Return(Some(value)) => walk_expr(value, (used, called, bound)),
        AstStmt::Return(None)
        | AstStmt::Break
        | AstStmt::Continue
        | AstStmt::Import(..)
        | AstStmt::Struct(_)
        | AstStmt::Enum(_)
        | AstStmt::Test(..) => {}
    }
}

fn walk_expr(expr: &Ast, names: Names) {
    let (used, called, bound) = names;
    match expr {
        Ast::Variable(name) if bound.contains(name) => {}
        Ast::Variable(name) => remember(used, name),
        Ast::Call(callee, args) => {
            match &**callee {
                Ast::Variable(name) => remember(called, name),
                other => walk_expr(other, (used, called, bound)),
            }
            for arg in args {
                walk_expr(arg, (used, called, bound));
            }
        }
        Ast::Number(_) | Ast::Bool(_) | Ast::Str(_) | Ast::None | Ast::Hole(..) => {}
        Ast::Template(items) | Ast::List(items) => {
            for item in items {
                walk_expr(item, (used, called, bound));
            }
        }
        Ast::Record(fields) | Ast::StructLit(_, fields) => {
            for (_, value) in fields {
                walk_expr(value, (used, called, bound));
            }
        }
        Ast::Index(a, b) | Ast::Binary(a, _, b) => {
            walk_expr(a, (used, called, bound));
            walk_expr(b, (used, called, bound));
        }
        Ast::Field(inner, ..)
        | Ast::OptionalField(inner, ..)
        | Ast::Negate(inner)
        | Ast::Not(inner)
        | Ast::Named(_, inner)
        | Ast::Line(_, inner) => walk_expr(inner, (used, called, bound)),
        Ast::Function { body, .. } => walk_block(body, used, called, bound),
        Ast::Match(subject, arms) => {
            walk_expr(subject, (used, called, bound));
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    walk_expr(guard, (used, called, bound));
                }
                match &arm.body {
                    crate::parser::ArmBody::Expr(value) => walk_expr(value, (used, called, bound)),
                    crate::parser::ArmBody::Block(block) => walk_block(block, used, called, bound),
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejected {
    Unsupported(&'static str),
    Needs(String),
}

#[derive(Debug, Clone)]
pub struct Source {
    pub name: String,
    pub params: Vec<String>,
    pub param_types: Vec<Option<Type>>,
    pub defaults: Vec<Option<Ast>>,
    pub returns: Option<Type>,
    pub body: Arc<Block>,
    pub looping: bool,
    pub captures: Vec<String>,
}

#[must_use]
pub fn has_loop(block: &Block) -> bool {
    block.iter().any(|(_, stmt)| match stmt {
        AstStmt::While(..) | AstStmt::For(..) => true,
        AstStmt::If(_, then, otherwise) => {
            has_loop(then) || otherwise.as_ref().is_some_and(has_loop)
        }
        _ => false,
    })
}

pub fn kind_of(
    ty: Option<&Type>,
    structs: &[(String, Vec<(String, Kind)>)],
) -> Result<Kind, Rejected> {
    match ty {
        None | Some(Type::Number) => Ok(Kind::Num),
        Some(Type::Bool) => Ok(Kind::Bool),
        Some(Type::Alias(_, inner)) => kind_of(Some(inner), structs),
        Some(Type::Named(name, _)) => structs
            .iter()
            .position(|(known, _)| known == name)
            .map(|index| Kind::Struct(index as u32))
            .ok_or(Rejected::Unsupported(
                "a struct with a field that is not a number or bool",
            )),
        Some(Type::List(inner)) if matches!(inner.plain(), Type::Number) => {
            Ok(Kind::List(Elem::Num))
        }
        Some(Type::List(inner)) if matches!(inner.plain(), Type::Bool) => {
            Ok(Kind::List(Elem::Bool))
        }
        Some(_) => Err(Rejected::Unsupported("a type other than number or bool")),
    }
}

fn returns_value(block: &Block) -> bool {
    block.iter().any(|(_, stmt)| match stmt {
        AstStmt::Return(Some(_)) => true,
        AstStmt::If(_, then, otherwise) => {
            returns_value(then) || otherwise.as_ref().is_some_and(returns_value)
        }
        AstStmt::While(_, body) | AstStmt::For(_, _, body) => returns_value(body),
        _ => false,
    })
}

fn returned_records<'a>(block: &'a Block, found: &mut Vec<&'a [(String, Ast)]>) -> bool {
    block.iter().all(|(_, stmt)| match stmt {
        AstStmt::Return(Some(Ast::Record(fields))) => {
            found.push(fields);
            true
        }
        AstStmt::Return(Some(_)) => false,
        AstStmt::If(_, then, otherwise) => {
            returned_records(then, found)
                && otherwise
                    .as_ref()
                    .is_none_or(|otherwise| returned_records(otherwise, found))
        }
        AstStmt::While(_, body) | AstStmt::For(_, _, body) => returned_records(body, found),
        _ => true,
    })
}

fn guessed_kind(expr: &Ast) -> Kind {
    match expr {
        Ast::Bool(_) | Ast::Not(_) => Kind::Bool,
        Ast::Binary(
            _,
            Op::And
            | Op::Or
            | Op::Equal
            | Op::NotEqual
            | Op::Less
            | Op::LessEqual
            | Op::Greater
            | Op::GreaterEqual,
            _,
        ) => Kind::Bool,
        _ => Kind::Num,
    }
}

fn returned_record(source: &Source) -> Option<Layout> {
    let mut found = Vec::new();
    if !returned_records(&source.body, &mut found) {
        return None;
    }
    let (first, rest) = found.split_first()?;
    let names = |fields: &[(String, Ast)]| {
        fields
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>()
    };
    if rest.iter().any(|fields| names(fields) != names(first)) {
        return None;
    }
    let fields: Vec<(String, Kind)> = first
        .iter()
        .map(|(name, value)| (name.clone(), guessed_kind(value)))
        .collect();
    Some(record_layout(&fields))
}

pub fn assumed_signature(source: &Source, outer: &Outer) -> Result<Signature, Rejected> {
    let structs = outer.layouts.borrow().clone();
    let params = source
        .param_types
        .iter()
        .map(|ty| kind_of(ty.as_ref(), &structs))
        .collect::<Result<Vec<_>, _>>()?;
    let returns = match source.returns.as_ref().map(Type::plain) {
        Some(Type::None) => Kind::None,
        None if !returns_value(&source.body) => Kind::None,
        None => match returned_record(source) {
            Some(layout) => Kind::Struct(outer.layout(layout)),
            None => Kind::Num,
        },
        ty => kind_of(ty, &structs)?,
    };
    let signature = Signature {
        params,
        returns,
        defaults: source
            .params
            .iter()
            .cloned()
            .zip(source.defaults.iter().cloned())
            .collect(),
    };
    valid_signature(&signature, &outer.layouts.borrow())?;
    Ok(signature)
}

fn valid_signature(
    signature: &Signature,
    structs: &[(String, Vec<(String, Kind)>)],
) -> Result<(), Rejected> {
    if signature.params.len() > 16 {
        return Err(Rejected::Unsupported("more than 16 parameters"));
    }
    let width = |kind: &Kind| match *kind {
        Kind::Struct(index) => structs
            .get(index as usize)
            .map_or(usize::MAX, |(_, fields)| fields.len()),
        Kind::List(_) => 3,
        Kind::Closure => 0,
        _ => 1,
    };
    if matches!(signature.returns, Kind::List(_) | Kind::Closure) {
        return Err(Rejected::Unsupported("returning a list from a kernel"));
    }
    let params: usize = signature.params.iter().map(width).sum();
    let returns = width(&signature.returns);
    if params.max(returns) > 16 {
        return Err(Rejected::Unsupported("more than 16 flat values"));
    }
    Ok(())
}

struct Lowering<'a> {
    callees: &'a dyn Fn(&str) -> Option<(u32, Signature)>,
    locals: Vec<Kind>,
    scopes: Vec<HashMap<String, u32>>,
    returns: Option<Kind>,
    loops: usize,
    builtins: Builtins,
    outer: &'a Outer<'a>,
    owned: Vec<u32>,
    readonly: Vec<u32>,
    fresh: Vec<u32>,
    struct_index: HashMap<String, usize>,
    struct_layouts: Vec<(Vec<String>, Vec<Kind>)>,
    layout_names: Vec<String>,
    kernel_structs: Vec<StructDef>,
    param_bases: Vec<u32>,
    line: u32,
    captures: Option<&'a ClosureVar>,
    loop_root: bool,
    items: HashMap<u32, (u32, u32)>,
    turn: Option<Turn>,
}

struct Turn {
    var: u32,
    outside: u32,
    accesses: Vec<Access>,
    changed: Vec<u32>,
    proven: bool,
    innermost: bool,
}

type Access = (u32, f64);

type Lowered<T> = Result<T, Rejected>;

type Item = (u32, Expr, u32, Option<u32>);

fn unsupported<T>(what: &'static str) -> Lowered<T> {
    Err(Rejected::Unsupported(what))
}

pub fn lower(
    source: &Source,
    signature: &Signature,
    callees: &dyn Fn(&str) -> Option<(u32, Signature)>,
    outer: &Outer,
    root: bool,
) -> Lowered<Kernel> {
    let structs = outer.layouts.borrow().clone();
    valid_signature(signature, &structs)?;
    let mut lowering = Lowering {
        callees,
        locals: Vec::new(),
        scopes: vec![HashMap::new()],
        returns: Some(signature.returns),
        loops: 0,
        builtins: outer.builtins,
        outer,
        owned: Vec::new(),
        readonly: Vec::new(),
        fresh: Vec::new(),
        struct_index: HashMap::new(),
        struct_layouts: Vec::new(),
        layout_names: Vec::new(),
        kernel_structs: Vec::new(),
        param_bases: Vec::new(),
        line: 0,
        captures: outer.closure(source),
        loop_root: false,
        items: HashMap::new(),
        turn: None,
    };
    for (index, (name, fields)) in structs.iter().enumerate() {
        lowering.struct_index.insert(name.clone(), index);
        lowering.layout_names.push(name.clone());
        lowering.struct_layouts.push((
            fields.iter().map(|(field, _)| field.clone()).collect(),
            fields.iter().map(|(_, field)| *field).collect(),
        ));
    }
    for (name, kind) in source.params.iter().zip(&signature.params) {
        let base = match *kind {
            Kind::Struct(index) => lowering.declare_struct(name, index as usize),
            Kind::List(elem) => {
                let base = lowering.declare_list(name, elem);
                if root {
                    lowering.owned.push(base);
                }
                base
            }
            kind => lowering.declare(name, kind),
        };
        lowering.param_bases.push(base);
    }
    let mut body = lowering.block(&source.body)?;
    if signature.returns == Kind::None && !always_returns(&body) {
        body.push(Stmt::Return(Expr::Num(0.0)));
    }
    if !always_returns(&body) {
        return unsupported("a path that ends without a return value");
    }
    Ok(Kernel {
        name: source.name.clone(),
        called: None,
        signature: signature.clone(),
        locals: lowering.locals,
        body,
        loop_vars: 0,
        leaves: false,
        small: false,
        stays: false,
        structs: lowering.kernel_structs,
        layouts: Vec::new(),
        param_bases: lowering.param_bases,
        globals: Vec::new(),
        writes_globals: false,
        slots: Vec::new(),
        returned: None,
        closures: Vec::new(),
    })
}

pub fn lower_loop(
    source: &LoopSource,
    kinds: &[Kind],
    callees: &dyn Fn(&str) -> Option<(u32, Signature)>,
    outer: &Outer,
) -> Lowered<Kernel> {
    lower_copies(source, kinds, 1, callees, outer, |mut copies, _| {
        let mut body = copies.remove(0);
        body.push(Stmt::Return(Expr::Num(0.0)));
        Ok((body, 0))
    })
}

fn lower_copies(
    source: &LoopSource,
    kinds: &[Kind],
    copies: usize,
    callees: &dyn Fn(&str) -> Option<(u32, Signature)>,
    outer: &Outer,
    join: impl FnOnce(Vec<Vec<Stmt>>, u32) -> Lowered<(Vec<Stmt>, usize)>,
) -> Lowered<Kernel> {
    let structs = outer.layouts.borrow().clone();
    let signature = Signature {
        params: kinds.repeat(copies),
        returns: Kind::Num,
        defaults: Vec::new(),
    };
    valid_signature(&signature, &structs)?;
    let mut lowering = Lowering {
        callees,
        locals: Vec::new(),
        scopes: vec![HashMap::new()],
        returns: None,
        loops: 0,
        builtins: outer.builtins,
        outer,
        owned: Vec::new(),
        readonly: Vec::new(),
        fresh: Vec::new(),
        struct_index: HashMap::new(),
        struct_layouts: Vec::new(),
        layout_names: Vec::new(),
        kernel_structs: Vec::new(),
        param_bases: Vec::new(),
        line: source.line as u32,
        captures: None,
        loop_root: true,
        items: HashMap::new(),
        turn: None,
    };
    for (index, (name, fields)) in structs.iter().enumerate() {
        lowering.struct_index.insert(name.clone(), index);
        lowering.layout_names.push(name.clone());
        lowering.struct_layouts.push((
            fields.iter().map(|(field, _)| field.clone()).collect(),
            fields.iter().map(|(_, field)| *field).collect(),
        ));
    }
    let struct_lists = kinds
        .iter()
        .filter(|kind| matches!(kind, Kind::List(Elem::Struct(_))))
        .count();
    if struct_lists > 1 {
        return unsupported("two lists of structs, which may share an instance");
    }
    let mut bodies = Vec::with_capacity(copies);
    for _ in 0..copies {
        lowering.scopes = vec![HashMap::new()];
        for ((name, _), kind) in source.vars.iter().zip(kinds) {
            let base = match *kind {
                Kind::List(elem @ (Elem::List | Elem::Struct(_))) => {
                    let base = lowering.declare_list(name, elem);
                    lowering.readonly.push(base);
                    base
                }
                Kind::List(elem) => {
                    let base = lowering.declare_list(name, elem);
                    lowering.owned.push(base);
                    base
                }
                Kind::Struct(index) => lowering.declare_struct(name, index as usize),
                Kind::Closure => u32::MAX,
                kind => lowering.declare(name, kind),
            };
            lowering.param_bases.push(base);
        }
        bodies.push(lowering.statement(&source.stmt)?);
    }
    let (body, added) = join(bodies, lowering.locals.len() as u32)?;
    lowering.locals.extend(vec![Kind::Num; added]);
    Ok(Kernel {
        name: source.key(),
        called: None,
        signature,
        locals: lowering.locals,
        body,
        loop_vars: kinds.len() * copies,
        leaves: false,
        small: false,
        stays: false,
        structs: lowering.kernel_structs,
        layouts: Vec::new(),
        param_bases: lowering.param_bases,
        globals: Vec::new(),
        writes_globals: false,
        slots: Vec::new(),
        returned: None,
        closures: Vec::new(),
    })
}

pub const ROUND: u32 = 100_000;

pub fn weave(source: &LoopSource, kinds: &[Kind], copies: usize) -> Lowered<Kernel> {
    if !kinds
        .iter()
        .all(|kind| matches!(kind, Kind::Num | Kind::Bool))
    {
        return unsupported("a woven loop with more than numbers and bools");
    }
    let outer = Outer::new(Builtins::NONE, &|_| None, &[]);
    let kernel = lower_copies(source, kinds, copies, &|_| None, &outer, |bodies, free| {
        let (left, going) = (free, free + 1);
        let mut condition = compare(Cmp::Gt, Expr::Local(left), Expr::Num(0.0));
        let mut turn = Vec::new();
        let mut after = Vec::new();
        for (copy, body) in bodies.into_iter().enumerate() {
            let Ok([Stmt::While(more, body)]) = <[Stmt; 1]>::try_from(body) else {
                return unsupported("a woven loop that is not a plain while");
            };
            if Pace::of(&more, &body).is_none() {
                return unsupported("a woven loop with more than sums in its body");
            }
            let bit = f64::from(1 << copy);
            after.push(Stmt::If(more.clone(), vec![add(going, bit)], Vec::new()));
            condition = both(condition, more);
            turn.extend(body);
        }
        turn.push(add(left, -1.0));
        let mut body = vec![
            Stmt::Set(left, Expr::Num(f64::from(ROUND))),
            Stmt::While(condition, turn),
        ];
        body.extend(after);
        body.push(Stmt::Return(Expr::Arith(
            Arith::Add,
            Box::new(Expr::Local(going)),
            Box::new(Expr::Arith(
                Arith::Mul,
                Box::new(Expr::Local(left)),
                Box::new(Expr::Num(16.0)),
            )),
        )));
        Ok((body, 2))
    })?;
    Ok(Kernel {
        name: format!("{}\u{0}x{copies}", kernel.name),
        ..kernel
    })
}

#[must_use]
pub fn worth_weaving(source: &LoopSource, kinds: &[Kind]) -> Option<usize> {
    let kernel = weave(source, kinds, 1).ok()?;
    let Stmt::While(more, body) = &kernel.body[1] else {
        return None;
    };
    let pace = Pace::of(more, body)?;
    let most = 16 / kinds.len().max(1);
    [4, 2]
        .into_iter()
        .find(|copies| *copies <= most && pace.gain(*copies) >= 0.375 * *copies as f64 + 0.75)
}

fn add(slot: u32, by: f64) -> Stmt {
    let sum = Expr::Arith(
        Arith::Add,
        Box::new(Expr::Local(slot)),
        Box::new(Expr::Num(by)),
    );
    Stmt::Set(slot, sum)
}

struct Pace {
    ready: HashMap<u32, f64>,
    work: f64,
    chain: f64,
}

impl Pace {
    const WIDTH: f64 = 8.0;
    const TURNS: usize = 16;

    fn of(condition: &Expr, body: &[Stmt]) -> Option<Pace> {
        let mut pace = Pace {
            ready: HashMap::new(),
            work: 0.0,
            chain: 0.0,
        };
        let mut halfway = 0.0;
        for turn in 0..2 * Self::TURNS {
            if turn == Self::TURNS {
                halfway = pace.last();
            }
            pace.work = 0.0;
            pace.expression(condition)?;
            pace.block(body)?;
        }
        pace.chain = (pace.last() - halfway) / Self::TURNS as f64;
        Some(pace)
    }

    fn last(&self) -> f64 {
        self.ready.values().copied().fold(0.0, f64::max)
    }

    fn gain(&self, copies: usize) -> f64 {
        let (copies, slots) = (copies as f64, self.work / Self::WIDTH);
        copies * self.chain.max(slots) / self.chain.max(copies * slots).max(1.0)
    }

    fn block(&mut self, block: &[Stmt]) -> Option<()> {
        for stmt in block {
            match stmt {
                Stmt::Set(slot, value) => {
                    let ready = self.expression(value)?;
                    self.ready.insert(*slot, ready);
                }
                Stmt::If(condition, then, otherwise) => {
                    self.expression(condition)?;
                    let (ready, work) = (self.ready.clone(), self.work);
                    self.block(then)?;
                    let taken = std::mem::replace(&mut self.ready, ready);
                    let longer = std::mem::replace(&mut self.work, work);
                    self.block(otherwise)?;
                    self.work = self.work.max(longer);
                    for (slot, ready) in taken {
                        let known = self.ready.entry(slot).or_default();
                        *known = known.max(ready);
                    }
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn expression(&mut self, expr: &Expr) -> Option<f64> {
        let (ready, latency, work) = match expr {
            Expr::Num(_) | Expr::Bool(_) => (0.0, 0.0, 0.0),
            Expr::Local(slot) => (self.ready.get(slot).copied().unwrap_or(0.0), 0.0, 0.0),
            Expr::Neg(value) | Expr::Not(value) => (self.expression(value)?, 2.0, 1.0),
            Expr::Arith(op, left, right) => {
                let ready = self.expression(left)?.max(self.expression(right)?);
                let (latency, work) = match op {
                    Arith::Add | Arith::Sub => (3.0, 1.0),
                    Arith::Mul => (4.0, 1.0),
                    Arith::Div => (10.0, 2.0),
                    Arith::Rem => (24.0, 36.0),
                };
                (ready, latency, work)
            }
            Expr::Compare(_, _, left, right) | Expr::And(left, right) | Expr::Or(left, right) => {
                let ready = self.expression(left)?.max(self.expression(right)?);
                (ready, 2.0, 2.0)
            }
            _ => return None,
        };
        self.work += work;
        Some(ready + latency)
    }
}

#[must_use]
pub fn offset(index: &Expr, var: u32) -> Option<f64> {
    match index {
        Expr::Local(slot) if *slot == var => Some(0.0),
        Expr::Arith(op @ (Arith::Add | Arith::Sub), left, right) => match (&**left, &**right) {
            (Expr::Local(slot), Expr::Num(by))
                if *slot == var && by.trunc() == *by && by.abs() < 4_294_967_296.0 =>
            {
                Some(if *op == Arith::Add { *by } else { -by })
            }
            _ => None,
        },
        _ => None,
    }
}

fn compare(cmp: Cmp, left: Expr, right: Expr) -> Expr {
    Expr::Compare(cmp, Kind::Num, Box::new(left), Box::new(right))
}

fn both(left: Expr, right: Expr) -> Expr {
    Expr::And(Box::new(left), Box::new(right))
}

fn whole(value: &Expr) -> Expr {
    both(
        compare(Cmp::Ge, value.clone(), Expr::Num(0.0)),
        Expr::IsWhole(Box::new(value.clone())),
    )
}

fn within(first: u32, cmp: Cmp, limit: &Expr, accesses: &[Access]) -> Expr {
    accesses
        .iter()
        .map(|(list, by)| {
            let room = match *by {
                0.0 => Expr::ListLen(*list),
                by => Expr::Arith(
                    Arith::Sub,
                    Box::new(Expr::ListLen(*list)),
                    Box::new(Expr::Num(by)),
                ),
            };
            both(
                compare(Cmp::Ge, Expr::Local(first), Expr::Num(-by)),
                compare(cmp, limit.clone(), room),
            )
        })
        .reduce(both)
        .expect("only called with an access")
}

fn upper_bound(condition: &Expr, var: u32) -> Option<(Cmp, &Expr)> {
    match condition {
        Expr::Compare(cmp @ (Cmp::Lt | Cmp::Le), Kind::Num, left, right) if matches!(**left, Expr::Local(slot) if slot == var) => {
            Some((*cmp, right))
        }
        Expr::And(left, right) => upper_bound(left, var).or_else(|| upper_bound(right, var)),
        _ => None,
    }
}

fn counted(condition: &Expr, body: &[Stmt], turn: &Turn) -> Option<Expr> {
    let var = turn.var;
    let (cmp, limit) = upper_bound(condition, var)?;
    let Some(Stmt::Set(last, Expr::Arith(Arith::Add, from, step))) = body.last() else {
        return None;
    };
    let steady = |value: &Expr| match value {
        Expr::Num(_) => true,
        Expr::Local(slot) | Expr::ListLen(slot) => {
            *slot < turn.outside && !turn.changed.contains(slot)
        }
        _ => false,
    };
    let counts = *last == var
        && matches!(**from, Expr::Local(slot) if slot == var)
        && turn.changed.iter().filter(|slot| **slot == var).count() == 1
        && steady(limit)
        && steady(step);
    if !counts || turn.accesses.is_empty() {
        return None;
    }
    let cmp = if cmp == Cmp::Lt { Cmp::Le } else { Cmp::Lt };
    Some(both(
        both(whole(&Expr::Local(var)), whole(step)),
        within(var, cmp, limit, &turn.accesses),
    ))
}

fn always_returns(block: &[Stmt]) -> bool {
    block.iter().any(|stmt| match stmt {
        Stmt::Return(_) | Stmt::BrokenContract => true,
        Stmt::If(_, then, otherwise) => always_returns(then) && always_returns(otherwise),
        Stmt::While(Expr::Bool(true), body) => !escapes(body),
        _ => false,
    })
}

fn escapes(block: &[Stmt]) -> bool {
    block.iter().any(|stmt| match stmt {
        Stmt::Break => true,
        Stmt::If(_, then, otherwise) => escapes(then) || escapes(otherwise),
        _ => false,
    })
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Effects {
    writes: bool,
    checks: bool,
    checks_after_writing: bool,
    size: u32,
    calls: bool,
}

const LARGE: u32 = 48;

fn effects(kernels: &[Kernel]) -> Vec<Effects> {
    let mut known = vec![Effects::default(); kernels.len()];
    loop {
        let before = known.clone();
        for (at, kernel) in kernels.iter().enumerate() {
            let mut effects = Effects::default();
            effects.block(&kernel.body, &known);
            known[at] = effects;
        }
        if known == before {
            return known;
        }
    }
}

impl Effects {
    fn check(&mut self) {
        self.checks = true;
        self.checks_after_writing |= self.writes;
    }

    fn block(&mut self, block: &[Stmt], known: &[Effects]) {
        for stmt in block {
            self.statement(stmt, known);
        }
    }

    fn grow(&mut self, by: u32) {
        self.size = LARGE.min(self.size + by);
    }

    fn turns(&mut self, condition: Option<&Expr>, body: &[Stmt], known: &[Effects]) {
        self.grow(LARGE);
        let before = self.writes;
        for _ in 0..2 {
            if let Some(condition) = condition {
                self.expression(condition, known);
            }
            self.block(body, known);
            if self.writes == before {
                break;
            }
        }
    }

    fn statement(&mut self, stmt: &Stmt, known: &[Effects]) {
        self.grow(1);
        match stmt {
            Stmt::Set(_, value)
            | Stmt::SetGlobal(_, value)
            | Stmt::SetField(_, _, value)
            | Stmt::Return(value)
            | Stmt::Discard(value) => self.expression(value, known),
            Stmt::MakeStruct(_, values) => {
                for value in values {
                    self.expression(value, known);
                }
            }
            Stmt::Text(_, parts) => {
                self.grow(LARGE);
                for part in parts {
                    if let Part::Number(value) = part {
                        self.expression(value, known);
                    }
                }
            }
            Stmt::If(condition, then, otherwise) => {
                self.expression(condition, known);
                let before = self.writes;
                self.block(then, known);
                let then_writes = std::mem::replace(&mut self.writes, before);
                self.block(otherwise, known);
                self.writes |= then_writes;
            }
            Stmt::While(condition, body) => self.turns(Some(condition), body, known),
            Stmt::For { body, .. } | Stmt::ForList { body, .. } => self.turns(None, body, known),
            Stmt::Push(_, _, value) => {
                self.expression(value, known);
                self.writes = true;
            }
            Stmt::SetIndexList(_, _, index, value, _)
            | Stmt::SetItemField(_, index, _, value, _) => {
                self.expression(index, known);
                self.expression(value, known);
                self.writes = true;
            }
            Stmt::Begin { fresh, .. } => self.block(fresh, known),
            Stmt::BrokenContract => self.check(),
            Stmt::Whole(..) | Stmt::Break | Stmt::Continue => {}
        }
    }

    fn expression(&mut self, expr: &Expr, known: &[Effects]) {
        self.grow(1);
        match expr {
            Expr::Num(_)
            | Expr::Bool(_)
            | Expr::Local(_)
            | Expr::Global(_)
            | Expr::Struct(..)
            | Expr::GetField(..)
            | Expr::ListLen(_)
            | Expr::TextLen(_) => {}
            Expr::Neg(inner)
            | Expr::Not(inner)
            | Expr::IsWhole(inner)
            | Expr::IndexList(_, _, inner, _)
            | Expr::ItemField(_, inner, _, _) => self.expression(inner, known),
            Expr::Bits(_, left, right, _)
            | Expr::IndexRow(_, left, right, ..)
            | Expr::Arith(_, left, right)
            | Expr::Compare(_, _, left, right)
            | Expr::And(left, right)
            | Expr::Or(left, right) => {
                self.expression(left, known);
                self.expression(right, known);
            }
            Expr::Call(callee, args) => {
                for arg in args {
                    self.expression(arg, known);
                }
                let callee = known[*callee as usize];
                if callee.checks {
                    self.check();
                }
                self.writes |= callee.writes;
                self.grow(callee.size);
                self.calls |= callee.size == LARGE;
            }
        }
    }
}

impl Lowering<'_> {
    fn resolve_var(&self, name: &str) -> Option<Var> {
        let slot = self
            .scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())?;
        if self.kernel_structs.iter().any(|s| s.base == slot) {
            Some(Var::Struct(slot))
        } else if self.items.contains_key(&slot) {
            Some(Var::Item(slot))
        } else {
            Some(Var::Scalar(slot))
        }
    }

    fn global(&self, name: &str) -> Lowered<Option<(u32, Kind)>> {
        let captured = self.captures.and_then(|closure| {
            let at = closure
                .source
                .captures
                .iter()
                .position(|known| known == name)?;
            Some((closure, at))
        });
        let (slot, kind) = match captured {
            Some((closure, at)) => match closure.kinds[at] {
                Some(kind) => (Slot::Captured(closure.var, at as u32), kind),
                None => return unsupported("a captured variable that is not a number or bool"),
            },
            None => match (self.outer.kind)(name) {
                Some(kind) => (Slot::Global(name.to_string()), kind),
                None => return Ok(None),
            },
        };
        let mut used = self.outer.used.borrow_mut();
        let at = match used.iter().position(|(known, _)| *known == slot) {
            Some(at) => at,
            None if used.len() < 16 => {
                used.push((slot, kind));
                used.len() - 1
            }
            None => return unsupported("more than 16 global variables"),
        };
        Ok(Some((at as u32, used[at].1)))
    }

    fn resolve(&self, name: &str) -> Option<u32> {
        match self.resolve_var(name)? {
            Var::Scalar(slot) | Var::Item(slot) => Some(slot),
            Var::Struct(_) => None,
        }
    }

    fn declare(&mut self, name: &str, kind: Kind) -> u32 {
        let index = self.locals.len() as u32;
        self.locals.push(kind);
        self.scopes
            .last_mut()
            .expect("a scope is always open")
            .insert(name.to_string(), index);
        index
    }

    fn sync_layouts(&mut self) {
        let layouts = self.outer.layouts.borrow();
        for (name, fields) in &layouts[self.struct_layouts.len()..] {
            self.layout_names.push(name.clone());
            self.struct_layouts.push((
                fields.iter().map(|(field, _)| field.clone()).collect(),
                fields.iter().map(|(_, kind)| *kind).collect(),
            ));
        }
    }

    fn record_literal(&mut self, fields: &[(String, Ast)]) -> Lowered<(usize, Vec<Expr>)> {
        let mut lowered = Vec::with_capacity(fields.len());
        let mut kinds = Vec::with_capacity(fields.len());
        for (name, value) in fields {
            let (value, kind) = self.expression(value)?;
            if !matches!(kind, Kind::Num | Kind::Bool) {
                return unsupported("a record field that is not a number or bool");
            }
            lowered.push(value);
            kinds.push((name.clone(), kind));
        }
        let index = self.outer.layout(record_layout(&kinds)) as usize;
        self.sync_layouts();
        Ok((index, lowered))
    }

    fn declare_anonymous_struct(&mut self, layout_index: usize) -> u32 {
        self.sync_layouts();
        let base = self.locals.len() as u32;
        let (names, fields) = &self.struct_layouts[layout_index];
        for &field in fields {
            self.locals.push(field);
        }
        self.kernel_structs.push(StructDef {
            base,
            layout: layout_index as u32,
            fields: names
                .iter()
                .zip(fields.iter())
                .map(|(name, kind)| (name.clone(), *kind))
                .collect(),
        });
        base
    }

    fn declare_struct(&mut self, name: &str, layout_index: usize) -> u32 {
        let base = self.declare_anonymous_struct(layout_index);
        self.scopes
            .last_mut()
            .expect("a scope is always open")
            .insert(name.to_string(), base);
        base
    }

    fn declare_list(&mut self, name: &str, elem: Elem) -> u32 {
        let base = self.locals.len() as u32;
        self.locals.push(Kind::List(elem));
        self.locals.push(Kind::List(elem));
        self.locals.push(Kind::Num);
        self.scopes
            .last_mut()
            .expect("a scope is always open")
            .insert(name.to_string(), base);
        base
    }

    fn list_base(&self, name: &str) -> Option<(u32, Elem)> {
        match self.resolve_var(name)? {
            Var::Scalar(slot) => match self.locals.get(slot as usize) {
                Some(Kind::List(elem)) => Some((slot, *elem)),
                _ => None,
            },
            Var::Struct(_) | Var::Item(_) => None,
        }
    }

    fn item(&mut self, target: &Ast, field: &str) -> Lowered<Option<Item>> {
        let (list, index, line) = match target {
            Ast::Variable(name) => match self.resolve_var(name) {
                Some(Var::Item(slot)) => {
                    let (list, counter) = self.items[&slot];
                    (list, Expr::Local(counter), None)
                }
                _ => return Ok(None),
            },
            Ast::Index(list, index) => {
                let Ast::Variable(name) = list.as_ref() else {
                    return Ok(None);
                };
                let Some((list, Elem::Struct(_))) = self.list_base(name) else {
                    return Ok(None);
                };
                let index = self.operand(index, Kind::Num, "a list index that is not a number")?;
                let line = self.unproven(list, &index);
                (list, index, line)
            }
            _ => return Ok(None),
        };
        let Kind::List(Elem::Struct(layout)) = self.locals[list as usize] else {
            unreachable!("an item belongs to a list of structs")
        };
        let Some(offset) = self.struct_layouts[layout as usize]
            .0
            .iter()
            .position(|known| known == field)
        else {
            return unsupported("unknown struct field");
        };
        Ok(Some((list, index, offset as u32, line)))
    }

    fn kernel_layouts(&self) -> Vec<(String, Vec<(String, Kind)>)> {
        self.layout_names
            .iter()
            .zip(&self.struct_layouts)
            .map(|(name, (fields, kinds))| {
                (
                    name.clone(),
                    fields
                        .iter()
                        .zip(kinds)
                        .map(|(field, kind)| (field.clone(), *kind))
                        .collect(),
                )
            })
            .collect()
    }

    fn struct_field_offset(&self, base: u32, name: &str) -> Option<u32> {
        let layout = self.kernel_structs.iter().find(|s| s.base == base)?;
        layout
            .fields
            .iter()
            .position(|(field, _)| field == name)
            .map(|at| at as u32)
    }

    fn struct_literal(
        &mut self,
        name: &str,
        field_exprs: &[(String, Ast)],
    ) -> Lowered<(usize, Vec<Expr>)> {
        let layout_index = match self.struct_index.get(name) {
            Some(index) => *index,
            None => return unsupported("unknown struct"),
        };
        let (names, kinds) = self.struct_layouts[layout_index].clone();
        if field_exprs.len() != names.len() {
            return unsupported("a struct literal with the wrong number of fields");
        }
        let mut lowered = Vec::with_capacity(names.len());
        for (field, kind) in names.iter().zip(kinds) {
            let Some((_, expr)) = field_exprs.iter().find(|(given, _)| given == field) else {
                return unsupported("a struct literal missing a field");
            };
            lowered.push(self.operand(expr, kind, "a struct field given another type")?);
        }
        Ok((layout_index, lowered))
    }

    fn block(&mut self, block: &Block) -> Lowered<Vec<Stmt>> {
        self.scopes.push(HashMap::new());
        let outer = self.line;
        let mut out = Vec::new();
        let mut result = Ok(());
        for (line, stmt) in block {
            self.line = *line as u32;
            match self.statement(stmt) {
                Ok(lowered) => {
                    let leaves = always_returns(&lowered);
                    out.extend(lowered);
                    if leaves {
                        break;
                    }
                }
                Err(error) => {
                    result = Err(error);
                    break;
                }
            }
        }
        self.scopes.pop();
        self.line = outer;
        result.map(|()| out)
    }

    fn statement(&mut self, stmt: &AstStmt) -> Lowered<Vec<Stmt>> {
        Ok(vec![match stmt {
            AstStmt::Let(name, None, Ast::Record(fields)) => {
                let (layout_index, lowered) = self.record_literal(fields)?;
                let base = self.declare_struct(name, layout_index);
                Stmt::MakeStruct(base, lowered)
            }
            AstStmt::Let(name, None, Ast::Variable(list))
                if name == "items#" && self.list_base(list).is_some() =>
            {
                let list = self.resolve(list).expect("checked by the guard");
                self.scopes
                    .last_mut()
                    .expect("inside a block")
                    .insert(name.clone(), list);
                return Ok(Vec::new());
            }
            AstStmt::If(Ast::Call(callee, _), ..) if matches!(&**callee, Ast::Variable(callee) if callee == crate::arguments::MISSING) =>
            {
                return Ok(Vec::new());
            }
            AstStmt::Let(name, None, Ast::Call(callee, args)) if matches!(&**callee, Ast::Variable(callee) if callee == TURNS) =>
            {
                return self.turn_count(name, args);
            }
            AstStmt::Let(name, annotation, value) => {
                if let Ast::StructLit(struct_name, field_exprs) = value {
                    if annotation.is_some() {
                        return unsupported("a struct variable with a type annotation");
                    }
                    let (layout_index, lowered) = self.struct_literal(struct_name, field_exprs)?;
                    let base = self.declare_struct(name, layout_index);
                    self.fresh.push(base);
                    return Ok(vec![Stmt::MakeStruct(base, lowered)]);
                }
                if annotation.is_none()
                    && let Some(parts) = self.text(value)?
                {
                    let slot = self.declare(name, Kind::Text);
                    self.locals.push(Kind::Num);
                    return Ok(vec![Stmt::Text(slot, parts)]);
                }
                if annotation.is_none()
                    && let Ast::Variable(list) = value
                    && let Some((base, _)) = self.list_base(list)
                {
                    let scope = self.scopes.last_mut().expect("a scope is always open");
                    scope.insert(name.clone(), base);
                    return Ok(Vec::new());
                }
                let (value, kind) = self.expression(value)?;
                if matches!(value, Expr::Struct(..)) {
                    return unsupported("copying a struct variable");
                }
                if let Some(annotation) = annotation
                    && kind_of(Some(annotation), &self.kernel_layouts())? != kind
                {
                    return unsupported("a variable whose annotation disagrees with its value");
                }
                let slot = match kind {
                    Kind::Struct(index) => {
                        let base = self.declare_struct(name, index as usize);
                        self.fresh.push(base);
                        base
                    }
                    Kind::List(_) if matches!(value, Expr::IndexList(_, Elem::List, ..)) => {
                        let base = self.declare_list(name, Elem::Num);
                        self.readonly.push(base);
                        base
                    }
                    Kind::List(_) => return unsupported("copying a list variable"),
                    Kind::None => return unsupported("keeping the none a function returns"),
                    kind => self.declare(name, kind),
                };
                Stmt::Set(slot, value)
            }
            AstStmt::Assign(name, value) => {
                if matches!(self.resolve_var(name), Some(Var::Struct(_) | Var::Item(_))) {
                    return unsupported("assigning a struct variable");
                }
                let Some(slot) = self.resolve(name) else {
                    let Some((at, kind)) = self.global(name)? else {
                        return unsupported("writing a global variable");
                    };
                    let value = self.operand(value, kind, "a global variable that changes type")?;
                    self.outer.written.set(true);
                    return Ok(vec![Stmt::SetGlobal(at, value)]);
                };
                if self.locals[slot as usize] == Kind::Text
                    && let Some(parts) = self.text(value)?
                {
                    return Ok(vec![Stmt::Text(slot, parts)]);
                }
                let (value, kind) = self.expression(value)?;
                if self.locals[slot as usize] != kind {
                    return unsupported("a variable that changes type");
                }
                if matches!(kind, Kind::List(_)) {
                    return unsupported("assigning a list variable");
                }
                self.changes(slot);
                Stmt::Set(slot, value)
            }
            AstStmt::If(Ast::Bool(true), then, None) => return self.block(then),
            AstStmt::If(condition, then, otherwise) => {
                let condition = self.condition(condition)?;
                let then = self.block(then)?;
                let otherwise = match otherwise {
                    Some(block) => self.block(block)?,
                    None => Vec::new(),
                };
                Stmt::If(condition, then, otherwise)
            }
            AstStmt::While(condition, body) => {
                let condition = self.condition(condition)?;
                let last = match body.last() {
                    Some((_, AstStmt::Assign(name, _))) => self.resolve(name),
                    _ => None,
                };
                let var = last.unwrap_or(u32::MAX);
                let (checked, turn) = self.turns(var, body, None)?;
                match counted(&condition, &checked, &turn) {
                    Some(inside) => {
                        let (proven, _) = self.turns(var, body, Some(turn.accesses))?;
                        Stmt::If(
                            inside,
                            vec![Stmt::While(condition.clone(), proven)],
                            vec![Stmt::While(condition, checked)],
                        )
                    }
                    None => Stmt::While(condition, checked),
                }
            }
            AstStmt::Break => Stmt::Break,
            AstStmt::Continue => Stmt::Continue,
            AstStmt::Return(Some(value)) => {
                let literal = match value {
                    Ast::StructLit(struct_name, field_exprs) => {
                        Some(self.struct_literal(struct_name, field_exprs)?)
                    }
                    Ast::Record(fields) => Some(self.record_literal(fields)?),
                    _ => None,
                };
                if let Some((layout_index, lowered)) = literal {
                    let base = self.declare_anonymous_struct(layout_index);
                    if self.returns != Some(Kind::Struct(layout_index as u32)) {
                        return unsupported("a return value of another type");
                    }
                    let mut out = vec![Stmt::MakeStruct(base, lowered)];
                    out.push(Stmt::Return(Expr::Struct(base, layout_index as u32)));
                    return Ok(out);
                }
                let (value, kind) = self.expression(value)?;
                if self.returns != Some(kind) {
                    return unsupported("a return value of another type");
                }
                if let Expr::Struct(base, _) = value
                    && !self.fresh.contains(&base)
                {
                    return unsupported("returning a struct this function did not create");
                }
                Stmt::Return(value)
            }
            AstStmt::Return(None) if self.returns == Some(Kind::None) => {
                Stmt::Return(Expr::Num(0.0))
            }
            AstStmt::Return(None) => return unsupported("a return without a value"),
            AstStmt::Expr(Ast::Call(callee, args))
                if matches!(&**callee, Ast::Variable(name) if name == "push")
                    && self.builtins.push
                    && self.resolve("push").is_none() =>
            {
                let [Ast::Variable(name), value] = &args[..] else {
                    return unsupported("a push onto something other than a list variable");
                };
                let Some((base, elem)) = self.list_base(name) else {
                    return unsupported("a push onto something other than a list variable");
                };
                if !self.owned.contains(&base) {
                    return unsupported("a push onto a list passed in from another kernel");
                }
                let value = self.operand(value, elem.kind(), "pushing a value of another type")?;
                self.changes(base);
                Stmt::Push(base, elem, value)
            }
            AstStmt::Expr(Ast::Call(callee, _))
                if self.outer.native
                    && matches!(&**callee, Ast::Variable(name) if name == "contract#") =>
            {
                Stmt::BrokenContract
            }
            AstStmt::Expr(expr) => Stmt::Discard(self.expression(expr)?.0),
            AstStmt::Test(..) => return Ok(Vec::new()),
            AstStmt::For(name, items, body) if walked(items).is_some() => {
                let list = walked(items).expect("checked by the guard");
                let Some((list, elem)) = self.list_base(list) else {
                    return unsupported("a for loop over something other than a list variable");
                };
                if elem == Elem::List {
                    return unsupported("a for loop over a list of lists");
                }
                let counter = self.declare("turn#", Kind::Num);
                self.scopes.push(HashMap::new());
                let var = match elem {
                    Elem::Struct(_) => {
                        let var = self.declare(name, Kind::Num);
                        self.items.insert(var, (list, counter));
                        var
                    }
                    _ => self.declare(name, elem.kind()),
                };
                self.nested();
                self.loops += 1;
                let lowered = self.block(body);
                self.loops -= 1;
                self.scopes.pop();
                let mut out = self.begin(counter, None, vec![Stmt::Set(counter, Expr::Num(0.0))]);
                out.push(Stmt::ForList {
                    list,
                    elem,
                    counter,
                    var,
                    body: lowered?,
                });
                return Ok(out);
            }
            AstStmt::For(name, iterable, body) => {
                let Ast::Call(callee, args) = iterable else {
                    return unsupported("a for loop over something other than range");
                };
                let written = matches!(&**callee, Ast::Variable(callee) if callee == RANGE);
                let is_range = matches!(&**callee, Ast::Variable(callee) if callee == "range")
                    && self.resolve("range").is_none()
                    && self.builtins.range;
                if !written && (!is_range || args.is_empty() || args.len() > 2) {
                    return unsupported("a for loop over something other than range");
                }
                let (start, end) = match &args[..] {
                    [start, end, Ast::Bool(counts)] => {
                        let start =
                            self.operand(start, Kind::Num, "a range bound that is not a number")?;
                        let end =
                            self.operand(end, Kind::Num, "a range bound that is not a number")?;
                        match counts {
                            true => (start, arith(Arith::Add, end, Expr::Num(1.0))),
                            false => (start, end),
                        }
                    }
                    [end] => (
                        Expr::Num(0.0),
                        self.operand(end, Kind::Num, "a range bound that is not a number")?,
                    ),
                    [start, end] => (
                        self.operand(start, Kind::Num, "a range bound that is not a number")?,
                        self.operand(end, Kind::Num, "a range bound that is not a number")?,
                    ),
                    _ => return unsupported("a range that is not written out"),
                };
                let counter = self.declare("", Kind::Num);
                let limit = self.declare("", Kind::Num);
                let pass = |lowering: &mut Self, proven| {
                    lowering.scopes.push(HashMap::new());
                    let var = lowering.declare(name, Kind::Num);
                    let lowered = lowering.turns(var, body, proven);
                    lowering.scopes.pop();
                    let (body, turn) = lowered?;
                    let turns = Stmt::For {
                        counter,
                        limit,
                        var,
                        body,
                    };
                    Ok((turns, turn))
                };
                let (checked, turn) = pass(self, None)?;
                let turns = if turn.accesses.is_empty() || turn.changed.contains(&turn.var) {
                    checked
                } else {
                    let end = Expr::Local(limit);
                    let inside = within(counter, Cmp::Le, &end, &turn.accesses);
                    let (proven, _) = pass(self, Some(turn.accesses))?;
                    Stmt::If(inside, vec![proven], vec![checked])
                };
                let fresh = vec![
                    Stmt::Set(counter, start),
                    Stmt::Set(limit, end),
                    Stmt::Whole(vec![counter, limit], self.line),
                ];
                let mut out = self.begin(counter, Some(limit), fresh);
                out.push(turns);
                return Ok(out);
            }
            AstStmt::SetIndex(target, index, value) => {
                let Ast::Variable(name) = target else {
                    return unsupported("assigning to the index of something other than a list");
                };
                let Some((base, elem)) = self.list_base(name) else {
                    return unsupported("assigning to the index of something other than a list");
                };
                if elem == Elem::List || self.readonly.contains(&base) {
                    return unsupported("writing into a list of lists or one of its lists");
                }
                let index = self.operand(index, Kind::Num, "a list index that is not a number")?;
                let value = self.operand(
                    value,
                    elem.kind(),
                    "writing a value of another type into a list",
                )?;
                let line = self.unproven(base, &index);
                Stmt::SetIndexList(base, elem, Box::new(index), value, line)
            }
            AstStmt::SetField(target, field_name, value, _) => {
                if let Some((list, index, offset, line)) = self.item(target, field_name)? {
                    let Kind::List(Elem::Struct(layout)) = self.locals[list as usize] else {
                        unreachable!("an item belongs to a list of structs")
                    };
                    let kind = self.struct_layouts[layout as usize].1[offset as usize];
                    let value =
                        self.operand(value, kind, "writing a value of another type into a field")?;
                    return Ok(vec![Stmt::SetItemField(
                        list,
                        Box::new(index),
                        offset,
                        value,
                        line,
                    )]);
                }
                let Ast::Variable(var_name) = target else {
                    return unsupported("setting a field of something that is not a struct");
                };
                let Some(Var::Struct(base)) = self.resolve_var(var_name) else {
                    return unsupported("setting a field of something that is not a struct");
                };
                let Some(offset) = self.struct_field_offset(base, field_name) else {
                    return unsupported("unknown struct field");
                };
                let def = self
                    .kernel_structs
                    .iter()
                    .find(|def| def.base == base)
                    .expect("struct base was validated above");
                if is_record(&self.layout_names[def.layout as usize]) {
                    return unsupported("writing a field of a record");
                }
                if !self.fresh.contains(&base) {
                    return unsupported("writing a field of a struct this function did not create");
                }
                let kind = def.fields[offset as usize].1;
                let value =
                    self.operand(value, kind, "writing a value of another type into a field")?;
                Stmt::SetField(base, offset, value)
            }
            AstStmt::Import(..) => return unsupported("an import"),
            AstStmt::Struct(_) | AstStmt::Enum(_) => return unsupported("a struct or enum"),
        }])
    }

    fn turns(
        &mut self,
        var: u32,
        body: &Block,
        proven: Option<Vec<Access>>,
    ) -> Lowered<(Vec<Stmt>, Turn)> {
        self.nested();
        let outer = self.turn.replace(Turn {
            var,
            outside: self.locals.len() as u32,
            proven: proven.is_some(),
            accesses: proven.unwrap_or_default(),
            changed: Vec::new(),
            innermost: true,
        });
        self.loops += 1;
        let body = self.block(body);
        self.loops -= 1;
        let mut turn = std::mem::replace(&mut self.turn, outer).expect("set above");
        let changed = &turn.changed;
        turn.accesses
            .retain(|(list, _)| turn.innermost && !changed.contains(list));
        Ok((body?, turn))
    }

    fn begin(&self, counter: u32, limit: Option<u32>, fresh: Vec<Stmt>) -> Vec<Stmt> {
        if !self.loop_root || self.loops > 0 {
            return fresh;
        }
        vec![Stmt::Begin {
            counter,
            limit,
            fresh,
        }]
    }

    fn nested(&mut self) {
        if let Some(turn) = &mut self.turn {
            turn.innermost = false;
        }
    }

    fn changes(&mut self, slot: u32) {
        if let Some(turn) = &mut self.turn {
            turn.changed.push(slot);
        }
    }

    fn unproven(&mut self, list: u32, index: &Expr) -> Option<u32> {
        if let Some(turn) = &mut self.turn
            && list < turn.outside
            && let Some(by) = offset(index, turn.var)
        {
            if turn.accesses.contains(&(list, by)) {
                return (!turn.proven).then_some(self.line);
            }
            if !turn.proven {
                turn.accesses.push((list, by));
            }
        }
        Some(self.line)
    }

    fn text(&mut self, expr: &Ast) -> Lowered<Option<Vec<Part>>> {
        if !self.loop_root || !self.outer.strings {
            return Ok(None);
        }
        let Some(pieces) = crate::compiler::text_parts(expr) else {
            return Ok(None);
        };
        let mut parts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            match (piece, parts.last_mut()) {
                (Ast::Str(text), Some(Part::Literal(last))) => last.push_str(text),
                (Ast::Str(text), _) => parts.push(Part::Literal(text.clone())),
                (computed, _) => parts.push(Part::Number(self.operand(
                    computed,
                    Kind::Num,
                    "interpolating something other than a number",
                )?)),
            }
        }
        Ok(Some(parts))
    }

    fn condition(&mut self, expr: &Ast) -> Lowered<Expr> {
        match self.expression(expr)? {
            (expr, Kind::Bool) => Ok(expr),
            _ => unsupported("a condition that is not a bool"),
        }
    }

    fn operand(&mut self, expr: &Ast, kind: Kind, what: &'static str) -> Lowered<Expr> {
        match self.expression(expr)? {
            (expr, found) if found == kind => Ok(expr),
            _ => unsupported(what),
        }
    }

    fn expression(&mut self, expr: &Ast) -> Lowered<(Expr, Kind)> {
        Ok(match expr {
            Ast::Line(_, inner) => self.expression(inner)?,
            Ast::Number(n) => (Expr::Num(*n), Kind::Num),
            Ast::Bool(b) => (Expr::Bool(*b), Kind::Bool),
            Ast::Variable(name) => match self.resolve_var(name) {
                Some(Var::Scalar(slot)) if self.locals[slot as usize] == Kind::Text => {
                    return unsupported("a string used other than by len");
                }
                Some(Var::Scalar(slot)) => (Expr::Local(slot), self.locals[slot as usize]),
                Some(Var::Item(_)) => {
                    return unsupported(
                        "an item of a list of structs used other than by its fields",
                    );
                }
                Some(Var::Struct(slot)) => {
                    let def = self
                        .kernel_structs
                        .iter()
                        .find(|def| def.base == slot)
                        .expect("struct base was validated above");
                    (Expr::Struct(slot, def.layout), Kind::Struct(def.layout))
                }
                None => match self.global(name)? {
                    Some((at, kind)) => (Expr::Global(at), kind),
                    None => return unsupported("reading a global variable"),
                },
            },
            Ast::Negate(inner) => {
                let inner = self.operand(inner, Kind::Num, "negating something not a number")?;
                (Expr::Neg(Box::new(inner)), Kind::Num)
            }
            Ast::Not(inner) => {
                let inner = self.operand(inner, Kind::Bool, "'!' on something not a bool")?;
                (Expr::Not(Box::new(inner)), Kind::Bool)
            }
            Ast::Binary(left, Op::And, right) => {
                let left = self.operand(left, Kind::Bool, "'&&' on something not a bool")?;
                let right = self.operand(right, Kind::Bool, "'&&' on something not a bool")?;
                (Expr::And(Box::new(left), Box::new(right)), Kind::Bool)
            }
            Ast::Binary(left, Op::Or, right) => {
                let left = self.operand(left, Kind::Bool, "'||' on something not a bool")?;
                let right = self.operand(right, Kind::Bool, "'||' on something not a bool")?;
                (Expr::Or(Box::new(left), Box::new(right)), Kind::Bool)
            }
            Ast::Binary(_, Op::Coalesce, _) => return unsupported("'??'"),
            Ast::Binary(_, op, _) if BIT_OPS.contains(op) && !self.outer.native => {
                return unsupported("bit operations");
            }
            Ast::Binary(left, op @ (Op::Equal | Op::NotEqual), right) => {
                let (left, kind) = self.expression(left)?;
                if !matches!(kind, Kind::Num | Kind::Bool) {
                    return unsupported("comparing values that are not numbers or bools");
                }
                let right = self.operand(right, kind, "comparing values of different types")?;
                let cmp = if matches!(op, Op::Equal) {
                    Cmp::Eq
                } else {
                    Cmp::Ne
                };
                (
                    Expr::Compare(cmp, kind, Box::new(left), Box::new(right)),
                    Kind::Bool,
                )
            }
            Ast::Binary(left, op, right) => {
                let left = self.operand(left, Kind::Num, "arithmetic on something not a number")?;
                let right =
                    self.operand(right, Kind::Num, "arithmetic on something not a number")?;
                let (left, right) = (Box::new(left), Box::new(right));
                match op {
                    Op::Add => (Expr::Arith(Arith::Add, left, right), Kind::Num),
                    Op::Sub => (Expr::Arith(Arith::Sub, left, right), Kind::Num),
                    Op::Mul => (Expr::Arith(Arith::Mul, left, right), Kind::Num),
                    Op::Div => (Expr::Arith(Arith::Div, left, right), Kind::Num),
                    Op::Rem => (Expr::Arith(Arith::Rem, left, right), Kind::Num),
                    Op::BitAnd
                    | Op::BitOr
                    | Op::BitXor
                    | Op::BitNot
                    | Op::ShiftLeft
                    | Op::ShiftRight => (Expr::Bits(*op, left, right, self.line), Kind::Num),
                    Op::Less => (Expr::Compare(Cmp::Lt, Kind::Num, left, right), Kind::Bool),
                    Op::LessEqual => (Expr::Compare(Cmp::Le, Kind::Num, left, right), Kind::Bool),
                    Op::Greater => (Expr::Compare(Cmp::Gt, Kind::Num, left, right), Kind::Bool),
                    Op::GreaterEqual => {
                        (Expr::Compare(Cmp::Ge, Kind::Num, left, right), Kind::Bool)
                    }
                    Op::Equal | Op::NotEqual | Op::And | Op::Or | Op::Coalesce => {
                        unreachable!("handled above")
                    }
                }
            }
            Ast::Call(callee, args) => {
                let Ast::Variable(name) = &**callee else {
                    return unsupported("calling something other than a named function");
                };
                if let (KEY, [Ast::Variable(items)]) = (name.as_str(), &args[..])
                    && self.list_base(items).is_some()
                {
                    return self.expression(&Ast::Variable("turn#".to_string()));
                }
                if self.resolve(name).is_some() {
                    return unsupported("calling a local variable");
                }
                if self
                    .captures
                    .is_some_and(|closure| closure.source.captures.contains(name))
                {
                    return unsupported("calling a captured variable");
                }
                if !self.loop_root && self.outer.closures.iter().any(|c| c.name == *name) {
                    return unsupported("a call to a name the loop holds a closure under");
                }
                if name == "len" && self.builtins.len && self.resolve("len").is_none() {
                    if args.len() != 1 {
                        return unsupported("a call to len with the wrong number of arguments");
                    }
                    if let Ast::Variable(name) = &args[0]
                        && let Some(slot) = self.resolve(name)
                        && self.locals[slot as usize] == Kind::Text
                    {
                        return Ok((Expr::TextLen(slot), Kind::Num));
                    }
                    let Expr::Local(base) = self.expression(&args[0])?.0 else {
                        return unsupported("len of something other than a list variable");
                    };
                    if !matches!(self.locals[base as usize], Kind::List(_)) {
                        return unsupported("len of something other than a list");
                    }
                    return Ok((Expr::ListLen(base), Kind::Num));
                }
                let Some((index, signature)) = (self.callees)(name) else {
                    return Err(Rejected::Needs(name.clone()));
                };
                let Some(args) = crate::arguments::spread(&signature.defaults, args)
                    .filter(|args| args.len() == signature.params.len())
                else {
                    return unsupported("a call with the wrong number of arguments");
                };
                let mut lowered = Vec::with_capacity(args.len());
                for (arg, kind) in args.iter().zip(&signature.params) {
                    lowered.push(self.operand(arg, *kind, "an argument of another type")?);
                }
                let passes_row = lowered.iter().any(|arg| match arg {
                    Expr::Local(slot) => self.readonly.contains(slot),
                    Expr::IndexList(_, Elem::List, ..) => true,
                    _ => false,
                });
                if passes_row {
                    return unsupported(
                        "passing a list of lists or one of its lists to a function",
                    );
                }
                let passes_list = lowered.iter().any(|arg| {
                    matches!(arg, Expr::Local(slot) if matches!(self.locals[*slot as usize], Kind::List(_)))
                });
                if index == 0 && passes_list {
                    return unsupported("a recursive call that passes a list it may grow");
                }
                (Expr::Call(index, lowered), signature.returns)
            }
            Ast::Str(_) | Ast::Template(_) => return unsupported("a string"),
            Ast::List(_) => return unsupported("creating a list inside a kernel"),
            Ast::Index(target, column) if matches!(target.as_ref(), Ast::Index(..)) => {
                let Ast::Index(rows, row) = target.as_ref() else {
                    unreachable!("matched above")
                };
                let Ast::Variable(name) = rows.as_ref() else {
                    return unsupported("indexing something other than a list variable");
                };
                let Some((base, Elem::List)) = self.list_base(name) else {
                    return unsupported("indexing an item that is not a list");
                };
                let row = self.operand(row, Kind::Num, "a list index that is not a number")?;
                let column =
                    self.operand(column, Kind::Num, "a list index that is not a number")?;
                let line = self.unproven(base, &row);
                (
                    Expr::IndexRow(base, Box::new(row), Box::new(column), line, self.line),
                    Kind::Num,
                )
            }
            Ast::Index(target, index) => {
                let Ast::Variable(name) = target.as_ref() else {
                    return unsupported("indexing something other than a list variable");
                };
                let Some((base, elem)) = self.list_base(name) else {
                    return unsupported("indexing something other than a list");
                };
                if matches!(elem, Elem::Struct(_)) {
                    return unsupported(
                        "an item of a list of structs used other than by its fields",
                    );
                }
                let index = self.operand(index, Kind::Num, "a list index that is not a number")?;
                let line = self.unproven(base, &index);
                (
                    Expr::IndexList(base, elem, Box::new(index), line),
                    elem.kind(),
                )
            }
            Ast::Field(inner, name, _) => {
                if let Some((list, index, offset, line)) = self.item(inner, name)? {
                    let Kind::List(Elem::Struct(layout)) = self.locals[list as usize] else {
                        unreachable!("an item belongs to a list of structs")
                    };
                    let kind = self.struct_layouts[layout as usize].1[offset as usize];
                    return Ok((Expr::ItemField(list, Box::new(index), offset, line), kind));
                }
                let Ast::Variable(var_name) = inner.as_ref() else {
                    return unsupported("a record or struct");
                };
                let Some(Var::Struct(base)) = self.resolve_var(var_name) else {
                    return unsupported("reading a field of something that is not a struct");
                };
                let Some(offset) = self.struct_field_offset(base, name) else {
                    return unsupported("unknown struct field");
                };
                let layout = self
                    .kernel_structs
                    .iter()
                    .find(|s| s.base == base)
                    .expect("struct base was validated above");
                let kind = layout
                    .fields
                    .iter()
                    .position(|(f, _)| f == name)
                    .map(|at| layout.fields[at].1)
                    .expect("offset was validated above");
                (Expr::GetField(base, offset), kind)
            }
            Ast::Record(_) | Ast::OptionalField(..) | Ast::StructLit(..) => {
                return unsupported("a record or struct");
            }
            Ast::None => return unsupported("none"),
            Ast::Function { .. } => return unsupported("a nested function"),
            Ast::Match(..) => return unsupported("match"),
            Ast::Hole(..) => return unsupported("a hole"),
            Ast::Named(..) => return unsupported("an argument by name"),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Var {
    Scalar(u32),
    Struct(u32),
    Item(u32),
}

type Callees<'a> = dyn Fn(&str) -> Option<(u32, Signature)> + 'a;

fn resolve_group(
    root: &dyn Fn(&Callees) -> Lowered<Kernel>,
    root_function: Option<(&Rc<Source>, Signature)>,
    find: &dyn Fn(&str) -> Option<Rc<Source>>,
    outer: &Outer,
) -> Lowered<Vec<Kernel>> {
    let mut order: Vec<(String, Rc<Source>)> = Vec::new();
    let mut signatures: HashMap<String, (u32, Signature)> = HashMap::new();
    loop {
        let callees = |callee: &str| signatures.get(callee).cloned();
        let mut kernels = Vec::new();
        let mut missing = None;
        match root(&callees) {
            Ok(kernel) => kernels.push(kernel),
            Err(Rejected::Needs(callee)) => missing = Some(callee),
            Err(error) => return Err(error),
        }
        for (name, source) in &order {
            if missing.is_some() {
                break;
            }
            let signature = signatures[name].1.clone();
            match lower(source, &signature, &callees, outer, false) {
                Ok(kernel) => kernels.push(Kernel {
                    called: Some(name.clone()),
                    ..kernel
                }),
                Err(Rejected::Needs(callee)) => {
                    missing = Some(callee);
                    break;
                }
                Err(error) => return Err(error),
            }
        }
        let Some(callee) = missing else {
            let effects = effects(&kernels);
            if effects.iter().any(|effects| effects.checks_after_writing) {
                return unsupported("a contract checked after a write to a list");
            }
            let used = outer.used.borrow();
            let layouts = outer.layouts.borrow();
            for (kernel, effects) in kernels.iter_mut().zip(effects) {
                kernel.small = effects.size < LARGE;
                kernel.stays = !effects.calls;
                kernel.globals = used.clone();
                kernel.writes_globals = outer.written.get();
                kernel.layouts = layouts.clone();
            }
            return Ok(kernels);
        };
        let Some(source) = find(&callee) else {
            return unsupported("a call to something that is not a plain function");
        };
        if let Some((root_source, signature)) = &root_function
            && Rc::ptr_eq(root_source, &source)
        {
            signatures.insert(callee, (0, signature.clone()));
            continue;
        }
        if order.len() >= 64 {
            return unsupported("too many functions calling each other");
        }
        signatures.insert(
            callee.clone(),
            (order.len() as u32 + 1, assumed_signature(&source, outer)?),
        );
        order.push((callee, source));
    }
}

pub fn group(
    root: &str,
    find: &dyn Fn(&str) -> Option<Rc<Source>>,
    structs: &[(String, Vec<(String, Kind)>)],
    builtins: Builtins,
    globals: &GlobalKinds,
) -> Lowered<Vec<Kernel>> {
    let source = find(root).ok_or(Rejected::Needs(root.to_string()))?;
    group_of(&source, find, structs, builtins, globals)
}

pub fn group_of(
    source: &Rc<Source>,
    find: &dyn Fn(&str) -> Option<Rc<Source>>,
    structs: &[(String, Vec<(String, Kind)>)],
    builtins: Builtins,
    globals: &GlobalKinds,
) -> Lowered<Vec<Kernel>> {
    let mut outer = Outer::new(builtins, globals, structs);
    outer.native = true;
    let signature = assumed_signature(source, &outer)?;
    resolve_group(
        &|callees| lower(source, &signature, callees, &outer, true),
        Some((source, signature.clone())),
        find,
        &outer,
    )
}

pub fn group_loop(
    source: &LoopSource,
    kinds: &[Kind],
    find: &dyn Fn(&str) -> Option<Rc<Source>>,
    structs: &[(String, Vec<(String, Kind)>)],
    builtins: Builtins,
    globals: &GlobalKinds,
    closures: &[ClosureVar],
) -> Lowered<Vec<Kernel>> {
    let mut outer = Outer::new(builtins, globals, structs);
    outer.closures = closures;
    outer.native = true;
    outer.strings = cfg!(not(target_arch = "wasm32"));
    let find = |name: &str| {
        closures
            .iter()
            .find(|closure| closure.name == name)
            .map(|closure| Rc::clone(&closure.source))
            .or_else(|| find(name))
    };
    let kernels = resolve_group(
        &|callees| lower_loop(source, kinds, callees, &outer),
        None,
        &find,
        &outer,
    )?;
    let shared = kernels[0].globals.iter().any(|(slot, _)| {
        matches!(slot, Slot::Global(name) if source.vars.iter().any(|(var, _)| var == name))
    });
    if shared {
        return unsupported("a loop variable that a called function uses as a global");
    }
    Ok(kernels)
}

pub fn group_all(
    functions: &[Rc<Source>],
    loops: &[Rc<LoopSource>],
    structs: &[(String, Vec<(String, Kind)>)],
    builtins: Builtins,
) -> Vec<Kernel> {
    let outer = Outer::new(builtins, &|_| None, structs);
    let mut candidates: Vec<Rc<Source>> = functions.to_vec();
    let mut kernels = loop {
        let mut signatures: HashMap<String, (u32, Signature)> = HashMap::new();
        for (index, source) in candidates.iter().enumerate() {
            if let Ok(signature) = assumed_signature(source, &outer) {
                signatures.insert(source.name.clone(), (index as u32, signature));
            }
        }
        let callees = |callee: &str| signatures.get(callee).cloned();
        let mut kernels = Vec::new();
        let mut failed = Vec::new();
        for source in &candidates {
            let lowered = signatures
                .get(&source.name)
                .and_then(|(_, signature)| lower(source, signature, &callees, &outer, false).ok());
            match lowered {
                Some(kernel) => kernels.push(kernel),
                None => failed.push(source.name.clone()),
            }
        }
        if failed.is_empty() {
            break kernels;
        }
        candidates.retain(|source| !failed.contains(&source.name));
    };
    let signatures: HashMap<String, (u32, Signature)> = kernels
        .iter()
        .enumerate()
        .map(|(index, kernel)| {
            (
                kernel.name.clone(),
                (index as u32, kernel.signature.clone()),
            )
        })
        .collect();
    let callees = |callee: &str| signatures.get(callee).cloned();
    for source in loops {
        let kinds = vec![Kind::Num; source.vars.len()];
        if let Ok(kernel) = lower_loop(source, &kinds, &callees, &outer) {
            kernels.push(kernel);
        }
    }
    let layouts = outer.layouts.borrow();
    for kernel in &mut kernels {
        kernel.layouts = layouts.clone();
    }
    kernels
}

#[must_use]
pub fn record_layout(fields: &[(String, Kind)]) -> (String, Vec<(String, Kind)>) {
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    (format!("{{{}}}", names.join(", ")), fields.to_vec())
}

#[must_use]
pub fn is_record(layout: &str) -> bool {
    layout.starts_with('{')
}

#[must_use]
pub fn top_level(program: &Block) -> Vec<Rc<Source>> {
    program
        .iter()
        .filter_map(|(_, stmt)| match stmt {
            AstStmt::Let(
                name,
                _,
                crate::parser::Expr::Function {
                    params,
                    param_types,
                    defaults,
                    returns,
                    body,
                    ..
                },
            ) => Some(Rc::new(Source {
                name: name.clone(),
                params: params.clone(),
                param_types: param_types.clone(),
                defaults: defaults.clone(),
                returns: returns.clone(),
                looping: has_loop(body),
                body: Arc::clone(body),
                captures: Vec::new(),
            })),
            _ => None,
        })
        .collect()
}

#[must_use]
pub fn defines(program: &Block, name: &str) -> bool {
    program
        .iter()
        .any(|(_, stmt)| matches!(stmt, AstStmt::Let(defined, _, _) if defined == name))
}

#[must_use]
pub fn struct_layouts(program: &Block) -> Vec<(String, Vec<(String, Kind)>)> {
    let mut out = Vec::new();
    for (_, stmt) in program {
        if let AstStmt::Struct(decl) = stmt {
            let mut fields = Vec::new();
            let mut flat = true;
            for (name, ty) in &decl.fields {
                if matches!(ty.plain(), Type::List(_)) {
                    flat = false;
                    continue;
                }
                match kind_of(Some(ty), &[]) {
                    Ok(kind) => fields.push((name.clone(), kind)),
                    Err(_) => flat = false,
                }
            }
            if flat && !fields.is_empty() {
                out.push((decl.name.clone(), fields));
            }
        }
    }
    out
}
