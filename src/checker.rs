mod arguments;
mod files;
mod ranges;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use serde_json::json;

use crate::arguments::name as name_of;
use crate::compiler::Check;
use crate::cost::{Amount, Costs};
use crate::error::{Error, Stage};
use crate::library::{Loaded, broken};
use crate::parser::{
    Arm, ArmBody, Block, EnumDecl, Expr, Import, Name, Op, Pattern, Stmt, StructDecl, Type,
    contract_text, named_type, requirements,
};
use crate::property::{Node, visit_block};
use crate::value::expected;
use arguments::Shape;
pub use files::Files;
use files::{Outline, renamed_variants};

struct Function {
    name: String,
    returns: Option<Type>,
    returned: Vec<Type>,
    used: Vec<(usize, String)>,
}

#[derive(Clone, PartialEq)]
struct Method {
    has_self: bool,
    params: Vec<Type>,
    shape: Shape,
    returns: Type,
}

#[derive(Clone, Default, PartialEq)]
struct StructInfo {
    fields: Vec<(String, Type)>,
    defaults: HashSet<String>,
    methods: HashMap<String, Method>,
}

impl StructInfo {
    fn renamed(&self, name: &impl Fn(&Name) -> Option<Name>) -> Self {
        let fields = self.fields.iter();
        let methods = self.methods.iter().map(|(method, found)| {
            let found = Method {
                has_self: found.has_self,
                params: found.params.iter().map(|ty| ty.renamed(name)).collect(),
                shape: found.shape.clone(),
                returns: found.returns.renamed(name),
            };
            (method.clone(), found)
        });
        StructInfo {
            fields: fields
                .map(|(field, ty)| (field.clone(), ty.renamed(name)))
                .collect(),
            defaults: self.defaults.clone(),
            methods: methods.collect(),
        }
    }
}

#[derive(Clone)]
struct Saved {
    globals: HashMap<String, Type>,
    shapes: Vec<HashMap<String, Shape>>,
    structs: HashMap<Name, StructInfo>,
    enums: HashMap<Name, Vec<(String, Vec<Type>)>>,
}

#[derive(Debug, Clone)]
pub struct Hole {
    line: usize,
    column: Option<(usize, usize)>,
    pub expected: Type,
    pub names: Vec<(String, Type)>,
    pub contracts: Vec<String>,
}

impl Hole {
    fn bound_by(&mut self, contracts: &[String]) {
        for contract in contracts {
            if !self.contracts.contains(contract) {
                self.contracts.push(contract.clone());
            }
        }
    }

    #[must_use]
    pub fn found(&self) -> Error {
        let message = match &self.expected {
            Type::Any => "this can be any type".to_string(),
            expected => format!("this should be {expected}"),
        };
        Error::new(self.line, message)
            .at(self.column)
            .found_by(Stage::Hole)
    }

    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        let mut notes = self.contracts.clone();
        if !self.names.is_empty() {
            let names: Vec<String> = self
                .names
                .iter()
                .map(|(name, ty)| format!("{name}: {ty}"))
                .collect();
            notes.push(format!("in scope: {}", names.join(", ")));
        }
        notes
    }

    #[must_use]
    pub fn report(&self, path: &str, source: &str) -> String {
        let found = self.found();
        if crate::error::json() {
            let mut out = found.to_json(path, source);
            out["expected"] = json!(self.expected.to_string());
            out["names"] = self
                .names
                .iter()
                .map(|(name, ty)| json!({ "name": name, "type": ty.to_string() }))
                .collect();
            out["contracts"] = json!(self.contracts);
            return out.to_string();
        }
        let pad = " ".repeat(self.line.to_string().len());
        let mut out = found.render(path, source);
        for note in self.notes() {
            out.push_str(&format!("\n{pad} = {note}"));
        }
        out
    }
}

pub struct Checker {
    scopes: Vec<HashMap<String, Type>>,
    shapes: Vec<HashMap<String, Shape>>,
    functions: Vec<Function>,
    generics: Vec<Vec<String>>,
    structs: HashMap<Name, StructInfo>,
    enums: HashMap<Name, Vec<(String, Vec<Type>)>>,
    later: HashMap<String, usize>,
    line: usize,
    wanted: Option<Type>,
    given_back: Option<Type>,
    requires: HashMap<String, Vec<String>>,
    uses: HashMap<String, Vec<String>>,
    strict: bool,
    loaded: Loaded,
    pub files: Files,
    outlines: HashMap<String, Result<Rc<Outline>, String>>,
    missing: Vec<(usize, String, Error)>,
    pub library: Block,
    pub names: Vec<(usize, String, Type)>,
    pub owners: HashMap<usize, Type>,
    pub more: Vec<Error>,
    pub holes: Vec<Hole>,
}

impl Default for Checker {
    fn default() -> Self {
        Self::new()
    }
}

impl Checker {
    #[must_use]
    pub fn new() -> Self {
        let globals = HashMap::from([
            ("print".to_string(), Type::Any),
            ("range".to_string(), Type::Any),
            ("assert".to_string(), Type::Any),
            ("spawn".to_string(), Type::Any),
            ("select#".to_string(), Type::Any),
            ("close".to_string(), Type::Any),
            (
                "channel".to_string(),
                Type::Function(Vec::new(), Box::new(Type::Channel)),
            ),
            (
                "send".to_string(),
                Type::Function(vec![Type::Channel, Type::Any], Box::new(Type::None)),
            ),
            (
                "receive".to_string(),
                Type::Function(vec![Type::Channel], Box::new(Type::Any)),
            ),
            (
                "assert_eq".to_string(),
                Type::Function(vec![Type::Any, Type::Any], Box::new(Type::None)),
            ),
            (
                "len".to_string(),
                Type::Function(vec![Type::Any], Box::new(Type::Number)),
            ),
            (
                "push".to_string(),
                Type::Function(vec![Type::Any, Type::Any], Box::new(Type::None)),
            ),
            (
                "keys".to_string(),
                Type::Function(vec![Type::Any], Box::new(Type::List(Box::new(Type::Str)))),
            ),
        ]);
        let mut globals = globals;
        for native in crate::library::natives().skip(crate::value::NATIVES.len()) {
            globals.insert(native.name.to_string(), Type::Any);
        }
        Checker {
            scopes: vec![globals],
            shapes: Vec::new(),
            functions: Vec::new(),
            generics: Vec::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            later: HashMap::new(),
            line: 1,
            wanted: None,
            given_back: None,
            requires: HashMap::new(),
            uses: HashMap::new(),
            strict: false,
            loaded: Loaded::default(),
            files: Files::default(),
            outlines: HashMap::new(),
            missing: Vec::new(),
            library: Block::new(),
            names: Vec::new(),
            owners: HashMap::new(),
            more: Vec::new(),
            holes: Vec::new(),
        }
    }

    #[must_use]
    pub fn beside(files: Files) -> Self {
        Checker {
            files,
            ..Checker::new()
        }
    }

    pub fn check(&mut self, program: &Block) -> Result<(), Error> {
        let library = self.loaded.needed(program);
        self.learn(library);
        let saved = Saved {
            globals: self.scopes[0].clone(),
            shapes: self.shapes.clone(),
            structs: self.structs.clone(),
            enums: self.enums.clone(),
        };
        self.strict = says_what_it_uses(program);
        self.names.clear();
        self.owners.clear();
        self.more.clear();
        self.holes.clear();
        self.outlines.clear();
        self.missing.clear();
        if let Err(error) = self.block(program) {
            self.note(error);
        }
        self.wanted = None;
        self.given_back = None;
        let result = if self.more.is_empty() {
            Ok(())
        } else {
            Err(self.more.remove(0))
        };
        if result.is_err() {
            self.scopes.truncate(1);
            self.scopes[0] = saved.globals;
            self.shapes = saved.shapes;
            self.structs = saved.structs;
            self.enums = saved.enums;
            self.functions.clear();
            self.generics.clear();
        }
        self.later.clear();
        result
    }

    fn owned(&mut self, at: usize, owner: &Type) {
        if at > 0 {
            self.owners.insert(at, owner.clone());
        }
    }

    fn note(&mut self, error: Error) {
        let known = |seen: &Error| seen.line == error.line && seen.message == error.message;
        if !self.more.iter().any(known) {
            self.more.push(error.found_by(Stage::Type));
        }
    }

    fn wanting(&mut self, expr: &Expr, ty: Type) -> Result<Type, Error> {
        self.wanted = Some(ty);
        self.expression(expr)
    }

    fn pair(&mut self, left: &Expr, right: &Expr) -> Result<(Type, Type), Error> {
        if is_hole(left) {
            let right = self.expression(right)?;
            Ok((self.wanting(left, right.clone())?, right))
        } else {
            let left = self.expression(left)?;
            Ok((left.clone(), self.wanting(right, left)?))
        }
    }

    fn hole(&mut self, line: usize, column: Option<(usize, usize)>, expected: Type) {
        let same = |hole: &Hole| (hole.line, hole.column) == (line, column);
        if column.is_some() && self.holes.iter().any(same) {
            return;
        }
        let names = self.fitting(&expected);
        self.holes.push(Hole {
            line,
            column,
            expected,
            names,
            contracts: Vec::new(),
        });
    }

