use std::collections::HashMap;

use crate::parser::{Expr, Op};

#[derive(Debug, Clone, PartialEq)]
pub struct Costs {
    pub line: usize,
    pub text: String,
    pub amount: Amount,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Amount {
    Fixed(f64),
    Value(String),
    Length(String),
    Log(Box<Amount>),
    Add(Box<Amount>, Box<Amount>),
    Multiply(Box<Amount>, Box<Amount>),
}

impl Amount {
    #[must_use]
    pub fn read(expr: &Expr, params: &[String]) -> Option<Amount> {
        let both = |a: &Expr, b: &Expr| {
            Some((
                Box::new(Amount::read(a, params)?),
                Box::new(Amount::read(b, params)?),
            ))
        };
        Some(match expr {
            Expr::Line(_, inner) => Amount::read(inner, params)?,
            Expr::Number(n) if *n > 0.0 => Amount::Fixed(*n),
            Expr::Variable(_) | Expr::Field(..) => Amount::Value(place(expr, params)?),
            Expr::Binary(a, Op::Add, b) => {
                let (a, b) = both(a, b)?;
                Amount::Add(a, b)
            }
            Expr::Binary(a, Op::Mul, b) => {
                let (a, b) = both(a, b)?;
                Amount::Multiply(a, b)
            }
            Expr::Call(callee, args) => match (&**callee, args.as_slice()) {
                (Expr::Variable(name), [inner]) if name == "log" => {
                    Amount::Log(Box::new(Amount::read(inner, params)?))
                }
                (Expr::Variable(name), [inner]) if name == "len" => {
                    Amount::Length(place(inner, params)?)
                }
                (Expr::Field(inner, name, _), []) if name == "len" => {
                    Amount::Length(place(inner, params)?)
                }
                _ => return None,
            },
            _ => return None,
        })
    }

    #[must_use]
    pub fn at(&self, sizes: &HashMap<String, usize>) -> f64 {
        match self {
            Amount::Fixed(_) => 1.0,
            Amount::Value(place) | Amount::Length(place) => {
                sizes.get(place).map_or(1.0, |size| *size as f64)
            }
            Amount::Log(inner) => inner.at(sizes).max(2.0).log2(),
            Amount::Add(a, b) => a.at(sizes) + b.at(sizes),
            Amount::Multiply(a, b) => a.at(sizes) * b.at(sizes),
        }
    }

