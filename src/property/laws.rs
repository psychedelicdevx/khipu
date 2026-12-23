use std::collections::HashSet;

use super::{Effort, Outcome, Target, World};
use crate::interpreter::Interpreter;
use crate::parser::{Block, Expr, Parser, Type, requirements, unwritten_functions};

const FEWEST: usize = 100;
const SEARCH: Effort = Effort {
    calls: 1000,
    attempts: 10_000,
    searching: true,
};

pub struct Law {
    pub name: String,
    pub text: String,
    pub calls: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Constant,
    Commutative,
    Associative,
    Idempotent,
    UndoesItself,
    Linear,
    IgnoresOrder,
    Same,
    NotNegative,
    AtLeast,
    AtMost,
    SameLength,
    NoLonger,
    NoShorter,
    PicksFrom,
}

struct Candidate {
    kind: Kind,
    about: Vec<usize>,
    name: String,
    text: String,
}

#[must_use]
pub fn find_laws(
    program: &Block,
    interpreter: &mut Interpreter,
) -> Vec<(String, Result<Vec<Law>, String>)> {
    let known = World::of(program);
    let taken: HashSet<&str> = known.targets.iter().map(|t| t.name.as_str()).collect();
    let unwritten = unwritten_functions(program);
    let mut all = program.clone();
    let mut found = Vec::new();
    for target in &known.targets {
        if unwritten.iter().any(|(_, name)| *name == target.name) {
            continue;
        }
        let candidates = candidates(target).map(|mut candidates| {
            candidates.retain(|candidate| {
                !taken.contains(candidate.name.as_str())
                    && Parser::parse(&candidate.text).is_ok_and(|law| {
                        let fits = interpreter.run(&law).is_ok();
                        if fits {
                            all.extend(law);
                        }
                        fits
                    })
            });
            candidates
        });
        found.push((target.name.clone(), candidates));
    }
    let world = World::of(&all);
    found
        .into_iter()
        .map(|(name, candidates)| {
            let laws = candidates.and_then(|candidates| world.keep(candidates, interpreter));
            (name, laws)
        })
        .collect()
}

impl World<'_> {
    fn keep(
        &self,
        candidates: Vec<Candidate>,
        interpreter: &mut Interpreter,
    ) -> Result<Vec<Law>, String> {
        let mut held: Vec<(Candidate, usize)> = Vec::new();
        for candidate in candidates {
            let Some(law) = self.targets.iter().find(|t| t.name == candidate.name) else {
                continue;
            };
            let outcome = self.try_calls(law, &SEARCH, interpreter);
            match (candidate.kind, outcome) {
                (Kind::Constant, Outcome::Held(_)) => {
                    return Err("it returned the same value every time".to_string());
                }
                (Kind::Constant, Outcome::Skipped(reason)) => return Err(reason),
                (_, Outcome::Held(calls)) if calls >= FEWEST => held.push((candidate, calls)),
                _ => {}
            }
        }
        let has = |kind: Kind, about: usize| {
            held.iter()
                .any(|(law, _)| law.kind == kind && law.about == [about])
        };
        let follows = |law: &Candidate| {
            let [about] = law.about[..] else {
                return false;
            };
            law.kind != Kind::Same && has(Kind::Same, about)
                || matches!(law.kind, Kind::NoLonger | Kind::NoShorter)
                    && has(Kind::SameLength, about)
                || held.iter().any(|(other, _)| {
                    other.kind == Kind::Commutative
                        && other.about[1] == about
                        && has(law.kind, other.about[0])
                })
        };
        let kept: Vec<bool> = held.iter().map(|(law, _)| !follows(law)).collect();
        Ok(held
            .into_iter()
            .zip(kept)
            .filter(|(_, kept)| *kept)
            .map(|((law, calls), _)| Law {
                name: law.name,
                text: law.text,
                calls,
            })
            .collect())
    }
}

