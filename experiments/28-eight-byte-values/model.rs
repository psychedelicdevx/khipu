use std::cell::{RefCell, UnsafeCell};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Instant;

trait Place<T> {
    fn new(value: T) -> Self;
    fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R;
    fn write<R>(&self, f: impl FnOnce(&mut T) -> R) -> R;
}

impl<T> Place<T> for RefCell<T> {
    fn new(value: T) -> Self {
        RefCell::new(value)
    }
    #[inline(always)]
    fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.borrow())
    }
    #[inline(always)]
    fn write<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        f(&mut self.borrow_mut())
    }
}

struct Bare<T>(UnsafeCell<T>);

impl<T> Place<T> for Bare<T> {
    fn new(value: T) -> Self {
        Bare(UnsafeCell::new(value))
    }
    #[inline(always)]
    fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        // SAFETY: no closure passed to `read` or `write` below reaches another place of the heap.
        f(unsafe { &*self.0.get() })
    }
    #[inline(always)]
    fn write<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        // SAFETY: as in `read`.
        f(unsafe { &mut *self.0.get() })
    }
}

trait Room: 'static + Sized {
    type Of<T>: Place<T>;
}
struct Checked;
struct Unchecked;
impl Room for Checked {
    type Of<T> = RefCell<T>;
}
impl Room for Unchecked {
    type Of<T> = Bare<T>;
}

type Shape = Rc<[Rc<str>]>;

#[allow(dead_code)]
enum List<W> {
    Values(Vec<W>),
    Numbers(Vec<f64>),
    Bools(Vec<bool>),
    Range(i64, i64),
}

impl<W: Word> List<W> {
    #[inline]
    fn get(&self, at: usize) -> Option<W> {
        match self {
            List::Values(items) => items.get(at).cloned(),
            List::Numbers(items) => items.get(at).map(|n| W::number(*n)),
            List::Bools(items) => items.get(at).map(|b| W::bool(*b)),
            List::Range(from, to) => {
                (from + (at as i64) < *to).then(|| W::number((from + at as i64) as f64))
            }
        }
    }
    fn push(&mut self, value: W) {
        if let List::Values(items) = self {
            items.push(value);
        } else {
            let mut items: Vec<W> = (0..).map_while(|at| self.get(at)).collect();
            items.push(value);
            *self = List::Values(items);
        }
    }
}

struct Record<W> {
    shape: Shape,
    values: Vec<W>,
}

struct Function<W> {
    code: Vec<Code>,
    constants: Vec<W>,
    shapes: Vec<Shape>,
    caches: Vec<RefCell<Option<(Shape, u32)>>>,
}

type Cell<W, T> = <<W as Word>::Room as Room>::Of<T>;

trait Word: Clone + Sized + 'static {
    type Room: Room;
    fn number(n: f64) -> Self;
    fn bool(b: bool) -> Self;
    fn none() -> Self;
    fn text(text: &str) -> Self;
    fn list(list: Rc<Cell<Self, List<Self>>>) -> Self;
    fn record(record: Rc<Cell<Self, Record<Self>>>) -> Self;
    fn function(function: Rc<Function<Self>>) -> Self;
    fn as_number(&self) -> Option<f64>;
    fn as_bool(&self) -> Option<bool>;
    fn is_none(&self) -> bool;
    fn as_text(&self) -> Option<&String>;
    fn as_list(&self) -> Option<&Cell<Self, List<Self>>>;
    fn as_record(&self) -> Option<&Cell<Self, Record<Self>>>;
    fn as_function(&self) -> Option<Rc<Function<Self>>>;
}

