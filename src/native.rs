use std::cell::{Cell, Ref, RefCell, RefMut};
use std::collections::HashMap;
use std::rc::Rc;

use crate::compiler::Proto;
use crate::kernel::{
    self, Builtins, ClosureVar, Elem, Guard, Kernel, Kind, LoopSource, Slot, Source,
};
use crate::value::{Closure, GlobalStore, Instance, List, Record, Shape, StructDef, Value};

pub const MAX_DEPTH: u32 = 10_000;
pub const LEFT: f64 = 1.0;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Turns {
    pub again: u64,
    pub next: f64,
    pub end: f64,
}

type Loop<'a> = Option<&'a mut Turns>;

const CALLS_BEFORE_COMPILING: u32 = if cfg!(test) { 64 } else { 1_024 };

#[derive(Clone, Copy)]
pub struct Native {
    pub target: Target,
    pub kernel: &'static Kernel,
    pub arity: u8,
    pub bool_params: u16,
    pub plain: bool,
    pub returns: Kind,
    pub shape: Option<&'static Shape>,
    pub generation: u32,
    pub bindings: &'static [Binding],
}

pub struct Binding {
    slot: u32,
    name: String,
    proto: Option<Rc<Proto>>,
}

fn bound(native: &Native, store: &GlobalStore) -> bool {
    let globals = store.borrow();
    native.bindings.iter().all(|binding| {
        match (globals.values.get(binding.slot as usize), &binding.proto) {
            (Some(Some(Value::Function(callee))), Some(proto)) => Rc::ptr_eq(&callee.proto, proto),
            (Some(Some(Value::Native(native))), None) => native.name == binding.name,
            _ => false,
        }
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub type Target = crate::jit::Entry;
#[cfg(target_arch = "wasm32")]
pub type Target = u32;

#[derive(Clone, Copy)]
pub enum Tier {
    Counting(u32),
    Rejected(u32),
    Native(Native),
}

impl Default for Tier {
    fn default() -> Self {
        Tier::Counting(0)
    }
}

#[derive(Clone, Copy, Default)]
pub enum Woven {
    #[default]
    Unknown,
    Never,
    Upto(usize, f64, [Option<Native>; 3]),
}

const ENTRY: f64 = 200.0;
const CREDIT: f64 = 20.0 * ENTRY;

const MAX_COMPILES: u32 = 2_000;

thread_local! {
    static GENERATION: Cell<u32> = const { Cell::new(0) };
    static INSTALLS: Cell<u32> = const { Cell::new(0) };
}

#[cfg(test)]
static COMPILED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
pub fn wove(owner: &str, copies: usize) -> bool {
    COMPILED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|name| {
            name.starts_with(&format!("{owner}\u{0}")) && name.ends_with(&format!("\u{0}x{copies}"))
        })
}

#[cfg(test)]
pub fn compiled(owner: &str) -> bool {
    COMPILED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .any(|name| name == owner || name.starts_with(&format!("{owner}\u{0}")))
}

#[must_use]
pub fn installed() -> bool {
    INSTALLS.get() > 0
}

pub fn invalidate() {
    GENERATION.set(GENERATION.get() + 1);
}

#[inline]
#[must_use]
pub fn entry(closure: &Closure) -> Option<Native> {
    let generation = GENERATION.get();
    match closure.proto.tier.get() {
        Tier::Native(native)
            if native.generation == generation && bound(&native, &closure.globals) =>
        {
            Some(native)
        }
        Tier::Rejected(when) if when == generation => None,
        Tier::Counting(count) => counted(closure, count + 1, generation),
        Tier::Native(_) | Tier::Rejected(_) => counted(closure, 1, generation),
    }
}

#[inline(never)]
fn counted(closure: &Closure, count: u32, generation: u32) -> Option<Native> {
    let proto = &closure.proto;
    let source = proto.source.as_ref()?;
    if count < CALLS_BEFORE_COMPILING && !source.looping {
        proto.tier.set(Tier::Counting(count));
        return None;
    }
    if !closure.captures.is_empty() {
        proto.tier.set(Tier::Rejected(generation));
        return None;
    }
    let native = attempt(closure, generation);
    proto.tier.set(match native {
        Some(native) => Tier::Native(native),
        None => Tier::Rejected(generation),
    });
    native
}

fn names_are_kept(globals: &crate::value::Globals) -> bool {
    globals.names.iter().any(|name| name.starts_with('#'))
}

struct Lookup<'a> {
    store: &'a crate::value::GlobalStore,
    globals: std::cell::Ref<'a, crate::value::Globals>,
    protos: RefCell<HashMap<String, Rc<Proto>>>,
    in_library: bool,
}

impl<'a> Lookup<'a> {
    fn new(closure: &'a Closure) -> Self {
        Lookup {
            store: &closure.globals,
            globals: closure.globals.borrow(),
            protos: RefCell::default(),
            in_library: closure.proto.builtin,
        }
    }

    fn slot(&self, name: &str) -> Option<usize> {
        crate::library::slot(&self.globals.names, name, self.in_library)
    }

    fn builtins(&self) -> Builtins {
        let is = |name: &str| {
            self.slot(name).is_some_and(|slot| {
                matches!(&self.globals.values[slot], Some(Value::Native(native)) if native.name == name)
            })
        };
        Builtins {
            range: is("range"),
            len: is("len"),
            push: is("push"),
        }
    }

    fn kind(&self, name: &str) -> Option<Kind> {
        let slot = self.slot(name)?;
        match &self.globals.values[slot] {
            Some(Value::Number(_)) => Some(Kind::Num),
            Some(Value::Bool(_)) => Some(Kind::Bool),
            _ => None,
        }
    }

    fn slots(&self, kernels: &mut [Kernel]) -> Option<()> {
        for kernel in kernels {
            kernel.slots = kernel
                .globals
                .iter()
                .map(|(slot, _)| match slot {
                    Slot::Global(name) => {
                        let slot = self.slot(name)?;
                        Some(slot as u32)
                    }
                    Slot::Captured(_, at) => Some(*at),
                })
                .collect::<Option<_>>()?;
            if let Kind::Struct(index) = kernel.signature.returns {
                let name = &kernel.layouts[index as usize].0;
                let slot = self.slot(name);
                kernel.returned = slot.map(|slot| slot as u32);
            }
        }
        Some(())
    }

    fn bindings(&self, builtins: Builtins) -> Vec<Binding> {
        let mut bindings: Vec<Binding> = self
            .protos
            .borrow()
            .iter()
            .filter_map(|(name, proto)| {
                Some(Binding {
                    slot: self.slot(name)? as u32,
                    name: name.clone(),
                    proto: Some(Rc::clone(proto)),
                })
            })
            .collect();
        for (name, used) in [
            ("range", builtins.range),
            ("len", builtins.len),
            ("push", builtins.push),
        ] {
            if let Some(slot) = self.slot(name).filter(|_| used) {
                bindings.push(Binding {
                    slot: slot as u32,
                    name: name.to_string(),
                    proto: None,
                });
            }
        }
        bindings
    }

    fn find(&self, name: &str) -> Option<Rc<Source>> {
        let slot = self.slot(name)?;
        let Some(Value::Function(callee)) = &self.globals.values[slot] else {
            return None;
        };
        if !callee.captures.is_empty()
            || !callee.proto.top_level
            || callee.proto.builtin != self.in_library && names_are_kept(&self.globals)
            || !Rc::ptr_eq(&callee.globals, self.store)
        {
            return None;
        }
        let source = callee.proto.source.clone()?;
        self.protos
            .borrow_mut()
            .insert(name.to_string(), Rc::clone(&callee.proto));
        Some(source)
    }
}

fn returned_shape(kernel: &Kernel) -> Option<&'static Shape> {
    let Kind::Struct(index) = kernel.signature.returns else {
        return None;
    };
    let (name, layout) = &kernel.layouts[index as usize];
    kernel::is_record(name).then(|| {
        let shape = layout.iter().map(|(field, _)| Rc::from(field.as_str()));
        &*Box::leak(Box::new(shape.collect()))
    })
}

