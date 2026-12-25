mod apart;
mod arguments;
mod patterns;
mod pipe;
mod ranges;
mod types;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use crate::compiler::Check;
use crate::cost::{Amount, Costs};
use crate::error::Error;
use crate::lexer::{StringPart, Token, scan};
pub use types::named_type;

pub type Block = Vec<(usize, Stmt)>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Name {
    pub text: Box<str>,
    pub home: Option<Arc<PathBuf>>,
}

impl From<&str> for Name {
    fn from(text: &str) -> Self {
        Name {
            text: text.into(),
            home: None,
        }
    }
}

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.text)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Any,
    Number,
    Bool,
    Str,
    None,
    List(Box<Type>),
    Record,
    Bytes,
    Function(Vec<Type>, Box<Type>),
    Optional(Box<Type>),
    Named(String, Vec<Type>),
    Param(String),
    Struct(Name, Vec<Type>),
    StructDef(Name),
    Enum(Name, Vec<Type>),
    EnumDef(Name),
    Alias(Name, Box<Type>),
    Channel,
    Map(Box<Type>, Box<Type>),
    Set(Box<Type>),
}

impl Type {
    #[must_use]
    pub fn plain(&self) -> &Type {
        match self {
            Type::Alias(_, inner) => inner.plain(),
            other => other,
        }
    }

    #[must_use]
    pub fn optional(self) -> Type {
        match self.plain() {
            Type::None | Type::Any | Type::Optional(_) => self,
            _ => Type::Optional(Box::new(self)),
        }
    }

    #[must_use]
    pub fn mapped(&self, change: &dyn Fn(&Type) -> Option<Type>) -> Type {
        if let Some(changed) = change(self) {
            return changed;
        }
        let all = |types: &[Type]| types.iter().map(|ty| ty.mapped(change)).collect();
        match self {
            Type::List(inner) => Type::List(Box::new(inner.mapped(change))),
            Type::Set(inner) => Type::Set(Box::new(inner.mapped(change))),
            Type::Map(key, value) => {
                Type::Map(Box::new(key.mapped(change)), Box::new(value.mapped(change)))
            }
            Type::Optional(inner) => inner.mapped(change).optional(),
            Type::Function(params, returns) => {
                Type::Function(all(params), Box::new(returns.mapped(change)))
            }
            Type::Named(name, args) => Type::Named(name.clone(), all(args)),
            Type::Struct(name, args) => Type::Struct(name.clone(), all(args)),
            Type::Enum(name, args) => Type::Enum(name.clone(), all(args)),
            Type::Alias(name, inner) => Type::Alias(name.clone(), Box::new(inner.mapped(change))),
            other => other.clone(),
        }
    }

    #[must_use]
    pub fn renamed(&self, name: &dyn Fn(&Name) -> Option<Name>) -> Type {
        self.mapped(&|ty| {
            let (found, args) = match ty {
                Type::Struct(found, args) | Type::Enum(found, args) => (found, &args[..]),
                Type::StructDef(found) | Type::EnumDef(found) => (found, &[][..]),
                Type::Alias(found, inner) => {
                    let inner = inner.renamed(name);
                    return Some(match name(found) {
                        Some(found) => Type::Alias(found, Box::new(inner)),
                        None => inner,
                    });
                }
                _ => return None,
            };
            let Some(found) = name(found) else {
                return Some(Type::Any);
            };
            let args = args.iter().map(|arg| arg.renamed(name)).collect();
            Some(match ty {
                Type::Struct(..) => Type::Struct(found, args),
                Type::Enum(..) => Type::Enum(found, args),
                Type::StructDef(_) => Type::StructDef(found),
                _ => Type::EnumDef(found),
            })
        })
    }

    #[must_use]
    pub fn filled(&self, params: &[String], args: &[Type]) -> Type {
        self.mapped(&|ty| {
            let name = match ty {
                Type::Param(name) | Type::Named(name, _) => name.as_str(),
                Type::Alias(name, _) => &*name.text,
                _ => return None,
            };
            let at = params.iter().position(|param| param == name)?;
            Some(args.get(at).cloned().unwrap_or(Type::Any))
        })
    }
}

fn applied(f: &mut std::fmt::Formatter, name: &str, args: &[Type]) -> std::fmt::Result {
    if args.iter().all(|arg| *arg == Type::Any) {
        return write!(f, "{name}");
    }
    let args: Vec<String> = args.iter().map(Type::to_string).collect();
    write!(f, "{name}<{}>", args.join(", "))
}

impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Type::Any => write!(f, "any"),
            Type::Number => write!(f, "number"),
            Type::Bool => write!(f, "bool"),
            Type::Str => write!(f, "string"),
            Type::None => write!(f, "none"),
            Type::List(inner) if **inner == Type::Any => write!(f, "list"),
            Type::List(inner) => write!(f, "list<{inner}>"),
            Type::Record => write!(f, "record"),
            Type::Bytes => write!(f, "bytes"),
            Type::Channel => write!(f, "channel"),
            Type::Map(key, value) if (&**key, &**value) == (&Type::Any, &Type::Any) => {
                write!(f, "map")
            }
            Type::Map(key, value) => write!(f, "map<{key}, {value}>"),
            Type::Set(inner) if **inner == Type::Any => write!(f, "set"),
            Type::Set(inner) => write!(f, "set<{inner}>"),
            Type::Function(params, returns) => {
                let params: Vec<String> = params.iter().map(Type::to_string).collect();
                write!(f, "fn({}) -> {returns}", params.join(", "))
            }
            Type::Optional(inner) => write!(f, "{inner}?"),
            Type::Param(name) => write!(f, "{name}"),
            Type::StructDef(name) | Type::EnumDef(name) | Type::Alias(name, _) => {
                write!(f, "{name}")
            }
            Type::Named(name, args) => applied(f, name, args),
            Type::Struct(name, args) | Type::Enum(name, args) => applied(f, &name.text, args),
        }
    }
}

