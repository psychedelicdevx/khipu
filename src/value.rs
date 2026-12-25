use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use crate::compiler::Proto;
use crate::gc::{self, Tracked};
use crate::map::{Map, Set};
use crate::parser::{Expr, Op};
use crate::places;
use crate::task::{self, Channel};

thread_local! {
    static WORK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[inline]
pub fn charge(units: usize) {
    WORK.set(WORK.get().wrapping_add(units as u64));
}

#[must_use]
pub fn charged() -> u64 {
    WORK.get()
}

pub fn append_text(text: &mut Rc<String>, more: &str) {
    if Rc::strong_count(text) > 1 {
        charge(text.len());
    }
    charge(more.len());
    let known = places::take(text);
    Rc::make_mut(text).push_str(more);
    if let Some(known) = known {
        known.grown(text, more);
    }
}

pub type NativeFn = fn(&[Value]) -> Result<Value, String>;
pub type Fields = Vec<(Rc<str>, Value)>;
pub type Cell = Rc<RefCell<Value>>;
pub type Shape = Rc<[Rc<str>]>;

pub struct Record {
    pub shape: Shape,
    pub values: Vec<Value>,
}

impl Record {
    #[must_use]
    pub fn from_fields(fields: Fields) -> Record {
        let (names, values): (Vec<Rc<str>>, Vec<Value>) = fields.into_iter().unzip();
        Record {
            shape: names.into(),
            values,
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.values.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    #[must_use]
    pub fn position(&self, name: &str) -> Option<usize> {
        self.shape.iter().position(|field| &**field == name)
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<Value> {
        self.values.get(self.position(name)?).cloned()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Rc<str>, &Value)> {
        self.shape.iter().zip(&self.values)
    }
}

#[derive(Default)]
pub struct FieldCache(RefCell<Option<(Shape, u32)>>);

impl FieldCache {
    #[inline]
    pub fn known(&self, shape: &Shape) -> Option<usize> {
        match &*self.0.borrow() {
            Some((cached, at)) if Rc::ptr_eq(cached, shape) => Some(*at as usize),
            _ => None,
        }
    }

    pub fn constant(&self, shape: &Shape, name: &str) -> Option<usize> {
        if let Some((cached, at)) = &*self.0.borrow()
            && Rc::ptr_eq(cached, shape)
        {
            return Some(*at as usize);
        }
        self.position(shape, name)
    }

    pub fn position(&self, shape: &Shape, name: &str) -> Option<usize> {
        if let Some((cached, at)) = &*self.0.borrow()
            && Rc::ptr_eq(cached, shape)
            && &*shape[*at as usize] == name
        {
            return Some(*at as usize);
        }
        charge(shape.len());
        let at = shape.iter().position(|field| &**field == name)?;
        *self.0.borrow_mut() = Some((Rc::clone(shape), at as u32));
        Some(at)
    }
}

#[derive(Clone)]
pub enum List {
    Values(Vec<Value>),
    Numbers(Vec<f64>),
    Bools(Vec<bool>),
    Range(i64, i64),
}

impl Default for List {
    fn default() -> Self {
        List::Numbers(Vec::new())
    }
}

impl List {
    #[must_use]
    pub fn from_values(values: Vec<Value>) -> List {
        if values.iter().all(|v| matches!(v, Value::Number(_))) {
            return List::Numbers(
                values
                    .iter()
                    .map(|v| if let Value::Number(n) = v { *n } else { 0.0 })
                    .collect(),
            );
        }
        if !values.is_empty() && values.iter().all(|v| matches!(v, Value::Bool(_))) {
            return List::Bools(
                values
                    .iter()
                    .map(|v| matches!(v, Value::Bool(true)))
                    .collect(),
            );
        }
        List::Values(values)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            List::Values(items) => items.len(),
            List::Numbers(items) => items.len(),
            List::Bools(items) => items.len(),
            List::Range(start, end) => end.saturating_sub(*start).max(0) as usize,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn get(&self, at: usize) -> Option<Value> {
        match self {
            List::Values(items) => items.get(at).cloned(),
            List::Numbers(items) => items.get(at).map(|n| Value::Number(*n)),
            List::Bools(items) => items.get(at).map(|b| Value::Bool(*b)),
            List::Range(start, _) => {
                (at < self.len()).then(|| Value::Number((start + at as i64) as f64))
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Value> + '_ {
        (0..self.len()).map(move |at| self.get(at).unwrap_or(Value::None))
    }

    #[must_use]
    pub fn to_vec(&self) -> Vec<Value> {
        self.iter().collect()
    }

    #[must_use]
    pub fn values(&self) -> Cow<'_, [Value]> {
        match self {
            List::Values(items) => Cow::Borrowed(items),
            other => Cow::Owned(other.to_vec()),
        }
    }

    #[must_use]
    pub fn part(&self, start: usize, end: usize) -> List {
        match self {
            List::Values(items) => List::from_values(items[start..end].to_vec()),
            List::Numbers(items) => List::Numbers(items[start..end].to_vec()),
            List::Bools(items) => {
                List::from_values(items[start..end].iter().map(|b| Value::Bool(*b)).collect())
            }
            List::Range(first, _) => List::Range(first + start as i64, first + end as i64),
        }
    }

    pub fn visit(&self, visit: &mut impl FnMut(&Value)) {
        if let List::Values(items) = self {
            items.iter().for_each(visit);
        }
    }

    fn widen(&mut self) -> &mut Vec<Value> {
        if !matches!(self, List::Values(_)) {
            charge(self.len());
            *self = List::Values(self.to_vec());
        }
        match self {
            List::Values(items) => items,
            _ => unreachable!("widened above"),
        }
    }

    pub fn push(&mut self, value: Value) {
        match (&mut *self, &value) {
            (List::Numbers(items), Value::Number(n)) => items.push(*n),
            (List::Bools(items), Value::Bool(b)) => items.push(*b),
            (List::Numbers(items), Value::Bool(b)) if items.is_empty() => {
                *self = List::Bools(vec![*b]);
            }
            (List::Values(items), _) => items.push(value),
            _ => self.widen().push(value),
        }
    }

    pub fn set(&mut self, at: usize, value: Value) {
        match (&mut *self, &value) {
            (List::Numbers(items), Value::Number(n)) => items[at] = *n,
            (List::Bools(items), Value::Bool(b)) => items[at] = *b,
            (List::Values(items), _) => items[at] = value,
            _ => self.widen()[at] = value,
        }
    }

    pub fn pop(&mut self) -> Option<Value> {
        match self {
            List::Values(items) => items.pop(),
            List::Numbers(items) => items.pop().map(Value::Number),
            List::Bools(items) => items.pop().map(Value::Bool),
            List::Range(..) => self.widen().pop(),
        }
    }

    pub fn insert(&mut self, at: usize, value: Value) {
        match (&mut *self, &value) {
            (List::Numbers(items), Value::Number(n)) => items.insert(at, *n),
            (List::Bools(items), Value::Bool(b)) => items.insert(at, *b),
            (List::Values(items), _) => items.insert(at, value),
            _ => self.widen().insert(at, value),
        }
    }

    pub fn remove(&mut self, at: usize) -> Value {
        match self {
            List::Values(items) => items.remove(at),
            List::Numbers(items) => Value::Number(items.remove(at)),
            List::Bools(items) => Value::Bool(items.remove(at)),
            List::Range(..) => self.widen().remove(at),
        }
    }

    #[must_use]
    pub fn numbers(&self) -> Option<Vec<f64>> {
        match self {
            List::Numbers(items) => Some(items.clone()),
            List::Range(start, end) => {
                Some((*start..(*end).max(*start)).map(|n| n as f64).collect())
            }
            _ => None,
        }
    }
}

#[derive(Clone)]
pub enum Value {
    Number(f64),
    Bool(bool),
    None,
    Str(Rc<String>),
    Bytes(Rc<Vec<u8>>),
    List(Rc<RefCell<List>>),
    Record(Rc<RefCell<Record>>),
    Function(Rc<Closure>),
    Native(&'static Native),
    Cell(Cell),
    StructDef(Rc<StructDef>),
    Instance(Rc<Instance>),
    EnumDef(Rc<EnumDef>),
    Enum(Rc<EnumValue>),
    Channel(Arc<Channel>),
    Map(Rc<RefCell<Map>>),
    Set(Rc<RefCell<Set>>),
}

macro_rules! natives {
    ($missing:literal, $($name:literal => $function:ident,)*) => {
        pub static NATIVES: &[$crate::value::Native] = &[$($crate::value::Native {
            name: $name,
            #[cfg(not(target_arch = "wasm32"))]
            function: native::$function,
            #[cfg(target_arch = "wasm32")]
            function: |_| Err($missing.to_string()),
        },)*];
    };
}
pub(crate) use natives;

pub struct Native {
    pub name: &'static str,
    pub function: NativeFn,
}

impl Native {
    #[inline]
    pub fn call(&self, args: &[Value]) -> Result<Value, String> {
        if crate::record::on() {
            return crate::record::call(self, args);
        }
        (self.function)(args)
    }
}

pub type Defaults = Arc<[(String, Expr)]>;

pub struct StructDef {
    pub name: Rc<str>,
    pub fields: Rc<[Rc<str>]>,
    pub defaults: Defaults,
    pub methods: Vec<(Rc<str>, Value)>,
}

pub struct Instance {
    pub def: Rc<StructDef>,
    fields: RefCell<Vec<Value>>,
    lazy: Option<Box<Lazy>>,
}

pub type Make = Box<dyn Fn(&str) -> Value>;

struct Lazy {
    make: Make,
    missing: std::cell::Cell<u64>,
}

impl Instance {
    #[must_use]
    pub fn new(def: Rc<StructDef>, fields: Vec<Value>) -> Instance {
        Instance {
            def,
            fields: RefCell::new(fields),
            lazy: None,
        }
    }

    #[must_use]
    pub fn lazy(def: Rc<StructDef>, make: Make) -> Instance {
        let count = def.fields.len();
        if count > 64 {
            let fields = def.fields.iter().map(|name| make(name)).collect();
            return Instance::new(def, fields);
        }
        Instance {
            def,
            fields: RefCell::new(vec![Value::None; count]),
            lazy: Some(Box::new(Lazy {
                make,
                missing: std::cell::Cell::new(u64::MAX >> (64 - count.max(1))),
            })),
        }
    }

    fn fill(&self, at: usize) {
        let Some(lazy) = &self.lazy else { return };
        let bit = 1u64 << at;
        if lazy.missing.get() & bit == 0 {
            return;
        }
        lazy.missing.set(lazy.missing.get() & !bit);
        let value = (lazy.make)(&self.def.fields[at]);
        if let Some(slot) = self.fields.borrow_mut().get_mut(at) {
            *slot = value;
        }
    }

    fn fill_all(&self) {
        if let Some(lazy) = &self.lazy
            && lazy.missing.get() != 0
        {
            (0..self.def.fields.len()).for_each(|at| self.fill(at));
        }
    }

    pub fn field(&self, at: usize) -> Option<Value> {
        self.fill(at);
        self.fields.borrow().get(at).cloned()
    }

    pub fn beyond(&self, name: &str) -> Value {
        let lazy = self.lazy.as_ref();
        lazy.map_or(Value::None, |lazy| (lazy.make)(name))
    }

    pub fn look(&self, at: usize) -> Option<std::cell::Ref<'_, Value>> {
        self.fill(at);
        std::cell::Ref::filter_map(self.fields.borrow(), |fields| fields.get(at)).ok()
    }

    pub fn set(&self, at: usize, value: Value) {
        if let Some(lazy) = &self.lazy {
            lazy.missing.set(lazy.missing.get() & !(1u64 << at));
        }
        self.fields.borrow_mut()[at] = value;
    }

    pub fn fields(&self) -> std::cell::Ref<'_, Vec<Value>> {
        self.fill_all();
        self.fields.borrow()
    }

    pub fn fields_mut(&self) -> std::cell::RefMut<'_, Vec<Value>> {
        self.fill_all();
        if let Some(lazy) = &self.lazy {
            lazy.missing.set(0);
        }
        self.fields.borrow_mut()
    }

    pub fn made_fields(&self) -> &RefCell<Vec<Value>> {
        &self.fields
    }
}

pub struct EnumDef {
    pub name: Rc<str>,
    pub variants: Vec<(Rc<str>, usize)>,
}

pub struct EnumValue {
    pub def: Rc<EnumDef>,
    pub variant: usize,
    pub values: Vec<Value>,
}

pub struct Closure {
    pub proto: Rc<Proto>,
    pub captures: Vec<Cell>,
    pub globals: GlobalStore,
}

#[derive(Default)]
pub struct Globals {
    pub values: Vec<Option<Value>>,
    pub names: Arc<Vec<String>>,
}

pub type GlobalStore = Rc<RefCell<Globals>>;

impl Globals {
    #[must_use]
    pub fn store(self) -> GlobalStore {
        let store = Rc::new(RefCell::new(self));
        gc::track(Tracked::Globals(Rc::downgrade(&store)));
        store
    }
}

impl Value {
    #[must_use]
    pub fn record(fields: Fields) -> Value {
        Value::shaped(Record::from_fields(fields))
    }

    #[must_use]
    pub fn shaped(record: Record) -> Value {
        let record = Rc::new(RefCell::new(record));
        gc::track(Tracked::Record(Rc::downgrade(&record)));
        Value::Record(record)
    }

    #[must_use]
    pub fn closure(closure: Closure) -> Value {
        let closure = Rc::new(closure);
        gc::track(Tracked::Closure(Rc::downgrade(&closure)));
        Value::Function(closure)
    }

    pub fn instance(instance: Instance) -> Value {
        let instance = Rc::new(instance);
        gc::track(Tracked::Instance(Rc::downgrade(&instance)));
        Value::Instance(instance)
    }

    #[must_use]
    pub fn enumeration(value: EnumValue) -> Value {
        let value = Rc::new(value);
        gc::track(Tracked::Enum(Rc::downgrade(&value)));
        Value::Enum(value)
    }

    #[must_use]
    pub fn struct_def(def: StructDef) -> Value {
        let def = Rc::new(def);
        gc::track(Tracked::Struct(Rc::downgrade(&def)));
        Value::StructDef(def)
    }

    #[must_use]
    pub fn cell(value: Value) -> Cell {
        let cell = Rc::new(RefCell::new(value));
        gc::track(Tracked::Cell(Rc::downgrade(&cell)));
        cell
    }

    #[must_use]
    pub fn range(start: i64, end: i64) -> Value {
        Value::from_list(List::Range(start, end))
    }

    #[must_use]
    pub fn from_list(list: List) -> Value {
        let list = Rc::new(RefCell::new(list));
        gc::track(Tracked::List(Rc::downgrade(&list)));
        Value::List(list)
    }

    #[must_use]
    pub fn map(map: Map) -> Value {
        let map = Rc::new(RefCell::new(map));
        gc::track(Tracked::Map(Rc::downgrade(&map)));
        Value::Map(map)
    }

    #[must_use]
    pub fn set(set: Set) -> Value {
        Value::Set(Rc::new(RefCell::new(set)))
    }

    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Number(_) => "number",
            Value::Bool(_) => "bool",
            Value::None => "none",
            Value::Str(_) => "string",
            Value::Bytes(_) => "bytes",
            Value::List(_) => "list",
            Value::Record(_) => "record",
            Value::Function(_) | Value::Native(..) => "function",
            Value::Cell(_) => "cell",
            Value::StructDef(_) => "struct type",
            Value::Instance(_) => "struct",
            Value::EnumDef(_) => "enum type",
            Value::Enum(_) => "enum",
            Value::Channel(_) => "channel",
            Value::Map(_) => "map",
            Value::Set(_) => "set",
        }
    }

    #[must_use]
    pub fn list(items: Vec<Value>) -> Value {
        charge(items.len());
        Value::from_list(List::from_values(items))
    }

    #[must_use]
    pub fn str(text: &str) -> Value {
        Value::text(text.to_string())
    }

    #[must_use]
    pub fn text(text: String) -> Value {
        charge(text.len());
        Value::Str(Rc::new(text))
    }
}

pub(crate) fn expected(what: &str, want: &str, found: &str) -> String {
    format!("{what} needs {want}, got {found}")
}

pub(crate) fn expect_text<'a>(value: &'a Value, what: &str) -> Result<&'a str, String> {
    let text = expect_str(value, what)?;
    charge(text.len());
    Ok(text)
}

