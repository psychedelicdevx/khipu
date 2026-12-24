use std::borrow::Borrow;
use std::cell::{Cell, Ref};
use std::collections::HashMap;
use std::fmt;
use std::io::Write;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use crate::value::{Closure, EnumValue, List, Native, Record, StructDef, Value};

pub const ALL: u32 = u32::MAX;
const BORN: u32 = 1;
const DIED: u32 = 2;
const SIZE: u32 = 3;
const READ: u32 = 4;
const WRITE: u32 = 5;
const GREAD: u32 = 6;
const GWRITE: u32 = 7;
const ENTER: u32 = 8;
const LEAVE: u32 = 9;
const INPUT: u32 = 10;
const OUTPUT: u32 = 11;
const PART: u32 = 12;
const ROOM: u32 = 13;

const INPUTS: [&str; 40] = [
    "accept#", "args#", "auth_hash#", "auth_token#", "db_begin#", "db_close#", "db_commit#",
    "db_connect#", "db_run#", "delete_file#", "env#", "fetch#", "file_exists#", "input#",
    "jwt_keypair#", "jwt_verify#", "auth_bearer#", "limit_address#", "limit_allow#",
    "limit_shared#", "list_dir#", "listen#", "metrics_render#", "now#", "random#", "read_bytes#",
    "read_file#", "receive", "redis_run#", "redis_subscribe#", "select#", "serve#", "serve_tls#",
    "session_key#", "session_open#", "session_seal#", "websocket_connect#", "websocket_protocol#",
    "channel", "websocket_request#",
];
const OUTPUTS: [&str; 20] = [
    "append_file#", "close", "emit#", "exit#", "handler", "log#", "log_level#", "log_requests#",
    "metrics#", "metrics_buckets#", "metrics_expose#", "metrics_requests#", "metrics_route#",
    "print", "respond#", "send", "session_keys#", "spawn", "write_bytes#", "write_file#",
];

const KINDS: [&str; 9] = [
    "alloc::string::String",
    "alloc::vec::Vec<u8>",
    "khipu::trace::RefCell<khipu::value::List>",
    "khipu::trace::RefCell<khipu::value::Record>",
    "khipu::value::Closure",
    "khipu::value::Instance",
    "khipu::value::EnumValue",
    "khipu::value::StructDef",
    "khipu::trace::RefCell<khipu::value::Value>",
];

fn kind_of<T: ?Sized>() -> Option<u32> {
    let name = std::any::type_name::<T>();
    KINDS.iter().position(|kind| *kind == name).map(|at| at as u32)
}

fn block(size: usize) -> usize {
    size.div_ceil(16) * 16
}

fn boxed<T>() -> usize {
    block(16 + size_of::<T>())
}

unsafe fn weigh(kind: u32, at: *const u8) -> usize {
    unsafe {
        match kind {
            0 => boxed::<String>() + block((*at.cast::<String>()).capacity()),
            1 => boxed::<Vec<u8>>() + block((*at.cast::<Vec<u8>>()).capacity()),
            2 => {
                boxed::<RefCell<List>>()
                    + match &*(*at.cast::<RefCell<List>>()).0.as_ptr() {
                        List::Values(items) => block(items.capacity() * 16),
                        List::Numbers(items) => block(items.capacity() * 8),
                        List::Bools(items) => block(items.capacity()),
                        List::Range(..) => 0,
                    }
            }
            3 => {
                boxed::<RefCell<Record>>()
                    + block((*(*at.cast::<RefCell<Record>>()).0.as_ptr()).values.capacity() * 16)
            }
            4 => boxed::<Closure>() + block((*at.cast::<Closure>()).captures.capacity() * 8),
            5 => {
                let instance = &*at.cast::<crate::value::Instance>();
                boxed::<crate::value::Instance>() + block(instance.made_fields().borrow().capacity() * 16)
            }
            6 => boxed::<EnumValue>() + block((*at.cast::<EnumValue>()).values.capacity() * 16),
            7 => boxed::<StructDef>() + block((*at.cast::<StructDef>()).methods.capacity() * 32),
            _ => boxed::<RefCell<Value>>(),
        }
    }
}

