use super::{Expr, Parser};
use crate::error::Error;
use crate::lexer::Token;

impl Parser {
    pub(super) fn pipe(&mut self) -> Result<Expr, Error> {
        let line = self.next_line();
        let value = self.range()?;
        self.piped(line, value)
    }

    pub(super) fn piped(&mut self, mut line: usize, mut value: Expr) -> Result<Expr, Error> {
        while self.at_pipe() {
            let below = self.next_line();
            let into = self.operand(Self::call)?;
            let called =
                self.tokens.get(self.pos - 1).map(|(token, _)| token) == Some(&Token::RightParen);
            let first = if below == line {
                value
            } else {
                Expr::Line(line, Box::new(value))
            };
            value = match into {
                Expr::Call(callee, args) if called => {
                    let args = std::iter::once(first).chain(args).collect();
                    Expr::Call(callee, args)
                }
                function => Expr::Call(Box::new(function), vec![first]),
            };
            if below != line {
                value = Expr::Line(below, Box::new(value));
            }
            line = below;
        }
        Ok(value)
    }

    fn at_pipe(&mut self) -> bool {
        let mut ahead = self.pos;
        while matches!(self.tokens.get(ahead), Some((Token::Newline, _))) {
            ahead += 1;
        }
        let found = matches!(self.tokens.get(ahead), Some((Token::Pipe, _)));
        if found {
            self.pos = ahead + 1;
        }
        found
    }

    pub(super) fn next_line(&self) -> usize {
        self.tokens
            .get(self.pos)
            .map_or(self.line, |(_, line)| *line)
    }
}
