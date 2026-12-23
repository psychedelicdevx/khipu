import glob, os, shutil
HERE = os.path.dirname(os.path.abspath(__file__))
os.chdir(os.path.dirname(os.path.dirname(HERE)))
shutil.copy(os.path.join(HERE, 'trace.rs'), 'src/trace.rs')
def rd(p): return open(p,encoding='utf8',newline='').read()
def wr(p,s): open(p,'w',encoding='utf8',newline='').write(s)
for p in glob.glob('src/**/*.rs',recursive=True):
    if p.endswith('trace.rs') : continue
    s=rd(p); o=s
    s=s.replace('use std::rc::{Rc, Weak};','use crate::trace::{Rc, Weak};').replace('use std::rc::Rc;','use crate::trace::Rc;').replace('std::rc::Rc::','crate::trace::Rc::')
    if p in('src/value.rs','src/vm.rs','src/gc.rs','src/native.rs','src/kernel.rs'):
        s=s.replace('use std::cell::RefCell;','use crate::trace::RefCell;').replace('use std::cell::{Cell, RefCell};','use std::cell::Cell;\nuse crate::trace::RefCell;').replace('use std::cell::{Cell, Ref, RefCell, RefMut};','use std::cell::{Cell, Ref, RefMut};\nuse crate::trace::RefCell;')
    if s!=o: wr(p,s)
def sub(p,a,b,n=1):
    s=rd(p); c=s.count(a)
    assert c==n,(p,a[:70],c); wr(p,s.replace(a,b))
sub('src/lib.rs','pub mod value;','pub mod trace;\npub mod value;')
i='src/interpreter/mod.rs'
sub(i,'        let mut globals = Globals::default();\n        let mut vm = Vm::new(dir, modules, loading);','        let _quiet = crate::trace::Quiet::new();\n        let mut globals = Globals::default();\n        let mut vm = Vm::new(dir, modules, loading);')
sub(i,'    pub fn run_main(&mut self, program: &Block) -> Result<Option<Value>, Error> {\n','    pub fn run_main(&mut self, program: &Block) -> Result<Option<Value>, Error> {\n        crate::trace::start();\n        let _ending = crate::trace::Ending;\n')
v='src/value.rs'
sub(v,'pub fn append_text(text: &mut Rc<String>, more: &str) {','pub fn append_text(text: &mut Rc<String>, more: &Rc<String>) {')
sub(v,'    Rc::make_mut(text).push_str(more);','    crate::trace::joined(text, more, |text| Rc::make_mut(text).push_str(more));')
sub(v,'    pub fn call(&self, args: &[Value]) -> Result<Value, String> {\n','    pub fn call(&self, args: &[Value]) -> Result<Value, String> {\n        let _built = crate::trace::Built::new(self, args);\n')
sub(v,'    fields: RefCell<Vec<Value>>,','    fields: std::cell::RefCell<Vec<Value>>,')
sub(v,'            fields: RefCell::new(fields),','            fields: std::cell::RefCell::new(fields),')
sub(v,'            fields: RefCell::new(vec![Value::None; count]),','            fields: std::cell::RefCell::new(vec![Value::None; count]),')
sub(v,'pub fn made_fields(&self) -> &RefCell<Vec<Value>> {','pub fn made_fields(&self) -> &std::cell::RefCell<Vec<Value>> {')
sub(v,'pub fn fields_mut(&self) -> std::cell::RefMut<\'_, Vec<Value>> {\n','pub fn fields_mut(&self) -> std::cell::RefMut<\'_, Vec<Value>> {\n        crate::trace::write(std::ptr::from_ref(self).cast(), crate::trace::ALL);\n')
sub(v,'pub fn fields(&self) -> std::cell::Ref<\'_, Vec<Value>> {\n','pub fn fields(&self) -> std::cell::Ref<\'_, Vec<Value>> {\n        crate::trace::read(std::ptr::from_ref(self).cast(), crate::trace::ALL);\n')
sub(v,'    pub fn field(&self, at: usize) -> Option<Value> {\n','    pub fn field(&self, at: usize) -> Option<Value> {\n        crate::trace::read(std::ptr::from_ref(self).cast(), at as u32);\n')
sub(v,'    pub fn set(&self, at: usize, value: Value) {\n','    pub fn set(&self, at: usize, value: Value) {\n        crate::trace::write(std::ptr::from_ref(self).cast(), at as u32);\n')
sub(v,'        let value = (lazy.make)(&self.def.fields[at]);','        crate::trace::enter("a field of the request", true, &[], None);\n        crate::trace::input();\n        let value = (lazy.make)(&self.def.fields[at]);\n        crate::trace::leave();')
s=rd(v)
at=s.index('fn push(args'); e=s.index('fn range(args')
part=s[at:e]
part=part.replace('items.borrow_mut().push(value.clone());','let at = items.peek().len() as u32;\n            items.borrow_mut_at(at).push(value.clone());')
wr(v,s[:at]+part+s[e:])
sub('src/task.rs','pub fn unpack(graph: Graph) -> Vec<Value> {\n','pub fn unpack(graph: Graph) -> Vec<Value> {\n    let _copying = crate::trace::Copying::new();\n')
sub('src/task.rs','fn finish(result: Result<(), Error>, done: Option<Done>, program: &Program, task: u64) {\n','fn finish(result: Result<(), Error>, done: Option<Done>, program: &Program, task: u64) {\n    crate::trace::flush();\n')
h='src/http/server.rs'
sub(h,'        crate::log::enter(None);\n        conn.served += 1;','        crate::log::enter(None);\n        crate::trace::flush();\n        conn.served += 1;')
m='src/vm.rs'
sub(m,'    spare: Option<Rc<String>>,\n','    spare: Option<Rc<String>>,\n    open: u32,\n')
sub(m,'            spare: None,\n','            spare: None,\n            open: 0,\n',2)
sub(m,'    fn pop_to(&mut self, start: usize) {','''    fn began(&mut self, closure: &Rc<Closure>, from: usize) {
        let args = from..from + closure.proto.arity as usize;
        crate::trace::enter(closure.proto.label(), false, &self.stack[args], Some(closure));
        self.open += 1;
    }

    fn ended(&mut self) {
        if self.open > 0 {
            self.open -= 1;
            crate::trace::leave();
        }
    }

    fn stopped(&mut self) {
        if self.open > 0 {
            crate::trace::input();
        }
        while self.open > 0 {
            self.ended();
        }
    }

    fn pop_to(&mut self, start: usize) {''')