#[allow(dead_code)]
enum Plain<R: Room, const N: usize> {
    Number(f64),
    Bool(bool),
    None,
    Str(Rc<String>),
    Bytes(Rc<Vec<u8>>),
    List(Rc<R::Of<List<Self>>>),
    Record(Rc<R::Of<Record<Self>>>),
    Function(Rc<Function<Self>>),
    Native(&'static u64),
    Cell(Rc<R::Of<Self>>),
    StructDef(Rc<[u64; 8]>),
    Instance(Rc<R::Of<Vec<Self>>>),
    EnumDef(Rc<[u64; 5]>),
    Enum(Rc<Vec<Self>>),
    Channel(Arc<u64>),
    Padding([u64; N]),
}

impl<R: Room, const N: usize> Clone for Plain<R, N> {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            Plain::Number(n) => Plain::Number(*n),
            Plain::Bool(b) => Plain::Bool(*b),
            Plain::None => Plain::None,
            Plain::Str(rc) => Plain::Str(Rc::clone(rc)),
            Plain::Bytes(rc) => Plain::Bytes(Rc::clone(rc)),
            Plain::List(rc) => Plain::List(Rc::clone(rc)),
            Plain::Record(rc) => Plain::Record(Rc::clone(rc)),
            Plain::Function(rc) => Plain::Function(Rc::clone(rc)),
            Plain::Native(native) => Plain::Native(native),
            Plain::Cell(rc) => Plain::Cell(Rc::clone(rc)),
            Plain::StructDef(rc) => Plain::StructDef(Rc::clone(rc)),
            Plain::Instance(rc) => Plain::Instance(Rc::clone(rc)),
            Plain::EnumDef(rc) => Plain::EnumDef(Rc::clone(rc)),
            Plain::Enum(rc) => Plain::Enum(Rc::clone(rc)),
            Plain::Channel(channel) => Plain::Channel(Arc::clone(channel)),
            Plain::Padding(words) => Plain::Padding(*words),
        }
    }
}

impl<R: Room, const N: usize> Word for Plain<R, N> {
    type Room = R;
    #[inline(always)]
    fn number(n: f64) -> Self {
        Plain::Number(n)
    }
    #[inline(always)]
    fn bool(b: bool) -> Self {
        Plain::Bool(b)
    }
    #[inline(always)]
    fn none() -> Self {
        Plain::None
    }
    fn text(text: &str) -> Self {
        Plain::Str(Rc::new(text.to_string()))
    }
    fn list(list: Rc<Cell<Self, List<Self>>>) -> Self {
        Plain::List(list)
    }
    fn record(record: Rc<Cell<Self, Record<Self>>>) -> Self {
        Plain::Record(record)
    }
    fn function(function: Rc<Function<Self>>) -> Self {
        Plain::Function(function)
    }
    #[inline(always)]
    fn as_number(&self) -> Option<f64> {
        match self {
            Plain::Number(n) => Some(*n),
            _ => None,
        }
    }
    #[inline(always)]
    fn as_bool(&self) -> Option<bool> {
        match self {
            Plain::Bool(b) => Some(*b),
            _ => None,
        }
    }
    #[inline(always)]
    fn is_none(&self) -> bool {
        matches!(self, Plain::None)
    }
    #[inline(always)]
    fn as_text(&self) -> Option<&String> {
        match self {
            Plain::Str(text) => Some(text),
            _ => None,
        }
    }
    #[inline(always)]
    fn as_list(&self) -> Option<&Cell<Self, List<Self>>> {
        match self {
            Plain::List(list) => Some(list),
            _ => None,
        }
    }
    #[inline(always)]
    fn as_record(&self) -> Option<&Cell<Self, Record<Self>>> {
        match self {
            Plain::Record(record) => Some(record),
            _ => None,
        }
    }
    #[inline(always)]
    fn as_function(&self) -> Option<Rc<Function<Self>>> {
        match self {
            Plain::Function(function) => Some(Rc::clone(function)),
            _ => None,
        }
    }
}

const STR: u64 = 0;
const LIST: u64 = 1;
const RECORD: u64 = 2;
const FUNCTION: u64 = 3;
const INSTANCE: u64 = 4;
const CELL: u64 = 5;
const BYTES: u64 = 6;
const NATIVE: u64 = 7;
const STRUCT_DEF: u64 = 8;
const ENUM_DEF: u64 = 9;
const ENUM: u64 = 10;
const CHANNEL: u64 = 11;
const FLOAT: u64 = 12;
const POINTER: u64 = 0x0000_ffff_ffff_fff8;

trait Bits: 'static {
    type Raw: Copy + PartialEq;
    const NONE: Self::Raw;
    const FALSE: Self::Raw;
    const TRUE: Self::Raw;
    fn number(n: f64) -> Self::Raw;
    fn as_number(bits: Self::Raw) -> Option<f64>;
    fn is_pointer(bits: Self::Raw) -> bool;
    fn kind(bits: Self::Raw) -> u64;
    fn is(bits: Self::Raw, kind: u64) -> bool;
    fn pointer(kind: u64, address: u64) -> Self::Raw;
    fn address(bits: Self::Raw) -> u64;
}

struct Wide;

const NUMBER: u64 = 13;
const BOOL: u64 = 14;
const NONE: u64 = 15;

