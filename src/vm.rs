use std::cell::{Ref, RefCell};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use crate::arguments::{fill, no_names, place};
use crate::checker::Files;
use crate::compiler::{Beside, Capture, Code, PatternTest, Proto};
use crate::error::Error;
use crate::interpreter::Interpreter;
use crate::kernel::{LoopSource, Place};
use crate::library::Library;
use crate::native::{Fault, Turns};
use crate::parser::{Block, Op};
use crate::places;
use crate::task;
use crate::value::{
    Closure, EnumValue, FieldCache, GlobalStore, Globals, Instance, List, Record, Shape, StructDef,
    Value, append_text, binary, brief, charge, equal, expected, holds, write_number,
};

const MAX_FRAMES: usize = 10_000;
pub const SLICE: u32 = 10_000;
const SPARE_CAPACITY: usize = 4096;

pub type Modules = Rc<RefCell<HashMap<PathBuf, Rc<RefCell<Record>>>>>;
pub type Loading = Rc<RefCell<Vec<PathBuf>>>;

thread_local! {
    static TASK_LIBRARY: Rc<Library> = Library::new();
}

struct Frame {
    closure: Rc<Closure>,
    ip: usize,
    base: usize,
    return_to: usize,
}

pub struct Vm {
    pub globals: GlobalStore,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    files: Files,
    modules: Modules,
    loading: Loading,
    budget: u32,
    pub preemptive: bool,
    pub budgeted: bool,
    pub meets: bool,
    at_loop: Option<(Rc<LoopSource>, usize)>,
    pub library: Rc<Library>,
    spare: Option<Rc<String>>,
    left: Option<crate::native::Turns>,
    module: Option<Box<Module>>,
}

struct Module {
    file: PathBuf,
    program: Block,
    interpreter: Interpreter,
}

fn waits(error: &Error) -> bool {
    [task::BLOCKED, task::MEETS, task::YIELDED].contains(&error.message.as_str())
}

fn reusable(value: &Value) -> bool {
    matches!(value, Value::Str(text) if Rc::strong_count(text) == 1
        && text.capacity() <= SPARE_CAPACITY)
}

fn append(text: &mut String, value: &Value) {
    let before = text.len();
    match value {
        Value::Str(s) => text.push_str(s),
        Value::Number(n) => {
            let _ = write_number(text, *n);
        }
        other => {
            let _ = write!(text, "{other}");
        }
    }
    charge(text.len() - before);
}

impl Vm {
    pub fn new(files: Files, modules: Modules, loading: Loading) -> Self {
        let library = Library::new();
        Vm {
            globals: Rc::clone(&library.globals),
            stack: Vec::with_capacity(1024),
            frames: Vec::with_capacity(64),
            files,
            modules,
            loading,
            budget: SLICE,
            preemptive: false,
            budgeted: false,
            meets: false,
            at_loop: None,
            library,
            spare: None,
            left: None,
            module: None,
        }
    }

    pub fn over(library: Rc<Library>) -> Self {
        Vm {
            globals: Rc::clone(&library.globals),
            stack: Vec::with_capacity(16),
            frames: Vec::with_capacity(4),
            files: Files::default(),
            modules: Modules::default(),
            loading: Loading::default(),
            budget: SLICE,
            preemptive: false,
            budgeted: false,
            meets: false,
            at_loop: None,
            library,
            spare: None,
            left: None,
            module: None,
        }
    }

    pub fn task(dir: &Path) -> Self {
        Vm {
            globals: Globals::default().store(),
            files: Files::in_dir(dir),
            preemptive: true,
            ..Vm::over(TASK_LIBRARY.with(Rc::clone))
        }
    }

    fn pop_to(&mut self, start: usize) {
        if self.spare.is_none()
            && let Some(dead) = self.stack[start..]
                .iter_mut()
                .rev()
                .find(|value| reusable(value))
            && let Value::Str(text) = std::mem::replace(dead, Value::None)
        {
            places::take(&text);
            self.spare = Some(text);
        }
        self.stack.truncate(start);
    }

    fn recycle(&mut self, value: Value) {
        if self.spare.is_none()
            && reusable(&value)
            && let Value::Str(text) = value
        {
            places::take(&text);
            self.spare = Some(text);
        }
    }

    fn text_with_capacity(&mut self, capacity: usize) -> Rc<String> {
        match self.spare.take() {
            Some(mut spare) if spare.capacity() <= 4 * capacity.max(16) => {
                let text = Rc::get_mut(&mut spare).expect("a spare string has no other owner");
                text.clear();
                text.reserve(capacity);
                spare
            }
            _ => Rc::new(String::with_capacity(capacity)),
        }
    }

    fn own_text(&mut self, mut text: Rc<String>, room: usize) -> Value {
        places::take(&text);
        if let Some(own) = Rc::get_mut(&mut text) {
            own.reserve(room);
            return Value::Str(text);
        }
        charge(text.len());
        let mut built = self.text_with_capacity(text.len() + room);
        Rc::get_mut(&mut built)
            .expect("a new string has no other owner")
            .push_str(&text);
        Value::Str(built)
    }

    #[inline(never)]
    fn text_from(&mut self, room: usize) -> Result<(), String> {
        let begun = match self.stack.pop().expect("text to go on from") {
            Value::Str(text) => self.own_text(text, room),
            other => binary(Op::Add, other, Value::str(""))?,
        };
        self.stack.push(begun);
        Ok(())
    }

    #[inline(never)]
    fn text_add(&mut self) -> Result<(), String> {
        let value = self.stack.pop().expect("text to add");
        match (self.stack.last_mut(), &value) {
            (Some(Value::Str(built)), Value::Str(more)) => append_text(built, more),
            _ => return binary(Op::Add, Value::str(""), value).map(|_| ()),
        }
        self.recycle(value);
        Ok(())
    }

    #[inline(never)]
    fn add_to_local(&mut self, at: usize, room: usize) -> Result<(), String> {
        let begun = match (&self.stack[at], self.stack.last()) {
            (Value::Str(_), Some(Value::Str(_))) => return self.text_from(room),
            (held, Some(first)) => binary(Op::Add, held.clone(), first.clone())?,
            _ => return Err("internal error: nothing to add".to_string()),
        };
        *self.stack.last_mut().expect("looked at above") = begun;
        Ok(())
    }

    #[inline(never)]
    fn join_local(&mut self, at: usize, more: Rc<String>) {
        if let Value::Str(text) = &mut self.stack[at] {
            append_text(text, &more);
        }
        self.recycle(Value::Str(more));
    }

    #[inline(never)]
    fn add_to_under(&mut self, room: usize) -> Result<(), String> {
        let first = self.stack.pop().expect("operand");
        let under = self.stack.pop().expect("operand");
        if let (Value::Str(_), Value::Str(_)) = (&under, &first) {
            self.stack.extend([under, first]);
            return self.text_from(room);
        }
        let added = binary(Op::Add, under, first)?;
        self.stack.extend([Value::None, added]);
        Ok(())
    }

    #[inline(never)]
    fn join_global(&mut self, place: &mut Option<Value>) {
        let value = self.stack.pop().expect("value to store");
        let under = self.stack.pop().expect("value read before");
        if matches!(place, Some(Value::Function(_) | Value::Native(_))) {
            crate::native::invalidate();
        }
        *place = Some(under);
        match (place, value) {
            (Some(Value::Str(text)), Value::Str(more)) => {
                append_text(text, &more);
                self.recycle(Value::Str(more));
            }
            (place, value) => *place = Some(value),
        }
    }

    #[must_use]
    pub fn turns_left(&self) -> u32 {
        self.budget
    }

    pub fn sync_globals(&mut self, names: &[String]) {
        let mut globals = self.globals.borrow_mut();
        if names.len() > globals.names.len() {
            let known = globals.names.len();
            Arc::make_mut(&mut globals.names).extend_from_slice(&names[known..]);
            globals.values.resize(names.len(), None);
        }
    }

    pub fn define(&mut self, slot: u32, value: Value) {
        define(&self.globals, slot, value);
    }

    pub fn keep_for_library(&mut self, kept: u32, own: u32) {
        let mut globals = self.globals.borrow_mut();
        Arc::make_mut(&mut globals.names)[kept as usize].insert(0, '#');
        globals.values[own as usize] = globals.values[kept as usize].clone();
    }

    pub fn run(&mut self, proto: Rc<Proto>) -> Result<Value, Error> {
        let closure = Rc::new(Closure {
            proto,
            captures: Vec::new(),
            globals: Rc::clone(&self.globals),
        });
        let bottom = self.stack.len();
        self.frames.push(Frame {
            closure,
            ip: 0,
            base: bottom,
            return_to: bottom,
        });
        let result = self.execute();
        if result.as_ref().is_err_and(|error| !waits(error)) {
            self.frames.clear();
            self.stack.truncate(bottom);
        }
        result
    }

    pub fn call(&mut self, function: Value, args: Vec<Value>) -> Result<Value, Error> {
        if let Value::Native(native) = &function {
            return native.call(&args).map_err(|message| Error::new(0, message));
        }
        self.prepare(function, args)?;
        self.resume()
    }

    pub fn prepare(&mut self, function: Value, mut args: Vec<Value>) -> Result<(), Error> {
        let closure = match &function {
            Value::Function(closure) => Rc::clone(closure),
            other => {
                return Err(Error::new(
                    0,
                    format!("{} is not a function", other.type_name()),
                ));
            }
        };
        if args.len() != closure.proto.arity as usize {
            fill(&mut args, 0, &closure.proto, 0, || {
                closure.proto.label().to_string()
            })
            .map_err(|message| Error::new(0, message))?;
        }
        let bottom = self.stack.len();
        self.stack.push(function);
        self.stack.extend(args);
        self.frames.push(Frame {
            closure,
            ip: 0,
            base: bottom + 1,
            return_to: bottom,
        });
        Ok(())
    }

