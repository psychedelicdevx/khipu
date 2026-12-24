mod graphemes;

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::value::{List, Native, Value, charge, expect_number as number, expect_text as text};

use graphemes::{combining, graphemes};

pub static NATIVES: &[Native] = &[
    native("trim_start#", trim_start),
    native("trim_end#", trim_end),
    native("split_limit#", split_limit),
    native("words#", words),
    native("count#", count),
    native("last_index_of#", last_index_of),
    native("padding#", padding),
    native("title#", title),
    native("made_of#", made_of),
    native("codes#", codes),
    native("from_code#", from_code),
    native("graphemes#", graphemes_native),
    native("reversed_text#", reversed),
    native("natural_key#", natural_key),
    native("distance#", distance),
    native("wrap#", wrap),
    native("dedent#", dedent),
    native("slug#", slug),
];

const fn native(name: &'static str, function: fn(&[Value]) -> Result<Value, String>) -> Native {
    Native { name, function }
}

fn trim_start(args: &[Value]) -> Result<Value, String> {
    Ok(Value::str(text(&args[0], "trim_start")?.trim_start()))
}

fn trim_end(args: &[Value]) -> Result<Value, String> {
    Ok(Value::str(text(&args[0], "trim_end")?.trim_end()))
}

fn split_limit(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "split_limit")?;
    let separator = text(&args[1], "split_limit")?;
    let limit = number(&args[2], "split_limit")? as usize;
    let mut pieces = Vec::new();
    let mut rest = whole;
    while pieces.len() + 1 < limit {
        let next = if separator.is_empty() {
            rest.char_indices().nth(1).map(|(at, _)| rest.split_at(at))
        } else {
            rest.split_once(separator)
        };
        let Some((piece, after)) = next else { break };
        pieces.push(Value::str(piece));
        rest = after;
    }
    pieces.push(Value::str(rest));
    Ok(Value::list(pieces))
}

fn words(args: &[Value]) -> Result<Value, String> {
    let words = text(&args[0], "words")?.split_whitespace();
    Ok(Value::list(words.map(Value::str).collect()))
}

fn count(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "count")?;
    let part = text(&args[1], "count")?;
    if part.is_empty() {
        return Ok(Value::Number(0.0));
    }
    Ok(Value::Number(whole.matches(part).count() as f64))
}

fn last_index_of(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "last_index_of")?;
    let found = whole.rfind(text(&args[1], "last_index_of")?);
    Ok(found.map_or(Value::None, |byte| {
        Value::Number(whole[..byte].chars().count() as f64)
    }))
}

fn padding(args: &[Value]) -> Result<Value, String> {
    let what = text(&args[0], "padding")?;
    let fill = text(&args[1], what)?;
    let count = number(&args[2], what)?;
    if fill.is_empty() {
        return Err(format!(
            "{what} needs a string to fill with, got an empty one"
        ));
    }
    if count * fill.len() as f64 > f64::from(1 << 30) {
        return Err(format!("{what} would make a string longer than 1 GB"));
    }
    let filled: String = fill.chars().cycle().take(count.max(0.0) as usize).collect();
    Ok(Value::text(filled))
}

fn title(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "title")?;
    let mut out = String::with_capacity(whole.len());
    let mut inside = false;
    for c in whole.chars() {
        if inside {
            out.push(c);
        } else {
            out.extend(c.to_uppercase());
        }
        inside = c.is_alphanumeric() || inside && matches!(c, '\'' | '’');
    }
    Ok(Value::text(out))
}

fn made_of(args: &[Value]) -> Result<Value, String> {
    let what = text(&args[1], "made_of")?;
    let whole = text(&args[0], what)?;
    let all = |test: fn(char) -> bool| !whole.is_empty() && whole.chars().all(test);
    let has = |test: fn(char) -> bool| whole.chars().any(test);
    Ok(Value::Bool(match what {
        "is_digit" => all(|c| c.is_ascii_digit()),
        "is_letter" => all(char::is_alphabetic),
        "is_space" => all(char::is_whitespace),
        "is_upper" => has(char::is_uppercase) && !has(char::is_lowercase),
        _ => has(char::is_lowercase) && !has(char::is_uppercase),
    }))
}

fn codes(args: &[Value]) -> Result<Value, String> {
    let codes = text(&args[0], "codes")?.chars();
    let codes: Vec<f64> = codes.map(|c| f64::from(u32::from(c))).collect();
    charge(codes.len());
    Ok(Value::from_list(List::Numbers(codes)))
}

fn from_code(args: &[Value]) -> Result<Value, String> {
    let code = number(&args[0], "from_code")?;
    (code.fract() == 0.0 && (0.0..=1_114_111.0).contains(&code))
        .then(|| char::from_u32(code as u32))
        .flatten()
        .map(|c| Value::text(c.to_string()))
        .ok_or_else(|| format!("from_code needs the number of a Unicode character, got {code}"))
}

