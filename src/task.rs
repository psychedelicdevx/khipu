use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};

use crate::compiler::{Capture, Code, Forward, PatternTest, Proto, StructInfo};
use crate::error::Error;
use crate::kernel::{Kind, LoopSource, Place, Source};
use crate::map::{Map, Set};
use crate::value::{
    Cell, Closure, Defaults, EnumDef, EnumValue, GlobalStore, Globals, Instance, List, Native,
    Record, Shape, StructDef, Value,
};

pub struct Channel {
    state: Mutex<ChannelState>,
    port: OnceLock<Arc<dyn Endpoint>>,
}

impl Channel {
    #[must_use]
    pub fn outside(&self) -> bool {
        self.port.get().is_some()
    }

    #[must_use]
    pub fn port<T: Endpoint>(&self) -> Option<&T> {
        let port: &dyn std::any::Any = &**self.port.get()?;
        port.downcast_ref()
    }

    #[must_use]
    pub fn next(&self) -> Value {
        let queued = lock(&self.state).queue.pop_front();
        queued.map_or(Value::None, |graph| unpack(&graph).remove(0))
    }

    #[must_use]
    pub fn unread(&self) -> Option<usize> {
        let state = lock(&self.state);
        (!state.closed).then(|| state.queue.len())
    }

    fn timed(&self) -> bool {
        self.port.get().is_some_and(|port| port.timed())
    }
}

pub trait Endpoint: std::any::Any + Send + Sync {
    fn send(&self, value: &Value) -> Result<bool, String>;
    fn close(&self, code: u16, reason: &str);
    fn protocol(&self) -> Option<String>;
    fn held(&self) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        None
    }
    fn timed(&self) -> bool {
        false
    }
}

#[must_use]
pub fn held(channel: &Channel) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
    channel.port.get()?.held()
}

pub fn protocol(channel: &Channel) -> Option<String> {
    channel.port.get()?.protocol()
}

pub fn fail(channel: &Channel, message: String) {
    lock(&channel.state).failure.get_or_insert(message);
    seal(channel);
}

pub fn endpoint(make: impl FnOnce(Weak<Channel>) -> Arc<dyn Endpoint>) -> Arc<Channel> {
    Arc::new_cyclic(|channel| Channel {
        state: Mutex::default(),
        port: OnceLock::from(make(channel.clone())),
    })
}

pub fn deliver(channel: &Channel, message: Slot) {
    let _ = push(
        channel,
        Graph {
            nodes: Vec::new(),
            roots: vec![message],
        },
    );
}

pub fn deliver_record(channel: &Channel, fields: Vec<(String, Slot)>) {
    let (names, values) = fields.into_iter().unzip();
    let _ = push(
        channel,
        Graph {
            nodes: vec![Node::Shape(names), Node::Record(0, values)],
            roots: vec![Slot::Node(1)],
        },
    );
}

pub fn pending(channel: &Channel) -> usize {
    lock(&channel.state).queue.len()
}

#[must_use]
pub fn open(channel: &Channel) -> bool {
    !lock(&channel.state).closed
}

pub fn seal(channel: &Channel) {
    let woken: Vec<Waiter> = {
        let mut state = lock(&channel.state);
        state.closed = true;
        state.waiters.drain(..).collect()
    };
    for waiter in woken {
        if waiter.wait.armed.swap(false, Ordering::AcqRel) {
            waiter.woken();
        }
    }
}

#[derive(Default)]
struct ChannelState {
    queue: VecDeque<Graph>,
    waiters: VecDeque<Waiter>,
    closed: bool,
    failure: Option<String>,
}

struct Wait {
    armed: AtomicBool,
    over: AtomicBool,
    counted: bool,
}

struct Waiter {
    wait: Arc<Wait>,
    worker: Option<usize>,
    task: u64,
    program: Program,
}

impl Waiter {
    fn woken(&self) -> bool {
        {
            let mut world = lock(&self.program.world);
            if !world.end(&self.wait) {
                return false;
            }
            world.waiting.remove(&self.task);
        }
        match self.worker {
            Some(worker) => wake(worker, self.task),
            None => {
                drop(lock(&self.program.world));
                self.program.wake.notify_all();
            }
        }
        true
    }
}

