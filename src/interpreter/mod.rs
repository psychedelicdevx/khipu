use std::path::Path;
use std::rc::Rc;

use crate::checker::Checker;
use crate::compiler::{Globals, compile_script, mark_builtin};
use crate::error::{Error, Stage};
use crate::lexer::lex_prelude;
use crate::parser::Block;
use crate::parser::Parser;
use crate::stdlib;
pub use crate::value::Value;
use crate::value::{Fields, NATIVES};
use crate::vm::{Loading, Modules, Vm};

pub const OUT_OF_TIME: &str = "out of time";

pub struct Interpreter {
    pub checker: Checker,
    globals: Globals,
    vm: Vm,
    builtins: usize,
    slices: u64,
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new()
    }
}

impl Interpreter {
    #[must_use]
    pub fn new() -> Self {
        Interpreter::in_dir(Path::new("."))
    }

    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Interpreter::with_modules(dir, Rc::default(), Rc::default())
    }

    pub fn with_modules(dir: &Path, modules: Modules, loading: Loading) -> Self {
        let mut globals = Globals::default();
        let mut vm = Vm::new(dir, modules, loading);
        for native in NATIVES
            .iter()
            .chain(stdlib::NATIVES.iter())
            .chain(crate::http::NATIVES.iter())
            .chain(crate::db::NATIVES.iter())
            .chain(crate::log::NATIVES.iter())
            .chain(crate::metrics::NATIVES.iter())
            .chain(crate::cookie::NATIVES.iter())
            .chain(crate::session::NATIVES.iter())
            .chain(crate::auth::NATIVES.iter())
            .chain(crate::jwt::NATIVES.iter())
            .chain(crate::limit::NATIVES.iter())
        {
            let slot = globals.slot(native.name) as usize;
            vm.sync_globals(&globals.names);
            vm.globals.borrow_mut().values[slot] = Some(Value::Native(native));
        }
        let mut interpreter = Interpreter {
            checker: Checker::new(),
            globals,
            vm,
            builtins: 0,
            slices: 0,
        };
        let prelude = lex_prelude(stdlib::PRELUDE)
            .and_then(|tokens| Parser::new(tokens).parse_program())
            .and_then(|program| interpreter.execute(&program, false, true));
        if let Err(error) = prelude {
            panic!(
                "the built-in library failed on line {}: {}",
                error.line, error.message
            );
        }
        interpreter.builtins = interpreter.globals.names.len();
        interpreter.vm.load_methods();
        interpreter
    }

    pub fn check(&mut self, program: &Block) -> Result<(), Error> {
        self.checker
            .check(program)
            .map_err(|error| error.found_by(Stage::Type))
    }

    pub fn check_and_compile(&mut self, program: &Block) -> Result<(), Error> {
        self.check(program)?;
        compile_script(program, &mut self.globals, true)
            .map(|_| ())
            .map_err(|error| error.found_by(Stage::Compile))
    }

    pub fn run(&mut self, program: &Block) -> Result<Option<Value>, Error> {
        self.execute(program, false, false)
    }

    pub fn run_main(&mut self, program: &Block) -> Result<Option<Value>, Error> {
        self.execute(program, true, false)
    }

    pub fn run_with_budget(
        &mut self,
        program: &Block,
        slices: usize,
    ) -> Result<Option<Value>, Error> {
        self.vm.preemptive = true;
        self.vm.budgeted = true;
        let mut result = self.execute(program, true, false);
        for _ in 0..slices {
            match &result {
                Err(error) if error.message == crate::task::YIELDED => {
                    self.slices += 1;
                    result = self.vm.resume().map(Some);
                }
                _ => break,
            }
        }
        self.vm.preemptive = false;
        self.vm.budgeted = false;
        if matches!(&result, Err(error) if error.message == crate::task::YIELDED) {
            self.vm.resume_abandon();
            return Err(Error::new(0, OUT_OF_TIME));
        }
        result
    }

    pub fn work_of(&mut self, call: &Block, slices: usize) -> Result<u64, Error> {
        let (left, charged) = (self.vm.turns_left(), crate::value::charged());
        self.slices = 0;
        self.run_with_budget(call, slices)?;
        let turns = self.slices * u64::from(crate::vm::SLICE) + u64::from(left);
        Ok(turns - u64::from(self.vm.turns_left()) + crate::value::charged() - charged)
    }

    fn execute(
        &mut self,
        program: &Block,
        promote: bool,
        builtin: bool,
    ) -> Result<Option<Value>, Error> {
        self.check(program)?;
        let (mut proto, ends_with_value) = compile_script(program, &mut self.globals, promote)
            .map_err(|error| error.found_by(Stage::Compile))?;
        if builtin {
            mark_builtin(&mut proto);
        }
        self.vm.sync_globals(&self.globals.names);
        let value = self.vm.run(Rc::new(proto))?;
        Ok(ends_with_value.then_some(value))
    }

    #[must_use]
    pub fn methods(&self) -> crate::vm::Methods {
        self.vm.methods()
    }

    #[must_use]
    pub fn exports(&self) -> Fields {
        let globals = self.vm.globals.borrow();
        let mut fields: Fields = globals
            .names
            .iter()
            .zip(&globals.values)
            .skip(self.builtins)
            .filter_map(|(name, value)| match value {
                Some(Value::Native(..)) | None => None,
                Some(value) => Some((Rc::from(name.as_str()), value.clone())),
            })
            .collect();
        fields.sort_by(|a, b| a.0.cmp(&b.0));
        fields
    }
}

#[cfg(test)]
mod tests;