unsafe fn room(kind: u32, at: *const u8) -> usize {
    let spare = |full: usize, used: usize| block(full) - block(used);
    unsafe {
        match kind {
            0 => {
                let text = &*at.cast::<String>();
                spare(text.capacity(), text.len())
            }
            1 => {
                let bytes = &*at.cast::<Vec<u8>>();
                spare(bytes.capacity(), bytes.len())
            }
            2 => match &*(*at.cast::<RefCell<List>>()).0.as_ptr() {
                List::Values(items) => spare(items.capacity() * 16, items.len() * 16),
                List::Numbers(items) => spare(items.capacity() * 8, items.len() * 8),
                List::Bools(items) => spare(items.capacity(), items.len()),
                List::Range(..) => 0,
            },
            _ => 0,
        }
    }
}

#[derive(Default)]
struct State {
    ids: HashMap<usize, (u32, u32, u32, u32)>,
    next: u32,
    stores: HashMap<usize, u32>,
    names: HashMap<String, u32>,
    listed: Vec<String>,
    depth: u32,
    events: Vec<[u32; 4]>,
    file: Option<(std::fs::File, String)>,
}

thread_local! {
    static STATE: std::cell::RefCell<State> = std::cell::RefCell::new(State::default());
    static TICKS: Cell<u32> = const { Cell::new(0) };
    static QUIET: Cell<u32> = const { Cell::new(0) };
    static COPYING: Cell<bool> = const { Cell::new(false) };
    static MAIN: Cell<bool> = const { Cell::new(false) };
}

static ON: AtomicBool = AtomicBool::new(false);
static THREADS: AtomicU32 = AtomicU32::new(0);

#[must_use]
pub fn native() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    !OFF.get_or_init(|| std::env::var_os("TRACE_BYTECODE").is_some())
}

fn on() -> bool {
    ON.load(Relaxed) && QUIET.try_with(Cell::get) == Ok(0)
}

pub fn tick() {
    TICKS.set(TICKS.get().wrapping_add(1));
}

pub struct Ending;
impl Drop for Ending {
    fn drop(&mut self) {
        flush();
    }
}

impl State {
    fn log(&mut self, kind: u32, a: u32, b: u32) {
        let time = TICKS.get().wrapping_add(crate::value::charged() as u32);
        self.events.push([kind, a, b, time]);
        if self.events.len() >= 1 << 20 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let Some(base) = std::env::var_os("TRACE") else { return };
        let base = base.to_string_lossy().into_owned();
        let (file, path) = self.file.get_or_insert_with(|| {
            let path = format!("{base}.{}", THREADS.fetch_add(1, Relaxed));
            (std::fs::File::create(&path).expect("a place for the trace"), path)
        });
        let bytes = unsafe {
            std::slice::from_raw_parts(self.events.as_ptr().cast::<u8>(), self.events.len() * 16)
        };
        file.write_all(bytes).expect("the trace is written");
        std::fs::write(format!("{path}.names"), self.listed.join("\n")).expect("names are written");
        self.events.clear();
    }

    fn name(&mut self, name: &str) -> u32 {
        if let Some(at) = self.names.get(name) {
            return *at;
        }
        let at = self.listed.len() as u32;
        self.names.insert(name.to_string(), at);
        self.listed.push(name.to_string());
        at
    }

    fn store(&mut self, at: usize) -> u32 {
        let next = self.stores.len() as u32;
        *self.stores.entry(at).or_insert(next)
    }
}

fn state(run: impl FnOnce(&mut State)) {
    if on() {
        let _ = STATE.try_with(|state| run(&mut state.borrow_mut()));
    }
}

pub fn start() {
    if std::env::var_os("TRACE").is_some() {
        MAIN.set(true);
        ON.store(true, Relaxed);
    }
}

pub fn flush() {
    state(State::flush);
}

