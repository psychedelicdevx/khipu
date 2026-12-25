use std::collections::HashMap;

use super::cases::{Cases, Number, Space};
use super::{Checker, always_returns, comparable, is_hole, joined, strip};
use crate::error::Error;
use crate::parser::{Arm, ArmBody, Block, Expr, Name, Pattern, PatternField, Stmt, Type};

const ALWAYS: &str =
    "this pattern takes every value, so there is nothing to test, use a plain 'let'";

impl Checker {
    pub(super) fn match_expr(
        &mut self,
        scrutinee: &Expr,
        arms: &[Arm],
        wanted: Option<&Type>,
    ) -> Result<Type, Error> {
        let subject = self.expression(scrutinee)?;
        let start_line = self.line;
        let mut result: Option<Type> = None;
        let mut left = subject.clone();
        let mut above: Vec<Space> = Vec::new();
        let mut steps = 0;

        for arm in arms {
            self.line = arm.line;
            let mut scope = HashMap::new();
            let space = self.pattern(&arm.pattern, &left, &subject, true, &mut scope)?;
            let mut cases = Cases::new(&self.enums, &self.structs, &mut steps);
            if matches!(&arm.pattern, Pattern::Bind(name) if name == "else#")
                && cases.missing(&above, &subject).is_empty()
                && !cases.too_many()
            {
                return self.fail(ALWAYS);
            }
            if !cases.reachable(&above, &space) {
                return self.fail(
                    "this arm can never be reached, the arms above it take every value it matches",
                );
            }
            self.enter(scope);
            if let Some(guard) = &arm.guard {
                self.condition(guard, "if")?;
            } else {
                if let (Type::Optional(inner), true) = (&left, space.takes_none()) {
                    left = (**inner).clone();
                }
                above.push(space);
            }
            self.wanted = wanted.cloned().or_else(|| result.clone());
            let arm_type = match &arm.body {
                ArmBody::Expr(expr) => self.expression(expr),
                ArmBody::Block(block) => self.block(block).map(|()| Type::None),
            };
            self.scopes.pop();
            let arm_type = arm_type?;
            let gives_nothing = match &arm.body {
                ArmBody::Expr(expr) => is_hole(expr),
                ArmBody::Block(block) => leaves(block),
            };
            if gives_nothing {
                continue;
            }
            result = Some(match result {
                None => arm_type,
                Some(seen) => joined(seen, arm_type),
            });
        }

        self.line = start_line;
        self.covers(&above, &subject, &mut steps)?;
        Ok(match result {
            None if !arms.is_empty() => Type::Any,
            result => result.unwrap_or(Type::None),
        })
    }

    fn covers(&self, arms: &[Space], subject: &Type, steps: &mut usize) -> Result<(), Error> {
        if matches!(subject, Type::Any | Type::Param(_)) || arms.contains(&Space::All) {
            return Ok(());
        }
        let mut cases = Cases::new(&self.enums, &self.structs, steps);
        let missing = cases.missing(arms, subject);
        if cases.too_many() {
            return self.fail(format!(
                "match on {subject} needs a '_' arm for the rest, its patterns have too many cases to check one by one"
            ));
        }
        if missing.is_empty() {
            return Ok(());
        }
        if *subject == Type::Bool {
            return self.fail("match on bool needs both true and false, or a '_' arm");
        }
        if missing.iter().any(|case| case == "_") {
            return self.fail(format!(
                "match on {subject} needs a '_' arm for the other values"
            ));
        }
        self.fail(format!(
            "match on {subject} is missing {}",
            missing.join(", ")
        ))
    }