fn install(
    kernels: &[kernel::Kernel],
    protos: &HashMap<String, Rc<Proto>>,
    generation: u32,
    bindings: Vec<Binding>,
) -> Option<Vec<Native>> {
    if INSTALLS.get() >= MAX_COMPILES {
        return None;
    }
    let targets = targets(kernels)?;
    let bindings: &'static [Binding] = Box::leak(bindings.into_boxed_slice());
    let mut natives = Vec::with_capacity(kernels.len());
    for (kernel, target) in kernels.iter().zip(targets) {
        let kinds = &kernel.signature.params;
        let native = Native {
            target,
            kernel: Box::leak(Box::new(Kernel {
                leaves: kernels.len() == 1
                    && kernel.loop_vars > 0
                    && kernel.one_level()
                    && kernel.enters_cheaply(),
                ..kernel.clone()
            })),
            arity: kinds.len() as u8,
            bool_params: kinds.iter().enumerate().fold(0, |mask, (at, kind)| {
                mask | (u16::from(*kind == Kind::Bool) << at)
            }),
            plain: kinds
                .iter()
                .all(|kind| matches!(kind, Kind::Num | Kind::Bool)),
            returns: kernel.signature.returns,
            shape: returned_shape(kernel),
            generation,
            bindings,
        };
        let captured = kernel
            .globals
            .iter()
            .any(|(slot, _)| matches!(slot, Slot::Captured(..)));
        if let Some(proto) = kernel.called.as_ref().and_then(|name| protos.get(name))
            && !captured
        {
            proto.tier.set(Tier::Native(native));
        }
        natives.push(native);
    }
    INSTALLS.set(INSTALLS.get() + 1);
    #[cfg(test)]
    COMPILED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .extend(kernels.iter().map(|kernel| kernel.name.clone()));
    Some(natives)
}

fn attempt(closure: &Closure, generation: u32) -> Option<Native> {
    let root = closure.proto.source.as_ref()?;
    let lookup = Lookup::new(closure);
    let builtins = lookup.builtins();
    let mut kernels = kernel::group_of(
        root,
        &|name| lookup.find(name),
        &closure.proto.kernel_struct_layouts,
        builtins,
        &|name| lookup.kind(name),
    )
    .ok()?;
    lookup.slots(&mut kernels)?;
    let bindings = lookup.bindings(builtins);
    let protos = lookup.protos.into_inner();
    install(&kernels, &protos, generation, bindings)?
        .into_iter()
        .next()
}

