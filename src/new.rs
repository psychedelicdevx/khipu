use std::fs;
use std::path::Path;

use serde_json::{Map, json};

use crate::package::{MANIFEST, valid_name, write_json};

const PROGRAM: &str = include_str!("new/program.kp");
const SERVER: &str = include_str!("new/server.kp");
const PACKAGE: &str = include_str!("new/package.kp");

pub fn command(words: &[String], cwd: &Path) -> Result<String, String> {
    let (kinds, folders): (Vec<&str>, Vec<&str>) = words
        .iter()
        .map(String::as_str)
        .partition(|word| word.starts_with("--"));
    let main = match kinds.as_slice() {
        [] => PROGRAM,
        ["--server"] => SERVER,
        ["--package"] => PACKAGE,
        _ => return Err("a project is one of --server and --package, not both".to_string()),
    };
    let (then, next) = if main == PACKAGE {
        ("test it with:", "khipu test main.kp")
    } else {
        ("run it with:", "khipu run")
    };
    let Some(given) = folders.first() else {
        let name = name_of(cwd);
        write(cwd, &name, main)?;
        return Ok(format!("created {MANIFEST} for {name}; {then} {next}"));
    };
    let folder = cwd.join(given);
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| valid_name(name))
        .ok_or_else(|| {
            format!(
                "'{given}' is not a valid project name (use lowercase letters, digits, - and _)"
            )
        })?;
    if folder.exists() {
        return Err(format!(
            "{given} already exists; run khipu init in it to start a project there"
        ));
    }
    fs::create_dir_all(&folder).map_err(|error| format!("cannot create {given}: {error}"))?;
    write(&folder, &name, main)?;
    Ok(format!("created {given}; {then} cd {given} && {next}"))
}

fn name_of(folder: &Path) -> String {
    let name: String = folder
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .chars()
        .map(|c| if valid_name(&c.to_string()) { c } else { '-' })
        .collect();
    if valid_name(&name) {
        name
    } else {
        "app".to_string()
    }
}

fn write(folder: &Path, name: &str, main: &str) -> Result<(), String> {
    let manifest = folder.join(MANIFEST);
    if manifest.exists() {
        return Err(format!("{MANIFEST} already exists here"));
    }
    let mut fields = Map::new();
    fields.insert("name".to_string(), json!(name));
    fields.insert("version".to_string(), json!("0.1.0"));
    fields.insert("main".to_string(), json!("main.kp"));
    fields.insert("dependencies".to_string(), json!({}));
    write_json(&manifest, &fields)?;
    for (file, text) in [
        ("main.kp", main.replace("PROJECT", name)),
        (".gitignore", ".khipu/\n".to_string()),
    ] {
        let path = folder.join(file);
        if !path.exists() {
            fs::write(path, text).map_err(|error| format!("cannot write {file}: {error}"))?;
        }
    }
    Ok(())
}
