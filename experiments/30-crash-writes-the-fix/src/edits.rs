use std::collections::BTreeSet;
use std::sync::Arc;

use khipu::parser::{ArmBody, Block, Expr, Op, Parser, Stmt, Type};

pub const KINDS: [&str; 11] = [
    "operator",
    "constant",
    "variable",
    "swap",
    "method",
    "part",
    "one more or less",
    "another call",
    "condition",
    "statement",
    "guard",
];
const OPERATOR: usize = 0;
const CONSTANT: usize = 1;
const VARIABLE: usize = 2;
const SWAP: usize = 3;
const METHOD: usize = 4;
const PART: usize = 5;
const MORE: usize = 6;
const CALL: usize = 7;
const CONDITION: usize = 8;
const STATEMENT: usize = 9;
const GUARD: usize = 10;

pub struct Library {
    methods: BTreeSet<(usize, String)>,
    math: BTreeSet<(usize, String)>,
}

impl Library {
    pub fn read() -> Library {
        let tokens = khipu::lexer::lex_prelude(khipu::stdlib::PRELUDE).unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut library = Library {
            methods: BTreeSet::new(),
            math: BTreeSet::new(),
        };
        for (_, stmt) in &program {
            match stmt {
                Stmt::Let(name, _, Expr::Function { params, .. }) => {
                    if let Some((_, method)) = name.split_once('#')
                        && !method.is_empty()
                    {
                        library
                            .methods
                            .insert((params.len() - 1, method.to_string()));
                    }
                }
                Stmt::Struct(decl) if decl.name == "Math" => {
                    for (name, function) in &decl.methods {
                        if let Expr::Function { params, .. } = function
                            && !name.starts_with("random")
                        {
                            library.math.insert((params.len(), name.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
        library
    }
}

fn boxed(e: &Expr) -> Box<Expr> {
    Box::new(e.clone())
}

fn number(n: f64) -> Expr {
    if n < 0.0 {
        Expr::Negate(Box::new(Expr::Number(-n)))
    } else {
        Expr::Number(n + 0.0)
    }
}

fn literal(e: &Expr) -> Option<f64> {
    match e {
        Expr::Number(n) => Some(*n),
        Expr::Negate(inner) => match **inner {
            Expr::Number(n) => Some(-n),
            _ => None,
        },
        _ => None,
    }
}

fn is_module(e: &Expr, scope: &[String]) -> bool {
    matches!(e, Expr::Variable(name) if !scope.contains(name))
}

fn others(op: Op) -> Vec<Op> {
    use Op::{
        Add, And, Div, Equal, Greater, GreaterEqual, Less, LessEqual, Mul, NotEqual, Or, Rem, Sub,
    };
    let family: &[Op] = match op {
        Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual => {
            &[Less, LessEqual, Greater, GreaterEqual, Equal, NotEqual]
        }
        Add | Sub | Mul | Div | Rem => &[Add, Sub, Mul, Div, Rem],
        And | Or => &[And, Or],
        Op::Coalesce => &[],
    };
    family
        .iter()
        .copied()
        .filter(|other| std::mem::discriminant(other) != std::mem::discriminant(&op))
        .collect()
}

fn kids<'e>(e: &'e mut Expr, scope: &[String]) -> Vec<&'e mut Expr> {
    match e {
        Expr::Binary(a, _, b) | Expr::Index(a, b) => vec![a, b],
        Expr::Negate(a)
        | Expr::Not(a)
        | Expr::Field(a, ..)
        | Expr::OptionalField(a, ..)
        | Expr::Line(_, a) => vec![a],
        Expr::List(items) | Expr::Template(items) => items.iter_mut().collect(),
        Expr::Record(fields) => fields.iter_mut().map(|(_, value)| value).collect(),
        Expr::Call(callee, args) => {
            let mut found: Vec<&mut Expr> = Vec::new();
            if matches!(&**callee, Expr::Variable(name) if scope.contains(name)) {
                found.push(callee);
            } else if let Expr::Field(a, ..) | Expr::OptionalField(a, ..) = &mut **callee {
                found.push(a);
            }
            found.extend(args.iter_mut());
            found
        }
        Expr::Match(value, arms) => {
            let mut found: Vec<&mut Expr> = vec![value];
            for arm in arms {
                if let ArmBody::Expr(value) = &mut arm.body {
                    found.push(value);
                }
            }
            found
        }
        _ => Vec::new(),
    }
}

fn parts(e: &Expr, scope: &[String]) -> Vec<Expr> {
    match e {
        Expr::Call(callee, args) => {
            let mut found = Vec::new();
            if let Expr::Field(a, ..) | Expr::OptionalField(a, ..) = &**callee {
                found.push((**a).clone());
            }
            found.extend(args.iter().cloned());
            found
        }
        Expr::Line(..) | Expr::Match(..) => Vec::new(),
        e => kids(&mut e.clone(), scope)
            .into_iter()
            .map(|kid| kid.clone())
            .collect(),
    }
    .into_iter()
    .filter(|part| !is_module(part, scope))
    .collect()
}

fn exprs(e: &Expr, scope: &[String], library: &Library, out: &mut Vec<(usize, Expr)>) {
    if is_module(e, scope) {
        return;
    }
    if let Expr::Line(line, inner) = e {
        let mut found = Vec::new();
        exprs(inner, scope, library, &mut found);
        out.extend(
            found
                .into_iter()
                .map(|(kind, e)| (kind, Expr::Line(*line, Box::new(e)))),
        );
        return;
    }
    if let Expr::Function { params, body, .. } = e {
        let mut inner = scope.to_vec();
        inner.extend(params.iter().cloned());
        let mut found = Vec::new();
        blocks(body, &inner, library, &mut found);
        for (kind, block) in found {
            let mut changed = e.clone();
            if let Expr::Function { body, .. } = &mut changed {
                *body = Arc::new(block);
            }
            out.push((kind, changed));
        }
        return;
    }
    let value = literal(e);
    if let Expr::Binary(a, op, b) = e {
        for other in others(*op) {
            out.push((OPERATOR, Expr::Binary(a.clone(), other, b.clone())));
        }
        out.push((SWAP, Expr::Binary(b.clone(), *op, a.clone())));
    }
    if let Some(n) = value {
        out.push((CONSTANT, number(n + 1.0)));
        out.push((CONSTANT, number(n - 1.0)));
        if n != 0.0 {
            out.push((CONSTANT, number(-n)));
        }
    }
    if let Expr::Bool(b) = e {
        out.push((CONSTANT, Expr::Bool(!b)));
    }
    if let Expr::Variable(name) = e {
        for other in scope.iter().filter(|other| *other != name) {
            out.push((VARIABLE, Expr::Variable(other.clone())));
        }
    }
    if let Expr::Call(callee, args) = e {
        for first in 0..args.len() {
            for second in first + 1..args.len() {
                let mut args = args.clone();
                args.swap(first, second);
                out.push((SWAP, Expr::Call(callee.clone(), args)));
            }
        }
        if let Expr::Field(target, name, at) = &**callee {
            let module = is_module(target, scope);
            if !module {
                for index in 0..args.len() {
                    let mut args = args.clone();
                    let target = std::mem::replace(&mut args[index], (**target).clone());
                    let callee = Expr::Field(Box::new(target), name.clone(), *at);
                    out.push((SWAP, Expr::Call(Box::new(callee), args)));
                }
            }
            let names = if !module {
                Some(&library.methods)
            } else if matches!(&**target, Expr::Variable(name) if name == "Math") {
                Some(&library.math)
            } else {
                None
            };
            for (count, other) in names.into_iter().flatten() {
                if *count == args.len() && other != name {
                    let callee = Expr::Field(target.clone(), other.clone(), *at);
                    out.push((METHOD, Expr::Call(Box::new(callee), args.clone())));
                }
            }
        }
    }
    if value.is_none() {
        out.extend(parts(e, scope).into_iter().map(|part| (PART, part)));
        let one = || Box::new(Expr::Number(1.0));
        out.push((MORE, Expr::Binary(boxed(e), Op::Add, one())));
        out.push((MORE, Expr::Binary(boxed(e), Op::Sub, one())));
        out.push((MORE, Expr::Negate(boxed(e))));
        out.push((MORE, Expr::Not(boxed(e))));
    }
    for (count, method) in &library.methods {
        if *count == 0 {
            let callee = Expr::Field(boxed(e), method.clone(), 0);
            out.push((CALL, Expr::Call(Box::new(callee), Vec::new())));
        }
    }
    if value.is_some() {
        return;
    }
    let count = kids(&mut e.clone(), scope).len();
    for index in 0..count {
        let mut whole = e.clone();
        let mut found = Vec::new();
        let kid = kids(&mut whole, scope)[index].clone();
        if matches!(e, Expr::Template(_)) && matches!(kid, Expr::Str(_)) {
            continue;
        }
        exprs(&kid, scope, library, &mut found);
        for (kind, changed) in found {
            let mut whole = e.clone();
            *kids(&mut whole, scope)[index] = changed;
            out.push((kind, whole));
        }
    }
}

fn values(stmt: &mut Stmt) -> Vec<&mut Expr> {
    match stmt {
        Stmt::Let(_, _, value) | Stmt::Assign(_, value) | Stmt::Expr(value) => vec![value],
        Stmt::SetIndex(a, b, c) => vec![a, b, c],
        Stmt::If(value, ..) | Stmt::While(value, _) | Stmt::For(_, value, _) => vec![value],
        Stmt::Return(Some(value)) => vec![value],
        _ => Vec::new(),
    }
}

fn bodies(stmt: &mut Stmt) -> Vec<&mut Block> {
    match stmt {
        Stmt::If(_, then, otherwise) => std::iter::once(then).chain(otherwise).collect(),
        Stmt::While(_, body) | Stmt::For(_, _, body) => vec![body],
        _ => Vec::new(),
    }
}

pub fn blocks(block: &Block, scope: &[String], library: &Library, out: &mut Vec<(usize, Block)>) {
    let mut scope = scope.to_vec();
    for (at, (line, stmt)) in block.iter().enumerate() {
        let with = |changed: Vec<Stmt>| {
            let mut whole = block.clone();
            whole.splice(at..=at, changed.into_iter().map(|stmt| (*line, stmt)));
            whole
        };
        let plain = |body: &Block| with(body.iter().map(|(_, stmt)| stmt.clone()).collect());
        if let Stmt::If(condition, ..) | Stmt::While(condition, _) = stmt {
            let mut negated = stmt.clone();
            *values(&mut negated)[0] = Expr::Not(boxed(condition));
            out.push((CONDITION, with(vec![negated])));
        }
        if let Stmt::If(_, then, otherwise) = stmt {
            out.push((CONDITION, plain(then)));
            if let Some(otherwise) = otherwise {
                out.push((CONDITION, plain(otherwise)));
            }
        }
        out.push((STATEMENT, with(Vec::new())));
        if at + 1 < block.len() {
            let mut whole = block.clone();
            whole.swap(at, at + 1);
            out.push((STATEMENT, whole));
        }
        for index in 0..values(&mut stmt.clone()).len() {
            let value = values(&mut stmt.clone())[index].clone();
            let mut found = Vec::new();
            exprs(&value, &scope, library, &mut found);
            for (kind, value) in found {
                let mut changed = stmt.clone();
                *values(&mut changed)[index] = value;
                out.push((kind, with(vec![changed])));
            }
        }
        let mut inner = scope.clone();
        if let Stmt::For(name, ..) = stmt {
            inner.push(name.clone());
        }
        for index in 0..bodies(&mut stmt.clone()).len() {
            let body = bodies(&mut stmt.clone())[index].clone();
            let mut found = Vec::new();
            blocks(&body, &inner, library, &mut found);
            for (kind, body) in found {
                let mut changed = stmt.clone();
                *bodies(&mut changed)[index] = body;
                out.push((kind, with(vec![changed])));
            }
        }
        if let Stmt::Let(name, ..) = stmt
            && !scope.contains(name)
        {
            scope.push(name.clone());
        }
    }
}

fn conditions(params: &[(String, Type)]) -> Vec<Expr> {
    let variable = |name: &String| Box::new(Expr::Variable(name.clone()));
    let mut found = Vec::new();
    for (at, (name, ty)) in params.iter().enumerate() {
        match ty {
            Type::Number => {
                for op in [Op::Less, Op::LessEqual, Op::Equal, Op::Greater] {
                    let zero = Box::new(Expr::Number(0.0));
                    found.push(Expr::Binary(variable(name), op, zero));
                }
                for (other, ty) in &params[at + 1..] {
                    if *ty == Type::Number {
                        for op in [Op::Less, Op::Greater, Op::Equal] {
                            found.push(Expr::Binary(variable(name), op, variable(other)));
                        }
                    }
                }
            }
            Type::Str | Type::List(_) => {
                let callee = Expr::Field(variable(name), "is_empty".to_string(), 0);
                found.push(Expr::Call(Box::new(callee), Vec::new()));
            }
            Type::Bool => {
                found.push(*variable(name));
                found.push(Expr::Not(variable(name)));
            }
            Type::Optional(_) => {
                found.push(Expr::Binary(
                    variable(name),
                    Op::Equal,
                    Box::new(Expr::None),
                ));
            }
            _ => {}
        }
    }
    found
}

pub fn every(body: &Block, params: &[(String, Type)], library: &Library) -> Vec<(usize, Block)> {
    let names: Vec<String> = params.iter().map(|(name, _)| name.clone()).collect();
    let mut out = Vec::new();
    blocks(body, &names, library, &mut out);
    let mut results: Vec<Expr> = names.into_iter().map(Expr::Variable).collect();
    results.extend([
        number(0.0),
        number(1.0),
        number(-1.0),
        Expr::Str(String::new()),
        Expr::List(Vec::new()),
        Expr::None,
        Expr::Bool(true),
        Expr::Bool(false),
    ]);
    for condition in conditions(params) {
        for result in &results {
            let then = vec![(0, Stmt::Return(Some(result.clone())))];
            let mut whole = body.clone();
            whole.insert(0, (0, Stmt::If(condition.clone(), then, None)));
            out.push((GUARD, whole));
        }
    }
    out.sort_by_key(|(kind, _)| *kind);
    out
}