    fn fitting(&self, expected: &Type) -> Vec<(String, Type)> {
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for (depth, scope) in self.scopes.iter().enumerate().rev() {
            let mut names: Vec<_> = scope
                .iter()
                .filter(|(name, _)| !name.contains('#') && seen.insert((*name).clone()))
                .collect();
            names.sort_by_key(|(name, _)| *name);
            for (name, ty) in names {
                if matches!(ty, Type::Alias(own, _) if *own.text == **name) {
                    continue;
                }
                let builtin = depth == 0
                    && matches!(
                        (ty, expected),
                        (Type::Any, _)
                            | (
                                Type::StructDef(_) | Type::EnumDef(_) | Type::Function(..),
                                Type::Any
                            )
                    );
                if !builtin && assignable(ty, expected) {
                    found.push((name.clone(), ty.clone()));
                }
                if let Type::Struct(owner) = ty
                    && *expected != Type::Any
                    && let Some(info) = self.structs.get(owner)
                {
                    found.extend(
                        info.fields
                            .iter()
                            .filter(|(_, ty)| assignable(ty, expected))
                            .map(|(field, ty)| (format!("{name}.{field}"), ty.clone())),
                    );
                }
            }
        }
        found
    }

    fn hold(&mut self, args: &[Expr], callee: &str) {
        let Some(requires) = self.requires.get(callee) else {
            return;
        };
        for arg in args {
            if let Some(at) = hole_at(arg)
                && let Some(hole) = self
                    .holes
                    .iter_mut()
                    .find(|hole| (hole.line, hole.column) == at)
            {
                hole.bound_by(requires);
            }
        }
    }

    fn fail<T>(&self, message: impl Into<String>) -> Result<T, Error> {
        Err(Error::new(self.line, message))
    }

    fn enter(&mut self, scope: HashMap<String, Type>) {
        for (name, ty) in &scope {
            self.names.push((self.line, name.clone(), ty.clone()));
        }
        self.shapes.truncate(self.scopes.len());
        self.scopes.push(scope);
    }

    fn learn(&mut self, mut library: Block) {
        if let Err(error) = self.signatures(&library) {
            broken(error);
        }
        self.library.append(&mut library);
    }

    #[must_use]
    pub fn with_library() -> Self {
        let mut checker = Checker::new();
        let library = checker.loaded.rest();
        checker.learn(library);
        checker
    }

    #[must_use]
    pub fn global(&self, name: &str) -> Option<&Type> {
        self.scopes[0].get(name)
    }

    pub fn globals(&self) -> impl Iterator<Item = (&String, &Type)> {
        self.scopes[0].iter()
    }

