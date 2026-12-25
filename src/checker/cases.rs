use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use super::{EnumInfo, StructInfo};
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
    Range(Number, Number, bool),
    Text(String),
    Variant(Option<Name>, String, Vec<Space>),
    Record(Vec<(String, Space)>),
    List(Vec<Space>, bool, Vec<Space>),
    Or(Vec<Space>),
}

#[derive(Clone, PartialEq)]
enum Head<'a> {
    None,
    Bool(bool),
    Point(f64),
    Between(f64, f64),
    Text(&'a str),
    Variant(Option<Name>, &'a str, usize),
    Record(Vec<&'a str>),
    List(usize, Option<usize>),
}

type Row<'a> = Vec<&'a Space>;
type Split<'a> = Vec<(&'a Space, Row<'a>)>;

pub struct Cases<'a> {
    enums: &'a HashMap<Name, EnumInfo>,
    structs: &'a HashMap<Name, StructInfo>,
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

    fn lengths(&self) -> Option<(usize, bool, usize)> {
        match self {
            Space::List(first, open, last) => Some((first.len(), *open, last.len())),
            _ => None,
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
            Space::None => Head::None,
            Space::Bool(value) => Head::Bool(*value),
            Space::Text(text) => Head::Text(text),
            Space::Variant(owner, variant, inner) => {
                Head::Variant(owner.clone(), variant, inner.len())
            }
            _ => return None,
        })
    }

    fn inside<'a>(&'a self, head: &Head) -> Option<Row<'a>> {
        match (self, head) {
            (Space::All, _) => Some(vec![ALL; head.size()]),
            (Space::Range(from, to, closed), Head::Point(n)) => {
                (from.0 <= *n && (*n < to.0 || *closed && *n == to.0)).then(Vec::new)
            }
            (Space::Range(from, to, _), Head::Between(low, high)) => {
                (from.0 <= *low && *high <= to.0).then(Vec::new)
            }
            (Space::Record(fields), Head::Record(names)) => Some(
                names
                    .iter()
                    .map(|name| {
                        let field = fields.iter().find(|(field, _)| field == name);
                        field.map_or(ALL, |(_, space)| space)
                    })
                    .collect(),
            ),
            (Space::List(first, open, last), Head::List(len, more)) => {
                let named = first.len() + last.len();
                let fits = if *open {
                    named <= *len
                } else {
                    named == *len && more.is_none()
                };
                fits.then(|| {
                    let gap = std::iter::repeat_n(ALL, len - named);
                    first.iter().chain(gap).chain(last).collect()
                })
            }
            (Space::Variant(_, _, inner), _) if self.head().as_ref() == Some(head) => {
                Some(inner.iter().collect())
            }
            _ => (self.head().as_ref() == Some(head)).then(Vec::new),
        }
    }
}

impl Head<'_> {
    fn size(&self) -> usize {
        match self {
            Head::Variant(_, _, size) | Head::List(size, _) => *size,
            Head::Record(names) => names.len(),
            _ => 0,
        }
    }
}

fn numbers<'a>(rows: &Split, from: f64, to: f64) -> Vec<Head<'a>> {
    let mut edges = vec![from, to];
    for (space, _) in rows {
        if let Space::Range(low, high, _) = space {
            edges.extend([low.0, high.0].into_iter().filter(|n| from < *n && *n < to));
        }
    }
    edges.sort_by(f64::total_cmp);
    edges.dedup();
    let between: Vec<Head> = edges
        .windows(2)
        .map(|pair| Head::Between(pair[0], pair[1]))
        .collect();
    edges.into_iter().map(Head::Point).chain(between).collect()
}

fn longest(spaces: impl Iterator<Item = (usize, bool, usize)>) -> (usize, usize) {
    let (mut exact, mut first, mut last) = (0, 0, 0);
    for (before, open, after) in spaces {
        if open {
            first = first.max(before);
            last = last.max(after);
        } else {
            exact = exact.max(before + 1);
        }
    }
    (exact.max(first + last), last)
}

impl<'a> Cases<'a> {
    pub fn new(
        enums: &'a HashMap<Name, EnumInfo>,
        structs: &'a HashMap<Name, StructInfo>,
        steps: &'a mut usize,
    ) -> Self {
        Cases {
            enums,
            structs,
            steps,
        }
    }

    pub fn too_many(&self) -> bool {
        *self.steps > LIMIT
    }

    fn charge(&mut self, steps: usize) -> bool {
        *self.steps = self.steps.saturating_add(steps);
        !self.too_many()
    }

    pub fn reachable(&mut self, above: &[Space], arm: &Space) -> bool {
        if above.is_empty() {
            return true;
        }
        let rows = self.rows(above);
        self.escapes(&rows, &[arm], &[Type::Any]).is_some() || self.too_many()
    }

    pub fn missing(&mut self, arms: &[Space], ty: &Type) -> Vec<String> {
        let rows = self.rows(arms);
        let split = self.split(&rows);
        let Some(heads) = self.heads(ty, &split) else {
            let found = self.escapes(&rows, &[ALL], std::slice::from_ref(ty));
            return found.map_or(Vec::new(), |mut found| vec![found.remove(0)]);
        };
        let mut missing = Vec::new();
        for (head, inner) in heads {
            let rows = self.within(&split, &head);
            let found = self.escapes(&rows, &vec![ALL; inner.len()], &inner);
            missing.extend(found.map(|found| self.shown(&head, &found)));
        }
        missing
    }

