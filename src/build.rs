use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::names::plain;
use crate::pack::{self, Packed, Parts};
use crate::package::{self, MANIFEST};

const SIZE: usize = 32;

#[repr(align(16))]
struct Place([u8; SIZE]);

static PLACE: Place = Place(*b"\x7fkhipu program\x7f\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");

const MACHO: u32 = 0xfeed_facf;
const SEGMENT: u32 = 0x19;
const SYMBOLS: u32 = 0x2;
const SIGNATURE: u32 = 0x1d;
const PAGE: u64 = 0x4000;
const HEADER: usize = 32;

fn number(bytes: &[u8], at: usize) -> Option<u64> {
    let bytes = bytes.get(at..at + 8)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

fn small(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    bytes[at..at + value.len()].copy_from_slice(value);
}

pub fn carried() -> Result<Option<&'static Packed>, String> {
    let place = std::hint::black_box(&PLACE);
    let (start, size) = (number(&place.0, 16), number(&place.0, 24));
    let (Some(start), Some(size @ 1..)) = (start, size) else {
        return Ok(None);
    };
    let read = || {
        let mut file = fs::File::open(std::env::current_exe()?)?;
        file.seek(SeekFrom::Start(start))?;
        let mut packed = Vec::new();
        file.take(size).read_to_end(&mut packed)?;
        std::io::Result::Ok(packed)
    };
    let packed = read().map_err(|error| format!("cannot read the program inside: {error}"))?;
    let packed = pack::open(packed.leak()).ok_or("the program inside is damaged")?;
    Ok(Some(packed))
}

fn is_macho(khipu: &[u8]) -> bool {
    small(khipu, 0) == Some(MACHO)
}

pub fn join(mut khipu: Vec<u8>, packed: &[u8]) -> Result<Vec<u8>, String> {
    let mark = &PLACE.0[..16];
    let known = is_macho(&khipu) || khipu.starts_with(b"\x7fELF") || khipu.starts_with(b"MZ");
    let place = (0..khipu.len().saturating_sub(SIZE))
        .step_by(16)
        .find(|&at| khipu[at..at + 16] == *mark)
        .filter(|_| known)
        .ok_or("it is not a khipu that can carry a program")?;
    if number(&khipu, place + 24) != Some(0) {
        return Err("it carries a program already".to_string());
    }
    let linkedit = if is_macho(&khipu) {
        Some(unsigned(&mut khipu).ok_or("its header is not one this khipu understands")?)
    } else {
        None
    };
    khipu.resize(khipu.len().next_multiple_of(16), 0);
    let start = khipu.len() as u64;
    khipu.extend_from_slice(packed);
    khipu.resize(khipu.len().next_multiple_of(16), 0);
    put(&mut khipu, place + 16, &start.to_le_bytes());
    put(&mut khipu, place + 24, &(packed.len() as u64).to_le_bytes());
    if let Some(linkedit) = linkedit {
        linkedit
            .grow(&mut khipu)
            .ok_or("the program is too large for it")?;
    }
    Ok(khipu)
}

struct Linkedit {
    segment: usize,
    symbols: usize,
}

fn unsigned(khipu: &mut Vec<u8>) -> Option<Linkedit> {
    let (mut segment, mut symbols) = (None, None);
    let count = small(khipu, 16)?;
    let mut at = HEADER;
    for index in 1..=count {
        let (kind, size) = (small(khipu, at)?, small(khipu, at + 4)?);
        match kind {
            SEGMENT if khipu.get(at + 8..at + 24)?.starts_with(b"__LINKEDIT\0") => {
                segment = Some(at);
            }
            SYMBOLS => symbols = Some(at),
            SIGNATURE if index == count && size == 16 && at + 16 <= khipu.len() => {
                let end = small(khipu, at + 8)? as usize;
                let commands = small(khipu, 20)?.checked_sub(size)?;
                put(khipu, 16, &(count - 1).to_le_bytes());
                put(khipu, 20, &commands.to_le_bytes());
                put(khipu, at, &[0; 16]);
                khipu.truncate(end);
            }
            SIGNATURE => return None,
            _ if size < 8 => return None,
            _ => {}
        }
        at = at.checked_add(size as usize)?;
    }
    Some(Linkedit {
        segment: segment?,
        symbols: symbols?,
    })
}

