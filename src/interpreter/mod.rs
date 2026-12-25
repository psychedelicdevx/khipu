use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;

use crate::checker::{Checker, Files, declared};
use crate::compiler::{Globals, compile_script};
use crate::error::{Error, Stage};
use crate::library::declares;
use crate::parser::Block;
use crate::value::Fields;
pub use crate::value::Value;
use crate::vm::{Loading, Modules, Vm};

pub const OUT_OF_TIME: &str = "out of time";
const CHARGED_A_SLICE: u64 = 10_000_000;

pub struct Interpreter {
    pub checker: Checker,
    globals: Globals,
    vm: Vm,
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
        Interpreter::beside(Files::in_dir(dir))
    }

    #[must_use]
    pub fn beside(files: Files) -> Self {
        Interpreter::with_modules(files, Rc::default(), Rc::default())
    }

    pub fn with_modules(files: Files, modules: Modules, loading: Loading) -> Self {
        Interpreter {
            checker: Checker::beside(files.clone()),
            globals: Globals::default(),
            vm: Vm::new(files, modules, loading),
            slices: 0,
        }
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
        self.execute(program, false)
    }

    pub fn resume(&mut self) -> Result<Option<Value>, Error> {
        self.vm.resume().map(Some)
    }

    pub fn run_main(&mut self, program: &Block) -> Result<Option<Value>, Error> {
        self.execute(program, true)
    }

    pub fn run_with_budget(
        &mut self,
        program: &Block,
        slices: usize,
    ) -> Result<Option<Value>, Error> {
        self.vm.preemptive = true;
        self.vm.budgeted = true;
        let most = crate::value::charged() + slices as u64 * CHARGED_A_SLICE;
        let mut result = self.execute(program, true);
        for _ in 0..slices {
            match &result {
                Err(error)
                    if error.message == crate::task::YIELDED && crate::value::charged() < most =>
                {
                    self.slices += 1;
                    result = self.vm.resume().map(Some);
                }
                _ => break,
            }
        }
        self.vm.preemptive = false;
        self.vm.budgeted = false;
        if matches!(&result, Err(error) if error.message == crate::task::YIELDED) {
            return Err(self.vm.abandon(OUT_OF_TIME));
        }
        result
    }

    #[must_use]
    pub fn slices(&self) -> u64 {
        self.slices
    }

    pub fn work_of(&mut self, call: &Block, slices: usize) -> Result<u64, Error> {
        crate::places::forget();
        let (left, charged) = (self.vm.turns_left(), crate::value::charged());
        self.slices = 0;
        self.run_with_budget(call, slices)?;
        let turns = self.slices * u64::from(crate::vm::SLICE) + u64::from(left);
        Ok(turns - u64::from(self.vm.turns_left()) + crate::value::charged() - charged)
    }

    pub fn remember(&mut self, value: &Value) {
        self.checker.name_given("_");
        let slot = self.globals.slot("_");
        self.vm.sync_globals(&self.globals.names);
        self.vm.define(slot, value.clone());
    }

    fn execute(&mut self, program: &Block, promote: bool) -> Result<Option<Value>, Error> {
        self.check(program)?;
        self.globals.follow(&self.vm.globals.borrow().names);
        let library = std::mem::take(&mut self.checker.library);
        if !library.is_empty() {
            self.vm.library.define(&library, &mut self.globals);
        }
        for name in program.iter().flat_map(|(_, stmt)| declared(stmt)) {
            if declares(name)
                && let Some((kept, own)) = self.globals.keep_for_library(name)
            {
                self.vm.sync_globals(&self.globals.names);
                self.vm.keep_for_library(kept, own);
            }
        }
        let (proto, ends_with_value) = compile_script(program, &mut self.globals, promote)
            .map_err(|error| error.found_by(Stage::Compile))?;
        self.vm.sync_globals(&self.globals.names);
        let value = self.vm.run(Rc::new(proto)).map_err(|error| {
            if error.message == crate::task::YIELDED && crate::interrupt::asked() {
                return self.vm.abandon(crate::interrupt::STOPPED);
            }
            error
        })?;
        Ok(ends_with_value.then_some(value))
    }

    #[must_use]
    pub fn exports(&self, program: &Block) -> Fields {
        let own: HashSet<&str> = program
            .iter()
            .flat_map(|(_, stmt)| declared(stmt))
            .collect();
        let globals = self.vm.globals.borrow();
        let mut fields: Fields = globals
            .names
            .iter()
            .zip(&globals.values)
            .filter(|(name, _)| own.contains(name.as_str()))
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