fn closure_var(
    closure: &Closure,
    var: usize,
    name: &str,
    value: &Value,
) -> Option<(ClosureVar, Guard)> {
    let Value::Function(callee) = value else {
        return None;
    };
    if !Rc::ptr_eq(&callee.globals, &closure.globals)
        || callee.proto.builtin != closure.proto.builtin
            && names_are_kept(&closure.globals.borrow())
    {
        return None;
    }
    let source = callee.proto.source.clone()?;
    if source.captures.len() != callee.captures.len() {
        return None;
    }
    let kinds = callee
        .captures
        .iter()
        .map(|cell| match &*cell.try_borrow().ok()? {
            Value::Number(_) => Some(Kind::Num),
            Value::Bool(_) => Some(Kind::Bool),
            _ => None,
        })
        .collect();
    let var = ClosureVar {
        name: name.to_string(),
        var: var as u32,
        source,
        kinds,
    };
    Some((var, Guard(Rc::clone(&callee.proto))))
}

#[must_use]
pub fn refused(source: &LoopSource) -> bool {
    matches!(source.tier.get(), Tier::Rejected(when) if when == GENERATION.get())
}

pub fn loop_entry(closure: &Closure, source: &LoopSource, values: &[Value]) -> Option<Native> {
    let generation = GENERATION.get();
    match source.tier.get() {
        Tier::Native(native) if native.generation == generation => {
            if bound(&native, &closure.globals) {
                return Some(native);
            }
        }
        Tier::Rejected(when) if when == generation => return None,
        Tier::Native(_) | Tier::Rejected(_) | Tier::Counting(_) => {}
    }
    let mut layouts = closure.proto.kernel_struct_layouts.clone();
    let mut closures = Vec::new();
    let mut guards = Vec::new();
    let kinds: Option<Vec<Kind>> = values
        .iter()
        .enumerate()
        .map(|(at, value)| match value {
            Value::Function(_) => {
                let (var, guard) = closure_var(closure, at, &source.vars[at].0, value)?;
                if guards
                    .iter()
                    .any(|(_, known): &(u32, Guard)| Rc::ptr_eq(&known.0, &guard.0))
                {
                    return None;
                }
                closures.push(var);
                guards.push((at as u32, guard));
                Some(Kind::Closure)
            }
            Value::Number(_) => Some(Kind::Num),
            Value::Bool(_) => Some(Kind::Bool),
            Value::List(items) => match &*items.try_borrow().ok()? {
                List::Numbers(_) => Some(Kind::List(Elem::Num)),
                List::Bools(_) => Some(Kind::List(Elem::Bool)),
                List::Values(rows) if !rows.is_empty() && rows.iter().all(numbers) => {
                    Some(Kind::List(Elem::List))
                }
                List::Values(items) => {
                    let Some(Value::Instance(first)) = items.first() else {
                        return None;
                    };
                    let same = items.iter().all(|item| {
                        matches!(item, Value::Instance(other) if Rc::ptr_eq(&other.def, &first.def))
                    });
                    let layout = layout_of(first, &layouts)?;
                    same.then_some(Kind::List(Elem::Struct(layout)))
                }
                _ => None,
            },
            Value::Instance(instance) => Some(Kind::Struct(layout_of(instance, &layouts)?)),
            Value::Record(record) => {
                let fields: Vec<(String, Kind)> = record
                    .try_borrow()
                    .ok()?
                    .iter()
                    .filter_map(|(name, value)| match value {
                        Value::Number(_) => Some((name.to_string(), Kind::Num)),
                        Value::Bool(_) => Some((name.to_string(), Kind::Bool)),
                        _ => None,
                    })
                    .collect();
                if fields.is_empty() {
                    return None;
                }
                let layout = kernel::record_layout(&fields);
                let index = if let Some(index) = layouts.iter().position(|known| *known == layout) {
                    index
                } else {
                    layouts.push(layout);
                    layouts.len() - 1
                };
                Some(Kind::Struct(index as u32))
            }
            _ => None,
        })
        .collect();
    let compile = |kinds: &[Kind]| {
        let lookup = Lookup::new(closure);
        let builtins = lookup.builtins();
        let mut kernels = kernel::group_loop(
            source,
            kinds,
            &|name| lookup.find(name),
            &layouts,
            builtins,
            &|name| lookup.kind(name),
            &closures,
        )
        .ok()?;
        lookup.slots(&mut kernels)?;
        kernels[0].closures = guards.clone();
        let bindings = lookup.bindings(builtins);
        let protos = lookup.protos.into_inner();
        install(&kernels, &protos, generation, bindings)?
            .into_iter()
            .next()
    };
    let native = kinds.and_then(|mut kinds| {
        compile(&kinds).or_else(|| {
            let mut retry = false;
            for (kind, value) in kinds.iter_mut().zip(values) {
                if let Value::List(items) = value
                    && matches!(&*items.borrow(), List::Numbers(numbers) if numbers.is_empty())
                {
                    *kind = Kind::List(Elem::Bool);
                    retry = true;
                }
            }
            retry.then(|| compile(&kinds)).flatten()
        })
    });
    source.tier.set(match native {
        Some(native) => Tier::Native(native),
        None => Tier::Rejected(generation),
    });
    native
}