pub(crate) fn expect_str<'a>(value: &'a Value, what: &str) -> Result<&'a str, String> {
    match value {
        Value::Str(text) => Ok(text),
        other => Err(expected(what, "a string", other.type_name())),
    }
}

pub(crate) fn expect_number(value: &Value, what: &str) -> Result<f64, String> {
    match value {
        Value::Number(n) => Ok(*n),
        other => Err(expected(what, "a number", other.type_name())),
    }
}

pub const MAX_DEPTH: usize = 200;

thread_local! {
    static DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static TOO_DEEP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SHOWING: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

pub(crate) struct Showing;

impl Showing {
    pub(crate) fn enter(address: usize) -> Option<Showing> {
        SHOWING.with(|showing| {
            let mut showing = showing.borrow_mut();
            if showing.contains(&address) {
                return None;
            }
            showing.push(address);
            Some(Showing)
        })
    }
}

impl Drop for Showing {
    fn drop(&mut self) {
        SHOWING.with(|showing| {
            showing.borrow_mut().pop();
        });
    }
}

pub(crate) fn address_of(value: &Value) -> Option<usize> {
    Some(match value {
        Value::List(rc) => Rc::as_ptr(rc).cast::<u8>() as usize,
        Value::Record(rc) => Rc::as_ptr(rc).cast::<u8>() as usize,
        Value::Instance(rc) => Rc::as_ptr(rc).cast::<u8>() as usize,
        Value::Map(rc) => Rc::as_ptr(rc).cast::<u8>() as usize,
        _ => return None,
    })
}

pub fn compare_equal(a: &Value, b: &Value) -> Result<Option<bool>, String> {
    TOO_DEEP.set(false);
    let same = equal(a, b);
    if TOO_DEEP.replace(false) {
        return Err(format!(
            "cannot compare values nested more than {MAX_DEPTH} levels deep, does one contain itself?"
        ));
    }
    Ok(same)
}

pub struct Nesting;

impl Nesting {
    #[must_use]
    pub fn enter() -> Option<Nesting> {
        let depth = DEPTH.get();
        if depth >= MAX_DEPTH {
            TOO_DEEP.set(true);
            return None;
        }
        DEPTH.set(depth + 1);
        Some(Nesting)
    }
}

impl Drop for Nesting {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get().saturating_sub(1));
    }
}

