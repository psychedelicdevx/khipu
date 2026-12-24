use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{Value as Json, json};

use crate::checker::Files;
use crate::names::plain;
use crate::parser::{Parser, Role};

static PACKED: OnceLock<Packed> = OnceLock::new();

#[derive(Default)]
pub struct Parts {
    pub files: Vec<(PathBuf, String)>,
    pub imports: Vec<(PathBuf, String, PathBuf)>,
    pub missing: Vec<PathBuf>,
}

pub struct Packed {
    pub main: String,
    pub source: &'static str,
    imports: HashMap<(String, String), String>,
    files: HashMap<String, &'static str>,
    data: BTreeMap<String, &'static [u8]>,
}

pub fn parts(main: &Path) -> Parts {
    let mut parts = Parts::default();
    let main = main.canonicalize().unwrap_or_else(|_| main.to_path_buf());
    let files = Files::of(&main);
    let mut seen = HashSet::from([main.clone()]);
    let mut waiting = vec![main];
    while let Some(file) = waiting.pop() {
        let Ok(source) = std::fs::read_to_string(&file) else {
            parts.missing.push(file);
            continue;
        };
        let folder = file.parent().unwrap_or(Path::new("")).to_path_buf();
        let mentions = Parser::indexed(&source).map_or_else(|_| Vec::new(), |it| it.1.mentions);
        let mut asked = HashSet::new();
        for mention in mentions {
            let (Role::Import(path) | Role::Module(path)) = mention.role else {
                continue;
            };
            if !asked.insert(path.clone()) {
                continue;
            }
            let Ok((found, _)) = files.beside(&file).find(&path) else {
                parts.missing.push(plain(&folder.join(&path)));
                continue;
            };
            if seen.insert(found.clone()) {
                waiting.push(found.clone());
            }
            parts.imports.push((folder.clone(), path, found));
        }
        parts.files.push((file, source));
    }
    parts
}

fn shared<'a>(mut folders: impl Iterator<Item = &'a Path>) -> PathBuf {
    let first = folders.next().unwrap_or(Path::new("")).to_path_buf();
    folders.fold(first, |mut shared, folder| {
        while !folder.starts_with(&shared) && shared.pop() {}
        shared
    })
}

impl Parts {
    #[must_use]
    pub fn pack(&self, data: &[(String, Vec<u8>)]) -> Vec<u8> {
        let top = shared(self.files.iter().filter_map(|(file, _)| file.parent()));
        let name = |path: &Path| {
            let path = path.strip_prefix(&top).unwrap_or(path);
            path.to_string_lossy().replace('\\', "/")
        };
        let imports: Vec<Json> = self
            .imports
            .iter()
            .map(|(folder, path, file)| json!([name(folder), path, name(file)]))
            .collect();
        let files: Vec<Json> = self
            .files
            .iter()
            .map(|(file, source)| json!([name(file), source.len()]))
            .collect();
        let sizes: Vec<Json> = data
            .iter()
            .map(|(file, contents)| json!([file, contents.len()]))
            .collect();
        let head = json!({ "imports": imports, "files": files, "data": sizes }).to_string();
        let mut out = (head.len() as u64).to_le_bytes().to_vec();
        out.extend_from_slice(head.as_bytes());
        for (_, source) in &self.files {
            out.extend_from_slice(source.as_bytes());
        }
        for (_, contents) in data {
            out.extend_from_slice(contents);
        }
        out
    }
}

impl Packed {
    fn read(bytes: &'static [u8]) -> Option<Packed> {
        let (size, rest) = bytes.split_first_chunk::<8>()?;
        let (head, mut rest) = rest.split_at_checked(u64::from_le_bytes(*size) as usize)?;
        let head: Json = serde_json::from_slice(head).ok()?;
        let mut take = |entry: &Json| {
            let (contents, after) = rest.split_at_checked(entry[1].as_u64()? as usize)?;
            rest = after;
            Some((entry[0].as_str()?.to_string(), contents))
        };
        let files: Vec<_> = head["files"]
            .as_array()?
            .iter()
            .map(|entry| {
                let (name, contents) = take(entry)?;
                Some((name, std::str::from_utf8(contents).ok()?))
            })
            .collect::<Option<_>>()?;
        let data = head["data"].as_array()?.iter().map(&mut take);
        let data = data.collect::<Option<_>>()?;
        let text = |value: &Json| value.as_str().map(String::from);
        let imports = head["imports"].as_array()?.iter().map(|entry| {
            let from = (text(&entry[0])?, text(&entry[1])?);
            Some((from, text(&entry[2])?))
        });
        Some(Packed {
            main: files.first()?.0.clone(),
            source: files.first()?.1,
            imports: imports.collect::<Option<_>>()?,
            files: files.into_iter().collect(),
            data,
        })
    }