pub struct Quiet;
impl Quiet {
    #[must_use]
    pub fn new() -> Quiet {
        QUIET.set(QUIET.get() + 1);
        Quiet
    }
}
impl Drop for Quiet {
    fn drop(&mut self) {
        QUIET.set(QUIET.get() - 1);
    }
}

pub struct Copying(bool);
impl Copying {
    #[must_use]
    pub fn new() -> Copying {
        input();
        Copying(COPYING.replace(true))
    }
}
impl Drop for Copying {
    fn drop(&mut self) {
        COPYING.set(self.0);
    }
}

fn born(at: *const u8, kind: Option<u32>) {
    let Some(kind) = kind else { return };
    state(|s| {
        if s.depth == 0 && MAIN.get() {
            return;
        }
        s.next += 1;
        let (id, size) = (s.next, unsafe { weigh(kind, at) } as u32);
        let spare = unsafe { room(kind, at) } as u32;
        s.ids.insert(at as usize, (id, kind, size, spare));
        s.log(BORN, id, kind | u32::from(COPYING.get()) << 8);
        s.log(SIZE, id, size);
        s.log(ROOM, id, spare);
    });
}

pub fn renew<T>(rc: &Rc<T>) {
    born(Rc::as_ptr(rc).cast(), kind_of::<T>());
}

pub fn died(at: *const u8) {
    state(|s| {
        if let Some((id, ..)) = s.ids.remove(&(at as usize)) {
            s.log(DIED, id, 0);
        }
    });
}

pub fn resize(at: *const u8) {
    state(|s| {
        let Some((id, kind, size, spare)) = s.ids.get_mut(&(at as usize)) else { return };
        let now = unsafe { weigh(*kind, at) } as u32;
        let left = unsafe { room(*kind, at) } as u32;
        let (id, grew, filled) = (*id, now != *size, left != *spare);
        (*size, *spare) = (now, left);
        if grew {
            s.log(SIZE, id, now);
        }
        if filled {
            s.log(ROOM, id, left);
        }
    });
}

fn touch(event: u32, at: *const u8, slot: u32) {
    state(|s| {
        if let Some(&(id, ..)) = s.ids.get(&(at as usize)) {
            s.log(event, id, slot);
        }
    });
}

pub fn read(at: *const u8, slot: u32) {
    touch(READ, at, slot);
}

pub fn write(at: *const u8, slot: u32) {
    touch(WRITE, at, slot);
}

pub fn seen(value: &Value) {
    match value {
        Value::Str(rc) => read(Rc::as_ptr(rc).cast(), ALL),
        Value::Bytes(rc) => read(Rc::as_ptr(rc).cast(), ALL),
        Value::Function(rc) => read(Rc::as_ptr(rc).cast(), ALL),
        Value::Enum(rc) => read(Rc::as_ptr(rc).cast(), ALL),
        _ => {}
    }
}

pub fn global_read<T>(store: &Rc<T>, slot: u32) {
    state(|s| {
        let store = s.store(address(&store.0));
        s.log(GREAD, store, slot);
    });
}

pub fn global_write<T>(store: &Rc<T>, slot: u32) {
    state(|s| {
        let store = s.store(address(&store.0));
        s.log(GWRITE, store, slot);
    });
}

pub fn part(whole: usize, part: Option<&Value>) {
    state(|s| {
        let Some(&(id, ..)) = s.ids.get(&whole) else { return };
        let part = match part {
            Some(Value::Str(rc)) => s.ids.get(&address(&rc.0)).map_or(0, |found| found.0),
            _ => 0,
        };
        s.log(PART, id, part);
    });
}

pub fn parts(value: &Value, count: usize) {
    let at = match value {
        Value::List(rc) => address(&rc.0),
        Value::Record(rc) => address(&rc.0),
        Value::Instance(rc) => address(&rc.0),
        Value::Enum(rc) => address(&rc.0),
        Value::Function(rc) => address(&rc.0),
        _ => return,
    };
    for _ in 0..count {
        part(at, None);
    }
}

