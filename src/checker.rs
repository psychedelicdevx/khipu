mod arguments;
mod cases;
mod files;
mod narrow;
mod patterns;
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
    ArmBody, Block, EnumDecl, Expr, Import, MAP_OF, Name, Op, Stmt, StructDecl, Type,
    contract_text, named_type, requirements,
};
use crate::property::{Node, visit_block};
use crate::value::expected;
use arguments::Shape;
pub use files::Files;
use files::Outline;
use narrow::{Flow, Known, bare};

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

type Bindings = HashMap<String, Type>;

#[derive(Clone, Default, PartialEq)]
struct EnumInfo {
    params: Vec<String>,
    variants: Vec<(String, Vec<Type>)>,
}

impl EnumInfo {
    fn renamed(&self, name: &dyn Fn(&Name) -> Option<Name>) -> Self {
        let renamed = |(variant, payload): &(String, Vec<Type>)| {
            let payload = payload.iter().map(|ty| ty.renamed(name)).collect();
            (variant.clone(), payload)
        };
        EnumInfo {
            params: self.params.clone(),
            variants: self.variants.iter().map(renamed).collect(),
        }
    }
}

#[derive(Clone, Default, PartialEq)]
struct StructInfo {
    params: Vec<String>,
    fields: Vec<(String, Type)>,
    defaults: HashSet<String>,
    methods: HashMap<String, Method>,
}

impl StructInfo {
    fn renamed(&self, name: &dyn Fn(&Name) -> Option<Name>) -> Self {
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
            params: self.params.clone(),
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
    enums: HashMap<Name, EnumInfo>,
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
    enums: HashMap<Name, EnumInfo>,
    later: HashMap<String, usize>,
    flow: Flow,
    line: usize,
    wanted: Option<Type>,
    given_back: Option<Type>,
    given: Option<Type>,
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
            flow: Flow::default(),
            line: 1,
            wanted: None,
            given_back: None,
            given: None,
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
        let saved = self.saved();
        self.strict = says_what_it_uses(program);
        self.names.clear();
        self.owners.clear();
        self.more.clear();
        self.holes.clear();
        self.outlines.clear();
        self.missing.clear();
        self.flow.begin(program);
        if let Err(error) = self.block(program) {
            self.note(error);
        }
        self.flow.end();
        self.wanted = None;
        self.given_back = None;
        let result = if self.more.is_empty() {
            Ok(())
        } else {
            Err(self.more.remove(0))
        };
        if result.is_err() {
            self.scopes.truncate(1);
            self.restore(saved);
            self.functions.clear();
            self.generics.clear();
        }
        self.later.clear();
        result
    }

    fn saved(&self) -> Saved {
        Saved {
            globals: self.scopes[0].clone(),
            shapes: self.shapes.clone(),
            structs: self.structs.clone(),
            enums: self.enums.clone(),
        }
    }

    fn restore(&mut self, saved: Saved) {
        self.scopes[0] = saved.globals;
        self.shapes = saved.shapes;
        self.structs = saved.structs;
        self.enums = saved.enums;
    }

    pub fn type_of(&mut self, program: &Block) -> Result<Option<Type>, Error> {
        let library = self.loaded.needed(program);
        self.learn(library);
        let saved = self.saved();
        let checked = self.check(program);
        self.restore(saved);
        let expression = matches!(program.last(), Some((_, Stmt::Expr(_))));
        checked.map(|()| self.given.take().filter(|_| expression))
    }

    pub fn name_given(&mut self, name: &str) {
        if let Some(ty) = self.given.take() {
            self.scopes[0].insert(name.to_string(), widen(ty));
        }
    }