    fn pattern(
        &mut self,
        pattern: &Pattern,
        left: &Type,
        ty: &Type,
        whole: bool,
        names: &mut HashMap<String, Type>,
    ) -> Result<Space, Error> {
        let place = if whole {
            "this match is on"
        } else {
            "the value here is"
        };
        Ok(match pattern {
            Pattern::Wildcard => Space::All,
            Pattern::Bind(name) => {
                names.insert(name.clone(), left.clone());
                Space::All
            }
            Pattern::Literal(literal) => {
                let literal_type = self.expression(literal)?;
                if !comparable(ty, &literal_type) {
                    return self.fail(format!("{place} {ty}, but the pattern is a {literal_type}"));
                }
                match literal {
                    Expr::Bool(value) => Space::Bool(*value),
                    Expr::Number(n) => Space::Range(Number(*n), Number(*n), true),
                    Expr::Str(text) => Space::Text(text.clone()),
                    _ => Space::None,
                }
            }
            Pattern::Range(from, to, closed) => {
                if !comparable(ty, &Type::Number) {
                    return self.fail(format!(
                        "{place} {ty}, but the pattern is a range of numbers"
                    ));
                }
                Space::Range(Number(*from), Number(*to), *closed)
            }
            Pattern::Fields(name, fields) => {
                let owner = self.fields_owner(strip(ty), name.as_deref(), place)?;
                self.fields(owner, name.as_deref(), fields, names)?
            }
            Pattern::List { first, rest, last } => {
                let item = match strip(ty) {
                    Type::List(item) => (**item).clone(),
                    Type::Any | Type::Param(_) => Type::Any,
                    other => {
                        return self.fail(format!("{place} {other}, but the pattern is a list"));
                    }
                };
                let mut inside = |parts: &[Pattern]| {
                    parts
                        .iter()
                        .map(|part| self.pattern(part, &item, &item, false, names))
                        .collect::<Result<Vec<_>, _>>()
                };
                let (first, last) = (inside(first)?, inside(last)?);
                if let Some(Pattern::Bind(name)) = rest.as_deref() {
                    names.insert(name.clone(), Type::List(Box::new(item)));
                }
                Space::List(first, rest.is_some(), last)
            }
            Pattern::Or(sides)
                if sides.len() == 1
                    && !matches!(
                        ty,
                        Type::Any | Type::Param(_) | Type::None | Type::Optional(_)
                    ) =>
            {
                return self.fail(ALWAYS);
            }
            Pattern::Or(sides) => {
                let mut found: HashMap<String, Type> = HashMap::new();
                let mut spaces = Vec::new();
                for side in sides {
                    let mut own = HashMap::new();
                    spaces.push(self.pattern(side, left, ty, whole, &mut own)?);
                    for (name, ty) in own {
                        let same = found.get(&name).is_none_or(|known| *known == ty);
                        found.insert(name, if same { ty } else { Type::Any });
                    }
                }
                names.extend(found);
                Space::any_of(spaces)
            }
            Pattern::Variant {
                enum_name,
                variant,
                inner,
                at,
            } => {
                let ty = strip(ty);
                self.owned(*at, ty);
                let owner = self.variant_owner(ty, enum_name.as_deref(), variant, place)?;
                let payload = match &owner {
                    Some(owner) => {
                        let args = match ty {
                            Type::Enum(_, args) => &args[..],
                            _ => &[],
                        };
                        let params = self.enums.get(owner).map_or(&[][..], |info| &info.params);
                        let payload = self.variant(owner, variant)?;
                        payload.iter().map(|ty| ty.filled(params, args)).collect()
                    }
                    None => vec![Type::Any; inner.len()],
                };
                if let Some(owner) = &owner
                    && payload.len() != inner.len()
                {
                    return self.fail(crate::shape::holds(
                        &owner.to_string(),
                        variant,
                        payload.len(),
                        inner.len(),
                    ));
                }
                let mut spaces = Vec::new();
                for (part, ty) in inner.iter().zip(&payload) {
                    spaces.push(self.pattern(part, ty, ty, false, names)?);
                }
                Space::Variant(owner, variant.clone(), spaces)
            }
        })
    }