fn comma(at: usize) -> &'static str {
    if at == 0 { "" } else { ", " }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let nested = matches!(
            self,
            Value::List(_)
                | Value::Record(_)
                | Value::Instance(_)
                | Value::Enum(_)
                | Value::Map(_)
                | Value::Set(_)
        );
        let guard = Nesting::enter();
        if guard.is_none() && nested {
            return write!(f, "...");
        }
        let showing = address_of(self).map(Showing::enter);
        if matches!(showing, Some(None)) {
            return write!(f, "...");
        }
        match self {
            Value::Number(n) => write_number(f, *n),
            Value::Bool(b) => write!(f, "{b}"),
            Value::None => write!(f, "none"),
            Value::Str(s) => write!(f, "{s}"),
            Value::Bytes(bytes) => write!(f, "<{} bytes>", bytes.len()),
            Value::List(items) => {
                write!(f, "[")?;
                for (at, item) in items.borrow().iter().enumerate() {
                    write!(f, "{}{item:?}", comma(at))?;
                }
                write!(f, "]")
            }
            Value::Record(fields) => {
                write!(f, "{{")?;
                for (at, (name, value)) in fields.borrow().iter().enumerate() {
                    write!(f, "{}{name}: {value:?}", comma(at))?;
                }
                write!(f, "}}")
            }
            Value::Function(closure) => write!(f, "<fn {}>", closure.proto.label()),
            Value::Native(native) => write!(f, "<fn {}>", native.name),
            Value::Cell(cell) => write!(f, "{}", cell.borrow()),
            Value::StructDef(def) => write!(f, "<struct {}>", def.name),
            Value::EnumDef(def) => write!(f, "<enum {}>", def.name),
            Value::Channel(_) => write!(f, "<channel>"),
            Value::Map(map) if map.borrow().is_empty() => write!(f, "[:]"),
            Value::Map(map) => {
                write!(f, "[")?;
                for (at, (key, value)) in map.borrow().iter().enumerate() {
                    write!(f, "{}{key:?}: {value:?}", comma(at))?;
                }
                write!(f, "]")
            }
            Value::Set(set) => {
                write!(f, "Set.from([")?;
                for (at, item) in set.borrow().keys().enumerate() {
                    write!(f, "{}{item:?}", comma(at))?;
                }
                write!(f, "])")
            }
            Value::Instance(instance) => {
                write!(f, "{} {{ ", instance.def.name)?;
                let names = instance.def.fields.iter();
                for (at, (name, value)) in names.zip(instance.fields().iter()).enumerate() {
                    write!(f, "{}{name}: {value:?}", comma(at))?;
                }
                write!(f, " }}")
            }
            Value::Enum(value) => {
                let (variant, _) = &value.def.variants[value.variant];
                write!(f, "{}.{variant}", value.def.name)?;
                if !value.values.is_empty() {
                    write!(f, "(")?;
                    for (at, value) in value.values.iter().enumerate() {
                        write!(f, "{}{value:?}", comma(at))?;
                    }
                    write!(f, ")")?;
                }
                Ok(())
            }
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Value::Str(s) => write!(f, "{s:?}"),
            other => write!(f, "{other}"),
        }
    }
}

