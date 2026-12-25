use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::error::json as as_json;
use crate::lexer::{Token, scan, scan_all};
use crate::names::{File, Id, Meaning, Project, declares, plain, root, shown};
use crate::parser::{Mention, Role, Scope, Statement, Type};

type Edit = (usize, usize, String);
type Edits = BTreeMap<usize, Vec<Edit>>;

pub struct Change {
    pub path: PathBuf,
    pub before: String,
    pub after: String,
    pub is_new: bool,
    pub edits: Vec<Edit>,
}

#[derive(Default)]
pub struct Plan {
    pub changes: Vec<Change>,
    pub unsure: Vec<(PathBuf, usize, String)>,
}

pub fn plan(words: &[String]) -> Result<Plan, String> {
    let mut project = Project::default();
    match words {
        [command, name, new] if command == "rename" => {
            let id = find(&mut project, name)?;
            rename(&mut project, &id, new)
        }
        [command, names @ .., to] if command == "move" && !names.is_empty() => {
            relocate(&mut project, names, to)
        }
        [command, place, name] if command == "extract" => {
            let lines = place.rsplit_once(':').and_then(|(file, lines)| {
                let (first, last) = lines.split_once('-').unwrap_or((lines, lines));
                Some((file, first.parse().ok()?, last.parse().ok()?))
            });
            let Some((file, first, last)) = lines else {
                return Err(format!(
                    "'{place}' should name lines of a file, like main.kp:12-18"
                ));
            };
            let file = project.open(Path::new(file))?;
            extract(&mut project, file, first, last, name)
        }
        _ => Err(crate::cli::usage(words.first().map_or("", String::as_str))),
    }
}

impl Plan {
    #[must_use]
    pub fn report(&self) -> String {
        let mut out = String::new();
        for change in &self.changes {
            let diff = change.diff();
            if as_json() {
                let line = json!({ "file": shown(&change.path), "diff": diff });
                out.push_str(&format!("{line}\n"));
            } else {
                out.push_str(&diff);
            }
        }
        out
    }

    #[must_use]
    pub fn warnings(&self) -> String {
        let mut out = String::new();
        for (path, line, name) in &self.unsure {
            let path = shown(path);
            let message = format!(
                "'{name}' is left as it is, since the type of the value before it is not known"
            );
            if as_json() {
                let line =
                    json!({ "kind": "warning", "file": path, "line": line, "message": message });
                out.push_str(&format!("{line}\n"));
            } else {
                out.push_str(&format!("warning: {path}:{line}: {message}\n"));
            }
        }
        out
    }

    pub fn write(&self) -> Result<(), String> {
        for (done, change) in self.changes.iter().enumerate() {
            if let Err(error) = fs::write(&change.path, &change.after) {
                for change in &self.changes[..done] {
                    let _ = if change.is_new {
                        fs::remove_file(&change.path)
                    } else {
                        fs::write(&change.path, &change.before)
                    };
                }
                return Err(format!(
                    "could not write {}: {error}; nothing is changed",
                    shown(&change.path)
                ));
            }
        }
        Ok(())
    }
}

impl Change {
    #[must_use]
    pub fn diff(&self) -> String {
        const AROUND: usize = 3;
        let name = shown(&self.path);
        let from = if self.is_new {
            "/dev/null".to_string()
        } else {
            format!("a/{name}")
        };
        let mut out = format!("--- {from}\n+++ b/{name}\n");
        let text: Vec<char> = self.before.chars().collect();
        let mut starts = vec![0];
        starts.extend(
            (0..text.len())
                .filter(|&at| text[at] == '\n')
                .map(|at| at + 1),
        );
        starts.dedup_by_key(|at| *at);
        if starts.last() == Some(&text.len()) {
            starts.pop();
        }
        let begin = |line: usize| starts.get(line).copied().unwrap_or(text.len());
        let mut regions: Vec<(usize, usize, Vec<&Edit>)> = Vec::new();
        for edit in &self.edits {
            let first = starts.partition_point(|&at| at <= edit.0).saturating_sub(1);
            let first = if edit.0 == text.len() && text.last() == Some(&'\n') {
                starts.len()
            } else {
                first
            };
            let last = starts.partition_point(|&at| at < edit.1);
            let last = if edit.0 == edit.1 && begin(first) != edit.0 {
                first + 1
            } else {
                last.max(first)
            };
            match regions.last_mut() {
                Some(region) if first <= region.1 => {
                    region.1 = region.1.max(last);
                    region.2.push(edit);
                }
                _ => regions.push((first, last, vec![edit])),
            }
        }
        let line = |mark: char, text: &str| {
            let end = if text.ends_with('\n') {
                ""
            } else {
                "\n\\ No newline at end of file\n"
            };
            format!("{mark}{text}{end}")
        };
        let old = |first: usize, last: usize, mark: char| -> String {
            (first..last)
                .map(|at| {
                    line(
                        mark,
                        &text[begin(at)..begin(at + 1)].iter().collect::<String>(),
                    )
                })
                .collect()
        };
        let mut moved: isize = 0;
        let mut next = 0;
        while next < regions.len() {
            let mut end = next + 1;
            while end < regions.len() && regions[end].0 <= regions[end - 1].1 + 2 * AROUND {
                end += 1;
            }
            let first = regions[next].0.saturating_sub(AROUND);
            let last = (regions[end - 1].1 + AROUND).min(starts.len());
            let mut body = String::new();
            let mut at = first;
            let mut grown: isize = 0;
            for (from, to, edits) in &regions[next..end] {
                body.push_str(&old(at, *from, ' '));
                body.push_str(&old(*from, *to, '-'));
                let new = applied(&text, begin(*from), begin(*to), edits.iter().copied());
                for part in new.split_inclusive('\n') {
                    body.push_str(&line('+', part));
                }
                grown += new.split_inclusive('\n').count() as isize - (to - from) as isize;
                at = *to;
            }
            body.push_str(&old(at, last, ' '));
            let count = last - first;
            let place = |start: isize, count: isize| {
                format!("{},{count}", if count == 0 { start - 1 } else { start })
            };
            let start = first as isize + 1;
            out.push_str(&format!(
                "@@ -{} +{} @@\n{body}",
                place(start, count as isize),
                place(start + moved, count as isize + grown),
            ));
            moved += grown;
            next = end;
        }
        out
    }
}