pub fn joined<R>(text: &mut Rc<String>, more: &Rc<String>, add: impl FnOnce(&mut Rc<String>) -> R) {
    let find = |at: usize| {
        let mut id = 0;
        state(|s| id = s.ids.get(&at).map_or(0, |found| found.0));
        id
    };
    let before = address(&text.0);
    let (left, right) = (find(before), find(address(&more.0)));
    add(text);
    let after = address(&text.0);
    if after == before {
        died(after as *const u8);
        renew(text);
    } else {
        resize(after as *const u8);
    }
    let whole = find(after);
    if whole != 0 {
        state(|s| {
            s.log(PART, whole, left);
            s.log(PART, whole, right);
        });
    }
}

pub fn input() {
    state(|s| s.log(INPUT, 0, 0));
}

pub fn enter(name: &str, native: bool, args: &[Value], closure: Option<&Rc<Closure>>) {
    state(|s| {
        s.depth += 1;
        let name = s.name(name);
        s.log(ENTER | u32::from(native) << 8, name, args.len() as u32);
    });
    if let Some(closure) = closure {
        read(Rc::as_ptr(closure).cast(), ALL);
    }
    args.iter().for_each(seen);
}

pub fn leave() {
    state(|s| {
        s.depth = s.depth.saturating_sub(1);
        s.log(LEAVE, 0, 0);
    });
}

pub struct Built(bool);
impl Built {
    #[must_use]
    pub fn new(native: &Native, args: &[Value]) -> Built {
        if !on() {
            return Built(false);
        }
        enter(native.name, true, args, None);
        if INPUTS.contains(&native.name) {
            input();
            if native.name.starts_with("serve") {
                flush();
            }
        } else if OUTPUTS.contains(&native.name) {
            state(|s| s.log(OUTPUT, 0, 0));
            if native.name == "exit#" {
                flush();
            }
        }
        Built(true)
    }
}
impl Drop for Built {
    fn drop(&mut self) {
        if self.0 {
            leave();
        }
    }
}

pub struct RefCell<T>(std::cell::RefCell<T>);

impl<T> RefCell<T> {
    pub const fn new(value: T) -> RefCell<T> {
        RefCell(std::cell::RefCell::new(value))
    }
    fn at(&self) -> *const u8 {
        std::ptr::from_ref(self).cast()
    }
    pub fn borrow(&self) -> Ref<'_, T> {
        self.borrow_at(ALL)
    }
    pub fn borrow_at(&self, slot: u32) -> Ref<'_, T> {
        read(self.at(), slot);
        self.0.borrow()
    }
    pub fn peek(&self) -> Ref<'_, T> {
        self.0.borrow()
    }
    pub fn borrow_mut(&self) -> RefMut<'_, T> {
        self.borrow_mut_at(ALL)
    }
    pub fn borrow_mut_at(&self, slot: u32) -> RefMut<'_, T> {
        write(self.at(), slot);
        RefMut(self.0.borrow_mut(), self.at())
    }
    pub fn try_borrow(&self) -> Result<Ref<'_, T>, std::cell::BorrowError> {
        self.0.try_borrow()
    }
    pub fn try_borrow_mut(&self) -> Result<std::cell::RefMut<'_, T>, std::cell::BorrowMutError> {
        self.0.try_borrow_mut()
    }
    pub fn take(&self) -> T
    where
        T: Default,
    {
        self.0.take()
    }
    pub fn into_inner(self) -> T {
        self.0.into_inner()
    }
}
impl<T: Default> Default for RefCell<T> {
    fn default() -> Self {
        RefCell::new(T::default())
    }
}

pub struct RefMut<'a, T>(std::cell::RefMut<'a, T>, *const u8);
impl<T> Deref for RefMut<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}
impl<T> DerefMut for RefMut<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}
impl<T> Drop for RefMut<'_, T> {
    fn drop(&mut self) {
        resize(self.1);
    }
}

pub struct Rc<T: ?Sized>(std::rc::Rc<T>);
pub struct Weak<T: ?Sized>(std::rc::Weak<T>);

fn address<T: ?Sized>(rc: &std::rc::Rc<T>) -> usize {
    std::rc::Rc::as_ptr(rc).cast::<u8>() as usize
}