#[derive(Debug, Clone)]
pub enum Import {
    Module(String),
    Names(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct StructDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<(String, Type)>,
    pub defaults: Vec<(String, Expr)>,
    pub methods: Vec<(String, Expr)>,
}

impl StructDecl {
    #[must_use]
    pub fn whole(&self) -> Type {
        let own = |param: &String| Type::Named(param.clone(), Vec::new());
        Type::Named(
            self.name.clone(),
            self.type_params.iter().map(own).collect(),
        )
    }
}

#[derive(Debug, Clone)]
pub struct EnumDecl {
    pub name: String,
    pub type_params: Vec<String>,
    pub variants: Vec<(String, Vec<Type>)>,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Wildcard,
    Bind(String),
    Literal(Expr),
    Range(f64, f64, bool),
    Variant {
        enum_name: Option<String>,
        variant: String,
        inner: Vec<Pattern>,
        at: usize,
    },
    Fields(Option<String>, Vec<PatternField>),
    List {
        first: Vec<Pattern>,
        rest: Option<Box<Pattern>>,
        last: Vec<Pattern>,
    },
    Or(Vec<Pattern>),
}

#[derive(Debug, Clone)]
pub struct PatternField {
    pub name: String,
    pub pattern: Pattern,
    pub at: usize,
}

#[derive(Debug, Clone)]
pub enum ArmBody {
    Expr(Expr),
    Block(Block),
}

#[derive(Debug, Clone)]
pub struct Arm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: ArmBody,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Test {
    Block {
        title: String,
        fails: Option<String>,
    },
    Example(String),
    Before,
    After,
}

impl Test {
    #[must_use]
    pub fn title(&self) -> &str {
        match self {
            Test::Block { title, .. } | Test::Example(title) => title,
            Test::Before => "before",
            Test::After => "after",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let(String, Option<Type>, Expr),
    Assign(String, Expr),
    SetIndex(Expr, Expr, Expr),
    SetField(Expr, String, Expr, usize),
    If(Expr, Block, Option<Block>),
    While(Expr, Block),
    For(String, Expr, Block),
    Break,
    Continue,
    Return(Option<Expr>),
    Import(String, Import),
    Struct(Arc<StructDecl>),
    Enum(Arc<EnumDecl>),
    Test(Test, Block),
    Expr(Expr),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Number(f64),
    Bool(bool),
    Str(String),
    Template(Vec<Expr>),
    List(Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Record(Vec<(String, Expr)>),
    Field(Box<Expr>, String, usize),
    OptionalField(Box<Expr>, String, usize),
    None,
    Hole(usize, Option<(usize, usize)>),
    Variable(String),
    Negate(Box<Expr>),
    Not(Box<Expr>),
    Binary(Box<Expr>, Op, Box<Expr>),
    Function {
        name: String,
        type_params: Vec<String>,
        params: Vec<String>,
        param_types: Vec<Option<Type>>,
        defaults: Vec<Option<Expr>>,
        returns: Option<Type>,
        uses: Option<Vec<String>>,
        costs: Option<Box<Costs>>,
        body: Arc<Block>,
    },
    Call(Box<Expr>, Vec<Expr>),
    StructLit(String, Vec<(String, Expr)>),
    Match(Box<Expr>, Vec<Arm>),
    Line(usize, Box<Expr>),
    Named(String, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    BitNot,
    ShiftLeft,
    ShiftRight,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    Coalesce,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scope {
    Block,
    Loop,
    Function,
    Outside,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    Enter(Scope),
    Leave,
    Let,
    Struct,
    Enum,
    Type,
    Import(String),
    Module(String),
    Result,
    Use,
    Assign,
    Update,
    OwnMember(usize),
    Member(Option<usize>),
    Argument(Option<usize>),
    Return,
    Jump,
}

#[derive(Debug, Clone)]
pub struct Mention {
    pub at: usize,
    pub name: String,
    pub role: Role,
}

#[derive(Debug, Clone, Copy)]
pub struct Statement {
    pub start: usize,
    pub end: usize,
    pub block: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Index {
    pub mentions: Vec<Mention>,
    pub statements: Vec<Statement>,
}

pub struct Parser {
    tokens: Vec<(Token, usize)>,
    spans: Vec<(usize, usize)>,
    index: Index,
    columns: Vec<(usize, usize)>,
    pos: usize,
    line: usize,
    function_depth: usize,
    blocks: usize,
    loop_depth: usize,
    no_struct: bool,
    examples: Block,
    before: Vec<Stmt>,
    nesting: usize,
    height: usize,
    types: types::Types,
    half: Option<usize>,
}

pub const MAX_NESTING: usize = 200;
const MAX_HEIGHT: usize = 6000;

#[must_use]
pub fn too_deep(line: usize, levels: usize) -> Error {
    Error::new(
        line,
        format!("the code is nested more than {levels} levels deep"),
    )
}

impl Parser {
    #[must_use]
    pub fn new(tokens: Vec<(Token, usize)>) -> Self {
        Parser {
            tokens,
            spans: Vec::new(),
            index: Index::default(),
            columns: Vec::new(),
            pos: 0,
            line: 1,
            function_depth: 0,
            blocks: 0,
            loop_depth: 0,
            no_struct: false,
            examples: Vec::new(),
            before: Vec::new(),
            nesting: 0,
            height: 0,
            types: types::Types::default(),
            half: None,
        }
    }

    pub fn parse_program(&mut self) -> Result<Block, Error> {
        self.read_types();
        self.statements(None)
            .map_err(|error| error.found_by(crate::error::Stage::Syntax))
    }

    pub fn parse(source: &str) -> Result<Block, Error> {
        Self::prepare(source)?.0.parse_program()
    }

    pub fn parse_after(source: &str, lines: usize) -> Result<Block, Error> {
        let mut parser = match Self::prepare(source) {
            Ok((parser, _)) => parser,
            Err(mut error) => {
                error.line += lines;
                return Err(error);
            }
        };
        for (_, line) in &mut parser.tokens {
            *line += lines;
        }
        parser.parse_program()
    }

    pub fn indexed(source: &str) -> Result<(Block, Index), Error> {
        let (mut parser, spans) = Self::prepare(source)?;
        parser.spans = spans;
        let program = parser.parse_program()?;
        Ok((program, parser.index))
    }

    fn prepare(source: &str) -> Result<(Self, Vec<(usize, usize)>), Error> {
        let (tokens, spans) = scan(source)?;
        let mut starts = vec![0];
        starts.extend(
            source
                .chars()
                .enumerate()
                .filter(|&(_, c)| c == '\n')
                .map(|(at, _)| at + 1),
        );
        let columns = spans
            .iter()
            .map(|&(start, end)| {
                let line = starts.partition_point(|&begin| begin <= start) - 1;
                let last = starts.get(line + 1).map_or(end, |next| next - 1);
                (start - starts[line], end.min(last).max(start + 1) - start)
            })
            .collect();
        let mut parser = Parser::new(tokens);
        parser.columns = columns;
        Ok((parser, spans))
    }

    fn mention(&mut self, role: Role) -> usize {
        let at = self.pos.saturating_sub(1);
        let Some(&(start, _)) = self.spans.get(at) else {
            return 0;
        };
        let name = match &self.tokens[at].0 {
            Token::Ident(name) => name.clone(),
            _ => String::new(),
        };
        self.index.mentions.push(Mention {
            at: start,
            name,
            role,
        });
        start
    }

    fn owner(&self, expr: &Expr) -> Option<usize> {
        matches!(expr, Expr::Variable(_))
            .then(|| self.index.mentions.last().map(|mention| mention.at))
            .flatten()
    }

    fn statements(&mut self, closing: Option<Token>) -> Result<Block, Error> {
        let outer = std::mem::replace(&mut self.no_struct, false);
        let result = self.statements_inner(closing);
        self.no_struct = outer;
        result
    }

    fn restricted_expression(&mut self) -> Result<Expr, Error> {
        let outer = std::mem::replace(&mut self.no_struct, true);
        let result = self.expression();
        self.no_struct = outer;
        result
    }

    fn free_expression(&mut self) -> Result<Expr, Error> {
        let outer = std::mem::replace(&mut self.no_struct, false);
        let result = self.expression();
        self.no_struct = outer;
        result
    }

    fn statements_inner(&mut self, closing: Option<Token>) -> Result<Block, Error> {
        let mut statements = Vec::new();
        let opened = self.pos;

        loop {
            self.skip_newlines();

            match (self.peek(), &closing) {
                (None, None) => break,
                (None, Some(token)) => {
                    return Err(self.error(format!("expected {token}, got end of input")));
                }
                (Some(next), Some(token)) if next == token => {
                    self.pos += 1;
                    break;
                }
                _ => {}
            }

            let line = self.tokens[self.pos].1;
            let start = self.pos;
            self.one_statement(line, &mut statements)?;
            if let (Some(&(start, _)), Some(&(_, end))) =
                (self.spans.get(start), self.spans.get(self.pos - 1))
            {
                self.index.statements.push(Statement {
                    start,
                    end,
                    block: opened,
                });
            }
            if self.function_depth == 0 {
                statements.append(&mut self.examples);
            }

            match self.peek() {
                None | Some(Token::Newline) => {}
                Some(next) if Some(next) == closing.as_ref() => {}
                Some(next) => return Err(self.error(format!("unexpected {next}"))),
            }
        }

        Ok(statements)
    }

    fn one_statement(&mut self, line: usize, block: &mut Block) -> Result<(), Error> {
        let stmt = self.statement()?;
        block.extend(self.before.drain(..).map(|stmt| (line, stmt)));
        block.push((line, stmt));
        Ok(())
    }

    fn statement(&mut self) -> Result<Stmt, Error> {
        self.beside(Self::statement_inner)
    }

    fn statement_inner(&mut self) -> Result<Stmt, Error> {
        match self.peek() {
            Some(Token::Let) => {
                self.pos += 1;
                if self.takes_apart(self.pos) {
                    return self.let_apart();
                }
                let name = self.identifier()?;
                let noted = self.index.mentions.len();
                self.mention(Role::Let);
                let annotation = if self.peek() == Some(&Token::Colon) {
                    self.pos += 1;
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect(Token::Equals)?;
                let value = named(self.expression()?, &name);
                let calls_itself = annotation.is_none() && matches!(value, Expr::Function { .. });
                if noted < self.index.mentions.len() && !calls_itself {
                    self.index.mentions[noted..].rotate_left(1);
                }
                Ok(Stmt::Let(name, annotation, value))
            }
            Some(Token::Ident(_)) if self.names_a_type(self.pos) => self.type_statement(),
            Some(Token::Fn) if matches!(self.peek_next(), Some(Token::Ident(_))) => {
                self.pos += 1;
                let name = self.identifier()?;
                self.mention(Role::Let);
                let function = self.function(name.clone())?;
                Ok(Stmt::Let(name, None, function))
            }
            Some(Token::Ident(word))
                if word == "test" && matches!(self.peek_next(), Some(Token::Str(_))) =>
            {
                self.pos += 1;
                let Some(Token::Str(title)) = self.advance() else {
                    unreachable!()
                };
                if self.blocks > 0 {
                    return Err(
                        self.error("tests can only be written at the top level".to_string())
                    );
                }
                let fails = self.fails()?;
                Ok(Stmt::Test(
                    Test::Block { title, fails },
                    self.inside(Scope::Function, Self::block)?,
                ))
            }
            Some(Token::Ident(word))
                if matches!(word.as_str(), "before" | "after")
                    && matches!(self.peek_next(), Some(Token::LeftBrace)) =>
            {
                let kind = if word == "before" {
                    Test::Before
                } else {
                    Test::After
                };
                self.advance();
                if self.blocks > 0 {
                    return Err(self.error(format!(
                        "'{}' can only be written at the top level",
                        kind.title()
                    )));
                }
                Ok(Stmt::Test(kind, self.inside(Scope::Function, Self::block)?))
            }
            Some(Token::Ident(word))
                if word == "select" && matches!(self.peek_next(), Some(Token::LeftBrace)) =>
            {
                self.pos += 2;
                self.select_statement()
            }
            Some(Token::Return) => {
                self.pos += 1;
                self.mention(Role::Return);
                if self.function_depth == 0 {
                    return Err(
                        self.error("'return' can only be used inside a function".to_string())
                    );
                }
                match self.peek() {
                    None | Some(Token::Newline | Token::RightBrace | Token::Comma) => {
                        Ok(Stmt::Return(None))
                    }
                    _ => Ok(Stmt::Return(Some(self.expression()?))),
                }
            }
            Some(Token::If) => {
                self.pos += 1;
                self.if_statement()
            }
            Some(Token::Struct) => {
                self.pos += 1;
                self.struct_decl()
            }
            Some(Token::Enum) => {
                self.pos += 1;
                self.enum_decl()
            }
            Some(Token::While) => {
                self.pos += 1;
                let line = self.tokens[self.pos - 1].1;
                let mut test = self.test()?;
                let body = self.tested(&mut test, Scope::Loop, Self::loop_body)?;
                Ok(test.repeat(line, body))
            }
            Some(Token::For) => {
                self.pos += 1;
                if self.takes_apart(self.pos) {
                    return self.for_apart();
                }
                self.for_statement()
            }
            Some(Token::Import) => {
                self.pos += 1;
                let noted = self.index.mentions.len();
                let binding = if self.peek() == Some(&Token::LeftBrace) {
                    self.pos += 1;
                    let mut names = Vec::new();
                    loop {
                        self.skip_newlines();
                        names.push(self.identifier()?);
                        self.mention(Role::Import(String::new()));
                        self.skip_newlines();
                        match self.advance() {
                            Some(Token::Comma) => {}
                            Some(Token::RightBrace) => break,
                            Some(token) => {
                                return Err(
                                    self.error(format!("expected ',' or '}}', got {token}"))
                                );
                            }
                            None => {
                                return Err(self.error("import list is never closed".to_string()));
                            }
                        }
                    }
                    Import::Names(names)
                } else {
                    let name = self.identifier()?;
                    self.mention(Role::Module(String::new()));
                    Import::Module(name)
                };
                self.expect(Token::Ident("from".to_string()))?;
                match self.advance() {
                    Some(Token::Str(path)) => {
                        for mention in &mut self.index.mentions[noted..] {
                            if let Role::Import(from) | Role::Module(from) = &mut mention.role {
                                from.clone_from(&path);
                            }
                        }
                        Ok(Stmt::Import(path, binding))
                    }
                    Some(token) => Err(self.error(format!(
                        "expected a file path like \"math.kp\", got {token}"
                    ))),
                    None => Err(self.error("expected a file path like \"math.kp\"".to_string())),
                }
            }
            Some(Token::Break | Token::Continue) => {
                let stmt = match self.advance() {
                    Some(Token::Break) => Stmt::Break,
                    _ => Stmt::Continue,
                };
                self.mention(Role::Jump);
                if self.loop_depth == 0 {
                    let word = if matches!(stmt, Stmt::Break) {
                        "break"
                    } else {
                        "continue"
                    };
                    return Err(self.error(format!("'{word}' can only be used inside a loop")));
                }
                Ok(stmt)
            }
            _ => {
                let noted = self.index.mentions.len();
                let line = self
                    .tokens
                    .get(self.pos)
                    .map_or(self.line, |(_, line)| *line);
                let target = self.expression()?;
                let op = match self.peek() {
                    Some(Token::Equals) => None,
                    Some(Token::Update(op)) => Some(*op),
                    _ if self.function_depth > 0 && matches!(target, Expr::Hole(..)) => {
                        return Ok(Stmt::Return(Some(target)));
                    }
                    _ => return Ok(Stmt::Expr(target)),
                };
                self.pos += 1;
                let value = self.expression()?;
                if matches!(target, Expr::Variable(_))
                    && let Some(mention) = self.index.mentions.get_mut(noted)
                {
                    mention.role = match op {
                        Some(_) => Role::Update,
                        None => Role::Assign,
                    };
                }
                let stmt = match op {
                    Some(op) => {
                        self.taller()?;
                        updated(target, op, value, line, self.pos)
                    }
                    None => assigned(target, value),
                };
                stmt.ok_or_else(|| {
                    self.error("only a name, a list item or a field can be assigned to".to_string())
                })
            }
        }
    }

    fn fails(&mut self) -> Result<Option<String>, Error> {
        if !matches!(self.peek(), Some(Token::Ident(word)) if word == "fails") {
            return Ok(None);
        }
        self.pos += 1;
        match self.advance() {
            Some(Token::Str(text)) if !text.trim().is_empty() => Ok(Some(text)),
            Some(Token::Str(_)) => {
                Err(self.error("expected part of an error after 'fails', got \"\"".to_string()))
            }
            Some(other) => Err(self.error(format!(
                "expected part of an error after 'fails', got {other}"
            ))),
            None => {
                Err(self
                    .error("expected part of an error after 'fails', got end of input".to_string()))
            }
        }
    }

    fn select_statement(&mut self) -> Result<Stmt, Error> {
        let line = self.tokens[self.pos - 1].1;
        let hidden = format!("select#{}", self.pos);
        let mut channels = Vec::new();
        let mut arms: Vec<(Option<String>, Block)> = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek() == Some(&Token::RightBrace) {
                self.pos += 1;
                break;
            }
            let binding = match (self.peek(), self.peek_next()) {
                (Some(Token::Ident(name)), Some(Token::Equals)) => {
                    let name = name.clone();
                    self.pos += 2;
                    Some((name, self.pos - 1))
                }
                _ => None,
            };
            match self.advance() {
                Some(Token::Ident(word)) if word == "receive" => {}
                Some(token) => {
                    return Err(self.error(format!(
                        "expected receive(channel) at the start of a select arm, got {token}"
                    )));
                }
                None => return Err(self.error("select is never closed".to_string())),
            }
            self.expect(Token::LeftParen)?;
            channels.push(self.free_expression()?);
            self.expect(Token::RightParen)?;
            self.expect(Token::FatArrow)?;
            let body = self.inside(Scope::Block, |parser| {
                if let Some((_, named)) = &binding {
                    let body = std::mem::replace(&mut parser.pos, *named);
                    parser.mention(Role::Let);
                    parser.pos = body;
                }
                if parser.peek() == Some(&Token::LeftBrace) {
                    return parser.block();
                }
                let at = parser
                    .tokens
                    .get(parser.pos)
                    .map_or(parser.line, |(_, line)| *line);
                let mut body = Vec::new();
                parser.one_statement(at, &mut body)?;
                Ok(body)
            })?;
            arms.push((binding.map(|(name, _)| name), body));
            self.taller()?;
            self.skip_newlines();
            if self.peek() == Some(&Token::Comma) {
                self.pos += 1;
            }
        }
        if arms.is_empty() {
            return Err(self.error("select needs at least one receive(channel) arm".to_string()));
        }

        let picked = |slot: f64| {
            Expr::Index(
                Box::new(Expr::Variable(hidden.clone())),
                Box::new(Expr::Number(slot)),
            )
        };
        let mut chain: Option<Block> = None;
        for (index, (binding, mut body)) in arms.into_iter().enumerate().rev() {
            if let Some(name) = binding {
                body.insert(0, (line, Stmt::Let(name, None, picked(1.0))));
            }
            let condition = Expr::Binary(
                Box::new(picked(0.0)),
                Op::Equal,
                Box::new(Expr::Number(index as f64)),
            );
            chain = Some(vec![(line, Stmt::If(condition, body, chain))]);
        }
        let wait = Expr::Call(
            Box::new(Expr::Variable("select#".to_string())),
            vec![Expr::List(channels)],
        );
        let mut block = vec![(line, Stmt::Let(hidden, None, wait))];
        block.extend(chain.unwrap_or_default());
        Ok(Stmt::If(Expr::Bool(true), block, None))
    }

    fn inside<T>(
        &mut self,
        scope: Scope,
        read: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.mention(Role::Enter(scope));
        let found = read(self);
        self.mention(Role::Leave);
        found
    }

    fn loop_body(&mut self) -> Result<Block, Error> {
        self.loop_depth += 1;
        let body = self.block();
        self.loop_depth -= 1;
        body
    }

    fn if_statement(&mut self) -> Result<Stmt, Error> {
        let mut branches = Vec::new();
        let mut otherwise = None;
        let mut line = self.tokens[self.pos - 1].1;
        loop {
            let mut test = self.test()?;
            let block = self.tested(&mut test, Scope::Block, Self::block)?;
            branches.push((line, test, block));
            if self.peek() != Some(&Token::Else) {
                break;
            }
            self.pos += 1;
            if self.peek() != Some(&Token::If) {
                otherwise = Some(self.inside(Scope::Block, Self::block)?);
                break;
            }
            self.advance();
            line = self.line;
            self.taller()?;
        }
        let (line, test, then) = branches.remove(0);
        for (line, test, then) in branches.into_iter().rev() {
            otherwise = Some(vec![(line, test.choose(line, then, otherwise))]);
        }
        Ok(test.choose(line, then, otherwise))
    }

    fn block(&mut self) -> Result<Block, Error> {
        self.expect(Token::LeftBrace)?;
        self.deeper()?;
        self.blocks += 1;
        let block = self.statements(Some(Token::RightBrace));
        self.blocks -= 1;
        self.nesting -= 1;
        block
    }

    fn deeper(&mut self) -> Result<(), Error> {
        self.nesting += 1;
        if self.nesting > MAX_NESTING {
            return Err(too_deep(self.line, MAX_NESTING));
        }
        Ok(())
    }

    fn taller(&mut self) -> Result<(), Error> {
        self.height += 1;
        if self.height > MAX_HEIGHT {
            return Err(too_deep(self.line, MAX_HEIGHT));
        }
        Ok(())
    }

    fn beside<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        let before = std::mem::replace(&mut self.height, 0);
        let found = read(self);
        self.height = self.height.max(before);
        found
    }

    fn operand(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<Expr, Error>,
    ) -> Result<Expr, Error> {
        let right = self.beside(read)?;
        self.taller()?;
        Ok(right)
    }

    fn expression(&mut self) -> Result<Expr, Error> {
        self.nested(Self::pipe)
    }

    fn nested(&mut self, read: fn(&mut Self) -> Result<Expr, Error>) -> Result<Expr, Error> {
        self.deeper()?;
        let result = self.beside(|parser| {
            let found = read(parser)?;
            parser.taller()?;
            Ok(found)
        });
        self.nesting -= 1;
        result
    }

    fn coalesce(&mut self) -> Result<Expr, Error> {
        let mut left = self.or()?;
        while self.peek() == Some(&Token::QuestionQuestion) {
            self.pos += 1;
            let right = self.operand(Self::or)?;
            left = Expr::Binary(Box::new(left), Op::Coalesce, Box::new(right));
        }
        Ok(left)
    }

    fn or(&mut self) -> Result<Expr, Error> {
        let mut left = self.and()?;
        while self.peek() == Some(&Token::OrOr) {
            self.pos += 1;
            let right = self.operand(Self::and)?;
            left = Expr::Binary(Box::new(left), Op::Or, Box::new(right));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr, Error> {
        let mut left = self.equality()?;
        while self.peek() == Some(&Token::AndAnd) {
            self.pos += 1;
            let right = self.operand(Self::equality)?;
            left = Expr::Binary(Box::new(left), Op::And, Box::new(right));
        }
        Ok(left)
    }

    fn equality(&mut self) -> Result<Expr, Error> {
        let mut left = self.comparison()?;
        loop {
            let op = match self.peek() {
                Some(Token::EqualEqual) => Op::Equal,
                Some(Token::BangEqual) => Op::NotEqual,
                _ => break,
            };
            self.pos += 1;
            let right = self.operand(Self::comparison)?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr, Error> {
        let mut left = self.bits(1)?;
        loop {
            let op = match self.peek() {
                Some(Token::Less) => Op::Less,
                Some(Token::LessEqual) => Op::LessEqual,
                Some(Token::Greater) => Op::Greater,
                Some(Token::GreaterEqual) => Op::GreaterEqual,
                _ => break,
            };
            self.pos += 1;
            let right = self.operand(|parser| parser.bits(1))?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn bits(&mut self, loosest: u8) -> Result<Expr, Error> {
        let mut left = self.term()?;
        loop {
            let (op, level) = match self.peek() {
                Some(Token::Pipe) => (Op::BitOr, 1),
                Some(Token::Caret) => (Op::BitXor, 2),
                Some(Token::Ampersand) => (Op::BitAnd, 3),
                Some(Token::ShiftLeft) => (Op::ShiftLeft, 4),
                Some(Token::ShiftRight) => (Op::ShiftRight, 4),
                _ => break,
            };
            if level < loosest {
                break;
            }
            self.pos += 1;
            let right = self.operand(|parser| parser.bits(level + 1))?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn term(&mut self) -> Result<Expr, Error> {
        let mut left = self.factor()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => Op::Add,
                Some(Token::Minus) => Op::Sub,
                _ => break,
            };
            self.pos += 1;
            let right = self.operand(Self::factor)?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn factor(&mut self) -> Result<Expr, Error> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => Op::Mul,
                Some(Token::Slash) => Op::Div,
                Some(Token::Percent) => Op::Rem,
                _ => break,
            };
            self.pos += 1;
            let right = self.operand(Self::unary)?;
            left = Expr::Binary(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, Error> {
        let mut signs: Vec<fn(Box<Expr>) -> Expr> = Vec::new();
        loop {
            signs.push(match self.peek() {
                Some(Token::Minus) => Expr::Negate,
                Some(Token::Bang) => Expr::Not,
                Some(Token::Tilde) => {
                    |inner| Expr::Binary(inner, Op::BitNot, Box::new(Expr::Number(-1.0)))
                }
                _ => break,
            });
            self.advance();
        }
        let mut expr = self.call()?;
        for sign in signs.into_iter().rev() {
            self.taller()?;
            expr = sign(Box::new(expr));
        }
        Ok(expr)
    }

    fn call(&mut self) -> Result<Expr, Error> {
        let mut expr = self.primary()?;
        loop {
            match self.peek() {
                Some(Token::LeftParen) => {
                    self.pos += 1;
                    let args = self.arguments(&expr)?;
                    expr = Expr::Call(Box::new(expr), args);
                }
                Some(Token::LeftBracket) => {
                    self.pos += 1;
                    expr = self.index(expr)?;
                }
                Some(Token::Dot) => {
                    self.pos += 1;
                    let owner = self.owner(&expr);
                    let name = self.identifier()?;
                    let at = self.mention(Role::Member(owner));
                    expr = Expr::Field(Box::new(expr), name, at);
                }
                Some(Token::QuestionDot) => {
                    self.pos += 1;
                    let owner = self.owner(&expr);
                    let name = self.identifier()?;
                    let at = self.mention(Role::Member(owner));
                    expr = Expr::OptionalField(Box::new(expr), name, at);
                }
                _ => return Ok(expr),
            }
            self.taller()?;
        }
    }

    fn element(&mut self, opened: usize) -> Result<Expr, Error> {
        let line = self.tokens.get(self.pos).map_or(opened, |(_, line)| *line);
        Ok(on_line(self.free_expression()?, line, opened))
    }

    fn opened(&self) -> usize {
        self.pos
            .checked_sub(1)
            .and_then(|at| self.tokens.get(at))
            .map_or(self.line, |(_, line)| *line)
    }

    fn items(
        &mut self,
        closing: Token,
        item: impl Fn(&mut Self, &[Expr], usize) -> Result<Expr, Error>,
    ) -> Result<Vec<Expr>, Error> {
        let mut items = Vec::new();
        let opened = self.opened();
        loop {
            self.skip_newlines();
            if self.peek() == Some(&closing) {
                self.pos += 1;
                return Ok(items);
            }
            items.push(item(self, &items, opened)?);
            self.skip_newlines();
            match self.advance() {
                Some(Token::Comma) => {}
                Some(token) if token == closing => return Ok(items),
                Some(token) => {
                    return Err(self.error(format!("expected ',' or {closing}, got {token}")));
                }
                None => return Err(self.error(format!("expected {closing}, got end of input"))),
            }
        }
    }

    fn list_or_map(&mut self) -> Result<Expr, Error> {
        let opened = self.opened();
        if (self.peek(), self.peek_next()) == (Some(&Token::Colon), Some(&Token::RightBracket)) {
            self.pos += 2;
            return Ok(map_of(Vec::new()));
        }
        let mut items = Vec::new();
        let mut known = HashSet::new();
        let mut is_map = false;
        loop {
            self.skip_newlines();
            if self.peek() == Some(&Token::RightBracket) {
                self.pos += 1;
                break;
            }
            let item = self.element(opened)?;
            if items.is_empty() {
                is_map = self.peek() == Some(&Token::Colon);
            }
            if is_map {
                if let Some(key) = constant(&item)
                    && let Some(key) = known.replace(key)
                {
                    return Err(self.error(format!("key {key} is listed twice")));
                }
                self.expect(Token::Colon)?;
                items.push(item);
                items.push(self.element(opened)?);
            } else {
                items.push(item);
            }
            self.skip_newlines();
            match self.advance() {
                Some(Token::Comma) => {}
                Some(Token::RightBracket) => break,
                Some(token) => {
                    return Err(self.error(format!("expected ',' or ']', got {token}")));
                }
                None => return Err(self.error("expected ']', got end of input".to_string())),
            }
        }
        Ok(if is_map {
            map_of(items)
        } else {
            Expr::List(items)
        })
    }

    fn function(&mut self, name: String) -> Result<Expr, Error> {
        self.inside(Scope::Function, |parser| parser.function_inner(name))
    }

    fn function_inner(&mut self, name: String) -> Result<Expr, Error> {
        let declared_at = self.line;
        let type_params = self.type_params()?;
        self.expect(Token::LeftParen)?;
        let mut params = Vec::new();
        let mut param_types = Vec::new();
        let mut defaults = Vec::new();
        if self.peek() != Some(&Token::RightParen) {
            loop {
                let param = self.identifier()?;
                self.mention(Role::Let);
                if params.contains(&param) {
                    return Err(self.error(format!("parameter '{param}' is listed twice")));
                }
                params.push(param);
                param_types.push(if self.peek() == Some(&Token::Colon) {
                    self.pos += 1;
                    Some(self.parse_type()?)
                } else {
                    None
                });
                defaults.push(self.default_value(&params, &defaults)?);
                if self.peek() != Some(&Token::Comma) {
                    break;
                }
                self.pos += 1;
            }
        }
        self.expect(Token::RightParen)?;
        let mut start = Self::computed_defaults(&params, &mut defaults)?;
        let returns = if self.peek() == Some(&Token::Arrow) {
            self.pos += 1;
            Some(self.parse_type()?)
        } else {
            None
        };

        let mut clauses: Vec<(usize, String, Expr, String)> = Vec::new();
        let mut uses = None;
        let mut costs = None;
        loop {
            let mut ahead = self.pos;
            while matches!(self.tokens.get(ahead), Some((Token::Newline, _))) {
                ahead += 1;
            }
            let Some((Token::Ident(word), line)) = self.tokens.get(ahead).cloned() else {
                break;
            };
            let after = self.tokens.get(ahead + 1).map(|(token, _)| token);
            let is_clause = match word.as_str() {
                "uses" | "requires" | "ensures" | "example" => true,
                "costs" => matches!(after, Some(Token::Number(_) | Token::Ident(_))),
                _ => false,
            };
            if !is_clause {
                break;
            }
            self.pos = ahead + 1;
            self.line = line;
            if word == "uses" {
                if uses.is_some() {
                    return Err(self.error("'uses' is listed twice".to_string()));
                }
                uses = Some(self.effects()?);
                continue;
            }
            let start = self.pos;
            let mentioned = self.index.mentions.len();
            let condition = match word.as_str() {
                "example" => self.inside(Scope::Outside, Self::restricted_expression)?,
                "ensures" => self.inside(Scope::Block, |parser| {
                    if parser.mention(Role::Result) > 0
                        && let Some(mention) = parser.index.mentions.last_mut()
                    {
                        mention.name = "result".to_string();
                    }
                    parser.restricted_expression()
                })?,
                _ => self.restricted_expression()?,
            };
            let words: Vec<Token> = self.tokens[start..self.pos]
                .iter()
                .map(|(token, _)| token.clone())
                .collect();
            let text = crate::format::tokens_text(&words);
            if word == "costs" {
                if costs.is_some() {
                    return Err(self.error("'costs' is listed twice".to_string()));
                }
                if self.blocks > 0 {
                    return Err(self.error(
                        "costs can only be written on top-level functions and methods".to_string(),
                    ));
                }
                let Some(amount) = Amount::read(&condition, &params) else {
                    return Err(self.error(format!(
                        "costs can only add and multiply numbers above 0, parameters, len(...) and log(...), got {text}"
                    )));
                };
                let own = self.index.mentions.split_off(mentioned);
                self.index.mentions.extend(
                    own.into_iter()
                        .filter(|mention| mention.name != "log" || params.contains(&mention.name)),
                );
                costs = Some(Box::new(Costs { line, text, amount }));
                continue;
            }
            clauses.push((line, word, condition, text));
        }
        let signature_end = self.pos;
        let has_clause = uses.is_some() || costs.is_some() || !clauses.is_empty();
        if has_clause {
            self.skip_newlines();
        }

        let label = if name.is_empty() {
            "this function"
        } else {
            name.as_str()
        };
        let may_be_unwritten = has_clause && !name.is_empty() && self.blocks == 0;
        let mut body = if may_be_unwritten && self.peek() != Some(&Token::LeftBrace) {
            self.pos = signature_end;
            unwritten(label, returns.clone(), declared_at)
        } else {
            let outer_loops = std::mem::replace(&mut self.loop_depth, 0);
            self.function_depth += 1;
            let body = self.block();
            self.function_depth -= 1;
            self.loop_depth = outer_loops;
            body?
        };

        let mut ensures = Vec::new();
        let mut checks = Vec::new();
        for (line, kind, condition, text) in clauses {
            match kind.as_str() {
                "requires" => {
                    let mut message = vec![Expr::Str(format!("\u{1}{label} requires {text}"))];
                    for (index, param) in params.iter().enumerate() {
                        let lead = if index == 0 { " (" } else { ", " };
                        message.push(Expr::Str(format!("{lead}{param} = ")));
                        message.push(Expr::Call(
                            Box::new(Expr::Variable("show#".to_string())),
                            vec![Expr::Variable(param.clone())],
                        ));
                    }
                    if !params.is_empty() {
                        message.push(Expr::Str(")".to_string()));
                    }
                    checks.push((
                        line,
                        lined(guard(condition, Expr::Template(message), 0), line),
                    ));
                }
                "ensures" => ensures.push((line, condition, format!("{label} ensures {text}"))),
                _ => {
                    if self.blocks > 0 {
                        return Err(Error::new(
                            line,
                            "examples can only be written on top-level functions and methods",
                        ));
                    }
                    let check = match condition {
                        Expr::Binary(left, Op::Equal, right) => Expr::Call(
                            Box::new(Expr::Variable("assert_eq".to_string())),
                            vec![*left, *right],
                        ),
                        other => Expr::Call(
                            Box::new(Expr::Variable("assert".to_string())),
                            vec![other, Expr::Str(text.clone())],
                        ),
                    };
                    self.examples.push((
                        line,
                        Stmt::Test(
                            Test::Example(format!("{label}: {text}")),
                            vec![(line, Stmt::Expr(check))],
                        ),
                    ));
                }
            }
        }
        if !ensures.is_empty() {
            let end = body.last().map_or(self.line, |(line, _)| *line);
            body = with_ensures(body, &ensures);
            if returns.is_none() {
                body.push((end, lined(returning(None, &ensures, false, end), end)));
            }
        }
        start.append(&mut checks);
        start.append(&mut body);

        Ok(Expr::Function {
            name,
            type_params,
            params,
            param_types,
            defaults,
            returns,
            uses,
            costs,
            body: Arc::new(start),
        })
    }

    fn type_params(&mut self) -> Result<Vec<String>, Error> {
        let mut found = Vec::new();
        if self.peek() != Some(&Token::Less) {
            return Ok(found);
        }
        self.pos += 1;
        loop {
            let name = self.identifier()?;
            self.mention(Role::Type);
            if found.contains(&name) {
                return Err(self.error(format!("type parameter '{name}' is listed twice")));
            }
            found.push(name);
            match self.advance() {
                Some(Token::Comma) => {}
                Some(Token::Greater) => return Ok(found),
                Some(token) => {
                    return Err(self.error(format!("expected ',' or '>', got {token}")));
                }
                None => return Err(self.error("type parameters are never closed".to_string())),
            }
        }
    }

    fn type_args(&mut self) -> Result<Vec<Type>, Error> {
        let mut found = Vec::new();
        if self.peek() != Some(&Token::Less) {
            return Ok(found);
        }
        self.pos += 1;
        loop {
            found.push(self.parse_type()?);
            if self.peek() == Some(&Token::ShiftRight) {
                if self.half.take() == Some(self.pos) {
                    self.pos += 1;
                } else {
                    self.half = Some(self.pos);
                }
                return Ok(found);
            }
            match self.advance() {
                Some(Token::Comma) => {}
                Some(Token::Greater) => return Ok(found),
                Some(token) => {
                    return Err(self.error(format!("expected ',' or '>', got {token}")));
                }
                None => return Err(self.error("expected '>', got end of input".to_string())),
            }
        }
    }

    fn effects(&mut self) -> Result<Vec<String>, Error> {
        if self.peek() == Some(&Token::NoneKeyword) {
            self.pos += 1;
            return Ok(Vec::new());
        }
        let mut effects = Vec::new();
        loop {
            let effect = self.identifier()?;
            if !EFFECTS.contains(&effect.as_str()) {
                return Err(self.error(format!(
                    "unknown effect '{effect}', a function can use {} or none",
                    EFFECTS.join(", ")
                )));
            }
            if effects.contains(&effect) {
                return Err(self.error(format!("effect '{effect}' is listed twice")));
            }
            effects.push(effect);
            if self.peek() != Some(&Token::Comma) {
                return Ok(effects);
            }
            self.pos += 1;
        }
    }

    fn struct_decl(&mut self) -> Result<Stmt, Error> {
        let name = self.identifier()?;
        let owner = self.mention(Role::Struct);
        if !name.starts_with(char::is_uppercase) {
            return Err(self.error(format!(
                "struct names start with a capital letter, so '{name}' cannot be one"
            )));
        }
        self.inside(Scope::Block, |parser| parser.struct_body(name, owner))
    }

    fn struct_body(&mut self, name: String, owner: usize) -> Result<Stmt, Error> {
        let type_params = self.type_params()?;
        self.expect(Token::LeftBrace)?;
        let mut fields: Vec<(String, Type)> = Vec::new();
        let mut defaults = Vec::new();
        let mut methods: Vec<(String, Expr)> = Vec::new();
        loop {
            self.skip_newlines();
            match self.peek() {
                Some(Token::RightBrace) => {
                    self.pos += 1;
                    break;
                }
                Some(Token::Fn) => {
                    self.pos += 1;
                    let method = self.identifier()?;
                    self.mention(Role::OwnMember(owner));
                    if methods.iter().any(|(existing, _)| *existing == method) {
                        return Err(self.error(format!("method '{method}' is defined twice")));
                    }
                    let line = self.line;
                    let function = self.function(method.clone())?;
                    if let Expr::Function {
                        type_params: own, ..
                    } = &function
                        && let Some(twice) = own.iter().find(|own| type_params.contains(own))
                    {
                        return Err(Error::new(
                            line,
                            format!(
                                "type parameter '{twice}' is listed twice, for {name} and for '{method}'"
                            ),
                        ));
                    }
                    methods.push((method, function));
                }
                Some(Token::Ident(_)) => {
                    let field = self.identifier()?;
                    self.mention(Role::OwnMember(owner));
                    if fields.iter().any(|(existing, _)| *existing == field) {
                        return Err(self.error(format!("field '{field}' is listed twice")));
                    }
                    self.expect(Token::Colon)?;
                    let ty = self.parse_type()?;
                    if let Some(default) = self.field_default(&field)? {
                        defaults.push((field.clone(), default));
                    }
                    fields.push((field, ty));
                }
                Some(token) => {
                    let token = token.clone();
                    return Err(self.error(format!("expected a field or a method, got {token}")));
                }
                None => return Err(self.error(format!("struct {name} is never closed"))),
            }
            self.skip_newlines();
            if self.peek() == Some(&Token::Comma) {
                self.pos += 1;
            }
        }
        Ok(Stmt::Struct(Arc::new(StructDecl {
            name,
            type_params,
            fields,
            defaults,
            methods,
        })))
    }

    fn enum_decl(&mut self) -> Result<Stmt, Error> {
        let name = self.identifier()?;
        let owner = self.mention(Role::Enum);
        self.inside(Scope::Block, |parser| parser.enum_body(name, owner))
    }

    fn enum_body(&mut self, name: String, owner: usize) -> Result<Stmt, Error> {
        let type_params = self.type_params()?;
        self.expect(Token::LeftBrace)?;
        let mut variants: Vec<(String, Vec<Type>)> = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek() == Some(&Token::RightBrace) {
                self.pos += 1;
                break;
            }
            let variant = self.identifier()?;
            self.mention(Role::OwnMember(owner));
            if variants.iter().any(|(existing, _)| *existing == variant) {
                return Err(self.error(format!("variant '{variant}' is listed twice")));
            }
            let mut payload = Vec::new();
            if self.peek() == Some(&Token::LeftParen) {
                self.pos += 1;
                loop {
                    payload.push(self.parse_type()?);
                    match self.advance() {
                        Some(Token::Comma) => {}
                        Some(Token::RightParen) => break,
                        Some(token) => {
                            return Err(self.error(format!("expected ',' or ')', got {token}")));
                        }
                        None => return Err(self.error(format!("enum {name} is never closed"))),
                    }
                }
            }
            variants.push((variant, payload));
            self.skip_newlines();
            if self.peek() == Some(&Token::Comma) {
                self.pos += 1;
            }
        }
        Ok(Stmt::Enum(Arc::new(EnumDecl {
            name,
            type_params,
            variants,
        })))
    }

    fn match_expr(&mut self) -> Result<Expr, Error> {
        let scrutinee = self.restricted_expression()?;
        self.expect(Token::LeftBrace)?;
        let mut arms = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek() == Some(&Token::RightBrace) {
                self.pos += 1;
                break;
            }
            let line = match self.tokens.get(self.pos) {
                Some((_, line)) => *line,
                None => return Err(self.error("match is never closed".to_string())),
            };
            let (pattern, guard, body) = self.inside(Scope::Block, |parser| {
                let pattern = parser.pattern()?;
                let guard = if parser.peek() == Some(&Token::If) {
                    parser.pos += 1;
                    Some(parser.free_expression()?)
                } else {
                    None
                };
                parser.expect(Token::FatArrow)?;
                Ok((pattern, guard, parser.arm_body()?))
            })?;
            arms.push(Arm {
                pattern,
                guard,
                body,
                line,
            });
            self.skip_newlines();
            if self.peek() == Some(&Token::Comma) {
                self.pos += 1;
            }
        }
        Ok(Expr::Match(Box::new(scrutinee), arms))
    }

    fn arm_body(&mut self) -> Result<ArmBody, Error> {
        Ok(match self.peek() {
            Some(Token::LeftBrace) => ArmBody::Block(self.block()?),
            Some(Token::Return | Token::Break | Token::Continue) => {
                let line = self.tokens[self.pos].1;
                ArmBody::Block(vec![(line, self.statement()?)])
            }
            _ => ArmBody::Expr(self.free_expression()?),
        })
    }

    fn parse_type(&mut self) -> Result<Type, Error> {
        self.deeper()?;
        let found = self.parse_type_inner();
        self.nesting -= 1;
        found
    }

    fn parse_type_inner(&mut self) -> Result<Type, Error> {
        let base = match self.advance() {
            Some(Token::Ident(name)) => {
                let built_in = match name.as_str() {
                    "number" => Some(Type::Number),
                    "bool" => Some(Type::Bool),
                    "string" => Some(Type::Str),
                    "any" => Some(Type::Any),
                    "list" => Some(Type::List(Box::new(Type::Any))),
                    "record" => Some(Type::Record),
                    "bytes" => Some(Type::Bytes),
                    "channel" => Some(Type::Channel),
                    "set" => Some(Type::Set(Box::new(Type::Any))),
                    "map" => Some(Type::Map(Box::new(Type::Any), Box::new(Type::Any))),
                    _ => None,
                };
                if built_in.is_none() {
                    self.mention(Role::Use);
                    if let (Some(Token::Dot), Some(Token::Ident(inner))) =
                        (self.peek(), self.peek_next())
                    {
                        return Err(self.error(format!(
                            "'{name}.{inner}' cannot be a type, import the name itself: import {{ {inner} }} from \"...\""
                        )));
                    }
                }
                let mut args = self.type_args()?;
                match (built_in, args.len()) {
                    (None, _) => self.type_of_name(name, args),
                    (Some(ty), 0) => ty,
                    (Some(Type::List(_)), 1) => Type::List(Box::new(args.remove(0))),
                    (Some(Type::Set(_)), 1) => Type::Set(Box::new(args.remove(0))),
                    (Some(Type::Map(..)), 2) => {
                        let value = args.remove(1);
                        Type::Map(Box::new(args.remove(0)), Box::new(value))
                    }
                    (Some(Type::List(_) | Type::Set(_)), given) => {
                        return Err(self.error(format!("'{name}<T>' expects 1 type, got {given}")));
                    }
                    (Some(Type::Map(..)), given) => {
                        return Err(self.error(format!("'map<K, V>' expects 2 types, got {given}")));
                    }
                    (Some(_), given) => {
                        return Err(self.error(format!("'{name}' expects 0 types, got {given}")));
                    }
                }
            }
            Some(Token::NoneKeyword) => Type::None,
            Some(Token::Fn) => {
                self.expect(Token::LeftParen)?;
                let mut params = Vec::new();
                if self.peek() != Some(&Token::RightParen) {
                    loop {
                        params.push(self.parse_type()?);
                        if self.peek() != Some(&Token::Comma) {
                            break;
                        }
                        self.pos += 1;
                    }
                }
                self.expect(Token::RightParen)?;
                let returns = if self.peek() == Some(&Token::Arrow) {
                    self.pos += 1;
                    self.parse_type()?
                } else {
                    Type::None
                };
                Type::Function(params, Box::new(returns))
            }
            Some(token) => return Err(self.error(format!("expected a type, got {token}"))),
            None => return Err(self.error("expected a type, got end of input".to_string())),
        };
        if self.peek() == Some(&Token::Question) {
            self.pos += 1;
            return Ok(base.optional());
        }
        Ok(base)
    }

    fn primary(&mut self) -> Result<Expr, Error> {
        match self.advance() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::True) => Ok(Expr::Bool(true)),
            Some(Token::False) => Ok(Expr::Bool(false)),
            Some(Token::NoneKeyword) => Ok(Expr::None),
            Some(Token::Question) => Ok(Expr::Hole(
                self.line,
                self.columns.get(self.pos - 1).copied(),
            )),
            Some(Token::Str(text)) => Ok(Expr::Str(text)),
            Some(Token::Template(parts)) => self.template(parts),
            Some(Token::Ident(name))
                if !self.no_struct
                    && name.starts_with(char::is_uppercase)
                    && self.peek() == Some(&Token::LeftBrace) =>
            {
                let owner = self.mention(Role::Use);
                self.pos += 1;
                self.struct_literal(name, owner)
            }
            Some(Token::Ident(name)) => {
                self.mention(Role::Use);
                Ok(Expr::Variable(name))
            }
            Some(Token::Match) => self.match_expr(),
            Some(Token::Fn) => self.function(String::new()),
            Some(Token::LeftBracket) => self.list_or_map(),
            Some(Token::LeftBrace) => self.record(),
            Some(Token::LeftParen) => {
                let expr = self.free_expression()?;
                self.expect(Token::RightParen)?;
                Ok(expr)
            }
            Some(token) => Err(self.error(format!("unexpected {token}"))),
            None => Err(self.error("unexpected end of input".to_string())),
        }
    }

    fn template(&mut self, parts: Vec<StringPart>) -> Result<Expr, Error> {
        let start = self.spans.get(self.pos - 1).map_or(0, |span| span.0);
        let line = self.line;
        let mut pieces = Vec::new();
        for part in parts {
            match part {
                StringPart::Text(text) if text.is_empty() => {}
                StringPart::Text(text) => pieces.push(Expr::Str(text)),
                StringPart::Code { text, at, row } => {
                    self.line = line + row;
                    let expr = self.embedded(&text, start + at)?;
                    pieces.push(on_line(expr, self.line, line));
                }
            }
        }
        self.line = line;
        Ok(Expr::Template(pieces))
    }

    fn embedded(&mut self, code: &str, base: usize) -> Result<Expr, Error> {
        let line = self.line;
        let (tokens, spans) = scan(code).map_err(|error| Error::new(line, error.message))?;
        let tokens = tokens.into_iter().map(|(token, _)| (token, line)).collect();

        let mut parser = Parser::new(tokens);
        parser.line = line;
        parser.nesting = self.nesting;
        parser.blocks = self.blocks;
        if !self.spans.is_empty() {
            parser.spans = spans
                .into_iter()
                .map(|(start, end)| (base + start, base + end))
                .collect();
        }
        let expr = parser.expression()?;
        self.height = self.height.max(parser.height);
        self.examples.append(&mut parser.examples);
        self.index.mentions.append(&mut parser.index.mentions);
        match parser.peek() {
            None => Ok(expr),
            Some(token) => Err(Error::new(
                line,
                format!("unexpected {token} inside ${{...}}"),
            )),
        }
    }

    fn identifier(&mut self) -> Result<String, Error> {
        match self.advance() {
            Some(Token::Ident(name)) => Ok(name),
            Some(token) => Err(self.error(format!("expected a name, got {token}"))),
            None => Err(self.error("expected a name, got end of input".to_string())),
        }
    }

    fn expect(&mut self, expected: Token) -> Result<(), Error> {
        match self.advance() {
            Some(token) if token == expected => Ok(()),
            Some(token) => Err(self.error(format!("expected {expected}, got {token}"))),
            None => Err(self.error(format!("expected {expected}, got end of input"))),
        }
    }

    fn error(&self, message: String) -> Error {
        let named = |at: usize| {
            self.tokens
                .get(at)
                .filter(|(token, line)| *line == self.line && message.contains(&token.to_string()))
                .and(self.columns.get(at).copied())
        };
        let column = self
            .pos
            .checked_sub(1)
            .and_then(named)
            .or_else(|| named(self.pos));
        Error::new(self.line, message).at(column)
    }

    fn record(&mut self) -> Result<Expr, Error> {
        let mut fields: Vec<(String, Expr)> = Vec::new();
        let opened = self.opened();
        loop {
            self.skip_newlines();
            if self.peek() == Some(&Token::RightBrace) {
                self.pos += 1;
                return Ok(Expr::Record(fields));
            }
            let key = match self.advance() {
                Some(Token::Ident(name) | Token::Str(name)) => name,
                Some(token) => {
                    return Err(self.error(format!("expected a field name, got {token}")));
                }
                None => return Err(self.error("record is never closed".to_string())),
            };
            if fields.iter().any(|(existing, _)| *existing == key) {
                return Err(self.error(format!("field '{key}' is listed twice")));
            }
            self.expect(Token::Colon)?;
            let value = named(self.element(opened)?, &key);
            fields.push((key, value));
            self.skip_newlines();
            match self.advance() {
                Some(Token::Comma) => {}
                Some(Token::RightBrace) => return Ok(Expr::Record(fields)),
                Some(token) => {
                    return Err(self.error(format!("expected ',' or '}}', got {token}")));
                }
                None => return Err(self.error("record is never closed".to_string())),
            }
        }
    }

    fn struct_literal(&mut self, name: String, owner: usize) -> Result<Expr, Error> {
        let mut fields: Vec<(String, Expr)> = Vec::new();
        let opened = self.opened();
        loop {
            self.skip_newlines();
            if self.peek() == Some(&Token::RightBrace) {
                self.pos += 1;
                return Ok(Expr::StructLit(name, fields));
            }
            let field = self.identifier()?;
            self.mention(Role::Member(Some(owner)));
            if fields.iter().any(|(existing, _)| *existing == field) {
                return Err(self.error(format!("field '{field}' is listed twice")));
            }
            self.expect(Token::Colon)?;
            let value = named(self.element(opened)?, &field);
            fields.push((field, value));
            self.skip_newlines();
            match self.advance() {
                Some(Token::Comma) => {}
                Some(Token::RightBrace) => return Ok(Expr::StructLit(name, fields)),
                Some(token) => {
                    return Err(self.error(format!("expected ',' or '}}', got {token}")));
                }
                None => return Err(self.error(format!("{name} {{ ... }} is never closed"))),
            }
        }
    }

    fn skip_newlines(&mut self) {
        while self.peek() == Some(&Token::Newline) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos).map(|(token, _)| token)
    }

    fn peek_next(&self) -> Option<&Token> {
        self.tokens.get(self.pos + 1).map(|(token, _)| token)
    }

    fn advance(&mut self) -> Option<Token> {
        let (token, line) = self.tokens.get(self.pos).cloned()?;
        self.line = line;
        self.pos += 1;
        Some(token)
    }
}

fn on_line(expr: Expr, line: usize, around: usize) -> Expr {
    match expr {
        Expr::Function { .. } | Expr::Match(..) => expr,
        expr if line != around => Expr::Line(line, Box::new(expr)),
        expr => expr,
    }
}

fn assigned(target: Expr, value: Expr) -> Option<Stmt> {
    match target {
        Expr::Variable(name) => Some(Stmt::Assign(name, value)),
        Expr::Index(list, index) => Some(Stmt::SetIndex(*list, *index, value)),
        Expr::Field(record, name, at) => Some(Stmt::SetField(*record, name, value, at)),
        _ => None,
    }
}

fn updated(target: Expr, op: Op, value: Expr, line: usize, id: usize) -> Option<Stmt> {
    let mut held = Vec::new();
    let mut hold = |part: &mut Expr| {
        let name = format!("update{}#{id}", held.len());
        let part = std::mem::replace(part, Expr::Variable(name.clone()));
        held.push((line, Stmt::Let(name, None, part)));
    };
    let mut target = target;
    match &mut target {
        Expr::Index(list, index) if !(repeatable(list) && repeatable(index)) => {
            hold(list);
            hold(index);
        }
        Expr::Field(record, ..) if !repeatable(record) => hold(record),
        _ => {}
    }
    let value = combined(target.clone(), op, value);
    let stmt = assigned(target, value)?;
    if held.is_empty() {
        return Some(stmt);
    }
    held.push((line, stmt));
    Some(Stmt::If(Expr::Bool(true), held, None))
}

fn repeatable(expr: &Expr) -> bool {
    match expr {
        Expr::Number(_) | Expr::Bool(_) | Expr::Str(_) | Expr::None | Expr::Variable(_) => true,
        Expr::Index(a, b) | Expr::Binary(a, _, b) => repeatable(a) && repeatable(b),
        Expr::Field(inner, ..) | Expr::Negate(inner) | Expr::Line(_, inner) => repeatable(inner),
        _ => false,
    }
}

fn combined(old: Expr, op: Op, value: Expr) -> Expr {
    if op == Op::Add && joins_text(&value) {
        return joined(old, value);
    }
    Expr::Binary(Box::new(old), op, Box::new(value))
}

fn joins_text(value: &Expr) -> bool {
    match value {
        Expr::Str(_) | Expr::Template(_) => true,
        Expr::Binary(left, Op::Add, right) => joins_text(right) || joins_text(left),
        _ => false,
    }
}

fn joined(old: Expr, value: Expr) -> Expr {
    match value {
        Expr::Binary(left, Op::Add, right) => {
            Expr::Binary(Box::new(joined(old, *left)), Op::Add, right)
        }
        value => Expr::Binary(Box::new(old), Op::Add, Box::new(value)),
    }
}

pub const MAP_OF: &str = "map_of#";

pub fn map_of(entries: Vec<Expr>) -> Expr {
    Expr::Call(Box::new(Expr::Variable(MAP_OF.to_string())), entries)
}

fn constant(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Line(_, inner) => constant(inner),
        Expr::Str(text) => Some(format!("{text:?}")),
        Expr::Number(n) => Some(n.to_string()),
        Expr::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn contract_fails(message: Expr) -> Expr {
    Expr::Call(
        Box::new(Expr::Variable("contract#".to_string())),
        vec![message],
    )
}

fn guard(condition: Expr, message: Expr, at: usize) -> Stmt {
    let fail = contract_fails(message);
    Stmt::If(condition, Vec::new(), Some(vec![(at, Stmt::Expr(fail))]))
}

pub const HOLE: &str = "reached a '?', which stands for code that is not written yet";

#[must_use]
pub fn hole_reached() -> Expr {
    contract_fails(Expr::Str(HOLE.to_string()))
}

#[must_use]
pub fn requirements(body: &Block) -> Vec<String> {
    body.iter()
        .skip_while(|(_, stmt)| matches!(stmt, Stmt::If(_, _, None)))
        .map_while(|(_, stmt)| match stmt {
            Stmt::If(_, _, Some(fail)) => match fail.as_slice() {
                [(_, Stmt::Expr(fail))] => contract_text(fail),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[must_use]
pub fn contract_text(fail: &Expr) -> Option<String> {
    let Expr::Call(callee, args) = fail else {
        return None;
    };
    let (Expr::Variable(name), [Expr::Template(parts)]) = (&**callee, args.as_slice()) else {
        return None;
    };
    let Some(Expr::Str(text)) = parts.first() else {
        return None;
    };
    (name == "contract#").then(|| {
        text.trim_start_matches('\u{1}')
            .trim_end_matches(RETURNED)
            .to_string()
    })
}

const RETURNED: &str = ", but it returned ";

pub const EFFECTS: [&str; 7] = [
    "File", "Http", "Process", "Database", "Redis", "Time", "Net",
];

pub const UNWRITTEN: &str = " has no body yet";
const UNWRITTEN_RESULT: &str = "result#";

fn unwritten(label: &str, returns: Option<Type>, line: usize) -> Block {
    let missing = contract_fails(Expr::Str(format!("\u{1}{label}{UNWRITTEN}")));
    vec![
        (
            line,
            Stmt::Let(UNWRITTEN_RESULT.to_string(), returns, missing),
        ),
        (
            line,
            Stmt::Return(Some(Expr::Variable(UNWRITTEN_RESULT.to_string()))),
        ),
    ]
}

#[must_use]
pub fn unwritten_functions(program: &Block) -> Vec<(usize, String)> {
    let line_of = |function: &Expr| {
        let Expr::Function { body, .. } = function else {
            return None;
        };
        body.iter().find_map(|(line, stmt)| {
            matches!(stmt, Stmt::Let(name, ..) if name == UNWRITTEN_RESULT).then_some(*line)
        })
    };
    let mut found = Vec::new();
    for (_, stmt) in program {
        match stmt {
            Stmt::Let(name, _, function) => {
                found.extend(line_of(function).map(|line| (line, name.clone())));
            }
            Stmt::Struct(decl) => {
                for (method, function) in &decl.methods {
                    let name = format!("{}.{method}", decl.name);
                    found.extend(line_of(function).map(|line| (line, name)));
                }
            }
            _ => {}
        }
    }
    found
}

#[must_use]
pub fn clause(otherwise: Option<&Block>) -> Option<Check> {
    let [(_, Stmt::Expr(Expr::Call(callee, args)))] = otherwise?.as_slice() else {
        return None;
    };
    let (Expr::Variable(name), [Expr::Template(parts)]) = (&**callee, args.as_slice()) else {
        return None;
    };
    if name != "contract#" {
        return None;
    }
    match parts.first() {
        Some(Expr::Str(text)) if text.starts_with('\u{1}') => Some(Check::Requires),
        _ => Some(Check::Ensures),
    }
}

fn returning(value: Option<Expr>, ensures: &[Ensures], give_back: bool, at: usize) -> Stmt {
    let mut block = vec![(
        0,
        Stmt::Let("result".to_string(), None, value.unwrap_or(Expr::None)),
    )];
    for (line, condition, text) in ensures {
        let message = Expr::Template(vec![
            Expr::Str(format!("{text}{RETURNED}")),
            Expr::Call(
                Box::new(Expr::Variable("show#".to_string())),
                vec![Expr::Variable("result".to_string())],
            ),
        ]);
        block.push((*line, guard(condition.clone(), message, at)));
    }
    if give_back {
        block.push((0, Stmt::Return(Some(Expr::Variable("result".to_string())))));
    }
    Stmt::If(Expr::Bool(true), block, None)
}

type Ensures = (usize, Expr, String);

fn with_ensures(block: Block, ensures: &[Ensures]) -> Block {
    let expr = |expr| expr_with_ensures(expr, ensures);
    block
        .into_iter()
        .map(|(line, stmt)| {
            let stmt = match stmt {
                Stmt::Return(value) => returning(value.map(expr), ensures, true, line),
                Stmt::If(condition, then, otherwise) => Stmt::If(
                    expr(condition),
                    with_ensures(then, ensures),
                    otherwise.map(|block| with_ensures(block, ensures)),
                ),
                Stmt::While(condition, body) => {
                    Stmt::While(expr(condition), with_ensures(body, ensures))
                }
                Stmt::For(name, items, body) => {
                    Stmt::For(name, expr(items), with_ensures(body, ensures))
                }
                Stmt::Let(name, ty, value) => Stmt::Let(name, ty, expr(value)),
                Stmt::Assign(name, value) => Stmt::Assign(name, expr(value)),
                Stmt::SetIndex(target, index, value) => {
                    Stmt::SetIndex(expr(target), expr(index), expr(value))
                }
                Stmt::SetField(target, field, value, at) => {
                    Stmt::SetField(expr(target), field, expr(value), at)
                }
                Stmt::Expr(value) => Stmt::Expr(expr(value)),
                other => other,
            };
            (line, lined(stmt, line))
        })
        .collect()
}

fn expr_with_ensures(expr: Expr, ensures: &[Ensures]) -> Expr {
    let inner = |expr: Box<Expr>| Box::new(expr_with_ensures(*expr, ensures));
    let all = |exprs: Vec<Expr>| {
        exprs
            .into_iter()
            .map(|expr| expr_with_ensures(expr, ensures))
            .collect()
    };
    let fields = |fields: Vec<(String, Expr)>| {
        fields
            .into_iter()
            .map(|(name, expr)| (name, expr_with_ensures(expr, ensures)))
            .collect()
    };
    match expr {
        Expr::Match(subject, arms) => Expr::Match(
            inner(subject),
            arms.into_iter()
                .map(|arm| Arm {
                    guard: arm.guard.map(|guard| expr_with_ensures(guard, ensures)),
                    body: match arm.body {
                        ArmBody::Block(block) => ArmBody::Block(with_ensures(block, ensures)),
                        ArmBody::Expr(expr) => ArmBody::Expr(expr_with_ensures(expr, ensures)),
                    },
                    ..arm
                })
                .collect(),
        ),
        Expr::Template(parts) => Expr::Template(all(parts)),
        Expr::List(items) => Expr::List(all(items)),
        Expr::Index(target, index) => Expr::Index(inner(target), inner(index)),
        Expr::Record(entries) => Expr::Record(fields(entries)),
        Expr::Field(target, name, at) => Expr::Field(inner(target), name, at),
        Expr::OptionalField(target, name, at) => Expr::OptionalField(inner(target), name, at),
        Expr::Negate(value) => Expr::Negate(inner(value)),
        Expr::Not(value) => Expr::Not(inner(value)),
        Expr::Binary(left, op, right) => Expr::Binary(inner(left), op, inner(right)),
        Expr::Call(callee, args) => Expr::Call(inner(callee), all(args)),
        Expr::StructLit(name, entries) => Expr::StructLit(name, fields(entries)),
        Expr::Line(line, value) => Expr::Line(line, inner(value)),
        Expr::Named(name, value) => Expr::Named(name, inner(value)),
        other => other,
    }
}

fn lined(stmt: Stmt, line: usize) -> Stmt {
    match stmt {
        Stmt::If(condition, then, otherwise) => Stmt::If(
            condition,
            relined(then, line),
            otherwise.map(|block| relined(block, line)),
        ),
        other => other,
    }
}

fn relined(block: Block, line: usize) -> Block {
    block
        .into_iter()
        .map(|(at, stmt)| {
            let at = if at == 0 { line } else { at };
            (at, lined(stmt, at))
        })
        .collect()
}

fn named(expr: Expr, new_name: &str) -> Expr {
    match expr {
        Expr::Function {
            name,
            type_params,
            params,
            param_types,
            defaults,
            returns,
            uses,
            costs,
            body,
        } if name.is_empty() => Expr::Function {
            name: new_name.to_string(),
            type_params,
            params,
            param_types,
            defaults,
            returns,
            uses,
            costs,
            body,
        },
        other => other,
    }
}