pub enum Slot {
    Number(f64),
    Bool(bool),
    None,
    Str(String),
    Bytes(Vec<u8>),
    Native(&'static Native),
    Channel(Arc<Channel>),
    Node(usize),
}

enum Node {
    Pending,
    List(Vec<Slot>),
    Range(i64, i64),
    Text(String),
    Bytes(Vec<u8>),
    Shape(Vec<String>),
    Record(usize, Vec<Slot>),
    Cell(Slot),
    Globals(Arc<Vec<String>>, Vec<(u32, Slot)>),
    Function(Arc<PortableProto>, Vec<usize>, usize),
    StructDef(String, Vec<String>, Defaults, Vec<(String, Slot)>),
    Instance(usize, Vec<Slot>),
    EnumDef(PortableEnum),
    Enum(usize, usize, Vec<Slot>),
    Map(Vec<(Slot, Slot)>),
    Set(Vec<Slot>),
}

pub struct Graph {
    nodes: Vec<Node>,
    roots: Vec<Slot>,
}

impl Slot {
    fn size(&self) -> usize {
        match self {
            Slot::Str(text) => 48 + text.len(),
            Slot::Bytes(bytes) => 48 + bytes.len(),
            Slot::Number(_)
            | Slot::Bool(_)
            | Slot::None
            | Slot::Native(_)
            | Slot::Channel(_)
            | Slot::Node(_) => 16,
        }
    }
}

impl Node {
    fn size(&self) -> usize {
        let slots = |slots: &[Slot]| slots.iter().map(Slot::size).sum::<usize>();
        let names = |names: &[String]| names.iter().map(|name| 48 + name.len()).sum::<usize>();
        96 + match self {
            Node::Pending => 0,
            Node::List(items)
            | Node::Record(_, items)
            | Node::Instance(_, items)
            | Node::Enum(_, _, items)
            | Node::Set(items) => slots(items),
            Node::Map(entries) => {
                let entries = entries.iter().map(|(key, value)| key.size() + value.size());
                entries.sum()
            }
            Node::Range(start, end) => {
                usize::try_from(end.saturating_sub(*start))
                    .unwrap_or(0)
                    .min(usize::MAX / 1024)
                    * 8
            }
            Node::Text(text) => text.len(),
            Node::Bytes(bytes) => bytes.len(),
            Node::Shape(shape) => names(shape),
            Node::Cell(slot) => slot.size(),
            Node::Globals(_, values) => values.iter().map(|(_, slot)| slot.size()).sum(),
            Node::Function(_, captured, _) => 16 * captured.len(),
            Node::StructDef(name, fields, defaults, methods) => {
                let methods = methods.iter().map(|(name, slot)| name.len() + slot.size());
                name.len() + names(fields) + 48 * defaults.len() + methods.sum::<usize>()
            }
            Node::EnumDef(def) => {
                let variants = def.variants.iter().map(|(name, _)| 48 + name.len());
                def.name.len() + variants.sum::<usize>()
            }
        }
    }
}

impl Graph {
    #[must_use]
    pub fn size(&self) -> usize {
        let nodes = self.nodes.iter().map(Node::size);
        let roots = self.roots.iter().map(Slot::size);
        nodes.chain(roots).fold(0, usize::saturating_add)
    }
}

#[derive(Clone)]
pub struct PortableEnum {
    name: String,
    variants: Vec<(String, usize)>,
}

enum PortablePattern {
    Value(u32, u32),
    Variant(u32, Option<String>, String, u32),
    Shape(u32, u32, Arc<crate::shape::Shape>),
}

type PortableStruct = (String, Vec<String>, Vec<String>, Defaults);

struct PortableLoop {
    owner: String,
    line: usize,
    index: u32,
    stmt: crate::parser::Stmt,
    vars: Vec<(String, Place)>,
}

pub struct PortableProto {
    name: String,
    arity: u32,
    code: Vec<Code>,
    lines: Vec<u32>,
    locals: Vec<crate::compiler::LiveLocal>,
    constants: Vec<Slot>,
    protos: Vec<Arc<PortableProto>>,
    shapes: Vec<Vec<String>>,
    captures: Vec<Capture>,
    globals: Vec<u32>,
    structs: Vec<PortableStruct>,
    enums: Vec<PortableEnum>,
    patterns: Vec<PortablePattern>,
    builtin: bool,
    forward: Option<Forward>,
    source: Option<Source>,
    top_level: bool,
    loops: Vec<PortableLoop>,
    kernel_struct_layouts: Vec<(String, Vec<(String, Kind)>)>,
}

type Packed = HashMap<usize, (Rc<Proto>, Arc<PortableProto>)>;
type Unpacked = HashMap<usize, (Arc<PortableProto>, Rc<Proto>)>;

thread_local! {
    static PACKED: RefCell<Packed> = RefCell::default();
    static UNPACKED: RefCell<Unpacked> = RefCell::default();
}

fn address<T: ?Sized>(rc: &Rc<T>) -> usize {
    Rc::as_ptr(rc).cast::<u8>() as usize
}

fn strings(names: &[Rc<str>]) -> Vec<String> {
    names.iter().map(std::string::ToString::to_string).collect()
}

fn names(strings: &[String]) -> Rc<[Rc<str>]> {
    strings.iter().map(|name| Rc::from(name.as_str())).collect()
}

fn pack_enum(def: &EnumDef) -> PortableEnum {
    PortableEnum {
        name: def.name.to_string(),
        variants: def
            .variants
            .iter()
            .map(|(name, arity)| (name.to_string(), *arity))
            .collect(),
    }
}

fn unpack_enum(def: &PortableEnum) -> EnumDef {
    EnumDef {
        name: Rc::from(def.name.as_str()),
        variants: def
            .variants
            .iter()
            .map(|(name, arity)| (Rc::from(name.as_str()), *arity))
            .collect(),
    }
}

fn primitive(value: &Value) -> Slot {
    match value {
        Value::Number(n) => Slot::Number(*n),
        Value::Bool(b) => Slot::Bool(*b),
        Value::Str(text) => Slot::Str(text.to_string()),
        _ => Slot::None,
    }
}

fn pack_proto(proto: &Rc<Proto>) -> Arc<PortableProto> {
    let key = address(proto);
    if let Some(found) = PACKED.with(|cache| cache.borrow().get(&key).map(|(_, p)| Arc::clone(p))) {
        return found;
    }
    let protos: Vec<_> = proto.protos.iter().map(pack_proto).collect();
    let mut globals = proto.globals.clone();
    globals.extend(protos.iter().flat_map(|inner| &inner.globals));
    globals.sort_unstable();
    globals.dedup();
    let packed = Arc::new(PortableProto {
        name: proto.name.to_string(),
        arity: proto.arity,
        code: proto.code.clone(),
        lines: proto.lines.clone(),
        locals: proto.locals.clone(),
        constants: proto.constants.iter().map(primitive).collect(),
        protos,
        shapes: proto.shapes.iter().map(|shape| strings(shape)).collect(),
        captures: proto.captures.clone(),
        globals,
        builtin: proto.builtin,
        forward: proto.forward,
        source: proto.source.as_deref().cloned(),
        top_level: proto.top_level,
        loops: proto
            .loops
            .iter()
            .map(|source| PortableLoop {
                owner: source.owner.clone(),
                line: source.line,
                index: source.index,
                stmt: source.stmt.clone(),
                vars: source.vars.clone(),
            })
            .collect(),
        kernel_struct_layouts: proto.kernel_struct_layouts.clone(),
        structs: proto
            .structs
            .iter()
            .map(|info| {
                (
                    info.name.to_string(),
                    strings(&info.fields),
                    strings(&info.methods),
                    Arc::clone(&info.defaults),
                )
            })
            .collect(),
        enums: proto.enums.iter().map(|def| pack_enum(def)).collect(),
        patterns: proto
            .patterns
            .iter()
            .map(|pattern| match pattern {
                PatternTest::Value { slot, constant } => PortablePattern::Value(*slot, *constant),
                PatternTest::Variant {
                    slot,
                    enum_name,
                    variant,
                    arity,
                } => PortablePattern::Variant(
                    *slot,
                    enum_name.as_ref().map(std::string::ToString::to_string),
                    variant.to_string(),
                    *arity,
                ),
                PatternTest::Shape { slot, names, shape } => {
                    PortablePattern::Shape(*slot, *names, Arc::clone(shape))
                }
            })
            .collect(),
    });
    PACKED.with(|cache| {
        cache
            .borrow_mut()
            .insert(key, (Rc::clone(proto), Arc::clone(&packed)))
    });
    packed
}

fn unpack_proto(packed: &Arc<PortableProto>) -> Rc<Proto> {
    let key = Arc::as_ptr(packed) as usize;
    if let Some(found) = UNPACKED.with(|cache| cache.borrow().get(&key).map(|(_, p)| Rc::clone(p)))
    {
        return found;
    }
    let constants = packed
        .constants
        .iter()
        .map(|constant| match constant {
            Slot::Number(n) => Value::Number(*n),
            Slot::Bool(b) => Value::Bool(*b),
            Slot::Str(text) => Value::str(text),
            _ => Value::None,
        })
        .collect();
    let mut proto = Proto {
        name: Rc::from(packed.name.as_str()),
        arity: packed.arity,
        code: packed.code.clone(),
        lines: packed.lines.clone(),
        locals: packed.locals.clone(),
        constants,
        protos: packed.protos.iter().map(unpack_proto).collect(),
        shapes: packed.shapes.iter().map(|shape| names(shape)).collect(),
        captures: packed.captures.clone(),
        globals: packed.globals.clone(),
        builtin: packed.builtin,
        forward: packed.forward,
        source: packed.source.clone().map(Rc::new),
        top_level: packed.top_level,
        tier: std::cell::Cell::default(),
        loops: packed
            .loops
            .iter()
            .map(|source| {
                Rc::new(LoopSource {
                    owner: source.owner.clone(),
                    line: source.line,
                    index: source.index,
                    stmt: source.stmt.clone(),
                    vars: source.vars.clone(),
                    tier: std::cell::Cell::default(),
                    woven: std::cell::Cell::default(),
                })
            })
            .collect(),
        caches: Vec::new(),
        kernel_struct_layouts: packed.kernel_struct_layouts.clone(),
        structs: packed
            .structs
            .iter()
            .map(|(name, fields, methods, defaults)| StructInfo {
                name: Rc::from(name.as_str()),
                fields: names(fields),
                defaults: Arc::clone(defaults),
                methods: methods.iter().map(|m| Rc::from(m.as_str())).collect(),
            })
            .collect(),
        enums: packed
            .enums
            .iter()
            .map(|def| Rc::new(unpack_enum(def)))
            .collect(),
        patterns: packed
            .patterns
            .iter()
            .map(|pattern| match pattern {
                PortablePattern::Value(slot, constant) => PatternTest::Value {
                    slot: *slot,
                    constant: *constant,
                },
                PortablePattern::Variant(slot, enum_name, variant, arity) => PatternTest::Variant {
                    slot: *slot,
                    enum_name: enum_name.as_deref().map(Rc::from),
                    variant: Rc::from(variant.as_str()),
                    arity: *arity,
                },
                PortablePattern::Shape(slot, names, shape) => PatternTest::Shape {
                    slot: *slot,
                    names: *names,
                    shape: Arc::clone(shape),
                },
            })
            .collect(),
    };
    proto.finish();
    let proto = Rc::new(proto);
    PACKED.with(|cache| {
        cache
            .borrow_mut()
            .insert(address(&proto), (Rc::clone(&proto), Arc::clone(packed)))
    });
    UNPACKED.with(|cache| {
        cache
            .borrow_mut()
            .insert(key, (Arc::clone(packed), Rc::clone(&proto)))
    });
    proto
}

const RECENT_SHAPES: usize = 8;
const COPIED_APART: usize = 1024;
const BLOCK: usize = 48;

#[derive(Default)]
struct Packer {
    seen: HashMap<usize, usize>,
    apart: usize,
    recent: [Option<(Shape, usize)>; RECENT_SHAPES],
    shapes: usize,
    nodes: Vec<Node>,
    functions: Vec<(GlobalStore, usize, Arc<PortableProto>)>,
    reached: HashSet<(usize, u32)>,
}

#[must_use]
pub fn pack(values: &[Value]) -> Graph {
    let mut packer = Packer::default();
    let roots = values.iter().map(|value| packer.slot(value)).collect();
    while let Some((store, node, proto)) = packer.functions.pop() {
        packer.globals(&store.borrow(), node, &proto);
    }
    Graph {
        nodes: packer.nodes,
        roots,
    }
}

impl Packer {
    fn node(&mut self, key: usize, build: impl FnOnce(&mut Self) -> Node) -> usize {
        if let Some(index) = self.seen.get(&key) {
            return *index;
        }
        let index = self.nodes.len();
        self.nodes.push(Node::Pending);
        self.seen.insert(key, index);
        let node = build(self);
        self.nodes[index] = node;
        index
    }