fn candidates(target: &Target) -> Result<Vec<Candidate>, String> {
    let Expr::Function { returns, .. } = target.function else {
        return Ok(Vec::new());
    };
    let returns = match returns {
        None => return Err("its return type is not written".to_string()),
        Some(Type::None) => return Err("it returns nothing".to_string()),
        Some(returns) => returns,
    };
    if target.params.is_empty() {
        return Err("it takes no parameters".to_string());
    }
    let mut types = Vec::new();
    for (param, ty) in target.params.iter().zip(&target.types) {
        let Some(ty) = ty else {
            return Err(format!("parameter '{param}' has no type"));
        };
        types.push(ty);
    }
    let names = target.params;
    let fresh = |wanted: &str| {
        let mut name = wanted.to_string();
        while names.contains(&name) {
            name.push('_');
        }
        name
    };
    let mut writing = Writing {
        target,
        types: &types,
        made: Vec::new(),
    };
    let result = target.with(&[]);

    let others: Vec<String> = names.iter().map(|n| fresh(&format!("other_{n}"))).collect();
    let extra: Vec<(String, &Type)> = others.iter().cloned().zip(types.iter().copied()).collect();
    let instead: Vec<(usize, String)> = others.into_iter().enumerate().collect();
    writing.law(
        Kind::Constant,
        &[],
        "is_constant",
        &extra,
        "",
        &format!("{} == {result}", target.with(&instead)),
    );

    for (i, a) in names.iter().enumerate() {
        for (j, b) in names.iter().enumerate().skip(i + 1) {
            if types[i] != types[j] {
                continue;
            }
            let swapped = target.with(&[(i, b.clone()), (j, a.clone())]);
            writing.law(
                Kind::Commutative,
                &[i, j],
                "is_commutative",
                &[],
                &format!("{a} != {b}"),
                &format!("{swapped} == {result}"),
            );
            if types[i] == returns {
                let c = fresh("c");
                let left = target.with(&[(i, result.clone()), (j, c.clone())]);
                let inner = target.with(&[(i, b.clone()), (j, c.clone())]);
                writing.law(
                    Kind::Associative,
                    &[i, j],
                    "is_associative",
                    &[(c, returns)],
                    "",
                    &format!("{left} == {}", target.with(&[(j, inner)])),
                );
            }
        }
    }
    for (i, x) in names.iter().enumerate() {
        let twice = target.with(&[(i, result.clone())]);
        if types[i] == returns {
            let moved = format!("{result} != {x}");
            writing.law(
                Kind::Same,
                &[i],
                "changes_nothing",
                &[],
                "",
                &format!("{result} == {x}"),
            );
            writing.law(
                Kind::Idempotent,
                &[i],
                "is_idempotent",
                &[],
                &moved,
                &format!("{twice} == {result}"),
            );
            writing.law(
                Kind::UndoesItself,
                &[i],
                "undoes_itself",
                &[],
                &moved,
                &format!("{twice} == {x}"),
            );
        }
        let numbers = Type::List(Box::new(Type::Number));
        if *returns == Type::Number && (*types[i] == Type::Number || *types[i] == numbers) {
            let k = fresh("k");
            let scaled = if *types[i] == Type::Number {
                format!("{k} * {x}")
            } else {
                format!("{x}.map(fn(item: number) -> number {{ return {k} * item }})")
            };
            writing.law(
                Kind::Linear,
                &[i],
                "is_linear",
                &[(k.clone(), &Type::Number)],
                &format!("{k} != 1"),
                &format!("{} == {k} * {result}", target.with(&[(i, scaled)])),
            );
        }
        if let Type::List(item) = types[i] {
            let reversed = target.with(&[(i, format!("{x}.reversed()"))]);
            writing.law(
                Kind::IgnoresOrder,
                &[i],
                "ignores_order",
                &[],
                &format!("{x}.reversed() != {x}"),
                &format!("{reversed} == {result}"),
            );
            if **item == *returns {
                writing.law(
                    Kind::PicksFrom,
                    &[i],
                    "picks_an_item",
                    &[],
                    "",
                    &format!("{x}.contains({result})"),
                );
            } else if matches!(returns, Type::Optional(inner) if inner == item) {
                writing.law(
                    Kind::PicksFrom,
                    &[i],
                    "picks_an_item",
                    &[],
                    "",
                    &format!("{result} == none || {x}.contains({result} ?? {x}[0])"),
                );
            }
        }
        if *returns == Type::Number && *types[i] == Type::Number {
            writing.law(
                Kind::AtLeast,
                &[i],
                "is_at_least",
                &[],
                "",
                &format!("{result} >= {x}"),
            );
            writing.law(
                Kind::AtMost,
                &[i],
                "is_at_most",
                &[],
                "",
                &format!("{result} <= {x}"),
            );
        }
        let long = |ty: &Type| matches!(ty, Type::Str | Type::List(_));
        if long(returns) && long(types[i]) {
            for (kind, name, op) in [
                (Kind::SameLength, "keeps_length", "=="),
                (Kind::NoLonger, "is_no_longer", "<="),
                (Kind::NoShorter, "is_no_shorter", ">="),
            ] {
                writing.law(
                    kind,
                    &[i],
                    name,
                    &[],
                    "",
                    &format!("{result}.len() {op} {x}.len()"),
                );
            }
        }
    }
    if *returns == Type::Number {
        writing.law(
            Kind::NotNegative,
            &[],
            "is_not_negative",
            &[],
            "",
            &format!("{result} >= 0"),
        );
    }
    Ok(writing.made)
}