fn applied<'a>(
    text: &[char],
    from: usize,
    to: usize,
    edits: impl Iterator<Item = &'a Edit>,
) -> String {
    let mut out = String::new();
    let mut at = from;
    for (start, end, new) in edits {
        out.extend(&text[at..*start]);
        out.push_str(new);
        at = *end;
    }
    out.extend(&text[at..to]);
    out
}

fn problem(file: &File) -> Option<String> {
    let error = file.problem.as_ref()?;
    Some(format!(
        "{}:{}: {}",
        shown(&file.path),
        error.line,
        error.message
    ))
}

fn sound(project: &Project) -> Result<(), String> {
    project
        .files
        .iter()
        .find_map(problem)
        .map_or(Ok(()), |problem| {
            Err(format!("{problem}\nfix this first; nothing is changed"))
        })
}

fn made(
    project: &Project,
    mut edits: Edits,
    new: Option<usize>,
) -> Result<(Plan, Project), String> {
    let mut plan = Plan::default();
    let mut after = Project::with(project.drafts.clone());
    for (&file, edits) in &mut edits {
        edits.sort();
        let file_of = &project.files[file];
        let text = applied(&file_of.text, 0, file_of.text.len(), edits.iter());
        after.drafts.insert(file_of.path.clone(), text.clone());
        plan.changes.push(Change {
            path: file_of.path.clone(),
            before: file_of.source.clone(),
            after: text,
            is_new: new == Some(file),
            edits: std::mem::take(edits),
        });
    }
    for file in &project.files {
        after.open(&file.path)?;
    }
    match after.files.iter().find_map(problem) {
        Some(problem) => Err(format!(
            "this would leave an error, so nothing is changed\n{problem}"
        )),
        None => Ok((plan, after)),
    }
}

fn is_name(name: &str) -> Result<(), String> {
    match scan(name).as_ref().map(|(tokens, _)| tokens.as_slice()) {
        Ok([(Token::Ident(found), _)]) if found == name && name != "_" && name != "self" => Ok(()),
        _ => Err(format!("'{name}' cannot be a name")),
    }
}

pub fn find(project: &mut Project, wanted: &str) -> Result<Id, String> {
    let (file, name) = match wanted.rsplit_once(".kp:") {
        Some((file, name)) => (Some(format!("{file}.kp")), name),
        None => (None, wanted),
    };
    let (line, name) = match name.split_once(':') {
        Some((line, name)) => (
            Some(
                line.parse::<usize>()
                    .map_err(|_| format!("'{line}' is not a line number"))?,
            ),
            name,
        ),
        None => (None, name),
    };
    let (owner, member) = match name.split_once('.') {
        Some((owner, member)) => (owner, Some(member)),
        None => (name, None),
    };
    let files = if let Some(file) = &file {
        let file = project.open(Path::new(file))?;
        file..file + 1
    } else {
        let cwd = std::env::current_dir().unwrap_or_default();
        project.open_with(&root(&cwd.canonicalize().unwrap_or(cwd)), owner)?;
        0..project.files.len()
    };
    sound(project)?;
    let mut found: Vec<Id> = Vec::new();
    let mut local: Vec<String> = Vec::new();
    for at in files {
        for (index, meaning) in project.meanings(at).into_iter().enumerate() {
            let place = &project.files[at];
            let mention = &place.mentions[index];
            let Meaning::Known(id) = meaning else {
                continue;
            };
            if mention.name != member.unwrap_or(name)
                || member.is_none() && field_and_name(&place.mentions, index)
            {
                continue;
            }
            let here = if let Some(line) = line {
                place.line_of(mention.at) == line
            } else if member.is_some() {
                id.member.is_some()
                    && project.files[id.file].symbols[id.symbol].name == owner
                    && matches!(mention.role, Role::OwnMember(_))
            } else {
                id.member.is_none()
                    && declares(&mention.role)
                    && project.files[id.file].symbols[id.symbol].top
            };
            if here && !found.contains(&id) {
                found.push(id);
            } else if !here && member.is_none() && declares(&mention.role) {
                local.push(format!("{}:{name}", place.place(mention.at)));
            }
        }
    }
    let which = |places: Vec<String>| {
        format!(
            "there is more than one '{name}', say which: {}",
            places.join(", ")
        )
    };
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] if line.is_none() && !local.is_empty() => Err(format!(
            "no '{name}' at the top level; one inside a function is named with its line: {}",
            local.join(", ")
        )),
        [] => Err(format!(
            "no '{name}' {}",
            match (&file, line) {
                (Some(file), Some(line)) => format!("on line {line} of {file}"),
                (Some(file), None) => format!("in {file}"),
                _ => "in this project".to_string(),
            }
        )),
        many => Err(which(
            many.iter()
                .filter_map(|id| project.definition(id))
                .map(|(file, at)| format!("{}:{name}", project.files[file].place(at)))
                .collect(),
        )),
    }
}