    fn globals(&mut self, globals: &Globals, node: usize, proto: &PortableProto) {
        for slot in &proto.globals {
            if !self.reached.insert((node, *slot)) {
                continue;
            }
            if let Some(value) = &globals.values[*slot as usize] {
                let value = self.slot(value);
                if let Node::Globals(_, values) = &mut self.nodes[node] {
                    values.push((*slot, value));
                }
            }
        }
    }

    fn apart(&mut self, holders: usize, len: usize) -> bool {
        if holders == 1 {
            return true;
        }
        let after = self.apart + BLOCK + len;
        let fits = after <= COPIED_APART;
        if fits {
            self.apart = after;
        }
        fits
    }

    fn shape(&mut self, shape: &Shape) -> usize {
        let known = self
            .recent
            .iter()
            .flatten()
            .find(|(known, _)| Rc::ptr_eq(known, shape) || known == shape);
        if let Some((_, index)) = known {
            return *index;
        }
        let index = self.nodes.len();
        self.nodes.push(Node::Shape(strings(shape)));
        self.recent[self.shapes % RECENT_SHAPES] = Some((Rc::clone(shape), index));
        self.shapes += 1;
        index
    }

    fn cell(&mut self, cell: &Cell) -> usize {
        self.node(address(cell), |packer| {
            Node::Cell(packer.slot(&cell.borrow()))
        })
    }

    fn slot(&mut self, value: &Value) -> Slot {
        let index = match value {
            Value::Number(n) => return Slot::Number(*n),
            Value::Bool(b) => return Slot::Bool(*b),
            Value::None => return Slot::None,
            Value::Str(text) if self.apart(Rc::strong_count(text), text.len()) => {
                return Slot::Str(text.to_string());
            }
            Value::Str(text) => self.node(address(text), |_| Node::Text(text.to_string())),
            Value::Bytes(bytes) if self.apart(Rc::strong_count(bytes), bytes.len()) => {
                return Slot::Bytes(bytes.to_vec());
            }
            Value::Bytes(bytes) => self.node(address(bytes), |_| Node::Bytes(bytes.to_vec())),
            Value::Native(native) => return Slot::Native(native),
            Value::Channel(channel) => return Slot::Channel(Arc::clone(channel)),
            Value::Cell(cell) => self.cell(cell),
            Value::List(items) => self.node(address(items), |packer| match &*items.borrow() {
                List::Range(start, end) => Node::Range(*start, *end),
                List::Values(items) => Node::List(items.iter().map(|v| packer.slot(v)).collect()),
                items => Node::List(items.iter().map(|v| packer.slot(&v)).collect()),
            }),
            Value::Record(record) => {
                let shape = self.shape(&record.borrow().shape);
                self.node(address(record), |packer| {
                    let values = &record.borrow().values;
                    Node::Record(shape, values.iter().map(|v| packer.slot(v)).collect())
                })
            }
            Value::Function(closure) => self.node(address(closure), |packer| {
                let captures = closure.captures.iter().map(|c| packer.cell(c)).collect();
                let globals = packer.node(address(&closure.globals), |_| {
                    Node::Globals(Arc::clone(&closure.globals.borrow().names), Vec::new())
                });
                let proto = pack_proto(&closure.proto);
                let function = (Rc::clone(&closure.globals), globals, Arc::clone(&proto));
                packer.functions.push(function);
                Node::Function(proto, captures, globals)
            }),
            Value::StructDef(def) => self.node(address(def), |packer| {
                let methods = def
                    .methods
                    .iter()
                    .map(|(name, method)| (name.to_string(), packer.slot(method)))
                    .collect();
                Node::StructDef(
                    def.name.to_string(),
                    strings(&def.fields),
                    Arc::clone(&def.defaults),
                    methods,
                )
            }),
            Value::Instance(instance) => self.node(address(instance), |packer| {
                let Slot::Node(def) = packer.slot(&Value::StructDef(Rc::clone(&instance.def)))
                else {
                    unreachable!()
                };
                let fields = instance.fields().iter().map(|v| packer.slot(v)).collect();
                Node::Instance(def, fields)
            }),
            Value::EnumDef(def) => self.node(address(def), |_| Node::EnumDef(pack_enum(def))),
            Value::Enum(value) => self.node(address(value), |packer| {
                let Slot::Node(def) = packer.slot(&Value::EnumDef(Rc::clone(&value.def))) else {
                    unreachable!()
                };
                let values = value.values.iter().map(|v| packer.slot(v)).collect();
                Node::Enum(def, value.variant, values)
            }),
            Value::Map(map) => self.node(address(map), |packer| {
                let map = map.borrow();
                let entries = map.iter().map(|(k, v)| (packer.slot(k), packer.slot(v)));
                Node::Map(entries.collect())
            }),
            Value::Set(set) => self.node(address(set), |packer| {
                Node::Set(set.borrow().keys().map(|key| packer.slot(key)).collect())
            }),
        };
        Slot::Node(index)
    }
}

#[derive(Clone)]
enum Made {
    Value(Value),
    Shape(Shape),
    Globals(GlobalStore),
}

struct Unpacker<'a> {
    nodes: &'a [Node],
    made: Vec<Option<Made>>,
}

#[must_use]
pub fn unpack(graph: &Graph) -> Vec<Value> {
    let mut made: Vec<Option<Made>> = Vec::with_capacity(graph.nodes.len());
    for node in &graph.nodes {
        let empty = match node {
            Node::List(_) => Some(Made::Value(Value::list(Vec::new()))),
            Node::Range(start, end) => {
                let numbers = (*start..*end).map(|n| n as f64).collect();
                Some(Made::Value(Value::from_list(List::Numbers(numbers))))
            }
            Node::Text(text) => Some(Made::Value(Value::str(text))),
            Node::Bytes(bytes) => Some(Made::Value(Value::Bytes(Rc::new(bytes.clone())))),
            Node::Shape(shape) => Some(Made::Shape(names(shape))),
            Node::Record(shape, _) => match &made[*shape] {
                Some(Made::Shape(shape)) => Some(Made::Value(Value::shaped(Record {
                    shape: Rc::clone(shape),
                    values: Vec::new(),
                }))),
                _ => None,
            },
            Node::Cell(_) => Some(Made::Value(Value::Cell(Value::cell(Value::None)))),
            Node::Map(_) => Some(Made::Value(Value::map(Map::default()))),
            Node::Set(_) => Some(Made::Value(Value::set(Set::default()))),
            Node::Globals(names, _) => Some(Made::Globals(
                Globals {
                    values: vec![None; names.len()],
                    names: Arc::clone(names),
                }
                .store(),
            )),
            _ => None,
        };
        made.push(empty);
    }
    let mut unpacker = Unpacker {
        nodes: &graph.nodes,
        made,
    };
    for index in 0..graph.nodes.len() {
        unpacker.build(index);
    }
    for index in 0..graph.nodes.len() {
        unpacker.fill(index);
    }
    graph
        .roots
        .iter()
        .map(|slot| unpacker.value(slot))
        .collect()
}