impl Bits for Wide {
    type Raw = (u64, u64);
    const NONE: (u64, u64) = (NONE, 0);
    const FALSE: (u64, u64) = (BOOL, 0);
    const TRUE: (u64, u64) = (BOOL, 1);
    #[inline(always)]
    fn number(n: f64) -> (u64, u64) {
        (NUMBER, n.to_bits())
    }
    #[inline(always)]
    fn as_number(bits: (u64, u64)) -> Option<f64> {
        (bits.0 == NUMBER).then(|| f64::from_bits(bits.1))
    }
    #[inline(always)]
    fn is_pointer(bits: (u64, u64)) -> bool {
        bits.0 < NUMBER
    }
    #[inline(always)]
    fn kind(bits: (u64, u64)) -> u64 {
        bits.0
    }
    #[inline(always)]
    fn is(bits: (u64, u64), kind: u64) -> bool {
        bits.0 == kind
    }
    #[inline(always)]
    fn pointer(kind: u64, address: u64) -> (u64, u64) {
        (kind, address)
    }
    #[inline(always)]
    fn address(bits: (u64, u64)) -> u64 {
        bits.1
    }
}

struct NanBox;

impl Bits for NanBox {
    type Raw = u64;
    #[inline(always)]
    fn address(bits: u64) -> u64 {
        bits & POINTER
    }
    const NONE: u64 = 0xfff9 << 48;
    const FALSE: u64 = 0xfff9 << 48 | 2;
    const TRUE: u64 = 0xfff9 << 48 | 3;
    #[inline(always)]
    fn number(n: f64) -> u64 {
        n.to_bits()
    }
    #[inline(always)]
    fn as_number(bits: u64) -> Option<f64> {
        (bits < 0xfff9 << 48).then(|| f64::from_bits(bits))
    }
    #[inline(always)]
    fn is_pointer(bits: u64) -> bool {
        bits >= 0xfffa << 48
    }
    #[inline(always)]
    fn kind(bits: u64) -> u64 {
        ((bits >> 48) - 0xfffa) + (bits & 1) * 6
    }
    #[inline(always)]
    fn is(bits: u64, kind: u64) -> bool {
        bits & (0xffff << 48 | 1) == Self::pointer(kind, 0)
    }
    #[inline(always)]
    fn pointer(kind: u64, address: u64) -> u64 {
        (0xfffa + kind % 6) << 48 | address | kind / 6
    }
}

struct Tagged;

impl Bits for Tagged {
    type Raw = u64;
    #[inline(always)]
    fn address(bits: u64) -> u64 {
        bits & POINTER
    }
    const NONE: u64 = 1;
    const FALSE: u64 = 5;
    const TRUE: u64 = 9;
    #[inline(always)]
    fn number(n: f64) -> u64 {
        let bits = n.to_bits();
        let top = bits >> 60 & 7;
        if (top == 3 || top == 4) && bits != 0x3000_0000_0000_0000 {
            bits.rotate_left(3) & !3 | 2
        } else if bits == 0 {
            0x8000_0000_0000_0002
        } else {
            Self::pointer(FLOAT, Rc::into_raw(Rc::new(n)) as u64)
        }
    }
    #[inline(always)]
    fn as_number(bits: u64) -> Option<f64> {
        if bits & 3 == 2 {
            if bits == 0x8000_0000_0000_0002 {
                return Some(0.0);
            }
            return Some(f64::from_bits(
                ((2 - (bits >> 63)) | (bits & !3)).rotate_right(3),
            ));
        }
        // SAFETY: the kind says the word came from `Rc::<f64>::into_raw` and still owns a count.
        Self::is(bits, FLOAT).then(|| unsafe { *((bits & POINTER) as *const f64) })
    }
    #[inline(always)]
    fn is_pointer(bits: u64) -> bool {
        bits & 3 == 0
    }
    #[inline(always)]
    fn kind(bits: u64) -> u64 {
        bits >> 48
    }
    #[inline(always)]
    fn is(bits: u64, kind: u64) -> bool {
        bits & (0xffff << 48 | 3) == kind << 48
    }
    #[inline(always)]
    fn pointer(kind: u64, address: u64) -> u64 {
        kind << 48 | address
    }
}

struct Small<B: Bits, R: Room>(B::Raw, PhantomData<(B, R)>);