    fn list(&self, folder: &str) -> Option<Vec<String>> {
        let names: BTreeSet<&str> = self
            .data
            .keys()
            .filter_map(|name| {
                name.strip_prefix(folder)?
                    .strip_prefix('/')?
                    .split('/')
                    .next()
            })
            .collect();
        (!names.is_empty()).then(|| names.into_iter().map(String::from).collect())
    }
}

pub fn open(bytes: &'static [u8]) -> Option<&'static Packed> {
    let packed = Packed::read(bytes)?;
    Some(PACKED.get_or_init(|| packed))
}

pub fn import(folder: &Path, path: &str) -> Option<Result<(PathBuf, String), String>> {
    let packed = PACKED.get()?;
    let from = (folder.to_string_lossy().into_owned(), path.to_string());
    let found = packed.imports.get(&from).and_then(|file| {
        let source = packed.files.get(file)?;
        Some((PathBuf::from(file), (*source).to_string()))
    });
    Some(found.ok_or_else(|| format!("cannot find {path}")))
}

pub fn source(file: &Path) -> Option<&'static str> {
    PACKED.get()?.files.get(file.to_str()?).copied()
}

fn key(path: &str) -> String {
    plain(Path::new(path)).to_string_lossy().replace('\\', "/")
}

pub fn file(path: &str) -> Option<&'static [u8]> {
    PACKED.get()?.data.get(&key(path)).copied()
}

pub fn list(folder: &str) -> Option<Vec<String>> {
    PACKED.get()?.list(&key(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_packed_with_what_it_imports_and_read_back() {
        let top = std::env::temp_dir().join(format!("khipu-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        std::fs::create_dir_all(top.join("app/lib")).unwrap();
        for (file, source) in [
            (
                "app/main.kp",
                "import a from \"lib/a.kp\"\nimport b from \"../b.kp\"\nimport c from \"gone.kp\"\n",
            ),
            ("app/lib/a.kp", "import b from \"../../b.kp\"\nlet x = 1\n"),
            ("b.kp", "let é = 2\n"),
        ] {
            std::fs::write(top.join(file), source).unwrap();
        }
        let parts = parts(&top.join("app/main.kp"));
        let real = top.canonicalize().unwrap();
        assert_eq!(parts.missing, [real.join("app/gone.kp")]);
        assert_eq!(parts.files.len(), 3);

        let data = [
            ("web/a.html".to_string(), b"<p>".to_vec()),
            ("web/img/b.png".to_string(), vec![0, 255]),
        ];
        let bytes: &'static [u8] = parts.pack(&data).leak();
        let packed = Packed::read(bytes).unwrap();
        assert_eq!(packed.main, "app/main.kp");
        let from = |folder: &str, path: &str| {
            let key = (folder.to_string(), path.to_string());
            packed.imports.get(&key).map(String::as_str)
        };
        assert_eq!(from("app", "lib/a.kp"), Some("app/lib/a.kp"));
        assert_eq!(from("app", "../b.kp"), Some("b.kp"));
        assert_eq!(from("app/lib", "../../b.kp"), Some("b.kp"));
        assert_eq!(packed.files["b.kp"], "let é = 2\n");
        assert_eq!(packed.data["web/img/b.png"], [0, 255]);
        assert_eq!(packed.list("web").unwrap(), ["a.html", "img"]);
        assert_eq!(packed.list("we"), None);
        for end in 0..bytes.len() {
            assert!(Packed::read(&bytes[..end]).is_none());
        }
        std::fs::remove_dir_all(&top).unwrap();
    }
}
