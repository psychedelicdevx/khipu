use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use super::{Checker, StructInfo, declared};
use crate::error::Error;
use crate::names::plain;
use crate::parser::{Block, Import, Name, Parser, Stmt, Type, named_type};

#[derive(Default)]
pub struct Outline {
    types: HashMap<String, Result<Option<Type>, Error>>,
    pub(super) structs: HashMap<Name, StructInfo>,
    pub(super) enums: HashMap<Name, Vec<(String, Vec<Type>)>>,
    broken: Option<Error>,
}

#[derive(Clone, Default)]
pub struct Files {
    dir: PathBuf,
    pub(super) home: Option<Arc<PathBuf>>,
    drafts: Rc<HashMap<PathBuf, String>>,
    outlines: Rc<RefCell<HashMap<PathBuf, Option<Rc<Outline>>>>>,
    parsed: Rc<RefCell<HashMap<PathBuf, (String, Block)>>>,
}

impl Files {
    #[must_use]
    pub fn in_dir(dir: &Path) -> Self {
        Files {
            dir: dir.to_path_buf(),
            ..Files::default()
        }
    }

    #[must_use]
    pub fn of(path: &Path) -> Self {
        Files::default().with(path, HashMap::new())
    }

    #[must_use]
    pub fn with(&self, path: &Path, drafts: HashMap<PathBuf, String>) -> Self {
        let packed = crate::pack::source(path).map(|_| path.to_path_buf());
        let home = packed.or_else(|| path.canonicalize().ok());
        let home = home.unwrap_or_else(|| path.to_path_buf());
        Files {
            dir: path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            home: Some(home.into()),
            drafts: Rc::new(drafts),
            outlines: Rc::clone(&self.outlines),
            parsed: Rc::clone(&self.parsed),
        }
    }

    #[must_use]
    pub fn beside(&self, file: &Path) -> Self {
        Files {
            dir: file.parent().unwrap_or(Path::new(".")).to_path_buf(),
            home: Some(Arc::new(file.to_path_buf())),
            ..self.clone()
        }
    }

    pub fn forget(&self) {
        self.outlines.borrow_mut().clear();
        self.parsed.borrow_mut().clear();
    }

    pub fn program(&self, file: &Path, source: &str) -> Result<Block, Error> {
        match self.parsed.borrow_mut().remove(file) {
            Some((text, program)) if text == source => Ok(program),
            _ => Parser::parse(source),
        }
    }

    fn locate(&self, path: &str) -> Result<PathBuf, String> {
        if !path.ends_with(".kp") {
            return crate::package::locate(&self.dir, path);
        }
        let joined = self.dir.join(path);
        joined.canonicalize().or_else(|_| {
            Some(plain(&joined))
                .filter(|file| self.drafts.contains_key(file))
                .ok_or_else(|| format!("cannot find {path}"))
        })
    }

    pub fn read(&self, file: &Path, path: &str) -> Result<String, String> {
        match self.drafts.get(file) {
            Some(draft) => Ok(draft.clone()),
            None => std::fs::read_to_string(file)
                .map_err(|error| format!("cannot read {path}: {error}")),
        }
    }

    pub fn find(&self, path: &str) -> Result<(PathBuf, Option<String>), String> {
        if let Some(found) = crate::pack::import(&self.dir, path) {
            return found.map(|(file, source)| (file, Some(source)));
        }
        if !crate::record::on() {
            return Ok((self.locate(path)?, None));
        }
        let (file, source) = crate::record::module(&self.dir, path, || {
            let file = self.locate(path)?;
            let source = self.read(&file, path)?;
            Ok((file, source))
        })?;
        Ok((file, Some(source)))
    }

