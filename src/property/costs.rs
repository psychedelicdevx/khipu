use std::collections::HashMap;

use super::{DEEPEST, Making, Rng, Target, World, number, set_of, variant_of};
use crate::cost::{Amount, Costs, FEWEST_SIZES, Point, outgrown};
use crate::error::Error;
use crate::interpreter::{Interpreter, OUT_OF_TIME};
use crate::parser::{Block, Expr, Stmt, Type, map_of, unwritten_functions};
use crate::vm::SLICE;

const SIZES: std::ops::RangeInclusive<u32> = 4..=12;
const STILL: usize = 2;
const ENOUGH_WORK: u64 = 500_000;
const SLICES: usize = 1000;
const TRIES: usize = 20;
const SPREAD: usize = 1_000_000;
const NESTED: usize = 2;

pub enum Measured {
    Kept(usize),
    Broke(Error),
    Skipped(String),
}

pub struct Cost {
    pub name: String,
    pub text: String,
    pub measured: Measured,
}

pub fn check_costs(
    program: &Block,
    interpreter: &mut Interpreter,
    wants: &dyn Fn(&str) -> bool,
    tried: &mut dyn FnMut(Cost),
) {
    let world = World::of(program);
    let unwritten = unwritten_functions(program);
    for target in &world.targets {
        let Some(costs) = target.costs() else {
            continue;
        };
        let name = target.name.replace('#', ".");
        if !wants(&name) || unwritten.iter().any(|(_, name)| *name == target.name) {
            continue;
        }
        tried(Cost {
            name,
            text: costs.text.clone(),
            measured: world.measure(target, costs, interpreter),
        });
    }
}

impl Target<'_> {
    pub(super) fn costs(&self) -> Option<&Costs> {
        match self.function {
            Expr::Function { costs, .. } => costs.as_deref(),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Mixed,
    Rising,
    Falling,
    Same,
}

impl Shape {
    const ALL: [Shape; 4] = [Shape::Mixed, Shape::Rising, Shape::Falling, Shape::Same];

    fn ranks(self, size: usize) -> Vec<usize> {
        let mut ranks: Vec<usize> = (0..size).collect();
        match self {
            Shape::Mixed => {
                let mut rng = Rng::seeded("mixed");
                for at in (1..size).rev() {
                    ranks.swap(at, rng.below(at + 1));
                }
            }
            Shape::Rising => {}
            Shape::Falling => ranks.reverse(),
            Shape::Same => ranks.fill(size / 2),
        }
        ranks
    }

    fn shown(self) -> &'static str {
        match self {
            Shape::Mixed => "",
            Shape::Rising => ", on items in order",
            Shape::Falling => ", on items in reverse order",
            Shape::Same => ", on items that are all the same",
        }
    }
}

struct Place {
    path: String,
    number: bool,
}

impl Place {
    fn shown(&self) -> String {
        if self.number {
            self.path.clone()
        } else {
            format!("len({})", self.path)
        }
    }
}

enum Worked {
    Done(u64),
    TooLong,
    Failed,
}