struct Cut {
    text: String,
    left: usize,
}

impl fmt::Write for Cut {
    fn write_str(&mut self, more: &str) -> fmt::Result {
        for c in more.chars() {
            if self.left == 0 {
                return Err(fmt::Error);
            }
            self.left -= 1;
            self.text.push(c);
        }
        Ok(())
    }
}

#[must_use]
pub fn brief(value: impl fmt::Display) -> String {
    let mut cut = Cut {
        text: String::new(),
        left: 60,
    };
    if fmt::write(&mut cut, format_args!("{value}")).is_err() {
        cut.text.push_str("...");
    }
    cut.text
}

pub fn write_number(out: &mut impl fmt::Write, n: f64) -> fmt::Result {
    if n.fract() != 0.0 || n.abs() >= 1e15 || (n == 0.0 && n.is_sign_negative()) {
        return write!(out, "{n}");
    }
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut rest = (n as i64).unsigned_abs();
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    if n < 0.0 {
        at -= 1;
        digits[at] = b'-';
    }
    digits[at..]
        .iter()
        .try_for_each(|&digit| out.write_char(char::from(digit)))
}

#[must_use]
pub fn equal(a: &Value, b: &Value) -> Option<bool> {
    let _guard = Nesting::enter()?;
    if matches!(a, Value::Record(_) | Value::Instance(_) | Value::Enum(_)) {
        charge(1);
    }
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => Some(x == y),
        (Value::Bool(x), Value::Bool(y)) => Some(x == y),
        (Value::Str(x), Value::Str(y)) => {
            if x.len() == y.len() {
                charge(x.len());
            }
            Some(x == y)
        }
        (Value::List(x), Value::List(y)) => {
            if Rc::ptr_eq(x, y) {
                return Some(true);
            }
            let (x, y) = (x.borrow(), y.borrow());
            let mut compared = 0;
            let same = x.len() == y.len()
                && x.iter().zip(y.iter()).all(|(a, b)| {
                    compared += 1;
                    equal(&a, &b).unwrap_or(false)
                });
            charge(compared);
            Some(same)
        }
        (Value::Record(x), Value::Record(y)) => {
            if Rc::ptr_eq(x, y) {
                return Some(true);
            }
            let (x, y) = (x.borrow(), y.borrow());
            let mut places = None;
            Some(
                x.len() == y.len()
                    && x.iter().enumerate().all(|(at, (name, a))| {
                        let at = if y.shape[at] == *name {
                            Some(at)
                        } else {
                            places
                                .get_or_insert_with(|| {
                                    let names = y.shape.iter().map(|name| &**name);
                                    names.zip(0..).collect::<HashMap<&str, usize>>()
                                })
                                .get(&**name)
                                .copied()
                        };
                        at.is_some_and(|at| equal(a, &y.values[at]).unwrap_or(false))
                    }),
            )
        }
        (Value::Instance(x), Value::Instance(y)) => {
            if Rc::ptr_eq(x, y) {
                return Some(true);
            }
            let (xs, ys) = (x.fields(), y.fields());
            Some(
                (Rc::ptr_eq(&x.def, &y.def) || x.def.name == y.def.name)
                    && xs
                        .iter()
                        .zip(ys.iter())
                        .all(|(a, b)| equal(a, b).unwrap_or(false)),
            )
        }
        (Value::Enum(x), Value::Enum(y)) => Some(
            Rc::ptr_eq(x, y)
                || (Rc::ptr_eq(&x.def, &y.def) || x.def.name == y.def.name)
                    && x.variant == y.variant
                    && x.values
                        .iter()
                        .zip(y.values.iter())
                        .all(|(a, b)| equal(a, b).unwrap_or(false)),
        ),
        (Value::Bytes(x), Value::Bytes(y)) => {
            if x.len() == y.len() {
                charge(x.len());
            }
            Some(x == y)
        }
        (Value::Channel(x), Value::Channel(y)) => Some(Arc::ptr_eq(x, y)),
        (Value::Map(x), Value::Map(y)) => {
            if Rc::ptr_eq(x, y) {
                return Some(true);
            }
            let (x, y) = (x.borrow(), y.borrow());
            charge(x.len());
            Some(
                x.len() == y.len()
                    && x.iter().all(|(key, a)| {
                        let b = y.get(key).ok().flatten();
                        b.is_some_and(|b| equal(a, b).unwrap_or(false))
                    }),
            )
        }
        (Value::Set(x), Value::Set(y)) => {
            if Rc::ptr_eq(x, y) {
                return Some(true);
            }
            let (x, y) = (x.borrow(), y.borrow());
            charge(x.len());
            Some(x.len() == y.len() && x.keys().all(|key| y.has(key).unwrap_or(false)))
        }
        (Value::None, other) | (other, Value::None) => Some(matches!(other, Value::None)),
        _ => None,
    }
}

