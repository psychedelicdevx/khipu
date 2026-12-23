"""builds.py <copy of the repository> count|direct|room3|room5

Changes the source of that copy into one of the throwaway builds of experiment 37."""

import sys
root, what = sys.argv[1], sys.argv[2]
def sub(f, a, b, n=1):
    p = f"{root}/{f}"; s = open(p).read(); assert s.count(a) == n, (f, a, s.count(a)); open(p, "w").write(s.replace(a, b))

def direct(take_rec, take_all):
    sub("src/vm.rs", """                        let mut given = self.stack.split_off(self.stack.len() - names.len());
                        let Value::StructDef(def) = self.stack.pop().expect("struct definition")
                        else {
                            fail!("only a struct can be built with { ... }");
                        };
""", """                        if let Value::StructDef(def) = &self.stack[self.stack.len() - names.len() - 1]
                            && def.fields.len() == names.len()
                            && def.fields.iter().zip(names.iter()).all(|(a, b)| a == b)
                        {
                            let def = Rc::clone(def);
                            let fields = %s;
                            self.stack.pop();
                            self.stack.push(Value::instance(Instance::new(def, fields)));
                            continue;
                        }
                        let mut given = self.stack.split_off(self.stack.len() - names.len());
                        let Value::StructDef(def) = self.stack.pop().expect("struct definition")
                        else {
                            fail!("only a struct can be built with { ... }");
                        };
""" % take_all)

if what == "direct":
    direct(None, "self.stack.split_off(self.stack.len() - names.len())")