    fn shown(&self, head: &Head, inner: &[String]) -> String {
        let plain = inner.iter().all(|text| text == "_");
        match head {
            Head::None => "none".to_string(),
            Head::Bool(value) => value.to_string(),
            Head::Variant(Some(owner), "", _) if !plain => {
                let info = self.structs.get(owner);
                let named = info.iter().flat_map(|info| &info.fields).zip(inner);
                let fields: Vec<String> = named
                    .filter(|(_, text)| *text != "_")
                    .map(|((field, _), text)| format!("{field}: {text}"))
                    .collect();
                format!("{owner} {{ {} }}", fields.join(", "))
            }
            Head::Variant(Some(owner), variant, _) if !variant.is_empty() => {
                let inner = if plain {
                    String::new()
                } else {
                    format!("({})", inner.join(", "))
                };
                format!("{owner}.{variant}{inner}")
            }
            Head::List(0, Some(_)) => "_".to_string(),
            Head::List(len, more) => {
                let mut items = inner.to_vec();
                if let Some(last) = more {
                    items.insert(len - last, "..".to_string());
                }
                format!("[{}]", items.join(", "))
            }
            _ => "_".to_string(),
        }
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

    fn lengths<'s>(
        &mut self,
        (longest, last): (usize, usize),
        item: &Type,
    ) -> Vec<(Head<'s>, Vec<Type>)> {
        if !self.charge((longest + 1).saturating_mul(longest + 1)) {
            return Vec::new();
        }
        (0..longest)
            .map(|len| (len, None))
            .chain([(longest, Some(last))])
            .map(|(len, more)| (Head::List(len, more), vec![item.clone(); len]))
            .collect()
    }

    fn heads<'s>(&mut self, ty: &Type, rows: &Split<'s>) -> Option<Vec<(Head<'s>, Vec<Type>)>>
    where
        'a: 's,
    {
        match ty.plain() {
            Type::Optional(inner) => {
                let mut heads = self.heads(inner, rows)?;
                heads.insert(0, (Head::None, Vec::new()));
                Some(heads)
            }
            Type::None => Some(vec![(Head::None, Vec::new())]),
            Type::Bool => Some(vec![
                (Head::Bool(true), Vec::new()),
                (Head::Bool(false), Vec::new()),
            ]),
            Type::Enum(owner, args) => {
                let info = self.enums.get(owner)?;
                let mut heads = Vec::new();
                for (variant, inner) in &info.variants {
                    if !self.charge(inner.len() + 1) {
                        return None;
                    }
                    let head = Head::Variant(Some(owner.clone()), variant, inner.len());
                    let inner = inner.iter().map(|ty| ty.filled(&info.params, args));
                    heads.push((head, inner.collect()));
                }
                Some(heads)
            }
            Type::Struct(owner, args) => {
                let info = self.structs.get(owner)?;
                if !self.charge(info.fields.len()) {
                    return None;
                }
                let types = info
                    .fields
                    .iter()
                    .map(|(_, ty)| ty.filled(&info.params, args));
                let types: Vec<Type> = types.collect();
                let head = Head::Variant(Some(owner.clone()), "", types.len());
                Some(vec![(head, types)])
            }
            Type::Record => {
                let head = self.names(ALL, rows)?;
                let inner = vec![Type::Any; head.size()];
                Some(vec![(head, inner)])
            }
            Type::List(item) => {
                let longest = longest(rows.iter().filter_map(|(space, _)| space.lengths()));
                Some(self.lengths(longest, item))
            }
            _ => None,
        }
    }

    fn names<'s>(&mut self, space: &'s Space, rows: &Split<'s>) -> Option<Head<'s>> {
        let mut names = Vec::new();
        let mut seen = HashSet::new();
        for space in rows.iter().map(|(space, _)| *space).chain([space]) {
            if let Space::Record(fields) = space {
                let fields = fields.iter().map(|(name, _)| name.as_str());
                names.extend(fields.filter(|name| seen.insert(*name)));
            }
        }
        self.charge(names.len() * names.len() * (rows.len() + 1) / 16)
            .then_some(Head::Record(names))
    }

    fn heads_of<'s>(&mut self, space: &'s Space, rows: &Split<'s>) -> Vec<(Head<'s>, Vec<Type>)> {
        let any = |head: Head<'s>| {
            let inner = vec![Type::Any; head.size()];
            (head, inner)
        };
        match space {
            Space::Range(from, to, _) if from == to => vec![any(Head::Point(from.0))],
            Space::Range(from, to, closed) => {
                if !self.charge(rows.len()) {
                    return Vec::new();
                }
                numbers(rows, from.0, to.0)
                    .into_iter()
                    .filter(|head| *closed || *head != Head::Point(to.0))
                    .map(any)
                    .collect()
            }
            Space::Record(_) => self.names(space, rows).into_iter().map(any).collect(),
            Space::List(..) => {
                let all = rows.iter().map(|(space, _)| *space).chain([space]);
                let longest = longest(all.filter_map(Space::lengths));
                let mut heads = self.lengths(longest, &Type::Any);
                heads.retain(|(head, _)| space.inside(head).is_some());
                heads
            }
            _ => space.head().into_iter().map(any).collect(),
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
        let heads = match first {
            Space::All if known => self.heads(&types[0], &rows).unwrap_or_default(),
            Space::All => Vec::new(),
            space => self.heads_of(space, &rows),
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
                found = vec![self.shown(&head, &found)];
                found.extend(after);
                return Some(found);
            }
        }
        None
    }
}