impl Unpacker<'_> {
    fn value(&mut self, slot: &Slot) -> Value {
        match slot {
            Slot::Number(n) => Value::Number(*n),
            Slot::Bool(b) => Value::Bool(*b),
            Slot::None => Value::None,
            Slot::Str(text) => Value::str(text),
            Slot::Bytes(bytes) => Value::Bytes(Rc::new(bytes.clone())),
            Slot::Native(native) => Value::Native(native),
            Slot::Channel(channel) => Value::Channel(Arc::clone(channel)),
            Slot::Node(index) => {
                self.build(*index);
                match &self.made[*index] {
                    Some(Made::Value(value)) => value.clone(),
                    _ => Value::None,
                }
            }
        }
    }

    fn values(&mut self, slots: &[Slot]) -> Vec<Value> {
        slots.iter().map(|slot| self.value(slot)).collect()
    }

    fn cell(&self, index: usize) -> Cell {
        match &self.made[index] {
            Some(Made::Value(Value::Cell(cell))) => Rc::clone(cell),
            _ => Value::cell(Value::None),
        }
    }

    fn build(&mut self, index: usize) {
        if self.made[index].is_some() {
            return;
        }
        let nodes = self.nodes;
        let built = match &nodes[index] {
            Node::Function(proto, captures, globals) => {
                let captures = captures.iter().map(|c| self.cell(*c)).collect();
                let globals = match &self.made[*globals] {
                    Some(Made::Globals(store)) => Rc::clone(store),
                    _ => Globals::default().store(),
                };
                Value::closure(Closure {
                    proto: unpack_proto(proto),
                    captures,
                    globals,
                })
            }
            Node::StructDef(name, fields, defaults, methods) => {
                let methods = methods
                    .iter()
                    .map(|(name, method)| (Rc::from(name.as_str()), self.value(method)))
                    .collect();
                Value::struct_def(StructDef {
                    name: Rc::from(name.as_str()),
                    fields: names(fields),
                    defaults: Arc::clone(defaults),
                    methods,
                })
            }
            Node::Instance(def, _) => {
                let Value::StructDef(def) = self.value(&Slot::Node(*def)) else {
                    return;
                };
                Value::instance(Instance::new(def, Vec::new()))
            }
            Node::EnumDef(def) => Value::EnumDef(Rc::new(unpack_enum(def))),
            Node::Enum(def, variant, values) => {
                let Value::EnumDef(def) = self.value(&Slot::Node(*def)) else {
                    return;
                };
                let values = self.values(values);
                Value::enumeration(EnumValue {
                    def,
                    variant: *variant,
                    values,
                })
            }
            _ => return,
        };
        self.made[index] = Some(Made::Value(built));
    }

    fn fill(&mut self, index: usize) {
        let nodes = self.nodes;
        match (&nodes[index], self.made[index].clone()) {
            (Node::List(items), Some(Made::Value(Value::List(list)))) => {
                *list.borrow_mut() = List::from_values(self.values(items));
            }
            (Node::Record(_, values), Some(Made::Value(Value::Record(record)))) => {
                record.borrow_mut().values = self.values(values);
            }
            (Node::Cell(slot), Some(Made::Value(Value::Cell(cell)))) => {
                *cell.borrow_mut() = self.value(slot);
            }
            (Node::Globals(_, values), Some(Made::Globals(store))) => {
                for (slot, value) in values {
                    let value = self.value(value);
                    store.borrow_mut().values[*slot as usize] = Some(value);
                }
            }
            (Node::Instance(_, fields), Some(Made::Value(Value::Instance(instance)))) => {
                *instance.fields_mut() = self.values(fields);
            }
            (Node::Map(entries), Some(Made::Value(Value::Map(map)))) => {
                for (key, value) in entries {
                    let (key, value) = (self.value(key), self.value(value));
                    let _ = map.borrow_mut().insert(key, value);
                }
            }
            (Node::Set(items), Some(Made::Value(Value::Set(set)))) => {
                for item in items {
                    let _ = set.borrow_mut().insert(self.value(item), ());
                }
            }
            _ => {}
        }
    }
}

pub const BLOCKED: &str = "\u{0}blocked";
pub const YIELDED: &str = "\u{0}yielded";
pub const MEETS: &str = "\u{0}meets";

struct World {
    live: usize,
    blocked: usize,
    names: HashMap<u64, Arc<str>>,
    waiting: HashMap<u64, bool>,
    serving: HashSet<u64>,
    failures: Option<(u64, Vec<Error>)>,
}

impl World {
    fn failed(&self) -> bool {
        matches!(&self.failures, Some((_, errors)) if !errors.is_empty())
    }

    fn begin(&mut self, counted: bool) -> Arc<Wait> {
        self.blocked += usize::from(counted);
        Arc::new(Wait {
            armed: AtomicBool::new(true),
            over: AtomicBool::new(false),
            counted,
        })
    }

    fn end(&mut self, wait: &Wait) -> bool {
        let first = !wait.over.swap(true, Ordering::AcqRel);
        self.blocked -= usize::from(first && wait.counted);
        first
    }
}

struct Bookkeeping {
    world: Mutex<World>,
    wake: Condvar,
}

type Program = Arc<Bookkeeping>;

static NEXT: AtomicU64 = AtomicU64::new(0);
static PROGRAM: OnceLock<(String, String)> = OnceLock::new();

thread_local! {
    static CURRENT: std::cell::Cell<Option<(usize, u64)>> = const { std::cell::Cell::new(None) };
    static RUNNING: RefCell<Option<Program>> = const { RefCell::new(None) };
}

fn program() -> Program {
    RUNNING.with(|running| {
        Arc::clone(running.borrow_mut().get_or_insert_with(|| {
            Arc::new(Bookkeeping {
                world: Mutex::new(World {
                    live: 1,
                    blocked: 0,
                    names: HashMap::new(),
                    waiting: HashMap::new(),
                    serving: HashSet::new(),
                    failures: None,
                }),
                wake: Condvar::new(),
            })
        }))
    })
}

pub struct Seat(Program);

impl Seat {
    #[must_use]
    pub fn reserve() -> Seat {
        let program = program();
        lock(&program.world).live += 1;
        Seat(program)
    }

    pub fn take(&self) {
        RUNNING.set(Some(Arc::clone(&self.0)));
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        lock(&self.0.world).live -= 1;
        self.0.wake.notify_all();
    }
}

pub fn serving<T>(serve: impl FnOnce() -> T) -> T {
    let Some((_, task)) = running() else {
        return serve();
    };
    let program = program();
    lock(&program.world).serving.insert(task);
    program.wake.notify_all();
    let result = serve();
    lock(&program.world).serving.remove(&task);
    result
}

pub struct Idle(Program);

impl Idle {
    #[must_use]
    pub fn begin() -> Idle {
        let program = program();
        lock(&program.world).blocked += 1;
        program.wake.notify_all();
        Idle(program)
    }
}

impl Drop for Idle {
    fn drop(&mut self) {
        lock(&self.0.world).blocked -= 1;
    }
}

pub fn waker() -> impl Fn() + Send + 'static {
    let program = program();
    move || {
        drop(lock(&program.world));
        program.wake.notify_all();
    }
}

pub struct Parked {
    worker: usize,
    task: u64,
    program: Program,
}

impl Parked {
    #[must_use]
    pub fn begin() -> Option<Parked> {
        let (worker, task) = running()?;
        let program = program();
        lock(&program.world).waiting.insert(task, false);
        program.wake.notify_all();
        Some(Parked {
            worker,
            task,
            program,
        })
    }

