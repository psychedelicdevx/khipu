use super::{Block, Expr, Parser, Stmt};
use crate::arguments::{MISSING, literal};
use crate::error::Error;
use crate::lexer::Token;
use crate::property::{Node, visit_expr};

fn uses<'a>(expr: &Expr, names: &'a [String]) -> Option<&'a String> {
    let mut found = None;
    visit_expr(expr, &mut |node| {
        if let Node::Expr(Expr::Variable(name)) = node {
            found = found.or(names.iter().find(|other| *other == name));
        }
        true
    });
    found
}

impl Parser {
    pub(super) fn default_value(
        &mut self,
        params: &[String],
        defaults: &[Option<Expr>],
    ) -> Result<Option<Expr>, Error> {
        if self.peek() != Some(&Token::Equals) {
            return match (params, defaults) {
                ([.., before, param], [.., Some(_)]) => Err(self.error(format!(
                    "'{param}' needs a default, because '{before}' before it has one"
                ))),
                _ => Ok(None),
            };
        }
        self.pos += 1;
        let line = self.opened();
        let value = self.free_expression()?;
        Ok(Some(Expr::Line(line, Box::new(value))))
    }

    pub(super) fn computed_defaults(
        params: &[String],
        defaults: &mut [Option<Expr>],
    ) -> Result<Block, Error> {
        let mut block = Vec::new();
        for (at, default) in defaults.iter_mut().enumerate() {
            let Some(Expr::Line(line, value)) = default else {
                continue;
            };
            if literal(value) {
                continue;
            }
            let (line, param) = (*line, &params[at]);
            if let Some(other) = uses(value, &params[at..]) {
                return Err(Error::new(
                    line,
                    format!(
                        "the default of '{param}' can only use the parameters before it, not '{other}'"
                    ),
                ));
            }
            let missing = Expr::Variable(MISSING.to_string());
            let left_out = Expr::Call(
                Box::new(missing.clone()),
                vec![Expr::Variable(param.clone())],
            );
            let Some(value) = default.replace(missing) else {
                continue;
            };
            let set = vec![(line, Stmt::Assign(param.clone(), value))];
            block.push((line, Stmt::If(left_out, set, None)));
        }
        Ok(block)
    }
}