impl World<'_> {
    fn measure(&self, target: &Target, costs: &Costs, interpreter: &mut Interpreter) -> Measured {
        let types = match self.typed(target) {
            Ok(types) => types,
            Err(reason) => return Measured::Skipped(reason),
        };
        let mut mentioned: Vec<Place> = Vec::new();
        costs.amount.visit(&mut |amount| {
            let (path, number) = match amount {
                Amount::Value(path) => (path, true),
                Amount::Length(path) => (path, false),
                _ => return,
            };
            if mentioned.iter().all(|place| place.path != *path) {
                mentioned.push(Place {
                    path: path.clone(),
                    number,
                });
            }
        });
        let mut others = Vec::new();
        for (param, ty) in target.params.iter().zip(&types) {
            self.places(param, ty, 0, &mut others);
        }
        others.retain(|place| mentioned.iter().all(|known| known.path != place.path));
        let (numbers, lists): (Vec<Place>, Vec<Place>) =
            others.into_iter().partition(|place| place.number);

        let mut sweeps: Vec<Vec<&Place>> = vec![mentioned.iter().collect()];
        if mentioned.len() > 1 {
            sweeps.extend(mentioned.iter().map(|place| vec![place]));
        }
        sweeps.push(lists.iter().collect());
        sweeps.push(numbers.iter().collect());
        sweeps.retain(|sweep| !sweep.is_empty());
        if sweeps.is_empty() {
            return Measured::Skipped("it has nothing that can grow".to_string());
        }

        let mut largest = 0;
        for (index, growing) in sweeps.iter().enumerate() {
            for shape in Shape::ALL {
                if shape != Shape::Mixed && growing.iter().all(|place| place.number) {
                    break;
                }
                let sweep = Sweep {
                    world: self,
                    target,
                    types: &types,
                    costs,
                    mentioned: &mentioned,
                    growing,
                    shape,
                };
                match sweep.run(interpreter) {
                    Ok(size) => largest = largest.max(size),
                    Err(error) => return Measured::Broke(error),
                }
            }
            if index == 0 && largest == 0 {
                return Measured::Skipped("no call could be measured at four sizes".to_string());
            }
        }
        Measured::Kept(largest)
    }

    fn places(&self, path: &str, ty: &Type, depth: usize, found: &mut Vec<Place>) {
        match ty.plain() {
            Type::Number if depth == 0 => found.push(Place {
                path: path.to_string(),
                number: true,
            }),
            Type::Str | Type::List(_) | Type::Map(..) | Type::Set(_) => found.push(Place {
                path: path.to_string(),
                number: false,
            }),
            Type::Named(name, args) if depth < NESTED => {
                let Some(decl) = self.structs.get(name.as_str()) else {
                    return;
                };
                for (field, ty) in &decl.fields {
                    let ty = ty.filled(&decl.type_params, args);
                    self.places(&format!("{path}.{field}"), &ty, depth + 1, found);
                }
            }
            _ => {}
        }
    }
}

struct Sweep<'a> {
    world: &'a World<'a>,
    target: &'a Target<'a>,
    types: &'a [&'a Type],
    costs: &'a Costs,
    mentioned: &'a [Place],
    growing: &'a [&'a Place],
    shape: Shape,
}