macro_rules! each_kind {
    ($kind:expr, $call:ident, $room:ty, $word:ty) => {
        match $kind {
            STR => $call!(Rc, String),
            LIST => $call!(Rc, <$room as Room>::Of<List<$word>>),
            RECORD => $call!(Rc, <$room as Room>::Of<Record<$word>>),
            FUNCTION => $call!(Rc, Function<$word>),
            INSTANCE => $call!(Rc, <$room as Room>::Of<Vec<$word>>),
            CELL => $call!(Rc, <$room as Room>::Of<$word>),
            BYTES => $call!(Rc, Vec<u8>),
            NATIVE => {}
            STRUCT_DEF => $call!(Rc, [u64; 8]),
            ENUM_DEF => $call!(Rc, [u64; 5]),
            ENUM => $call!(Rc, Vec<$word>),
            CHANNEL => $call!(Arc, u64),
            _ => $call!(Rc, f64),
        }
    };
}

impl<B: Bits, R: Room> Clone for Small<B, R> {
    #[inline]
    fn clone(&self) -> Self {
        if B::is_pointer(self.0) {
            let address = B::address(self.0);
            // SAFETY: the kind names the type the address was made from by `into_raw`.
            macro_rules! add {
                ($shared:ident, $inner:ty) => {
                    unsafe { $shared::increment_strong_count(address as *const $inner) }
                };
            }
            each_kind!(B::kind(self.0), add, R, Self);
        }
        Small(self.0, PhantomData)
    }
}

impl<B: Bits, R: Room> Drop for Small<B, R> {
    #[inline]
    fn drop(&mut self) {
        if B::is_pointer(self.0) {
            let address = B::address(self.0);
            // SAFETY: as in `clone`, and this word owns one count.
            macro_rules! take {
                ($shared:ident, $inner:ty) => {
                    unsafe { $shared::decrement_strong_count(address as *const $inner) }
                };
            }
            each_kind!(B::kind(self.0), take, R, Self);
        }
    }
}

impl<B: Bits, R: Room> Small<B, R> {
    fn own<T>(kind: u64, value: Rc<T>) -> Self {
        let address = Rc::into_raw(value) as u64;
        assert!(address & !POINTER == 0);
        Small(B::pointer(kind, address), PhantomData)
    }
    #[inline(always)]
    fn view<T>(&self, kind: u64) -> Option<&T> {
        // SAFETY: callers pair each kind with the type `own` was given for it.
        B::is(self.0, kind).then(|| unsafe { &*(B::address(self.0) as *const T) })
    }
}

impl<B: Bits, R: Room> Word for Small<B, R> {
    type Room = R;
    #[inline(always)]
    fn number(n: f64) -> Self {
        Small(B::number(n), PhantomData)
    }
    #[inline(always)]
    fn bool(b: bool) -> Self {
        Small(if b { B::TRUE } else { B::FALSE }, PhantomData)
    }
    #[inline(always)]
    fn none() -> Self {
        Small(B::NONE, PhantomData)
    }
    fn text(text: &str) -> Self {
        Self::own(STR, Rc::new(text.to_string()))
    }
    fn list(list: Rc<Cell<Self, List<Self>>>) -> Self {
        Self::own(LIST, list)
    }
    fn record(record: Rc<Cell<Self, Record<Self>>>) -> Self {
        Self::own(RECORD, record)
    }
    fn function(function: Rc<Function<Self>>) -> Self {
        Self::own(FUNCTION, function)
    }
    #[inline(always)]
    fn as_number(&self) -> Option<f64> {
        B::as_number(self.0)
    }
    #[inline(always)]
    fn as_bool(&self) -> Option<bool> {
        if self.0 == B::TRUE {
            Some(true)
        } else {
            (self.0 == B::FALSE).then_some(false)
        }
    }
    #[inline(always)]
    fn is_none(&self) -> bool {
        self.0 == B::NONE
    }
    #[inline(always)]
    fn as_text(&self) -> Option<&String> {
        self.view(STR)
    }
    #[inline(always)]
    fn as_list(&self) -> Option<&Cell<Self, List<Self>>> {
        self.view(LIST)
    }
    #[inline(always)]
    fn as_record(&self) -> Option<&Cell<Self, Record<Self>>> {
        self.view(RECORD)
    }
    #[inline(always)]
    fn as_function(&self) -> Option<Rc<Function<Self>>> {
        self.view::<Function<Self>>(FUNCTION).map(|function| {
            // SAFETY: the reference comes from `Rc::into_raw`, and the count added is the new owner's.
            unsafe {
                Rc::increment_strong_count(function);
                Rc::from_raw(function)
            }
        })
    }
}

#[derive(Clone, Copy)]
enum Code {
    Constant(u16),
    None,
    Get(u16),
    Set(u16),
    Pop,
    Add,
    Sub,
    Mul,
    UpdateLocal(u16),
    UpdateLocalConst(u16, u16),
    JumpUnlessLess(u32),
    JumpUnlessEqual(u32),
    Jump(u32),
    ForNext(u16, u32),
    Index,
    GetField(u16),
    GetLocalField(u16, u16),
    SetField(u16),
    NewList,
    Push,
    NewRecord(u16),
    Call(u16),
    Return,
}