impl<T> Rc<T> {
    pub fn new(value: T) -> Rc<T> {
        let rc = Rc(std::rc::Rc::new(value));
        if on() {
            renew(&rc);
        }
        rc
    }
}

impl<T: ?Sized> Rc<T> {
    #[must_use]
    pub fn ptr_eq(a: &Rc<T>, b: &Rc<T>) -> bool {
        std::rc::Rc::ptr_eq(&a.0, &b.0)
    }
    #[must_use]
    pub fn as_ptr(this: &Rc<T>) -> *const T {
        std::rc::Rc::as_ptr(&this.0)
    }
    #[must_use]
    pub fn strong_count(this: &Rc<T>) -> usize {
        std::rc::Rc::strong_count(&this.0)
    }
    #[must_use]
    pub fn weak_count(this: &Rc<T>) -> usize {
        std::rc::Rc::weak_count(&this.0)
    }
    #[must_use]
    pub fn downgrade(this: &Rc<T>) -> Weak<T> {
        Weak(std::rc::Rc::downgrade(&this.0))
    }
    pub fn get_mut(this: &mut Rc<T>) -> Option<&mut T> {
        std::rc::Rc::get_mut(&mut this.0)
    }
}

impl<T: Clone> Rc<T> {
    pub fn make_mut(this: &mut Rc<T>) -> &mut T {
        let before = address(&this.0);
        std::rc::Rc::make_mut(&mut this.0);
        if on() && address(&this.0) != before {
            renew(this);
        }
        std::rc::Rc::get_mut(&mut this.0).expect("made unique")
    }
}

impl<T: ?Sized> Weak<T> {
    #[must_use]
    pub fn upgrade(&self) -> Option<Rc<T>> {
        Some(Rc(self.0.upgrade()?))
    }
    #[must_use]
    pub fn strong_count(&self) -> usize {
        self.0.strong_count()
    }
}

impl<T: ?Sized> Clone for Rc<T> {
    fn clone(&self) -> Self {
        Rc(std::rc::Rc::clone(&self.0))
    }
}

impl<T: ?Sized> Drop for Rc<T> {
    fn drop(&mut self) {
        if ON.load(Relaxed) && std::rc::Rc::strong_count(&self.0) == 1 {
            died(address(&self.0) as *const u8);
        }
    }
}

impl<T: ?Sized> Deref for Rc<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}
impl<T: ?Sized> AsRef<T> for Rc<T> {
    fn as_ref(&self) -> &T {
        &self.0
    }
}
impl<T: ?Sized> Borrow<T> for Rc<T> {
    fn borrow(&self) -> &T {
        &self.0
    }
}
impl<T: ?Sized + fmt::Debug> fmt::Debug for Rc<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: ?Sized + fmt::Display> fmt::Display for Rc<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: ?Sized + PartialEq> PartialEq for Rc<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T: ?Sized + Eq> Eq for Rc<T> {}
impl<T: ?Sized + PartialOrd> PartialOrd for Rc<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.0.partial_cmp(&other.0)
    }
}
impl<T: ?Sized + Ord> Ord for Rc<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.cmp(&other.0)
    }
}
impl<T: ?Sized + std::hash::Hash> std::hash::Hash for Rc<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}
impl<T: Default> Default for Rc<T> {
    fn default() -> Self {
        Rc::new(T::default())
    }
}
impl From<&str> for Rc<str> {
    fn from(text: &str) -> Self {
        Rc(text.into())
    }
}
impl From<String> for Rc<str> {
    fn from(text: String) -> Self {
        Rc(text.into())
    }
}
impl<T> From<Vec<T>> for Rc<[T]> {
    fn from(items: Vec<T>) -> Self {
        Rc(items.into())
    }
}
impl<T> FromIterator<T> for Rc<[T]> {
    fn from_iter<I: IntoIterator<Item = T>>(items: I) -> Self {
        Rc(items.into_iter().collect())
    }
}
impl From<String> for Rc<String> {
    fn from(text: String) -> Self {
        Rc::new(text)
    }
}