fn layout_of(instance: &Instance, layouts: &[kernel::Layout]) -> Option<u32> {
    let at = layouts
        .iter()
        .position(|layout| has_layout(&instance.def, layout))?;
    Some(at as u32)
}

fn has_layout(def: &StructDef, (name, fields): &kernel::Layout) -> bool {
    *def.name == **name
        && def.fields.len() == fields.len()
        && def
            .fields
            .iter()
            .zip(fields)
            .all(|(known, (field, _))| &**known == field.as_str())
}

fn numbers(value: &Value) -> bool {
    matches!(value, Value::List(row) if row.try_borrow().is_ok_and(|row| matches!(&*row, List::Numbers(_))))
}

#[derive(Default)]
pub struct Held<'a> {
    lists: [Option<RefMut<'a, List>>; 5],
    rows: Vec<Ref<'a, List>>,
    tables: Vec<Vec<[u64; 2]>>,
    items: Vec<Vec<f64>>,
}

#[must_use]
pub fn inner_lists(native: &Native, args: &[Value]) -> Vec<Rc<RefCell<List>>> {
    let mut out = Vec::new();
    if native.plain {
        return out;
    }
    for (arg, kind) in args.iter().zip(&native.kernel.signature.params) {
        if let (Value::List(items), Kind::List(Elem::List)) = (arg, kind)
            && let Ok(items) = items.try_borrow()
            && let List::Values(items) = &*items
        {
            out.extend(items.iter().filter_map(|item| match item {
                Value::List(row) => Some(Rc::clone(row)),
                _ => None,
            }));
        }
    }
    out
}

pub struct Fault {
    pub line: Option<usize>,
    pub message: String,
}

fn cell<'a>(values: &'a [Value], slot: &Slot) -> Option<&'a crate::value::Cell> {
    let Slot::Captured(var, at) = slot else {
        return None;
    };
    match values.get(*var as usize)? {
        Value::Function(closure) => closure.captures.get(*at as usize),
        _ => None,
    }
}

fn load_globals(
    native: &Native,
    store: &GlobalStore,
    values: &[Value],
    buffer: &mut [f64; 16],
) -> Option<()> {
    let globals = store.borrow();
    let mut cells: Vec<&crate::value::Cell> = Vec::new();
    for ((slot, (place, kind)), value) in native
        .kernel
        .slots
        .iter()
        .zip(&native.kernel.globals)
        .zip(buffer.iter_mut())
    {
        *value = match place {
            Slot::Global(_) => scalar(globals.values.get(*slot as usize)?.as_ref()?, *kind)?,
            Slot::Captured(..) => {
                let captured = cell(values, place)?;
                if cells.iter().any(|seen| Rc::ptr_eq(seen, captured)) {
                    return None;
                }
                cells.push(captured);
                scalar(&*captured.try_borrow().ok()?, *kind)?
            }
        };
    }
    Some(())
}

fn scalar(value: &Value, kind: Kind) -> Option<f64> {
    match (value, kind) {
        (Value::Number(n), Kind::Num) => Some(*n),
        (Value::Bool(b), Kind::Bool) => Some(f64::from(*b)),
        _ => None,
    }
}

fn store_globals(native: &Native, store: &GlobalStore, values: &[Value], buffer: &[f64; 16]) {
    let mut globals = store.borrow_mut();
    for ((slot, (place, kind)), value) in native
        .kernel
        .slots
        .iter()
        .zip(&native.kernel.globals)
        .zip(buffer)
    {
        let value = match kind {
            Kind::Bool => Value::Bool(*value != 0.0),
            _ => Value::Number(*value),
        };
        match place {
            Slot::Global(_) => globals.values[*slot as usize] = Some(value),
            Slot::Captured(..) => {
                if let Some(captured) = cell(values, place) {
                    *captured.borrow_mut() = value;
                }
            }
        }
    }
}

#[inline(always)]
fn run_with_globals(
    native: &Native,
    raw: &mut [f64; 16],
    out: Option<&mut [f64; 16]>,
    globals: &GlobalStore,
    values: &[Value],
    depth: u32,
    turns: Loop,
) -> Result<Option<f64>, Fault> {
    if native.kernel.globals.is_empty() {
        return run(native, raw, out, None, depth, turns);
    }
    run_between_globals(native, raw, out, globals, values, depth, turns)
}

#[inline(never)]
fn run_between_globals(
    native: &Native,
    raw: &mut [f64; 16],
    out: Option<&mut [f64; 16]>,
    globals: &GlobalStore,
    values: &[Value],
    depth: u32,
    turns: Loop,
) -> Result<Option<f64>, Fault> {
    let mut buffer = [0.0; 16];
    if load_globals(native, globals, values, &mut buffer).is_none() {
        return Ok(None);
    }
    let outcome = run(native, raw, out, Some(&mut buffer), depth, turns);
    if native.kernel.writes_globals && !matches!(outcome, Ok(None)) {
        store_globals(native, globals, values, &buffer);
    }
    outcome
}