    #[must_use]
    pub fn members(&self, ty: &Type) -> Vec<(String, Type)> {
        let method = |method: &Method| {
            Type::Function(method.params.clone(), Box::new(method.returns.clone()))
        };
        let mut found: Vec<(String, Type)> = match ty {
            Type::Struct(name) => self.structs.get(name).map_or(Vec::new(), |info| {
                let methods = info.methods.iter().filter(|(_, m)| m.has_self);
                info.fields
                    .iter()
                    .cloned()
                    .chain(methods.map(|(name, m)| (name.clone(), method(m))))
                    .collect()
            }),
            Type::StructDef(name) => self.structs.get(name).map_or(Vec::new(), |info| {
                let statics = info.methods.iter().filter(|(_, m)| !m.has_self);
                statics.map(|(name, m)| (name.clone(), method(m))).collect()
            }),
            Type::EnumDef(name) => self.enums.get(name).map_or(Vec::new(), |variants| {
                variants
                    .iter()
                    .map(|(variant, fields)| {
                        let ty = if fields.is_empty() {
                            Type::Enum(name.clone())
                        } else {
                            Type::Function(fields.clone(), Box::new(Type::Enum(name.clone())))
                        };
                        (variant.clone(), ty)
                    })
                    .collect()
            }),
            Type::List(_) | Type::Str | Type::Number | Type::Bool => {
                let prefix = match ty {
                    Type::List(_) => "list#",
                    Type::Str => "string#",
                    Type::Number => "number#",
                    _ => "bool#",
                };
                self.scopes[0]
                    .iter()
                    .filter_map(|(name, method)| {
                        let name = name.strip_prefix(prefix)?;
                        match method {
                            Type::Function(params, returns) => Some((
                                name.to_string(),
                                Type::Function(params[1..].to_vec(), returns.clone()),
                            )),
                            _ => None,
                        }
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    }

    fn declare(&mut self, name: &str, ty: Type) {
        self.names.push((self.line, name.to_string(), ty.clone()));
        self.place(name, ty);
    }

    fn variable(&self, name: &str) -> Result<Type, Error> {
        match self.found(name)? {
            Type::Alias(own, _) if *own.text == *name => {
                self.fail(format!("'{name}' is a type, not a value"))
            }
            found => Ok(found),
        }
    }

    fn found(&self, name: &str) -> Result<Type, Error> {
        let local = self.scopes[1..]
            .iter()
            .rev()
            .find_map(|scope| scope.get(name));
        if let Some(ty) = local {
            return Ok(ty.clone());
        }
        match (self.later.get(name), self.functions.is_empty()) {
            (Some(line), true) => self.fail(format!("'{name}' is not defined until line {line}")),
            (Some(_), false) => Ok(self.scopes[0].get(name).cloned().unwrap_or(Type::Any)),
            (None, _) => match self.scopes[0].get(name) {
                Some(ty) => Ok(ty.clone()),
                None => self.fail(format!("'{name}' is not defined")),
            },
        }
    }

    fn resolve(&self, ty: &Type) -> Result<Type, Error> {
        Ok(match ty {
            Type::Named(name) => {
                if self.generics.iter().any(|params| params.contains(name)) {
                    Type::Param(name.clone())
                } else if let Some(found) = self.named(name) {
                    match found {
                        Type::StructDef(name) => Type::Struct(name),
                        Type::EnumDef(name) => Type::Enum(name),
                        other => other,
                    }
                } else if let Some(problem) = self.missing_type(name) {
                    return Err(problem.clone());
                } else {
                    return self.fail(format!("unknown type '{name}'"));
                }
            }
            Type::Alias(name, _)
                if self
                    .generics
                    .iter()
                    .any(|all| all.iter().any(|one| **one == *name.text)) =>
            {
                Type::Param(name.text.to_string())
            }
            Type::Alias(name, inner) => Type::Alias(name.clone(), Box::new(self.resolve(inner)?)),
            Type::List(inner) => Type::List(Box::new(self.resolve(inner)?)),
            Type::Optional(inner) => match self.resolve(inner)? {
                inner if matches!(inner.plain(), Type::Optional(_) | Type::Any | Type::None) => {
                    inner
                }
                inner => Type::Optional(Box::new(inner)),
            },
            Type::Function(params, returns) => Type::Function(
                params
                    .iter()
                    .map(|p| self.resolve(p))
                    .collect::<Result<_, _>>()?,
                Box::new(self.resolve(returns)?),
            ),
            other => other.clone(),
        })
    }

    fn named(&self, name: &str) -> Option<Type> {
        let own = Name::from(name);
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| match scope.get(name) {
                Some(
                    ty @ (Type::StructDef(found) | Type::EnumDef(found) | Type::Alias(found, _)),
                ) if *found.text == *name => Some(ty.clone()),
                _ => None,
            })
            .or_else(|| {
                let is_struct = self.structs.contains_key(&own);
                is_struct.then(|| Type::StructDef(own.clone()))
            })
            .or_else(|| self.enums.contains_key(&own).then_some(Type::EnumDef(own)))
    }

    #[must_use]
    pub fn import_of(&self, error: &Error) -> Option<usize> {
        let same = |other: &Error| other.file == error.file && other.line == error.line;
        let mut missing = self.missing.iter();
        let (line, ..) = missing.find(|(_, _, other)| same(other))?;
        Some(*line)
    }

    fn missing_type(&self, name: &str) -> Option<&Error> {
        let mut missing = self.missing.iter().rev();
        let (_, _, problem) = missing.find(|(_, missing, _)| missing == name)?;
        Some(problem)
    }

    fn imported(&mut self, path: &str, name: &str) -> Result<Option<Type>, Error> {
        if !self.outlines.contains_key(path) {
            let outline = self.files.outline(path);
            if let Ok(outline) = &outline {
                self.adopt(outline);
            }
            self.outlines.insert(path.to_string(), outline);
        }
        let found = match &self.outlines[path] {
            Ok(outline) => outline.ty(path, name),
            Err(message) => Err(Error::new(0, message.clone())),
        };
        match found {
            Ok(ty) => Ok(ty.map(|ty| ty.renamed(&|name| Some(self.at_home(name))))),
            Err(mut error) => {
                if error.line == 0 {
                    error.line = self.line;
                }
                Err(error)
            }
        }
    }

    fn at_home(&self, name: &Name) -> Name {
        match &name.home {
            Some(home) if self.files.home.as_ref() == Some(home) => Name::from(&*name.text),
            _ => name.clone(),
        }
    }

    fn adopt(&mut self, outline: &Outline) {
        let other: HashSet<&Name> = outline
            .structs
            .iter()
            .filter(|(name, info)| {
                name.home.is_none() && self.structs.get(name).is_some_and(|own| own != *info)
            })
            .map(|(name, _)| name)
            .collect();
        let here = |name: &Name| (!other.contains(name)).then(|| self.at_home(name));
        let structs: Vec<_> = outline
            .structs
            .iter()
            .map(|(name, info)| (self.at_home(name), info.renamed(&here)))
            .collect();
        let enums: Vec<_> = outline
            .enums
            .iter()
            .map(|(name, variants)| (self.at_home(name), renamed_variants(variants, &here)))
            .collect();
        for (name, info) in structs {
            self.structs.entry(name).or_insert(info);
        }
        for (name, variants) in enums {
            self.enums.entry(name).or_insert(variants);
        }
    }

    fn import(&mut self, path: &str, names: &[String], bound: &[&str]) {
        for name in names {
            let found = if bound.iter().filter(|other| *other == name).count() > 1 {
                Err(Error::new(
                    self.line,
                    format!("unknown type '{name}', since this file gives the name twice"),
                ))
            } else {
                self.imported(path, name)
            };
            match found {
                Ok(Some(ty)) => self.place(name, ty),
                Ok(None) => {}
                Err(error) => self.missing.push((self.line, name.clone(), error)),
            }
        }
    }

    fn place(&mut self, name: &str, ty: Type) {
        if let Some(shapes) = self.shapes.get_mut(self.scopes.len() - 1) {
            shapes.remove(name);
        }
        self.scopes
            .last_mut()
            .expect("there is always a scope")
            .insert(name.to_string(), ty);
    }

    fn erase(&self, ty: &Type) -> Type {
        match ty {
            Type::Param(name) if !self.generics.iter().any(|params| params.contains(name)) => {
                Type::Any
            }
            Type::List(inner) => Type::List(Box::new(self.erase(inner))),
            Type::Optional(inner) => Type::Optional(Box::new(self.erase(inner))),
            Type::Function(params, returns) => Type::Function(
                params.iter().map(|p| self.erase(p)).collect(),
                Box::new(self.erase(returns)),
            ),
            other => other.clone(),
        }
    }

    fn resolve_option(&self, ty: &Option<Type>) -> Result<Option<Type>, Error> {
        ty.as_ref().map(|ty| self.resolve(ty)).transpose()
    }

    fn scoped(&mut self, block: &Block) -> Result<(), Error> {
        self.shapes.truncate(self.scopes.len());
        self.scopes.push(HashMap::new());
        let result = self.block(block);
        self.scopes.pop();
        result
    }

    fn types(&mut self, block: &Block) -> Result<(), Error> {
        for (line, stmt) in block {
            self.line = *line;
            match stmt {
                Stmt::Struct(decl) => {
                    let name = Name::from(&*decl.name);
                    self.place(&decl.name, Type::StructDef(name.clone()));
                    self.structs.insert(name, StructInfo::default());
                }
                Stmt::Enum(decl) => {
                    let name = Name::from(&*decl.name);
                    self.place(&decl.name, Type::EnumDef(name.clone()));
                    self.enums.insert(name, Vec::new());
                }
                _ => {}
            }
        }
        let bound: Vec<&str> = block.iter().flat_map(|(_, stmt)| declared(stmt)).collect();
        for (line, stmt) in block {
            self.line = *line;
            if let Stmt::Import(path, Import::Names(names)) = stmt {
                self.import(path, names, &bound);
            }
        }
        for (line, stmt) in block {
            self.line = *line;
            self.name_type(stmt)?;
        }
        for (line, stmt) in block {
            self.line = *line;
            match stmt {
                Stmt::Struct(decl) => self.register_struct(decl)?,
                Stmt::Enum(decl) => self.register_enum(decl)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn name_type(&mut self, stmt: &Stmt) -> Result<bool, Error> {
        let Some((name, ty)) = named_type(stmt) else {
            return Ok(false);
        };
        let ty = Type::Alias(name.clone(), Box::new(self.resolve(ty)?));
        self.declare(&name.text, ty);
        Ok(true)
    }

    fn signatures(&mut self, library: &Block) -> Result<(), Error> {
        self.types(library)?;
        library
            .iter()
            .try_for_each(|(_, stmt)| self.predeclare(stmt))
    }

    fn block(&mut self, block: &Block) -> Result<(), Error> {
        let top = self.scopes.len() == 1;
        if top {
            for (line, stmt) in block.iter().rev() {
                for name in declared(stmt) {
                    if !self.scopes[0].contains_key(name) {
                        self.later.insert(name.to_string(), *line);
                    }
                }
            }
        }
        let before = imports(block)
            .filter(|_| !top)
            .map(|name| {
                (
                    name,
                    self.scopes
                        .last()
                        .and_then(|scope| scope.get(name).cloned()),
                )
            })
            .collect::<Vec<_>>();
        self.types(block)?;
        for (name, ty) in before {
            match ty {
                Some(ty) => self.place(name, ty),
                None => {
                    self.scopes.last_mut().map(|scope| scope.remove(name));
                }
            }
        }
        if top {
            for (line, stmt) in block {
                self.line = *line;
                if let Err(error) = self.predeclare(stmt) {
                    self.note(error);
                    self.recover(stmt);
                }
            }
        }
        for (line, stmt) in block {
            self.line = *line;
            if top {
                for name in declared(stmt) {
                    self.later.remove(name);
                }
            }
            self.wanted = None;
            if let Err(error) = self.statement(stmt) {
                self.note(error);
                self.recover(stmt);
            }
        }
        Ok(())
    }

    fn recover(&mut self, stmt: &Stmt) {
        if let Stmt::Let(name, annotation, value) = stmt {
            let declared = self
                .scopes
                .last()
                .is_some_and(|scope| scope.contains_key(name));
            if declared && matches!(value, Expr::Function { .. }) {
                return;
            }
            let ty = annotation.as_ref().and_then(|ty| self.resolve(ty).ok());
            self.declare(name, ty.unwrap_or(Type::Any));
        }
    }

    fn signature(
        &self,
        param_types: &[Option<Type>],
        returns: &Option<Type>,
    ) -> Result<Type, Error> {
        let params = param_types
            .iter()
            .map(|ty| Ok(self.resolve_option(ty)?.unwrap_or(Type::Any)))
            .collect::<Result<Vec<_>, Error>>()?;
        let returns = self.resolve_option(returns)?.unwrap_or(Type::Any);
        Ok(Type::Function(params, Box::new(returns)))
    }

    fn register_struct(&mut self, decl: &StructDecl) -> Result<(), Error> {
        let mut info = StructInfo::default();
        for (field, ty) in &decl.fields {
            info.fields.push((field.clone(), self.resolve(ty)?));
        }
        info.defaults = decl
            .defaults
            .iter()
            .map(|(field, _)| field.clone())
            .collect();
        for (method, function) in &decl.methods {
            let Expr::Function {
                type_params,
                params,
                param_types,
                defaults,
                returns,
                uses,
                body,
                ..
            } = function
            else {
                continue;
            };
            self.uses.insert(
                format!("{}.{method}", decl.name),
                uses.clone().unwrap_or_default(),
            );
            self.requires
                .insert(format!("{}.{method}", decl.name), requirements(body));
            if info.fields.iter().any(|(field, _)| field == method) {
                return self.fail(format!(
                    "{} has both a field and a method called '{method}'",
                    decl.name
                ));
            }
            let has_self = params.first().is_some_and(|p| p == "self");
            self.generics.push(type_params.clone());
            let signature = self.signature(&param_types[usize::from(has_self)..], returns);
            let own = usize::from(has_self);
            let shape = Shape::of(&params[own..], &defaults[own..]);
            self.generics.pop();
            let Type::Function(params, returns) = signature? else {
                continue;
            };
            info.methods.insert(
                method.clone(),
                Method {
                    has_self,
                    params,
                    shape,
                    returns: *returns,
                },
            );
        }
        self.structs.insert(Name::from(&*decl.name), info);
        self.declare(&decl.name, Type::StructDef(Name::from(&*decl.name)));
        Ok(())
    }

    fn register_enum(&mut self, decl: &EnumDecl) -> Result<(), Error> {
        let mut variants = Vec::new();
        for (variant, payload) in &decl.variants {
            let payload = payload
                .iter()
                .map(|ty| self.resolve(ty))
                .collect::<Result<Vec<_>, _>>()?;
            variants.push((variant.clone(), payload));
        }
        self.enums.insert(Name::from(&*decl.name), variants);
        self.declare(&decl.name, Type::EnumDef(Name::from(&*decl.name)));
        Ok(())
    }

    fn predeclare(&mut self, stmt: &Stmt) -> Result<(), Error> {
        if let Stmt::Let(
            name,
            None,
            Expr::Function {
                type_params,
                param_types,
                returns,
                uses,
                body,
                ..
            },
        ) = stmt
        {
            if self.scopes.len() == 1 {
                self.requires.insert(name.clone(), requirements(body));
                self.uses
                    .insert(name.clone(), uses.clone().unwrap_or_default());
            }
            self.generics.push(type_params.clone());
            let signature = self.signature(param_types, returns);
            self.generics.pop();
            self.declare(name, signature?);
            if let Stmt::Let(_, _, function) = stmt {
                self.describe(name, function);
            }
        }
        Ok(())
    }

    fn statement(&mut self, stmt: &Stmt) -> Result<(), Error> {
        if self.name_type(stmt)? {
            return Ok(());
        }
        match stmt {
            Stmt::Let(name, None, function @ Expr::Function { .. }) if self.scopes.len() > 1 => {
                self.given_back = None;
                self.predeclare(stmt)?;
                let actual = self.expression(function)?;
                self.declare(name, widen(actual));
                self.describe(name, function);
            }
            Stmt::Let(name, annotation, expr) => {
                self.wanted = match annotation {
                    Some(ty) => self.resolve(ty).ok(),
                    None => self.given_back.take(),
                };
                let actual = self.expression(expr)?;
                let ty = match annotation {
                    Some(expected) => {
                        let expected = self.resolve(expected)?;
                        self.expect(&actual, &expected, || {
                            format!("'{name}' should be {expected}, got {actual}")
                        })?;
                        expected
                    }
                    None => widen(actual),
                };
                self.declare(name, ty);
                if annotation.is_none() {
                    self.describe(name, expr);
                }
            }
            Stmt::Assign(name, expr) => {
                let expected = match self.variable(name) {
                    Err(_) if !self.later.contains_key(name) && self.found(name).is_err() => {
                        return self.fail(format!(
                            "'{name}' is not defined, use 'let {name} = ...' first"
                        ));
                    }
                    found => found?,
                };
                let actual = self.wanting(expr, expected.clone())?;
                self.expect(&actual, &expected, || {
                    format!("'{name}' should be {expected}, got {actual}")
                })?;
            }
            Stmt::SetIndex(target, index, value) => {
                let target = self.expression(target)?;
                self.wanting(index, index_type(&target))?;
                self.wanted = match &target {
                    Type::List(item) => Some((**item).clone()),
                    _ => None,
                };
                let value = self.expression(value)?;
                if let Type::List(item) = &target {
                    self.expect(&value, item, || format!("cannot put {value} into {target}"))?;
                }
            }
            Stmt::SetField(target, field, value, at) => {
                let target = self.expression(target)?;
                self.owned(*at, &target);
                self.wanted = match &target {
                    Type::Struct(name) => self.field_type(name, field),
                    _ => None,
                };
                let value = self.expression(value)?;
                if let Type::Struct(name) = &target {
                    let info = self.structs.get(name).cloned().unwrap_or_default();
                    match info.fields.iter().find(|(f, _)| f == field) {
                        Some((_, expected)) => {
                            self.expect(&value, expected, || {
                                format!("'{name}.{field}' should be {expected}, got {value}")
                            })?;
                        }
                        None => return self.fail(format!("{name} has no field '{field}'")),
                    }
                }
            }
            Stmt::If(condition, then_block, else_block) => {
                let check = crate::parser::clause(else_block.as_ref()).unwrap_or(Check::If);
                self.condition(condition, check.label())?;
                if gives_back(then_block) {
                    self.given_back = self.functions.last().and_then(|f| f.returns.clone());
                }
                self.scoped(then_block)?;
                self.given_back = None;
                if let Some(else_block) = else_block {
                    self.scoped(else_block)?;
                }
            }
            Stmt::While(condition, body) => {
                self.condition(condition, "while")?;
                self.scoped(body)?;
            }
            Stmt::For(name, iterable, body) => {
                let item = match self.wanting(iterable, Type::List(Box::new(Type::Any)))? {
                    Type::List(item) => *item,
                    Type::Any | Type::Param(_) => Type::Any,
                    Type::Str => Type::Str,
                    Type::Record => {
                        return self.fail("for needs a list or a string, got record, try 'for key in keys(record)'");
                    }
                    other => {
                        return self.fail(format!("for needs a list or a string, got {other}"));
                    }
                };
                self.enter(HashMap::from([(name.clone(), item)]));
                let result = self.block(body);
                self.scopes.pop();
                result?;
            }
            Stmt::Return(expr) => {
                self.wanted = self.functions.last().and_then(|f| f.returns.clone());
                let actual = match expr {
                    Some(expr) => self.expression(expr)?,
                    None => Type::None,
                };
                if let Some(function) = self.functions.last_mut() {
                    function.returned.push(actual.clone());
                }
                if let Some(function) = self.functions.last()
                    && let Some(expected) = &function.returns
                {
                    let name = function.name.clone();
                    let expected = expected.clone();
                    self.expect(&actual, &expected, || {
                        format!("'{name}' should return {expected}, got {actual}")
                    })?;
                }
            }
            Stmt::Import(_, Import::Module(name)) => self.declare(name, Type::Record),
            Stmt::Import(path, Import::Names(names)) => {
                for name in names {
                    let line = self.line;
                    let known =
                        |(at, missing, _): &(usize, String, Error)| *at == line && missing == name;
                    let ty = if self.missing.iter().any(known) {
                        None
                    } else {
                        self.imported(path, name).ok().flatten()
                    };
                    self.declare(name, ty.unwrap_or(Type::Any));
                }
            }
            Stmt::Struct(decl) => {
                let name = Name::from(&*decl.name);
                let self_type = Type::Struct(name.clone());
                self.field_defaults(decl)?;
                for (method, function) in &decl.methods {
                    if let Expr::Function {
                        type_params,
                        params,
                        param_types,
                        returns,
                        uses,
                        costs,
                        body,
                        ..
                    } = function
                    {
                        let label = format!("{}.{method}", decl.name);
                        self.defaults(function)?;
                        let checked = self.function(
                            &label,
                            type_params,
                            params,
                            param_types,
                            returns,
                            Some(uses.as_deref().unwrap_or_default()),
                            body,
                            Some(&self_type),
                        )?;
                        self.costs(costs.as_deref(), params, &checked)?;
                        if let Type::Function(_, inferred) = checked
                            && let Some(found) = self
                                .structs
                                .get_mut(&name)
                                .and_then(|info| info.methods.get_mut(method))
                        {
                            found.returns = *inferred;
                        }
                    }
                }
            }
            Stmt::Test(title, _, body) => {
                self.function(title, &[], &[], &[], &None, None, body, None)?;
            }
            Stmt::Enum(_) | Stmt::Break | Stmt::Continue => {}
            Stmt::Expr(expr) => {
                self.expression(expr)?;
            }
        }
        Ok(())
    }

    fn expect(
        &self,
        actual: &Type,
        expected: &Type,
        message: impl Fn() -> String,
    ) -> Result<(), Error> {
        if assignable(actual, expected) {
            return Ok(());
        }
        let mut message = message();
        if let Type::Optional(inner) = actual
            && assignable(inner, expected)
        {
            message.push_str(" (it might be none, use ?? to give a fallback)");
        }
        message.push_str(&self.apart(actual, expected));
        self.fail(message)
    }

    fn apart(&self, left: &Type, right: &Type) -> String {
        if left == right || left.to_string() != right.to_string() {
            return String::new();
        }
        let place = |home: Option<&PathBuf>| match home.or(self.files.home.as_deref()) {
            Some(home) => crate::names::shown(home),
            None => "this file".to_string(),
        };
        let (left, right) = (homes(left), homes(right));
        let pair = left.into_iter().zip(right).find(|(a, b)| a != b);
        pair.map_or(String::new(), |(left, right)| {
            format!(
                " (one is from {}, the other from {})",
                place(left),
                place(right)
            )
        })
    }

    fn condition(&mut self, condition: &Expr, what: &str) -> Result<(), Error> {
        match self.wanting(condition, Type::Bool)? {
            Type::Bool | Type::Any | Type::Param(_) => Ok(()),
            other => self.fail(format!("{what} needs true or false, got {other}")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn function(
        &mut self,
        label: &str,
        type_params: &[String],
        params: &[String],
        param_types: &[Option<Type>],
        returns: &Option<Type>,
        uses: Option<&[String]>,
        body: &Block,
        self_type: Option<&Type>,
    ) -> Result<Type, Error> {
        self.generics.push(type_params.to_vec());
        let result =
            self.function_inner(label, params, param_types, returns, uses, body, self_type);
        self.generics.pop();
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn function_inner(
        &mut self,
        label: &str,
        params: &[String],
        param_types: &[Option<Type>],
        returns: &Option<Type>,
        uses: Option<&[String]>,
        body: &Block,
        self_type: Option<&Type>,
    ) -> Result<Type, Error> {
        let mut scope = HashMap::new();
        let mut signature = Vec::new();
        for (index, (param, ty)) in params.iter().zip(param_types).enumerate() {
            let ty = match (index, param.as_str(), self_type, ty) {
                (0, "self", Some(self_type), None) => self_type.clone(),
                _ => self.resolve_option(ty)?.unwrap_or(Type::Any),
            };
            scope.insert(param.clone(), ty.clone());
            signature.push(ty);
        }
        let returns = self.resolve_option(returns)?;

        let earlier = self.holes.len();
        self.enter(scope);
        self.functions.push(Function {
            name: label.to_string(),
            returns: returns.clone(),
            returned: Vec::new(),
            used: Vec::new(),
        });
        let result = self.block(body);
        let (returned, used) = self
            .functions
            .pop()
            .map(|f| (f.returned, f.used))
            .unwrap_or_default();
        self.account(label, uses, used);
        self.scopes.pop();
        result?;
        if self.holes.len() > earlier {
            let contracts = contracts(body);
            for hole in &mut self.holes[earlier..] {
                hole.bound_by(&contracts);
            }
        }

        if let Some(expected) = &returns
            && !matches!(expected.plain(), Type::Any | Type::None | Type::Optional(_))
            && !always_returns(body)
        {
            return self.fail(format!(
                "'{label}' should return {expected}, but can reach the end without returning"
            ));
        }
        let inferred = match returned.split_first() {
            Some((first, rest)) if always_returns(body) && rest.iter().all(|ty| ty == first) => {
                widen(first.clone())
            }
            _ => Type::Any,
        };
        Ok(Type::Function(
            signature,
            Box::new(returns.unwrap_or(inferred)),
        ))
    }

    fn costs(
        &mut self,
        costs: Option<&Costs>,
        params: &[String],
        function: &Type,
    ) -> Result<(), Error> {
        let (Some(costs), Type::Function(types, _)) = (costs, function) else {
            return Ok(());
        };
        let outer = std::mem::replace(&mut self.line, costs.line);
        let mut places = Vec::new();
        costs.amount.visit(&mut |amount| match amount {
            Amount::Value(place) => places.push((place, false)),
            Amount::Length(place) => places.push((place, true)),
            _ => {}
        });
        for (place, length) in places {
            let mut parts = place.split('.');
            let first = parts.next().unwrap_or_default();
            let mut ty = params
                .iter()
                .position(|param| param == first)
                .map_or(Type::Any, |at| types[at].clone());
            for part in parts {
                ty = self.field(&ty, part)?;
            }
            match (&ty, length) {
                (Type::Any, _)
                | (Type::Number, false)
                | (Type::List(_) | Type::Str | Type::Bytes, true) => {}
                (_, false) => return self.fail(format!("costs needs a number, got {ty}")),
                (_, true) => {
                    return self.fail(format!("costs needs a list or a string in len, got {ty}"));
                }
            }
        }
        self.line = outer;
        Ok(())
    }

    fn mark(&mut self, name: &str) {
        let line = self.line;
        if let Some(function) = self.functions.last_mut()
            && self.uses.get(name).is_some_and(|uses| !uses.is_empty())
        {
            function.used.push((line, name.to_string()));
        }
    }

    fn mark_global(&mut self, name: &str) {
        if self.scopes[1..]
            .iter()
            .all(|scope| !scope.contains_key(name))
        {
            self.mark(name);
        }
    }

    fn account(&mut self, label: &str, uses: Option<&[String]>, used: Vec<(usize, String)>) {
        if !self.strict {
            return;
        }
        if let Some(uses) = uses {
            let mut says = uses.to_vec();
            for (line, name) in &used {
                let uses = self.uses.get(name).cloned().unwrap_or_default();
                let missing = uses.iter().any(|effect| !says.contains(effect));
                for effect in &uses {
                    if !says.contains(effect) {
                        says.push(effect.clone());
                    }
                }
                if missing {
                    self.note(Error::new(
                        *line,
                        format!(
                            "'{name}' uses {}, so the signature of {label} should say 'uses {}'",
                            uses.join(", "),
                            says.join(", ")
                        ),
                    ));
                }
            }
        }
        if let Some(outer) = self.functions.last_mut() {
            outer.used.extend(used);
        }
    }

    fn expression(&mut self, expr: &Expr) -> Result<Type, Error> {
        let wanted = self.wanted.take().map(plainly);
        match expr {
            Expr::Index(..) | Expr::Field(..) | Expr::OptionalField(..) => self.member(expr),
            Expr::Negate(_) | Expr::Not(_) | Expr::Binary(..) => self.operation(expr, wanted),
            Expr::Call(callee, args) => self.call(callee, args),
            _ => self.other(expr, wanted),
        }
        .map(plainly)
    }

    #[inline(never)]
    fn member(&mut self, expr: &Expr) -> Result<Type, Error> {
        Ok(match expr {
            Expr::Index(target, index) => {
                let target = self.expression(target)?;
                let index = self.wanting(index, index_type(&target))?;
                let index_ok = matches!(index, Type::Number | Type::Any | Type::Param(_));
                match &target {
                    Type::List(item) if index_ok => (**item).clone(),
                    Type::Str if index_ok => Type::Str,
                    Type::Bytes if index_ok => Type::Number,
                    Type::List(_) | Type::Str | Type::Bytes => {
                        return self.fail(format!("index must be a number, got {index}"));
                    }
                    Type::Record if index == Type::Number => {
                        return self.fail("record fields are named with strings, got number");
                    }
                    Type::Record | Type::Any | Type::Param(_) => Type::Any,
                    Type::Optional(_) => {
                        return self.fail("cannot index into a value that might be none");
                    }
                    other => return self.fail(format!("cannot index into {other}")),
                }
            }
            Expr::Field(target, name, at) => {
                let target = self.expression(target)?;
                self.owned(*at, &target);
                let found = self.field(&target, name)?;
                if let Type::StructDef(owner) = &target
                    && owner.home.is_none()
                {
                    self.mark(&format!("{owner}.{name}"));
                }
                self.erase(&found)
            }
            Expr::OptionalField(target, name, at) => {
                let target = self.expression(target)?;
                self.owned(*at, strip(&target));
                match target {
                    Type::None | Type::Any | Type::Param(_) => Type::Any,
                    Type::Optional(inner) => match self.field(&inner, name)? {
                        Type::Optional(inner) => Type::Optional(inner),
                        Type::Any => Type::Any,
                        other => Type::Optional(Box::new(other)),
                    },
                    other => match self.field(&other, name)? {
                        Type::Any => Type::Any,
                        found => self.erase(&found),
                    },
                }
            }
            _ => unreachable!("handled in expression"),
        })
    }

    #[inline(never)]
    fn operation(&mut self, expr: &Expr, wanted: Option<Type>) -> Result<Type, Error> {
        Ok(match expr {
            Expr::Negate(inner) => match self.wanting(inner, Type::Number)? {
                Type::Number | Type::Any | Type::Param(_) => Type::Number,
                other => return self.fail(expected("'-'", "a number", &other.to_string())),
            },
            Expr::Not(inner) => match self.wanting(inner, Type::Bool)? {
                Type::Bool | Type::Any | Type::Param(_) => Type::Bool,
                other => return self.fail(format!("'!' needs true or false, got {other}")),
            },
            Expr::Binary(left, op @ (Op::And | Op::Or), right) => {
                let symbol = if matches!(op, Op::And) {
                    "'&&'"
                } else {
                    "'||'"
                };
                for side in [left, right] {
                    match self.wanting(side, Type::Bool)? {
                        Type::Bool | Type::Any | Type::Param(_) => {}
                        other => {
                            return self.fail(format!("{symbol} needs true or false, got {other}"));
                        }
                    }
                }
                Type::Bool
            }
            Expr::Binary(left, Op::Coalesce, right) => {
                let left = self.expression(left)?;
                self.wanted = match &left {
                    Type::Optional(inner) => Some((**inner).clone()),
                    _ => wanted,
                };
                let right = self.expression(right)?;
                match left {
                    Type::Optional(inner) if assignable(&right, &inner) => *inner,
                    Type::None => right,
                    Type::Any | Type::Optional(_) => Type::Any,
                    other => other,
                }
            }
            Expr::Binary(left, op, right) => {
                let (left, right) = match op {
                    Op::Add | Op::Equal | Op::NotEqual => self.pair(left, right)?,
                    _ => (
                        self.wanting(left, Type::Number)?,
                        self.wanting(right, Type::Number)?,
                    ),
                };
                self.binary(*op, &loosen(left), &loosen(right))?
            }
            _ => unreachable!("handled in expression"),
        })
    }

    #[inline(never)]
    fn other(&mut self, expr: &Expr, wanted: Option<Type>) -> Result<Type, Error> {
        Ok(match expr {
            Expr::Hole(line, column) => {
                self.hole(*line, *column, wanted.unwrap_or(Type::Any));
                Type::Any
            }
            Expr::Number(_) => Type::Number,
            Expr::Bool(_) => Type::Bool,
            Expr::Str(_) => Type::Str,
            Expr::None => Type::None,
            Expr::Template(parts) => {
                for part in parts {
                    self.expression(part)?;
                }
                Type::Str
            }
            Expr::List(items) => {
                let mut element: Option<Type> = None;
                let inner = match wanted {
                    Some(Type::List(inner)) if *inner != Type::Any => Some(*inner),
                    _ => None,
                };
                for item in items {
                    self.wanted = inner.clone().or_else(|| element.clone());
                    let ty = self.expression(item)?;
                    if is_hole(item) {
                        continue;
                    }
                    element = match element {
                        None => Some(ty),
                        Some(seen) if seen == ty => Some(seen),
                        Some(_) => Some(Type::Any),
                    };
                }
                Type::List(Box::new(widen(element.unwrap_or(Type::Any))))
            }
            Expr::Record(fields) => {
                for (_, value) in fields {
                    self.expression(value)?;
                }
                Type::Record
            }
            Expr::Variable(name) => {
                let ty = self.variable(name)?;
                self.mark_global(name);
                self.erase(&ty)
            }
            Expr::Named(_, value) => {
                self.wanted = wanted;
                self.expression(value)?
            }
            Expr::Line(line, inner) => {
                let outer = std::mem::replace(&mut self.line, *line);
                self.wanted = wanted;
                let ty = self.expression(inner)?;
                self.line = outer;
                ty
            }
            Expr::Function {
                name,
                type_params,
                params,
                param_types,
                returns,
                uses,
                costs,
                body,
                ..
            } => {
                self.defaults(expr)?;
                let label = if name.is_empty() {
                    "this function"
                } else {
                    name.as_str()
                };
                let checked = !name.is_empty() && self.functions.is_empty();
                let uses = uses.as_deref().or(checked.then_some(&[]));
                let function = self.function(
                    label,
                    type_params,
                    params,
                    param_types,
                    returns,
                    uses,
                    body,
                    None,
                )?;
                self.costs(costs.as_deref(), params, &function)?;
                function
            }
            Expr::StructLit(name, fields) => self.struct_literal(name, fields)?,
            Expr::Match(scrutinee, arms) => self.match_expr(scrutinee, arms, wanted.as_ref())?,
            _ => unreachable!("handled in expression"),
        })
    }

    fn field(&self, target: &Type, name: &str) -> Result<Type, Error> {
        Ok(match target {
            Type::Record | Type::Any | Type::Param(_) => Type::Any,
            Type::Struct(owner) => {
                let info = self.structs.get(owner).cloned().unwrap_or_default();
                if let Some((_, ty)) = info.fields.iter().find(|(field, _)| field == name) {
                    ty.clone()
                } else if info.methods.contains_key(name) {
                    return self.fail(format!(
                        "'{name}' is a method of {owner}, call it like value.{name}(...)"
                    ));
                } else {
                    return self.fail(format!("{owner} has no field '{name}'"));
                }
            }
            Type::StructDef(owner) => {
                let info = self.structs.get(owner).cloned().unwrap_or_default();
                match info.methods.get(name) {
                    Some(method) if !method.has_self => {
                        Type::Function(method.params.clone(), Box::new(method.returns.clone()))
                    }
                    Some(_) => {
                        return self.fail(format!(
                            "{owner}.{name} needs a {owner}, call it on a value instead"
                        ));
                    }
                    None => return self.fail(format!("{owner} has no method '{name}'")),
                }
            }
            Type::EnumDef(owner) => match self.variant(owner, name)? {
                payload if payload.is_empty() => Type::Enum(owner.clone()),
                payload => {
                    return self.fail(format!(
                        "{owner}.{name} holds {} value{}, write {owner}.{name}(...)",
                        payload.len(),
                        if payload.len() == 1 { "" } else { "s" }
                    ));
                }
            },
            Type::None => {
                return self.fail(format!(
                    "cannot read field '{name}' of none, use '?.{name}' if it might be none"
                ));
            }
            Type::Optional(_) => {
                return self.fail(format!(
                    "cannot read field '{name}' of a value that might be none, use '?.{name}'"
                ));
            }
            other => return self.fail(format!("cannot read field '{name}' of {other}")),
        })
    }

    fn field_type(&self, owner: &Name, name: &str) -> Option<Type> {
        let info = self.structs.get(owner)?;
        let (_, ty) = info.fields.iter().find(|(field, _)| field == name)?;
        Some(ty.clone())
    }

    fn variant(&self, owner: &Name, name: &str) -> Result<Vec<Type>, Error> {
        match self
            .enums
            .get(owner)
            .and_then(|variants| variants.iter().find(|(variant, _)| variant == name))
        {
            Some((_, payload)) => Ok(payload.clone()),
            None => self.fail(format!("{owner} has no variant '{name}'")),
        }
    }

    #[inline(never)]
    fn call(&mut self, callee: &Expr, args: &[Expr]) -> Result<Type, Error> {
        if let Expr::Field(target, method, at) = callee {
            let target_type = self.expression(target)?;
            self.owned(*at, &target_type);
            let label = label(callee);
            match &target_type {
                Type::Struct(owner) => {
                    let info = self.structs.get(owner).cloned().unwrap_or_default();
                    if let Some(found) = info.methods.get(method) {
                        if !found.has_self {
                            return self.fail(format!(
                                "{owner}.{method} has no 'self', call it as {owner}.{method}(...)"
                            ));
                        }
                        let returned = self.check_args(
                            &label,
                            &found.params,
                            &found.returns,
                            args,
                            Some(&found.shape),
                        )?;
                        if owner.home.is_none() {
                            self.mark(&format!("{owner}.{method}"));
                            self.hold(args, &format!("{owner}.{method}"));
                        }
                        return Ok(returned);
                    }
                    let field = self.field(&target_type, method)?;
                    return self.call_value(&label, field, args, None);
                }
                Type::EnumDef(owner) => {
                    let payload = self.variant(owner, method)?;
                    self.check_args(
                        &format!("{owner}.{method}"),
                        &payload,
                        &Type::None,
                        args,
                        None,
                    )?;
                    return Ok(Type::Enum(owner.clone()));
                }
                Type::List(_)
                | Type::Str
                | Type::Number
                | Type::Bool
                | Type::Bytes
                | Type::Channel => {
                    let kind = match &target_type {
                        Type::List(_) => "list",
                        Type::Str => "string",
                        Type::Number => "number",
                        Type::Bool => "bool",
                        Type::Bytes => "bytes",
                        _ => "channel",
                    };
                    let Some(Type::Function(params, returns)) =
                        self.global(&format!("{kind}#{method}")).cloned()
                    else {
                        return self.fail(format!("{kind} has no method '{method}'"));
                    };
                    let mut bindings = HashMap::new();
                    if let Some(receiver) = params.first()
                        && !unify(receiver, &target_type, &mut bindings)
                    {
                        return self.fail(format!(
                            "{kind}.{method} needs a {receiver}, got {target_type}"
                        ));
                    }
                    let params: Vec<Type> = params[1..]
                        .iter()
                        .map(|param| substitute(param, &bindings))
                        .collect();
                    let returns = substitute(&returns, &bindings);
                    let shape = self.shape(&format!("{kind}#{method}"));
                    let shape = shape.map(Shape::called_on_a_value);
                    return self.check_args(
                        &format!("{kind}.{method}"),
                        &params,
                        &returns,
                        args,
                        shape.as_ref(),
                    );
                }
                _ => {
                    let field = self.field(&target_type, method)?;
                    let shape = match &target_type {
                        Type::StructDef(owner) => self
                            .structs
                            .get(owner)
                            .and_then(|info| info.methods.get(method))
                            .map(|method| method.shape.clone()),
                        _ => None,
                    };
                    let returned = self.call_value(&label, field, args, shape.as_ref())?;
                    if let Type::StructDef(owner) = &target_type
                        && owner.home.is_none()
                    {
                        self.mark(&format!("{owner}.{method}"));
                        self.hold(args, &format!("{owner}.{method}"));
                    }
                    return Ok(returned);
                }
            }
        }

        if let Expr::Variable(name) = callee
            && let Some(found) = self.range_call(name, args)?
        {
            return Ok(found);
        }
        let callee_type = match callee {
            Expr::Variable(name) => {
                self.mark_global(name);
                self.variable(name)?
            }
            _ => self.expression(callee)?,
        };
        let name = label(callee);
        if let Expr::Variable(builtin) = callee
            && matches!(
                builtin.as_str(),
                "range" | "push" | "spawn" | "assert" | "assert_eq"
            )
            && self
                .scopes
                .iter()
                .skip(1)
                .all(|scope| !scope.contains_key(builtin))
        {
            if builtin == "spawn" {
                let Some((function, rest)) = args.split_first() else {
                    return self.fail("spawn needs a function to run");
                };
                let name = label(function);
                if let Type::Function(params, returns) = self.expression(function)? {
                    let shape = match function {
                        Expr::Variable(function) => self.shape(function),
                        _ => None,
                    };
                    self.check_args(&name, &params, &returns, rest, shape.as_ref())?;
                } else {
                    for arg in rest {
                        self.expression(arg)?;
                    }
                }
                return Ok(Type::Any);
            }
            if let ("assert_eq", [left, right]) = (builtin.as_str(), args) {
                self.pair(left, right)?;
                return Ok(Type::None);
            }
            if builtin == "assert_eq" {
                return self.call_value(&name, callee_type, args, None);
            }
            let mut arg_types = Vec::new();
            for arg in args {
                self.wanted = match (builtin.as_str(), &arg_types[..]) {
                    ("range", _) => Some(Type::Number),
                    ("assert", []) => Some(Type::Bool),
                    ("push", [Type::List(item)]) => Some((**item).clone()),
                    _ => None,
                };
                arg_types.push(self.expression(arg)?);
            }
            if builtin == "assert" {
                return Ok(Type::Any);
            }
            if builtin == "range" {
                return Ok(Type::List(Box::new(Type::Number)));
            }
            if let [Type::List(item), value] = &arg_types[..] {
                self.expect(value, item, || {
                    format!("argument 2 of 'push' should be {item}, got {value}")
                })
                .map_err(|error| placed(&args[1], error))?;
            }
            if arg_types.len() != 2 {
                return self.fail(format!("push expects 2 arguments, got {}", arg_types.len()));
            }
            return Ok(Type::None);
        }
        let shape = match callee {
            Expr::Variable(name) => self.shape(name),
            _ => None,
        };
        let returned = self.call_value(&name, callee_type, args, shape.as_ref())?;
        if self.scopes[1..]
            .iter()
            .all(|scope| !scope.contains_key(&name))
        {
            self.hold(args, &name);
        }
        Ok(returned)
    }

    fn call_value(
        &mut self,
        name: &str,
        callee: Type,
        args: &[Expr],
        shape: Option<&Shape>,
    ) -> Result<Type, Error> {
        match plainly(callee) {
            Type::Function(params, returns) => {
                self.check_args(name, &params, &returns, args, shape)
            }
            Type::Any | Type::Param(_) => {
                for arg in args {
                    self.expression(arg)?;
                }
                Ok(Type::Any)
            }
            other => self.fail(format!("{other} is not a function")),
        }
    }

    fn check_args(
        &mut self,
        name: &str,
        params: &[Type],
        returns: &Type,
        args: &[Expr],
        shape: Option<&Shape>,
    ) -> Result<Type, Error> {
        let given = args.iter().take_while(|arg| name_of(arg).is_none()).count();
        let mut bindings = HashMap::new();
        for (index, arg) in self.arranged(name, params.len(), args, shape)? {
            let param = &params[index];
            let actual = self.wanting(arg, substitute(param, &bindings))?;
            if !unify(param, &actual, &mut bindings) {
                let expected = substitute(param, &bindings);
                let mut message = match shape {
                    Some(shape) if index >= given => format!(
                        "argument '{}' of '{name}' should be {expected}, got {actual}",
                        shape.params[index]
                    ),
                    _ => format!(
                        "argument {} of '{name}' should be {expected}, got {actual}",
                        index + 1
                    ),
                };
                if let Type::Optional(inner) = &actual
                    && assignable(inner, &expected)
                {
                    message.push_str(" (it might be none, use ?? to give a fallback)");
                }
                message.push_str(&self.apart(&actual, &expected));
                return self.fail(message).map_err(|error| placed(arg, error));
            }
        }
        Ok(substitute(returns, &bindings))
    }

    fn struct_literal(&mut self, name: &str, fields: &[(String, Expr)]) -> Result<Type, Error> {
        let found = match self.variable(name)? {
            Type::StructDef(found) if *found.text == *name => Some(found),
            Type::Any => None,
            _ => Some(Name::from(name)),
        };
        let info = found
            .as_ref()
            .and_then(|found| self.structs.get(found).cloned());
        let (Some(found), Some(info)) = (found, info) else {
            for (_, value) in fields {
                self.expression(value)?;
            }
            return Ok(Type::Any);
        };
        for (field, value) in fields {
            self.wanted = info
                .fields
                .iter()
                .find(|(f, _)| f == field)
                .map(|(_, ty)| ty.clone());
            let actual = self.expression(value)?;
            match info.fields.iter().find(|(f, _)| f == field) {
                Some((_, expected)) => {
                    self.expect(&actual, expected, || {
                        format!("'{name}.{field}' should be {expected}, got {actual}")
                    })
                    .map_err(|error| placed(value, error))?;
                }
                None => {
                    return self
                        .fail(format!("{name} has no field '{field}'"))
                        .map_err(|error| placed(value, error));
                }
            }
        }
        for (field, ty) in &info.fields {
            if !matches!(ty.plain(), Type::Optional(_))
                && !info.defaults.contains(field)
                && !fields.iter().any(|(given, _)| given == field)
            {
                return self.fail(format!("{name} is missing field '{field}'"));
            }
        }
        Ok(Type::Struct(found))
    }

    fn match_expr(
        &mut self,
        scrutinee: &Expr,
        arms: &[Arm],
        wanted: Option<&Type>,
    ) -> Result<Type, Error> {
        let subject = self.expression(scrutinee)?;
        let start_line = self.line;
        let mut result: Option<Type> = None;
        let mut covered: HashSet<String> = HashSet::new();
        let mut catch_all = false;

        for arm in arms {
            self.line = arm.line;
            let mut scope = HashMap::new();
            match &arm.pattern {
                Pattern::Wildcard => catch_all = true,
                Pattern::Bind(name) => {
                    catch_all = true;
                    scope.insert(name.clone(), subject.clone());
                }
                Pattern::Literal(literal) => {
                    let literal_type = self.expression(literal)?;
                    if !comparable(&subject, &literal_type) {
                        return self.fail(format!(
                            "this match is on {subject}, but the pattern is a {literal_type}"
                        ));
                    }
                    if let Expr::Bool(value) = literal {
                        covered.insert(value.to_string());
                    }
                }
                Pattern::Variant {
                    enum_name,
                    variant,
                    bindings,
                    at,
                } => {
                    self.owned(*at, &subject);
                    let named = enum_name
                        .as_deref()
                        .and_then(|name| self.pattern_enum(name));
                    let owner = match (&subject, enum_name) {
                        (Type::Enum(subject_enum), Some(text))
                            if named
                                .as_ref()
                                .map_or(*subject_enum.text != **text, |named| {
                                    named != subject_enum
                                }) =>
                        {
                            let apart = named.map_or(String::new(), |named| {
                                self.apart(&Type::Enum(named), &subject)
                            });
                            return self.fail(format!(
                                "this match is on {subject_enum}, but the pattern is {text}.{variant}{apart}"
                            ));
                        }
                        (Type::Enum(subject_enum), _) => Some(subject_enum.clone()),
                        (Type::Any | Type::Param(_), Some(_)) => named,
                        (Type::Any | Type::Param(_), None) => None,
                        (other, _) => {
                            return self.fail(format!(
                                "this match is on {other}, which has no variants like {variant}"
                            ));
                        }
                    };
                    match owner {
                        Some(owner) => {
                            let payload = self.variant(&owner, variant)?;
                            if payload.len() != bindings.len() {
                                return self.fail(format!(
                                    "{owner}.{variant} holds {} value{}, but the pattern names {}",
                                    payload.len(),
                                    if payload.len() == 1 { "" } else { "s" },
                                    bindings.len()
                                ));
                            }
                            for (binding, ty) in bindings.iter().zip(payload) {
                                scope.insert(binding.clone(), ty);
                            }
                            covered.insert(variant.clone());
                        }
                        None => {
                            for binding in bindings {
                                scope.insert(binding.clone(), Type::Any);
                            }
                        }
                    }
                }
            }

            self.enter(scope);
            self.wanted = wanted.cloned().or_else(|| result.clone());
            let arm_type = match &arm.body {
                ArmBody::Expr(expr) => self.expression(expr),
                ArmBody::Block(block) => self.block(block).map(|()| Type::None),
            };
            self.scopes.pop();
            let arm_type = arm_type?;
            if matches!(&arm.body, ArmBody::Expr(expr) if is_hole(expr)) {
                continue;
            }
            result = Some(match result {
                None => arm_type,
                Some(seen) if seen == arm_type => seen,
                Some(_) => Type::Any,
            });
        }

        self.line = start_line;
        if !catch_all {
            match &subject {
                Type::Enum(owner) => {
                    let missing: Vec<String> = self
                        .enums
                        .get(owner)
                        .map(|variants| {
                            variants
                                .iter()
                                .filter(|(variant, _)| !covered.contains(variant))
                                .map(|(variant, _)| format!("{owner}.{variant}"))
                                .collect()
                        })
                        .unwrap_or_default();
                    if !missing.is_empty() {
                        return self.fail(format!(
                            "match on {owner} is missing {}",
                            missing.join(", ")
                        ));
                    }
                }
                Type::Bool => {
                    if !(covered.contains("true") && covered.contains("false")) {
                        return self.fail("match on bool needs both true and false, or a '_' arm");
                    }
                }
                Type::Any | Type::Param(_) => {}
                other => {
                    return self.fail(format!(
                        "match on {other} needs a '_' arm for the other values"
                    ));
                }
            }
        }
        Ok(match result {
            None if !arms.is_empty() => Type::Any,
            result => result.unwrap_or(Type::None),
        })
    }

    fn pattern_enum(&self, name: &str) -> Option<Name> {
        match (self.named(name), self.variable(name)) {
            (Some(Type::EnumDef(found) | Type::StructDef(found)), _) => Some(found),
            (_, Ok(Type::Any)) => None,
            _ => Some(Name::from(name)),
        }
    }

    fn binary(&self, op: Op, left: &Type, right: &Type) -> Result<Type, Error> {
        use Type::{Any, Bool, Number, Str};
        let symbol = crate::value::symbol(op);
        let mismatch = || match (left, right) {
            (Any, known) | (known, Any) => format!("cannot use '{symbol}' on {known}"),
            _ => format!(
                "cannot use '{symbol}' on {left} and {right}{}",
                self.apart(left, right)
            ),
        };
        Ok(match op {
            Op::Add => match (left, right) {
                (Number, Number) => Number,
                (Str, Str) => Str,
                (Any, _) | (_, Any) => Any,
                (Str, _) | (_, Str) => {
                    return self.fail(format!(
                        "{}, use \"${{...}}\" to put values inside a string",
                        mismatch()
                    ));
                }
                _ => return self.fail(mismatch()),
            },
            Op::Sub | Op::Mul | Op::Div | Op::Rem => match (left, right) {
                (Number | Any, Number | Any) => Number,
                _ => return self.fail(mismatch()),
            },
            Op::Less | Op::LessEqual | Op::Greater | Op::GreaterEqual => match (left, right) {
                (Number | Any, Number | Any) => Bool,
                _ => return self.fail(mismatch()),
            },
            Op::Equal | Op::NotEqual => {
                if comparable(left, right) {
                    Bool
                } else if matches!(
                    (strip(left), strip(right)),
                    (Type::Function(..), Type::Function(..))
                ) {
                    return self.fail(format!("cannot use '{symbol}' on function and function"));
                } else {
                    return self.fail(mismatch());
                }
            }
            Op::And | Op::Or | Op::Coalesce => unreachable!("handled in expression"),
        })
    }
}

fn homes(ty: &Type) -> Vec<Option<&PathBuf>> {
    match ty {
        Type::Struct(name) | Type::StructDef(name) | Type::Enum(name) | Type::EnumDef(name) => {
            vec![name.home.as_deref()]
        }
        Type::List(inner) | Type::Optional(inner) => homes(inner),
        Type::Function(params, returns) => {
            params.iter().chain([&**returns]).flat_map(homes).collect()
        }
        _ => Vec::new(),
    }
}

fn imports(block: &Block) -> impl Iterator<Item = &str> {
    block.iter().flat_map(|(_, stmt)| match stmt {
        Stmt::Import(_, Import::Names(names)) => names.iter().map(String::as_str).collect(),
        _ => Vec::new(),
    })
}

fn hole_at(expr: &Expr) -> Option<(usize, Option<(usize, usize)>)> {
    match expr {
        Expr::Hole(line, column) => Some((*line, *column)),
        Expr::Line(_, inner) | Expr::Named(_, inner) => hole_at(inner),
        _ => None,
    }
}

fn is_hole(expr: &Expr) -> bool {
    hole_at(expr).is_some()
}

fn index_type(target: &Type) -> Type {
    match target {
        Type::List(_) | Type::Str | Type::Bytes => Type::Number,
        Type::Record => Type::Str,
        _ => Type::Any,
    }
}

fn gives_back(block: &Block) -> bool {
    matches!(
        (block.first(), block.last()),
        (
            Some((_, Stmt::Let(kept, None, _))),
            Some((_, Stmt::Return(Some(Expr::Variable(given)))))
        ) if kept == given
    )
}

fn says_what_it_uses(program: &Block) -> bool {
    let mut found = false;
    visit_block(program, &mut |node| {
        found |= matches!(node, Node::Expr(Expr::Function { uses: Some(_), .. }));
        !found
    });
    found
}

fn contracts(body: &Block) -> Vec<String> {
    let mut found = Vec::new();
    visit_block(body, &mut |node| {
        if let Node::Expr(expr) = node
            && let Some(text) = contract_text(expr)
            && !found.contains(&text)
        {
            found.push(text);
        }
        !matches!(node, Node::Expr(Expr::Function { .. }))
    });
    found
}

fn plainly(ty: Type) -> Type {
    match ty {
        Type::Alias(_, inner) => plainly(*inner),
        other => other,
    }
}

fn widen(ty: Type) -> Type {
    match ty {
        Type::None => Type::Any,
        other => other,
    }
}

fn loosen(ty: Type) -> Type {
    match ty {
        Type::Param(_) => Type::Any,
        other => other,
    }
}

fn strip(ty: &Type) -> &Type {
    match ty {
        Type::Optional(inner) => inner,
        other => other,
    }
}

fn comparable(left: &Type, right: &Type) -> bool {
    let loose = |ty: &Type| matches!(ty, Type::Any | Type::None | Type::Param(_));
    if loose(left) || loose(right) {
        return true;
    }
    match (strip(left).plain(), strip(right).plain()) {
        (Type::Function(..), Type::Function(..)) => false,
        (Type::List(_), Type::List(_)) => true,
        (left, right) => left == right,
    }
}

#[must_use]
pub fn assignable(actual: &Type, expected: &Type) -> bool {
    match (actual.plain(), expected.plain()) {
        (Type::Any, _) | (_, Type::Any) => true,
        (Type::None, Type::Optional(_)) => true,
        (Type::Optional(actual), Type::Optional(expected)) => assignable(actual, expected),
        (actual, Type::Optional(expected)) => assignable(actual, expected),
        (Type::List(actual), Type::List(expected)) => {
            assignable(actual, expected) && assignable(expected, actual)
        }
        (Type::Function(actual_params, actual_returns), Type::Function(params, returns)) => {
            actual_params.len() == params.len()
                && actual_params
                    .iter()
                    .zip(params)
                    .all(|(actual, expected)| assignable(expected, actual))
                && assignable(actual_returns, returns)
        }
        (actual, expected) => actual == expected,
    }
}

fn unify(param: &Type, actual: &Type, bindings: &mut HashMap<String, Type>) -> bool {
    match (param.plain(), actual.plain()) {
        (Type::Param(name), actual) => {
            if let Some(bound) = bindings.get(name) {
                let bound = bound.clone();
                assignable(actual, &bound)
            } else {
                bindings.insert(name.clone(), actual.clone());
                true
            }
        }
        (Type::List(param), Type::List(actual)) => unify(param, actual, bindings),
        (Type::Optional(_), Type::None) => true,
        (Type::Optional(param), Type::Optional(actual)) => unify(param, actual, bindings),
        (Type::Optional(param), actual) => unify(param, actual, bindings),
        (Type::Function(params, returns), Type::Function(actual_params, actual_returns)) => {
            params.len() == actual_params.len()
                && params
                    .iter()
                    .zip(actual_params)
                    .all(|(param, actual)| unify(param, actual, bindings))
                && unify(returns, actual_returns, bindings)
        }
        (param, actual) => assignable(actual, param),
    }
}

fn substitute(ty: &Type, bindings: &HashMap<String, Type>) -> Type {
    match ty {
        Type::Param(name) => bindings.get(name).cloned().unwrap_or(Type::Any),
        Type::List(inner) => Type::List(Box::new(substitute(inner, bindings))),
        Type::Optional(inner) => Type::Optional(Box::new(substitute(inner, bindings))),
        Type::Function(params, returns) => Type::Function(
            params.iter().map(|p| substitute(p, bindings)).collect(),
            Box::new(substitute(returns, bindings)),
        ),
        other => other.clone(),
    }
}

fn placed(expr: &Expr, mut error: Error) -> Error {
    if let Expr::Line(line, _) = expr {
        error.line = *line;
    }
    error
}

fn label(callee: &Expr) -> String {
    match callee {
        Expr::Line(_, inner) => label(inner),
        Expr::Variable(name) => name.clone(),
        Expr::Field(target, method, _) => match &**target {
            Expr::Variable(name) => format!("{name}.{method}"),
            _ => method.clone(),
        },
        _ => "this function".to_string(),
    }
}

pub fn declared(stmt: &Stmt) -> Vec<&str> {
    match stmt {
        Stmt::Let(name, ..) => vec![name.as_str()],
        Stmt::Struct(decl) => vec![decl.name.as_str()],
        Stmt::Enum(decl) => vec![decl.name.as_str()],
        Stmt::Import(_, Import::Module(name)) => vec![name.as_str()],
        Stmt::Import(_, Import::Names(names)) => names.iter().map(String::as_str).collect(),
        _ => Vec::new(),
    }
}

fn breaks(block: &Block) -> bool {
    block.iter().any(|(_, stmt)| match stmt {
        Stmt::Break => true,
        Stmt::If(_, then_block, else_block) => {
            breaks(then_block) || else_block.as_ref().is_some_and(breaks)
        }
        Stmt::Expr(Expr::Match(_, arms)) => arms.iter().any(|arm| match &arm.body {
            ArmBody::Block(block) => breaks(block),
            ArmBody::Expr(_) => false,
        }),
        _ => false,
    })
}

fn always_returns(block: &Block) -> bool {
    match block.last() {
        Some((_, Stmt::Return(_))) => true,
        Some((_, Stmt::If(Expr::Bool(true), then_block, None))) => always_returns(then_block),
        Some((_, Stmt::While(Expr::Bool(true), body))) => !breaks(body),
        Some((_, Stmt::If(_, then_block, Some(else_block)))) => {
            always_returns(then_block) && always_returns(else_block)
        }
        Some((_, Stmt::Expr(Expr::Match(_, arms)))) => arms.iter().all(|arm| match &arm.body {
            ArmBody::Block(block) => always_returns(block),
            ArmBody::Expr(_) => false,
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