fn equal<W: Word>(a: &W, b: &W) -> bool {
    if let (Some(x), Some(y)) = (a.as_number(), b.as_number()) {
        return x == y;
    }
    if let (Some(x), Some(y)) = (a.as_text(), b.as_text()) {
        return x == y;
    }
    if let (Some(x), Some(y)) = (a.as_bool(), b.as_bool()) {
        return x == y;
    }
    a.is_none() && b.is_none()
}

enum Tracked<W: Word> {
    List(Weak<Cell<W, List<W>>>),
    Record(Weak<Cell<W, Record<W>>>),
}

struct Heap<W: Word> {
    objects: Vec<Tracked<W>>,
    prune_at: usize,
}

impl<W: Word> Heap<W> {
    fn track(&mut self, object: Tracked<W>) {
        self.objects.push(object);
        if self.objects.len() >= self.prune_at {
            self.objects.retain(|object| match object {
                Tracked::List(weak) => weak.strong_count() > 0,
                Tracked::Record(weak) => weak.strong_count() > 0,
            });
            self.prune_at = self.objects.len() + (self.objects.len() / 2).max(4096);
        }
    }
    fn list(&mut self, list: List<W>) -> W {
        let list = Rc::new(Place::new(list));
        self.track(Tracked::List(Rc::downgrade(&list)));
        W::list(list)
    }
    fn record(&mut self, shape: &Shape, values: Vec<W>) -> W {
        let record = Rc::new(Place::new(Record {
            shape: Rc::clone(shape),
            values,
        }));
        self.track(Tracked::Record(Rc::downgrade(&record)));
        W::record(record)
    }
}

struct Frame<W> {
    function: Rc<Function<W>>,
    ip: usize,
    base: usize,
}

impl<W: Word> Function<W> {
    fn field(&self, ip: usize, shape: &Shape, name: u16) -> usize {
        let cache = &self.caches[ip];
        if let Some((known, at)) = &*cache.borrow()
            && Rc::ptr_eq(known, shape)
        {
            return *at as usize;
        }
        let name = self.constants[name as usize].as_text().expect("a name");
        let at = shape
            .iter()
            .position(|field| **field == **name)
            .expect("a field");
        *cache.borrow_mut() = Some((Rc::clone(shape), at as u32));
        at
    }

    fn read_field(&self, ip: usize, target: &W, name: u16) -> W {
        target.as_record().expect("a record").read(|record| {
            let at = self.field(ip, &record.shape, name);
            record.values[at].clone()
        })
    }
}

