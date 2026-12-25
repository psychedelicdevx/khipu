use super::{Block, Expr, Parser, Role, Stmt};
use crate::arguments::{MISSING, literal, name, written_out};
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
    pub(super) fn arguments(&mut self, callee: &Expr) -> Result<Vec<Expr>, Error> {
        let callee = matches!(callee, Expr::Variable(_) | Expr::Field(..))
            .then(|| self.index.mentions.last().map(|mention| mention.at))
            .flatten();
        self.items(Token::RightParen, |parser, args, opened| {
            let by_name = matches!(parser.peek(), Some(Token::Ident(_)))
                && matches!(parser.tokens.get(parser.pos + 1), Some((Token::Colon, _)));
            if !by_name {
                return match args.last().and_then(name) {
                    Some(before) => {
                        Err(parser.error(format!("the argument after '{before}' needs a name too")))
                    }
                    None => parser.element(opened),
                };
            }
            let name = parser.identifier()?;
            parser.mention(Role::Argument(callee));
            parser.pos += 1;
            Ok(Expr::Named(name, Box::new(parser.element(opened)?)))
        })
    }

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

    pub(super) fn field_default(&mut self, field: &str) -> Result<Option<Expr>, Error> {
        if self.peek() != Some(&Token::Equals) {
            return Ok(None);
        }
        self.pos += 1;
        let line = self.opened();
        let value = self.free_expression()?;
        if !written_out(&value) {
            return Err(Error::new(
                line,
                format!(
                    "the default of field '{field}' has to be written out, like 1, \"a\", [] or {{}}"
                ),
            ));
        }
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