elif what.startswith("room"):
    n = int(what[4:])
    direct(None, "crate::value::Slots::take(&mut self.stack, names.len())")
    sub("src/vm.rs", "let values = self.stack.split_off(self.stack.len() - shape.len());", "let values = crate::value::Slots::take(&mut self.stack, shape.len());")
    v = "src/value.rs"
    sub(v, "pub type Shape = Rc<[Rc<str>]>;", """pub type Shape = Rc<Vec<Rc<str>>>;

pub const ROOM: usize = %d;

pub enum Slots {
    Here([Value; ROOM]),
    There(Vec<Value>),
    Late(Vec<Value>, Rc<Lazy>),
}

impl Slots {
    pub fn take(stack: &mut Vec<Value>, count: usize) -> Slots {
        if count == ROOM {
            let mut last = stack.drain(stack.len() - ROOM..);
            return Slots::Here(std::array::from_fn(|_| last.next().unwrap_or(Value::None)));
        }
        Slots::There(stack.split_off(stack.len() - count))
    }

    pub fn clear(&mut self) {
        *self = Slots::There(Vec::new());
    }
}

impl From<Vec<Value>> for Slots {
    fn from(values: Vec<Value>) -> Slots {
        match <[Value; ROOM]>::try_from(values) {
            Ok(values) => Slots::Here(values),
            Err(values) => Slots::There(values),
        }
    }
}

impl std::ops::Deref for Slots {
    type Target = [Value];
    #[inline]
    fn deref(&self) -> &[Value] {
        match self {
            Slots::Here(values) => values,
            Slots::There(values) | Slots::Late(values, _) => values,
        }
    }
}

impl std::ops::DerefMut for Slots {
    #[inline]
    fn deref_mut(&mut self) -> &mut [Value] {
        match self {
            Slots::Here(values) => values,
            Slots::There(values) | Slots::Late(values, _) => values,
        }
    }
}
""" % n)
    sub(v, "    pub shape: Shape,\n    pub values: Vec<Value>,", "    pub shape: Shape,\n    pub values: Slots,")
    sub(v, "            shape: names.into(),\n            values,", "            shape: names.into(),\n            values: values.into(),")
    sub(v, "self.shape.iter().zip(&self.values)", "self.shape.iter().zip(self.values.iter())")
    sub(v, "    pub fields: Rc<[Rc<str>]>,", "    pub fields: Shape,")
    s = open(f"{root}/{v}").read()
    a = s.index("pub struct Instance {"); b = s.index("pub struct EnumDef {")
    s = s[:a] + """pub struct Instance {
    pub def: Rc<StructDef>,
    fields: RefCell<Slots>,
}

const _: () = assert!(std::mem::size_of::<Instance>() == 16 + 16 * ROOM);
const _: () = assert!(std::mem::size_of::<RefCell<Record>>() == 16 + 16 * ROOM);

pub type Make = Box<dyn Fn(&str) -> Value>;

pub struct Lazy {
    make: Make,
    missing: std::cell::Cell<u64>,
}

impl Instance {
    #[must_use]
    pub fn new(def: Rc<StructDef>, fields: impl Into<Slots>) -> Instance {
        Instance {
            def,
            fields: RefCell::new(fields.into()),
        }
    }

    #[must_use]
    pub fn lazy(def: Rc<StructDef>, make: Make) -> Instance {
        let count = def.fields.len();
        if count > 64 {
            let fields: Vec<Value> = def.fields.iter().map(|name| make(name)).collect();
            return Instance::new(def, fields);
        }
        Instance {
            def,
            fields: RefCell::new(Slots::Late(
                vec![Value::None; count],
                Rc::new(Lazy {
                    make,
                    missing: std::cell::Cell::new(u64::MAX >> (64 - count.max(1))),
                }),
            )),
        }
    }

    #[inline]
    fn late(&self) -> Option<Rc<Lazy>> {
        match &*self.fields.borrow() {
            Slots::Late(_, lazy) => Some(Rc::clone(lazy)),
            _ => None,
        }
    }

    fn make(&self, lazy: &Lazy, at: usize) {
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
        if let Some(lazy) = self.late()
            && lazy.missing.get() != 0
        {
            (0..self.def.fields.len()).for_each(|at| self.make(&lazy, at));
        }
    }

    pub fn field(&self, at: usize) -> Option<Value> {
        let lazy = match &*self.fields.borrow() {
            Slots::Late(_, lazy) => Rc::clone(lazy),
            other => return other.get(at).cloned(),
        };
        self.make(&lazy, at);
        self.fields.borrow().get(at).cloned()
    }

    pub fn set(&self, at: usize, value: Value) {
        let mut fields = self.fields.borrow_mut();
        if let Slots::Late(_, lazy) = &*fields {
            lazy.missing.set(lazy.missing.get() & !(1u64 << at));
        }
        fields[at] = value;
    }

    pub fn fields(&self) -> std::cell::Ref<'_, Slots> {
        self.fill_all();
        self.fields.borrow()
    }

    pub fn fields_mut(&self) -> std::cell::RefMut<'_, Slots> {
        self.fill_all();
        if let Some(lazy) = self.late() {
            lazy.missing.set(0);
        }
        self.fields.borrow_mut()
    }

    pub fn made_fields(&self) -> &RefCell<Slots> {
        &self.fields
    }
}

""" + s[b:]
    open(f"{root}/{v}", "w").write(s)
    sub("src/task.rs", "fn names(strings: &[String]) -> Rc<[Rc<str>]> {\n    strings.iter().map(|name| Rc::from(name.as_str())).collect()\n}", "fn names(strings: &[String]) -> Rc<[Rc<str>]> {\n    strings.iter().map(|name| Rc::from(name.as_str())).collect()\n}\n\nfn shape(strings: &[String]) -> crate::value::Shape {\n    Rc::new(strings.iter().map(|name| Rc::from(name.as_str())).collect())\n}")
    sub("src/task.rs", "packed.shapes.iter().map(|shape| names(shape)).collect()", "packed.shapes.iter().map(|names| shape(names)).collect()")
    sub("src/task.rs", "fields: names(fields),", "fields: shape(fields),")
    sub("src/task.rs", "fields: names(&fields),", "fields: shape(&fields),")
    sub("src/task.rs", "                let fields = fields.iter().map(|v| self.value(v)).collect();\n                *instance.fields_mut() = fields;", "                let fields: Vec<Value> = fields.iter().map(|v| self.value(v)).collect();\n                *instance.fields_mut() = fields.into();")
    sub("src/task.rs", "Instance::new(def_value, Vec::new())", "Instance::new(def_value, Vec::<Value>::new())")
    sub("src/compiler.rs", "pub shapes: Vec<Rc<[Rc<str>]>>,", "pub shapes: Vec<crate::value::Shape>,")
    c = "src/compiler.rs"
    sub(c, "pub struct StructInfo {\n    pub name: Rc<str>,\n    pub fields: Rc<[Rc<str>]>,", "pub struct StructInfo {\n    pub name: Rc<str>,\n    pub fields: crate::value::Shape,")
    sub(c, """                        .map(|(field, _)| Rc::from(field.as_str()))
                        .collect(),
                    optional""", """                        .map(|(field, _)| Rc::from(field.as_str()))
                        .collect::<Vec<_>>()
                        .into(),
                    optional""")
    sub(c, "let shape: Rc<[Rc<str>]> = fields", "let shape: Vec<Rc<str>> = fields", 2)
    sub(c, "shapes.push(shape);", "shapes.push(Rc::new(shape));", 2)
    sub("src/native.rs", "Box::new(shape.collect())", "Box::new(Rc::new(shape.collect()))")
    sub("src/native.rs", """                _ => Value::Number(*raw),
            })
            .collect();""", """                _ => Value::Number(*raw),
            })
            .collect::<Vec<_>>()
            .into();""")
