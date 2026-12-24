use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use crate::parser::{Name, Type};

const LIMIT: usize = 500_000;
const ALL: &Space = &Space::All;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Number(pub f64);

impl Eq for Number {}

impl Hash for Number {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.0 + 0.0).to_bits().hash(state);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Space {
    All,
    None,
    Bool(bool),
    Number(Number),
    Text(String),
    Variant(Option<Name>, String, Vec<Space>),
    Or(Vec<Space>),
}

#[derive(Clone, PartialEq)]
enum Head<'a> {
    None,
    Bool(bool),
    Number(Number),
    Text(&'a str),
    Variant(Option<Name>, &'a str, usize),
}

type Row<'a> = Vec<&'a Space>;
type Split<'a> = Vec<(&'a Space, Row<'a>)>;

pub struct Cases<'a> {
    enums: &'a HashMap<Name, Vec<(String, Vec<Type>)>>,
    steps: &'a mut usize,
}

impl Space {
    pub fn any_of(sides: Vec<Space>) -> Space {
        let mut seen = HashSet::new();
        let mut kept = Vec::new();
        for side in sides {
            let parts = match side {
                Space::All => return Space::All,
                Space::Or(parts) => parts,
                other => vec![other],
            };
            for part in parts {
                if seen.insert(part.clone()) {
                    kept.push(part);
                }
            }
        }
        if kept.len() == 1 {
            kept.remove(0)
        } else {
            Space::Or(kept)
        }
    }

    pub fn takes_none(&self) -> bool {
        match self {
            Space::None => true,
            Space::Or(sides) => sides.contains(&Space::None),
            _ => false,
        }
    }

    fn sides(&self) -> &[Space] {
        match self {
            Space::Or(sides) => sides,
            other => std::slice::from_ref(other),
        }
    }

    fn head(&self) -> Option<Head<'_>> {
        Some(match self {
            Space::All | Space::Or(_) => return None,
            Space::None => Head::None,
            Space::Bool(value) => Head::Bool(*value),
            Space::Number(n) => Head::Number(*n),
            Space::Text(text) => Head::Text(text),
            Space::Variant(owner, variant, inner) => {
                Head::Variant(owner.clone(), variant, inner.len())
            }
        })
    }

    fn inside<'a>(&'a self, head: &Head) -> Option<Row<'a>> {
        match self {
            Space::All => Some(vec![ALL; head.size()]),
            Space::Variant(_, _, inner) if self.head().as_ref() == Some(head) => {
                Some(inner.iter().collect())
            }
            _ => (self.head().as_ref() == Some(head)).then(Vec::new),
        }
    }
}

impl Head<'_> {
    fn size(&self) -> usize {
        match self {
            Head::Variant(_, _, size) => *size,
            _ => 0,
        }
    }

    fn shown(&self, inner: &[String]) -> String {
        match self {
            Head::None => "none".to_string(),
            Head::Bool(value) => value.to_string(),
            Head::Number(_) | Head::Text(_) => "_".to_string(),
            Head::Variant(owner, variant, _) => {
                let owner = owner
                    .as_ref()
                    .map_or(String::new(), |name| format!("{name}."));
                if inner.iter().all(|text| text == "_") {
                    format!("{owner}{variant}")
                } else {
                    format!("{owner}{variant}({})", inner.join(", "))
                }
            }
        }
    }
}

impl<'a> Cases<'a> {
    pub fn new(enums: &'a HashMap<Name, Vec<(String, Vec<Type>)>>, steps: &'a mut usize) -> Self {
        Cases { enums, steps }
    }

    pub fn too_many(&self) -> bool {
        *self.steps > LIMIT
    }

    fn charge(&mut self, steps: usize) -> bool {
        *self.steps = self.steps.saturating_add(steps);
        !self.too_many()
    }

    pub fn reachable(&mut self, above: &[Space], arm: &Space) -> bool {
        let rows = self.rows(above);
        self.escapes(&rows, &[arm], &[Type::Any]).is_some() || self.too_many()
    }

