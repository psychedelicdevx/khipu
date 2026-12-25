use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const REFUSED: &str = "the program was not given ";

static GIVEN: OnceLock<Given> = OnceLock::new();

#[derive(Debug, Default)]
struct Given {
    text: String,
    net: Vec<Option<(String, Option<u16>)>>,
    serve: Vec<Option<u16>>,
    file: Vec<Option<PathBuf>>,
    env: Vec<Option<String>>,
}

pub fn set(lists: &[String]) -> Result<(), String> {
    let given = Given::parse(&lists.join(","))?;
    let _ = GIVEN.set(given);
    Ok(())
}

#[must_use]
pub fn restricted() -> bool {
    GIVEN.get().is_some()
}

#[must_use]
pub fn given() -> Option<Result<String, String>> {
    GIVEN.get().map(Given::passed_on)
}

pub fn net(host: &str, port: u16) -> Result<(), String> {
    GIVEN.get().map_or(Ok(()), |given| given.net(host, port))
}

pub fn host(host: &str) -> Result<(), String> {
    GIVEN.get().map_or(Ok(()), |given| given.host(host))
}

pub fn serve(port: u16) -> Result<(), String> {
    GIVEN.get().map_or(Ok(()), |given| given.serve(port))
}

pub fn file(path: &str) -> Result<(), String> {
    GIVEN.get().map_or(Ok(()), |given| given.file(path))
}

pub fn entry(path: &str) -> Result<(), String> {
    GIVEN.get().map_or(Ok(()), |given| given.entry(path))
}

pub fn env(name: &str) -> Result<(), String> {
    GIVEN.get().map_or(Ok(()), |given| given.env(name))
}

impl Given {
    fn parse(text: &str) -> Result<Given, String> {
        let mut given = Given {
            text: text.to_string(),
            ..Given::default()
        };
        if text == "none" {
            return Ok(given);
        }
        for item in text.split(',') {
            let (kind, value) = match item.split_once('=') {
                Some((_, "")) => {
                    return Err(format!("--allow {item} names nothing after the '='"));
                }
                Some((kind, value)) => (kind, Some(value)),
                None => (item, None),
            };
            match kind {
                "net" => given.net.push(value.map(address).transpose()?),
                "serve" => given
                    .serve
                    .push(value.map(|port| number(port, item)).transpose()?),
                "file" => {
                    given.file.push(match value {
                        Some(path) => Some(real(Path::new(path)).ok_or_else(|| {
                            format!("--allow {item} is not a path that can be used")
                        })?),
                        None => None,
                    })
                }
                "env" => given.env.push(value.map(str::to_string)),
                _ => {
                    return Err(format!(
                        "--allow takes net=<host>, serve=<port>, file=<folder>, env=<name> or none, got '{item}'"
                    ));
                }
            }
        }
        Ok(given)
    }

    fn passed_on(&self) -> Result<String, String> {
        let mut files = self.file.iter();
        let mut items = Vec::new();
        for item in self.text.split(',') {
            let folder = if item.starts_with("file") {
                files.next().and_then(Option::as_ref)
            } else {
                None
            };
            items.push(match folder {
                None => item.to_string(),
                Some(folder) => match folder.to_str() {
                    Some(path) if !path.contains(',') => format!("file={path}"),
                    _ => {
                        return Err(format!(
                            "--allow {item} leads to {}, and a list cannot hold a path with a comma or one that is not UTF-8",
                            folder.display()
                        ));
                    }
                },
            });
        }
        Ok(items.join(","))
    }

    fn refuse(&self, what: &str) -> Result<(), String> {
        Err(format!("{REFUSED}{what}, --allow gives {}", self.text))
    }

    fn net(&self, host: &str, port: u16) -> Result<(), String> {
        let host = plain(host);
        let fits = |rule: &Option<(String, Option<u16>)>| {
            rule.as_ref().is_none_or(|(allowed, only)| {
                *allowed == host && only.is_none_or(|only| only == port)
            })
        };
        if self.net.iter().any(fits) {
            return Ok(());
        }
        self.refuse(&format!("net={host}:{port}"))
    }

    fn host(&self, host: &str) -> Result<(), String> {
        let host = plain(host);
        let fits = |rule: &Option<(String, Option<u16>)>| {
            rule.as_ref().is_none_or(|(allowed, _)| *allowed == host)
        };
        if self.net.iter().any(fits) {
            return Ok(());
        }
        self.refuse(&format!("net={host}"))
    }

    fn serve(&self, port: u16) -> Result<(), String> {
        if self
            .serve
            .iter()
            .any(|rule| rule.is_none_or(|only| only == port))
        {
            return Ok(());
        }
        self.refuse(&format!("serve={port}"))
    }

    fn file(&self, path: &str) -> Result<(), String> {
        self.within(path, real(Path::new(path)))
    }

    fn entry(&self, path: &str) -> Result<(), String> {
        self.within(path, place(Path::new(path)))
    }

    fn within(&self, path: &str, place: Option<PathBuf>) -> Result<(), String> {
        if self.file.iter().any(Option::is_none) {
            return Ok(());
        }
        let inside = place.is_some_and(|path| {
            self.file
                .iter()
                .flatten()
                .any(|folder| path.starts_with(folder))
        });
        if inside {
            return Ok(());
        }
        self.refuse(&format!("file={path}"))
    }

    fn env(&self, name: &str) -> Result<(), String> {
        if self
            .env
            .iter()
            .any(|rule| rule.as_ref().is_none_or(|only| only == name))
        {
            return Ok(());
        }
        self.refuse(&format!("env={name}"))
    }
}

fn number(text: &str, item: &str) -> Result<u16, String> {
    text.parse()
        .map_err(|_| format!("--allow {item} needs a port from 0 to 65535, got '{text}'"))
}

fn address(text: &str) -> Result<(String, Option<u16>), String> {
    let bare_v6 = !text.starts_with('[') && text.matches(':').count() > 1;
    match text.rsplit_once(':') {
        Some((host, port)) if !bare_v6 && !text.ends_with(']') => {
            Ok((plain(host), Some(number(port, &format!("net={text}"))?)))
        }
        _ => Ok((plain(text), None)),
    }
}

fn plain(host: &str) -> String {
    host.trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

fn place(path: &Path) -> Option<PathBuf> {
    let path: PathBuf = std::path::absolute(path).ok()?.components().collect();
    match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) => Some(real(folder)?.join(name)),
        _ => real(&path),
    }
}

pub(crate) fn real(path: &Path) -> Option<PathBuf> {
    let path: PathBuf = std::path::absolute(path).ok()?.components().collect();
    match path.canonicalize() {
        Ok(found) => return Some(found),
        Err(error) if !missing(&error) => return None,
        Err(_) => {}
    }
    if path
        .symlink_metadata()
        .map_or_else(|e| !missing(&e), |_| true)
    {
        return None;
    }
    let name = path.file_name()?;
    Some(real(path.parent()?)?.join(name))
}

fn missing(error: &Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

#[cfg(test)]
mod tests;