fn run<W: Word>(main: Rc<Function<W>>, args: Vec<W>, heap: &mut Heap<W>) -> W {
    let mut stack: Vec<W> = Vec::with_capacity(1024);
    let mut frames: Vec<Frame<W>> = Vec::with_capacity(64);
    stack.extend(args);
    let mut function = main;
    let mut ip = 0;
    let mut base = 0;
    'frames: loop {
        let code: &[Code] = &function.code;
        macro_rules! numbers {
            ($fast:expr) => {{
                let b = stack.pop().expect("operand");
                let top = stack.last_mut().expect("operand");
                match (top.as_number(), b.as_number()) {
                    (Some(x), Some(y)) => *top = W::number($fast(x, y)),
                    _ => panic!("numbers"),
                }
            }};
        }
        macro_rules! update {
            ($slot:expr, $value:expr) => {{
                let value: W = $value;
                let place = &mut stack[base + $slot as usize];
                match (place.as_number(), value.as_number()) {
                    (Some(x), Some(y)) => *place = W::number(x + y),
                    _ => panic!("numbers"),
                }
            }};
        }
        loop {
            let op = code[ip];
            ip += 1;
            match op {
                Code::Constant(at) => stack.push(function.constants[at as usize].clone()),
                Code::None => stack.push(W::none()),
                Code::Get(slot) => {
                    let value = stack[base + slot as usize].clone();
                    stack.push(value);
                }
                Code::Set(slot) => {
                    let value = stack.pop().expect("a value");
                    stack[base + slot as usize] = value;
                }
                Code::Pop => {
                    stack.pop();
                }
                Code::Add => numbers!(|x, y| x + y),
                Code::Sub => numbers!(|x, y| x - y),
                Code::Mul => numbers!(|x, y| x * y),
                Code::UpdateLocal(slot) => update!(slot, stack.pop().expect("a value")),
                Code::UpdateLocalConst(slot, at) => {
                    update!(slot, function.constants[at as usize].clone());
                }
                Code::JumpUnlessLess(target) => {
                    let b = stack.pop().expect("operand");
                    let a = stack.pop().expect("operand");
                    match (a.as_number(), b.as_number()) {
                        (Some(x), Some(y)) if x < y => {}
                        (Some(_), Some(_)) => ip = target as usize,
                        _ => panic!("numbers"),
                    }
                }
                Code::JumpUnlessEqual(target) => {
                    let b = stack.pop().expect("operand");
                    let a = stack.pop().expect("operand");
                    if !equal(&a, &b) {
                        ip = target as usize;
                    }
                }
                Code::Jump(target) => ip = target as usize,
                Code::ForNext(slot, exit) => {
                    let at = base + slot as usize;
                    let count = stack[at + 1].as_number().expect("a counter");
                    let next = stack[at]
                        .as_list()
                        .expect("a list")
                        .read(|list| list.get(count as usize));
                    match next {
                        Some(item) => {
                            stack[at + 1] = W::number(count + 1.0);
                            stack.push(item);
                        }
                        None => ip = exit as usize,
                    }
                }
                Code::Index => {
                    let index = stack.pop().expect("an index");
                    let target = stack.pop().expect("a target");
                    let at = index.as_number().expect("a number");
                    let item = target
                        .as_list()
                        .expect("a list")
                        .read(|list| list.get(at as usize));
                    stack.push(item.expect("in range"));
                }
                Code::GetField(name) => {
                    let target = stack.pop().expect("a target");
                    let value = function.read_field(ip - 1, &target, name);
                    stack.push(value);
                }
                Code::GetLocalField(slot, name) => {
                    let value = function.read_field(ip - 1, &stack[base + slot as usize], name);
                    stack.push(value);
                }
                Code::SetField(name) => {
                    let value = stack.pop().expect("a value");
                    let target = stack.pop().expect("a target");
                    target.as_record().expect("a record").write(|record| {
                        let at = function.field(ip - 1, &record.shape, name);
                        record.values[at] = value;
                    });
                }
                Code::NewList => stack.push(heap.list(List::Values(Vec::new()))),
                Code::Push => {
                    let value = stack.pop().expect("a value");
                    let target = stack.pop().expect("a target");
                    target
                        .as_list()
                        .expect("a list")
                        .write(|list| list.push(value));
                }
                Code::NewRecord(at) => {
                    let shape = &function.shapes[at as usize];
                    let values = stack.split_off(stack.len() - shape.len());
                    stack.push(heap.record(shape, values));
                }
                Code::Call(argc) => {
                    let args_at = stack.len() - argc as usize;
                    let callee = stack[args_at - 1].as_function().expect("a function");
                    frames.push(Frame {
                        function: std::mem::replace(&mut function, callee),
                        ip,
                        base,
                    });
                    ip = 0;
                    base = args_at;
                    continue 'frames;
                }
                Code::Return => {
                    let result = stack.pop().expect("a result");
                    let Some(caller) = frames.pop() else {
                        return result;
                    };
                    stack.truncate(base - 1);
                    stack.push(result);
                    function = caller.function;
                    ip = caller.ip;
                    base = caller.base;
                    continue 'frames;
                }
            }
        }
    }
}

fn shape(names: &[&str]) -> Shape {
    names.iter().map(|name| Rc::from(*name)).collect()
}

fn function<W: Word>(code: Vec<Code>, constants: Vec<W>, shapes: Vec<Shape>) -> Rc<Function<W>> {
    Rc::new(Function {
        caches: code.iter().map(|_| RefCell::new(None)).collect(),
        code,
        constants,
        shapes,
    })
}