elif what == "count":
    sub("src/main.rs", "const STACK_SIZE: usize", """struct Counting;

const CLASSES: usize = 4096;
static LIVE: [std::sync::atomic::AtomicUsize; CLASSES] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; CLASSES];
static AT_PEAK: [std::sync::atomic::AtomicUsize; CLASSES] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; CLASSES];
static LARGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static LARGE_AT_PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static BYTES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const RELAXED: std::sync::atomic::Ordering = std::sync::atomic::Ordering::Relaxed;

fn came(block: *mut u8) {
    let size = unsafe { libc::malloc_size(block.cast()) };
    MADE.fetch_add(1, RELAXED);
    if size / 16 < CLASSES {
        LIVE[size / 16].fetch_add(1, RELAXED);
    } else {
        LARGE.fetch_add(size, RELAXED);
    }
    let bytes = BYTES.fetch_add(size, RELAXED) + size;
    if bytes > PEAK.load(RELAXED) + 65536 {
        PEAK.store(bytes, RELAXED);
        for (peak, live) in AT_PEAK.iter().zip(&LIVE) {
            peak.store(live.load(RELAXED), RELAXED);
        }
        LARGE_AT_PEAK.store(LARGE.load(RELAXED), RELAXED);
    }
}

fn went(block: *mut u8) {
    let size = unsafe { libc::malloc_size(block.cast()) };
    if size / 16 < CLASSES {
        LIVE[size / 16].fetch_sub(1, RELAXED);
    } else {
        LARGE.fetch_sub(size, RELAXED);
    }
    BYTES.fetch_sub(size, RELAXED);
}

unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        let block = unsafe { std::alloc::System.alloc(layout) };
        came(block);
        block
    }
    unsafe fn dealloc(&self, block: *mut u8, layout: std::alloc::Layout) {
        went(block);
        unsafe { std::alloc::System.dealloc(block, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

fn told() {
    let peak = PEAK.load(RELAXED);
    eprintln!("allocations {}", MADE.load(RELAXED));
    eprintln!("peak {peak} bytes, in blocks over 64 KB {}", LARGE_AT_PEAK.load(RELAXED));
    for (at, count) in AT_PEAK.iter().enumerate() {
        let bytes = count.load(RELAXED) * at * 16;
        if bytes * 100 > peak {
            eprintln!("{:6} bytes x {:8} = {bytes}", at * 16, count.load(RELAXED));
        }
    }
}

const STACK_SIZE: usize""")
    sub("src/main.rs", """    if khipu.join().is_err() {
        process::exit(1);
    }
}""", """    if khipu.join().is_err() {
        process::exit(1);
    }
    told();
}""")