pub fn run_loop(
    native: &Native,
    values: &mut [Value],
    globals: &GlobalStore,
    depth: u32,
    turns: &mut Turns,
) -> Result<Option<bool>, Fault> {
    let guarded = native.kernel.closures.iter().all(|(var, guard)| {
        matches!(values.get(*var as usize), Some(Value::Function(closure))
            if Rc::ptr_eq(&closure.proto, &guard.0) && Rc::ptr_eq(&closure.globals, globals))
    });
    if !guarded {
        return Ok(None);
    }
    let rows = inner_lists(native, values);
    let mut held = Held::default();
    let mut raw = [0.0; 16];
    if arguments(native, values, &rows, &mut held, &mut raw).is_none() {
        return Ok(None);
    }
    let mut out = [0.0; 16];
    let outcome = run_with_globals(
        native,
        &mut raw,
        Some(&mut out),
        globals,
        values,
        depth,
        Some(turns),
    );
    if matches!(outcome, Ok(None)) {
        return Ok(None);
    }
    let tables = std::mem::take(&mut held.items);
    drop(held);
    write_items(native, values, tables);
    let offsets = native.kernel.param_offsets();
    for ((value, kind), slot) in values
        .iter_mut()
        .zip(&native.kernel.signature.params)
        .zip(offsets)
    {
        match kind {
            Kind::Num => *value = Value::Number(raw[slot]),
            Kind::Bool => *value = Value::Bool(raw[slot] != 0.0),
            Kind::List(_) | Kind::Struct(_) | Kind::Closure | Kind::Text | Kind::None => {}
        }
    }
    outcome.map(|left| Some(left == Some(LEFT)))
}

#[must_use]
pub fn weaves(source: &LoopSource, values: &[Value]) -> Option<usize> {
    if let Woven::Unknown = source.woven.get() {
        let copies = plain_kinds(values).and_then(|kinds| kernel::worth_weaving(source, &kinds));
        source.woven.set(match copies {
            Some(copies) => Woven::Upto(copies, CREDIT, [None; 3]),
            None => Woven::Never,
        });
    }
    match source.woven.get() {
        Woven::Upto(copies, ..) => Some(copies),
        Woven::Never | Woven::Unknown => None,
    }
}

fn plain_kinds(values: &[Value]) -> Option<Vec<Kind>> {
    values
        .iter()
        .map(|value| match value {
            Value::Number(_) => Some(Kind::Num),
            Value::Bool(_) => Some(Kind::Bool),
            _ => None,
        })
        .collect()
}

fn woven(source: &LoopSource, values: &[Value], copies: usize) -> Option<Native> {
    let Woven::Upto(most, credit, mut natives) = source.woven.get() else {
        return None;
    };
    let at = copies.trailing_zeros() as usize;
    if natives[at].is_none() {
        let kinds = plain_kinds(&values[..values.len() / copies])?;
        let kernel = kernel::weave(source, &kinds, copies).ok()?;
        natives[at] = install(&[kernel], &HashMap::new(), 0, Vec::new())?.pop();
        source.woven.set(Woven::Upto(most, credit, natives));
    }
    natives[at]
}

pub fn run_woven(source: &LoopSource, values: &mut [Value], copies: usize) -> Option<u32> {
    let mut raw = [0.0; 16];
    let mut out = [0.0; 16];
    let ran = woven(source, values, copies).and_then(|native| {
        plain_arguments(&native, values, &mut raw)?;
        run(&native, &mut raw, Some(&mut out), None, 0, None).ok()?
    });
    let Some(state) = ran else {
        source.woven.set(Woven::Never);
        return None;
    };
    for (value, raw) in values.iter_mut().zip(raw) {
        *value = match value {
            Value::Bool(_) => Value::Bool(raw != 0.0),
            _ => Value::Number(raw),
        };
    }
    let (left, going) = ((state / 16.0).floor(), state % 16.0);
    if let Woven::Upto(most, credit, natives) = source.woven.get() {
        let credit = (credit + f64::from(kernel::ROUND) - left - ENTRY).min(CREDIT);
        source.woven.set(if credit < 0.0 {
            Woven::Never
        } else {
            Woven::Upto(most, credit, natives)
        });
    }
    Some(going as u32)
}

pub fn call(
    native: &Native,
    args: &[Value],
    globals: &GlobalStore,
    depth: u32,
) -> Result<Option<Value>, Fault> {
    if !native.plain {
        return call_with_lists(native, args, globals, depth);
    }
    let mut raw = [0.0; 16];
    if plain_arguments(native, args, &mut raw).is_none() {
        return Ok(None);
    }
    enter(native, &mut raw, args, globals, depth)
}

#[inline(never)]
fn call_with_lists(
    native: &Native,
    args: &[Value],
    globals: &GlobalStore,
    depth: u32,
) -> Result<Option<Value>, Fault> {
    let rows = inner_lists(native, args);
    let mut held = Held::default();
    let mut raw = [0.0; 16];
    if arguments(native, args, &rows, &mut held, &mut raw).is_none() {
        return Ok(None);
    }
    enter(native, &mut raw, args, globals, depth)
}