fn program<W: Word>(name: &str) -> W {
    use Code::{
        Add, Call, Constant, ForNext, Get, GetField, GetLocalField, Index, Jump, JumpUnlessEqual,
        JumpUnlessLess, Mul, NewList, NewRecord, Pop, Push, Return, Set, SetField, Sub,
        UpdateLocal, UpdateLocalConst,
    };
    let n = W::number;
    let heap = &mut Heap {
        objects: Vec::new(),
        prune_at: 4096,
    };
    match name {
        "arithmetic" => {
            let code = vec![
                Get(0),
                Constant(0),
                JumpUnlessLess(10),
                Get(0),
                Constant(1),
                Mul,
                UpdateLocal(1),
                UpdateLocalConst(0, 2),
                Get(1),
                Jump(12),
                Get(1),
                Return,
                Pop,
                Jump(0),
            ];
            let main = function(code, vec![n(1e7), n(2.0), n(1.0)], vec![]);
            run(main, vec![n(0.0), n(0.0)], heap)
        }
        "mixed_list" => {
            let mut rows = Vec::new();
            for at in 0..20_000 {
                rows.extend([
                    n(f64::from(at)),
                    W::text("row"),
                    W::bool(at % 3 == 0),
                    W::none(),
                ]);
            }
            let rows = heap.list(List::Values(rows));
            let code = vec![
                Get(1),
                Constant(0),
                JumpUnlessLess(33),
                NewList,
                Set(3),
                Get(0),
                Set(4),
                Constant(1),
                Set(5),
                ForNext(4, 15),
                Set(6),
                Get(3),
                Get(6),
                Push,
                Jump(9),
                Get(3),
                Set(0),
                Constant(1),
                Set(5),
                Get(5),
                Constant(2),
                JumpUnlessLess(31),
                Get(0),
                Get(5),
                Index,
                Code::None,
                JumpUnlessEqual(28),
                UpdateLocalConst(2, 3),
                UpdateLocalConst(5, 3),
                Jump(19),
                Jump(19),
                UpdateLocalConst(1, 3),
                Jump(0),
                Get(2),
                Return,
            ];
            let main = function(code, vec![n(60.0), n(0.0), n(80_000.0), n(1.0)], vec![]);
            let none = W::none;
            run(
                main,
                vec![rows, n(0.0), n(0.0), none(), none(), none(), none()],
                heap,
            )
        }
        "record_fields" => {
            let names = ["bolt", "nut", "washer", "screw", "nail"];
            let fields = shape(&["id", "name", "price", "count", "note"]);
            let stock = (0..5000)
                .map(|at| {
                    let values = vec![
                        n(f64::from(at)),
                        W::text(names[at as usize % 5]),
                        n(f64::from(at % 90) + 0.5),
                        n(100.0),
                        W::none(),
                    ];
                    heap.record(&fields, values)
                })
                .collect();
            let stock = heap.list(List::Values(stock));
            let code = vec![
                Get(1),
                Constant(0),
                JumpUnlessLess(25),
                Get(0),
                Set(3),
                Constant(1),
                Set(4),
                ForNext(3, 23),
                Set(5),
                GetLocalField(5, 4),
                Constant(3),
                JumpUnlessEqual(20),
                Get(5),
                GetLocalField(5, 5),
                Constant(2),
                Sub,
                SetField(5),
                GetLocalField(5, 6),
                UpdateLocal(2),
                Jump(7),
                GetLocalField(5, 5),
                UpdateLocal(2),
                Jump(7),
                UpdateLocalConst(1, 2),
                Jump(0),
                Get(2),
                Return,
            ];
            let constants = vec![
                n(400.0),
                n(0.0),
                n(1.0),
                W::text("bolt"),
                W::text("name"),
                W::text("count"),
                W::text("price"),
            ];
            let main = function(code, constants, vec![]);
            let none = W::none;
            run(
                main,
                vec![stock, n(0.0), n(0.0), none(), none(), none()],
                heap,
            )
        }
        "records_made" => {
            let code = vec![
                Get(0),
                Constant(0),
                JumpUnlessLess(17),
                Get(0),
                Constant(1),
                Get(0),
                Constant(2),
                Add,
                NewRecord(0),
                Set(2),
                GetLocalField(2, 3),
                GetLocalField(2, 4),
                Add,
                UpdateLocal(1),
                UpdateLocalConst(0, 2),
                Jump(0),
                Pop,
                Get(1),
                Return,
            ];
            let constants = vec![n(2e6), W::text("same"), n(1.0), W::text("x"), W::text("y")];
            let main = function(code, constants, vec![shape(&["x", "name", "y"])]);
            run(main, vec![n(0.0), n(0.0), W::none()], heap)
        }
        "calls" => {
            let pick = function(
                vec![
                    Get(2),
                    Constant(0),
                    JumpUnlessLess(5),
                    Get(0),
                    Return,
                    Get(1),
                    Return,
                ],
                vec![n(2e6)],
                vec![],
            );
            let code = vec![
                Get(0),
                Constant(0),
                JumpUnlessLess(17),
                Constant(1),
                Get(1),
                Get(2),
                Get(0),
                Call(3),
                Set(3),
                Get(3),
                Get(1),
                JumpUnlessEqual(13),
                UpdateLocalConst(4, 2),
                UpdateLocalConst(0, 2),
                Jump(0),
                Pop,
                Pop,
                Get(4),
                Return,
            ];
            let main = function(code, vec![n(4e6), W::function(pick), n(1.0)], vec![]);
            let args = vec![n(0.0), W::text("a"), W::text("b"), W::none(), n(0.0)];
            run(main, args, heap)
        }
        "tree" | "keep" => {
            let fields = vec![shape(&["left", "right", "value"])];
            let build = function(
                vec![
                    Get(0),
                    Constant(0),
                    JumpUnlessEqual(5),
                    Code::None,
                    Return,
                    Get(1),
                    Get(0),
                    Constant(1),
                    Sub,
                    Get(1),
                    Call(2),
                    Get(1),
                    Get(0),
                    Constant(1),
                    Sub,
                    Get(1),
                    Call(2),
                    Get(0),
                    NewRecord(0),
                    Return,
                ],
                vec![n(0.0), n(1.0)],
                fields,
            );
            let walk = function(
                vec![
                    Get(0),
                    Code::None,
                    JumpUnlessEqual(5),
                    Constant(0),
                    Return,
                    Get(1),
                    Get(0),
                    GetField(1),
                    Get(1),
                    Call(2),
                    Get(1),
                    Get(0),
                    GetField(2),
                    Get(1),
                    Call(2),
                    Add,
                    GetLocalField(0, 3),
                    Add,
                    Return,
                ],
                vec![n(0.0), W::text("left"), W::text("right"), W::text("value")],
                vec![],
            );
            let code = vec![
                Get(0),
                Constant(0),
                JumpUnlessLess(17),
                Constant(1),
                Constant(3),
                Constant(1),
                Call(2),
                Set(2),
                Constant(2),
                Get(2),
                Constant(2),
                Call(2),
                UpdateLocal(1),
                UpdateLocalConst(0, 4),
                Jump(0),
                Pop,
                Pop,
                Get(1),
                Return,
            ];
            let (times, depth) = if name == "tree" {
                (12.0, 14.0)
            } else {
                (1.0, 19.0)
            };
            let constants = vec![
                n(times),
                W::function(build),
                W::function(walk),
                n(depth),
                n(1.0),
            ];
            run(
                function(code, constants, vec![]),
                vec![n(0.0), n(0.0), W::none()],
                heap,
            )
        }
        _ => panic!("no program {name}"),
    }
}