    #[must_use]
    pub fn with_everything(&self) -> Checker {
        let mut all = Checker::with_library();
        let own = self.saved();
        all.scopes[0].extend(own.globals);
        all.structs.extend(own.structs);
        all.enums.extend(own.enums);
        all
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
                let known = self.flow.known.contains(&(depth, name.clone()));
                let ty = if known { strip(ty) } else { ty };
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
                if let Type::Struct(owner, args) = ty
                    && *expected != Type::Any
                    && let Some(info) = self.structs.get(owner)
                {
                    found.extend(
                        info.fields
                            .iter()
                            .map(|(field, ty)| (field, ty.filled(&info.params, args)))
                            .filter(|(_, ty)| assignable(ty, expected))
                            .map(|(field, ty)| (format!("{name}.{field}"), ty)),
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
        let method = |method: &Method, args: &[Type], params: &[String]| {
            Type::Function(method.params.clone(), Box::new(method.returns.clone()))
                .filled(params, args)
        };
        let mut found: Vec<(String, Type)> = match ty {
            Type::Struct(name, args) => self.structs.get(name).map_or(Vec::new(), |info| {
                let fields = info.fields.iter();
                let methods = info.methods.iter().filter(|(_, m)| m.has_self);
                fields
                    .map(|(field, ty)| (field.clone(), ty.filled(&info.params, args)))
                    .chain(methods.map(|(name, m)| (name.clone(), method(m, args, &info.params))))
                    .collect()
            }),
            Type::StructDef(name) => self.structs.get(name).map_or(Vec::new(), |info| {
                let statics = info.methods.iter().filter(|(_, m)| !m.has_self);
                statics
                    .map(|(name, m)| (name.clone(), method(m, &[], &[])))
                    .collect()
            }),
            Type::EnumDef(name) => self.enums.get(name).map_or(Vec::new(), |info| {
                let whole = self.whole(ty);
                info.variants
                    .iter()
                    .map(|(variant, payload)| {
                        let ty = if payload.is_empty() {
                            whole.clone()
                        } else {
                            Type::Function(payload.clone(), Box::new(whole.clone()))
                        };
                        (variant.clone(), ty)
                    })
                    .collect()
            }),
            Type::List(_)
            | Type::Map(..)
            | Type::Set(_)
            | Type::Str
            | Type::Number
            | Type::Bool => {
                let prefix = match ty {
                    Type::List(_) => "list#",
                    Type::Map(..) => "map#",
                    Type::Set(_) => "set#",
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

    #[must_use]
    pub fn whole(&self, def: &Type) -> Type {
        let args = self.params_of(def).iter().cloned().map(Type::Param);
        match def {
            Type::StructDef(name) => Type::Struct(name.clone(), args.collect()),
            Type::EnumDef(name) => Type::Enum(name.clone(), args.collect()),
            other => other.clone(),
        }
    }

    fn params_of(&self, def: &Type) -> &[String] {
        match def {
            Type::StructDef(name) | Type::Struct(name, _) => {
                self.structs.get(name).map_or(&[], |info| &info.params)
            }
            Type::EnumDef(name) | Type::Enum(name, _) => {
                self.enums.get(name).map_or(&[], |info| &info.params)
            }
            _ => &[],
        }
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
            Type::Named(name, args) => {
                let args = self.resolve_all(args)?;
                if self.generics.iter().any(|params| params.contains(name)) {
                    if !args.is_empty() {
                        return self.fail(format!("'{name}' expects 0 types, got {}", args.len()));
                    }
                    Type::Param(name.clone())
                } else if let Some(found) = self.named(name) {
                    self.applied(&found, args)?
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
            Type::Set(inner) => self.keyed(Type::Set(Box::new(self.resolve(inner)?)))?,
            Type::Map(key, value) => self.keyed(Type::Map(
                Box::new(self.resolve(key)?),
                Box::new(self.resolve(value)?),
            ))?,
            Type::Optional(inner) => self.resolve(inner)?.optional(),
            Type::Function(params, returns) => {
                Type::Function(self.resolve_all(params)?, Box::new(self.resolve(returns)?))
            }
            other => other.clone(),
        })
    }

    fn resolve_all(&self, types: &[Type]) -> Result<Vec<Type>, Error> {
        types.iter().map(|ty| self.resolve(ty)).collect()
    }

    fn applied(&self, def: &Type, mut args: Vec<Type>) -> Result<Type, Error> {
        let params = self.params_of(def);
        if args.is_empty() {
            args = vec![Type::Any; params.len()];
        }
        if args.len() != params.len() {
            return self.fail(format!(
                "'{}' expects {} type{}, got {}",
                self.whole(def),
                params.len(),
                if params.len() == 1 { "" } else { "s" },
                args.len()
            ));
        }
        Ok(match def {
            Type::StructDef(name) => Type::Struct(name.clone(), args),
            Type::EnumDef(name) => Type::Enum(name.clone(), args),
            other => other.clone(),
        })
    }

    fn keyed(&self, ty: Type) -> Result<Type, Error> {
        match no_key(&ty) {
            Some(key) => self.fail(format!(
                "a key must be a number, a string, a bool or an enum variant, got {key}"
            )),
            None => Ok(ty),
        }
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
            .map(|(name, info)| (self.at_home(name), info.renamed(&here)))
            .collect();
        for (name, info) in structs {
            self.structs.entry(name).or_insert(info);
        }
        for (name, info) in enums {
            self.enums.entry(name).or_insert(info);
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

    fn known(&self, name: &str) -> Result<Type, Error> {
        let ty = self.variable(name)?;
        Ok(if self.is_known(name) {
            strip(&ty).clone()
        } else {
            ty
        })
    }

    fn place(&mut self, name: &str, ty: Type) {
        self.flow
            .known
            .remove(&(self.scopes.len() - 1, name.to_string()));
        if let Some(shapes) = self.shapes.get_mut(self.scopes.len() - 1) {
            shapes.remove(name);
        }
        self.scopes
            .last_mut()
            .expect("there is always a scope")
            .insert(name.to_string(), ty);
    }

    fn erase(&self, ty: &Type) -> Type {
        ty.mapped(&|ty| match ty {
            Type::Param(name) if !self.generics.iter().any(|params| params.contains(name)) => {
                Some(Type::Any)
            }
            _ => None,
        })
    }

    fn resolve_option(&self, ty: &Option<Type>) -> Result<Option<Type>, Error> {
        ty.as_ref().map(|ty| self.resolve(ty)).transpose()
    }

    fn scoped(&mut self, block: &Block) -> Result<(), Error> {
        self.shapes.truncate(self.scopes.len());
        self.scopes.push(HashMap::new());
        let result = self.block(block);
        self.leave();
        result
    }

    fn leave(&mut self) {
        self.scopes.pop();
        let depth = self.scopes.len();
        self.flow.known.retain(|(at, _)| *at < depth);
    }

    fn types(&mut self, block: &Block) -> Result<(), Error> {
        for (line, stmt) in block {
            self.line = *line;
            match stmt {
                Stmt::Struct(decl) => {
                    let name = Name::from(&*decl.name);
                    self.place(&decl.name, Type::StructDef(name.clone()));
                    let info = StructInfo {
                        params: decl.type_params.clone(),
                        ..StructInfo::default()
                    };
                    self.structs.insert(name, info);
                }
                Stmt::Enum(decl) => {
                    let name = Name::from(&*decl.name);
                    self.place(&decl.name, Type::EnumDef(name.clone()));
                    let info = EnumInfo {
                        params: decl.type_params.clone(),
                        variants: Vec::new(),
                    };
                    self.enums.insert(name, info);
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
                Stmt::Struct(decl) => {
                    self.with_params(&decl.type_params, |checker| checker.register_struct(decl))?;
                }
                Stmt::Enum(decl) => {
                    self.with_params(&decl.type_params, |checker| checker.register_enum(decl))?;
                }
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

    fn with_params<T>(
        &mut self,
        params: &[String],
        read: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.generics.push(params.to_vec());
        let result = read(self);
        self.generics.pop();
        result
    }

    fn register_struct(&mut self, decl: &StructDecl) -> Result<(), Error> {
        let mut info = StructInfo {
            params: decl.type_params.clone(),
            ..StructInfo::default()
        };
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
            variants.push((variant.clone(), self.resolve_all(payload)?));
        }
        let info = EnumInfo {
            params: decl.type_params.clone(),
            variants,
        };
        self.enums.insert(Name::from(&*decl.name), info);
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
                let apart = name.contains('#');
                self.wanted = match annotation {
                    Some(_) if apart => None,
                    Some(ty) => self.resolve(ty).ok(),
                    None => self.given_back.take(),
                };
                let actual = self.expression(expr)?;
                let ty = match annotation {
                    Some(expected) => {
                        let expected = self.resolve(expected)?;
                        self.expect(&actual, &expected, || {
                            if apart {
                                return format!(
                                    "the value taken apart should be {expected}, got {actual}"
                                );
                            }
                            format!("'{name}' should be {expected}, got {actual}")
                        })?;
                        match (&actual, &expected) {
                            (Type::Struct(given, _), Type::Struct(named, _))
                                if apart && given == named =>
                            {
                                actual
                            }
                            _ => expected,
                        }
                    }
                    None => match bare(expr) {
                        Expr::Variable(from) if self.is_known(from) => {
                            let ty = self.variable(from)?;
                            self.declare(name, ty);
                            self.know(name);
                            return Ok(());
                        }
                        _ => widen(actual),
                    },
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
                self.changed(name, &actual);
            }
            Stmt::SetIndex(target, index, value) => {
                let target = self.expression(target)?;
                let index = self.wanting(index, index_type(&target))?;
                self.key_fits(&target, &index)?;
                self.wanted = match &target {
                    Type::List(item) | Type::Map(_, item) => Some((**item).clone()),
                    _ => None,
                };
                let value = self.expression(value)?;
                if let Type::List(item) | Type::Map(_, item) = &target {
                    self.expect(&value, item, || format!("cannot put {value} into {target}"))?;
                }
            }
            Stmt::SetField(target, field, value, at) => {
                let target = self.expression(target)?;
                self.owned(*at, &target);
                self.wanted = match &target {
                    Type::Struct(name, args) => self.field_type(name, args, field),
                    _ => None,
                };
                let value = self.expression(value)?;
                if let Type::Struct(name, args) = &target {
                    let Some(expected) = self.field_type(name, args, field) else {
                        return self.fail(format!("{name} has no field '{field}'"));
                    };
                    self.expect(&value, &expected, || {
                        format!("'{name}.{field}' should be {expected}, got {value}")
                    })?;
                }
            }
            Stmt::If(condition, then_block, else_block) => {
                let check = crate::parser::clause(else_block.as_ref()).unwrap_or(Check::If);
                self.condition(condition, check.label())?;
                if gives_back(then_block) {
                    self.given_back = self.functions.last().and_then(|f| f.returns.clone());
                }
                let before = self.flow.known.clone();
                self.suppose(condition, true);
                self.scoped(then_block)?;
                self.given_back = None;
                let after = std::mem::replace(&mut self.flow.known, before);
                self.suppose(condition, false);
                if let Some(else_block) = else_block {
                    self.scoped(else_block)?;
                }
                let only_then = matches!(condition, Expr::Bool(true))
                    || else_block.as_ref().is_some_and(|block| self.leaves(block));
                if !self.leaves(then_block) {
                    if only_then {
                        self.flow.known = after;
                    } else {
                        self.flow.meet(&after);
                    }
                }
            }
            Stmt::While(condition, body) => {
                let mut tested = Known::new();
                let turn = self.turns(body, |checker| {
                    checker.condition(condition, "while")?;
                    tested.clone_from(&checker.flow.known);
                    checker.suppose(condition, true);
                    checker.scoped(body)
                })?;
                self.flow.known = tested;
                self.suppose(condition, false);
                match turn.out {
                    Some(out) if matches!(condition, Expr::Bool(true)) => self.flow.known = out,
                    Some(out) => self.flow.meet(&out),
                    None => {}
                }
                let depth = self.scopes.len();
                self.flow.known.retain(|(at, _)| *at < depth);
            }
            Stmt::For(name, iterable, body) => {
                let item = match self.wanting(iterable, Type::List(Box::new(Type::Any)))? {
                    Type::List(item) | Type::Set(item) | Type::Map(item, _) => *item,
                    Type::Any | Type::Param(_) => Type::Any,
                    Type::Str => Type::Str,
                    Type::Record => {
                        return self.fail("for needs a list or a string, got record, try 'for key in keys(record)'");
                    }
                    other => {
                        return self.fail(format!("for needs a list or a string, got {other}"));
                    }
                };
                let turn = self.turns(body, |checker| {
                    checker.enter(HashMap::from([(name.clone(), item.clone())]));
                    let result = checker.block(body);
                    checker.leave();
                    result
                })?;
                self.flow.known = turn.start;
                if let Some(out) = turn.out {
                    self.flow.meet(&out);
                }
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
                self.with_params(&decl.type_params, |checker| {
                    checker.field_defaults(decl)?;
                    checker.methods(decl)
                })?;
            }
            Stmt::Test(test, body) => {
                self.function(test.title(), &[], &[], &[], &None, None, body, None)?;
            }
            Stmt::Break | Stmt::Continue => self.flow.jump(stmt),
            Stmt::Enum(_) => {}
            Stmt::Expr(expr) => {
                let given = self.expression(expr)?;
                self.suppose_asserted(expr);
                if self.scopes.len() == 1 {
                    self.given = Some(given);
                }
            }
        }
        Ok(())
    }

    fn methods(&mut self, decl: &StructDecl) -> Result<(), Error> {
        let name = Name::from(&*decl.name);
        let self_type = self.whole(&Type::StructDef(name.clone()));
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
        self.fail(message() + &self.why(actual, expected))
    }

    fn why(&self, actual: &Type, expected: &Type) -> String {
        let mut why = String::new();
        if let Type::Optional(inner) = actual
            && assignable(inner, expected)
        {
            why.push_str(" (it might be none, use ?? to give a fallback)");
        }
        why + &self.apart(actual, expected)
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
        let outside = self.flow.enter(self.scopes.len(), body);
        if self_type.is_some() {
            self.flow.known.clear();
        }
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
        self.flow.leave(outside);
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
                | (Type::List(_) | Type::Map(..) | Type::Set(_) | Type::Str | Type::Bytes, true) => {
                }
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
            Expr::Index(..) | Expr::Field(..) | Expr::OptionalField(..) => {
                self.member(expr, wanted.as_ref())
            }
            Expr::Negate(_) | Expr::Not(_) | Expr::Binary(..) => self.operation(expr, wanted),
            Expr::Call(callee, args) if is_map(callee) => self.map_literal(args, wanted),
            Expr::Call(callee, args) => self.call(callee, args, wanted.as_ref()),
            _ => self.other(expr, wanted),
        }
        .map(plainly)
    }

    #[inline(never)]
    fn member(&mut self, expr: &Expr, wanted: Option<&Type>) -> Result<Type, Error> {
        Ok(match expr {
            Expr::Index(target, index) => {
                let target = self.expression(target)?;
                let index = self.wanting(index, index_type(&target))?;
                self.key_fits(&target, &index)?;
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
                    Type::Map(_, value) => (**value).clone(),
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
                match (&target, &found, wanted.map(strip)) {
                    (Type::EnumDef(owner), _, Some(wanted @ Type::Enum(same, _)))
                        if owner == same =>
                    {
                        wanted.clone()
                    }
                    _ => self.erase(&found),
                }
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
                let mut before = None;
                for side in [left, right] {
                    match self.wanting(side, Type::Bool)? {
                        Type::Bool | Type::Any | Type::Param(_) => {}
                        other => {
                            return self.fail(format!("{symbol} needs true or false, got {other}"));
                        }
                    }
                    if before.is_none() {
                        before = Some(self.flow.known.clone());
                        self.suppose(left, matches!(op, Op::And));
                    }
                }
                self.flow.meet(&before.unwrap_or_default());
                Type::Bool
            }
            Expr::Binary(left, Op::Coalesce, right) => {
                let left = self.expression(left)?;
                self.wanted = match &left {
                    Type::Optional(inner) => Some((**inner).clone()),
                    _ => wanted,
                };
                let before = self.flow.known.clone();
                let right = self.expression(right)?;
                self.flow.meet(&before);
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
                        Some(seen) => Some(joined(seen, ty)),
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
                let ty = self.known(name)?;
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
            Expr::StructLit(name, fields) => self.struct_literal(name, fields, wanted.as_ref())?,
            Expr::Match(scrutinee, arms) => self.match_expr(scrutinee, arms, wanted.as_ref())?,
            _ => unreachable!("handled in expression"),
        })
    }

    fn field(&self, target: &Type, name: &str) -> Result<Type, Error> {
        Ok(match target {
            Type::Record | Type::Any | Type::Param(_) => Type::Any,
            Type::Struct(owner, args) => {
                if let Some(ty) = self.field_type(owner, args, name) {
                    ty
                } else if self
                    .structs
                    .get(owner)
                    .is_some_and(|info| info.methods.contains_key(name))
                {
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
                payload if payload.is_empty() => self.applied(target, Vec::new())?,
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

    fn field_type(&self, owner: &Name, args: &[Type], name: &str) -> Option<Type> {
        let info = self.structs.get(owner)?;
        let (_, ty) = info.fields.iter().find(|(field, _)| field == name)?;
        Some(ty.filled(&info.params, args))
    }

    fn variant(&self, owner: &Name, name: &str) -> Result<Vec<Type>, Error> {
        let variants = self.enums.get(owner).map(|info| info.variants.iter());
        match variants.and_then(|mut variants| variants.find(|(variant, _)| variant == name)) {
            Some((_, payload)) => Ok(payload.clone()),
            None => self.fail(format!("{owner} has no variant '{name}'")),
        }
    }

    fn map_literal(&mut self, entries: &[Expr], wanted: Option<Type>) -> Result<Type, Error> {
        let known = |ty: &Type| (*ty != Type::Any).then(|| ty.clone());
        let mut wanted = match wanted.as_ref().map(strip) {
            Some(Type::Map(key, value)) => [known(key), known(value)],
            _ => [None, None],
        };
        let mut seen: [Option<Type>; 2] = [None, None];
        for (at, entry) in entries.iter().enumerate() {
            let side = at % 2;
            self.wanted = wanted[side].clone().or_else(|| seen[side].clone());
            let ty = self.expression(entry)?;
            if is_hole(entry) {
                continue;
            }
            if wanted[side].as_ref().is_some_and(|w| !assignable(&ty, w)) {
                wanted[side] = None;
            }
            seen[side] = Some(match seen[side].take() {
                Some(known) if known != ty => Type::Any,
                _ => ty,
            });
        }
        let [key, value] = [0, 1].map(|side| {
            let found = || widen(seen[side].clone().unwrap_or(Type::Any));
            Box::new(wanted[side].clone().unwrap_or_else(found))
        });
        self.keyed(Type::Map(key, value))
    }

    fn key_fits(&self, target: &Type, index: &Type) -> Result<(), Error> {
        match target {
            Type::Map(key, _) if !assignable(index, key) => self.fail(format!(
                "a key of this map must be {key}, got {index}{}",
                self.apart(index, key)
            )),
            _ => Ok(()),
        }
    }

    fn optional_call(
        &mut self,
        target: &Expr,
        method: &str,
        at: usize,
        args: &[Expr],
        wanted: Option<&Type>,
    ) -> Result<Type, Error> {
        let (target, optional) = match self.expression(target)? {
            Type::Optional(inner) => (*inner, true),
            Type::None => (Type::Any, false),
            other => (other, false),
        };
        self.scopes
            .push(HashMap::from([("#target".to_string(), target)]));
        let target = Box::new(Expr::Variable("#target".to_string()));
        let returned = self.call(&Expr::Field(target, method.to_string(), at), args, wanted);
        self.leave();
        let returned = returned?;
        Ok(if optional {
            returned.optional()
        } else {
            returned
        })
    }

    #[inline(never)]
    fn call(&mut self, callee: &Expr, args: &[Expr], wanted: Option<&Type>) -> Result<Type, Error> {
        if let Expr::OptionalField(target, method, at) = callee {
            return self.optional_call(target, method, *at, args, wanted);
        }
        if let Expr::Field(target, method, at) = callee {
            let target_type = self.expression(target)?;
            self.owned(*at, &target_type);
            let label = label(callee);
            match &target_type {
                Type::Struct(owner, given) => {
                    let info = self.structs.get(owner).cloned().unwrap_or_default();
                    if let Some(found) = info.methods.get(method) {
                        if !found.has_self {
                            return self.fail(format!(
                                "{owner}.{method} has no 'self', call it as {owner}.{method}(...)"
                            ));
                        }
                        let bound = info.params.iter().cloned().zip(given.iter().cloned());
                        let returned = self.check_args(
                            &label,
                            (&found.params, &found.returns),
                            args,
                            Some(&found.shape),
                            bound.collect(),
                            wanted,
                        )?;
                        if owner.home.is_none() {
                            self.mark(&format!("{owner}.{method}"));
                            self.hold(args, &format!("{owner}.{method}"));
                        }
                        return Ok(returned);
                    }
                    let field = self.field(&target_type, method)?;
                    return self.call_value(&label, field, args, None, wanted);
                }
                Type::EnumDef(owner) => {
                    let payload = self.variant(owner, method)?;
                    return self.check_args(
                        &format!("{owner}.{method}"),
                        (&payload, &self.whole(&target_type)),
                        args,
                        None,
                        self.outer(&target_type),
                        wanted,
                    );
                }
                Type::List(_)
                | Type::Map(..)
                | Type::Set(_)
                | Type::Str
                | Type::Number
                | Type::Bool
                | Type::Bytes
                | Type::Channel => {
                    let kind = match &target_type {
                        Type::List(_) => "list",
                        Type::Map(..) => "map",
                        Type::Set(_) => "set",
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
                    let mut bindings = Bindings::new();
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
                        (&params, &returns),
                        args,
                        shape.as_ref(),
                        Bindings::new(),
                        wanted,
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
                    let returned = self.call_value(&label, field, args, shape.as_ref(), wanted)?;
                    if let Type::StructDef(owner) = &target_type
                        && owner.home.is_none()
                    {
                        if let ("Regex", "compile", [Expr::Str(pattern)]) =
                            (&*owner.text, method.as_str(), args)
                            && returned == Type::Struct(owner.clone(), Vec::new())
                            && let Err(message) = crate::regex::check(pattern)
                        {
                            return self.fail(message);
                        }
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
        if matches!(callee, Expr::Variable(name) if name == "items#") {
            return match self.expression(&args[0])? {
                Type::Any | Type::Param(_) => Ok(Type::List(Box::new(Type::Any))),
                Type::List(item) => Ok(Type::List(item)),
                other => self.fail(format!("cannot take {other} apart as a list")),
            };
        }

        let callee_type = match callee {
            Expr::Variable(name) => {
                self.mark_global(name);
                self.known(name)?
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
                    self.check_args(
                        &name,
                        (&params, &returns),
                        rest,
                        shape.as_ref(),
                        Bindings::new(),
                        None,
                    )?;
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
                return self.call_value(&name, callee_type, args, None, None);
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
        let returned = self.call_value(&name, callee_type, args, shape.as_ref(), wanted)?;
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
        wanted: Option<&Type>,
    ) -> Result<Type, Error> {
        match plainly(callee) {
            Type::Function(params, returns) => self.check_args(
                name,
                (&params, &returns),
                args,
                shape,
                Bindings::new(),
                wanted,
            ),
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
        (params, returns): (&[Type], &Type),
        args: &[Expr],
        shape: Option<&Shape>,
        bound: Bindings,
        wanted: Option<&Type>,
    ) -> Result<Type, Error> {
        let given = args.iter().take_while(|arg| name_of(arg).is_none()).count();
        let arranged = self.arranged(name, params.len(), args, shape)?;
        let parts: Vec<_> = arranged
            .iter()
            .map(|(index, arg)| (&params[*index], *arg))
            .collect();
        self.fit(
            &parts,
            returns,
            bound,
            wanted,
            false,
            &|at, expected, actual| {
                let index = arranged[at].0;
                match shape {
                    Some(shape) if index >= given => format!(
                        "argument '{}' of '{name}' should be {expected}, got {actual}",
                        shape.params[index]
                    ),
                    _ => format!(
                        "argument {} of '{name}' should be {expected}, got {actual}",
                        index + 1
                    ),
                }
            },
        )
    }

    fn outer(&self, def: &Type) -> Bindings {
        let own = self.params_of(def);
        let around = self.generics.iter().flatten();
        around
            .filter(|name| !own.contains(name))
            .map(|name| (name.clone(), Type::Param(name.clone())))
            .collect()
    }

    fn fit(
        &mut self,
        parts: &[(&Type, &Expr)],
        returns: &Type,
        mut found: Bindings,
        wanted: Option<&Type>,
        exact: bool,
        wrong: &dyn Fn(usize, &Type, &Type) -> String,
    ) -> Result<Type, Error> {
        let mut hinted = found.clone();
        let mut fits = wanted.is_some_and(|wanted| unify(returns, strip(wanted), &mut hinted));
        let mut failed = None;
        for (index, (expected, value)) in parts.iter().enumerate() {
            let hint = substitute(expected, if fits { &hinted } else { &found });
            let actual = self.wanting(value, hint)?;
            let goes = |bindings: &mut Bindings| {
                unify(expected, &actual, bindings)
                    && (!exact || assignable(&actual, &substitute(expected, bindings)))
            };
            fits = fits && goes(&mut hinted);
            if failed.is_none() && !goes(&mut found) {
                let expected = substitute(expected, &found);
                let mut message = wrong(index, &expected, &actual);
                message.push_str(&self.why(&actual, &expected));
                failed = Some(placed(value, Error::new(self.line, message)));
            }
        }
        match failed {
            Some(error) if !fits => return Err(error),
            Some(_) => {}
            None => {
                if fits {
                    for (name, ty) in &hinted {
                        found.entry(name.clone()).or_insert_with(|| ty.clone());
                    }
                }
                let made = substitute(returns, &found);
                if !fits || wanted.is_none_or(|wanted| assignable(&made, wanted)) {
                    return self.keyed(made);
                }
            }
        }
        self.keyed(substitute(returns, &hinted))
    }

    fn struct_literal(
        &mut self,
        name: &str,
        fields: &[(String, Expr)],
        wanted: Option<&Type>,
    ) -> Result<Type, Error> {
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
        let mut parts = Vec::new();
        for (field, value) in fields {
            match info.fields.iter().find(|(known, _)| known == field) {
                Some((_, expected)) => parts.push((expected, value)),
                None => {
                    return self
                        .fail(format!("{name} has no field '{field}'"))
                        .map_err(|error| placed(value, error));
                }
            }
        }
        let def = Type::StructDef(found);
        let made = self.fit(
            &parts,
            &self.whole(&def),
            self.outer(&def),
            wanted,
            true,
            &|index, expected, actual| {
                format!(
                    "'{name}.{}' should be {expected}, got {actual}",
                    fields[index].0
                )
            },
        )?;
        for (field, ty) in &info.fields {
            if !matches!(ty.plain(), Type::Optional(_))
                && !info.defaults.contains(field)
                && !fields.iter().any(|(given, _)| given == field)
            {
                return self.fail(format!("{name} is missing field '{field}'"));
            }
        }
        Ok(made)
    }

    fn binary(&self, op: Op, left: &Type, right: &Type) -> Result<Type, Error> {
        use Type::{Any, Bool, Number, Str};
        let symbol = crate::value::symbol(op);
        let mismatch = || match (left, right) {
            (known, _) if op == Op::BitNot => format!("cannot use '~' on {known}"),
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
            Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Rem
            | Op::BitAnd
            | Op::BitOr
            | Op::BitXor
            | Op::BitNot
            | Op::ShiftLeft
            | Op::ShiftRight => match (left, right) {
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
        Type::StructDef(name) | Type::EnumDef(name) => vec![name.home.as_deref()],
        Type::Struct(name, args) | Type::Enum(name, args) => {
            let own = [name.home.as_deref()].into_iter();
            own.chain(args.iter().flat_map(homes)).collect()
        }
        Type::List(inner) | Type::Optional(inner) | Type::Set(inner) => homes(inner),
        Type::Map(key, value) => [&**key, &**value].into_iter().flat_map(homes).collect(),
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

fn is_map(callee: &Expr) -> bool {
    matches!(callee, Expr::Variable(name) if name == MAP_OF)
}

fn index_type(target: &Type) -> Type {
    match target {
        Type::List(_) | Type::Str | Type::Bytes => Type::Number,
        Type::Record => Type::Str,
        Type::Map(key, _) => (**key).clone(),
        _ => Type::Any,
    }
}

fn no_key(ty: &Type) -> Option<&Type> {
    match ty.plain() {
        Type::Set(key) | Type::Map(key, _)
            if !matches!(
                key.plain(),
                Type::Number | Type::Str | Type::Bool | Type::Enum(..) | Type::Any | Type::Param(_)
            ) =>
        {
            Some(key)
        }
        Type::List(inner) | Type::Optional(inner) | Type::Map(_, inner) => no_key(inner),
        _ => None,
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
    match ty.plain() {
        Type::Optional(inner) => inner,
        _ => ty,
    }
}

fn comparable(left: &Type, right: &Type) -> bool {
    let loose = |ty: &Type| matches!(ty.plain(), Type::Any | Type::None | Type::Param(_));
    if loose(left) || loose(right) {
        return true;
    }
    match (strip(left).plain(), strip(right).plain()) {
        (Type::Function(..), Type::Function(..)) => false,
        (Type::List(_), Type::List(_))
        | (Type::Map(..), Type::Map(..))
        | (Type::Set(_), Type::Set(_)) => true,
        (Type::Struct(left, args), Type::Struct(right, others))
        | (Type::Enum(left, args), Type::Enum(right, others)) => {
            left == right && pairwise(args, others, comparable)
        }
        (left, right) => left == right,
    }
}

fn pairwise(left: &[Type], right: &[Type], fits: impl Fn(&Type, &Type) -> bool) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| fits(left, right))
}

fn joined(left: Type, right: Type) -> Type {
    let both = |left: Vec<Type>, right: Vec<Type>| {
        let pairs = left.into_iter().zip(right);
        pairs.map(|(left, right)| joined(left, right)).collect()
    };
    if left == right {
        return left;
    }
    match (plainly(left), plainly(right)) {
        (left, right) if left == right => left,
        (Type::Struct(name, args), Type::Struct(same, others)) if name == same => {
            Type::Struct(name, both(args, others))
        }
        (Type::Enum(name, args), Type::Enum(same, others)) if name == same => {
            Type::Enum(name, both(args, others))
        }
        _ => Type::Any,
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
        (Type::Set(actual), Type::Set(expected)) => {
            assignable(actual, expected) && assignable(expected, actual)
        }
        (Type::Map(actual_key, actual), Type::Map(key, value)) => {
            [(actual_key, key), (actual, value)]
                .into_iter()
                .all(|(actual, expected)| {
                    assignable(actual, expected) && assignable(expected, actual)
                })
        }
        (Type::Function(actual_params, actual_returns), Type::Function(params, returns)) => {
            actual_params.len() == params.len()
                && actual_params
                    .iter()
                    .zip(params)
                    .all(|(actual, expected)| assignable(expected, actual))
                && assignable(actual_returns, returns)
        }
        (Type::Struct(name, args), Type::Struct(same, others)) => {
            name == same
                && pairwise(args, others, |actual, expected| {
                    assignable(actual, expected) && assignable(expected, actual)
                })
        }
        (Type::Enum(name, args), Type::Enum(same, others)) => {
            name == same && pairwise(args, others, assignable)
        }
        (actual, expected) => actual == expected,
    }
}

fn unify(param: &Type, actual: &Type, bindings: &mut Bindings) -> bool {
    match (param.plain(), actual.plain()) {
        (Type::Param(name), actual) => {
            if let Some(bound) = bindings.get(name) {
                let bound = bound.clone();
                assignable(actual, &bound)
            } else {
                bindings.insert(name.clone(), widen(actual.clone()));
                true
            }
        }
        (Type::List(param), Type::List(actual)) | (Type::Set(param), Type::Set(actual)) => {
            unify(param, actual, bindings)
        }
        (Type::Map(key, value), Type::Map(actual_key, actual)) => {
            unify(key, actual_key, bindings) && unify(value, actual, bindings)
        }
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
        (Type::Struct(name, params), Type::Struct(same, args)) => {
            name == same
                && params.iter().zip(args).all(|(param, actual)| {
                    unify(param, actual, bindings)
                        && assignable(&substitute(param, bindings), actual)
                })
        }
        (Type::Enum(name, params), Type::Enum(same, args)) => {
            name == same
                && params
                    .iter()
                    .zip(args)
                    .all(|(param, actual)| unify(param, actual, bindings))
        }
        (param, actual) => assignable(actual, param),
    }
}

fn substitute(ty: &Type, bindings: &Bindings) -> Type {
    ty.mapped(&|ty| match ty {
        Type::Param(name) => Some(bindings.get(name).cloned().unwrap_or(Type::Any)),
        _ => None,
    })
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
            Expr::Variable(name) if name != "#target" => format!("{name}.{method}"),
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
mod generics;
#[cfg(test)]
mod tests;
