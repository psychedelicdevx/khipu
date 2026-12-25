use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value as Json, json};

use crate::checker::{Checker, Files};
use crate::error::{Error, underline};
use crate::format::format;
use crate::names::{File, Id, Meaning, Project, shown};
use crate::parser::{Parser, Role, Type};

pub(crate) const KEYWORDS: [&str; 22] = [
    "let", "fn", "return", "if", "else", "while", "for", "in", "break", "continue", "import",
    "from", "struct", "enum", "match", "true", "false", "none", "test", "select", "before",
    "after",
];

struct Document {
    text: String,
    errors: Vec<Error>,
    latest: Checker,
    good: Option<Checker>,
}

impl Document {
    fn new(text: String, files: Files) -> Self {
        let mut checker = Checker::with_library();
        checker.files = files;
        let mut errors: Vec<Error> = Parser::parse(&text)
            .and_then(|program| checker.check(&program))
            .err()
            .into_iter()
            .collect();
        errors.append(&mut checker.more);
        for error in &mut errors {
            if let (Some(file), Some(line)) = (&error.file, checker.import_of(error)) {
                error.message = format!("{}:{}: {}", shown(file), error.line, error.message);
                error.line = line;
                error.file = None;
                error.column = None;
            }
        }
        Document {
            text,
            errors,
            latest: checker,
            good: None,
        }
    }

    fn update(&mut self, text: String, files: Files) {
        let next = Document::new(text, files);
        let good = match (next.errors.is_empty(), self.good.take()) {
            (true, _) => None,
            (false, good) => good.or_else(|| {
                self.errors
                    .is_empty()
                    .then(|| std::mem::replace(&mut self.latest, Checker::with_library()))
            }),
        };
        *self = Document { good, ..next };
    }

    fn checker(&self) -> &Checker {
        match (self.errors.is_empty(), &self.good) {
            (false, Some(good)) => good,
            _ => &self.latest,
        }
    }

    fn diagnostics(&self) -> Json {
        let errors = self
            .errors
            .iter()
            .map(|error| self.diagnostic(error, 1, &error.message));
        let holes = self.latest.holes.iter().map(|hole| {
            let found = hole.found();
            let mut lines = vec![found.message.clone()];
            lines.extend(hole.notes());
            self.diagnostic(&found, 2, &lines.join("\n"))
        });
        errors.chain(holes).collect()
    }

    fn diagnostic(&self, error: &Error, severity: u8, message: &str) -> Json {
        let line = error.line.saturating_sub(1);
        let text = self.text.lines().nth(line).unwrap_or("");
        let (start, width) = error
            .column
            .filter(|&(start, _)| start <= text.chars().count())
            .unwrap_or_else(|| underline(text, &error.message));
        let mut found = json!({
            "range": {
                "start": { "line": line, "character": start },
                "end": { "line": line, "character": start + width },
            },
            "severity": severity,
            "source": "khipu",
            "message": message,
        });
        if let Some(code) = error.code() {
            found["code"] = json!(code);
        }
        found
    }

    fn type_of(&self, name: &str, line: usize) -> Option<Type> {
        let checker = self.checker();
        let mut best: Option<&Type> = None;
        for (declared, found, ty) in &checker.names {
            if found == name && (best.is_none() || *declared <= line + 1) {
                best = Some(ty);
            }
        }
        best.or_else(|| checker.global(name)).cloned()
    }

    fn word_at(&self, line: usize, column: usize) -> Option<(String, Option<String>)> {
        let chars: Vec<char> = self.text.lines().nth(line)?.chars().collect();
        let is_name = |c: &char| c.is_alphanumeric() || *c == '_';
        let mut start = column.min(chars.len());
        while start > 0 && is_name(&chars[start - 1]) {
            start -= 1;
        }
        let mut end = column.min(chars.len());
        while end < chars.len() && is_name(&chars[end]) {
            end += 1;
        }
        let word: String = chars[start..end].iter().collect();
        let receiver = (start > 0 && chars[start - 1] == '.').then(|| {
            let mut from = start - 1;
            while from > 0 && is_name(&chars[from - 1]) {
                from -= 1;
            }
            chars[from..start - 1].iter().collect::<String>()
        });
        Some((word, receiver))
    }