impl Target<'_> {
    fn with(&self, instead: &[(usize, String)]) -> String {
        let args: Vec<&str> = self
            .params
            .iter()
            .enumerate()
            .map(|(at, param)| {
                instead
                    .iter()
                    .find(|(index, _)| *index == at)
                    .map_or(param.as_str(), |(_, text)| text)
            })
            .collect();
        match self.owner {
            Some(owner) if self.has_self() => format!(
                "{}.{}({})",
                args[0],
                &self.name[owner.len() + 1..],
                args[1..].join(", ")
            ),
            _ => format!("{}({})", self.name, args.join(", ")),
        }
    }
}

struct Writing<'a> {
    target: &'a Target<'a>,
    types: &'a [&'a Type],
    made: Vec<Candidate>,
}

impl Writing<'_> {
    fn law(
        &mut self,
        kind: Kind,
        about: &[usize],
        says: &str,
        extra: &[(String, &Type)],
        counts: &str,
        claim: &str,
    ) {
        let Target { params, .. } = self.target;
        let mut name = format!(
            "{}_{says}",
            self.target.name.replace('.', "_").to_lowercase()
        );
        if about.len() < params.len() && !about.is_empty() {
            let about: Vec<&str> = about.iter().map(|at| params[*at].as_str()).collect();
            name = format!("{name}_in_{}", about.join("_and_"));
        }
        let generic = match self.target.type_params {
            [] => String::new(),
            names => format!("<{}>", names.join(", ")),
        };
        let given: Vec<String> = params
            .iter()
            .zip(self.types)
            .map(|(param, ty)| format!("{param}: {ty}"))
            .chain(extra.iter().map(|(name, ty)| format!("{name}: {ty}")))
            .collect();
        let mut text = format!("fn {name}{generic}({}) -> bool\n", given.join(", "));
        for clause in requirements(self.target.body) {
            if let Some((_, needed)) = clause.split_once(" requires ") {
                text.push_str(&format!("    requires {needed}\n"));
            }
        }
        if !counts.is_empty() {
            text.push_str(&format!("    requires {counts}\n"));
        }
        text.push_str(&format!("    ensures result\n{{\n    return {claim}\n}}"));
        self.made.push(Candidate {
            kind,
            about: about.to_vec(),
            name,
            text,
        });
    }
}