pub fn rename(project: &mut Project, id: &Id, new: &str) -> Result<Plan, String> {
    is_name(new)?;
    let symbol = project.files[id.file].symbols[id.symbol].clone();
    let parameter = id.member.is_none() && project.files[id.file].is_parameter(&symbol);
    let old = id.member.clone().unwrap_or(symbol.name);
    if let (None, Role::Import(path)) = (&id.member, &symbol.role) {
        return Err(format!(
            "'{old}' comes from {path}, which is not here to change"
        ));
    }
    if id.member.is_none() && (symbol.role == Role::Result || matches!(old.as_str(), "self" | "_"))
    {
        return Err(format!(
            "'{old}' has a meaning of its own and keeps its name"
        ));
    }
    if old == new {
        return Err(format!("it is called '{new}' already"));
    }
    let near = project.files[id.file].path.clone();
    if symbol.top || id.member.is_some() || parameter {
        project.open_with(&root(near.parent().unwrap_or(&near)), &old)?;
    }
    sound(project)?;
    let mut edits = Edits::new();
    let mut unsure = Vec::new();
    let mut before = Vec::new();
    let mut file = 0;
    while file < project.files.len() {
        let meanings = project.meanings(file);
        let place = &project.files[file];
        for (index, (mention, meaning)) in place.mentions.iter().zip(&meanings).enumerate() {
            if *meaning == Meaning::Known(id.clone()) {
                let text = if field_and_name(&place.mentions, index) {
                    format!("{new}: {old}")
                } else if index > 0 && field_and_name(&place.mentions, index - 1) {
                    format!("{old}: {new}")
                } else {
                    new.to_string()
                };
                edits.entry(file).or_default().push((
                    mention.at,
                    mention.at + old.chars().count(),
                    text,
                ));
            } else if (id.member.is_some()
                || matches!(mention.role, Role::Argument(_)) && parameter)
                && *meaning == Meaning::Unknown
                && mention.name == old
            {
                unsure.push((place.path.clone(), place.line_of(mention.at), old.clone()));
            }
        }
        before.push(meanings);
        file += 1;
    }
    let (mut plan, mut after) = made(project, edits, None)?;
    plan.unsure = unsure;
    for (file, before) in before.into_iter().enumerate() {
        let then = after.meanings(file);
        let (was, is) = (&project.files[file], &after.files[file]);
        for (index, meaning) in before.iter().enumerate() {
            let expected = match meaning {
                Meaning::Known(found) if found == id && id.member.is_some() => Meaning::Known(Id {
                    member: Some(new.to_string()),
                    ..id.clone()
                }),
                other => other.clone(),
            };
            let same_role = is.mentions.get(index).is_some_and(|mention| {
                std::mem::discriminant(&mention.role)
                    == std::mem::discriminant(&was.mentions[index].role)
            });
            if !same_role || then.get(index) != Some(&expected) {
                return Err(format!(
                    "'{new}' already means something at {}, so nothing is changed",
                    was.place(was.mentions[index].at)
                ));
            }
        }
    }
    Ok(plan)
}

pub fn field_and_name(mentions: &[Mention], index: usize) -> bool {
    matches!(mentions[index].role, Role::Member(_))
        && mentions.get(index + 1).is_some_and(|next| {
            next.at == mentions[index].at && matches!(next.role, Role::Let | Role::Assign)
        })
}

fn with_comments(file: &File, at: usize) -> usize {
    let comments = scan_all(&file.source).map_or_else(|_| Vec::new(), |scanned| scanned.2);
    let mut start = file.start_of(at);
    for &(from, to) in comments.iter().rev() {
        if to + 1 == start && file.start_of(from) == from {
            start = from;
        }
    }
    start
}

fn relative(from: &Path, to: &Path) -> String {
    let from: Vec<_> = from.parent().unwrap_or(from).components().collect();
    let to: Vec<_> = to.components().collect();
    let same = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts = vec!["..".to_string(); from.len() - same];
    parts.extend(
        to[same..]
            .iter()
            .map(|part| part.as_os_str().to_string_lossy().into_owned()),
    );
    parts.join("/")
}

#[derive(Default)]
struct Imports {
    drop: BTreeSet<String>,
    names: BTreeMap<PathBuf, BTreeSet<String>>,
    lines: BTreeSet<String>,
}

fn statement_at(file: &File, at: usize) -> Option<Statement> {
    file.statements
        .iter()
        .find(|statement| statement.block == 0 && (statement.start..statement.end).contains(&at))
        .copied()
}