impl Sweep<'_> {
    fn run(&self, interpreter: &mut Interpreter) -> Result<usize, Error> {
        let sizes: Vec<usize> = SIZES.map(|power| 1 << power).collect();
        let Some(attempt) = (0..TRIES)
            .find(|attempt| matches!(self.work(sizes[0], *attempt, interpreter), Worked::Done(_)))
        else {
            return Ok(0);
        };
        let mut points: Vec<Point> = Vec::new();
        for size in sizes {
            match self.work(size, attempt, interpreter) {
                Worked::Done(work) => {
                    points.push(Point {
                        size: size as f64,
                        promised: self.promised(size),
                        work: work as f64,
                    });
                    if work > ENOUGH_WORK && points.len() >= FEWEST_SIZES {
                        break;
                    }
                }
                Worked::TooLong => {
                    let most = SLICES as f64 * f64::from(SLICE);
                    if let Some(first) = points.first()
                        && most / self.promised(size) > 4.0 * first.work / first.promised
                    {
                        return Err(self.broke(&format!(
                            "{} times {} took more than {} times the work",
                            size as f64 / first.size,
                            self.names(),
                            times(most / first.work)
                        )));
                    }
                    break;
                }
                Worked::Failed => break,
            }
        }
        let (Some(outgrown), [.., first, _, _, last]) = (outgrown(&points), points.as_slice())
        else {
            return Ok(0);
        };
        let Some(class) = outgrown else {
            return Ok(last.size as usize);
        };
        let name = match self.growing {
            [only] => only.shown(),
            _ => "n".to_string(),
        };
        Err(self.broke(&format!(
            "{} times {} took {} times the work, like {}",
            last.size / first.size,
            self.names(),
            times(last.work / first.work),
            class.replace('$', &name)
        )))
    }

    fn broke(&self, how: &str) -> Error {
        let name = self.target.name.replace('#', ".");
        let (text, when) = (&self.costs.text, self.shape.shown());
        Error::new(
            self.costs.line,
            format!("{name} costs {text}, but {how}{when}"),
        )
    }

    fn names(&self) -> String {
        let names: Vec<String> = self.growing.iter().map(|place| place.shown()).collect();
        names.join(" and ")
    }

    fn sizes(&self, size: usize) -> HashMap<String, usize> {
        let still = self.mentioned.iter().map(|place| (place, STILL));
        let growing = self.growing.iter().map(|place| (*place, size));
        still
            .chain(growing)
            .map(|(place, size)| (place.path.clone(), size))
            .collect()
    }

    fn promised(&self, size: usize) -> f64 {
        self.costs.amount.at(&self.sizes(size))
    }

    fn work(&self, size: usize, attempt: usize, interpreter: &mut Interpreter) -> Worked {
        let mut making = self.world.making(self.target);
        making.rng.0 ^= attempt as u64;
        making.size = STILL + attempt;
        let sizes = self.sizes(size);
        let mut given = Vec::new();
        let mut args = Vec::new();
        for (index, (param, ty)) in self.target.params.iter().zip(self.types).enumerate() {
            let Some(value) = making.grown(ty, param, &sizes, self.shape) else {
                return Worked::Failed;
            };
            let name = format!("argument{index}#");
            args.push(Expr::Variable(name.clone()));
            given.push((0, Stmt::Let(name, None, value)));
        }
        if interpreter.run(&given).is_err() {
            return Worked::Failed;
        }
        let call = vec![(0, Stmt::Expr(self.target.call_of(&args)))];
        match interpreter.work_of(&call, SLICES) {
            Ok(work) => Worked::Done(work),
            Err(error) if error.message == OUT_OF_TIME => Worked::TooLong,
            Err(_) => Worked::Failed,
        }
    }
}

fn times(ratio: f64) -> String {
    let rounded = if ratio < 10.0 {
        (ratio * 10.0).round() / 10.0
    } else {
        ratio.round()
    };
    rounded.to_string()
}