sub(m,'            self.spare = Some(text);','            crate::trace::died(Rc::as_ptr(&text).cast());\n            self.spare = Some(text);',2)
sub(m,'                text.reserve(capacity);\n','                text.reserve(capacity);\n                crate::trace::renew(&spare);\n')
sub(m,'''            base: bottom,
            return_to: bottom,
        });
        let result = self.execute();
''','''            base: bottom,
            return_to: bottom,
        });
        let first = Rc::clone(&self.frames.last().expect("just pushed").closure);
        self.began(&first, bottom);
        let result = self.execute();
        if result.is_err() {
            self.stopped();
        }
''')
sub(m,'''            base: bottom + 1,
            return_to: bottom,
        });
''','''            base: bottom + 1,
            return_to: bottom,
        });
        let first = Rc::clone(&self.frames.last().expect("just pushed").closure);
        self.began(&first, bottom + 1);
''')
sub(m,'''    pub fn resume(&mut self) -> Result<Value, Error> {
        let result = self.execute();
''','''    pub fn resume(&mut self) -> Result<Value, Error> {
        let result = self.execute();
        if result.is_err() {
            self.stopped();
        }
''')
sub(m,'                    if !self.preemptive\n                        && let Some(native)','                    if !self.preemptive\n                        && crate::trace::native()\n                        && let Some(native)')
sub(m,'''                    self.budget -= 1;
                    if self.budget == 0 {
                        self.budget = SLICE;
                        if self.preemptive {
                            self.frames.push(Frame {
                                closure: Rc::clone(&closure),
                                ip,
''','''                    self.began(&function, $base);
                    self.budget -= 1;
                    if self.budget == 0 {
                        self.budget = SLICE;
                        if self.preemptive {
                            self.frames.push(Frame {
                                closure: Rc::clone(&closure),
                                ip,
''')
sub(m,'                let op_code = code[ip];\n','                let op_code = code[ip];\n                crate::trace::tick();\n')
sub(m,'                        let Some(caller) = self.frames.pop() else {\n','                        self.ended();\n                        let Some(caller) = self.frames.pop() else {\n',3)
sub(m,'''                        let value = match &self.stack[base + slot as usize] {
                            Value::Cell(cell) => cell.borrow().clone(),
                            other => other.clone(),
                        };
''','''                        let value = match &self.stack[base + slot as usize] {
                            Value::Cell(cell) => cell.borrow().clone(),
                            other => other.clone(),
                        };
                        crate::trace::seen(&value);
''')
sub(m,'                        let value = closure.captures[index as usize].borrow().clone();\n','                        let value = closure.captures[index as usize].borrow().clone();\n                        crate::trace::seen(&value);\n')
GR='                        crate::trace::global_read(&closure.globals, slot);\n'
GW='                        crate::trace::global_write(&closure.globals, slot);\n'
sub(m,'''                    Code::GetGlobal(slot) => {
''','''                    Code::GetGlobal(slot) => {
'''+GR)
sub(m,'''                                let value = value.clone();
                                drop(globals);
''','''                                let value = value.clone();
                                crate::trace::seen(&value);
                                drop(globals);
''')
sub(m,'                    Code::SetGlobal(slot) => {\n','                    Code::SetGlobal(slot) => {\n'+GW)
sub(m,'                    Code::DefineGlobal(slot) => {\n','                    Code::DefineGlobal(slot) => {\n'+GW)
sub(m,'                    Code::UpdateGlobal(slot, op) | Code::UpdateGlobalConst(slot, op, _) => {\n','                    Code::UpdateGlobal(slot, op) | Code::UpdateGlobalConst(slot, op, _) => {\n'+GR+GW)
sub(m,'                    code @ (Code::CallGlobal(slot, _) | Code::CallGlobalLocal(slot, _)) => {\n','                    code @ (Code::CallGlobal(slot, _) | Code::CallGlobalLocal(slot, _)) => {\n'+GR)
sub(m,'                    Code::UpdateGlobalWithGlobal(slot, from, op) => {\n','                    Code::UpdateGlobalWithGlobal(slot, from, op) => {\n'+GR+GR.replace('slot','from')+GW)
sub(m,'''                            _ => {
                                if let Some(value) = &closure.globals.borrow().values[slot as usize]
''','''                            _ => {
                                crate::trace::global_read(&closure.globals, slot);
                                if let Some(value) = &closure.globals.borrow().values[slot as usize]
''')
sub(m,'                        if self.budgeted || proto.loops.get(index as usize).is_none() {','                        if !crate::trace::native() || self.budgeted || proto.loops.get(index as usize).is_none() {')
sub(m,'''                                let len = items.borrow().len();
                                match position(&index, len) {
                                    Ok(at) => items.borrow_mut().set(at, value),''','''                                let len = items.peek().len();
                                match position(&index, len) {
                                    Ok(at) => items.borrow_mut_at(at as u32).set(at, value),''')