fn special<B: Bits>() {
    for n in [
        0.0,
        -0.0,
        1.0,
        -1.5,
        f64::MAX,
        f64::MIN_POSITIVE,
        5e-324,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1e-77,
        1e77,
        1.727_233_711_018_889e-77,
    ] {
        let word = Small::<B, Checked>::number(n);
        assert_eq!(word.as_number().map(f64::to_bits), Some(n.to_bits()));
        assert!(!word.is_none() && word.as_bool().is_none() && word.as_text().is_none());
    }
    for nan in [f64::NAN, -f64::NAN, std::hint::black_box(0.0) / 0.0] {
        assert!(
            Small::<B, Checked>::number(nan)
                .as_number()
                .is_some_and(f64::is_nan)
        );
    }
    let text = Small::<B, Checked>::text("text");
    assert_eq!(text.clone().as_text().map(String::as_str), Some("text"));
    assert!(text.as_number().is_none() && text.as_list().is_none());
}

fn time<W: Word>(name: &str) {
    let start = Instant::now();
    let answer = program::<W>(name).as_number().expect("a number");
    println!("{answer} {}", start.elapsed().as_secs_f64() * 1000.0);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert_eq!(size_of::<Plain<Checked, 1>>(), 16);
    assert_eq!(size_of::<Plain<Checked, 3>>(), 32);
    assert_eq!(size_of::<Small<NanBox, Checked>>(), 8);
    assert_eq!(size_of::<Small<Wide, Checked>>(), 16);
    special::<NanBox>();
    special::<Tagged>();
    special::<Wide>();
    let name = args[2].as_str();
    match args[1].as_str() {
        "enum" => time::<Plain<Checked, 1>>(name),
        "enum32" => time::<Plain<Checked, 3>>(name),
        "unchecked" => time::<Plain<Unchecked, 1>>(name),
        "nanbox" => time::<Small<NanBox, Checked>>(name),
        "tagged" => time::<Small<Tagged, Checked>>(name),
        "wide" => time::<Small<Wide, Checked>>(name),
        other => panic!("no layout {other}"),
    }
}