impl Making<'_> {
    fn grown(
        &mut self,
        ty: &Type,
        path: &str,
        sizes: &HashMap<String, usize>,
        shape: Shape,
    ) -> Option<Expr> {
        const LETTERS: &[u8] = b" ,0123456789abcdefghijklmnopqrst";
        if let Some(&size) = sizes.get(path) {
            let ranks = shape.ranks(size);
            return Some(match ty.plain() {
                Type::Number => number(size as f64),
                Type::Str => {
                    let letter = |rank: usize| char::from(LETTERS[rank * LETTERS.len() / size]);
                    Expr::Str(ranks.into_iter().map(letter).collect())
                }
                Type::List(inner) => Expr::List(
                    ranks
                        .into_iter()
                        .map(|rank| self.ranked(inner, rank, size, 0))
                        .collect::<Option<_>>()?,
                ),
                Type::Set(_) | Type::Map(..) => self.table(ty, ranks, size, 0)?,
                _ => return None,
            });
        }
        let inside = format!("{path}.");
        match ty.plain() {
            Type::Named(name, args) if sizes.keys().any(|path| path.starts_with(&inside)) => {
                let decl = *self.world.structs.get(name.as_str())?;
                let fields = decl
                    .fields
                    .iter()
                    .map(|(field, ty)| {
                        let ty = ty.filled(&decl.type_params, args);
                        let value = self.grown(&ty, &format!("{inside}{field}"), sizes, shape)?;
                        Some((field.clone(), value))
                    })
                    .collect::<Option<_>>()?;
                Some(Expr::StructLit(name.clone(), fields))
            }
            Type::Function(..) => self.ranked(ty, 0, 1, 0),
            _ => self.value(ty, 0),
        }
    }

    fn table(&mut self, ty: &Type, ranks: Vec<usize>, size: usize, depth: usize) -> Option<Expr> {
        let mut made = Vec::new();
        for rank in ranks {
            match ty {
                Type::Map(key, held) => {
                    made.push(self.ranked(key, rank, size, depth)?);
                    made.push(self.ranked(held, rank, size, depth)?);
                }
                Type::Set(item) => made.push(self.ranked(item, rank, size, depth)?),
                _ => return None,
            }
        }
        Some(match ty {
            Type::Map(..) => map_of(made),
            _ => set_of(Expr::List(made)),
        })
    }

    fn ranked(&mut self, ty: &Type, rank: usize, size: usize, depth: usize) -> Option<Expr> {
        let step = rank * (SPREAD / size);
        Some(match ty.plain() {
            Type::Number => number((step + 1) as f64),
            Type::Bool => Expr::Bool(rank.is_multiple_of(2)),
            Type::Str => Expr::Str(format!("k{step:06}")),
            Type::None => Expr::None,
            Type::Optional(_) if rank.is_multiple_of(4) || depth >= DEEPEST => Expr::None,
            Type::Optional(inner) => self.ranked(inner, rank, size, depth + 1)?,
            Type::List(inner) => Expr::List(
                (0..3usize.saturating_sub(depth))
                    .map(|next| self.ranked(inner, (rank + next) % size, size, depth + 1))
                    .collect::<Option<_>>()?,
            ),
            Type::Set(_) | Type::Map(..) => {
                let few = (0..3usize.saturating_sub(depth)).map(|next| (rank + next) % size);
                self.table(ty, few.collect(), size, depth + 1)?
            }
            Type::Function(params, returns) => {
                let names: Vec<String> = (0..params.len()).map(|at| format!("p{at}")).collect();
                let given = params
                    .iter()
                    .position(|param| param == &**returns || **returns == Type::Any);
                let result = match given {
                    Some(at) => Expr::Variable(names[at].clone()),
                    None => self.ranked(returns, 0, 1, depth + 1)?,
                };
                Expr::Function {
                    name: String::new(),
                    type_params: Vec::new(),
                    param_types: vec![None; names.len()],
                    defaults: vec![None; names.len()],
                    params: names,
                    returns: None,
                    uses: None,
                    costs: None,
                    body: vec![(0, Stmt::Return(Some(result)))].into(),
                }
            }
            Type::Named(name, _) if self.type_params.contains(name) => number((step + 1) as f64),
            Type::Named(..) if depth > DEEPEST => return None,
            Type::Named(name, args) => {
                let world = self.world;
                if let Some(decl) = world.structs.get(name.as_str()) {
                    let fields = decl
                        .fields
                        .iter()
                        .map(|(field, ty)| {
                            let ty = ty.filled(&decl.type_params, args);
                            Some((field.clone(), self.ranked(&ty, rank, size, depth + 1)?))
                        })
                        .collect::<Option<_>>()?;
                    return Some(Expr::StructLit(name.clone(), fields));
                }
                let decl = world.enums.get(name.as_str())?;
                (0..decl.variants.len()).find_map(|step| {
                    let (variant, payload) = &decl.variants[(rank + step) % decl.variants.len()];
                    let made = variant_of(name, variant);
                    if payload.is_empty() {
                        return Some(made);
                    }
                    let payload = payload
                        .iter()
                        .map(|ty| {
                            let ty = ty.filled(&decl.type_params, args);
                            self.ranked(&ty, rank, size, depth + 1)
                        })
                        .collect::<Option<_>>()?;
                    Some(Expr::Call(Box::new(made), payload))
                })?
            }
            _ => return None,
        })
    }
}