#[inline(always)]
fn enter(
    native: &Native,
    raw: &mut [f64; 16],
    args: &[Value],
    globals: &GlobalStore,
    depth: u32,
) -> Result<Option<Value>, Fault> {
    let Some(value) = run_with_globals(native, raw, None, globals, &[], depth, None)? else {
        return Ok(None);
    };
    Ok(match native.returns {
        Kind::Num => Some(Value::Number(value)),
        Kind::Bool => Some(Value::Bool(value != 0.0)),
        Kind::None => Some(Value::None),
        Kind::Struct(index) => returned(native, index, raw, args, globals),
        Kind::List(_) | Kind::Closure | Kind::Text => unreachable!("only values are returned"),
    })
}

#[inline(always)]
fn plain_arguments(native: &Native, args: &[Value], raw: &mut [f64; 16]) -> Option<()> {
    if args.len() != native.arity as usize {
        return None;
    }
    for (at, arg) in args.iter().enumerate() {
        let wants_bool = native.bool_params & (1 << at) != 0;
        raw[at] = match (arg, wants_bool) {
            (Value::Number(n), false) => *n,
            (Value::Bool(b), true) => f64::from(*b),
            _ => return None,
        };
    }
    Some(())
}

#[inline]
pub fn arguments<'a>(
    native: &Native,
    args: &'a [Value],
    rows: &'a [Rc<RefCell<List>>],
    held: &mut Held<'a>,
    raw: &mut [f64; 16],
) -> Option<()> {
    if native.plain {
        return plain_arguments(native, args, raw);
    }
    if args.len() != native.arity as usize {
        return None;
    }
    let mut at = 0;
    let mut cursor = 0;
    for (arg, kind) in args.iter().zip(&native.kernel.signature.params) {
        match (arg, kind) {
            (Value::Function(_), Kind::Closure) => {}
            (Value::List(items), Kind::List(Elem::List)) => {
                if at + 3 > raw.len() {
                    return None;
                }
                let list = items.try_borrow().ok()?;
                let List::Values(values) = &*list else {
                    return None;
                };
                let mut table = Vec::with_capacity(values.len());
                for value in values {
                    let held_row = rows.get(cursor)?;
                    cursor += 1;
                    if !matches!(value, Value::List(row) if Rc::ptr_eq(row, held_row)) {
                        return None;
                    }
                    let row = held_row.try_borrow().ok()?;
                    let List::Numbers(numbers) = &*row else {
                        return None;
                    };
                    table.push([numbers.as_ptr() as u64, (numbers.len() as f64).to_bits()]);
                    held.rows.push(row);
                }
                raw[at] = 0.0;
                raw[at + 1] = f64::from_bits(table.as_ptr() as u64);
                raw[at + 2] = values.len() as f64;
                at += 3;
                held.tables.push(table);
                held.rows.push(list);
            }
            (Value::List(items), Kind::List(Elem::Struct(index))) => {
                if at + 3 > raw.len() {
                    return None;
                }
                let table = items_table(&native.kernel.layouts[*index as usize], items, args)?;
                raw[at] = 0.0;
                raw[at + 1] = f64::from_bits(table.as_ptr() as u64);
                raw[at + 2] = (table.len() / native.kernel.layouts[*index as usize].1.len()) as f64;
                at += 3;
                held.items.push(table);
            }
            (Value::Number(n), Kind::Num) => {
                raw[at] = *n;
                at += 1;
            }
            (Value::Bool(b), Kind::Bool) => {
                raw[at] = f64::from(*b);
                at += 1;
            }
            (Value::Record(record), Kind::Struct(index)) => {
                let (name, layout) = &native.kernel.layouts[*index as usize];
                if !kernel::is_record(name) || at + layout.len() > raw.len() {
                    return None;
                }
                let record = record.try_borrow().ok()?;
                for (field, kind) in layout {
                    raw[at] = match (record.get(field)?, kind) {
                        (Value::Number(n), Kind::Num) => n,
                        (Value::Bool(b), Kind::Bool) => f64::from(b),
                        _ => return None,
                    };
                    at += 1;
                }
            }
            (Value::Instance(instance), Kind::Struct(index)) => {
                let (name, layout) = &native.kernel.layouts[*index as usize];
                if &*instance.def.name != name || instance.def.fields.len() != layout.len() {
                    return None;
                }
                if at + layout.len() > raw.len() {
                    return None;
                }
                let fields = instance.fields();
                if fields.len() != layout.len() {
                    return None;
                }
                let start = at;
                for (offset, ((field, kind), value)) in layout.iter().zip(fields.iter()).enumerate()
                {
                    if instance.def.fields[offset].as_ref() != field.as_str() {
                        return None;
                    }
                    raw[start + offset] = match (value, kind) {
                        (Value::Number(n), Kind::Num) => *n,
                        (Value::Bool(b), Kind::Bool) => f64::from(*b),
                        _ => return None,
                    };
                }
                at += layout.len();
            }
            (Value::List(items), Kind::List(elem)) => {
                if at + 3 > raw.len() {
                    return None;
                }
                let mut list = items.try_borrow_mut().ok()?;
                if *elem == Elem::Bool
                    && matches!(&*list, List::Numbers(numbers) if numbers.is_empty())
                {
                    *list = List::Bools(Vec::new());
                }
                let (handle, data, len) = match (&mut *list, elem) {
                    (List::Numbers(numbers), Elem::Num) => (
                        std::ptr::from_mut::<Vec<f64>>(numbers) as u64,
                        numbers.as_mut_ptr() as u64,
                        numbers.len(),
                    ),
                    (List::Bools(flags), Elem::Bool) => (
                        std::ptr::from_mut::<Vec<bool>>(flags) as u64,
                        flags.as_mut_ptr() as u64,
                        flags.len(),
                    ),
                    _ => return None,
                };
                raw[at] = f64::from_bits(handle);
                raw[at + 1] = f64::from_bits(data);
                raw[at + 2] = len as f64;
                at += 3;
                *held.lists.iter_mut().find(|free| free.is_none())? = Some(list);
            }
            _ => return None,
        }
        if at > raw.len() {
            return None;
        }
    }
    Some(())
}