    fn fields_owner(&self, ty: &Type, name: Option<&str>, place: &str) -> Result<Type, Error> {
        let named = match name {
            Some(name) => match self.variable(name)? {
                Type::StructDef(found) => Some(found),
                Type::Any => None,
                _ => return self.fail(format!("'{name}' is not a struct, so it has no fields")),
            },
            None => None,
        };
        match (ty, name) {
            (Type::Struct(..), None) => Ok(ty.clone()),
            (Type::Struct(owner, _), Some(_))
                if named.as_ref().is_none_or(|found| found == owner) =>
            {
                Ok(ty.clone())
            }
            (Type::Any | Type::Param(_), _) => {
                Ok(named.map_or(Type::Any, |named| Type::Struct(named, Vec::new())))
            }
            (Type::Record, None) => Ok(Type::Any),
            (_, None) => self.fail(format!("{place} {ty}, but the pattern is a record")),
            (_, Some(name)) => {
                let apart = named.map_or(String::new(), |named| {
                    let ty = match ty {
                        Type::Struct(owner, _) => &Type::StructDef(owner.clone()),
                        other => other,
                    };
                    self.apart(&Type::StructDef(named), ty)
                });
                self.fail(format!("{place} {ty}, but the pattern is {name}{apart}"))
            }
        }
    }

    fn fields(
        &mut self,
        ty: Type,
        name: Option<&str>,
        fields: &[PatternField],
        names: &mut HashMap<String, Type>,
    ) -> Result<Space, Error> {
        let mut found = Vec::new();
        for field in fields {
            self.owned(field.at, &ty);
            let field_type = self.field(&ty, &field.name)?;
            let space = self.pattern(&field.pattern, &field_type, &field_type, false, names)?;
            found.push((field.name.clone(), space));
        }
        if let Type::Struct(owner, _) = ty {
            let known = self
                .structs
                .get(&owner)
                .map_or(&[][..], |info| &info.fields);
            let mut found: HashMap<String, Space> = found.into_iter().collect();
            let spaces = known
                .iter()
                .map(|(field, _)| found.remove(field).unwrap_or(Space::All))
                .collect();
            return Ok(Space::Variant(Some(owner), String::new(), spaces));
        }
        if let Some(name) = name {
            found.push((format!("{name}#"), Space::All));
        }
        let given = |(field, space)| (field, Space::Variant(None, "#".to_string(), vec![space]));
        Ok(Space::Record(found.into_iter().map(given).collect()))
    }

    fn variant_owner(
        &self,
        ty: &Type,
        enum_name: Option<&str>,
        variant: &str,
        place: &str,
    ) -> Result<Option<Name>, Error> {
        let named = enum_name.and_then(|name| self.pattern_enum(name));
        match (ty, enum_name) {
            (Type::Enum(owner, _), Some(text))
                if named
                    .as_ref()
                    .map_or(*owner.text != *text, |named| named != owner) =>
            {
                let apart = named.map_or(String::new(), |named| {
                    self.apart(&Type::EnumDef(named), &Type::EnumDef(owner.clone()))
                });
                self.fail(format!(
                    "{place} {owner}, but the pattern is {text}.{variant}{apart}"
                ))
            }
            (Type::Enum(owner, _), _) => Ok(Some(owner.clone())),
            (Type::Any | Type::Param(_), _) => Ok(named),
            (other, _) => self.fail(format!(
                "{place} {other}, which has no variants like {variant}"
            )),
        }
    }

    fn pattern_enum(&self, name: &str) -> Option<Name> {
        match (self.named(name), self.variable(name)) {
            (Some(Type::EnumDef(found) | Type::StructDef(found)), _) => Some(found),
            (_, Ok(Type::Any)) => None,
            _ => Some(Name::from(name)),
        }
    }
}

fn leaves(block: &Block) -> bool {
    always_returns(block)
        || match block.last() {
            Some((_, Stmt::Break | Stmt::Continue)) => true,
            Some((_, Stmt::If(_, then, Some(otherwise)))) => leaves(then) && leaves(otherwise),
            Some((_, Stmt::Expr(Expr::Match(_, arms)))) => arms
                .iter()
                .all(|arm| matches!(&arm.body, ArmBody::Block(block) if leaves(block))),
            _ => false,
        }
}