    pub fn visit<'a>(&'a self, see: &mut impl FnMut(&'a Amount)) {
        see(self);
        match self {
            Amount::Fixed(_) | Amount::Value(_) | Amount::Length(_) => {}
            Amount::Log(inner) => inner.visit(see),
            Amount::Add(a, b) | Amount::Multiply(a, b) => {
                a.visit(see);
                b.visit(see);
            }
        }
    }
}

fn place(expr: &Expr, params: &[String]) -> Option<String> {
    match expr {
        Expr::Line(_, inner) => place(inner, params),
        Expr::Variable(name) => params.contains(name).then(|| name.clone()),
        Expr::Field(inner, name, _) => Some(format!("{}.{name}", place(inner, params)?)),
        _ => None,
    }
}

pub type Class = (&'static str, fn(f64) -> f64);

pub const CLASSES: [Class; 8] = [
    ("1", |_| 1.0),
    ("log($)", f64::log2),
    ("$", |n| n),
    ("$ * log($)", |n| n * n.log2()),
    ("$ * $", |n| n * n),
    ("$ * $ * log($)", |n| n * n * n.log2()),
    ("$ * $ * $", |n| n * n * n),
    ("$ * $ * $ * log($)", |n| n * n * n * n.log2()),
];

pub const FEWEST_SIZES: usize = 4;
const FASTER: f64 = 1.5;
const CLEARLY: f64 = 2.0;

pub struct Point {
    pub size: f64,
    pub promised: f64,
    pub work: f64,
}

#[must_use]
pub fn outgrown(points: &[Point]) -> Option<Option<&'static str>> {
    let (first, last) = (points.first()?, points.last()?);
    if points.len() < FEWEST_SIZES {
        return None;
    }
    let expected = last.promised / first.promised;
    let shares: Vec<f64> = points.iter().map(|p| p.work / p.promised).collect();
    let ends = (points.len() / 2).min(3);
    let highest_early = shares[..ends].iter().copied().fold(0.0, f64::max);
    let stays_higher = shares[shares.len() - ends..]
        .iter()
        .all(|share| *share > highest_early);
    if !stays_higher || last.work / first.work < FASTER * expected {
        return Some(None);
    }
    let promised = misfit(points, |point| point.promised);
    let closest = CLASSES
        .iter()
        .filter(|(_, class)| class(last.size) / class(first.size) > expected)
        .map(|(name, class)| (*name, misfit(points, |point| class(point.size))))
        .min_by(|(_, a), (_, b)| a.total_cmp(b));
    Some(
        closest
            .filter(|(_, error)| error * CLEARLY < promised)
            .map(|(name, _)| name),
    )
}

fn misfit(points: &[Point], class: impl Fn(&Point) -> f64) -> f64 {
    let (mut weight, mut x, mut y, mut xx, mut xy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for point in points {
        let (grown, share) = (class(point), point.work.powi(-2));
        weight += share;
        x += share * grown;
        y += share * point.work;
        xx += share * grown * grown;
        xy += share * grown * point.work;
    }
    let spread = weight * xx - x * x;
    let slope = if spread > weight * xx * 1e-12 {
        ((weight * xy - x * y) / spread).max(0.0)
    } else {
        0.0
    };
    let (base, slope) = match (y - slope * x) / weight {
        base if base < 0.0 => (0.0, xy / xx),
        base => (base, slope),
    };
    points
        .iter()
        .map(|point| ((base + slope * class(point)) / point.work - 1.0).powi(2))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::{Point, outgrown};

    #[test]
    fn work_outgrows_a_promise_when_a_faster_class_fits_it_clearly_better() {
        type Shape = fn(f64) -> f64;
        let verdict = |promised: Shape, work: Shape| {
            let points: Vec<_> = (4..=12)
                .map(|power| f64::from(1 << power))
                .map(|size| Point {
                    size,
                    promised: promised(size),
                    work: work(size),
                })
                .collect();
            outgrown(&points).unwrap()
        };
        let one: Shape = |_| 1.0;
        let linear: Shape = |n| n;
        let sorting: Shape = |n| n * n.log2();
        let square: Shape = |n| n * n;
        assert_eq!(verdict(one, |_| 7.0), None);
        assert_eq!(verdict(one, |n| 5.0 + n.log2() % 3.0), None);
        assert_eq!(verdict(linear, |n| 50.0 * n + 900.0), None);
        assert_eq!(verdict(|n| n + 2.0, |n| 50.0 * n + 3.0), None);
        assert_eq!(verdict(sorting, linear), None);
        assert_eq!(verdict(sorting, |n| n * n.log2() - 1.25 * n), None);
        assert_eq!(verdict(square, |n| n * (n - 1.0) / 2.0), None);
        assert_eq!(
            verdict(linear, |n| 5.0 * n + 2.0 * n * (n.log2() % 2.0)),
            None
        );
        assert_eq!(verdict(|n| n * n * n * n, |n| n * n * n), None);
        assert_eq!(verdict(one, |n| [1.0, 3.0][n.log2() as usize % 2]), None);
        assert_eq!(verdict(linear, |n| n * n.log2() + 90.0 * n), None);
        assert_eq!(verdict(one, f64::log2), Some("log($)"));
        assert_eq!(verdict(f64::log2, linear), Some("$"));
        assert_eq!(verdict(linear, sorting), Some("$ * log($)"));
        assert_eq!(verdict(sorting, square), Some("$ * $"));
        assert_eq!(verdict(linear, |n| 100.0 * n + n * n), Some("$ * $"));
        assert_eq!(verdict(square, |n| n * n * n), Some("$ * $ * $"));
        assert!(outgrown(&[]).is_none());
    }
}