    pub(super) fn outline(&self, path: &str) -> Result<Rc<Outline>, String> {
        let (file, source) = self.find(path)?;
        match self.outlines.borrow().get(&file) {
            Some(Some(outline)) => return Ok(Rc::clone(outline)),
            Some(None) => return Err(format!("{path} is part of an import loop")),
            None => {}
        }
        let source = source.map_or_else(|| self.read(&file, path), Ok)?;
        self.outlines.borrow_mut().insert(file.clone(), None);
        let outline = Rc::new(self.beside(&file).outlined(&file, source));
        self.outlines
            .borrow_mut()
            .insert(file, Some(Rc::clone(&outline)));
        Ok(outline)
    }

    fn outlined(self, file: &Path, source: String) -> Outline {
        let mut outline = Outline::default();
        let here = |mut error: Error| {
            error.file.get_or_insert_with(|| file.to_path_buf());
            error
        };
        let whole = match Parser::parse(&source) {
            Ok(program) => program,
            Err(error) => {
                outline.broken = Some(here(error));
                return outline;
            }
        };
        let types: HashMap<String, bool> = whole
            .iter()
            .flat_map(|(_, stmt)| {
                let own =
                    matches!(stmt, Stmt::Struct(_) | Stmt::Enum(_)) || named_type(stmt).is_some();
                let import = matches!(stmt, Stmt::Import(_, Import::Names(_)));
                declared(stmt)
                    .into_iter()
                    .map(move |name| (name.to_string(), own || import))
            })
            .collect();
        let program: Block = whole
            .iter()
            .filter(|(_, stmt)| {
                matches!(
                    stmt,
                    Stmt::Struct(_) | Stmt::Enum(_) | Stmt::Import(_, Import::Names(_))
                ) || named_type(stmt).is_some()
            })
            .cloned()
            .collect();
        self.parsed
            .borrow_mut()
            .insert(file.to_path_buf(), (source, whole));
        let mut checker = Checker::beside(self);
        let library = checker.loaded.needed(&program);
        checker.learn(library);
        if let Err(error) = checker.types(&program) {
            outline.broken = Some(here(error));
            return outline;
        }
        let own = own_types(&program);
        let home = Arc::new(file.to_path_buf());
        let away = |name: &Name| {
            let own = name.home.is_none() && own.contains(&&*name.text);
            Some(Name {
                home: own.then(|| Arc::clone(&home)).or_else(|| name.home.clone()),
                ..name.clone()
            })
        };
        for (name, is_type) in types {
            let found = match checker.named(&name).filter(|_| is_type) {
                Some(ty) => Ok(Some(ty.renamed(&away))),
                None => match checker.missing_type(&name) {
                    Some(error) if is_type => Err(here(error.clone())),
                    _ => Ok(None),
                },
            };
            outline.types.insert(name, found);
        }
        for (name, info) in &checker.structs {
            if let Some(name) = away(name) {
                outline.structs.insert(name, info.renamed(&away));
            }
        }
        for (name, variants) in &checker.enums {
            if let Some(name) = away(name) {
                outline
                    .enums
                    .insert(name, renamed_variants(variants, &away));
            }
        }
        outline
    }
}

impl Outline {
    pub(super) fn ty(&self, path: &str, name: &str) -> Result<Option<Type>, Error> {
        match (&self.broken, self.types.get(name)) {
            (Some(error), _) => Err(error.clone()),
            (None, Some(found)) => found.clone(),
            (None, None) => Err(Error::new(0, format!("{path} has no '{name}'"))),
        }
    }
}

pub(super) fn renamed_variants(
    variants: &[(String, Vec<Type>)],
    name: &impl Fn(&Name) -> Option<Name>,
) -> Vec<(String, Vec<Type>)> {
    variants
        .iter()
        .map(|(variant, payload)| {
            let payload = payload.iter().map(|ty| ty.renamed(name)).collect();
            (variant.clone(), payload)
        })
        .collect()
}

fn own_types(program: &Block) -> Vec<&str> {
    program
        .iter()
        .filter(|(_, stmt)| !matches!(stmt, Stmt::Import(..)))
        .flat_map(|(_, stmt)| declared(stmt))
        .collect()
}
