use serde_json::{Value, json};

pub const CHAPTER: &str = include_str!("../reference/10-error-codes.md");

const SYNTAX: &str = "syntax";
const TYPE: &str = "type";
const RUNTIME: &str = "runtime";
const ANY: &str = "";

const CODES: &[(&str, &str, &[&str])] = &[
    (
        "K000",
        ANY,
        &[
            "internal error: *",
            "the built-in library failed on line *",
            "unknown math function *",
        ],
    ),
    ("K503", RUNTIME, &["assertion failed*", "expected *, got *"]),
    ("K501", RUNTIME, &["~ requires *"]),
    ("K502", RUNTIME, &["~ ensures *, but it returned *"]),
    ("K505", RUNTIME, &["~ costs *, but *"]),
    ("K506", RUNTIME, &["~ had not ended after *"]),
    ("K507", RUNTIME, &["the test should fail with *"]),
    (
        "K508",
        RUNTIME,
        &[
            "there is no snapshot '*' yet; *",
            "snapshot '*' differs: *",
            "snapshot '*' is taken twice *",
            "assert_snapshot needs khipu test, *",
        ],
    ),
    ("K504", ANY, &["reached a '?', *", "~ has no body yet"]),
    (
        "K101",
        SYNTAX,
        &[
            "* is not a valid number*",
            "unexpected character *",
            "unknown escape *",
            "'\\u{*}' is not a character",
            "* text over several lines *",
            "text over several lines *",
            "this line should start with *",
        ],
    ),
    (
        "K102",
        SYNTAX,
        &[
            "* is never closed",
            "* never closed",
            "* got end of input",
            "unexpected end of input",
            "expected a file path like \"math.kp\"",
        ],
    ),
    (
        "K104",
        SYNTAX,
        &[
            "expected a pattern, got *",
            "* in a pattern",
            "only names, fields and items can be taken apart here, *",
        ],
    ),
    (
        "K105",
        SYNTAX,
        &["* can only be used *", "* can only be written *"],
    ),
    (
        "K106",
        SYNTAX,
        &["* is listed twice*", "* is defined twice"],
    ),
    (
        "K111",
        SYNTAX,
        &[
            "'*' needs a default, *",
            "the default of *",
            "the argument after '*' needs a name too",
        ],
    ),
    ("K107", SYNTAX, &["only * can be assigned to"]),
    (
        "K108",
        SYNTAX,
        &[
            "struct names start with a capital letter, *",
            "type names start with a capital letter, *",
        ],
    ),
    ("K109", SYNTAX, &["the code is nested more than *"]),
    (
        "K110",
        SYNTAX,
        &[
            "expected receive(channel) at the start of a select arm, *",
            "select needs at least one *",
        ],
    ),
    ("K103", SYNTAX, &["unexpected *", "expected *, got *"]),
    ("K202", ANY, &["'*' is not defined until line *"]),
    (
        "K201",
        ANY,
        &["'*' is not defined", "'*' is not defined, use *"],
    ),
    (
        "K212",
        TYPE,
        &["'*' uses *, so the signature of * should say 'uses *'"],
    ),
    ("K213", SYNTAX, &["unknown effect '*', *"]),
    (
        "K203",
        ANY,
        &[
            "unknown type '*'",
            "unknown type '*', since *",
            "'*' cannot be a type, *",
            "'*' is a type, not a value",
            "the type '*' is made of itself",
            "the type '*' is too large",
        ],
    ),
    ("K204", ANY, &["* has both a field and a method called '*'"]),
    (
        "K205",
        ANY,
        &["* has no field '*'", "* has no field '*', *"],
    ),
    ("K206", ANY, &["* has no method '*'"]),
    (
        "K214",
        ANY,
        &[
            "* has no parameter '*'",
            "* gets '*' twice",
            "* is missing '*'",
            "* takes no arguments by name",
        ],
    ),
    ("K207", ANY, &["* has no variant '*'"]),
    (
        "K208",
        ANY,
        &[
            "'*' is a method of *",
            "* has no 'self', call it as *",
            "* call it on a value instead",
        ],
    ),
    ("K211", ANY, &["* is missing field '*'"]),
    (
        "K209",
        ANY,
        &[
            "cannot read field '*' of none, *",
            "* a value that might be none*",
        ],
    ),
    (
        "K210",
        ANY,
        &["cannot read field '*' of *", "cannot set field '*' on *"],
    ),
    ("K302", TYPE, &["argument * of '*' should be *"]),
    ("K303", ANY, &["'*' should return *"]),
    (
        "K301",
        TYPE,
        &["'*' should be *", "the value taken apart should be *"],
    ),
    (
        "K402",
        RUNTIME,
        &[
            "Http.serve needs a function *",
            "spawn needs a function *",
            "cannot send * bytes in one datagram: *",
        ],
    ),
    (
        "K304",
        ANY,
        &[
            "* expects * argument*",
            "assert expects *",
            "range expects *",
            "close expects *",
        ],
    ),
    (
        "K305",
        ANY,
        &["cannot use '*' on *", "'-' needs a number, got *"],
    ),
    (
        "K306",
        ANY,
        &[
            "if needs true or false, *",
            "while needs true or false, *",
            "requires needs true or false, *",
            "ensures needs true or false, *",
            "'*' needs true or false, *",
        ],
    ),
    (
        "K307",
        ANY,
        &[
            "for needs a list or a string, *",
            "for needs a list, a string or a record, *",
        ],
    ),
    (
        "K315",
        ANY,
        &[
            "a range needs numbers, *",
            "a slice needs numbers, *",
            "a range cannot go by 0",
            "a range with 'by' would make a list larger than *",
        ],
    ),
    (
        "K308",
        ANY,
        &[
            "index must be a *",
            "record fields are named with strings, *",
            "cannot index into *",
            "strings can't be changed in place",
            "a key must be *",
            "a key of this map must be *",
            "NaN cannot be a key, *",
        ],
    ),
    (
        "K309",
        ANY,
        &["* is not a function", "only a struct can be built with *"],
    ),
    ("K310", ANY, &["cannot put * into *"]),
    (
        "K311",
        ANY,
        &[
            "*, but the pattern is *",
            "*, which has no variants like *",
            "* holds * but the pattern names *",
            "cannot take * apart as a list",
            "the pattern takes * apart, but the list has *",
            "'*' is not a struct, so it has no fields",
        ],
    ),
    (
        "K312",
        ANY,
        &[
            "match on * is missing *",
            "match on * needs *",
            "no match arm for *",
        ],
    ),
    (
        "K313",
        ANY,
        &["* holds * value*, write *", "* holds * value*, got *"],
    ),
    ("K314", ANY, &["costs can only *", "costs needs *"]),
    ("K317", ANY, &["'*' expects * type*, got *"]),
    (
        "K316",
        ANY,
        &[
            "this arm can never be reached, *",
            "this pattern takes every value, *",
        ],
    ),
    (
        "K401",
        ANY,
        &[
            "index * is out of range, *",
            "* index * is outside a list of length *",
            "the map has no key *",
        ],
    ),
    ("K403", ANY, &["too much recursion: *"]),
    ("K404", ANY, &["cannot * values nested more than *"]),
    (
        "K405",
        ANY,
        &[
            "invalid JSON: *",
            "* cannot be written as JSON",
            "only a map with string keys can *",
        ],
    ),
    (
        "K406",
        ANY,
        &[
            "invalid CSV: *",
            "cannot read *: invalid CSV: *",
            "cannot read *: the row at *",
            "cannot read *: line * is not UTF-8 text",
            "* cannot be written as a CSV field*",
            "Csv needs the same fields *",
        ],
    ),
    ("K406", ANY, &[]),
    (
        "K407",
        ANY,
        &[
            "wrong pattern*",
            "the pattern has no group '*'",
            "'${' is never closed in the replacement '*'",
        ],
    ),
    ("K601", ANY, &["deadlock: *"]),
    (
        "K602",
        ANY,
        &[
            "cannot send on a closed channel",
            "a close * must be *",
            "a close * can be *",
            "close on a channel takes *",
            "* cannot be sent values*",
            "another task is already reading from *",
        ],
    ),
    (
        "K802",
        ANY,
        &[
            "* not available in the playground*",
            "files are not available here",
        ],
    ),
    (
        "K704",
        ANY,
        &[
            "'*' is not a package name; *",
            "package '*' is not installed; *",
            "* is not in khipu.json*",
            "* should hold a JSON object",
            "* is not valid JSON: *",
            "* must be a real folder, *",
            "*: main file * is outside the package",
            "* has no *.kp",
        ],
    ),
    (
        "K803",
        ANY,
        &[
            "cannot read random bytes *",
            "the clock reads before 1970, *",
            "no time zone '*', this system has none *",
            "the time zone file of '*' cannot be read",
            "the environment variable TZ *",
        ],
    ),
    ("K804", ANY, &["the program was not given *"]),
    ("K702", ANY, &["* is part of an import loop"]),
    ("K703", ANY, &["* has no '*'"]),
    (
        "K902",
        ANY,
        &[
            "Http.serve* needs *",
            "Net.listen needs a port *",
            "cannot listen on *: *",
            "cannot wait for a connection: *",
            "'trusted_proxies' should *",
            "cannot read certificate *",
            "cannot use certificate *",
            "cannot read key *",
            "cannot build TLS config: *",
            "cannot start the event loop: *",
            "the server is not listening",
            "the server stopped: *",
        ],
    ),
    (
        "K903",
        ANY,
        &[
            "a handler must return *",
            "a response status must be *",
            "header '*",
            "this request was already answered",
            "an upload can only be read until its request is answered",
            "cannot read the request from its temporary file: *",
            "the client did not offer the websocket protocol *",
            "an event should *",
            "an event has no field *",
            "'*' of an event should *",
            "a channel can only carry the events of one response",
        ],
    ),
    (
        "K920",
        ANY,
        &[
            "the request does not hold a form, *",
            "the body may have at most *",
            "the request took longer than *",
            "the parameter '*' should *",
            "the form does not say what separates its parts",
            "the form is broken: *",
            "the form has more than * parts",
            "the * '*' of the form is larger than * bytes",
        ],
    ),
    (
        "K904",
        ANY,
        &[
            "Http.websocket* needs *",
            "Http.websocket* cannot use *",
            "* is not a port",
            "* websocket*",
            "* answered with an extension it was not offered: *",
            "protocol needs a channel, *",
        ],
    ),
    (
        "K905",
        ANY,
        &[
            "a database URL should *",
            "the database URL *",
            "'sslmode' should *",
            "'port' should be a number from 1 to 65535, *",
            "a Redis URL should *",
            "the Redis URL *",
            "'path' should be a file path or :memory:, *",
            "'database' should be a whole number, *",
            "there is no database called '*'",
            "could not open the database *",
        ],
    ),
    (
        "K907",
        ANY,
        &[
            "the transaction *",
            "this transaction *",
            "a transaction *",
            "the pool for *",
            "a memory database has one connection *",
            "this handle was made *",
            "this database handle was not made by connect",
        ],
    ),
    (
        "K925",
        ANY,
        &["migration *", "migrations are still being applied *"],
    ),
    (
        "K906",
        ANY,
        &[
            "postgres error *",
            "mysql error *",
            "sqlite error: *",
            "redis error*",
            "the query has *",
            "parameter $* cannot be sent to the database",
            "parameter * cannot be sent to the database",
            "column '*",
            "one expected exactly one row, *",
            "list nested too deeply",
            "number that is not finite",
            "* should be a Redis command, *",
        ],
    ),
    (
        "K909",
        ANY,
        &[
            "metric '*",
            "label '*",
            "histogram '*",
            "buckets of '*",
            "field '*' is one Log writes itself, *",
            "field '*' cannot be logged: *",
            "Metrics.expose *",
        ],
    ),
    (
        "K908",
        ANY,
        &[
            "'key' *",
            "claim '*",
            "a token needs an expiry, *",
            "an hs256 secret *",
            "an es256 key *",
            "a session key should *",
            "Session.keys needs *",
            "Session has no keys yet, *",
            "field '*' cannot be kept in a session: *",
            "the session cookie would be *",
            "a cookie *",
            "cookie *",
            "'*' has a * in it, which would end the cookie early",
            "cannot hash the password: *",
            "'hash' *",
            "the request has no authorization header",
            "the authorization header is not *",
            "the token*",
            "cannot use this session key",
            "cannot seal the session",
            "cannot sign the token",
            "cannot make an es256 key pair",
        ],
    ),
    (
        "K901",
        ANY,
        &[
            "cannot reach *",
            "cannot read the reply from *",
            "the reply from * has more than *",
            "cannot start TLS *",
            "lost the connection to *",
            "* did not answer with events: *",
            "an event is larger than *",
            "cannot start the reader of *",
            "the events of a server can only be received",
            "* closed the connection*",
            "the database at * does not accept TLS*",
            "the mail server at *",
            "the server *",
            "the server's *",
            "cannot make a random nonce *",
            "the password is too long to send *",
            "khipu signs in only with *",
            "the limit script answered *",
            "* is not a valid host name",
            "the answer from * is too long",
            "no address found",
            "cannot start the *",
            "this Redis connection has no socket *",
        ],
    ),
    ("K701", ANY, &["cannot find *"]),
    (
        "K801",
        ANY,
        &[
            "cannot read *: *",
            "cannot write *: *",
            "cannot * *: it does not exist",
            "cannot * *: permission denied",
            "cannot * *: *",
        ],
    ),
    (
        "K402",
        ANY,
        &[
            "* needs *",
            "'*' shifts by *",
            "* does not fit, *",
            "'*' should *",
            "'*' of a route should *",
            "the route has no parameter *",
            "* should be *",
            "can only sort *",
            "select can only receive *",
            "* would make a *",
            "Regex.replace would make *",
            "unknown HTTP method '*'",
            "* has no option *",
            "cannot tell the way to *",
            "* has no option '*', *",
            "'*' cannot be *",
            "this program was not made by *",
            "* wrote more than * bytes, *",
            "no time zone '*', the names are *",
            "'*' has no meaning in a time pattern, *",
            "a single quote is never closed in *",
            "a time cannot be read by *",
        ],
    ),
];