    fn loop_values(
        &self,
        closure: &Closure,
        base: usize,
        source: &LoopSource,
    ) -> Option<Vec<Value>> {
        let globals = closure.globals.borrow();
        source
            .vars
            .iter()
            .map(|(_, place)| match place {
                Place::Local(slot) => Some(self.stack[base + *slot as usize].clone()),
                Place::Global(slot) => globals.values[*slot as usize].clone(),
            })
            .collect()
    }

    fn store_loop(
        &mut self,
        closure: &Closure,
        base: usize,
        source: &LoopSource,
        values: impl IntoIterator<Item = Value>,
    ) {
        let mut globals = closure.globals.borrow_mut();
        for ((_, place), value) in source.vars.iter().zip(values) {
            match place {
                Place::Local(slot) => self.stack[base + *slot as usize] = value,
                Place::Global(slot) => globals.values[*slot as usize] = Some(value),
            }
        }
    }

    #[must_use]
    pub fn at_loop(&self) -> Option<(&Rc<LoopSource>, usize)> {
        self.at_loop
            .as_ref()
            .map(|(source, copies)| (source, *copies))
    }

    pub fn weave(vms: &mut [&mut Vm]) -> Option<u32> {
        let (source, _) = vms.first()?.at_loop.clone()?;
        let mut values = Vec::with_capacity(16);
        for vm in &*vms {
            let frame = vm.frames.last()?;
            values.extend(vm.loop_values(&frame.closure, frame.base, &source)?);
        }
        let going = crate::native::run_woven(&source, &mut values, vms.len())?;
        let mut values = values.into_iter();
        for (at, vm) in vms.iter_mut().enumerate() {
            let frame = vm.frames.last()?;
            let (closure, base) = (Rc::clone(&frame.closure), frame.base);
            vm.store_loop(
                &closure,
                base,
                &source,
                values.by_ref().take(source.vars.len()),
            );
            if going & (1 << at) == 0 {
                let frame = vm.frames.last_mut()?;
                if let Code::Loop(_, exit) = closure.proto.code[frame.ip] {
                    frame.ip = exit as usize;
                }
            }
        }
        Some(going)
    }

    pub fn abandon(&mut self, message: &str) -> Error {
        let place = self
            .frames
            .iter()
            .rposition(|frame| !frame.closure.proto.builtin);
        let error = place.map_or(Error::new(0, message), |at| {
            let frame = &self.frames[at];
            let ip = if at + 1 == self.frames.len() {
                frame.ip
            } else {
                frame.ip - 1
            };
            Error::new(frame.closure.proto.lines[ip] as usize, message)
        });
        let error = match self.frames.pop() {
            Some(frame) => {
                self.with_calls(error, &frame.closure, (frame.ip + 1, frame.base), false)
            }
            None => error,
        };
        self.frames.clear();
        self.stack.clear();
        error
    }

    pub fn resume(&mut self) -> Result<Value, Error> {
        let result = self.execute();
        if result.as_ref().is_err_and(|error| !waits(error)) {
            self.frames.clear();
            self.stack.clear();
        }
        result
    }

    #[cold]
    fn with_calls(
        &self,
        mut error: Error,
        current: &Closure,
        (ip, base): (usize, usize),
        skip_current: bool,
    ) -> Error {
        const SHOWN: usize = 10;
        let mut calls = crate::error::Calls {
            locals: std::iter::once((&*current.proto, ip, base))
                .chain(
                    self.frames
                        .iter()
                        .rev()
                        .map(|frame| (&*frame.closure.proto, frame.ip, frame.base)),
                )
                .skip(usize::from(skip_current))
                .find(|(proto, ..)| !proto.builtin)
                .map_or_else(Vec::new, |(proto, ip, base)| self.locals(proto, ip, base)),
            ..Default::default()
        };
        let mut chain = vec![(&*current.proto, base, 0)];
        chain.extend(self.frames.iter().rev().map(|frame| {
            let line = frame
                .ip
                .checked_sub(1)
                .and_then(|at| frame.closure.proto.lines.get(at));
            (
                &*frame.closure.proto,
                frame.base,
                line.map_or(0, |&line| line as usize),
            )
        }));
        let caller_line = |at: usize| {
            chain[at + 1..]
                .iter()
                .find(|(proto, ..)| !proto.builtin)
                .map_or(0, |&(.., line)| line)
        };
        for (at, &(proto, base, _)) in chain.iter().enumerate() {
            let Some(source) = proto.source.as_deref() else {
                continue;
            };
            if proto.builtin
                || (at == 0 && skip_current)
                || source.name.contains(char::is_whitespace)
            {
                continue;
            }
            let line = caller_line(at);
            if let Some(last) = calls.shown.last_mut()
                && last.function == proto.label()
                && last.line == line
            {
                last.repeats += 1;
                continue;
            }
            if calls.shown.len() == SHOWN {
                calls.more += 1;
                continue;
            }
            let values = self
                .stack
                .get(base..base + proto.arity as usize)
                .unwrap_or_default();
            let args = values
                .iter()
                .enumerate()
                .map(|(index, value)| (source.params.get(index).cloned(), shown(value)))
                .collect();
            calls.shown.push(crate::error::Call {
                function: proto.label().to_string(),
                args,
                line,
                repeats: 0,
            });
        }
        if !calls.shown.is_empty() || !calls.locals.is_empty() {
            error.calls = Some(Box::new(calls));
        }
        error
    }

    fn locals(&self, proto: &Proto, ip: usize, base: usize) -> Vec<(String, String)> {
        let Some(at) = ip.checked_sub(1) else {
            return Vec::new();
        };
        let live: Vec<_> = proto
            .locals
            .iter()
            .filter(|local| {
                !local.name.contains('#') && (local.from as usize..local.to as usize).contains(&at)
            })
            .collect();
        live.iter()
            .enumerate()
            .filter(|(index, local)| {
                live[index + 1..]
                    .iter()
                    .all(|later| later.name != local.name)
            })
            .filter_map(|(_, local)| {
                let value = self.stack.get(base + local.slot as usize)?;
                let defined = |value: &Value| {
                    matches!(
                        value,
                        Value::Function(_) | Value::StructDef(_) | Value::EnumDef(_)
                    ) || crate::arguments::missing(value)
                };
                let hidden = match value {
                    Value::Cell(cell) => defined(&cell.borrow()),
                    value => defined(value),
                };
                (!hidden).then(|| (local.name.clone(), shown(value)))
            })
            .collect()
    }

    fn place(&self, closure: &Closure, base: usize, place: Place) -> Option<Value> {
        match place {
            Place::Local(slot) => Some(self.stack[base + slot as usize].clone()),
            Place::Global(slot) => closure.globals.borrow().values[slot as usize].clone(),
        }
    }

    fn native_loop(
        &mut self,
        closure: &Rc<Closure>,
        source: &LoopSource,
        base: usize,
        mut values: Vec<Value>,
        turns: &mut Turns,
    ) -> Result<Option<bool>, Fault> {
        let Some(native) = crate::native::loop_entry(closure, source, &values) else {
            return Ok(None);
        };
        let depth = self.frames.len() as u32;
        if self.preemptive && !native.kernel.leaves && task::paused() {
            return Ok(Some(true));
        }
        let mut run =
            || crate::native::run_loop(&native, &mut values, &closure.globals, depth, turns);
        let outcome = if self.preemptive {
            task::calculate(run)
        } else {
            loop {
                match run() {
                    Ok(Some(true)) if !crate::interrupt::asked() => task::pause(),
                    outcome => break outcome,
                }
            }
        };
        self.store_loop(closure, base, source, values);
        outcome
    }

    #[inline(always)]
    fn judged(&self, proto: &Proto, base: usize, ip: usize, a: &Value) -> Option<usize> {
        let (op, beside, target) = proto.code[ip].judges()?;
        let b = match beside {
            Beside::Local(slot) => &self.stack[base + slot as usize],
            Beside::Constant(index) => &proto.constants[index as usize],
        };
        let holds = match (op, a, b) {
            (_, Value::Number(x), Value::Number(y)) => compare(op, *x, *y),
            (Op::Equal | Op::NotEqual, Value::Str(_), Value::Str(_))
            | (Op::Equal | Op::NotEqual, Value::None, _)
            | (Op::Equal | Op::NotEqual, _, Value::None) => holds(op, a, b).ok()?,
            _ => return None,
        };
        Some(if holds { ip + 1 } else { target as usize })
    }