fn import_edits(project: &Project, at: usize, mut plan: Imports) -> Result<Vec<Edit>, String> {
    let file = &project.files[at];
    let mut edits = Vec::new();
    let mut last = None;
    for statement in file.statements.iter().filter(|one| one.block == 0) {
        let inside: Vec<_> = file
            .mentions
            .iter()
            .filter(|mention| (statement.start..statement.end).contains(&mention.at))
            .collect();
        let Some(Role::Import(path) | Role::Module(path)) =
            inside.first().map(|mention| &mention.role)
        else {
            continue;
        };
        last = Some(file.end_of(statement.end));
        let mut names: Vec<&str> = inside
            .iter()
            .map(|mention| mention.name.as_str())
            .filter(|name| !plan.drop.contains(*name))
            .collect();
        let more = matches!(inside[0].role, Role::Import(_))
            .then(|| project.locate(at, path))
            .flatten()
            .and_then(|path| plan.names.remove(&path))
            .unwrap_or_default();
        names.extend(more.iter().map(String::as_str));
        if names.len() == inside.len() && more.is_empty() {
            continue;
        }
        let text: String = file.text[statement.start..statement.end].iter().collect();
        if text.contains("//") || text.contains("/*") {
            return Err(format!(
                "the import at {} has a comment inside it, move that first",
                file.place(statement.start)
            ));
        }
        edits.push(if names.is_empty() {
            (
                file.start_of(statement.start),
                file.end_of(statement.end),
                String::new(),
            )
        } else {
            (
                statement.start,
                statement.end,
                format!("import {{ {} }} from \"{path}\"", names.join(", ")),
            )
        });
    }
    let mut lines: Vec<String> = plan
        .names
        .iter()
        .map(|(path, names)| {
            let names: Vec<_> = names.iter().map(String::as_str).collect();
            let path = relative(&file.path, path);
            format!("import {{ {} }} from \"{path}\"\n", names.join(", "))
        })
        .collect();
    lines.extend(plan.lines);
    if !lines.is_empty() {
        let mut text = lines.concat();
        let place = last.unwrap_or_else(|| {
            text.push('\n');
            file.statements
                .iter()
                .filter(|one| one.block == 0)
                .map(|one| one.start)
                .min()
                .map_or(0, |start| with_comments(file, start))
        });
        if place > 0 && file.text[place - 1] != '\n' {
            text.insert(0, '\n');
        }
        edits.push((place, place, text));
    }
    Ok(edits)
}

fn signature(
    project: &mut Project,
    file: usize,
    moved: &[String],
    from: &Path,
    to: &Path,
) -> Vec<(usize, String)> {
    let meanings = project.meanings(file);
    let mut out = Vec::new();
    for (index, meaning) in meanings.into_iter().enumerate() {
        let mention = &project.files[file].mentions[index];
        if mention.name.is_empty() || matches!(mention.role, Role::Import(_) | Role::Module(_)) {
            continue;
        }
        let text = match meaning {
            Meaning::Nothing => format!("no {}", mention.name),
            Meaning::Unknown => format!("unknown {}", mention.name),
            Meaning::Known(id) => {
                let place = &project.files[id.file];
                let symbol = &place.symbols[id.symbol];
                if matches!(symbol.role, Role::Module(_)) {
                    continue;
                }
                let path = if place.path == from && symbol.top && moved.contains(&symbol.name) {
                    to
                } else {
                    &place.path
                };
                let path = if symbol.top {
                    shown(path)
                } else {
                    String::new()
                };
                format!("{path} {} {:?}", symbol.name, id.member)
            }
        };
        out.push((mention.at, text));
    }
    out
}

fn import_loop(project: &mut Project, start: usize) -> Option<usize> {
    let mut seen = HashSet::new();
    let mut next = vec![start];
    while let Some(file) = next.pop() {
        let paths: BTreeSet<String> = project.files[file]
            .mentions
            .iter()
            .filter_map(|mention| match &mention.role {
                Role::Import(path) | Role::Module(path) => Some(path.clone()),
                _ => None,
            })
            .collect();
        for path in paths {
            let Some(found) = project
                .locate(file, &path)
                .and_then(|path| project.open(&path).ok())
            else {
                continue;
            };
            if found == start {
                return Some(file);
            }
            if seen.insert(found) {
                next.push(found);
            }
        }
    }
    None
}

fn passed_on(project: &Project, from: usize, name: &str) -> bool {
    let path = &project.files[from].path;
    (0..project.files.len())
        .filter(|&file| file != from)
        .any(|file| {
            let place = &project.files[file];
            let leads = |to: &str| project.locate(file, to).as_ref() == Some(path);
            place.mentions.iter().any(|mention| match &mention.role {
                Role::Import(to) => mention.name == name && leads(to),
                Role::Member(Some(owner)) if mention.name == name => {
                    place.symbols.iter().any(|symbol| {
                        matches!(&symbol.role, Role::Module(to) if leads(to))
                            && place
                                .mentions
                                .iter()
                                .any(|one| one.at == *owner && one.name == symbol.name)
                    })
                }
                _ => false,
            })
        })
}

fn missing_import(project: &mut Project) -> Option<String> {
    for file in 0..project.files.len() {
        for symbol in 0..project.files[file].symbols.len() {
            let found = project.files[file].symbols[symbol].clone();
            let Role::Import(path) = &found.role else {
                continue;
            };
            if !path.ends_with(".kp") {
                continue;
            }
            let (at, last) = project.follow(file, symbol);
            if let Role::Import(path) = &project.files[at].symbols[last].role
                && path.ends_with(".kp")
            {
                return Some(format!(
                    "'{}' would not be found by {}, so nothing is changed",
                    found.name,
                    project.files[file].place(found.at)
                ));
            }
        }
    }
    None
}