fn graphemes_native(args: &[Value]) -> Result<Value, String> {
    let found = graphemes(text(&args[0], "graphemes")?);
    Ok(Value::list(found.into_iter().map(Value::str).collect()))
}

fn reversed(args: &[Value]) -> Result<Value, String> {
    let mut found = graphemes(text(&args[0], "reversed")?);
    found.reverse();
    Ok(Value::text(found.concat()))
}

fn push_run(out: &mut String, digits: &str) {
    if digits.len() < 9 {
        out.push(char::from(b'0' + digits.len() as u8));
    } else {
        out.push('9');
        push_run(out, &digits.len().to_string());
    }
    out.push_str(digits);
}

fn natural_key(args: &[Value]) -> Result<Value, String> {
    let mut rest = text(&args[0], "natural_key")?;
    let mut out = String::with_capacity(rest.len() + 8);
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        out.push_str(&rest[..at]);
        let run = &rest[at..];
        let end = run.find(|c: char| !c.is_ascii_digit()).unwrap_or(run.len());
        push_run(&mut out, run[..end].trim_start_matches('0'));
        rest = &run[end..];
    }
    out.push_str(rest);
    Ok(Value::text(out))
}

const LONGEST_COMPARED: usize = 10_000;

fn distance(args: &[Value]) -> Result<Value, String> {
    let a: Vec<char> = text(&args[0], "distance")?.chars().collect();
    let b: Vec<char> = text(&args[1], "distance")?.chars().collect();
    let longest = a.len().max(b.len());
    if longest > LONGEST_COMPARED {
        return Err(format!(
            "distance needs strings of at most {LONGEST_COMPARED} characters, got {longest}"
        ));
    }
    charge(a.len() * b.len());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (at, x) in a.iter().enumerate() {
        let mut corner = at;
        row[0] = at + 1;
        for (at, y) in b.iter().enumerate() {
            let kept = corner + usize::from(x != y);
            corner = row[at + 1];
            row[at + 1] = kept.min(corner + 1).min(row[at] + 1);
        }
    }
    Ok(Value::Number(row[b.len()] as f64))
}

fn wrap(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "wrap")?;
    let width = number(&args[1], "wrap")? as usize;
    let mut lines: Vec<String> = Vec::new();
    for paragraph in whole.lines() {
        let mut line = String::new();
        let mut used = 0;
        for word in paragraph.split_whitespace() {
            let mut size = word.chars().count();
            let mut word = word;
            if used > 0 && used + 1 + size <= width {
                line.push(' ');
                used += 1;
            } else if used > 0 {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            while size > width {
                let cut = word
                    .char_indices()
                    .nth(width)
                    .map_or(word.len(), |(at, _)| at);
                lines.push(word[..cut].to_string());
                word = &word[cut..];
                size -= width;
            }
            line.push_str(word);
            used += size;
        }
        lines.push(line);
    }
    Ok(Value::list(lines.into_iter().map(Value::text).collect()))
}

fn dedent(args: &[Value]) -> Result<Value, String> {
    let whole = text(&args[0], "dedent")?;
    let indent = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let filled = || whole.split('\n').filter(|line| !line.trim().is_empty());
    let first = filled().next().unwrap_or("");
    let shared = filled().fold(&first[..indent(first)], |shared, line| {
        let same = shared.bytes().zip(line.bytes()).take_while(|(a, b)| a == b);
        &shared[..same.count()]
    });
    let lines: Vec<&str> = whole
        .split('\n')
        .map(|line| {
            let end = if line.ends_with('\r') { "\r" } else { "" };
            if line.trim().is_empty() {
                return end;
            }
            &line[shared.len()..]
        })
        .collect();
    Ok(Value::text(lines.join("\n")))
}

static PLAIN: LazyLock<HashMap<char, &str>> = LazyLock::new(|| {
    include_str!("text/plain.txt")
        .lines()
        .filter_map(|line| line.split_once(' '))
        .flat_map(|(plain, letters)| letters.chars().map(move |c| (c, plain)))
        .collect()
});

fn slug(args: &[Value]) -> Result<Value, String> {
    let mut out = String::new();
    let mut apart = false;
    for c in text(&args[0], "slug")?.to_lowercase().chars() {
        if combining(c) || matches!(c, '\'' | '’') {
            continue;
        }
        if !c.is_alphanumeric() {
            apart = true;
            continue;
        }
        if std::mem::take(&mut apart) && !out.is_empty() {
            out.push('-');
        }
        match PLAIN.get(&c) {
            Some(plain) => out.push_str(plain),
            None => out.push(c),
        }
    }
    Ok(Value::text(out))
}

#[cfg(test)]
mod tests;