    pub fn wake(self) {
        lock(&self.program.world).waiting.remove(&self.task);
        wake(self.worker, self.task);
    }
}

pub fn keep_failures(first: u64) {
    lock(&program().world).failures = Some((first, Vec::new()));
}

#[cfg(not(target_arch = "wasm32"))]
fn keeps_failures(program: &Program) -> bool {
    lock(&program.world).failures.is_some()
}

#[must_use]
pub fn failures() -> Vec<Error> {
    match &mut lock(&program().world).failures {
        Some((_, errors)) => std::mem::take(errors),
        None => Vec::new(),
    }
}

#[must_use]
pub fn running() -> Option<(usize, u64)> {
    CURRENT.get()
}

pub fn next_id() -> u64 {
    NEXT.fetch_add(1, Ordering::SeqCst) + 1
}

pub fn set_program(path: &str, source: &str) {
    let _ = PROGRAM.set((path.to_string(), source.to_string()));
}

#[must_use]
pub fn program_path() -> &'static str {
    PROGRAM.get().map_or("", |(path, _)| path)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn take_or_wait(
    channels: &[Arc<Channel>],
    wait: &Arc<Wait>,
    worker: Option<usize>,
    task: u64,
    program: &Program,
) -> Option<(usize, Result<Graph, String>)> {
    for (index, channel) in channels.iter().enumerate() {
        let mut state = lock(&channel.state);
        if let Some(value) = state.queue.pop_front() {
            return Some((index, Ok(value)));
        }
        if let Some(failure) = &state.failure {
            return Some((index, Err(failure.clone())));
        }
        if state.closed {
            return Some((
                index,
                Ok(Graph {
                    nodes: Vec::new(),
                    roots: vec![Slot::None],
                }),
            ));
        }
        state
            .waiters
            .retain(|waiter| waiter.wait.armed.load(Ordering::Acquire));
        state.waiters.push_back(Waiter {
            wait: Arc::clone(wait),
            worker,
            task,
            program: Arc::clone(program),
        });
    }
    None
}

pub fn wait_for(channels: &[Arc<Channel>]) -> Result<(usize, Value), String> {
    if crate::record::replaying() {
        return crate::record::receive(channels);
    }
    let received = |tape, index, graph: Result<Graph, String>| {
        let value = graph.map(|graph| unpack(&graph).remove(0));
        crate::record::received(tape, channels, index, value)
    };
    let counted = channels.iter().all(|channel| !channel.outside());
    let program = program();
    if let Some((worker, task)) = CURRENT.get() {
        let tape = crate::record::hold();
        let mut world = lock(&program.world);
        let wait = world.begin(counted);
        if let Some((index, value)) = take_or_wait(channels, &wait, Some(worker), task, &program) {
            wait.armed.store(false, Ordering::Release);
            world.end(&wait);
            drop(world);
            return received(tape, index, value);
        }
        if !channels.iter().any(|channel| channel.timed()) {
            world.waiting.insert(task, counted);
        }
        program.wake.notify_all();
        return Err(BLOCKED.to_string());
    }
    loop {
        let me = next_id();
        let tape = crate::record::hold();
        let mut world = lock(&program.world);
        let wait = world.begin(counted);
        if let Some((index, value)) = take_or_wait(channels, &wait, None, me, &program) {
            wait.armed.store(false, Ordering::Release);
            world.end(&wait);
            drop(world);
            return received(tape, index, value);
        }
        drop(tape);
        while wait.armed.load(Ordering::Acquire)
            && (!counted || world.blocked < world.live)
            && !world.failed()
            && !crate::interrupt::asked()
        {
            world = match crate::http::left() {
                None => program
                    .wake
                    .wait(world)
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
                Some(left) if left.is_zero() => break,
                Some(left) => {
                    let woken = program.wake.wait_timeout(world, left);
                    woken.unwrap_or_else(std::sync::PoisonError::into_inner).0
                }
            };
        }
        world.end(&wait);
        if wait.armed.swap(false, Ordering::AcqRel) {
            drop(world);
            if let Some(late) = crate::http::late() {
                return crate::record::received(crate::record::hold(), channels, 0, Err(late));
            }
            if crate::interrupt::asked() {
                return Err(crate::interrupt::STOPPED.to_string());
            }
            let deadlock =
                "deadlock: every task is waiting on a channel that will never get a value";
            return crate::record::received(
                crate::record::hold(),
                channels,
                0,
                Err(deadlock.to_string()),
            );
        }
    }
}

pub fn channel(args: &[Value]) -> Result<Value, String> {
    if !args.is_empty() {
        return Err(format!("channel expects 0 arguments, got {}", args.len()));
    }
    Ok(Value::Channel(Arc::new(Channel {
        state: Mutex::default(),
        port: OnceLock::new(),
    })))
}

pub fn send(args: &[Value]) -> Result<Value, String> {
    if let [Value::Channel(channel), value] = args
        && let Some(port) = channel.port.get()
    {
        return port.send(value).map(Value::Bool);
    }
    let [Value::Channel(channel), value] = args else {
        return match args {
            [other, _] => Err(format!("send needs a channel, got {}", other.type_name())),
            _ => Err(format!("send expects 2 arguments, got {}", args.len())),
        };
    };
    let packed = pack(std::slice::from_ref(value));
    {
        let mut state = lock(&channel.state);
        if let Some(port) = channel.port.get() {
            drop(state);
            return port.send(value).map(Value::Bool);
        }
        if state.closed {
            return Err("cannot send on a closed channel".to_string());
        }
        state.queue.push_back(packed);
    }
    rouse(channel);
    Ok(Value::Bool(true))
}