fn items_table(
    layout: &kernel::Layout,
    items: &Rc<RefCell<List>>,
    args: &[Value],
) -> Option<Vec<f64>> {
    let fields = &layout.1;
    let items = items.try_borrow().ok()?;
    let List::Values(items) = &*items else {
        return None;
    };
    let mut table = Vec::with_capacity(items.len() * fields.len());
    let mut seen: Vec<_> = args
        .iter()
        .filter_map(|arg| match arg {
            Value::Instance(instance) => Some(Rc::as_ptr(instance)),
            _ => None,
        })
        .collect();
    let mut known: Option<&Rc<StructDef>> = None;
    for item in items {
        let Value::Instance(instance) = item else {
            return None;
        };
        if !known.is_some_and(|def| Rc::ptr_eq(def, &instance.def)) {
            if !has_layout(&instance.def, layout) {
                return None;
            }
            known = Some(&instance.def);
        }
        seen.push(Rc::as_ptr(instance));
        for (value, (_, kind)) in instance.fields().iter().zip(fields) {
            table.push(match (value, kind) {
                (Value::Number(n), Kind::Num) => *n,
                (Value::Bool(b), Kind::Bool) => f64::from(*b),
                _ => return None,
            });
        }
    }
    seen.sort_unstable();
    if seen.windows(2).any(|pair| pair[0] == pair[1]) {
        return None;
    }
    Some(table)
}

fn write_items(native: &Native, values: &[Value], tables: Vec<Vec<f64>>) {
    let mut tables = tables.into_iter();
    for (value, kind) in values.iter().zip(&native.kernel.signature.params) {
        let (Value::List(items), Kind::List(Elem::Struct(index))) = (value, kind) else {
            continue;
        };
        let Some(table) = tables.next() else {
            return;
        };
        let fields = &native.kernel.layouts[*index as usize].1;
        let items = items.borrow();
        let List::Values(items) = &*items else {
            continue;
        };
        for (item, row) in items.iter().zip(table.chunks(fields.len())) {
            let Value::Instance(instance) = item else {
                continue;
            };
            for ((slot, (_, kind)), raw) in instance.fields_mut().iter_mut().zip(fields).zip(row) {
                *slot = match kind {
                    Kind::Bool => Value::Bool(*raw != 0.0),
                    _ => Value::Number(*raw),
                };
            }
        }
    }
}

fn returned(
    native: &Native,
    index: u32,
    raw: &[f64; 16],
    args: &[Value],
    globals: &GlobalStore,
) -> Option<Value> {
    let (name, layout) = &native.kernel.layouts[index as usize];
    if let Some(shape) = native.shape {
        let values = layout
            .iter()
            .zip(raw)
            .map(|((_, kind), raw)| match kind {
                Kind::Bool => Value::Bool(*raw != 0.0),
                _ => Value::Number(*raw),
            })
            .collect();
        return Some(Value::shaped(Record {
            shape: Rc::clone(shape),
            values,
        }));
    }
    let def = args
        .iter()
        .find_map(|arg| match arg {
            Value::Instance(instance) if &*instance.def.name == name => {
                Some(Rc::clone(&instance.def))
            }
            _ => None,
        })
        .or_else(|| {
            let slot = native.kernel.returned?;
            match &globals.borrow().values[slot as usize] {
                Some(Value::StructDef(def)) => Some(Rc::clone(def)),
                _ => None,
            }
        })?;
    let mut fields = Vec::with_capacity(layout.len());
    for (at, (_, kind)) in layout.iter().enumerate() {
        fields.push(match kind {
            Kind::Num => Value::Number(raw[at]),
            Kind::Bool => Value::Bool(raw[at] != 0.0),
            Kind::Struct(_) | Kind::List(_) | Kind::Closure | Kind::Text | Kind::None => {
                return None;
            }
        });
    }
    Some(Value::instance(Instance::new(def, fields)))
}

