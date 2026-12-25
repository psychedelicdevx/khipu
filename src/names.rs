use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::checker::Files;
use crate::error::Error;
use crate::interpreter::Interpreter;
use crate::parser::{Mention, Name, Parser, Role, Scope, Statement, Type};

#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    pub name: String,
    pub role: Role,
    pub at: usize,
    pub top: bool,
    pub depth: usize,
}

#[derive(Debug, Clone, PartialEq)]
enum Target {
    Nothing,
    Unknown,
    Symbol(usize),
    Member(usize),
    Argument(usize),
    Away(Name),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Id {
    pub file: usize,
    pub symbol: usize,
    pub member: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Meaning {
    Nothing,
    Unknown,
    Known(Id),
}

pub struct File {
    pub path: PathBuf,
    pub source: String,
    pub text: Vec<char>,
    pub mentions: Vec<Mention>,
    pub statements: Vec<Statement>,
    pub depths: Vec<usize>,
    pub symbols: Vec<Symbol>,
    pub problem: Option<Error>,
    pub types: Vec<(usize, String, Type)>,
    owners: HashMap<usize, Type>,
    targets: Vec<Target>,
}

#[derive(Default)]
pub struct Project {
    pub files: Vec<File>,
    pub drafts: HashMap<PathBuf, String>,
    pub whole: bool,
    read: Files,
}

impl File {
    fn read(path: PathBuf, source: String, files: Files) -> Self {
        let mut file = File {
            text: source.chars().collect(),
            path,
            source,
            mentions: Vec::new(),
            statements: Vec::new(),
            depths: Vec::new(),
            symbols: Vec::new(),
            problem: None,
            types: Vec::new(),
            owners: HashMap::new(),
            targets: Vec::new(),
        };
        let (program, index) = match Parser::indexed(&file.source) {
            Ok(found) => found,
            Err(error) => {
                file.problem = Some(error);
                return file;
            }
        };
        let mut interpreter = Interpreter::beside(files);
        file.problem = interpreter.check_and_compile(&program).err();
        file.owners = std::mem::take(&mut interpreter.checker.owners);
        file.types = std::mem::take(&mut interpreter.checker.names);
        file.mentions = index.mentions;
        file.statements = index.statements;
        file.resolve();
        file
    }

    fn resolve(&mut self) {
        let mentions = std::mem::take(&mut self.mentions);
        let mut scopes: Vec<(HashMap<String, usize>, bool)> = vec![(HashMap::new(), false)];
        let mut depth = 0;
        let mut functions = Vec::new();
        let mut placed: HashMap<usize, usize> = HashMap::new();
        self.hoist(&mentions, &mut scopes[0].0, 0, |_| true);
        for (index, mention) in mentions.iter().enumerate() {
            self.depths.push(depth);
            let target = match &mention.role {
                Role::Enter(scope) => {
                    functions.push(*scope == Scope::Function);
                    depth += usize::from(*scope == Scope::Function);
                    let mut names = HashMap::new();
                    self.hoist(&mentions[index + 1..], &mut names, depth, |role| {
                        matches!(role, Role::Struct | Role::Enum)
                    });
                    scopes.push((names, *scope == Scope::Outside));
                    Target::Nothing
                }
                Role::Leave => {
                    depth -= usize::from(functions.pop().unwrap_or_default());
                    scopes.pop();
                    Target::Nothing
                }
                Role::Return | Role::Jump => Target::Nothing,
                Role::Use | Role::Assign | Role::Update => {
                    let outside = scopes.iter().rposition(|(_, outside)| *outside);
                    scopes[outside.unwrap_or(0)..]
                        .iter()
                        .rev()
                        .chain(&scopes[..1])
                        .find_map(|(names, _)| names.get(&mention.name))
                        .map_or(Target::Nothing, |&symbol| Target::Symbol(symbol))
                }
                Role::Argument(callee) => mentions[..index]
                    .iter()
                    .rposition(|mention| Some(mention.at) == *callee)
                    .map_or(Target::Unknown, Target::Argument),
                Role::OwnMember(owner) => placed
                    .get(owner)
                    .map_or(Target::Nothing, |&symbol| Target::Member(symbol)),
                Role::Member(owner) => {
                    let named = owner
                        .and_then(|owner| placed.get(&owner))
                        .filter(|&&symbol| self.symbols[symbol].role != Role::Let);
                    match (named, self.owners.get(&mention.at)) {
                        (Some(&symbol), _) => Target::Member(symbol),
                        (None, found) => self.member_of(found),
                    }
                }
                _ => {
                    let top = scopes.len() == 1;
                    let names = &mut scopes.last_mut().expect("the file is a scope").0;
                    Target::Symbol(self.declare(mention, names, top, depth))
                }
            };
            if let Target::Symbol(symbol) = target {
                placed.insert(mention.at, symbol);
            }
            self.targets.push(target);
        }
        self.mentions = mentions;
    }

    fn hoist(
        &mut self,
        mentions: &[Mention],
        names: &mut HashMap<String, usize>,
        depth: usize,
        wanted: impl Fn(&Role) -> bool,
    ) {
        let mut inside = 0;
        for mention in mentions {
            match &mention.role {
                Role::Enter(_) => inside += 1,
                Role::Leave if inside == 0 => return,
                Role::Leave => inside -= 1,
                role if inside == 0 && declares(role) && wanted(role) => {
                    self.declare(mention, names, depth == 0 && wanted(&Role::Let), depth);
                }
                _ => {}
            }
        }
    }

    fn declare(
        &mut self,
        mention: &Mention,
        names: &mut HashMap<String, usize>,
        top: bool,
        depth: usize,
    ) -> usize {
        *names.entry(mention.name.clone()).or_insert_with(|| {
            self.symbols.push(Symbol {
                name: mention.name.clone(),
                role: mention.role.clone(),
                at: mention.at,
                top,
                depth,
            });
            self.symbols.len() - 1
        })
    }

    fn member_of(&self, owner: Option<&Type>) -> Target {
        match owner {
            Some(
                Type::Struct(name, _)
                | Type::StructDef(name)
                | Type::Enum(name, _)
                | Type::EnumDef(name),
            ) if name.home.is_some() => Target::Away(name.clone()),
            Some(
                Type::Struct(name, _)
                | Type::StructDef(name)
                | Type::Enum(name, _)
                | Type::EnumDef(name),
            ) => self
                .symbols
                .iter()
                .position(|symbol| {
                    *symbol.name == *name.text && matches!(symbol.role, Role::Struct | Role::Enum)
                })
                .map_or(Target::Nothing, Target::Member),
            Some(Type::Optional(inner) | Type::Alias(_, inner)) => self.member_of(Some(inner)),
            None | Some(Type::Any | Type::Param(_)) => Target::Unknown,
            Some(_) => Target::Nothing,
        }
    }

    #[must_use]
    pub fn symbol(&self, mention: usize) -> Option<usize> {
        match self.targets[mention] {
            Target::Symbol(symbol) => Some(symbol),
            _ => None,
        }
    }

    #[must_use]
    pub fn top(&self, name: &str) -> Option<usize> {
        self.symbols
            .iter()
            .position(|symbol| symbol.top && symbol.name == name)
    }

    #[must_use]
    pub fn is_parameter(&self, symbol: &Symbol) -> bool {
        let inner = |one: &Statement| one.block != 0 && (one.start..one.end).contains(&symbol.at);
        symbol.role == Role::Let && symbol.depth == 1 && !self.statements.iter().any(inner)
    }

    #[must_use]
    pub fn line_of(&self, at: usize) -> usize {
        self.text[..at].iter().filter(|&&c| c == '\n').count() + 1
    }

    #[must_use]
    pub fn start_of(&self, at: usize) -> usize {
        self.text[..at]
            .iter()
            .rposition(|&c| c == '\n')
            .map_or(0, |end| end + 1)
    }

    #[must_use]
    pub fn end_of(&self, at: usize) -> usize {
        self.text[at..]
            .iter()
            .position(|&c| c == '\n')
            .map_or(self.text.len(), |end| at + end + 1)
    }

    #[must_use]
    pub fn place(&self, at: usize) -> String {
        format!("{}:{}", shown(&self.path), self.line_of(at))
    }
}

#[must_use]
pub fn declares(role: &Role) -> bool {
    matches!(
        role,
        Role::Let
            | Role::Struct
            | Role::Enum
            | Role::Type
            | Role::Import(_)
            | Role::Module(_)
            | Role::Result
    )
}

#[must_use]
pub fn shown(path: &Path) -> String {
    std::env::current_dir()
        .and_then(|cwd| cwd.canonicalize())
        .ok()
        .and_then(|cwd| path.strip_prefix(cwd).ok())
        .unwrap_or(path)
        .display()
        .to_string()
}

impl Project {
    #[must_use]
    pub fn with(drafts: HashMap<PathBuf, String>) -> Self {
        Project {
            files: Vec::new(),
            drafts,
            ..Project::default()
        }
    }

    fn source(&self, path: &Path) -> Result<String, String> {
        self.drafts.get(path).map_or_else(
            || {
                std::fs::read_to_string(path)
                    .map_err(|error| format!("could not read {}: {error}", shown(path)))
            },
            |draft| Ok(draft.clone()),
        )
    }

    pub fn open(&mut self, path: &Path) -> Result<usize, String> {
        let path = if self.drafts.contains_key(path) {
            path.to_path_buf()
        } else {
            path.canonicalize()
                .map_err(|error| format!("could not read {}: {error}", shown(path)))?
        };
        if let Some(found) = self.files.iter().position(|file| file.path == path) {
            return Ok(found);
        }
        let source = self.source(&path)?;
        let files = self.read.with(&path, self.drafts.clone());
        self.files.push(File::read(path, source, files));
        Ok(self.files.len() - 1)
    }

    pub fn open_with(&mut self, root: &Path, word: &str) -> Result<(), String> {
        if self.whole {
            return Ok(());
        }
        let mut paths = Vec::new();
        walk(root, &mut paths)?;
        for path in paths {
            if self.source(&path)?.contains(word) {
                self.open(&path)?;
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn locate(&self, from: usize, path: &str) -> Option<PathBuf> {
        let dir = self.files[from].path.parent()?;
        if !path.ends_with(".kp") {
            return crate::package::locate(dir, path).ok()?.canonicalize().ok();
        }
        let joined = dir.join(path);
        joined.canonicalize().ok().or_else(|| {
            let plain = plain(&joined);
            self.drafts.contains_key(&plain).then_some(plain)
        })
    }

    fn declared_in(&mut self, name: &Name) -> Option<(usize, usize)> {
        let file = self.open(name.home.as_deref()?).ok()?;
        Some((file, self.files[file].top(&name.text)?))
    }

    fn imported(&mut self, from: usize, path: &str) -> Option<usize> {
        let path = self.locate(from, path)?;
        self.open(&path).ok()
    }

    pub fn follow(&mut self, mut file: usize, mut symbol: usize) -> (usize, usize) {
        for _ in 0..100 {
            let found = &self.files[file].symbols[symbol];
            let Role::Import(path) = &found.role else {
                break;
            };
            let (path, name) = (path.clone(), found.name.clone());
            let Some(next) = self.imported(file, &path) else {
                break;
            };
            let Some(top) = self.files[next].top(&name) else {
                break;
            };
            (file, symbol) = (next, top);
        }
        (file, symbol)
    }

    pub fn meanings(&mut self, file: usize) -> Vec<Meaning> {
        (0..self.files[file].mentions.len())
            .map(|mention| self.meaning(file, mention))
            .collect()
    }

    #[must_use]
    pub fn definition(&self, id: &Id) -> Option<(usize, usize)> {
        let file = &self.files[id.file];
        let Some(member) = &id.member else {
            return Some((id.file, file.symbols[id.symbol].at));
        };
        file.mentions
            .iter()
            .zip(&file.targets)
            .find(|(mention, target)| {
                matches!(mention.role, Role::OwnMember(_))
                    && mention.name == *member
                    && **target == Target::Member(id.symbol)
            })
            .map(|(mention, _)| (id.file, mention.at))
    }

    fn parameter(&self, function: &Id, name: &str) -> Meaning {
        let Some((file, at)) = self.definition(function) else {
            return Meaning::Unknown;
        };
        let place = &self.files[file];
        let header = place.mentions.iter().zip(&place.targets);
        let mut header = header.skip_while(|(mention, _)| mention.at != at).skip(1);
        if !matches!(header.next(), Some((mention, _)) if mention.role == Role::Enter(Scope::Function))
        {
            return Meaning::Unknown;
        }
        let mut inside = 0;
        for (mention, target) in header {
            match (&mention.role, target) {
                (Role::Enter(_), _) => inside += 1,
                (Role::Leave, _) if inside == 0 => break,
                (Role::Leave, _) => inside -= 1,
                (Role::Let, Target::Symbol(symbol)) if inside == 0 && mention.name == name => {
                    return Meaning::Known(Id {
                        file,
                        symbol: *symbol,
                        member: None,
                    });
                }
                _ => {}
            }
        }
        Meaning::Nothing
    }

    pub fn meaning(&mut self, file: usize, mention: usize) -> Meaning {
        let known = |(file, symbol), member| {
            Meaning::Known(Id {
                file,
                symbol,
                member,
            })
        };
        let owner = match self.files[file].targets[mention].clone() {
            Target::Nothing => return Meaning::Nothing,
            Target::Unknown => return Meaning::Unknown,
            Target::Symbol(symbol) => return known(self.follow(file, symbol), None),
            Target::Member(owner) => self.follow(file, owner),
            Target::Argument(callee) => {
                let name = self.files[file].mentions[mention].name.clone();
                return match self.meaning(file, callee) {
                    Meaning::Known(id) => self.parameter(&id, &name),
                    other => other,
                };
            }
            Target::Away(name) => match self.declared_in(&name) {
                Some(owner) => owner,
                None => return Meaning::Unknown,
            },
        };
        let name = self.files[file].mentions[mention].name.clone();
        match self.files[owner.0].symbols[owner.1].role.clone() {
            Role::Struct | Role::Enum => known(owner, Some(name)),
            Role::Module(path) => match self.imported(owner.0, &path) {
                Some(module) => match self.files[module].top(&name) {
                    Some(top) => known(self.follow(module, top), None),
                    None => Meaning::Nothing,
                },
                None => Meaning::Nothing,
            },
            _ => Meaning::Unknown,
        }
    }
}

pub fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

pub fn root(near: &Path) -> PathBuf {
    let cwd = std::env::current_dir()
        .and_then(|cwd| cwd.canonicalize())
        .unwrap_or_default();
    near.ancestors()
        .find(|dir| dir.join("khipu.json").is_file())
        .unwrap_or(if near.starts_with(&cwd) { &cwd } else { near })
        .to_path_buf()
}

pub fn programs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    walk(dir, &mut found)?;
    Ok(found)
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let failed = |error| format!("could not read {}: {error}", shown(dir));
    let mut entries = std::fs::read_dir(dir)
        .map_err(failed)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;
    entries.sort_by_key(std::fs::DirEntry::path);
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let kind = entry.file_type().map_err(failed)?;
        if kind.is_dir() {
            if !name.starts_with('.') && !matches!(&*name, "target" | "node_modules") {
                walk(&path, found)?;
            }
        } else if kind.is_file() && name.ends_with(".kp") {
            found.push(path);
        }
    }
    Ok(())
}