pub fn closed(args: &[Value]) -> Result<Value, String> {
    match &args[0] {
        Value::Channel(channel) => Ok(Value::Bool(lock(&channel.state).closed)),
        other => Err(format!(
            "is_closed needs a channel, got {}",
            other.type_name()
        )),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn attach(channel: &Channel, port: Arc<dyn Endpoint>) -> Result<(Vec<Value>, bool), String> {
    let mut state = lock(&channel.state);
    channel
        .port
        .set(port)
        .map_err(|_| "a channel can only carry the events of one response".to_string())?;
    let sent: Vec<Graph> = state.queue.drain(..).collect();
    let closed = state.closed;
    drop(state);
    let sent = sent.iter().map(|graph| unpack(graph).remove(0)).collect();
    Ok((sent, closed))
}

fn next_waiter(channel: &Channel) -> Option<Waiter> {
    let mut state = lock(&channel.state);
    loop {
        let waiter = state.waiters.pop_front()?;
        if waiter.wait.armed.swap(false, Ordering::AcqRel) {
            return Some(waiter);
        }
    }
}

fn push(channel: &Channel, packed: Graph) -> Result<(), ()> {
    {
        let mut state = lock(&channel.state);
        if state.closed {
            return Err(());
        }
        state.queue.push_back(packed);
    }
    rouse(channel);
    Ok(())
}

fn rouse(channel: &Channel) {
    while let Some(waiter) = next_waiter(channel) {
        if waiter.woken() {
            break;
        }
    }
}

pub fn select(args: &[Value]) -> Result<Value, String> {
    let [Value::List(items)] = args else {
        return Err("select needs a list of channels".to_string());
    };
    let channels = items
        .borrow()
        .iter()
        .map(|item| match item {
            Value::Channel(channel) => Ok(Arc::clone(&channel)),
            other => Err(format!(
                "select can only receive from a channel, got {}",
                other.type_name()
            )),
        })
        .collect::<Result<Vec<_>, String>>()?;
    let (index, value) = wait_for(&channels)?;
    Ok(Value::list(vec![Value::Number(index as f64), value]))
}

pub fn close(args: &[Value]) -> Result<Value, String> {
    let (channel, code, reason) = match args {
        [Value::Channel(channel)] => (channel, 1000.0, ""),
        [Value::Channel(channel), Value::Number(code)] => (channel, *code, ""),
        [
            Value::Channel(channel),
            Value::Number(code),
            Value::Str(reason),
        ] => (channel, *code, reason.as_str()),
        [Value::Channel(_), Value::Number(_), other] => {
            return Err(format!(
                "a close reason must be a string, got {}",
                other.type_name()
            ));
        }
        [Value::Channel(_), other, ..] => {
            return Err(format!(
                "a close code must be a number, got {}",
                other.type_name()
            ));
        }
        [other, ..] => {
            return Err(format!(
                "close needs a channel or a websocket, got {}",
                other.type_name()
            ));
        }
        [] => {
            return Err(
                "close expects a channel, or a websocket and an optional code and reason"
                    .to_string(),
            );
        }
    };
    let Some(port) = channel.port.get().filter(|port| !port.timed()) else {
        if args.len() > 1 {
            return Err("close on a channel takes no code or reason".to_string());
        }
        seal(channel);
        return Ok(Value::None);
    };
    if args.len() > 3 {
        return Err(format!(
            "close expects at most 3 arguments, got {}",
            args.len()
        ));
    }
    if code.fract() != 0.0 || !matches!(code as u32, 1000..=1003 | 1007..=1011 | 3000..=4999) {
        return Err(format!(
            "a close code must be 1000 to 1003, 1007 to 1011 or 3000 to 4999, got {code}"
        ));
    }
    if reason.len() > 123 {
        return Err(format!(
            "a close reason can be at most 123 bytes, got {}",
            reason.len()
        ));
    }
    port.close(code as u16, reason);
    Ok(Value::None)
}

pub fn receive(args: &[Value]) -> Result<Value, String> {
    match args {
        [Value::Channel(channel)] => wait_for(std::slice::from_ref(channel)).map(|(_, v)| v),
        [other] => Err(format!(
            "receive needs a channel, got {}",
            other.type_name()
        )),
        _ => Err(format!("receive expects 1 argument, got {}", args.len())),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub type Done = Box<dyn FnOnce(bool) + Send>;

#[cfg(not(target_arch = "wasm32"))]
struct Job {
    task: u64,
    values: Graph,
    dir: PathBuf,
    done: Option<Done>,
    program: Program,
    request: Option<Arc<str>>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Pool {
    jobs: VecDeque<Job>,
    idle: Vec<usize>,
    coming: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl Pool {
    fn extra(&self) -> bool {
        self.jobs.len() > self.coming
    }

    fn other(&mut self, desk: &Desk) -> Option<Job> {
        let known = |code| {
            let mut tasks = desk.ready.iter().chain(&desk.waiting);
            desk.paused == Some(code) || tasks.any(|task| task.code == code)
        };
        let mut jobs = self.jobs.iter().take(LOOKS_AT);
        let at = jobs.position(|job| !known(job.code()))?;
        self.extra().then(|| self.jobs.remove(at)).flatten()
    }

    fn partner(&mut self, first: &Task, waiting: usize) -> Option<Job> {
        let (_, copies) = first.vm.at_loop()?;
        let spare = if waiting == 1 && !first.outlived {
            self.coming
        } else {
            workers().len()
        };
        let fits = waiting < copies
            && (copies == 4 || !first.outlived)
            && self.idle.is_empty()
            && self.jobs.len() > spare
            && self.jobs[0].code() == first.code;
        fits.then(|| self.jobs.pop_front()).flatten()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Job {
    fn code(&self) -> usize {
        match self.values.roots.first() {
            Some(Slot::Node(at)) => match &self.values.nodes[*at] {
                Node::Function(proto, ..) => Arc::as_ptr(proto) as usize,
                _ => 0,
            },
            _ => 0,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
static POOL: Mutex<Pool> = Mutex::new(Pool {
    jobs: VecDeque::new(),
    idle: Vec::new(),
    coming: 0,
});

#[derive(Default)]
struct Inbox {
    woken: Vec<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    poked: bool,
}

#[derive(Default)]
struct Worker {
    inbox: Mutex<Inbox>,
    signal: Condvar,
    #[cfg(not(target_arch = "wasm32"))]
    wish: Wish,
    #[cfg(not(target_arch = "wasm32"))]
    native: AtomicBool,
    #[cfg(not(target_arch = "wasm32"))]
    more: AtomicBool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
    fn calculating(&self) {
        self.native.store(true, Ordering::SeqCst);
        if !TICKING.load(Ordering::SeqCst)
            && !TICKING.swap(true, Ordering::SeqCst)
            && let Some(clock) = CLOCK.get()
        {
            clock.unpark();
        }
    }
}

#[repr(C)]
pub struct Wish {
    pub leave: AtomicU32,
    pub limit: AtomicU32,
    pub stop: AtomicU32,
}

impl Default for Wish {
    fn default() -> Self {
        Wish::new()
    }
}

impl Wish {
    #[must_use]
    pub const fn new() -> Self {
        Wish {
            leave: AtomicU32::new(0),
            limit: AtomicU32::new(crate::native::MAX_DEPTH),
            stop: AtomicU32::new(0),
        }
    }

    pub fn stop(&self) {
        self.stop.store(1, Ordering::SeqCst);
        self.limit.store(0, Ordering::SeqCst);
        self.leave.store(1, Ordering::SeqCst);
    }

    pub fn go_on(&self) {
        self.leave.store(0, Ordering::SeqCst);
        self.limit.store(crate::native::MAX_DEPTH, Ordering::SeqCst);
        self.stop.store(0, Ordering::SeqCst);
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Wish {
    fn clear(&self) {
        self.leave.store(0, Ordering::Relaxed);
        self.limit
            .store(crate::native::MAX_DEPTH, Ordering::Relaxed);
    }

    fn press(&self) {
        if self.leave.swap(1, Ordering::Relaxed) == 1 {
            self.limit.store(0, Ordering::Relaxed);
        }
    }
}

static WORKERS: OnceLock<Box<[Worker]>> = OnceLock::new();

pub fn wake(worker: usize, task: u64) {
    if let Some(workers) = WORKERS.get() {
        lock(&workers[worker].inbox).woken.push(task);
        workers[worker].signal.notify_one();
        #[cfg(not(target_arch = "wasm32"))]
        if workers[worker].native.load(Ordering::SeqCst) {
            press(true);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn spawn(_: &[Value]) -> Result<Value, String> {
    Err("spawn is not available in the playground yet".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn workers() -> &'static [Worker] {
    WORKERS.get_or_init(|| {
        let count = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        lock(&POOL).coming = count;
        for index in 0..count {
            std::thread::Builder::new()
                .name(format!("khipu-worker-{index}"))
                .stack_size(crate::STACK_SIZE)
                .spawn(move || run_worker(index))
                .expect("could not start a worker thread");
        }
        std::thread::Builder::new()
            .name("khipu-clock".to_string())
            .spawn(run_clock)
            .expect("could not start the clock of the workers");
        (0..count).map(|_| Worker::default()).collect()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn spawn(args: &[Value]) -> Result<Value, String> {
    let Some(function) = args.first() else {
        return Err("spawn needs a function to run".to_string());
    };
    let closure = match function {
        Value::Function(closure) => closure,
        Value::Native(native) => {
            return Err(format!(
                "spawn needs a function written in Khipu, got the built-in '{}'",
                native.name
            ));
        }
        other => {
            return Err(format!("spawn needs a function, got {}", other.type_name()));
        }
    };
    let name = Arc::from(closure.proto.label());
    crate::record::ordered("spawn", |recorded| {
        let task = numbered(recorded);
        enqueue(task, pack(args), None, Some(name));
        (Ok(Value::None), task.into())
    })
}

#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn numbered(recorded: &serde_json::Value) -> u64 {
    recorded.as_u64().unwrap_or_else(next_id)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_with(task: u64, values: &[Value], done: Done) {
    enqueue(task, pack(values), Some(done), None);
}

#[cfg(not(target_arch = "wasm32"))]
fn enqueue(task: u64, values: Graph, done: Option<Done>, name: Option<Arc<str>>) {
    let dir = program_dir();
    let program = program();
    {
        let mut world = lock(&program.world);
        world.live += 1;
        if let Some(name) = name {
            world.names.insert(task, name);
        }
    }
    let workers = workers();
    let idle = {
        let mut pool = lock(&POOL);
        pool.jobs.push_back(Job {
            task,
            values,
            dir,
            done,
            program,
            request: crate::log::current(),
        });
        let idle = pool.idle.pop();
        pool.coming += usize::from(idle.is_some());
        idle
    };
    match idle {
        Some(index) => {
            lock(&workers[index].inbox).poked = true;
            workers[index].signal.notify_one();
        }
        None => {
            press(true);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Task {
    id: u64,
    vm: crate::vm::Vm,
    done: Option<Done>,
    program: Program,
    request: Option<Arc<str>>,
    failed: Option<Error>,
    code: usize,
    outlived: bool,
    alone: u32,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Desk {
    ready: VecDeque<Box<Task>>,
    waiting: VecDeque<Box<Task>>,
    parked: HashMap<u64, Box<Task>>,
    resumed: u32,
    yielded: bool,
    paused: Option<usize>,
    running: usize,
}

#[cfg(not(target_arch = "wasm32"))]
const PATIENCE: u32 = 8;
#[cfg(not(target_arch = "wasm32"))]
const ALONE: u32 = 4;
#[cfg(not(target_arch = "wasm32"))]
const MOST_AT_ONCE: usize = 4;
#[cfg(not(target_arch = "wasm32"))]
const LOOKS_AT: usize = 64;

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static DESK: RefCell<Desk> = RefCell::default();
}

#[cfg(not(target_arch = "wasm32"))]
fn start(job: Job) -> Option<Box<Task>> {
    let code = job.code();
    let mut values = unpack(&job.values);
    let function = values.remove(0);
    let mut vm = crate::vm::Vm::task(&job.dir);
    if let Err(error) = vm.prepare(function, values) {
        finish(Err(error), job.done, &job.program, job.task);
        return None;
    }
    Some(Box::new(Task {
        id: job.task,
        vm,
        done: job.done,
        program: job.program,
        request: job.request,
        failed: None,
        code,
        outlived: false,
        alone: 0,
    }))
}

#[cfg(not(target_arch = "wasm32"))]
fn finish(result: Result<(), Error>, done: Option<Done>, program: &Program, task: u64) {
    match (result, done) {
        (Err(error), None) => report(error, program, task),
        (Err(error), Some(done)) => {
            crate::log::catch_up();
            eprintln!("{}", render(&error));
            done(false);
        }
        (Ok(()), Some(done)) => done(true),
        (Ok(()), None) => {}
    }
    {
        let mut world = lock(&program.world);
        world.live -= 1;
        world.names.remove(&task);
        world.waiting.remove(&task);
    }
    program.wake.notify_all();
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Unfinished {
    pub waiting: Vec<Arc<str>>,
    pub running: Vec<Arc<str>>,
}

impl Unfinished {
    #[must_use]
    pub fn warnings(&self, what: &str) -> Vec<String> {
        [
            (&self.waiting, "waiting on a channel"),
            (&self.running, "running"),
        ]
        .into_iter()
        .filter(|(names, _)| !names.is_empty())
        .map(|(names, doing)| {
            let tasks = match names.len() {
                1 => "1 task was".to_string(),
                count => format!("{count} tasks were"),
            };
            let names = names.join(", ");
            let message = format!("{what} ended while {tasks} still {doing}: {names}");
            if crate::error::json() {
                serde_json::json!({ "kind": "warning", "message": message }).to_string()
            } else {
                format!("warning: {message}")
            }
        })
        .collect()
    }
}

const FOR_AN_ANSWER: std::time::Duration = std::time::Duration::from_millis(50);

#[must_use]
pub fn unfinished(within: std::time::Duration) -> Unfinished {
    unfinished_since(0, within, false)
}

#[must_use]
pub fn unfinished_since(first: u64, within: std::time::Duration, test: bool) -> Unfinished {
    let program = program();
    let mut deadline = std::time::Instant::now() + within;
    let mut world = lock(&program.world);
    let mut asked = None;
    let mut least = usize::MAX;
    loop {
        let runs = |task: &u64| !world.waiting.contains_key(task) && !world.serving.contains(task);
        let own = world.names.keys().filter(|task| **task >= first);
        let running = own.filter(|task| runs(task)).count();
        let until = if running > 0 {
            if test && running < least {
                least = running;
                deadline = std::time::Instant::now() + within;
            }
            asked = None;
            deadline
        } else if world
            .names
            .keys()
            .any(|task| *task >= first && !world.serving.contains(task))
            && world.names.keys().any(runs)
        {
            *asked.get_or_insert_with(|| std::time::Instant::now() + FOR_AN_ANSWER)
        } else {
            break;
        };
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        world = program
            .wake
            .wait_timeout(world, left)
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .0;
    }
    let mut tasks: Vec<_> = world
        .names
        .iter()
        .filter(|(task, _)| **task >= first && (!test || !world.serving.contains(task)))
        .collect();
    tasks.sort_unstable();
    let mut left = Unfinished::default();
    for (task, name) in tasks {
        match world.waiting.get(task) {
            Some(true) => left.waiting.push(Arc::clone(name)),
            Some(false) => {}
            None => left.running.push(Arc::clone(name)),
        }
    }
    left
}

#[cfg(not(target_arch = "wasm32"))]
impl Desk {
    fn others(&self) -> bool {
        !self.ready.is_empty() || !self.waiting.is_empty()
    }

    fn meeting(&mut self) -> VecDeque<Box<Task>> {
        let first = self.waiting.front().and_then(|task| task.vm.at_loop());
        let first = first.map(|(source, most)| (Rc::clone(source), most));
        let most = first.as_ref().map_or(1, |(_, most)| *most);
        let (met, left) = together(std::mem::take(&mut self.waiting), most, |task| {
            match (&first, task.vm.at_loop()) {
                (Some((first, _)), Some((source, _))) => Rc::ptr_eq(first, source),
                _ => first.is_none(),
            }
        });
        self.waiting = left;
        met
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn together<T>(
    waiting: VecDeque<T>,
    most: usize,
    fits: impl Fn(&T) -> bool,
) -> (VecDeque<T>, VecDeque<T>) {
    let same = waiting.iter().filter(|task| fits(task)).count();
    let mut copies = 1 << same.min(most).ilog2();
    waiting.into_iter().partition(|task| {
        let taken = copies > 0 && fits(task);
        copies -= usize::from(taken);
        taken
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn weave() {
    let mut met = DESK.with_borrow_mut(|desk| {
        desk.resumed = 0;
        let mut met = desk.meeting();
        let last = met.len() == 1
            && desk.paused.is_none()
            && desk.ready.is_empty()
            && desk.waiting.is_empty()
            && desk.parked.is_empty()
            && lock(&POOL).jobs.is_empty();
        met[0].alone = if last { met[0].alone + 1 } else { 0 };
        met
    });
    let mut vms: Vec<_> = met.iter_mut().map(|task| &mut task.vm).collect();
    let going = crate::vm::Vm::weave(&mut vms).unwrap_or(0);
    if going != (1 << met.len()) - 1 {
        for task in &mut met {
            task.outlived = true;
        }
    }
    let mut left = Vec::with_capacity(4);
    DESK.with_borrow_mut(|desk| {
        for (at, task) in met.into_iter().enumerate() {
            if going & (1 << at) == 0 {
                desk.ready.push_back(task);
            } else {
                left.push(task);
            }
        }
        desk.yielded = !left.is_empty();
        desk.ready.extend(left);
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn run_worker(index: usize) {
    let me = &workers()[index];
    lock(&POOL).coming -= 1;
    loop {
        if turn(index) {
            continue;
        }
        let mut inbox = lock(&me.inbox);
        let mut pool = lock(&POOL);
        if !pool.jobs.is_empty() {
            continue;
        }
        pool.idle.push(index);
        drop(pool);
        while inbox.woken.is_empty() && !inbox.poked {
            inbox = me
                .signal
                .wait(inbox)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        let mut pool = lock(&POOL);
        let before = pool.idle.len();
        pool.idle.retain(|worker| *worker != index);
        pool.coming -= usize::from(pool.idle.len() == before);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn turn(index: usize) -> bool {
    let me = &workers()[index];
    let (job, meets) = DESK.with_borrow_mut(|desk| {
        let mut inbox = lock(&me.inbox);
        inbox.poked = false;
        for task in inbox.woken.drain(..) {
            if let Some(task) = desk.parked.remove(&task) {
                desk.ready.push_back(task);
            }
        }
        drop(inbox);
        let yielded = std::mem::take(&mut desk.yielded);
        let job = match desk.waiting.front() {
            Some(first) if desk.ready.is_empty() => lock(&POOL).partner(first, desk.waiting.len()),
            _ if desk.ready.is_empty() && desk.paused.is_none() => lock(&POOL).jobs.pop_front(),
            _ if yielded && desk.ready.len() + desk.waiting.len() < MOST_AT_ONCE => {
                lock(&POOL).other(desk)
            }
            _ => None,
        };
        let meets = job.is_none()
            && !desk.waiting.is_empty()
            && (desk.ready.is_empty() || desk.resumed >= PATIENCE);
        (job, meets)
    });
    if meets {
        weave();
        return true;
    }
    let began = job.is_some();
    if let Some(task) = job.and_then(start) {
        DESK.with_borrow_mut(|desk| desk.ready.push_front(task));
    }
    let Some(mut task) = DESK.with_borrow_mut(|desk| {
        let task = desk.ready.pop_front();
        me.more
            .store(desk.paused.is_some() || desk.others(), Ordering::Relaxed);
        desk.resumed += 1;
        desk.running = task.as_ref().map_or(0, |task| task.code);
        task
    }) else {
        return began;
    };
    task.vm.meets = task.alone < ALONE;
    if !task.vm.meets {
        task.alone = 0;
    }
    me.wish.clear();
    CURRENT.set(Some((index, task.id)));
    RUNNING.set(Some(Arc::clone(&task.program)));
    crate::log::enter(task.request.clone());
    let result = match task.failed.take() {
        Some(error) => Err(error),
        None => task.vm.resume(),
    };
    crate::log::enter(None);
    RUNNING.set(None);
    CURRENT.set(None);
    let park = |task: Box<Task>| {
        DESK.with_borrow_mut(|desk| desk.parked.insert(task.id, task));
    };
    match result {
        Err(error) if error.message == BLOCKED => park(task),
        Err(error) if error.message == YIELDED => DESK.with_borrow_mut(|desk| {
            desk.yielded = true;
            desk.resumed = PATIENCE;
            desk.ready.push_back(task);
        }),
        Err(error) if error.message == MEETS => {
            DESK.with_borrow_mut(|desk| desk.waiting.push_back(task));
        }
        Err(error)
            if task.done.is_none()
                && crate::record::failing(task.id, index, keeps_failures(&task.program))
                    .is_err() =>
        {
            task.failed = Some(error);
            park(task);
        }
        result => {
            let task = *task;
            finish(result.map(drop), task.done, &task.program, task.id);
        }
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
const TICK: std::time::Duration = std::time::Duration::from_millis(1);

#[cfg(not(target_arch = "wasm32"))]
static TICKING: AtomicBool = AtomicBool::new(false);
#[cfg(not(target_arch = "wasm32"))]
static CLOCK: OnceLock<std::thread::Thread> = OnceLock::new();

#[cfg(not(target_arch = "wasm32"))]
static PRESSED: Mutex<Option<std::time::Instant>> = Mutex::new(None);

#[cfg(not(target_arch = "wasm32"))]
fn press(at_once: bool) -> bool {
    let now = std::time::Instant::now();
    if at_once {
        let mut pressed = lock(&PRESSED);
        if pressed.is_some_and(|before| now - before < TICK) {
            return true;
        }
        *pressed = Some(now);
    }
    let queued = lock(&POOL).extra();
    let mut native = false;
    for worker in workers() {
        if worker.native.load(Ordering::SeqCst) {
            native = true;
            if queued
                || worker.more.load(Ordering::Relaxed)
                || !lock(&worker.inbox).woken.is_empty()
            {
                worker.wish.press();
                if at_once {
                    worker.wish.press();
                }
            }
        }
    }
    native
}

#[cfg(not(target_arch = "wasm32"))]
fn run_clock() {
    let workers = workers();
    let _ = CLOCK.set(std::thread::current());
    loop {
        if !TICKING.load(Ordering::SeqCst) {
            std::thread::park();
            continue;
        }
        std::thread::sleep(TICK);
        if !press(false) {
            TICKING.store(false, Ordering::SeqCst);
            if workers
                .iter()
                .any(|worker| worker.native.load(Ordering::SeqCst))
            {
                TICKING.store(true, Ordering::SeqCst);
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn wish() -> Option<&'static Wish> {
    let Some((index, _)) = CURRENT.get() else {
        return crate::interrupt::wish();
    };
    Some(&WORKERS.get()?[index].wish)
}

#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn wish() -> Option<&'static Wish> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
pub fn calculate<T>(run: impl FnOnce() -> T) -> T {
    let Some((index, _)) = CURRENT.get() else {
        return run();
    };
    let me = &workers()[index];
    me.calculating();
    let result = run();
    me.native.store(false, Ordering::Release);
    result
}

#[cfg(target_arch = "wasm32")]
pub fn calculate<T>(run: impl FnOnce() -> T) -> T {
    run()
}

#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub fn paused() -> bool {
    CURRENT.get().is_some() && DESK.with_borrow(|desk| desk.paused.is_some())
}

#[cfg(target_arch = "wasm32")]
#[must_use]
pub fn paused() -> bool {
    false
}

#[cfg(not(target_arch = "wasm32"))]
pub fn pause() {
    let Some((index, task)) = CURRENT.get() else {
        return;
    };
    let me = &workers()[index];
    if !me.native.load(Ordering::Relaxed) || DESK.with_borrow(|desk| desk.paused.is_some()) {
        me.wish.clear();
        return;
    }
    CURRENT.set(None);
    let program = RUNNING.take();
    let request = crate::log::current();
    let waiting = DESK.with_borrow_mut(|desk| {
        desk.paused = Some(desk.running);
        desk.yielded = true;
        desk.ready.len() + desk.waiting.len() + lock(&me.inbox).woken.len()
    });
    for _ in 0..=waiting {
        if !turn(index) {
            break;
        }
    }
    let more = DESK.with_borrow_mut(|desk| {
        desk.running = desk.paused.take().unwrap_or_default();
        desk.others()
    });
    me.more.store(more, Ordering::Relaxed);
    me.wish.clear();
    me.calculating();
    crate::log::enter(request);
    RUNNING.set(program);
    CURRENT.set(Some((index, task)));
}

#[cfg(target_arch = "wasm32")]
pub fn pause() {}

#[cfg(not(target_arch = "wasm32"))]
fn report(mut error: Error, program: &Program, task: u64) {
    error.message = format!("in a spawned task: {}", error.message);
    let mut world = lock(&program.world);
    if let Some((first, errors)) = &mut world.failures {
        if task >= *first {
            errors.push(error);
            program.wake.notify_all();
        }
        return;
    }
    crate::log::catch_up();
    eprintln!("{}", render(&error));
    std::process::exit(1);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn render(error: &Error) -> String {
    match PROGRAM.get() {
        Some((path, source)) => error.report(path, source),
        None if crate::error::json() => error.to_json("", "").to_string(),
        None => format!("{} {}", error.heading(), error.message),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn place(error: &Error) -> String {
    error.place(PROGRAM.get().map_or("", |(path, _)| path.as_str()))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn program_dir() -> PathBuf {
    PROGRAM
        .get()
        .and_then(|(path, _)| std::path::Path::new(path).parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests;