pub fn relocate(project: &mut Project, names: &[String], to: &str) -> Result<Plan, String> {
    if !to.ends_with(".kp") {
        return Err(format!("'{to}' should be a file, like shapes.kp"));
    }
    let mut ids: Vec<Id> = Vec::new();
    for name in names {
        let id = find(project, name)?;
        let file = &project.files[id.file];
        let symbol = &file.symbols[id.symbol];
        if id.member.is_some()
            || !symbol.top
            || matches!(symbol.role, Role::Import(_) | Role::Module(_))
        {
            return Err(format!(
                "'{name}' cannot be moved, only what a file declares at its top level can"
            ));
        }
        if ids.first().is_some_and(|first| first.file != id.file) {
            return Err("names moved together have to come from one file".to_string());
        }
        ids.push(id);
    }
    let from = ids[0].file;
    let cwd = std::env::current_dir().unwrap_or_default();
    let dest = plain(&cwd.canonicalize().unwrap_or(cwd).join(to));
    let dest = dest.canonicalize().unwrap_or(dest);
    let is_new = !dest.exists();
    if is_new {
        if !dest.parent().is_some_and(Path::is_dir) {
            return Err(format!("the folder of {to} does not exist"));
        }
        project.drafts.insert(dest.clone(), String::new());
    }
    let near = project.files[from].path.clone();
    let moved: Vec<String> = ids
        .iter()
        .map(|id| project.files[from].symbols[id.symbol].name.clone())
        .collect();
    for name in &moved {
        project.open_with(&root(near.parent().unwrap_or(&near)), name)?;
    }
    let into = project.open(&dest)?;
    sound(project)?;
    if into == from {
        return Err(format!("'{}' is in {to} already", moved[0]));
    }

    let mut already: BTreeSet<usize> = BTreeSet::new();
    for symbol in 0..project.files[from].symbols.len() {
        let found = project.files[from].symbols[symbol].clone();
        if found.top
            && let Some(there) = project.files[into].top(&found.name)
            && project.follow(into, there) == project.follow(from, symbol)
        {
            already.insert(symbol);
        }
    }
    let source = &project.files[from];
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (index, mention) in source.mentions.iter().enumerate() {
        if declares(&mention.role)
            && ids.iter().any(|id| source.symbol(index) == Some(id.symbol))
            && let Some(statement) = statement_at(source, mention.at)
        {
            ranges.push((
                with_comments(source, statement.start),
                source.end_of(statement.end),
            ));
        }
    }
    ranges.sort_unstable();
    ranges.dedup();
    if ranges.len() != ids.len() {
        return Err("a name that is declared twice cannot be moved".to_string());
    }
    let inside = |at: usize| {
        ranges
            .iter()
            .any(|&(start, end)| (start..end).contains(&at))
    };

    let mut plans: BTreeMap<usize, Imports> = BTreeMap::new();
    let mut edits = Edits::new();
    let mut within: BTreeMap<usize, bool> = BTreeMap::new();
    let mut both: BTreeSet<usize> = BTreeSet::new();
    let mut assigned: BTreeSet<usize> = BTreeSet::new();
    for (index, mention) in source.mentions.iter().enumerate() {
        let Some(symbol) = source.symbol(index).filter(|&at| source.symbols[at].top) else {
            continue;
        };
        if matches!(mention.role, Role::Assign | Role::Update) {
            assigned.insert(symbol);
        }
        let here = inside(mention.at);
        if matches!(mention.role, Role::Import(_) | Role::Module(_)) {
            continue;
        }
        if *within.entry(symbol).or_insert(here) != here {
            both.insert(symbol);
        }
    }
    if let Some(&symbol) = both.intersection(&assigned).next() {
        return Err(format!(
            "'{}' is given new values, which one file cannot see from another, so what uses it has to stay with it",
            source.symbols[symbol].name
        ));
    }
    for (&symbol, &here) in &within {
        let found = &source.symbols[symbol];
        let crosses = both.contains(&symbol);
        let is_moved = ids.iter().any(|id| id.symbol == symbol);
        match &found.role {
            _ if is_moved => {
                if crosses {
                    let plan = plans.entry(from).or_default();
                    plan.names
                        .entry(dest.clone())
                        .or_default()
                        .insert(found.name.clone());
                }
            }
            Role::Import(path) | Role::Module(path) if here || crosses => {
                let target = project.locate(from, path);
                let module = matches!(found.role, Role::Module(_));
                if module && target.as_deref() == Some(&dest) {
                    return Err(format!(
                        "what is moved reaches {to} as '{}', which has no name inside {to} itself",
                        found.name
                    ));
                }
                if !crosses {
                    let plan = plans.entry(from).or_default();
                    plan.drop.insert(found.name.clone());
                }
                if target.as_deref() == Some(&dest) {
                    continue;
                }
                let known = already.contains(&symbol)
                    || module
                        && project.files[into].top(&found.name).is_some_and(|top| {
                            matches!(&project.files[into].symbols[top].role, Role::Module(there)
                                if project.locate(into, there) == target)
                        });
                if known {
                    continue;
                }
                let plan = plans.entry(into).or_default();
                match target {
                    Some(target) if path.ends_with(".kp") && !module => {
                        plan.names
                            .entry(target)
                            .or_default()
                            .insert(found.name.clone());
                    }
                    target => {
                        let path = match target {
                            Some(target) if path.ends_with(".kp") => relative(&dest, &target),
                            _ => path.clone(),
                        };
                        let name = &found.name;
                        plan.lines.insert(if module {
                            format!("import {name} from \"{path}\"\n")
                        } else {
                            format!("import {{ {name} }} from \"{path}\"\n")
                        });
                    }
                }
            }
            _ if crosses && !already.contains(&symbol) => {
                let plan = plans.entry(into).or_default();
                plan.names
                    .entry(near.clone())
                    .or_default()
                    .insert(found.name.clone());
            }
            _ => {}
        }
    }

    for name in plans
        .get(&from)
        .map(|plan| plan.drop.clone())
        .unwrap_or_default()
    {
        project.open_with(&root(near.parent().unwrap_or(&near)), &name)?;
        if let Some(plan) = plans.get_mut(&from)
            && passed_on(project, from, &name)
        {
            plan.drop.remove(&name);
        }
    }
    sound(project)?;

    let mut used_in_dest = false;
    let mut file = 0;
    while file < project.files.len() {
        if file == from {
            file += 1;
            continue;
        }
        let meanings = project.meanings(file);
        let here: Vec<bool> = moved
            .iter()
            .zip(&ids)
            .map(|(name, id)| {
                let top = project.files[file].top(name);
                top.is_some_and(|top| project.follow(file, top) == (id.file, id.symbol))
            })
            .collect();
        let place = &project.files[file];
        for (mention, meaning) in place.mentions.iter().zip(meanings) {
            let Meaning::Known(id) = meaning else {
                continue;
            };
            if id.member.is_some() || !ids.contains(&id) {
                continue;
            }
            used_in_dest |= file == into;
            let direct = |path: &str| project.locate(file, path).as_deref() == Some(near.as_path());
            match &mention.role {
                Role::Import(path) if direct(path) => {
                    let plan = plans.entry(file).or_default();
                    plan.drop.insert(mention.name.clone());
                    if file != into {
                        plan.names
                            .entry(dest.clone())
                            .or_default()
                            .insert(mention.name.clone());
                    }
                }
                Role::Member(Some(owner)) => {
                    let module = place.symbols.iter().find(|symbol| {
                        symbol.top
                            && matches!(&symbol.role, Role::Module(path)
                                if project.locate(file, path).as_deref() == Some(&*dest))
                    });
                    let name = &mention.name;
                    let text = match module {
                        Some(module) => format!("{}.{name}", module.name),
                        None => name.clone(),
                    };
                    let at_hand = moved
                        .iter()
                        .zip(&here)
                        .any(|(one, here)| one == name && *here);
                    if module.is_none() && file != into && !at_hand {
                        let plan = plans.entry(file).or_default();
                        plan.names
                            .entry(dest.clone())
                            .or_default()
                            .insert(name.clone());
                    }
                    edits.entry(file).or_default().push((
                        *owner,
                        mention.at + name.chars().count(),
                        text,
                    ));
                }
                _ => {}
            }
        }
        file += 1;
    }

    let source = &project.files[from];
    let mut text = String::new();
    for &(start, end) in &ranges {
        if !text.is_empty() {
            text.push('\n');
        }
        text.extend(&source.text[start..end]);
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let blank_above = start == 0 || source.text[..start].ends_with(&['\n', '\n']);
        let (mut start, mut end) = (start, end);
        let done = edits
            .get(&from)
            .and_then(|edits| edits.last())
            .map_or(0, |edit| edit.1);
        while end == source.text.len()
            && start > done
            && source.text[..start].ends_with(&['\n', '\n'])
        {
            start -= 1;
        }
        while blank_above && source.text.get(end) == Some(&'\n') {
            end += 1;
        }
        edits
            .entry(from)
            .or_default()
            .push((start, end, String::new()));
    }
    let mut signatures: Vec<Vec<(usize, String)>> = (0..project.files.len())
        .map(|file| signature(project, file, &moved, &near, &dest))
        .collect();

    let target = &project.files[into];
    let after_imports = target
        .mentions
        .iter()
        .filter(|mention| matches!(mention.role, Role::Import(_) | Role::Module(_)))
        .filter_map(|mention| statement_at(target, mention.at))
        .map(|statement| target.end_of(statement.end))
        .max();
    let place = if used_in_dest {
        after_imports.unwrap_or(0)
    } else {
        target.text.len()
    };
    let has_imports = after_imports.is_some()
        || plans
            .get(&into)
            .is_some_and(|plan| !plan.names.is_empty() || !plan.lines.is_empty());
    let before: String = target.text[..place].iter().collect();
    let opened = if before.is_empty() || before.ends_with("\n\n") {
        ""
    } else if before.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    };
    let opened = if used_in_dest && has_imports {
        "\n"
    } else {
        opened
    };
    for (file, plan) in plans {
        let more = import_edits(project, file, plan)?;
        edits.entry(file).or_default().extend(more);
    }
    let edits_there = edits.entry(into).or_default();
    if let Some(same) = edits_there
        .iter_mut()
        .find(|edit| edit.0 == place && edit.1 == place)
    {
        let gap = if same.2.ends_with("\n\n") || same.2.is_empty() {
            ""
        } else {
            "\n"
        };
        same.2.push_str(&format!("{gap}{text}"));
    } else {
        edits_there.push((place, place, format!("{opened}{text}")));
    }

    let (gone, kept): (Vec<_>, Vec<_>) =
        signatures[from].drain(..).partition(|(at, _)| inside(*at));
    signatures[from] = kept;
    let split = signatures[into].partition_point(|(at, _)| *at < place);
    signatures[into].splice(split..split, gone);

    let (plan, mut after) = made(project, edits, is_new.then_some(into))?;
    for file in [from, into] {
        if let Some(other) = import_loop(&mut after, file) {
            return Err(format!(
                "{} and {} would import each other, so nothing is changed; move what they share too",
                shown(&after.files[file].path),
                shown(&after.files[other].path)
            ));
        }
    }
    if let Some(message) = missing_import(&mut after) {
        return Err(message);
    }
    for (file, expected) in signatures.into_iter().enumerate() {
        let found = signature(&mut after, file, &[], &near, &dest);
        let same = |a: &str, b: &str| {
            let untyped = |a: &str, b: &str| {
                a.strip_prefix("unknown ")
                    .is_some_and(|name| b.ends_with(&format!(" Some({name:?})")))
            };
            a == b || untyped(a, b) || untyped(b, a)
        };
        let differs = expected.len() != found.len()
            || expected
                .iter()
                .zip(&found)
                .any(|((_, a), (_, b))| !same(a, b));
        if differs {
            let at = expected
                .iter()
                .zip(&found)
                .find(|((_, a), (_, b))| !same(a, b))
                .map_or(0, |(_, (at, _))| *at);
            let place = &after.files[file];
            let name = place.mentions.iter().find(|mention| mention.at == at);
            return Err(format!(
                "'{}' would mean something else in {}, so nothing is changed",
                name.map_or("a name", |mention| mention.name.as_str()),
                shown(&place.path)
            ));
        }
    }
    Ok(plan)
}