pub fn holds(op: Op, a: &Value, b: &Value) -> Result<bool, String> {
    let same = match (op, a, b) {
        (Op::Equal | Op::NotEqual, Value::Str(x), Value::Str(y)) => {
            if x.len() == y.len() {
                charge(x.len());
            }
            x == y
        }
        (Op::Equal | Op::NotEqual, Value::None, other)
        | (Op::Equal | Op::NotEqual, other, Value::None) => matches!(other, Value::None),
        _ => {
            return match binary(op, a.clone(), b.clone())? {
                Value::Bool(holds) => Ok(holds),
                _ => Err("internal error: comparison did not give true or false".to_string()),
            };
        }
    };
    Ok(same == matches!(op, Op::Equal))
}

pub fn binary(op: Op, a: Value, b: Value) -> Result<Value, String> {
    use Value::{Bool, Number, Str};

    if let Op::Equal | Op::NotEqual = op {
        return match compare_equal(&a, &b)? {
            Some(same) => Ok(Bool(same == matches!(op, Op::Equal))),
            None => Err(mismatch(op, &a, &b)),
        };
    }

    match (op, a, b) {
        (op, Number(x), Number(y)) if BIT_OPS.contains(&op) => bits(op, x, y).map(Number),
        (Op::Add, Number(x), Number(y)) => Ok(Number(x + y)),
        (Op::Add, Str(mut x), Str(y)) => {
            append_text(&mut x, &y);
            Ok(Str(x))
        }
        (Op::Add, a @ Str(_), b) | (Op::Add, a, b @ Str(_)) => Err(format!(
            "cannot use '+' on {} and {}, use \"${{...}}\" to put values inside a string",
            a.type_name(),
            b.type_name()
        )),
        (Op::Sub, Number(x), Number(y)) => Ok(Number(x - y)),
        (Op::Mul, Number(x), Number(y)) => Ok(Number(x * y)),
        (Op::Div, Number(x), Number(y)) => Ok(Number(x / y)),
        (Op::Rem, Number(x), Number(y)) => Ok(Number(x % y)),
        (Op::Less, Number(x), Number(y)) => Ok(Bool(x < y)),
        (Op::LessEqual, Number(x), Number(y)) => Ok(Bool(x <= y)),
        (Op::Greater, Number(x), Number(y)) => Ok(Bool(x > y)),
        (Op::GreaterEqual, Number(x), Number(y)) => Ok(Bool(x >= y)),
        (op, a, b) => Err(mismatch(op, &a, &b)),
    }
}