impl Linkedit {
    fn grow(&self, khipu: &mut [u8]) -> Option<()> {
        let end = khipu.len() as u64;
        let size = end.checked_sub(number(khipu, self.segment + 40)?)?;
        put(khipu, self.segment + 48, &size.to_le_bytes());
        put(
            khipu,
            self.segment + 32,
            &size.next_multiple_of(PAGE).to_le_bytes(),
        );
        let names = end.checked_sub(u64::from(small(khipu, self.symbols + 16)?))?;
        put(
            khipu,
            self.symbols + 20,
            &u32::try_from(names).ok()?.to_le_bytes(),
        );
        Some(())
    }
}

fn named_by(name: &serde_json::Value) -> Result<PathBuf, String> {
    match name.as_str() {
        Some(name) if package::valid_name(name) => Ok(PathBuf::from(name)),
        _ => Err(format!(
            "the name in {MANIFEST} is {name}, which cannot name the file (use lowercase letters, digits, - and _); choose one with -o"
        )),
    }
}

pub struct Plan {
    pub main: PathBuf,
    output: PathBuf,
    target: Option<PathBuf>,
}

impl Plan {
    pub fn of(words: &[String], cwd: &Path) -> Result<Plan, String> {
        let (mut main, mut output, mut target) = (None, None, None);
        let mut words = words.iter();
        while let Some(word) = words.next() {
            match word.as_str() {
                "-o" => output = words.next().map(PathBuf::from),
                "--target" => target = words.next().map(PathBuf::from),
                file => main = Some(PathBuf::from(file)),
            }
        }
        let stem = |file: &Path| file.file_stem().map(PathBuf::from);
        let (main, named) = match main {
            Some(file) => {
                let name = stem(&file);
                (file, name)
            }
            None => {
                let file = package::main_file(cwd)?;
                let project = package::project(&file)?;
                let name = match project
                    .as_ref()
                    .and_then(|(_, manifest)| manifest.get("name"))
                {
                    Some(name) if output.is_none() => Some(named_by(name)?),
                    _ => stem(&file),
                };
                (file, name)
            }
        };
        let output = output.or(named).unwrap_or_else(|| PathBuf::from("app"));
        Ok(Plan {
            main,
            output,
            target,
        })
    }