#[must_use]
pub fn code(message: &str, kind: &str) -> Option<&'static str> {
    let message = message
        .strip_prefix("in a spawned task: ")
        .unwrap_or(message);
    CODES
        .iter()
        .find(|(_, only, patterns)| {
            (only.is_empty() || *only == kind)
                && patterns.iter().any(|pattern| fits(pattern, message))
        })
        .map(|(code, ..)| *code)
}

fn fits(pattern: &str, text: &str) -> bool {
    if let Some(rest) = pattern.strip_prefix('~') {
        let first = text.find(' ').unwrap_or(text.len());
        return [Some(&text[first..]), text.strip_prefix("this function")]
            .into_iter()
            .flatten()
            .any(|text| fits(rest, text));
    }
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut left) = text.strip_prefix(first) else {
        return false;
    };
    let Some(last) = parts.next_back() else {
        return left.is_empty();
    };
    for part in parts {
        let Some(at) = left.find(part) else {
            return false;
        };
        left = &left[at + part.len()..];
    }
    left.ends_with(last)
}

pub struct Section {
    pub code: &'static str,
    pub title: &'static str,
    pub text: &'static str,
}

#[must_use]
pub fn sections() -> Vec<Section> {
    CHAPTER
        .split("\n### ")
        .skip(1)
        .filter_map(|section| {
            let (heading, text) = section.split_once('\n')?;
            let (code, title) = heading.split_once(": ")?;
            let text = text.split("\n## ").next()?.trim();
            Some(Section { code, title, text })
        })
        .collect()
}