pub const BIT_OPS: [Op; 6] = [
    Op::BitAnd,
    Op::BitOr,
    Op::BitXor,
    Op::BitNot,
    Op::ShiftLeft,
    Op::ShiftRight,
];
pub const BIT_LIMIT: i64 = 1 << 53;

pub fn bits(op: Op, x: f64, y: f64) -> Result<f64, String> {
    let name = symbol(op);
    let whole = |n: f64| {
        let range = -BIT_LIMIT as f64..BIT_LIMIT as f64;
        if n.fract() != 0.0 {
            return Err(format!(
                "'{name}' needs whole numbers, got {}",
                Value::Number(n)
            ));
        }
        if !range.contains(&n) {
            return Err(format!(
                "'{name}' needs numbers from {} to {}, got {}",
                -BIT_LIMIT,
                BIT_LIMIT - 1,
                Value::Number(n)
            ));
        }
        Ok(n as i64)
    };
    let (a, b) = (whole(x)?, whole(y)?);
    if matches!(op, Op::ShiftLeft | Op::ShiftRight) && !(0..=53).contains(&b) {
        return Err(format!("'{name}' shifts by 0 to 53 places, got {b}"));
    }
    Ok(match op {
        Op::BitAnd => a & b,
        Op::BitOr => a | b,
        Op::ShiftRight => a >> b,
        Op::ShiftLeft => {
            let shifted = i128::from(a) << b;
            if !(-i128::from(BIT_LIMIT)..i128::from(BIT_LIMIT)).contains(&shifted) {
                return Err(format!(
                    "{a} << {b} does not fit, '<<' gives numbers from {} to {}",
                    -BIT_LIMIT,
                    BIT_LIMIT - 1
                ));
            }
            shifted as i64
        }
        _ => a ^ b,
    } as f64)
}

