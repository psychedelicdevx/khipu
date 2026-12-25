use crate::value::{Value, expect_text as text};

#[cfg(test)]
mod tests;

struct Address<'a> {
    scheme: Option<&'a str>,
    place: Option<&'a str>,
    path: &'a str,
    query: Option<&'a str>,
    fragment: Option<&'a str>,
}

impl Address<'_> {
    fn of(text: &str) -> Address<'_> {
        let (text, fragment) = halves(text, '#');
        let (text, query) = halves(text, '?');
        let (scheme, text) = match text.split_once(':') {
            Some((scheme, rest)) if is_scheme(scheme) => (Some(scheme), rest),
            _ => (None, text),
        };
        let (place, path) = match text.strip_prefix("//") {
            Some(rest) => {
                let (place, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
                (Some(place), path)
            }
            None => (None, text),
        };
        Address {
            scheme,
            place,
            path,
            query,
            fragment,
        }
    }
}

fn halves(text: &str, at: char) -> (&str, Option<&str>) {
    match text.split_once(at) {
        Some((before, after)) => (before, Some(after)),
        None => (text, None),
    }
}

fn is_scheme(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn without_dots(path: &str) -> String {
    let rooted = path.starts_with('/');
    let mut kept: Vec<&str> = Vec::new();
    let pieces: Vec<&str> = path.split('/').skip(usize::from(rooted)).collect();
    for (at, piece) in pieces.iter().enumerate() {
        let last = at + 1 == pieces.len();
        match *piece {
            "." | ".." => {
                if *piece == ".." {
                    kept.pop();
                }
                if last {
                    kept.push("");
                }
            }
            piece => kept.push(piece),
        }
    }
    let slash = if rooted { "/" } else { "" };
    format!("{slash}{}", kept.join("/"))
}

pub(super) fn joined(base: &str, link: &str) -> Result<String, String> {
    let from = Address::of(base);
    let Some(scheme) = from.scheme else {
        return Err(format!(
            "Url.join needs a base with a scheme such as https://, got '{base}'"
        ));
    };
    let to = Address::of(link);
    let (scheme, place, path, query) = if let Some(scheme) = to.scheme {
        (scheme, to.place, without_dots(to.path), to.query)
    } else if to.place.is_some() {
        (scheme, to.place, without_dots(to.path), to.query)
    } else if to.path.is_empty() {
        let query = to.query.or(from.query);
        (scheme, from.place, from.path.to_string(), query)
    } else if to.path.starts_with('/') {
        (scheme, from.place, without_dots(to.path), to.query)
    } else {
        let folder = match from.path.rsplit_once('/') {
            Some((folder, _)) => format!("{folder}/"),
            None if from.place.is_some() => "/".to_string(),
            None => String::new(),
        };
        let path = without_dots(&format!("{folder}{}", to.path));
        (scheme, from.place, path, to.query)
    };
    let mut whole = format!("{scheme}:");
    if let Some(place) = place {
        whole.push_str("//");
        whole.push_str(place);
    } else if path.starts_with("//") {
        whole.push_str("/.");
    }
    whole.push_str(&path);
    for (mark, part) in [('?', query), ('#', to.fragment)] {
        if let Some(part) = part {
            whole.push(mark);
            whole.push_str(part);
        }
    }
    Ok(whole)
}

pub fn join(args: &[Value]) -> Result<Value, String> {
    let base = text(&args[0], "Url.join")?;
    let link = text(&args[1], "Url.join")?;
    joined(base, link.trim()).map(|whole| Value::str(&whole))
}