sub(m,'''                                let items = items.borrow();
                                match position(index, items.len()) {
                                    Ok(at) => items.get(at).unwrap_or(Value::None),''','''                                let held = items;
                                let items = items.peek();
                                match position(index, items.len()) {
                                    Ok(at) => {
                                        crate::trace::read(Rc::as_ptr(held).cast(), at as u32);
                                        items.get(at).unwrap_or(Value::None)
                                    }''')
sub(m,'''            let items = items.borrow();
            let at = position(index, items.len())?;
''','''            let held = items;
            let items = items.peek();
            let at = position(index, items.len())?;
            crate::trace::read(Rc::as_ptr(held).cast(), at as u32);
''')
sub(m,'                            items.borrow().get(count as usize)\n','''                            let next = items.peek().get(count as usize);
                            let slot = if next.is_some() { count as u32 } else { crate::trace::ALL };
                            crate::trace::read(Rc::as_ptr(items).cast(), slot);
                            next
''')
sub(m,'''    let record = record.borrow();
    cache
        .position(&record.shape, name)
        .and_then(|at| record.values.get(at).cloned())''','''    let held = std::ptr::from_ref(record);
    let record = record.peek();
    cache
        .position(&record.shape, name)
        .and_then(|at| {
            crate::trace::read(held.cast(), at as u32);
            record.values.get(at).cloned()
        })''')
sub(m,'''    let mut record = record.borrow_mut();
    match cache.position(&record.shape, name) {''','''    let slot = record.peek().position(name).map_or(crate::trace::ALL, |at| at as u32);
    let mut record = record.borrow_mut_at(slot);
    match cache.position(&record.shape, name) {''')
sub(m,'                        self.stack.push(Value::list(items));\n','                        let count = items.len();\n                        let made = Value::list(items);\n                        crate::trace::parts(&made, count);\n                        self.stack.push(made);\n')
sub(m,'''                        self.stack.push(Value::shaped(Record {
                            shape: Rc::clone(shape),
                            values,
                        }));
''','''                        let count = values.len();
                        let made = Value::shaped(Record {
                            shape: Rc::clone(shape),
                            values,
                        });
                        crate::trace::parts(&made, count);
                        self.stack.push(made);
''')
sub(m,'                        self.stack.push(Value::instance(Instance::new(def, fields)));\n','                        let count = fields.len();\n                        let made = Value::instance(Instance::new(def, fields));\n                        crate::trace::parts(&made, count);\n                        self.stack.push(made);\n')
sub(m,'''                            Rc::get_mut(built)
                                .expect("a string being built has no other owner")
                                .push_str(text);
''','''                            Rc::get_mut(built)
                                .expect("a string being built has no other owner")
                                .push_str(text);
                            crate::trace::resize(Rc::as_ptr(built).cast());
''')
sub(m,'''                            &below[base + slot as usize],
                        );
''','''                            &below[base + slot as usize],
                        );
                        crate::trace::part(Rc::as_ptr(built) as usize, Some(&below[base + slot as usize]));
                        crate::trace::resize(Rc::as_ptr(built).cast());
''')
sub(m,'''                            &value,
                        );
                        self.recycle(value);
''','''                            &value,
                        );
                        crate::trace::part(Rc::as_ptr(built) as usize, Some(&value));
                        crate::trace::resize(Rc::as_ptr(built).cast());
                        self.recycle(value);
''')