#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::{Fault, Native};
    use crate::jit::{self, Context};
    use crate::kernel::Kernel;
    use crate::value::Value;

    static COMPILES: AtomicU32 = AtomicU32::new(0);
    static SHARED: Mutex<BTreeMap<String, Vec<super::Target>>> = Mutex::new(BTreeMap::new());

    fn compiled(kernels: &[Kernel]) -> Option<Vec<super::Target>> {
        if COMPILES.load(Ordering::Relaxed) >= super::MAX_COMPILES {
            return None;
        }
        let compiled = jit::compile(kernels).ok()?;
        COMPILES.fetch_add(1, Ordering::Relaxed);
        Some(compiled.into_iter().map(|c| c.entry).collect())
    }

    #[must_use]
    pub fn targets(kernels: &[Kernel]) -> Option<Vec<super::Target>> {
        if crate::task::wish().is_some() {
            return compiled(kernels);
        }
        let mut shared = SHARED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = format!("{kernels:?}");
        if let Some(targets) = shared.get(&key) {
            return Some(targets.clone());
        }
        let targets = compiled(kernels)?;
        shared.insert(key, targets.clone());
        Some(targets)
    }

    #[inline]
    pub fn run(
        native: &Native,
        raw: &mut [f64; 16],
        out: Option<&mut [f64; 16]>,
        globals: Option<&mut [f64; 16]>,
        depth: u32,
        turns: super::Loop,
    ) -> Result<Option<f64>, Fault> {
        let mut context = Context {
            depth,
            globals: globals.map_or(0, |globals| globals.as_mut_ptr() as usize),
            turns: turns.map_or(0, |turns| std::ptr::from_mut(turns) as usize),
            ..Context::default()
        };
        let raw = raw.as_mut_ptr();
        let out = out.map_or(raw, |out| out.as_mut_ptr());
        // SAFETY: `native.target` was produced by `jit::compile` for a kernel
        // with `native.arity` values, `raw` and `out` each point at 16 f64
        // slots (the same slots when the caller no longer needs the
        // arguments: the entry reads them all before it stores a result),
        // the context lives for the whole call, and its `globals` points at
        // 16 f64 slots that outlive it whenever the kernel reads a global.
        // Its `turns` points at a `Turns` nothing else uses for a loop's
        // kernel, the only kind that reads or writes one, and the `Wish` whose
        // address the code holds is in the workers, which are never freed.
        let value = unsafe { (native.target)(&raw mut context, raw, out) };
        if context.error == 0 {
            return Ok(Some(value));
        }
        if context.wrote == 0 {
            return Ok(None);
        }
        Err(fault(&context))
    }

    #[cold]
    fn fault(context: &Context) -> Fault {
        let message = match context.error {
            jit::NOT_WHOLE => "range needs whole numbers".to_string(),
            jit::OUT_OF_RANGE => {
                crate::vm::position(&Value::Number(context.index), context.length as usize)
                    .err()
                    .unwrap_or_default()
            }
            kind if kind >= jit::BITS => {
                let op = crate::value::BIT_OPS[(kind - jit::BITS) as usize];
                crate::value::bits(op, context.index, context.length)
                    .err()
                    .unwrap_or_default()
            }
            jit::BROKEN_CONTRACT => {
                unreachable!("a contract is compiled only where nothing was written before it")
            }
            jit::STOPPED => crate::interrupt::STOPPED.to_string(),
            _ => format!(
                "too much recursion: more than {} calls deep",
                jit::MAX_DEPTH
            ),
        };
        Fault {
            line: (context.line != 0).then_some(context.line as usize),
            message,
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use super::{Fault, Native};
    use crate::kernel::Kernel;

    // SAFETY: the page that instantiates this module provides both imports, with
    // the signatures declared here, before any compiled kernel can call them.
    #[link(wasm_import_module = "env")]
    unsafe extern "C" {
        fn native_call(index: u32, argc: u32, args: *mut f64, depth: u32) -> f64;
        fn native_failed() -> u32;
    }

    thread_local! {
        pub static KERNELS: RefCell<HashMap<(String, usize), u32>> = RefCell::new(HashMap::new());
    }

    pub fn targets(kernels: &[Kernel]) -> Option<Vec<super::Target>> {
        KERNELS.with(|known| {
            let known = known.borrow();
            kernels
                .iter()
                .map(|kernel| known.get(&(kernel.name.clone(), kernel.arity())).copied())
                .collect()
        })
    }

    pub fn run(
        native: &Native,
        raw: &mut [f64; 16],
        _out: Option<&mut [f64; 16]>,
        _globals: Option<&mut [f64; 16]>,
        depth: u32,
        _turns: super::Loop,
    ) -> Result<Option<f64>, Fault> {
        // SAFETY: both imports are provided by the page that instantiated this
        // module; `raw` holds 16 f64 slots at the given pointer.
        let (value, failed) = unsafe {
            let value = native_call(
                native.target,
                u32::from(native.arity),
                raw.as_mut_ptr(),
                depth,
            );
            (value, native_failed())
        };
        Ok((failed == 0).then_some(value))
    }
}

#[cfg(target_arch = "wasm32")]
pub use backend::KERNELS;
pub use backend::{run, targets};

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