fn mismatch(op: Op, a: &Value, b: &Value) -> String {
    if op == Op::BitNot {
        return format!("cannot use '~' on {}", a.type_name());
    }
    format!(
        "cannot use '{}' on {} and {}",
        symbol(op),
        a.type_name(),
        b.type_name()
    )
}

#[must_use]
pub fn symbol(op: Op) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Rem => "%",
        Op::BitAnd => "&",
        Op::BitOr => "|",
        Op::BitXor => "^",
        Op::BitNot => "~",
        Op::ShiftLeft => "<<",
        Op::ShiftRight => ">>",
        Op::Equal => "==",
        Op::NotEqual => "!=",
        Op::Less => "<",
        Op::LessEqual => "<=",
        Op::Greater => ">",
        Op::GreaterEqual => ">=",
        Op::And => "&&",
        Op::Or => "||",
        Op::Coalesce => "??",
    }
}

pub static NATIVES: [Native; 13] = [
    Native {
        name: "print",
        function: print,
    },
    Native {
        name: "len",
        function: len,
    },
    Native {
        name: "push",
        function: push,
    },
    Native {
        name: "range",
        function: range,
    },
    Native {
        name: "keys",
        function: keys,
    },
    Native {
        name: "assert",
        function: assert,
    },
    Native {
        name: "assert_eq",
        function: assert_eq,
    },
    Native {
        name: "spawn",
        function: task::spawn,
    },
    Native {
        name: "channel",
        function: task::channel,
    },
    Native {
        name: "send",
        function: task::send,
    },
    Native {
        name: "receive",
        function: task::receive,
    },
    Native {
        name: "select#",
        function: task::select,
    },
    Native {
        name: "close",
        function: task::close,
    },
];