    pub fn missing(&mut self, arms: &[Space], ty: &Type) -> Vec<String> {
        let rows = self.rows(arms);
        let Some(heads) = self.heads(ty) else {
            let found = self.escapes(&rows, &[ALL], std::slice::from_ref(ty));
            return found.map_or(Vec::new(), |mut found| vec![found.remove(0)]);
        };
        let split = self.split(&rows);
        let mut missing = Vec::new();
        for (head, inner) in heads {
            let rows = self.within(&split, &head);
            let found = self.escapes(&rows, &vec![ALL; inner.len()], &inner);
            missing.extend(found.map(|found| head.shown(&found)));
        }
        missing
    }

    fn rows<'s>(&mut self, spaces: &'s [Space]) -> Vec<Row<'s>> {
        if !self.charge(spaces.len() / 16) {
            return Vec::new();
        }
        spaces.iter().map(|space| vec![space]).collect()
    }

    fn split<'s>(&mut self, rows: &[Row<'s>]) -> Split<'s> {
        let mut out = Vec::new();
        for row in rows {
            let sides = row[0].sides();
            if sides.len() * row.len() > 1 && !self.charge(sides.len() * row.len()) {
                return Vec::new();
            }
            out.extend(sides.iter().map(|side| (side, row[1..].to_vec())));
        }
        out
    }

    fn within<'s>(&mut self, rows: &Split<'s>, head: &Head) -> Vec<Row<'s>> {
        if !self.charge(rows.len() / 16 + 1) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (first, rest) in rows {
            if let Some(mut row) = first.inside(head) {
                if !self.charge(row.len() + rest.len() + 1) {
                    return Vec::new();
                }
                row.extend(rest);
                out.push(row);
            }
        }
        out
    }

    fn heads(&mut self, ty: &Type) -> Option<Vec<(Head<'a>, Vec<Type>)>> {
        match ty {
            Type::Optional(inner) => {
                let mut heads = self.heads(inner)?;
                heads.insert(0, (Head::None, Vec::new()));
                Some(heads)
            }
            Type::None => Some(vec![(Head::None, Vec::new())]),
            Type::Bool => Some(vec![
                (Head::Bool(true), Vec::new()),
                (Head::Bool(false), Vec::new()),
            ]),
            Type::Enum(owner) => {
                let enums = self.enums;
                let mut heads = Vec::new();
                for (variant, inner) in enums.get(owner)? {
                    if !self.charge(inner.len() + 1) {
                        return None;
                    }
                    let head = Head::Variant(Some(owner.clone()), variant, inner.len());
                    heads.push((head, inner.clone()));
                }
                Some(heads)
            }
            _ => None,
        }
    }

    fn escapes(&mut self, rows: &[Row], arm: &[&Space], types: &[Type]) -> Option<Vec<String>> {
        if !self.charge(arm.len() + 1) {
            return None;
        }
        let Some((first, rest)) = arm.split_first() else {
            return rows.is_empty().then(Vec::new);
        };
        if let Space::Or(sides) = first {
            return sides.iter().find_map(|side| {
                let arm: Row = std::iter::once(side).chain(rest.iter().copied()).collect();
                self.escapes(rows, &arm, types)
            });
        }
        let rows = self.split(rows);
        let known = rows.iter().any(|(first, _)| **first != Space::All);
        let heads = match first.head() {
            Some(head) => vec![(head.clone(), vec![Type::Any; head.size()])],
            None if known => self.heads(&types[0]).unwrap_or_default(),
            None => Vec::new(),
        };
        if self.too_many() {
            return None;
        }
        if heads.is_empty() {
            let rows: Vec<Row> = rows
                .into_iter()
                .filter(|(first, _)| **first == Space::All)
                .map(|(_, rest)| rest)
                .collect();
            let mut found = self.escapes(&rows, rest, &types[1..])?;
            found.insert(0, "_".to_string());
            return Some(found);
        }
        for (head, mut inner) in heads {
            let mut arm = first.inside(&head)?;
            let size = arm.len();
            arm.extend(rest);
            inner.extend_from_slice(&types[1..]);
            let rows = self.within(&rows, &head);
            if let Some(mut found) = self.escapes(&rows, &arm, &inner) {
                let after = found.split_off(size);
                found = vec![head.shown(&found)];
                found.extend(after);
                return Some(found);
            }
        }
        None
    }
}