    fn members_of(&self, receiver: &str, line: usize) -> Vec<(String, Type)> {
        self.type_of(receiver, line)
            .map_or(Vec::new(), |ty| self.checker().members(ty.plain()))
    }

    fn header(&self, owner: Option<&Type>, name: &str) -> Option<String> {
        let owner = match owner.map(Type::plain) {
            Some(Type::Struct(owner, _) | Type::StructDef(owner)) => Some(&*owner.text),
            Some(_) => return None,
            None => None,
        };
        let item = crate::api::outline(&self.text)
            .into_iter()
            .find(|item| item.name == owner.unwrap_or(name))?;
        let starts = |line: &str| {
            let rest = line
                .trim_start()
                .strip_prefix("fn ")
                .and_then(|line| line.strip_prefix(name));
            rest.is_some_and(|rest| rest.starts_with(['(', '<']))
        };
        let line = item.text.lines().find(|line| starts(line))?;
        Some(line.trim_start().to_string())
    }

    fn hover(&self, line: usize, column: usize) -> Option<String> {
        let (word, receiver) = self.word_at(line, column)?;
        if word.is_empty() {
            return None;
        }
        let ty = match &receiver {
            Some(receiver) => self
                .members_of(receiver, line)
                .into_iter()
                .find(|(name, _)| *name == word)
                .map(|(_, ty)| ty)?,
            None => self.type_of(&word, line)?,
        };
        let owner = receiver.and_then(|receiver| self.type_of(&receiver, line));
        let body = match &ty {
            Type::Function(..) => self
                .header(owner.as_ref(), &word)
                .unwrap_or_else(|| format!("{word}: {ty}")),
            Type::Alias(name, inner) if *name.text == *word => format!("type {word} = {inner}"),
            Type::StructDef(_) | Type::EnumDef(_) => {
                let whole = self.checker().whole(&ty);
                let (keyword, kind) = match &ty {
                    Type::StructDef(_) => ("struct", &whole),
                    _ => ("enum", &ty),
                };
                let members: Vec<String> = self
                    .checker()
                    .members(kind)
                    .into_iter()
                    .map(|(name, ty)| format!("    {name}: {ty}"))
                    .collect();
                format!("{keyword} {whole} {{\n{}\n}}", members.join("\n"))
            }
            _ => format!("{word}: {ty}"),
        };
        Some(format!("```khipu\n{body}\n```"))
    }

    fn formatted(&self) -> Option<Json> {
        let formatted = format(&self.text).ok()?;
        let lines = self.text.lines().count() + 1;
        Some(json!([{
            "range": {
                "start": { "line": 0, "character": 0 },
                "end": { "line": lines, "character": 0 },
            },
            "newText": formatted,
        }]))
    }

    fn completions(&self, line: usize, column: usize) -> Vec<Json> {
        let Some((_, receiver)) = self.word_at(line, column) else {
            return Vec::new();
        };
        if let Some(receiver) = receiver {
            return self
                .members_of(&receiver, line)
                .into_iter()
                .map(|(name, ty)| {
                    let kind = if matches!(ty, Type::Function(..)) {
                        2
                    } else {
                        5
                    };
                    json!({ "label": name, "kind": kind, "detail": ty.to_string() })
                })
                .collect();
        }
        let checker = self.checker();
        let mut seen: HashMap<&str, &Type> = HashMap::new();
        for (name, ty) in checker.globals() {
            if !name.contains('#') {
                seen.insert(name, ty);
            }
        }
        for (declared, name, ty) in &checker.names {
            if *declared <= line + 1 || !seen.contains_key(name.as_str()) {
                seen.insert(name, ty);
            }
        }
        let mut items: Vec<Json> = seen
            .into_iter()
            .map(|(name, ty)| {
                let kind = match ty {
                    Type::Function(..) => 3,
                    Type::Any if checker.global(name).is_some() => 3,
                    Type::StructDef(_) => 22,
                    Type::EnumDef(_) => 13,
                    Type::Alias(own, _) if *own.text == *name => 22,
                    _ => 6,
                };
                json!({ "label": name, "kind": kind, "detail": ty.to_string() })
            })
            .collect();
        items.extend(
            KEYWORDS
                .iter()
                .map(|word| json!({ "label": word, "kind": 14 })),
        );
        items
    }
}