fn written(ty: &Type) -> Option<String> {
    let known = match ty {
        Type::Any | Type::None | Type::Param(_) | Type::Named(..) => false,
        Type::StructDef(_) | Type::EnumDef(_) => false,
        Type::Struct(name, args) | Type::Enum(name, args) => {
            let known = |arg: &Type| *arg == Type::Any || written(arg).is_some();
            name.home.is_none() && args.iter().all(known)
        }
        Type::List(inner) | Type::Set(inner) => **inner == Type::Any || written(inner).is_some(),
        Type::Map(key, value) => {
            let any = |ty: &Type| *ty == Type::Any || written(ty).is_some();
            any(key) && any(value)
        }
        Type::Optional(inner) => written(inner).is_some(),
        Type::Function(params, returns) => params
            .iter()
            .chain([&**returns])
            .all(|ty| written(ty).is_some()),
        _ => true,
    };
    known.then(|| ty.to_string())
}

pub fn extract(
    project: &mut Project,
    at: usize,
    first: usize,
    last: usize,
    name: &str,
) -> Result<Plan, String> {
    is_name(name)?;
    sound(project)?;
    let file = &project.files[at];
    let lines = file.source.lines().count();
    if first == 0 || first > last || last > lines {
        return Err(format!(
            "{} has {lines} lines, not {first} to {last}",
            shown(&file.path)
        ));
    }
    let starts: Vec<usize> = std::iter::once(0)
        .chain(
            (0..file.text.len())
                .filter(|&at| file.text[at] == '\n')
                .map(|at| at + 1),
        )
        .collect();
    let (from, to) = (starts[first - 1], file.end_of(starts[last - 1]));
    let within: Vec<Statement> = file
        .statements
        .iter()
        .filter(|one| one.start >= from && one.end <= to)
        .copied()
        .collect();
    let mut chosen: Vec<Statement> = within
        .iter()
        .filter(|one| {
            !within.iter().any(|other| {
                (other.start, other.end) != (one.start, one.end)
                    && other.start <= one.start
                    && one.end <= other.end
            })
        })
        .copied()
        .collect();
    chosen.sort_by_key(|one| one.start);
    let covered = |at: usize| chosen.iter().any(|one| (one.start..one.end).contains(&at));
    let (tokens, spans) = scan(&file.source).map_err(|error| error.message)?;
    let whole = tokens
        .iter()
        .zip(&spans)
        .all(|((token, _), &(start, end))| {
            *token == Token::Newline || end <= from || start >= to || covered(start)
        });
    let (Some(begin), Some(end)) = (chosen.first().copied(), chosen.last().copied()) else {
        return Err(format!(
            "there is no whole statement on lines {first} to {last}"
        ));
    };
    if !whole || chosen.iter().any(|one| one.block != begin.block) {
        return Err(format!(
            "lines {first} to {last} are not whole statements of one block"
        ));
    }
    if file.mentions.iter().any(|mention| mention.name == name) {
        return Err(format!(
            "'{name}' already means something in {}",
            shown(&file.path)
        ));
    }
    let inside = |at: usize| (from..to).contains(&at);
    let base = file
        .mentions
        .iter()
        .zip(&file.depths)
        .filter(|(mention, _)| inside(mention.at))
        .map(|(_, &depth)| depth)
        .min()
        .unwrap_or(0);

    let mut returns = false;
    let mut scopes = Vec::new();
    for (mention, &depth) in file.mentions.iter().zip(&file.depths) {
        if !inside(mention.at) {
            continue;
        }
        match &mention.role {
            Role::Enter(scope) => scopes.push(*scope),
            Role::Leave => {
                scopes.pop();
            }
            Role::Return if depth == base => returns = true,
            Role::Jump
                if !scopes
                    .iter()
                    .rev()
                    .take_while(|scope| **scope != Scope::Function)
                    .any(|scope| *scope == Scope::Loop) =>
            {
                return Err(format!(
                    "the break or continue at {} belongs to a loop around these lines",
                    file.place(mention.at)
                ));
            }
            _ => {}
        }
    }
    let ends_with_return = file
        .mentions
        .iter()
        .any(|mention| mention.role == Role::Return && mention.at == end.start);
    if returns && !ends_with_return {
        return Err(
            "these lines return from the function around them, but do not always; end them with the last return"
                .to_string(),
        );
    }

    let mut inputs: Vec<usize> = Vec::new();
    let mut outputs: Vec<usize> = Vec::new();
    for symbol in 0..file.symbols.len() {
        let found = &file.symbols[symbol];
        let places: Vec<(&Role, usize, usize)> = file
            .mentions
            .iter()
            .enumerate()
            .filter(|(index, _)| file.symbol(*index) == Some(symbol))
            .map(|(index, mention)| (&mention.role, mention.at, file.depths[index]))
            .collect();
        let here = |wanted: &dyn Fn(&Role) -> bool, within: bool| {
            places
                .iter()
                .any(|(role, at, _)| inside(*at) == within && wanted(role))
        };
        let uses = |role: &Role| matches!(role, Role::Use | Role::Update);
        let sets = |role: &Role| matches!(role, Role::Assign | Role::Update);
        let declared_here = here(&declares, true);
        let used_here = here(&uses, true) || here(&sets, true);
        if !declared_here && !used_here {
            continue;
        }
        if declared_here && here(&|_| true, false) && found.role != Role::Let
            || !found.top && !declared_here && found.role != Role::Let
        {
            return Err(format!(
                "'{}' at {} is needed on both sides of the new function",
                found.name,
                file.place(found.at)
            ));
        }
        let input = !found.top && used_here && here(&declares, false);
        let output =
            !returns && here(&uses, false) && (declared_here || !found.top && here(&sets, true));
        if !input && !output {
            continue;
        }
        let deeper = places.iter().any(|(_, _, depth)| *depth > found.depth);
        if deeper && (found.top || places.iter().any(|(role, ..)| sets(role))) {
            return Err(format!(
                "'{}' is shared with a function that would not see it change",
                found.name
            ));
        }
        if input {
            inputs.push(symbol);
        }
        if output {
            outputs.push(symbol);
        }
    }
    let first_use = |symbol: &usize| {
        (0..file.mentions.len())
            .find(|&index| inside(file.mentions[index].at) && file.symbol(index) == Some(*symbol))
    };
    inputs.sort_by_key(first_use);
    let name_of = |symbol: &usize| file.symbols[*symbol].name.as_str();
    if outputs.len() > 1 {
        let names: Vec<&str> = outputs.iter().map(name_of).collect();
        return Err(format!(
            "these lines leave more than one value for what follows: {}",
            names.join(", ")
        ));
    }
    let type_of = |symbol: &usize, until: usize| {
        file.types
            .iter()
            .filter(|(line, name, _)| *line <= until && name == name_of(symbol))
            .max_by_key(|(line, ..)| *line)
            .and_then(|(.., ty)| written(ty))
    };
    let arguments: Vec<&str> = inputs.iter().map(name_of).collect();
    let call = format!("{name}({})", arguments.join(", "));
    let call = match outputs.first() {
        _ if returns => format!("return {call}"),
        Some(output) => {
            let declared = file.mentions.iter().enumerate().any(|(index, mention)| {
                inside(mention.at) && declares(&mention.role) && file.symbol(index) == Some(*output)
            });
            let word = if declared { "let " } else { "" };
            format!("{word}{} = {call}", name_of(output))
        }
        None => call,
    };
    let indent = begin.start - file.start_of(begin.start);
    let mut body = String::new();
    let moved: String = file.text[from..to].iter().collect();
    for (line, &start) in moved.lines().zip(&starts[first - 1..]) {
        if spans
            .iter()
            .any(|&(open, close)| open < start && start < close)
        {
            body.push_str(line);
            body.push('\n');
            continue;
        }
        let blank = line
            .chars()
            .take(indent)
            .take_while(|c| c.is_whitespace())
            .count();
        let text: String = line.chars().skip(blank).collect();
        if !text.trim().is_empty() {
            body.push_str("    ");
            body.push_str(&text);
        }
        body.push('\n');
    }
    if let Some(output) = outputs.first() {
        body.push_str(&format!("    return {}\n", name_of(output)));
    }
    let above = if begin.block == 0 {
        from
    } else {
        file.statements
            .iter()
            .find(|one| one.block == 0 && one.start <= from && to <= file.end_of(one.end))
            .map_or(0, |one| with_comments(file, one.start))
    };
    let pad: String = file.text[file.start_of(begin.start)..begin.start]
        .iter()
        .collect();
    let end_line = if file.text[..to].ends_with(&['\n']) {
        "\n"
    } else {
        ""
    };
    let replaced = format!("{pad}{call}{end_line}");

    let mut problem = String::new();
    let mut uses = String::new();
    for typed in [true, true, true, true, true, false, false] {
        let with_type = |symbol: &usize, until, lead: &str| {
            type_of(symbol, until)
                .filter(|_| typed)
                .map_or(String::new(), |ty| format!("{lead}{ty}"))
        };
        let params: Vec<String> = inputs
            .iter()
            .map(|symbol| format!("{}{}", name_of(symbol), with_type(symbol, first, ": ")))
            .collect();
        let gives = outputs
            .first()
            .map_or(String::new(), |symbol| with_type(symbol, last, " -> "));
        let open = if uses.is_empty() {
            " {".to_string()
        } else {
            format!("\n    uses {uses}\n{{")
        };
        let function = format!(
            "fn {name}({}){gives}{open}\n{body}}}\n\n",
            params.join(", ")
        );
        let edits = if above == from {
            vec![(from, to, format!("{function}{replaced}"))]
        } else {
            vec![(above, above, function), (from, to, replaced.clone())]
        };
        match made(project, Edits::from([(at, edits)]), None) {
            Ok((plan, _)) => return Ok(plan),
            Err(message) => {
                let says = format!("the signature of {name} should say 'uses ");
                if let Some((_, needed)) = message.split_once(&says) {
                    uses = needed.split('\'').next().unwrap_or_default().to_string();
                }
                problem = message;
            }
        }
    }
    Err(problem)
}

#[cfg(test)]
mod tests;
