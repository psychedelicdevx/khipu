use super::{Arith, Ast, Cmp, Expr, Kind, Lowered, Lowering, Stmt, unsupported};
use crate::ranges::EACH;

pub(super) fn walked(items: &Ast) -> Option<&String> {
    match items {
        Ast::Variable(list) => Some(list),
        Ast::Call(callee, args) => match (&**callee, &args[..]) {
            (Ast::Variable(callee), [Ast::Variable(list)]) if callee == EACH => Some(list),
            _ => None,
        },
        _ => None,
    }
}

fn literal(step: &Ast) -> Option<f64> {
    match step {
        Ast::Number(n) => Some(*n),
        Ast::Negate(inner) => literal(inner).map(|n| -n),
        _ => None,
    }
}

pub(super) fn arith(op: Arith, left: Expr, right: Expr) -> Expr {
    Expr::Arith(op, Box::new(left), Box::new(right))
}

impl Lowering<'_> {
    pub(super) fn turn_count(&mut self, name: &str, args: &[Ast]) -> Lowered<Vec<Stmt>> {
        let [start, end, Ast::Bool(counts), step] = args else {
            return unsupported("a range that is not written out");
        };
        let Some(step) = literal(step).filter(|n| n.fract() == 0.0 && *n != 0.0) else {
            return unsupported("a range that goes by something other than a whole number");
        };
        let start = self.operand(start, Kind::Num, "a range bound that is not a number")?;
        let end = self.operand(end, Kind::Num, "a range bound that is not a number")?;
        let (Expr::Local(from), Expr::Local(to)) = (&start, &end) else {
            return unsupported("a range that is not written out");
        };
        let whole = Stmt::Whole(vec![*from, *to], self.line);
        let count = self.declare(name, Kind::Num);
        let left = arith(Arith::Sub, end, start);
        let over = arith(Arith::Rem, left.clone(), Expr::Num(step));
        let turns = arith(
            Arith::Div,
            arith(Arith::Sub, left.clone(), over.clone()),
            Expr::Num(step),
        );
        let more = arith(Arith::Add, turns.clone(), Expr::Num(1.0));
        let zero = Box::new(Expr::Num(0.0));
        let backwards = Expr::Compare(
            Cmp::Lt,
            Kind::Num,
            Box::new(arith(Arith::Div, left, Expr::Num(step))),
            zero.clone(),
        );
        let reached = Expr::Compare(Cmp::Eq, Kind::Num, Box::new(over), zero);
        let forwards = if *counts {
            Stmt::Set(count, more)
        } else {
            Stmt::If(
                reached,
                vec![Stmt::Set(count, turns)],
                vec![Stmt::Set(count, more)],
            )
        };
        Ok(vec![
            whole,
            Stmt::If(
                backwards,
                vec![Stmt::Set(count, Expr::Num(0.0))],
                vec![forwards],
            ),
        ])
    }
}