#[must_use]
pub fn plain(section: &Section) -> String {
    let mut out = format!("{}: {}\n", section.code, section.title);
    let mut inside = false;
    for line in section.text.lines() {
        if line.starts_with("```") {
            inside = !inside;
            continue;
        }
        out.push('\n');
        if inside && !line.is_empty() {
            out.push_str("    ");
        }
        out.push_str(&if inside {
            line.to_string()
        } else {
            unlinked(line)
        });
    }
    out
}

fn unlinked(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once("](") {
        let Some((_, next)) = after.split_once(')') else {
            break;
        };
        match before.rfind('[') {
            Some(at) => {
                out.push_str(&before[..at]);
                out.push_str(&before[at + 1..]);
            }
            None => out.push_str(before),
        }
        rest = next;
    }
    out + rest
}

#[must_use]
pub fn edit(message: &str, line: &str) -> Option<Value> {
    let chars: Vec<char> = line.chars().collect();
    let change = |at: usize, width: usize, text: String| json!({ "column": at + 1, "width": width, "text": text });
    if let Some(name) = between(message, "is not defined, use 'let ", " = ...' first") {
        let at = chars.iter().take_while(|c| c.is_whitespace()).count();
        let target: Vec<char> = name.chars().collect();
        return chars[at..]
            .starts_with(&target)
            .then(|| change(at, 0, "let ".to_string()));
    }
    if let Some(field) = between(message, "use '?.", "'") {
        return only(&chars, &format!(".{field}"))
            .filter(|&at| at > 0 && chars[at - 1] != '?')
            .map(|at| change(at, 1, "?.".to_string()));
    }
    if let Some(call) = between(message, "has no 'self', call it as ", "(...)") {
        let (owner, method) = call.split_once('.')?;
        let dot = only(&chars, &format!(".{method}"))?;
        let start = chars[..dot]
            .iter()
            .rposition(|c| !is_name(*c))
            .map_or(0, |at| at + 1);
        let whole = start < dot && (start == 0 || !matches!(chars[start - 1], '.' | '?'));
        return whole.then(|| change(start, dot - start, owner.to_string()));
    }
    if message.ends_with("try 'for key in keys(record)'") {
        let source: String = chars.iter().collect();
        let start = source.find(" in ")? + 4;
        let value = source[start..].split(" {").next()?;
        let at = source[..start].chars().count();
        return Some(change(at, value.chars().count(), format!("keys({value})")));
    }
    if let Some(variant) = between(message, ", write ", "(...)") {
        let count = between(message, " holds ", " value")?.parse().ok()?;
        let end = only(&chars, variant)? + variant.chars().count();
        return Some(change(end, 0, format!("({})", vec!["?"; count].join(", "))));
    }
    None
}

fn between<'a>(text: &'a str, before: &str, after: &str) -> Option<&'a str> {
    let rest = &text[text.find(before)? + before.len()..];
    Some(&rest[..rest.find(after)?])
}

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn only(chars: &[char], word: &str) -> Option<usize> {
    let word: Vec<char> = word.chars().collect();
    let mut found = (0..chars.len()).filter(|&at| {
        chars[at..].starts_with(&word)
            && !chars.get(at + word.len()).is_some_and(|c| is_name(*c))
            && !(is_name(word[0]) && at > 0 && is_name(chars[at - 1]))
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests;
