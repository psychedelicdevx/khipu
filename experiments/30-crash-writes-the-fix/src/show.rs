use khipu::parser::{ArmBody, Block, Expr, Op, Pattern, Stmt, Type};
use khipu::value::{symbol, write_number};

fn binding(op: Op) -> u8 {
    match op {
        Op::Coalesce => 1,
        Op::Or => 2,
        Op::And => 3,
        Op::Equal | Op::NotEqual => 4,
        Op::Less | Op::LessEqual | Op::Greater | Op::GreaterEqual => 5,
        Op::Add | Op::Sub => 6,
        Op::Mul | Op::Div | Op::Rem => 7,
    }
}

fn level(e: &Expr) -> u8 {
    match e {
        Expr::Binary(_, op, _) => binding(*op),
        Expr::Negate(_) | Expr::Not(_) => 8,
        Expr::Line(_, inner) => level(inner),
        _ => 9,
    }
}

fn within(e: &Expr, least: u8, depth: usize) -> String {
    let text = expr(e, depth);
    if level(e) < least {
        format!("({text})")
    } else {
        text
    }
}

fn target(e: &Expr, depth: usize) -> String {
    match e {
        Expr::Number(_) | Expr::Function { .. } | Expr::Match(..) => {
            format!("({})", expr(e, depth))
        }
        _ => within(e, 9, depth),
    }
}

fn list(items: &[Expr], depth: usize) -> String {
    let items: Vec<String> = items.iter().map(|item| expr(item, depth)).collect();
    items.join(", ")
}

fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
        .replace("${", "\\${")
}

pub fn params(names: &[String], types: &[Option<Type>]) -> String {
    let params: Vec<String> = names
        .iter()
        .zip(types)
        .map(|(name, ty)| match ty {
            Some(ty) => format!("{name}: {ty}"),
            None => name.clone(),
        })
        .collect();
    params.join(", ")
}

pub fn expr(e: &Expr, depth: usize) -> String {
    match e {
        Expr::Number(n) => {
            let mut out = String::new();
            let _ = write_number(&mut out, *n);
            out
        }
        Expr::Bool(b) => b.to_string(),
        Expr::Str(text) => format!("\"{}\"", escaped(text)),
        Expr::None => "none".to_string(),
        Expr::Variable(name) => name.clone(),
        Expr::Line(_, inner) => expr(inner, depth),
        Expr::List(items) => format!("[{}]", list(items, depth)),
        Expr::Index(a, b) => format!("{}[{}]", target(a, depth), expr(b, depth)),
        Expr::Field(a, name, _) => format!("{}.{name}", target(a, depth)),
        Expr::OptionalField(a, name, _) => format!("{}?.{name}", target(a, depth)),
        Expr::Negate(inner) => format!("-{}", within(inner, 9, depth)),
        Expr::Not(inner) => format!("!{}", within(inner, 9, depth)),
        Expr::Binary(a, op, b) => {
            let own = binding(*op);
            let (left, right) = (within(a, own, depth), within(b, own + 1, depth));
            format!("{left} {} {right}", symbol(*op))
        }
        Expr::Call(callee, args) => format!("{}({})", target(callee, depth), list(args, depth)),
        Expr::Record(fields) => {
            let fields: Vec<String> = fields
                .iter()
                .map(|(name, value)| format!("{name}: {}", expr(value, depth)))
                .collect();
            format!("{{ {} }}", fields.join(", "))
        }
        Expr::Template(parts) => {
            let parts: Vec<String> = parts
                .iter()
                .map(|part| match part {
                    Expr::Str(text) => escaped(text),
                    part => format!("${{{}}}", expr(part, depth)),
                })
                .collect();
            format!("\"{}\"", parts.concat())
        }
        Expr::Function {
            params: names,
            param_types,
            returns,
            body,
            ..
        } => {
            let returns = returns
                .as_ref()
                .map_or(String::new(), |ty| format!(" -> {ty}"));
            let head = format!("fn({}){returns}", params(names, param_types));
            match body.as_slice() {
                [(_, only @ Stmt::Return(_))] => format!("{head} {{ {} }}", stmt(only, depth)),
                _ => format!("{head} {}", block(body, depth)),
            }
        }
        Expr::Match(value, arms) => {
            let pad = "    ".repeat(depth + 1);
            let arms: Vec<String> = arms
                .iter()
                .map(|arm| {
                    let body = match &arm.body {
                        ArmBody::Expr(value) => format!("{},", expr(value, depth + 1)),
                        ArmBody::Block(body) => block(body, depth + 1),
                    };
                    format!("{pad}{} => {body}\n", pattern(&arm.pattern))
                })
                .collect();
            let end = "    ".repeat(depth);
            format!("match {} {{\n{}{end}}}", expr(value, depth), arms.concat())
        }
        Expr::Hole(..) | Expr::StructLit(..) => panic!("not in these files: {e:?}"),
    }
}

fn pattern(pattern: &Pattern) -> String {
    match pattern {
        Pattern::Wildcard => "_".to_string(),
        Pattern::Bind(name) => name.clone(),
        Pattern::Literal(value) => expr(value, 0),
        Pattern::Variant { .. } => panic!("not in these files: {pattern:?}"),
    }
}

pub fn block(body: &Block, depth: usize) -> String {
    let pad = "    ".repeat(depth + 1);
    let lines: Vec<String> = body
        .iter()
        .map(|(_, line)| format!("{pad}{}\n", stmt(line, depth + 1)))
        .collect();
    format!("{{\n{}{}}}", lines.concat(), "    ".repeat(depth))
}

fn stmt(s: &Stmt, depth: usize) -> String {
    match s {
        Stmt::Let(name, None, value) => format!("let {name} = {}", expr(value, depth)),
        Stmt::Let(name, Some(ty), value) => format!("let {name}: {ty} = {}", expr(value, depth)),
        Stmt::Assign(name, value) => format!("{name} = {}", expr(value, depth)),
        Stmt::SetIndex(a, b, c) => format!(
            "{}[{}] = {}",
            target(a, depth),
            expr(b, depth),
            expr(c, depth)
        ),
        Stmt::If(condition, then, otherwise) => {
            let head = format!("if {} {}", expr(condition, depth), block(then, depth));
            match otherwise.as_deref() {
                None => head,
                Some([(_, only @ Stmt::If(..))]) => format!("{head} else {}", stmt(only, depth)),
                Some(_) => format!("{head} else {}", block(otherwise.as_ref().unwrap(), depth)),
            }
        }
        Stmt::While(condition, body) => {
            format!("while {} {}", expr(condition, depth), block(body, depth))
        }
        Stmt::For(name, items, body) => {
            format!(
                "for {name} in {} {}",
                expr(items, depth),
                block(body, depth)
            )
        }
        Stmt::Break => "break".to_string(),
        Stmt::Continue => "continue".to_string(),
        Stmt::Return(None) => "return".to_string(),
        Stmt::Return(Some(value)) => format!("return {}", expr(value, depth)),
        Stmt::Expr(value) => expr(value, depth),
        other => panic!("not in these files: {other:?}"),
    }
}