    fn execute(&mut self) -> Result<Value, Error> {
        let first = self.frames.pop().expect("run pushes the first frame");
        let mut closure = first.closure;
        let mut ip = first.ip;
        let mut base = first.base;
        let mut return_to = first.return_to;

        'frames: loop {
            let proto: &Proto = &closure.proto;
            let code: &[Code] = &proto.code;

            macro_rules! fail {
                ($message:expr) => {{
                    let message: String = $message.into();
                    let blame_caller = message.starts_with('\u{1}');
                    let line = if proto.builtin || blame_caller {
                        self.frames
                            .iter()
                            .rev()
                            .find(|frame| !frame.closure.proto.builtin)
                            .map_or(proto.lines[ip - 1] as usize, |frame| {
                                frame.closure.proto.lines[frame.ip - 1] as usize
                            })
                    } else {
                        proto.lines[ip - 1] as usize
                    };
                    let error = Error::new(line, message.trim_start_matches('\u{1}'));
                    return Err(self.with_calls(error, &closure, (ip, base), blame_caller));
                }};
            }

            macro_rules! raise {
                ($fault:expr) => {{
                    let fault: crate::native::Fault = $fault;
                    match fault.line {
                        Some(line) => {
                            let error = Error::new(line, fault.message);
                            return Err(self.with_calls(error, &closure, (ip, base), false));
                        }
                        None => fail!(fault.message),
                    }
                }};
            }

            macro_rules! jump_unless {
                ($op:expr, $fast:expr, $target:expr) => {{
                    let b = self.stack.pop().expect("operand");
                    let a = self.stack.pop().expect("operand");
                    let holds = match (&a, &b) {
                        (Value::Number(x), Value::Number(y)) => $fast(*x, *y),
                        _ => match holds($op, &a, &b) {
                            Ok(holds) => holds,
                            Err(message) => fail!(message),
                        },
                    };
                    if !holds {
                        ip = $target as usize;
                    }
                }};
            }

            macro_rules! enter {
                ($function:expr, $argc:expr, $base:expr, $return_to:expr) => {{
                    let function: Rc<Closure> = $function;
                    let argc = function.proto.arity as usize;
                    if $argc != argc
                        && let Err(message) =
                            fill(&mut self.stack, $base, &function.proto, 0, || {
                                function.proto.label().to_string()
                            })
                    {
                        fail!(message);
                    }
                    if let Some(forward) = function.proto.forward
                        && self.budget > 1
                        && self.frames.len() + 1 < MAX_FRAMES
                    {
                        let native = match &function.globals.borrow().values[forward.slot as usize]
                        {
                            Some(Value::Native(native)) => Some(*native),
                            _ => None,
                        };
                        if let Some(native) = native {
                            let args_at: usize = $base;
                            self.budget -= 1;
                            match native.call(&self.stack[args_at..args_at + argc]) {
                                Ok(value) => {
                                    self.stack.truncate($return_to);
                                    self.stack.push(if forward.returns {
                                        value
                                    } else {
                                        Value::None
                                    });
                                    continue;
                                }
                                Err(message) if message == task::BLOCKED => {
                                    self.frames.push(Frame {
                                        closure: Rc::clone(&closure),
                                        ip,
                                        base,
                                        return_to,
                                    });
                                    self.frames.push(Frame {
                                        closure: function,
                                        ip: 0,
                                        base: args_at,
                                        return_to: $return_to,
                                    });
                                    return Err(Error::new(0, message));
                                }
                                Err(message) => fail!(message.trim_start_matches('\u{1}')),
                            }
                        }
                    }
                    if !self.preemptive
                        && let Some(native) = crate::native::entry(&function)
                    {
                        let args_at: usize = $base;
                        match crate::native::call(
                            &native,
                            &self.stack[args_at..args_at + argc],
                            &function.globals,
                            self.frames.len() as u32,
                        ) {
                            Ok(Some(value)) => {
                                self.stack.truncate($return_to);
                                self.stack.push(value);
                                continue;
                            }
                            Ok(None) => {}
                            Err(crate::native::Fault {
                                line: Some(line),
                                message,
                            }) => {
                                self.frames.push(Frame {
                                    closure: Rc::clone(&closure),
                                    ip,
                                    base,
                                    return_to,
                                });
                                let error = Error::new(line, message);
                                return Err(self.with_calls(error, &function, (0, args_at), false));
                            }
                            Err(fault) => fail!(fault.message),
                        }
                    }
                    if self.frames.len() + 1 >= MAX_FRAMES {
                        fail!(format!(
                            "too much recursion: more than {MAX_FRAMES} calls deep"
                        ));
                    }
                    self.budget -= 1;
                    if self.budget == 0 {
                        self.budget = SLICE;
                        if let Some(late) = crate::http::late() {
                            fail!(late);
                        }
                        if self.preemptive || crate::interrupt::asked() {
                            self.frames.push(Frame {
                                closure: Rc::clone(&closure),
                                ip,
                                base,
                                return_to,
                            });
                            self.frames.push(Frame {
                                closure: function,
                                ip: 0,
                                base: $base,
                                return_to: $return_to,
                            });
                            return Err(Error::new(0, task::YIELDED));
                        }
                    }
                    self.frames.push(Frame {
                        closure: std::mem::replace(&mut closure, function),
                        ip,
                        base,
                        return_to,
                    });
                    ip = 0;
                    base = $base;
                    return_to = $return_to;
                    continue 'frames;
                }};
            }

            macro_rules! call_at {
                ($callee_at:expr, $argc:expr, $target:expr) => {{
                    let callee_at: usize = $callee_at;
                    let argc: usize = $argc;
                    match &self.stack[callee_at] {
                        Value::Function(function) => {
                            let function = Rc::clone(function);
                            enter!(function, argc, callee_at + 1, callee_at)
                        }
                        Value::Native(native) => {
                            let native: &'static crate::value::Native = native;
                            match native.call(&self.stack[callee_at + 1..]) {
                                Ok(value) => {
                                    self.stack.truncate(callee_at);
                                    self.stack.push(value);
                                }
                                Err(message) if message == task::BLOCKED => {
                                    if let Some(target) = $target {
                                        self.stack[callee_at] = target;
                                    }
                                    self.frames.push(Frame {
                                        closure: Rc::clone(&closure),
                                        ip: ip - 1,
                                        base,
                                        return_to,
                                    });
                                    return Err(Error::new(0, message));
                                }
                                Err(message) => fail!(message),
                            }
                        }
                        other => fail!(format!("{} is not a function", other.type_name())),
                    }
                }};
            }

            macro_rules! numbers_const {
                ($op:expr, $fast:expr, $index:expr) => {{
                    let constant = &proto.constants[$index as usize];
                    let top = self.stack.last_mut().expect("operand");
                    if let (Value::Number(x), Value::Number(y)) = (&*top, constant) {
                        *top = $fast(*x, *y);
                    } else {
                        let a = self.stack.pop().expect("operand");
                        match binary($op, a, constant.clone()) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                }};
            }

            macro_rules! jump_unless_const {
                ($op:expr, $fast:expr, $index:expr, $target:expr) => {{
                    let constant = &proto.constants[$index as usize];
                    let a = self.stack.pop().expect("operand");
                    let holds = match (&a, constant) {
                        (Value::Number(x), Value::Number(y)) => $fast(*x, *y),
                        _ => match holds($op, &a, constant) {
                            Ok(holds) => holds,
                            Err(message) => fail!(message),
                        },
                    };
                    if !holds {
                        ip = $target as usize;
                    }
                }};
            }

            macro_rules! update {
                ($place:expr, $op:expr, $value:expr) => {{
                    let value: Value = $value;
                    let place: &mut Value = $place;
                    match (&mut *place, &value) {
                        (Value::Number(x), Value::Number(y)) => {
                            if let Op::Add = $op {
                                *x += *y;
                            } else {
                                *x -= *y;
                            }
                        }
                        (Value::Str(x), Value::Str(y)) if matches!($op, Op::Add) => {
                            append_text(x, y);
                        }
                        _ => match binary($op, place.clone(), value) {
                            Ok(result) => *place = result,
                            Err(message) => fail!(message),
                        },
                    }
                }};
            }

            macro_rules! numbers {
                ($op:expr, $fast:expr) => {{
                    let b = self.stack.pop().expect("operand");
                    let top = self.stack.last_mut().expect("operand");
                    if let (Value::Number(x), Value::Number(y)) = (&*top, &b) {
                        *top = $fast(*x, *y);
                    } else {
                        let a = self.stack.pop().expect("operand");
                        match binary($op, a, b) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                }};
            }

            loop {
                let op_code = code[ip];
                ip += 1;
                match op_code {
                    Code::Constant(index) => {
                        self.stack.push(proto.constants[index as usize].clone());
                    }
                    Code::None => self.stack.push(Value::None),
                    Code::True => self.stack.push(Value::Bool(true)),
                    Code::False => self.stack.push(Value::Bool(false)),
                    Code::Pop => {
                        self.pop_to(self.stack.len() - 1);
                    }
                    Code::PopN(count) => {
                        self.pop_to(self.stack.len() - count as usize);
                    }
                    Code::GetLocal(slot) => {
                        let value = self.stack[base + slot as usize].clone();
                        self.stack.push(value);
                    }
                    Code::SetLocal(slot) => {
                        let value = self.stack.pop().expect("value to store");
                        self.stack[base + slot as usize] = value;
                    }
                    Code::MakeCell(slot) => {
                        let place = &mut self.stack[base + slot as usize];
                        let value = std::mem::replace(place, Value::None);
                        *place = Value::Cell(Value::cell(value));
                    }
                    Code::GetCell(slot) => {
                        let value = match &self.stack[base + slot as usize] {
                            Value::Cell(cell) => cell.borrow().clone(),
                            other => other.clone(),
                        };
                        self.stack.push(value);
                    }
                    Code::SetCell(slot) => {
                        let value = self.stack.pop().expect("value to store");
                        match &self.stack[base + slot as usize] {
                            Value::Cell(cell) => *cell.borrow_mut() = value,
                            _ => self.stack[base + slot as usize] = value,
                        }
                    }
                    Code::GetCaptured(index) => {
                        let value = closure.captures[index as usize].borrow().clone();
                        self.stack.push(value);
                    }
                    Code::SetCaptured(index) => {
                        let value = self.stack.pop().expect("value to store");
                        *closure.captures[index as usize].borrow_mut() = value;
                    }
                    Code::GetGlobal(slot) => {
                        let globals = closure.globals.borrow();
                        match &globals.values[slot as usize] {
                            Some(value) => {
                                let value = value.clone();
                                drop(globals);
                                self.stack.push(value);
                            }
                            None => {
                                fail!(format!("'{}' is not defined", globals.names[slot as usize]))
                            }
                        }
                    }
                    Code::SetGlobal(slot) => {
                        let value = self.stack.pop().expect("value to store");
                        let mut globals = closure.globals.borrow_mut();
                        match &globals.values[slot as usize] {
                            None => {
                                let name = &globals.names[slot as usize];
                                fail!(format!(
                                    "'{name}' is not defined, use 'let {name} = ...' first"
                                ));
                            }
                            Some(Value::Function(_) | Value::Native(_)) => {
                                crate::native::invalidate();
                            }
                            Some(_) => {}
                        }
                        globals.values[slot as usize] = Some(value);
                    }
                    Code::DefineGlobal(slot) => {
                        let value = self.stack.pop().expect("value to store");
                        define(&closure.globals, slot, value);
                    }
                    Code::Add => numbers!(Op::Add, |x, y| Value::Number(x + y)),
                    Code::AddConst(index) => {
                        numbers_const!(Op::Add, |x, y| Value::Number(x + y), index);
                    }
                    Code::SubConst(index) => {
                        numbers_const!(Op::Sub, |x, y| Value::Number(x - y), index);
                    }
                    Code::UpdateLocal(slot, op) => {
                        let value = self.stack.pop().expect("value");
                        update!(&mut self.stack[base + slot as usize], op, value);
                    }
                    Code::UpdateLocalConst(slot, op, c) => {
                        let value = proto.constants[c as usize].clone();
                        update!(&mut self.stack[base + slot as usize], op, value);
                    }
                    Code::UpdateGlobal(slot, op) | Code::UpdateGlobalConst(slot, op, _) => {
                        let value = match op_code_constant(&op_code) {
                            Some(c) => proto.constants[c as usize].clone(),
                            None => self.stack.pop().expect("value"),
                        };
                        let mut globals = closure.globals.borrow_mut();
                        let globals = &mut *globals;
                        let Some(place) = globals.values[slot as usize].as_mut() else {
                            let name = &globals.names[slot as usize];
                            fail!(format!(
                                "'{name}' is not defined, use 'let {name} = ...' first"
                            ));
                        };
                        update!(place, op, value);
                    }
                    Code::JumpUnlessLessConst(c, target) => {
                        jump_unless_const!(Op::Less, |x, y| x < y, c, target);
                    }
                    Code::JumpUnlessLessEqualConst(c, target) => {
                        jump_unless_const!(Op::LessEqual, |x, y| x <= y, c, target);
                    }
                    Code::JumpUnlessGreaterConst(c, target) => {
                        jump_unless_const!(Op::Greater, |x, y| x > y, c, target);
                    }
                    Code::JumpUnlessGreaterEqualConst(c, target) => {
                        jump_unless_const!(Op::GreaterEqual, |x, y| x >= y, c, target);
                    }
                    Code::JumpUnlessEqualConst(c, target) => {
                        jump_unless_const!(Op::Equal, |x, y| x == y, c, target);
                    }
                    Code::JumpUnlessNotEqualConst(c, target) => {
                        jump_unless_const!(Op::NotEqual, |x, y| x != y, c, target);
                    }
                    code @ (Code::CallGlobal(slot, _) | Code::CallGlobalLocal(slot, _)) => {
                        let argc = match code {
                            Code::CallGlobalLocal(_, local) => {
                                let native = match &closure.globals.borrow().values[slot as usize] {
                                    Some(Value::Native(native)) => Some(*native),
                                    _ => None,
                                };
                                let argument = &self.stack[base + local as usize];
                                if let Some(native) = native {
                                    match native.call(std::slice::from_ref(argument)) {
                                        Ok(value) => {
                                            self.stack.push(value);
                                            continue;
                                        }
                                        Err(message) if message == task::BLOCKED => {
                                            self.frames.push(Frame {
                                                closure: Rc::clone(&closure),
                                                ip: ip - 1,
                                                base,
                                                return_to,
                                            });
                                            return Err(Error::new(0, message));
                                        }
                                        Err(message) => fail!(message),
                                    }
                                }
                                self.stack.push(argument.clone());
                                1
                            }
                            Code::CallGlobal(_, argc) => argc as usize,
                            _ => unreachable!("matched above"),
                        };
                        let args_at = self.stack.len() - argc;
                        let globals = closure.globals.borrow();
                        if let Some(Value::Function(function)) = &globals.values[slot as usize] {
                            let function = Rc::clone(function);
                            drop(globals);
                            enter!(function, argc, args_at, args_at)
                        }
                        let callee = globals.values[slot as usize].clone();
                        drop(globals);
                        match callee {
                            Some(Value::Function(_)) => unreachable!("handled above"),
                            Some(Value::Native(native)) => {
                                match native.call(&self.stack[args_at..]) {
                                    Ok(value) => {
                                        self.stack.truncate(args_at);
                                        self.stack.push(value);
                                    }
                                    Err(message) if message == task::BLOCKED => {
                                        self.frames.push(Frame {
                                            closure: Rc::clone(&closure),
                                            ip: ip - 1,
                                            base,
                                            return_to,
                                        });
                                        return Err(Error::new(0, message));
                                    }
                                    Err(message) => fail!(message),
                                }
                            }
                            Some(other) => {
                                fail!(format!("{} is not a function", other.type_name()))
                            }
                            None => fail!(format!(
                                "'{}' is not defined",
                                closure.globals.borrow().names[slot as usize]
                            )),
                        }
                    }
                    Code::Sub => numbers!(Op::Sub, |x, y| Value::Number(x - y)),
                    Code::Mul => numbers!(Op::Mul, |x, y| Value::Number(x * y)),
                    Code::Div => numbers!(Op::Div, |x, y| Value::Number(x / y)),
                    Code::Rem => numbers!(Op::Rem, |x: f64, y| Value::Number(x % y)),
                    Code::Bits(op) => {
                        let b = self.stack.pop().expect("operand");
                        let a = self.stack.pop().expect("operand");
                        match binary(op, a, b) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::Less => numbers!(Op::Less, |x, y| Value::Bool(x < y)),
                    Code::LessEqual => numbers!(Op::LessEqual, |x, y| Value::Bool(x <= y)),
                    Code::Greater => numbers!(Op::Greater, |x, y| Value::Bool(x > y)),
                    Code::GreaterEqual => numbers!(Op::GreaterEqual, |x, y| Value::Bool(x >= y)),
                    Code::Equal => numbers!(Op::Equal, |x, y| Value::Bool(x == y)),
                    Code::NotEqual => numbers!(Op::NotEqual, |x, y| Value::Bool(x != y)),
                    Code::Negate => match self.stack.pop().expect("operand") {
                        Value::Number(n) => self.stack.push(Value::Number(-n)),
                        other => fail!(expected("'-'", "a number", other.type_name())),
                    },
                    Code::Not => match self.stack.pop().expect("operand") {
                        Value::Bool(b) => self.stack.push(Value::Bool(!b)),
                        other => fail!(format!(
                            "'!' needs true or false, got {}",
                            other.type_name()
                        )),
                    },
                    Code::Jump(target) => {
                        if (target as usize) < ip {
                            self.budget -= 1;
                            if self.budget == 0 {
                                self.budget = SLICE;
                                if let Some(late) = crate::http::late() {
                                    fail!(late);
                                }
                                if self.preemptive || crate::interrupt::asked() {
                                    self.frames.push(Frame {
                                        closure: Rc::clone(&closure),
                                        ip: target as usize,
                                        base,
                                        return_to,
                                    });
                                    return Err(Error::new(0, task::YIELDED));
                                }
                            }
                        }
                        ip = target as usize;
                    }
                    Code::JumpUnlessLess(target) => jump_unless!(Op::Less, |x, y| x < y, target),
                    Code::JumpUnlessLessEqual(target) => {
                        jump_unless!(Op::LessEqual, |x, y| x <= y, target);
                    }
                    Code::JumpUnlessGreater(target) => {
                        jump_unless!(Op::Greater, |x, y| x > y, target);
                    }
                    Code::JumpUnlessGreaterEqual(target) => {
                        jump_unless!(Op::GreaterEqual, |x, y| x >= y, target);
                    }
                    Code::JumpUnlessEqual(target) => jump_unless!(Op::Equal, |x, y| x == y, target),
                    Code::JumpUnlessNotEqual(target) => {
                        jump_unless!(Op::NotEqual, |x, y| x != y, target);
                    }
                    Code::JumpIfFalse(target, check) => {
                        match self.stack.pop().expect("condition") {
                            Value::Bool(true) => {}
                            Value::Bool(false) => ip = target as usize,
                            other => fail!(format!(
                                "{} needs true or false, got {}",
                                check.label(),
                                other.type_name()
                            )),
                        }
                    }
                    Code::JumpIfFalseKeep(target, check) => match self.stack.last() {
                        Some(Value::Bool(false)) => ip = target as usize,
                        Some(Value::Bool(true)) => {
                            self.stack.pop();
                        }
                        other => fail!(format!(
                            "{} needs true or false, got {}",
                            check.label(),
                            other.map_or("nothing", Value::type_name)
                        )),
                    },
                    Code::JumpIfTrueKeep(target, check) => match self.stack.last() {
                        Some(Value::Bool(true)) => ip = target as usize,
                        Some(Value::Bool(false)) => {
                            self.stack.pop();
                        }
                        other => fail!(format!(
                            "{} needs true or false, got {}",
                            check.label(),
                            other.map_or("nothing", Value::type_name)
                        )),
                    },
                    Code::CheckBool(check) => {
                        if let Some(other) =
                            self.stack.last().filter(|v| !matches!(v, Value::Bool(_)))
                        {
                            fail!(format!(
                                "{} needs true or false, got {}",
                                check.label(),
                                other.type_name()
                            ));
                        }
                    }
                    Code::JumpIfNotNoneKeep(target) => {
                        if matches!(self.stack.last(), Some(Value::None)) {
                            self.stack.pop();
                        } else {
                            ip = target as usize;
                        }
                    }
                    Code::JumpIfNoneKeep(target) => {
                        if matches!(self.stack.last(), Some(Value::None)) {
                            ip = target as usize;
                        }
                    }
                    Code::Call(argc) => {
                        let argc = argc as usize;
                        call_at!(self.stack.len() - argc - 1, argc, None::<Value>);
                    }
                    Code::Named(names) => {
                        let names = &proto.shapes[names as usize];
                        let (callee, args_at, receiver, label) = match proto.code[ip] {
                            Code::Invoke(name, argc) => {
                                let Value::Str(name) = &proto.constants[name as usize] else {
                                    fail!("internal error: method name is not a string");
                                };
                                let target_at = self.stack.len() - argc as usize - 1;
                                let target = &self.stack[target_at];
                                let cache = &proto.caches[ip];
                                match method(&self.library, target, name, cache) {
                                    Ok((callee, true, label)) => (callee, target_at, 1, label),
                                    Ok((callee, false, label)) => (callee, target_at + 1, 0, label),
                                    Err(message) => fail!(message),
                                }
                            }
                            code => {
                                let (callee, argc) = match code {
                                    Code::CallGlobal(slot, argc) => {
                                        let globals = closure.globals.borrow();
                                        match &globals.values[slot as usize] {
                                            Some(callee) => (callee.clone(), argc as usize),
                                            None => fail!(format!(
                                                "'{}' is not defined",
                                                globals.names[slot as usize]
                                            )),
                                        }
                                    }
                                    Code::Call(argc) => {
                                        let argc = argc as usize;
                                        (self.stack[self.stack.len() - argc - 1].clone(), argc)
                                    }
                                    _ => unreachable!("names come right before a call"),
                                };
                                let label = match &callee {
                                    Value::Function(function) => function.proto.label().to_string(),
                                    Value::Native(native) => native.name.to_string(),
                                    other => {
                                        fail!(format!("{} is not a function", other.type_name()))
                                    }
                                };
                                (callee, self.stack.len() - argc, 0, label)
                            }
                        };
                        let Value::Function(function) = callee else {
                            fail!(no_names(&label));
                        };
                        let return_at = match proto.code[ip] {
                            Code::CallGlobal(..) => args_at,
                            _ => args_at + receiver - 1,
                        };
                        ip += 1;
                        if let Err(message) = place(
                            &mut self.stack,
                            args_at,
                            &function.proto,
                            receiver,
                            &label,
                            names,
                        ) {
                            fail!(message);
                        }
                        enter!(function, self.stack.len() - args_at, args_at, return_at)
                    }
                    Code::Invoke(name, argc) => {
                        let Value::Str(name) = &proto.constants[name as usize] else {
                            fail!("internal error: method name is not a string");
                        };
                        let argc = argc as usize;
                        let target_at = self.stack.len() - argc - 1;
                        if let Some(kind) = crate::library::kind(&self.stack[target_at]) {
                            let of = self.stack[target_at].type_name();
                            let Some(function) = self.library.called(kind, name) else {
                                fail!(format!("{of} has no method '{name}'"));
                            };
                            if function.proto.arity as usize != argc + 1
                                && let Err(message) =
                                    fill(&mut self.stack, target_at, &function.proto, 1, || {
                                        format!("{of}.{name}")
                                    })
                            {
                                fail!(message);
                            }
                            enter!(function, self.stack.len() - target_at, target_at, target_at)
                        }
                        let target = self.stack[target_at].clone();
                        match &target {
                            Value::Instance(instance) => {
                                let method = instance
                                    .def
                                    .methods
                                    .iter()
                                    .find(|(method, _)| **method == ***name)
                                    .map(|(_, value)| value.clone());
                                if let Some(Value::Function(function)) = method {
                                    if function.proto.arity as usize != argc + 1
                                        && let Err(message) = fill(
                                            &mut self.stack,
                                            target_at,
                                            &function.proto,
                                            1,
                                            || format!("{}.{name}", instance.def.name),
                                        )
                                    {
                                        fail!(message);
                                    }
                                    enter!(
                                        function,
                                        self.stack.len() - target_at,
                                        target_at,
                                        target_at
                                    )
                                }
                                let field = proto.caches[ip - 1]
                                    .constant(&instance.def.fields, name)
                                    .and_then(|at| instance.field(at));
                                if let Some(value) = field {
                                    self.stack[target_at] = value;
                                    call_at!(target_at, argc, Some(target.clone()));
                                } else {
                                    fail!(format!("{} has no method '{name}'", instance.def.name))
                                }
                            }
                            Value::StructDef(def) => {
                                if let Some((_, method)) =
                                    def.methods.iter().find(|(method, _)| **method == ***name)
                                {
                                    self.stack[target_at] = method.clone();
                                    call_at!(target_at, argc, Some(target.clone()));
                                } else {
                                    fail!(format!("{} has no method '{name}'", def.name))
                                }
                            }
                            Value::EnumDef(def) => {
                                let Some(variant) =
                                    def.variants.iter().position(|(v, _)| **v == ***name)
                                else {
                                    fail!(format!("{} has no variant '{name}'", def.name));
                                };
                                let arity = def.variants[variant].1;
                                if arity != argc {
                                    fail!(format!(
                                        "{}.{name} holds {arity} value{}, got {argc}",
                                        def.name,
                                        if arity == 1 { "" } else { "s" }
                                    ));
                                }
                                let values = self.stack.split_off(target_at + 1);
                                self.stack[target_at] = Value::enumeration(EnumValue {
                                    def: Rc::clone(def),
                                    variant,
                                    values,
                                });
                            }
                            Value::Record(record) => {
                                match get_field(
                                    record,
                                    name,
                                    &proto.caches[ip - 1],
                                    FieldCache::constant,
                                ) {
                                    Ok(value) => {
                                        self.stack[target_at] = value;
                                        call_at!(target_at, argc, Some(target.clone()));
                                    }
                                    Err(message) => fail!(message),
                                }
                            }
                            Value::None => fail!(format!(
                                "cannot read field '{name}' of none, use '?.{name}' if it might be none"
                            )),
                            other => fail!(format!(
                                "cannot read field '{name}' of {}",
                                other.type_name()
                            )),
                        }
                    }
                    Code::Return => {
                        let result = self.stack.pop().expect("return value");
                        self.stack.truncate(return_to);
                        let Some(caller) = self.frames.pop() else {
                            return Ok(result);
                        };
                        self.stack.push(result);
                        closure = caller.closure;
                        ip = caller.ip;
                        base = caller.base;
                        return_to = caller.return_to;
                        continue 'frames;
                    }
                    Code::Closure(index) => {
                        let inner = Rc::clone(&proto.protos[index as usize]);
                        let mut captures = Vec::with_capacity(inner.captures.len());
                        for capture in &inner.captures {
                            match *capture {
                                Capture::Local(slot) => {
                                    if let Value::Cell(cell) = &self.stack[base + slot as usize] {
                                        captures.push(Rc::clone(cell));
                                    } else {
                                        fail!("internal error: captured variable is not a cell")
                                    }
                                }
                                Capture::Outer(outer) => {
                                    captures.push(Rc::clone(&closure.captures[outer as usize]));
                                }
                            }
                        }
                        self.stack.push(Value::closure(Closure {
                            proto: inner,
                            captures,
                            globals: Rc::clone(&closure.globals),
                        }));
                    }
                    Code::List(count) => {
                        let items = self.stack.split_off(self.stack.len() - count as usize);
                        self.stack.push(Value::list(items));
                    }
                    Code::Record(shape) => {
                        let shape = &proto.shapes[shape as usize];
                        let values = self.stack.split_off(self.stack.len() - shape.len());
                        self.stack.push(Value::shaped(Record {
                            shape: Rc::clone(shape),
                            values,
                        }));
                    }
                    Code::Index => {
                        let index = self.stack.pop().expect("index");
                        let target = self.stack.pop().expect("target");
                        match index_into(&target, &index, &proto.caches[ip - 1]) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::SetIndex => {
                        let value = self.stack.pop().expect("value");
                        let index = self.stack.pop().expect("index");
                        let target = self.stack.pop().expect("target");
                        match &target {
                            Value::List(items) => {
                                let len = items.borrow().len();
                                match position(&index, len) {
                                    Ok(at) => items.borrow_mut().set(at, value),
                                    Err(message) => fail!(message),
                                }
                            }
                            Value::Record(record) => match &index {
                                Value::Str(name) => {
                                    if let Err(message) = set_field(
                                        record,
                                        name,
                                        value,
                                        &proto.caches[ip - 1],
                                        FieldCache::position,
                                    ) {
                                        fail!(message);
                                    }
                                }
                                other => fail!(format!(
                                    "record fields are named with strings, got {}",
                                    other.type_name()
                                )),
                            },
                            Value::Map(map) => {
                                let stored = map.borrow_mut().insert(index, value);
                                if let Err(message) = stored {
                                    fail!(message);
                                }
                            }
                            Value::Str(_) => fail!("strings can't be changed in place"),
                            other => fail!(format!("cannot index into {}", other.type_name())),
                        }
                    }
                    Code::GetField(name) => {
                        let Value::Str(name) = &proto.constants[name as usize] else {
                            fail!("internal error: field name is not a string");
                        };
                        let target = self.stack.pop().expect("target");
                        match field_of(&target, name, &proto.caches[ip - 1]) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::SetField(name) => {
                        let Value::Str(name) = &proto.constants[name as usize] else {
                            fail!("internal error: field name is not a string");
                        };
                        let value = self.stack.pop().expect("value");
                        let target = self.stack.pop().expect("target");
                        match &target {
                            Value::Record(record) => {
                                if let Err(message) = set_field(
                                    record,
                                    name,
                                    value,
                                    &proto.caches[ip - 1],
                                    FieldCache::constant,
                                ) {
                                    fail!(message);
                                }
                            }
                            Value::Instance(instance) => {
                                if let Some(at) =
                                    proto.caches[ip - 1].constant(&instance.def.fields, name)
                                {
                                    instance.set(at, value);
                                } else {
                                    fail!(format!("{} has no field '{name}'", instance.def.name))
                                }
                            }
                            other => fail!(format!(
                                "cannot set field '{name}' on {}",
                                other.type_name()
                            )),
                        }
                    }
                    Code::MakeStructDef(index) => {
                        let info = &proto.structs[index as usize];
                        let methods = self.stack.split_off(self.stack.len() - info.methods.len());
                        let def = StructDef {
                            name: Rc::clone(&info.name),
                            fields: Rc::clone(&info.fields),
                            defaults: Arc::clone(&info.defaults),
                            methods: info.methods.iter().cloned().zip(methods).collect(),
                        };
                        self.stack.push(Value::struct_def(def));
                    }
                    Code::MakeEnumDef(index) => {
                        self.stack
                            .push(Value::EnumDef(Rc::clone(&proto.enums[index as usize])));
                    }
                    Code::MakeStruct(shape) => {
                        let names = &proto.shapes[shape as usize];
                        let mut given = self.stack.split_off(self.stack.len() - names.len());
                        let Value::StructDef(def) = self.stack.pop().expect("struct definition")
                        else {
                            fail!("only a struct can be built with { ... }");
                        };
                        if **names == *def.fields {
                            self.stack.push(Value::instance(Instance::new(def, given)));
                            continue;
                        }
                        if let Some(extra) = names.iter().find(|name| !def.fields.contains(name)) {
                            fail!(format!("{} has no field '{extra}'", def.name));
                        }
                        let mut fields = Vec::with_capacity(def.fields.len());
                        for field in def.fields.iter() {
                            match names.iter().position(|name| name == field) {
                                Some(at) => {
                                    fields.push(std::mem::replace(&mut given[at], Value::None));
                                }
                                None => match def
                                    .defaults
                                    .iter()
                                    .find(|(name, _)| **name == **field)
                                {
                                    Some((_, default)) => {
                                        fields.push(crate::arguments::value(default));
                                    }
                                    None => {
                                        fail!(format!("{} is missing field '{field}'", def.name))
                                    }
                                },
                            }
                        }
                        self.stack.push(Value::instance(Instance::new(def, fields)));
                    }
                    Code::Test(pattern, fail_at) => match &proto.patterns[pattern as usize] {
                        PatternTest::Value { slot, constant } => {
                            let subject = &self.stack[base + *slot as usize];
                            if !equal(subject, &proto.constants[*constant as usize])
                                .unwrap_or(false)
                            {
                                ip = fail_at as usize;
                            }
                        }
                        PatternTest::Variant {
                            slot,
                            enum_name,
                            variant,
                            arity,
                        } => {
                            let matched = match &self.stack[base + *slot as usize] {
                                Value::Enum(value)
                                    if enum_name.as_ref().is_none_or(|n| *n == value.def.name)
                                        && value.def.variants[value.variant].0 == *variant =>
                                {
                                    Some(Rc::clone(value))
                                }
                                _ => None,
                            };
                            match matched {
                                Some(value) => {
                                    if value.values.len() != *arity as usize {
                                        fail!(crate::shape::holds(
                                            &value.def.name,
                                            variant,
                                            value.values.len(),
                                            *arity as usize
                                        ));
                                    }
                                    self.stack.extend(value.values.iter().cloned());
                                }
                                None => ip = fail_at as usize,
                            }
                        }
                        PatternTest::Shape { slot, names, shape } => {
                            let start = self.stack.len();
                            self.stack.resize(start + *names as usize, Value::None);
                            let (below, found) = self.stack.split_at_mut(start);
                            match shape.matches(&below[base + *slot as usize], found) {
                                Ok(true) => {}
                                Ok(false) => {
                                    self.stack.truncate(start);
                                    ip = fail_at as usize;
                                }
                                Err(message) => fail!(message),
                            }
                        }
                    },
                    Code::Squash(count) => {
                        let value = self.stack.pop().expect("match value");
                        let len = self.stack.len();
                        self.stack.truncate(len - count as usize);
                        self.stack.push(value);
                    }
                    Code::MatchFail(slot) => {
                        fail!(format!(
                            "no match arm for {}",
                            self.stack[base + slot as usize]
                        ));
                    }
                    Code::TextStart(first, capacity) => {
                        let mut built = self.text_with_capacity(capacity as usize);
                        if let Value::Str(text) = &proto.constants[first as usize] {
                            Rc::get_mut(&mut built)
                                .expect("a new string has no other owner")
                                .push_str(text);
                        }
                        self.stack.push(Value::Str(built));
                    }
                    Code::TextConst(index) => {
                        let Some(Value::Str(built)) = self.stack.last_mut() else {
                            fail!("internal error: no string is being built");
                        };
                        if let Value::Str(text) = &proto.constants[index as usize] {
                            Rc::get_mut(built)
                                .expect("a string being built has no other owner")
                                .push_str(text);
                        }
                    }
                    Code::TextLocal(slot) => {
                        let last = self.stack.len() - 1;
                        let (below, top) = self.stack.split_at_mut(last);
                        let [Value::Str(built)] = top else {
                            fail!("internal error: no string is being built");
                        };
                        append(
                            Rc::get_mut(built).expect("a string being built has no other owner"),
                            &below[base + slot as usize],
                        );
                    }
                    Code::TextValue => {
                        let value = self.stack.pop().expect("value to show");
                        let Some(Value::Str(built)) = self.stack.last_mut() else {
                            fail!("internal error: no string is being built");
                        };
                        append(
                            Rc::get_mut(built).expect("a string being built has no other owner"),
                            &value,
                        );
                        self.recycle(value);
                    }
                    Code::TextFrom(room) => {
                        if let Err(message) = self.text_from(room as usize) {
                            fail!(message);
                        }
                    }
                    Code::TextAdd => {
                        if let Err(message) = self.text_add() {
                            fail!(message);
                        }
                    }
                    Code::AddToLocal(slot, room) => {
                        let (at, last) = (base + slot as usize, self.stack.len() - 1);
                        if let (Value::Number(x), Value::Number(y)) =
                            (&self.stack[at], &self.stack[last])
                        {
                            self.stack[last] = Value::Number(x + y);
                        } else if let Err(message) = self.add_to_local(at, room as usize) {
                            fail!(message);
                        }
                    }
                    Code::JoinLocal(slot) => {
                        let value = self.stack.pop().expect("value to store");
                        let at = base + slot as usize;
                        if let Value::Str(more) = value {
                            self.join_local(at, more);
                        } else {
                            self.stack[at] = value;
                        }
                    }
                    Code::AddToUnder(room) => {
                        if let Err(message) = self.add_to_under(room as usize) {
                            fail!(message);
                        }
                    }
                    Code::JoinGlobal(slot) => {
                        self.join_global(&mut closure.globals.borrow_mut().values[slot as usize]);
                    }
                    Code::IterInit => {
                        let items = match self.stack.pop().expect("iterable") {
                            list @ Value::List(_) => list,
                            table @ (Value::Map(_) | Value::Set(_)) => {
                                crate::map::all_keys(&table).expect("a map or a set has keys")
                            }
                            Value::Str(text) => Value::list(
                                text.chars().map(|c| Value::text(c.to_string())).collect(),
                            ),
                            Value::Record(_) => fail!(
                                "for needs a list or a string, got record, try 'for key in keys(record)'"
                            ),
                            other => fail!(format!(
                                "for needs a list or a string, got {}",
                                other.type_name()
                            )),
                        };
                        self.stack.push(items);
                    }
                    Code::ForNext(slot, exit) => {
                        let at = base + slot as usize;
                        let Value::Number(count) = self.stack[at + 1] else {
                            fail!("internal error: loop counter is not a number");
                        };
                        let next = if let Value::List(items) = &self.stack[at] {
                            items.borrow().get(count as usize)
                        } else {
                            fail!("internal error: loop items are not a list")
                        };
                        match next {
                            Some(item) => {
                                self.stack[at + 1] = Value::Number(count + 1.0);
                                self.stack.push(item);
                            }
                            None => ip = exit as usize,
                        }
                    }
                    Code::ForKey(items, turns) => {
                        let Value::Number(next) = self.stack[base + turns as usize + 1] else {
                            fail!("internal error: loop counter is not a number");
                        };
                        let items = &self.stack[base + items as usize];
                        self.stack.push(crate::ranges::key(items, next - 1.0));
                    }
                    Code::MoveLocal(from, to) => {
                        let value = self.stack[base + from as usize].clone();
                        self.stack[base + to as usize] = value;
                    }
                    Code::ReturnLocal(slot) => {
                        let result = self.stack[base + slot as usize].clone();
                        self.stack.truncate(return_to);
                        let Some(caller) = self.frames.pop() else {
                            return Ok(result);
                        };
                        self.stack.push(result);
                        closure = caller.closure;
                        ip = caller.ip;
                        base = caller.base;
                        return_to = caller.return_to;
                        continue 'frames;
                    }
                    Code::BinaryLocals(a, b, op) => {
                        let (a, b) = (
                            &self.stack[base + a as usize],
                            &self.stack[base + b as usize],
                        );
                        let value = match (a, b) {
                            (Value::Number(x), Value::Number(y)) => arithmetic(op, *x, *y),
                            _ => match binary(op, a.clone(), b.clone()) {
                                Ok(value) => value,
                                Err(message) => fail!(message),
                            },
                        };
                        self.stack.push(value);
                    }
                    Code::BinaryLocal(b, op) => {
                        let a = self.stack.pop().expect("operand");
                        let value = match (&a, &self.stack[base + b as usize]) {
                            (Value::Number(x), Value::Number(y)) => arithmetic(op, *x, *y),
                            (_, b) => match binary(op, a, b.clone()) {
                                Ok(value) => value,
                                Err(message) => fail!(message),
                            },
                        };
                        self.stack.push(value);
                    }
                    Code::JumpUnlessLocal(b, op, target) => {
                        let a = self.stack.pop().expect("operand");
                        let holds = match (&a, &self.stack[base + b as usize]) {
                            (Value::Number(x), Value::Number(y)) => compare(op, *x, *y),
                            (a, b) => match holds(op, a, b) {
                                Ok(holds) => holds,
                                Err(message) => fail!(message),
                            },
                        };
                        if !holds {
                            ip = target as usize;
                        }
                    }
                    Code::JumpUnlessLocals(a, b, op, target) => {
                        let (a, b) = (
                            &self.stack[base + a as usize],
                            &self.stack[base + b as usize],
                        );
                        let holds = match (a, b) {
                            (Value::Number(x), Value::Number(y)) => compare(op, *x, *y),
                            _ => match holds(op, a, b) {
                                Ok(holds) => holds,
                                Err(message) => fail!(message),
                            },
                        };
                        if !holds {
                            ip = target as usize;
                        }
                    }
                    Code::LocalAddConst(slot, c) | Code::LocalSubConst(slot, c) => {
                        let constant = &proto.constants[c as usize];
                        let local = &self.stack[base + slot as usize];
                        let add = matches!(op_code, Code::LocalAddConst(..));
                        let value = match (local, constant) {
                            (Value::Number(x), Value::Number(y)) if add => Value::Number(x + y),
                            (Value::Number(x), Value::Number(y)) => Value::Number(x - y),
                            _ => {
                                let op = if add { Op::Add } else { Op::Sub };
                                match binary(op, local.clone(), constant.clone()) {
                                    Ok(value) => value,
                                    Err(message) => fail!(message),
                                }
                            }
                        };
                        self.stack.push(value);
                    }
                    Code::UpdateLocalWithLocal(slot, from, op) => {
                        let value = self.stack[base + from as usize].clone();
                        update!(&mut self.stack[base + slot as usize], op, value);
                    }
                    Code::UpdateGlobalWithGlobal(slot, from, op) => {
                        let mut globals = closure.globals.borrow_mut();
                        let globals = &mut *globals;
                        let Some(value) = globals.values[from as usize].clone() else {
                            fail!(format!("'{}' is not defined", globals.names[from as usize]));
                        };
                        let Some(place) = globals.values[slot as usize].as_mut() else {
                            let name = &globals.names[slot as usize];
                            fail!(format!(
                                "'{name}' is not defined, use 'let {name} = ...' first"
                            ));
                        };
                        update!(place, op, value);
                    }
                    Code::PopJump(count, target) => {
                        self.pop_to(self.stack.len() - count as usize);
                        if (target as usize) < ip {
                            self.budget -= 1;
                            if self.budget == 0 {
                                self.budget = SLICE;
                                if let Some(late) = crate::http::late() {
                                    fail!(late);
                                }
                                if self.preemptive || crate::interrupt::asked() {
                                    self.frames.push(Frame {
                                        closure: Rc::clone(&closure),
                                        ip: target as usize,
                                        base,
                                        return_to,
                                    });
                                    return Err(Error::new(0, task::YIELDED));
                                }
                            }
                        }
                        ip = target as usize;
                    }
                    Code::GetLocalField(slot, name) | Code::GetGlobalField(slot, name) => {
                        let Value::Str(name) = &proto.constants[name as usize] else {
                            fail!("internal error: field name is not a string");
                        };
                        let target = match op_code {
                            Code::GetLocalField(..) => {
                                let read = field_of(
                                    &self.stack[base + slot as usize],
                                    name,
                                    &proto.caches[ip - 1],
                                );
                                match read {
                                    Ok(value) => self.stack.push(value),
                                    Err(message) => fail!(message),
                                }
                                continue;
                            }
                            _ => {
                                if let Some(value) = &closure.globals.borrow().values[slot as usize]
                                {
                                    value.clone()
                                } else {
                                    fail!(format!(
                                        "'{}' is not defined",
                                        closure.globals.borrow().names[slot as usize]
                                    ))
                                }
                            }
                        };
                        match field_of(&target, name, &proto.caches[ip - 1]) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::JumpUnlessLocalConst(slot, c, op, target) => {
                        let local = &self.stack[base + slot as usize];
                        let constant = &proto.constants[c as usize];
                        let holds = match (local, constant) {
                            (Value::Number(x), Value::Number(y)) => compare(op, *x, *y),
                            _ => match holds(op, local, constant) {
                                Ok(holds) => holds,
                                Err(message) => fail!(message),
                            },
                        };
                        if !holds {
                            ip = target as usize;
                        }
                    }
                    Code::ReturnBinary(op) => {
                        let b = self.stack.pop().expect("operand");
                        let a = self.stack.pop().expect("operand");
                        let result = match (&a, &b) {
                            (Value::Number(x), Value::Number(y)) => arithmetic(op, *x, *y),
                            _ => match binary(op, a, b) {
                                Ok(value) => value,
                                Err(message) => fail!(message),
                            },
                        };
                        self.stack.truncate(return_to);
                        let Some(caller) = self.frames.pop() else {
                            return Ok(result);
                        };
                        self.stack.push(result);
                        closure = caller.closure;
                        ip = caller.ip;
                        base = caller.base;
                        return_to = caller.return_to;
                        continue 'frames;
                    }
                    Code::Loop(index, exit) => {
                        let Some(source) = proto.loops.get(index as usize).filter(|source| {
                            let asks = self.meets || self.left.is_some();
                            !self.budgeted && (asks || !crate::native::refused(source))
                        }) else {
                            continue;
                        };
                        let mut turns = self.left.take().unwrap_or_default();
                        let values = self.loop_values(&closure, base, source);
                        if self.meets
                            && let Some(values) = &values
                            && let Some(copies) = crate::native::weaves(source, values)
                        {
                            self.at_loop = Some((Rc::clone(source), copies));
                            self.frames.push(Frame {
                                closure: Rc::clone(&closure),
                                ip: ip - 1,
                                base,
                                return_to,
                            });
                            return Err(Error::new(0, task::MEETS));
                        }
                        let ran = values.map_or(Ok(None), |values| {
                            self.native_loop(&closure, source, base, values, &mut turns)
                        });
                        match ran {
                            Ok(Some(false)) => ip = exit as usize,
                            Ok(Some(true)) => {
                                self.left = (turns.again == 1).then_some(turns);
                                self.frames.push(Frame {
                                    closure: Rc::clone(&closure),
                                    ip: ip - 1,
                                    base,
                                    return_to,
                                });
                                return Err(Error::new(0, task::YIELDED));
                            }
                            Ok(None) if turns.again == 1 => {
                                let (items, at) = match source.list() {
                                    Some(place) => (self.place(&closure, base, place), turns.next),
                                    None => {
                                        let rest = List::Range(turns.next as i64, turns.end as i64);
                                        (Some(Value::from_list(rest)), 0.0)
                                    }
                                };
                                self.stack.push(items.unwrap_or(Value::None));
                                self.stack.push(Value::Number(at));
                                while !matches!(code[ip], Code::ForNext(..)) {
                                    ip += 1;
                                }
                            }
                            Ok(None) => {}
                            Err(fault) => raise!(fault),
                        }
                    }
                    Code::PeekLocalField(slot, name) => {
                        let Value::Str(name) = &proto.constants[name as usize] else {
                            fail!("internal error: field name is not a string");
                        };
                        let target = &self.stack[base + slot as usize];
                        let cache = &proto.caches[ip - 1];
                        let held = match target {
                            Value::Record(record) => Ref::filter_map(record.borrow(), |record| {
                                let at = cache.known(&record.shape)?;
                                record.values.get(at)
                            })
                            .ok(),
                            Value::Instance(instance) => cache
                                .known(&instance.def.fields)
                                .and_then(|at| instance.look(at)),
                            _ => None,
                        };
                        if let Some(held) = &held
                            && let Some(next) = self.judged(proto, base, ip, held)
                        {
                            ip = next;
                            continue;
                        }
                        drop(held);
                        match field_of(target, name, cache) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::PeekLocalItem(list, index) => {
                        let target = &self.stack[base + list as usize];
                        let index = &proto.constants[index as usize];
                        if let Value::List(items) = target
                            && let List::Values(items) = &*items.borrow()
                            && let Ok(at) = position(index, items.len())
                            && let Some(next) = self.judged(proto, base, ip, &items[at])
                        {
                            ip = next;
                            continue;
                        }
                        match index_into(target, index, &proto.caches[ip - 1]) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::IndexLocalConst(list, index) => {
                        let target = &self.stack[base + list as usize];
                        let index = &proto.constants[index as usize];
                        match index_into(target, index, &proto.caches[ip - 1]) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::IndexLocal(index) => {
                        let target = self.stack.pop().expect("target");
                        let index = &self.stack[base + index as usize];
                        match index_into(&target, index, &proto.caches[ip - 1]) {
                            Ok(value) => self.stack.push(value),
                            Err(message) => fail!(message),
                        }
                    }
                    Code::IndexLocals(list, index) => {
                        let value = match (
                            &self.stack[base + list as usize],
                            &self.stack[base + index as usize],
                        ) {
                            (Value::List(items), index) => {
                                let items = items.borrow();
                                match position(index, items.len()) {
                                    Ok(at) => items.get(at).unwrap_or(Value::None),
                                    Err(message) => fail!(message),
                                }
                            }
                            (target, index) => {
                                match index_into(target, index, &proto.caches[ip - 1]) {
                                    Ok(value) => value,
                                    Err(message) => fail!(message),
                                }
                            }
                        };
                        self.stack.push(value);
                    }
                    Code::Import(path) => {
                        let Value::Str(path) = &proto.constants[path as usize] else {
                            fail!("internal error: import path is not a string");
                        };
                        match self.load_module(path) {
                            Ok(module) => self.stack.push(Value::Record(module)),
                            Err(error) if waits(&error) => {
                                self.frames.push(Frame {
                                    closure: Rc::clone(&closure),
                                    ip: ip - 1,
                                    base,
                                    return_to,
                                });
                                return Err(error);
                            }
                            Err(error) if error.file.is_some() => return Err(error),
                            Err(error) => fail!(error.message),
                        }
                    }
                    Code::ImportName(path, name) => {
                        let (Value::Str(path), Value::Str(name)) = (
                            &proto.constants[path as usize],
                            &proto.constants[name as usize],
                        ) else {
                            fail!("internal error: import names are not strings");
                        };
                        let Value::Record(module) = self.stack.pop().expect("module") else {
                            fail!("internal error: module is not a record");
                        };
                        let found = module.borrow().get(name);
                        if let Some(value) = found {
                            self.stack.push(value);
                        } else {
                            fail!(format!("{path} has no '{name}'"))
                        }
                    }
                }
            }
        }
    }

    fn load_module(&mut self, path: &str) -> Result<Rc<RefCell<Record>>, Error> {
        if let Some(mut module) = self.module.take() {
            let result = module.interpreter.resume();
            return self.loaded(module, result);
        }
        let failed = |message| Error::new(0, message);
        let (file, recorded) = self.files.find(path).map_err(failed)?;

        if let Some(module) = self.modules.borrow().get(&file) {
            return Ok(Rc::clone(module));
        }
        if self.loading.borrow().contains(&file) {
            return Err(Error::new(0, format!("{path} is part of an import loop")));
        }

        let source = match recorded {
            Some(source) => source,
            None => self.files.read(&file, path).map_err(failed)?,
        };
        let program = self.files.program(&file, &source).map_err(|mut error| {
            error.file.get_or_insert(file.clone());
            error
        })?;
        let mut module = Box::new(Module {
            interpreter: Interpreter::with_modules(
                self.files.beside(&file),
                Rc::clone(&self.modules),
                Rc::clone(&self.loading),
            ),
            program,
            file: file.clone(),
        });
        self.loading.borrow_mut().push(file);
        let result = module.interpreter.run(&module.program);
        self.loaded(module, result)
    }

    fn loaded(
        &mut self,
        module: Box<Module>,
        result: Result<Option<Value>, Error>,
    ) -> Result<Rc<RefCell<Record>>, Error> {
        if let Err(error) = &result
            && waits(error)
        {
            self.module = Some(module);
            return Err(error.clone());
        }
        self.loading.borrow_mut().pop();
        let Module {
            file,
            program,
            interpreter,
        } = *module;
        result.map_err(|mut error| {
            error.file.get_or_insert(file.clone());
            error
        })?;
        let Value::Record(module) = Value::record(interpreter.exports(&program)) else {
            unreachable!("record makes a record")
        };
        self.modules.borrow_mut().insert(file, Rc::clone(&module));
        Ok(module)
    }
}

fn define(globals: &GlobalStore, slot: u32, value: Value) {
    let place = &mut globals.borrow_mut().values[slot as usize];
    if matches!(place, Some(Value::Function(_) | Value::Native(_))) {
        crate::native::invalidate();
    }
    *place = Some(value);
}

fn arithmetic(op: Op, x: f64, y: f64) -> Value {
    match op {
        Op::Add => Value::Number(x + y),
        Op::Sub => Value::Number(x - y),
        Op::Mul => Value::Number(x * y),
        Op::Div => Value::Number(x / y),
        Op::Rem => Value::Number(x % y),
        _ => Value::Bool(compare(op, x, y)),
    }
}

fn compare(op: Op, x: f64, y: f64) -> bool {
    match op {
        Op::Less => x < y,
        Op::LessEqual => x <= y,
        Op::Greater => x > y,
        Op::GreaterEqual => x >= y,
        Op::Equal => x == y,
        _ => x != y,
    }
}

fn index_into(target: &Value, index: &Value, cache: &FieldCache) -> Result<Value, String> {
    match target {
        Value::List(items) => {
            let items = items.borrow();
            let at = position(index, items.len())?;
            Ok(items.get(at).unwrap_or(Value::None))
        }
        Value::Str(text) => {
            let at = position(index, text.len()).ok();
            match at.and_then(|at| places::char_at(text, at)) {
                Some(found) => Ok(Value::text(found.to_string())),
                None => position(index, places::count(text)).map(|_| Value::None),
            }
        }
        Value::Bytes(bytes) => Ok(Value::Number(f64::from(
            bytes[position(index, bytes.len())?],
        ))),
        Value::Record(record) => match index {
            Value::Str(name) => get_field(record, name, cache, FieldCache::position),
            other => Err(format!(
                "record fields are named with strings, got {}",
                other.type_name()
            )),
        },
        Value::Map(map) => match map.borrow().get(index)? {
            Some(value) => Ok(value.clone()),
            None => Err(format!("the map has no key {}", shown(index))),
        },
        other => Err(format!("cannot index into {}", other.type_name())),
    }
}

fn field_of(target: &Value, name: &str, cache: &FieldCache) -> Result<Value, String> {
    match target {
        Value::Record(record) => get_field(record, name, cache, FieldCache::constant),
        Value::Instance(instance) => match cache.constant(&instance.def.fields, name) {
            Some(at) => Ok(instance.field(at).unwrap_or(Value::None)),
            None if instance.def.methods.iter().any(|(m, _)| &**m == name) => Err(format!(
                "'{name}' is a method of {}, call it like value.{name}(...)",
                instance.def.name
            )),
            None => Err(format!("{} has no field '{name}'", instance.def.name)),
        },
        Value::StructDef(def) => match def.methods.iter().find(|(m, _)| &**m == name) {
            Some((_, method)) => Ok(method.clone()),
            None => Err(format!("{} has no method '{name}'", def.name)),
        },
        Value::EnumDef(def) => match def.variants.iter().position(|(v, _)| &**v == name) {
            Some(variant) if def.variants[variant].1 == 0 => Ok(Value::enumeration(EnumValue {
                def: Rc::clone(def),
                variant,
                values: Vec::new(),
            })),
            Some(variant) => {
                let arity = def.variants[variant].1;
                Err(format!(
                    "{}.{name} holds {arity} value{}, write {}.{name}(...)",
                    def.name,
                    if arity == 1 { "" } else { "s" },
                    def.name
                ))
            }
            None => Err(format!("{} has no variant '{name}'", def.name)),
        },
        Value::None => Err(format!(
            "cannot read field '{name}' of none, use '?.{name}' if it might be none"
        )),
        other => Err(format!(
            "cannot read field '{name}' of {}",
            other.type_name()
        )),
    }
}

pub fn position(index: &Value, len: usize) -> Result<usize, String> {
    match index {
        Value::Number(n) if n.fract() != 0.0 => {
            Err(format!("index must be a whole number, got {n}"))
        }
        Value::Number(n) if *n >= 0.0 && (*n as usize) < len => Ok(*n as usize),
        Value::Number(n) => Err(format!("index {n} is out of range, the length is {len}")),
        other => Err(format!("index must be a number, got {}", other.type_name())),
    }
}

type Find = fn(&FieldCache, &Shape, &str) -> Option<usize>;

#[inline(always)]
fn get_field(
    record: &RefCell<Record>,
    name: &str,
    cache: &FieldCache,
    find: Find,
) -> Result<Value, String> {
    let record = record.borrow();
    find(cache, &record.shape, name)
        .and_then(|at| record.values.get(at).cloned())
        .ok_or_else(|| format!("record has no field '{name}'"))
}

fn method(
    library: &Rc<Library>,
    target: &Value,
    name: &Rc<String>,
    cache: &FieldCache,
) -> Result<(Value, bool, String), String> {
    let of = match target {
        Value::Instance(instance) => &*instance.def.name,
        Value::StructDef(def) => &*def.name,
        Value::EnumDef(def) => &*def.name,
        other => other.type_name(),
    };
    let label = format!("{of}.{name}");
    if let Some(kind) = crate::library::kind(target) {
        return match library.called(kind, name) {
            Some(function) => Ok((Value::Function(function), true, label)),
            None => Err(format!("{of} has no method '{name}'")),
        };
    }
    let own = |methods: &[(Rc<str>, Value)]| {
        let found = methods.iter().find(|(method, _)| **method == ***name);
        found.map(|(_, method)| method.clone())
    };
    let absent = || format!("{of} has no method '{name}'");
    match target {
        Value::Instance(instance) => match own(&instance.def.methods) {
            Some(method) => Ok((method, true, label)),
            None => cache
                .constant(&instance.def.fields, name)
                .and_then(|at| instance.field(at))
                .map(|field| (field, false, label))
                .ok_or_else(absent),
        },
        Value::StructDef(def) => own(&def.methods)
            .map(|method| (method, false, label))
            .ok_or_else(absent),
        Value::EnumDef(_) => Err(no_names(&label)),
        Value::Record(record) => {
            get_field(record, name, cache, FieldCache::constant).map(|field| (field, false, label))
        }
        Value::None => Err(format!(
            "cannot read field '{name}' of none, use '?.{name}' if it might be none"
        )),
        other => Err(format!(
            "cannot read field '{name}' of {}",
            other.type_name()
        )),
    }
}

#[inline(always)]
fn set_field(
    record: &RefCell<Record>,
    name: &str,
    value: Value,
    cache: &FieldCache,
    find: Find,
) -> Result<(), String> {
    let mut record = record.borrow_mut();
    match find(cache, &record.shape, name) {
        Some(at) if at < record.values.len() => {
            record.values[at] = value;
            Ok(())
        }
        _ => Err(format!(
            "record has no field '{name}', fields can only be added when the record is created"
        )),
    }
}

fn op_code_constant(code: &Code) -> Option<u32> {
    match code {
        Code::UpdateGlobalConst(_, _, c) => Some(*c),
        _ => None,
    }
}

fn shown(value: &Value) -> String {
    match value {
        Value::Cell(cell) => brief(format_args!("{:?}", cell.borrow())),
        other => brief(format_args!("{other:?}")),
    }
}

#[cfg(test)]
mod tests;