#[must_use]
pub fn names_at(checker: Checker, text: &str, line: usize, column: usize) -> Vec<String> {
    let document = Document {
        text: text.to_string(),
        errors: Vec::new(),
        latest: checker,
        good: None,
    };
    let items = document.completions(line, column);
    let labels = items.iter().filter_map(|item| item["label"].as_str());
    labels.map(str::to_string).collect()
}

fn read(input: &mut impl BufRead) -> Option<Json> {
    let mut length = None;
    loop {
        let mut header = String::new();
        if input.read_line(&mut header).ok()? == 0 {
            return None;
        }
        let header = header.trim();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header.strip_prefix("Content-Length:") {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let mut body = vec![0; length?];
    input.read_exact(&mut body).ok()?;
    serde_json::from_slice(&body).ok()
}

fn send(out: &mut impl Write, message: Json) {
    let body = message.to_string();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{body}", body.len());
    let _ = out.flush();
}

fn position(params: &Json) -> (usize, usize) {
    let at = &params["position"];
    (
        at["line"].as_u64().unwrap_or(0) as usize,
        at["character"].as_u64().unwrap_or(0) as usize,
    )
}

#[cfg(target_arch = "wasm32")]
fn path_of(_: &str) -> Option<PathBuf> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn path_of(uri: &str) -> Option<PathBuf> {
    let path = uri.strip_prefix("file://")?.replace('+', "%2B");
    let path = PathBuf::from(crate::encoding::percent_decode(&path));
    Some(path.canonicalize().unwrap_or(path))
}

fn uri_of(path: &Path, documents: &HashMap<String, Document>) -> String {
    let open = documents
        .keys()
        .find(|uri| path_of(uri).as_deref() == Some(path));
    open.cloned().unwrap_or_else(|| {
        let mut uri = "file://".to_string();
        for byte in path.to_string_lossy().bytes() {
            if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
                uri.push(char::from(byte));
            } else {
                uri.push_str(&format!("%{byte:02X}"));
            }
        }
        uri
    })
}

fn offset(file: &File, line: usize, character: usize) -> usize {
    let mut at = 0;
    for _ in 0..line {
        at = file.end_of(at);
    }
    let mut left = character;
    while left > 0 && file.text.get(at).is_some_and(|&c| c != '\n') {
        left = left.saturating_sub(file.text[at].len_utf16());
        at += 1;
    }
    at
}

fn range(file: &File, start: usize, end: usize) -> Json {
    let place = |at: usize| {
        let units: usize = file.text[file.start_of(at)..at]
            .iter()
            .map(|c| c.len_utf16())
            .sum();
        json!({ "line": file.line_of(at) - 1, "character": units })
    };
    json!({ "start": place(start), "end": place(end) })
}

fn drafts(documents: &HashMap<String, Document>) -> HashMap<PathBuf, String> {
    documents
        .iter()
        .filter_map(|(uri, document)| Some((path_of(uri)?, document.text.clone())))
        .collect()
}

fn beside(documents: &HashMap<String, Document>, uri: &str) -> Files {
    path_of(uri).map_or_else(Files::default, |path| {
        Files::default().with(&path, drafts(documents))
    })
}

fn check_others(documents: &mut HashMap<String, Document>, changed: &str) -> Vec<String> {
    let mut others: Vec<String> = documents
        .iter()
        .filter(|(uri, document)| *uri != changed && document.text.contains("import"))
        .map(|(uri, _)| uri.clone())
        .collect();
    others.retain(|uri| {
        let files = beside(documents, uri);
        documents.get_mut(uri).is_some_and(|document| {
            let before = document.diagnostics();
            document.update(document.text.clone(), files);
            document.diagnostics() != before
        })
    });
    others
}

fn named_at(
    documents: &HashMap<String, Document>,
    uri: &str,
    at: (usize, usize),
) -> Option<(Project, Id)> {
    let mut project = Project::with(drafts(documents));
    let file = project.open(&path_of(uri)?).ok()?;
    let place = &project.files[file];
    let at = offset(place, at.0, at.1);
    let mention = place.mentions.iter().position(|mention| {
        !mention.name.is_empty()
            && (mention.at..=mention.at + mention.name.chars().count()).contains(&at)
            && mention.role != Role::Result
    })?;
    let mention = mention + usize::from(crate::edit::field_and_name(&place.mentions, mention));
    match project.meaning(file, mention) {
        Meaning::Known(id) => Some((project, id)),
        _ => None,
    }
}

fn definition(
    documents: &HashMap<String, Document>,
    uri: &str,
    at: (usize, usize),
) -> Option<Json> {
    let (project, id) = named_at(documents, uri, at)?;
    let (file, start) = project.definition(&id)?;
    let file = &project.files[file];
    let name = id.member.as_ref().unwrap_or(&file.symbols[id.symbol].name);
    Some(json!({
        "uri": uri_of(&file.path, documents),
        "range": range(file, start, start + name.chars().count()),
    }))
}

fn rename(
    documents: &HashMap<String, Document>,
    uri: &str,
    at: (usize, usize),
    new: &str,
) -> Result<(Json, String), String> {
    let (mut project, id) =
        named_at(documents, uri, at).ok_or("there is no name of this program here")?;
    let plan = crate::edit::rename(&mut project, &id, new)?;
    let mut changes = serde_json::Map::new();
    for change in &plan.changes {
        let file = project.files.iter().find(|file| file.path == change.path);
        let edits = file.into_iter().flat_map(|file| {
            change.edits.iter().map(
                |(start, end, text)| json!({ "range": range(file, *start, *end), "newText": text }),
            )
        });
        changes.insert(uri_of(&change.path, documents), edits.collect());
    }
    Ok((json!({ "changes": changes }), plan.warnings()))
}

pub fn serve() {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut documents: HashMap<String, Document> = HashMap::new();

    while let Some(message) = read(&mut input) {
        let method = message["method"].as_str().unwrap_or("");
        let id = message.get("id").cloned();
        let params = &message["params"];
        let uri = params["textDocument"]["uri"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let mut publish = Vec::new();
        let mut refused = None;

        let result = match method {
            "initialize" => Some(json!({
                "capabilities": {
                    "textDocumentSync": 1,
                    "hoverProvider": true,
                    "documentFormattingProvider": true,
                    "definitionProvider": true,
                    "renameProvider": true,
                    "completionProvider": { "triggerCharacters": ["."] },
                },
                "serverInfo": { "name": "khipu", "version": env!("CARGO_PKG_VERSION") },
            })),
            "shutdown" => Some(Json::Null),
            "exit" => return,
            "textDocument/didOpen" => {
                let text = params["textDocument"]["text"].as_str().unwrap_or("");
                let files = beside(&documents, &uri);
                documents.insert(uri.clone(), Document::new(text.to_string(), files));
                publish = check_others(&mut documents, &uri);
                publish.push(uri);
                None
            }
            "textDocument/didChange" => {
                let changes = params["contentChanges"].as_array();
                let text = changes
                    .and_then(|all| all.last())
                    .and_then(|c| c["text"].as_str());
                let files = beside(&documents, &uri);
                if let (Some(text), Some(document)) = (text, documents.get_mut(&uri)) {
                    document.update(text.to_string(), files);
                    publish = check_others(&mut documents, &uri);
                    publish.push(uri);
                }
                None
            }
            "textDocument/didClose" => {
                documents.remove(&uri);
                send(
                    &mut out,
                    json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
                            "params": { "uri": uri, "diagnostics": [] } }),
                );
                publish = check_others(&mut documents, &uri);
                None
            }
            "textDocument/hover" => {
                let (line, column) = position(params);
                let text = documents.get(&uri).and_then(|d| d.hover(line, column));
                Some(text.map_or(
                    Json::Null,
                    |value| json!({ "contents": { "kind": "markdown", "value": value } }),
                ))
            }
            "textDocument/formatting" => Some(
                documents
                    .get(&uri)
                    .and_then(Document::formatted)
                    .unwrap_or(json!([])),
            ),
            "textDocument/definition" => {
                Some(definition(&documents, &uri, position(params)).unwrap_or(Json::Null))
            }
            "textDocument/rename" => {
                let new = params["newName"].as_str().unwrap_or("");
                match rename(&documents, &uri, position(params), new) {
                    Ok((edit, warnings)) => {
                        if !warnings.is_empty() {
                            send(
                                &mut out,
                                json!({ "jsonrpc": "2.0", "method": "window/showMessage",
                                        "params": { "type": 2, "message": warnings.trim_end() } }),
                            );
                        }
                        Some(edit)
                    }
                    Err(message) => {
                        refused = Some(message);
                        None
                    }
                }
            }
            "textDocument/completion" => {
                let (line, column) = position(params);
                let items = documents.get(&uri).map(|d| d.completions(line, column));
                Some(json!(items.unwrap_or_default()))
            }
            _ => None,
        };

        if let Some(id) = id {
            let reply = match result {
                None if refused.is_some() => json!({ "jsonrpc": "2.0", "id": id,
                                "error": { "code": -32803, "message": refused } }),
                Some(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                None => json!({ "jsonrpc": "2.0", "id": id,
                                "error": { "code": -32601, "message": format!("{method} is not supported") } }),
            };
            send(&mut out, reply);
        }
        for uri in publish {
            send(
                &mut out,
                json!({ "jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
                        "params": { "uri": uri, "diagnostics": documents[&uri].diagnostics() } }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "struct Point {\n    x: number,\n    y: number,\n\n    fn length(self) -> number {\n        return self.x + self.y\n    }\n}\n\nlet p = Point { x: 1, y: 2 }\nlet total: number = 3\n";

    #[test]
    fn every_error_and_hole_is_a_diagnostic() {
        let document = Document::new(
            "let a: number = \"x\"\nlet b: number = ?\nlet c = missing\n".to_string(),
            Files::default(),
        );
        let found = document.diagnostics();
        let brief: Vec<_> = found
            .as_array()
            .unwrap()
            .iter()
            .map(|one| {
                (
                    one["range"]["start"]["line"].clone(),
                    one["severity"].clone(),
                )
            })
            .collect();
        assert_eq!(
            brief,
            [
                (json!(0), json!(1)),
                (json!(2), json!(1)),
                (json!(1), json!(2))
            ]
        );
        assert_eq!(
            found[2]["message"],
            "this should be number\nin scope: a: number"
        );
        assert_eq!(found[2]["range"]["start"]["character"], 16);
        assert_eq!(
            (&found[0]["code"], &found[1]["code"], &found[2]["code"]),
            (&json!("K301"), &json!("K201"), &Json::Null)
        );
    }

    #[test]
    fn reports_the_problem_with_its_range() {
        let document = Document::new(
            "let a = 1\nlet b: string = a\n".to_string(),
            Files::default(),
        );
        let diagnostic = &document.diagnostics()[0];
        assert_eq!(diagnostic["message"], "'b' should be string, got number");
        assert_eq!(
            diagnostic["range"]["start"],
            json!({ "line": 1, "character": 4 })
        );
        assert_eq!(
            diagnostic["range"]["end"],
            json!({ "line": 1, "character": 5 })
        );
        let parsed = Document::new("let x = 1 let y = 2\n".to_string(), Files::default());
        assert_eq!(
            parsed.diagnostics()[0]["range"]["start"],
            json!({ "line": 0, "character": 10 })
        );
        assert_eq!(
            Document::new(SOURCE.to_string(), Files::default()).diagnostics(),
            json!([])
        );
    }

    #[test]
    fn hovers_names_members_and_types() {
        let document = Document::new(SOURCE.to_string(), Files::default());
        assert_eq!(
            document.hover(10, 5).unwrap(),
            "```khipu\ntotal: number\n```"
        );
        assert_eq!(document.hover(9, 4).unwrap(), "```khipu\np: Point\n```");
        assert_eq!(document.hover(5, 20).unwrap(), "```khipu\nx: number\n```");
        assert!(
            document
                .hover(9, 9)
                .unwrap()
                .contains("struct Point {\n    length: fn() -> number\n    x: number")
        );
        assert_eq!(document.hover(0, 0).as_deref(), None);
    }

    #[test]
    fn a_type_with_parameters_is_shown_with_them() {
        let source = "enum Option<T> {\n    Some(T)\n    Nothing\n}\n\nstruct Pair<A, B> {\n    a: A\n    b: B\n\n    fn swap(self) -> Pair<B, A> {\n        return Pair { a: self.b, b: self.a }\n    }\n}\n\nlet p = Pair { a: 1, b: Option.Some(\"x\") }\nprint(p.b)\n";
        let document = Document::new(source.to_string(), Files::default());
        let shown = |line, column| document.hover(line, column).unwrap();
        assert_eq!(
            shown(0, 6),
            "```khipu\nenum Option<T> {\n    Nothing: Option<T>\n    Some: fn(T) -> Option<T>\n}\n```"
        );
        assert_eq!(
            shown(5, 8),
            "```khipu\nstruct Pair<A, B> {\n    a: A\n    b: B\n    swap: fn() -> Pair<B, A>\n}\n```"
        );
        assert_eq!(
            shown(14, 4),
            "```khipu\np: Pair<number, Option<string>>\n```"
        );
        assert_eq!(shown(15, 8), "```khipu\nb: Option<string>\n```");
    }

    #[test]
    fn hovers_defaults_and_names_of_types() {
        let source = "type Handler = fn(string) -> number
struct Server {
    port: number = 80

    fn on(self, path: string, handler: Handler, times: number = 1) -> Server {
        return self
    }
}
fn connect(host: string, port: number = 5432) -> number { return port }
let server = Server { }
server.on(\"/\", fn(path: string) -> number { return 1 })
print(connect(\"db\", port: 1))
fn both(first: Handler) { }
";
        let document = Document::new(source.to_string(), Files::default());
        assert_eq!(document.diagnostics(), json!([]));
        for (line, column, shown) in [
            (0, 6, "type Handler = fn(string) -> number"),
            (12, 16, "type Handler = fn(string) -> number"),
            (
                11,
                8,
                "fn connect(host: string, port: number = 5432) -> number",
            ),
            (
                10,
                8,
                "fn on(self, path: string, handler: Handler, times: number = 1) -> Server",
            ),
            (12, 9, "first: Handler"),
        ] {
            assert_eq!(
                document.hover(line, column).unwrap(),
                format!("```khipu\n{shown}\n```")
            );
        }
        let everything = document.completions(12, 0);
        assert!(
            everything
                .iter()
                .any(|item| item["label"] == "Handler" && item["kind"] == 22)
        );
    }

    #[test]
    fn completes_members_even_while_the_line_is_broken() {
        let mut document = Document::new(SOURCE.to_string(), Files::default());
        document.update(format!("{SOURCE}p.\n"), Files::default());
        assert!(!document.errors.is_empty());
        let labels: Vec<String> = document
            .completions(11, 2)
            .iter()
            .map(|item| item["label"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(labels, ["length", "x", "y"]);

        let everything = document.completions(11, 0);
        let has = |label: &str| everything.iter().any(|item| item["label"] == label);
        assert!(has("total") && has("Point") && has("print") && has("while"));
    }

    #[test]
    fn knows_the_standard_library() {
        let clean = "let name = \"khipu\"\nlet loud = name.upper()\n";
        let mut document = Document::new(clean.to_string(), Files::default());
        assert_eq!(document.hover(1, 5).unwrap(), "```khipu\nloud: string\n```");
        document.update(format!("{clean}name.\n"), Files::default());
        let labels: Vec<String> = document
            .completions(2, 5)
            .iter()
            .map(|item| item["label"].as_str().unwrap().to_string())
            .collect();
        assert!(labels.contains(&"upper".to_string()) && labels.contains(&"split".to_string()));
        let everything = document.completions(2, 0);
        assert!(everything.iter().any(|item| item["label"] == "Math"));
        assert!(
            !everything
                .iter()
                .any(|item| item["label"].as_str().unwrap().contains('#'))
        );
    }

    #[test]
    fn knows_what_a_map_holds() {
        let source = "let ages = [\"ann\": 31]\nlet seen = Set.from([1])\nages.get\nseen.add\n";
        let document = Document::new(source.to_string(), Files::default());
        let shown = |line, column| document.hover(line, column).unwrap();
        assert_eq!(shown(0, 5), "```khipu\nages: map<string, number>\n```");
        assert_eq!(shown(1, 5), "```khipu\nseen: set<number>\n```");
        assert_eq!(shown(2, 6), "```khipu\nget: fn(K) -> V?\n```");
        assert_eq!(shown(3, 6), "```khipu\nadd: fn(T) -> bool\n```");
        let items = document.completions(2, 5);
        assert!(items.iter().any(|item| item["label"] == "get_or"));
    }

    #[test]
    fn formats_the_whole_document() {
        let edits = Document::new("let  a=1\n".to_string(), Files::default())
            .formatted()
            .unwrap();
        assert_eq!(edits[0]["newText"], "let a = 1\n");
        assert!(
            Document::new("let s = \"open\n".to_string(), Files::default())
                .formatted()
                .is_none()
        );
    }

    #[test]
    fn finds_and_renames_across_open_and_saved_files() {
        let dir = std::env::temp_dir().join(format!("khipu lsp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::write(dir.join("khipu.json"), "{}").unwrap();
        std::fs::write(dir.join("size.kp"), "fn old() {}\n").unwrap();
        std::fs::write(
            dir.join("use.kp"),
            "import { size } from \"size.kp\"\nprint(size(1))\n",
        )
        .unwrap();
        let uri = uri_of(&dir.join("size.kp"), &HashMap::new());
        assert!(uri.contains("khipu%20lsp-"), "{uri}");
        let text = "fn size(n: number) -> number {\n    return n\n}\nprint(\"🧵 ${size(2)}\")\n";
        let documents = HashMap::from([(
            uri.clone(),
            Document::new(text.to_string(), Files::default()),
        )]);

        let found = definition(&documents, &uri, (3, 14)).unwrap();
        assert_eq!(found["uri"], json!(uri));
        assert_eq!(
            found["range"],
            json!({ "start": { "line": 0, "character": 3 }, "end": { "line": 0, "character": 7 } })
        );
        assert_eq!(definition(&documents, &uri, (3, 2)), None);

        let (edit, warnings) = rename(&documents, &uri, (0, 5), "length").unwrap();
        assert_eq!(warnings, "");
        assert_eq!(
            edit["changes"][&uri][1],
            json!({ "newText": "length", "range": {
                "start": { "line": 3, "character": 12 }, "end": { "line": 3, "character": 16 } } })
        );
        let other = uri_of(&dir.join("use.kp"), &documents);
        assert_eq!(edit["changes"][&other].as_array().unwrap().len(), 2);
        assert!(rename(&documents, &uri, (0, 5), "fn").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn knows_the_types_of_an_imported_file_as_it_is_in_the_editor() {
        let dir = std::env::temp_dir().join(format!("khipu-lsp-types-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        std::fs::write(dir.join("shapes.kp"), "struct Square { width: string }\n").unwrap();
        let mut documents = HashMap::new();
        let shapes = uri_of(&dir.join("shapes.kp"), &documents);
        let main = uri_of(&dir.join("main.kp"), &documents);
        let text = "import { Square } from \"shapes.kp\"\nfn f(s: Square) -> number {\n    return s.side\n}\n";
        let open = |documents: &HashMap<String, Document>, uri: &str, text: &str| {
            Document::new(text.to_string(), beside(documents, uri))
        };
        let saved = open(&documents, &main, text);
        assert_eq!(
            saved.diagnostics()[0]["message"],
            "Square has no field 'side'"
        );
        let draft = open(&documents, &shapes, "struct Square { side: number }\n");
        documents.insert(shapes.clone(), draft);
        let current = open(&documents, &main, text);
        assert_eq!(current.diagnostics(), json!([]));
        assert_eq!(current.hover(1, 5).unwrap(), "```khipu\ns: Square\n```",);
        assert_eq!(current.members_of("s", 2).len(), 1);
        documents.insert(main.clone(), current);
        let found = definition(&documents, &main, (2, 14)).unwrap();
        assert_eq!(found["uri"], json!(shapes));
        let draft = open(
            &documents,
            &shapes,
            "let a = 1\nstruct Square { side: Nope }\n",
        );
        documents.insert(shapes.clone(), draft);
        let broken = open(&documents, &main, text).diagnostics();
        assert_eq!(broken[0]["range"]["start"]["line"], 0);
        let message = broken[0]["message"].as_str().unwrap();
        assert!(
            message.ends_with("shapes.kp:2: unknown type 'Nope'"),
            "{message}"
        );
        assert_eq!(
            check_others(&mut documents, &shapes),
            std::slice::from_ref(&main)
        );
        assert_eq!(documents[&main].diagnostics(), broken);
        assert!(check_others(&mut documents, &shapes).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn speaks_json_rpc_over_content_length() {
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#;
        let framed = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        let message = read(&mut framed.as_bytes()).unwrap();
        assert_eq!(message["method"], "initialize");
        let mut out = Vec::new();
        send(&mut out, json!({ "id": 1 }));
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "Content-Length: 8\r\n\r\n{\"id\":1}"
        );
    }
}