fn assert(args: &[Value]) -> Result<Value, String> {
    match args {
        [Value::Bool(true)] | [Value::Bool(true), _] => Ok(Value::None),
        [Value::Bool(false)] => Err("assertion failed".to_string()),
        [Value::Bool(false), message] => Err(format!("assertion failed: {message}")),
        [other] | [other, _] => Err(format!("assert needs a bool, got {}", other.type_name())),
        _ => Err("assert expects a condition and an optional message".to_string()),
    }
}

fn assert_eq(args: &[Value]) -> Result<Value, String> {
    let [actual, expected] = arguments::<2>("assert_eq", args)?;
    if compare_equal(actual, expected)? == Some(true) {
        return Ok(Value::None);
    }
    Err(crate::differ::difference(actual, expected))
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    pub static OUTPUT: RefCell<String> = const { RefCell::new(String::new()) };
}

fn print(args: &[Value]) -> Result<Value, String> {
    let parts: Vec<String> = args.iter().map(Value::to_string).collect();
    #[cfg(not(target_arch = "wasm32"))]
    crate::log::catch_up();
    #[cfg(not(target_arch = "wasm32"))]
    println!("{}", parts.join(" "));
    #[cfg(target_arch = "wasm32")]
    OUTPUT.with(|output| {
        let mut output = output.borrow_mut();
        output.push_str(&parts.join(" "));
        output.push('\n');
    });
    Ok(Value::None)
}

fn arguments<'a, const N: usize>(name: &str, args: &'a [Value]) -> Result<&'a [Value; N], String> {
    args.try_into().map_err(|_| {
        format!(
            "{name} expects {N} argument{}, got {}",
            if N == 1 { "" } else { "s" },
            args.len()
        )
    })
}

fn len(args: &[Value]) -> Result<Value, String> {
    match arguments::<1>("len", args)? {
        [Value::List(items)] => Ok(Value::Number(items.borrow().len() as f64)),
        [Value::Str(s)] => Ok(Value::Number(places::count(s) as f64)),
        [Value::Bytes(bytes)] => Ok(Value::Number(bytes.len() as f64)),
        [Value::Record(fields)] => Ok(Value::Number(fields.borrow().len() as f64)),
        [Value::Map(map)] => Ok(Value::Number(map.borrow().len() as f64)),
        [Value::Set(set)] => Ok(Value::Number(set.borrow().len() as f64)),
        [other] => Err(format!(
            "len needs a list, a map, a set, a string, bytes or a record, got {}",
            other.type_name()
        )),
    }
}

fn push(args: &[Value]) -> Result<Value, String> {
    match arguments::<2>("push", args)? {
        [Value::List(items), value] => {
            items.borrow_mut().push(value.clone());
            Ok(Value::None)
        }
        [other, _] => Err(format!("push needs a list, got {}", other.type_name())),
    }
}

fn range(args: &[Value]) -> Result<Value, String> {
    let (start, end) = match args {
        [Value::Number(end)] => (0.0, *end),
        [Value::Number(start), Value::Number(end)] => (*start, *end),
        _ => {
            return Err(
                "range expects one or two numbers: range(end) or range(start, end)".to_string(),
            );
        }
    };
    if start.fract() != 0.0 || end.fract() != 0.0 {
        return Err("range needs whole numbers".to_string());
    }
    Ok(Value::range(start as i64, end as i64))
}

fn keys(args: &[Value]) -> Result<Value, String> {
    match arguments::<1>("keys", args)? {
        [Value::Record(fields)] => {
            let names = fields
                .borrow()
                .iter()
                .map(|(name, _)| Value::str(name))
                .collect();
            Ok(Value::list(names))
        }
        [other] => Err(format!("keys needs a record, got {}", other.type_name())),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn values_stay_small() {
        assert_eq!(std::mem::size_of::<super::Value>(), 16);
    }

    #[test]
    fn native_arguments_name_what_was_expected_and_found() {
        use super::{Value, expect_number, expect_text};
        assert_eq!(expect_text(&Value::str("hi"), "upper").unwrap(), "hi");
        assert_eq!(
            expect_text(&Value::Number(2.0), "upper").unwrap_err(),
            "upper needs a string, got number"
        );
        assert_eq!(
            expect_number(&Value::Number(2.0), "math.sqrt").unwrap(),
            2.0
        );
        assert_eq!(
            expect_number(&Value::Bool(true), "math.sqrt").unwrap_err(),
            "math.sqrt needs a number, got bool"
        );
    }
}
