use khipu::parser::{Expr, Type};

use crate::term::Terms;

const ODD: [char; 14] = [
    'é', 'ß', '漢', '😀', '\n', '\r', '\t', '\0', '\u{1f}', '\u{7f}', '\u{85}', ' ', '"', '\\',
];

pub struct Values<'a> {
    pub terms: &'a Terms,
    pub marks: Vec<char>,
    seed: u64,
}

impl<'a> Values<'a> {
    pub fn new(terms: &'a Terms, source: &str, seed: u64) -> Values<'a> {
        let marks = source.chars().filter(char::is_ascii_punctuation).collect();
        Values {
            terms,
            marks,
            seed: seed | 1,
        }
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        ((self.seed >> 16) % n.max(1) as u64) as usize
    }

    pub fn letter(&mut self) -> char {
        match self.below(4) {
            0 => ODD[self.below(ODD.len())],
            1 => {
                let at = self.below(self.marks.len());
                self.marks[at]
            }
            _ => char::from(33 + self.below(94) as u8),
        }
    }

    fn string(&mut self, wild: bool) -> String {
        if wild && self.below(2) == 0 {
            return (0..self.below(8)).map(|_| self.letter()).collect();
        }
        let size = 1 + self.below(8);
        (0..size)
            .map(|_| char::from(b"abcdefghijklmnopqrstuvwxyz0123456789"[self.below(36)]))
            .collect()
    }

    fn number(&mut self) -> f64 {
        let size = self.below(53) as u32;
        let whole = self.below(1 << size.min(47)) as f64 * f64::from(1 << size.saturating_sub(47));
        match self.below(8) {
            0 => -whole,
            1 => self.below(8000) as f64 / 8.0 - 500.0,
            2 => self.below(100) as f64 / 10.0,
            3 => [1e20, 1e-7, 0.1 + 0.2, 0.0, -1.5e300][self.below(5)],
            _ => whole,
        }
    }

    pub fn value(&mut self, ty: &Type, wild: bool, deep: usize) -> Expr {
        match ty {
            Type::Number => match self.number() {
                n if n < 0.0 => Expr::Negate(Box::new(Expr::Number(-n))),
                n => Expr::Number(n),
            },
            Type::Bool => Expr::Bool(self.below(2) == 0),
            Type::Str => Expr::Str(self.string(wild)),
            Type::Optional(_) if self.below(3) == 0 => Expr::None,
            Type::Optional(inner) => self.value(inner, wild, deep),
            Type::List(inner) => {
                let count = if deep > 3 { 0 } else { self.below(5) };
                Expr::List(
                    (0..count)
                        .map(|_| self.value(inner, wild, deep + 1))
                        .collect(),
                )
            }
            Type::Bytes => {
                let items = (0..self.below(12)).map(|_| Expr::Number(self.below(256) as f64));
                let items = Expr::List(items.collect());
                Expr::Call(Box::new(Expr::Variable("bytes".to_string())), vec![items])
            }
            Type::Named(name) => {
                if let Some(decl) = self.terms.structs.get(name) {
                    let fields = decl
                        .fields
                        .iter()
                        .map(|(field, ty)| (field.clone(), self.value(ty, wild, deep + 1)));
                    return Expr::StructLit(name.clone(), fields.collect());
                }
                let decl = &self.terms.enums[name];
                let (variant, types) = &decl.variants[self.below(decl.variants.len())];
                let owner = Box::new(Expr::Variable(name.clone()));
                let made = Expr::Field(owner, variant.clone(), 0);
                if types.is_empty() {
                    return made;
                }
                let values = types
                    .iter()
                    .map(|ty| self.value(ty, wild, deep + 1))
                    .collect();
                Expr::Call(Box::new(made), values)
            }
            other => panic!("no value of type {other}"),
        }
    }

    pub fn near(&mut self, value: &Expr, ty: &Type, wild: bool) -> Expr {
        match (value, ty) {
            (Expr::StructLit(name, fields), Type::Named(_)) => {
                let mut fields = fields.clone();
                let at = self.below(fields.len());
                let ty = self.terms.structs[name].fields[at].1.clone();
                fields[at].1 = self.near(&fields[at].1, &ty, wild);
                Expr::StructLit(name.clone(), fields)
            }
            (Expr::List(items), Type::List(inner)) if !items.is_empty() && self.below(3) > 0 => {
                let mut items = items.clone();
                let at = self.below(items.len());
                match self.below(3) {
                    0 => drop(items.remove(at)),
                    1 => {
                        let to = self.below(items.len());
                        items.swap(at, to);
                    }
                    _ => items[at] = self.near(&items[at], inner, wild),
                }
                Expr::List(items)
            }
            (value, Type::Optional(inner))
                if !matches!(value, Expr::None) && self.below(2) == 0 =>
            {
                self.near(value, inner, wild)
            }
            (Expr::Number(n), Type::Number) if self.below(2) == 0 => {
                Expr::Number(n + [0.5, 1.0][self.below(2)])
            }
            _ => self.value(ty, wild, 1),
        }
    }

    pub fn changed(&mut self, text: &str) -> String {
        let mut letters: Vec<char> = text.chars().collect();
        let at = self.below(letters.len() + 1);
        let new = if self.below(2) == 0 && !letters.is_empty() {
            letters[self.below(letters.len())]
        } else {
            self.letter()
        };
        match self.below(3) {
            0 if at < letters.len() => letters[at] = new,
            1 if at < letters.len() => drop(letters.remove(at)),
            _ => letters.insert(at, new),
        }
        letters.into_iter().collect()
    }
}