    pub fn write(&self, parts: &Parts) -> Result<String, String> {
        let over = self.output.canonicalize().ok();
        if parts
            .files
            .iter()
            .any(|(file, _)| Some(file) == over.as_ref())
        {
            return Err(format!(
                "{} is a file of the program; choose another name with -o",
                self.output.display()
            ));
        }
        let mut data = Vec::new();
        for (name, path) in data_of(&self.main)? {
            let contents = fs::read(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            data.push((name, contents));
        }
        let size = write(&self.output, self.target.as_deref(), &parts.pack(&data))?;
        let output = self.output.display();
        Ok(format!("wrote {output}, {:.1} MB", size as f64 / 1e6))
    }
}

pub fn data_of(main: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let Some((root, manifest)) = package::project(main)? else {
        return Ok(Vec::new());
    };
    let Some(named) = manifest.get("files") else {
        return Ok(Vec::new());
    };
    let wrong = || format!("files in {MANIFEST} should be a list of paths");
    let mut found = BTreeMap::new();
    let mut folders = HashSet::new();
    for entry in named.as_array().ok_or_else(wrong)? {
        let entry = entry.as_str().ok_or_else(wrong)?;
        let mut waiting = vec![root.join(entry)];
        while let Some(path) = waiting.pop() {
            let real = path
                .canonicalize()
                .map_err(|error| format!("{MANIFEST} names {entry} in files: {error}"))?;
            let inside = plain(&path);
            let (true, Ok(inside)) = (real.starts_with(&root), inside.strip_prefix(&root)) else {
                return Err(format!(
                    "{MANIFEST} names {entry} in files, which leads outside the project"
                ));
            };
            if real.is_dir() {
                if !folders.insert(real.clone()) {
                    continue;
                }
                let entries = fs::read_dir(&real)
                    .map_err(|error| format!("cannot list {}: {error}", real.display()))?;
                waiting.extend(entries.flatten().map(|entry| entry.path()));
            } else {
                let name = inside.to_string_lossy().replace('\\', "/");
                found.insert(name, real);
            }
        }
    }
    Ok(found.into_iter().collect())
}

fn write(output: &Path, target: Option<&Path>, packed: &[u8]) -> Result<u64, String> {
    let base = match target {
        Some(target) => target.to_path_buf(),
        None => std::env::current_exe().map_err(|error| format!("cannot find khipu: {error}"))?,
    };
    let khipu =
        fs::read(&base).map_err(|error| format!("cannot read {}: {error}", base.display()))?;
    let signs = is_macho(&khipu);
    let joined = join(khipu, packed)
        .map_err(|reason| format!("cannot build with {}: {reason}", base.display()))?;
    let failed = |error: std::io::Error| format!("cannot write {}: {error}", output.display());
    let name = output
        .file_name()
        .ok_or_else(|| format!("{} is not the name of a file", output.display()))?
        .to_string_lossy();
    let mut random = [0; 16];
    crate::auth::random(&mut random)?;
    let random = format!("{:032x}", u128::from_le_bytes(random));
    let fresh = Fresh::folder(output.with_file_name(format!(".{name}.{random}.tmp")));
    let fresh = fresh.map_err(failed)?;
    let file = fresh.file(&joined).map_err(failed)?;
    if signs {
        sign(&file, &name)?;
    }
    fs::rename(&file, output).map_err(failed)?;
    Ok(joined.len() as u64)
}

struct Fresh(PathBuf);

impl Fresh {
    fn folder(path: PathBuf) -> std::io::Result<Fresh> {
        let mut folder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.create(&path)?;
        Ok(Fresh(path))
    }

    fn file(&self, contents: &[u8]) -> std::io::Result<PathBuf> {
        let path = self.0.join("program");
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(contents)?;
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        Ok(path)
    }
}

impl Drop for Fresh {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sign(file: &Path, name: &str) -> Result<(), String> {
    let signed = Command::new("codesign")
        .args(["--force", "--sign", "-", "--identifier", name])
        .arg(file)
        .output()
        .map_err(|error| {
            format!("a program for macOS has to be signed, which works on macOS only: cannot run codesign: {error}")
        })?;
    if !signed.status.success() {
        let said = String::from_utf8_lossy(&signed.stderr);
        return Err(format!("codesign failed: {}", said.trim()));
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn a_new_file_never_goes_where_something_is_already() {
        let top = std::env::temp_dir().join(format!("khipu-fresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&top);
        fs::create_dir_all(top.join("theirs")).unwrap();
        fs::write(top.join("theirs/program"), "kept").unwrap();
        symlink(top.join("theirs"), top.join("link")).unwrap();
        symlink(top.join("nowhere"), top.join("dangling")).unwrap();
        for taken in ["theirs", "link", "dangling"] {
            assert!(Fresh::folder(top.join(taken)).is_err(), "{taken}");
        }
        assert_eq!(fs::read(top.join("theirs/program")).unwrap(), b"kept");
        assert!(!top.join("nowhere").exists());

        let fresh = Fresh::folder(top.join("mine")).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&top.join("mine")), 0o700);
        let file = fresh.file(b"new").unwrap();
        assert_eq!(
            (fs::read(&file).unwrap(), mode(&file)),
            (b"new".to_vec(), 0o755)
        );
        assert!(fresh.file(b"again").is_err());
        drop(fresh);
        assert!(!top.join("mine").exists());
        fs::remove_dir_all(&top).unwrap();
    }
}
