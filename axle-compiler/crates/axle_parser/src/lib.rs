use axle_lexer::{lex, Token, TokenKind};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub offset: usize,
    pub length: usize,
}

impl Span {
    fn cover(first: Span, last: Span) -> Self {
        Self {
            offset: first.offset,
            length: last.offset + last.length - first.offset,
        }
    }

    fn end(self) -> usize {
        self.offset + self.length
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub imports: Vec<ImportDecl>,
    pub structs: Vec<StructDecl>,
    pub functions: Vec<Function>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportDecl {
    /// The quoted path literal, including its double quotes.
    pub path: Span,
    pub alias: Option<Span>,
    pub is_module: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDecl {
    pub name: Span,
    pub is_public: bool,
    pub fields: Vec<StructField>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructField {
    pub name: Span,
    pub ty: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub name: Span,
    pub is_public: bool,
    pub is_async: bool,
    pub parameters: Vec<Parameter>,
    pub return_type: TypeRef,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: Span,
    pub ty: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeRef {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind {
    Int,
    Bool,
    String,
    Named(Span),
    Array {
        element: Box<TypeRef>,
        length: usize,
    },
    Vector {
        element: Box<TypeRef>,
    },
    Task {
        result: Box<TypeRef>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatementKind {
    Let {
        name: Span,
        declared_type: Option<TypeRef>,
        initializer: Expr,
    },
    Assignment {
        name: Span,
        value: Expr,
    },
    FieldAssignment {
        base: Span,
        field: Span,
        value: Expr,
    },
    IndexAssignment {
        base: Span,
        index: Expr,
        value: Expr,
    },
    PathAssignment {
        base: Span,
        accesses: Vec<AssignmentAccess>,
        value: Expr,
    },
    Print {
        value: Expr,
    },
    If {
        condition: Expr,
        then_block: Block,
        else_block: Option<Block>,
    },
    While {
        condition: Expr,
        body: Block,
    },
    Return {
        value: Expr,
    },
    Expression {
        expression: Expr,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentAccess {
    Field(Span),
    Index(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    IntegerLiteral {
        literal: Span,
    },
    StringLiteral {
        literal: Span,
    },
    BoolLiteral(bool),
    Variable {
        name: Span,
    },
    FieldAccess {
        base: Box<Expr>,
        field: Span,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    ArrayLiteral {
        elements: Vec<Expr>,
    },
    StructLiteral {
        name: Span,
        fields: Vec<FieldInitializer>,
    },
    Call {
        name: Span,
        arguments: Vec<Expr>,
    },
    Unary {
        operator: UnaryOperator,
        operand: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        operator: BinaryOperator,
        right: Box<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldInitializer {
    pub name: Span,
    pub value: Expr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    Negate,
    Not,
    Await,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub kind: ParseErrorKind,
    pub span: Span,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseErrorKind {
    Lexical(TokenKind),
    UnexpectedToken {
        expected: &'static str,
        found: TokenKind,
    },
    InvalidArrayLength,
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ParseErrorKind::Lexical(kind) => write!(formatter, "lexical error: {kind:?}"),
            ParseErrorKind::UnexpectedToken { expected, found } => {
                write!(formatter, "expected {expected}, found {found:?}")
            }
            ParseErrorKind::InvalidArrayLength => {
                formatter.write_str("array length must be a positive integer")
            }
        }
    }
}

impl std::error::Error for ParseError {}

pub fn parse(source: &str) -> Result<Program, ParseError> {
    let tokens = lex(source);
    for token in &tokens {
        if matches!(
            token.kind,
            TokenKind::UnknownCharacter | TokenKind::UnterminatedString
        ) {
            return Err(ParseError {
                kind: ParseErrorKind::Lexical(token.kind),
                span: token_span(token),
                line: token.line,
                column: token.column,
            });
        }
    }

    Parser::new(&tokens, source).parse_program()
}

struct Parser<'a> {
    tokens: &'a [Token],
    source: &'a str,
    current: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token], source: &'a str) -> Self {
        Self {
            tokens,
            source,
            current: 0,
        }
    }

    fn parse_program(mut self) -> Result<Program, ParseError> {
        let mut imports = Vec::new();
        let mut structs = Vec::new();
        let mut functions = Vec::new();
        while !self.is_at_end() {
            match self.current_token().kind {
                TokenKind::Import => imports.push(self.parse_import()?),
                TokenKind::Mod => imports.push(self.parse_module()?),
                TokenKind::Struct => structs.push(self.parse_struct(false)?),
                TokenKind::Fn => functions.push(self.parse_function(false, false)?),
                TokenKind::Async => functions.push(self.parse_async_function(false)?),
                TokenKind::Pub => {
                    self.advance();
                    match self.current_token().kind {
                        TokenKind::Struct => structs.push(self.parse_struct(true)?),
                        TokenKind::Fn => functions.push(self.parse_function(true, false)?),
                        TokenKind::Async => functions.push(self.parse_async_function(true)?),
                        _ => return Err(self.unexpected("`fn` or `struct` after `pub`")),
                    }
                }
                _ => return Err(self.unexpected("top-level declaration")),
            }
        }

        let start = imports
            .first()
            .map(|declaration| declaration.span.offset)
            .into_iter()
            .chain(structs.first().map(|declaration| declaration.span.offset))
            .chain(functions.first().map(|function| function.span.offset))
            .min()
            .unwrap_or(0);
        let end = imports
            .last()
            .map(|declaration| declaration.span.end())
            .into_iter()
            .chain(structs.last().map(|declaration| declaration.span.end()))
            .chain(functions.last().map(|function| function.span.end()))
            .max()
            .unwrap_or(start);

        Ok(Program {
            imports,
            structs,
            functions,
            span: Span {
                offset: start,
                length: end - start,
            },
        })
    }

    fn parse_import(&mut self) -> Result<ImportDecl, ParseError> {
        let start = self.expect(TokenKind::Import, "`import`")?;
        let path = self.expect(TokenKind::StringLiteral, "import path string")?;
        let alias = if self.take_if(TokenKind::As) {
            Some(token_span(
                &self.expect(TokenKind::Identifier, "module alias")?,
            ))
        } else {
            None
        };
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(ImportDecl {
            path: token_span(&path),
            alias,
            is_module: false,
            span: Span::cover(token_span(&start), token_span(&end)),
        })
    }

    fn parse_module(&mut self) -> Result<ImportDecl, ParseError> {
        let start = self.expect(TokenKind::Mod, "`mod`")?;
        let name = self.expect(TokenKind::Identifier, "module name")?;
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        let name = token_span(&name);
        Ok(ImportDecl {
            path: name,
            alias: Some(name),
            is_module: true,
            span: Span::cover(token_span(&start), token_span(&end)),
        })
    }

    fn parse_struct(&mut self, is_public: bool) -> Result<StructDecl, ParseError> {
        let start = self.expect(TokenKind::Struct, "`struct`")?;
        let name = self.expect(TokenKind::Identifier, "struct name")?;
        self.expect(TokenKind::LeftBrace, "`{`")?;

        let mut fields = Vec::new();
        while !self.check(TokenKind::RightBrace) && !self.is_at_end() {
            let field_name = self.expect(TokenKind::Identifier, "field name")?;
            self.expect(TokenKind::Colon, "`:`")?;
            let ty = self.parse_type()?;
            fields.push(StructField {
                name: token_span(&field_name),
                span: Span::cover(token_span(&field_name), ty.span),
                ty,
            });
            if !self.take_if(TokenKind::Comma) {
                break;
            }
        }

        let end = self.expect(TokenKind::RightBrace, "`}`")?;
        Ok(StructDecl {
            name: token_span(&name),
            is_public,
            fields,
            span: Span::cover(token_span(&start), token_span(&end)),
        })
    }

    fn parse_async_function(&mut self, is_public: bool) -> Result<Function, ParseError> {
        self.expect(TokenKind::Async, "`async`")?;
        self.parse_function(is_public, true)
    }

    fn parse_function(&mut self, is_public: bool, is_async: bool) -> Result<Function, ParseError> {
        let start = self.expect(TokenKind::Fn, "`fn`")?;
        let name = self.expect(TokenKind::Identifier, "function name")?;
        self.expect(TokenKind::LeftParen, "`(`")?;

        let mut parameters = Vec::new();
        if !self.check(TokenKind::RightParen) {
            loop {
                parameters.push(self.parse_parameter()?);
                if !self.take_if(TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(TokenKind::RightParen, "`)`")?;
        self.expect(TokenKind::Arrow, "`->`")?;
        let return_type = self.parse_type()?;
        let body = self.parse_block()?;

        Ok(Function {
            name: token_span(&name),
            is_public,
            is_async,
            parameters,
            return_type,
            span: Span::cover(token_span(&start), body.span),
            body,
        })
    }

    fn parse_parameter(&mut self) -> Result<Parameter, ParseError> {
        let name = self.expect(TokenKind::Identifier, "parameter name")?;
        self.expect(TokenKind::Colon, "`:`")?;
        let ty = self.parse_type()?;
        Ok(Parameter {
            name: token_span(&name),
            span: Span::cover(token_span(&name), ty.span),
            ty,
        })
    }

    fn parse_type(&mut self) -> Result<TypeRef, ParseError> {
        let token = self.current_token();
        if token.kind == TokenKind::Identifier
            && matches!(token.text(self.source), "vec" | "task")
            && self.peek_token(1).kind == TokenKind::Less
        {
            let start = self.advance();
            self.advance();
            let element = self.parse_type()?;
            let end = self.expect(TokenKind::Greater, "`>`")?;
            return Ok(TypeRef {
                kind: if start.text(self.source) == "vec" {
                    TypeKind::Vector {
                        element: Box::new(element),
                    }
                } else {
                    TypeKind::Task {
                        result: Box::new(element),
                    }
                },
                span: Span::cover(token_span(&start), token_span(&end)),
            });
        }
        if token.kind == TokenKind::LeftBracket {
            let start = self.advance();
            let element = self.parse_type()?;
            self.expect(TokenKind::Semicolon, "`;`")?;
            let length_token = self.expect(TokenKind::IntLiteral, "array length")?;
            let length = length_token
                .text(self.source)
                .parse::<usize>()
                .ok()
                .filter(|length| *length > 0)
                .ok_or_else(|| ParseError {
                    kind: ParseErrorKind::InvalidArrayLength,
                    span: token_span(&length_token),
                    line: length_token.line,
                    column: length_token.column,
                })?;
            let end = self.expect(TokenKind::RightBracket, "`]`")?;
            return Ok(TypeRef {
                kind: TypeKind::Array {
                    element: Box::new(element),
                    length,
                },
                span: Span::cover(token_span(&start), token_span(&end)),
            });
        }

        let kind = match token.kind {
            TokenKind::Int => TypeKind::Int,
            TokenKind::Bool => TypeKind::Bool,
            TokenKind::String => TypeKind::String,
            TokenKind::Identifier => {
                let name = self.parse_qualified_name()?;
                return Ok(TypeRef {
                    kind: TypeKind::Named(name),
                    span: name,
                });
            }
            _ => {
                return Err(self.unexpected(
                    "type (`int`, `bool`, `string`, `[element; length]`, or a struct name)",
                ));
            }
        };
        self.advance();
        Ok(TypeRef {
            kind,
            span: token_span(&token),
        })
    }

    fn parse_block(&mut self) -> Result<Block, ParseError> {
        let start = self.expect(TokenKind::LeftBrace, "`{`")?;
        let mut statements = Vec::new();
        while !self.check(TokenKind::RightBrace) && !self.is_at_end() {
            statements.push(self.parse_statement()?);
        }
        let end = self.expect(TokenKind::RightBrace, "`}`")?;

        Ok(Block {
            statements,
            span: Span::cover(token_span(&start), token_span(&end)),
        })
    }

    fn parse_statement(&mut self) -> Result<Statement, ParseError> {
        match self.current_token().kind {
            TokenKind::Let => self.parse_let_statement(),
            TokenKind::Print => self.parse_print_statement(),
            TokenKind::If => self.parse_if_statement(),
            TokenKind::While => self.parse_while_statement(),
            TokenKind::Return => self.parse_return_statement(),
            TokenKind::Identifier if self.peek_token(1).kind == TokenKind::Equal => {
                self.parse_assignment()
            }
            TokenKind::Identifier if self.path_assignment_ahead() => self.parse_path_assignment(),
            _ => self.parse_expression_statement(),
        }
    }

    fn parse_let_statement(&mut self) -> Result<Statement, ParseError> {
        let start = self.advance();
        let name = self.expect(TokenKind::Identifier, "binding name")?;
        let declared_type = if self.take_if(TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Equal, "`=`")?;
        let initializer = self.parse_expression()?;
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Statement {
            span: Span::cover(token_span(&start), token_span(&end)),
            kind: StatementKind::Let {
                name: token_span(&name),
                declared_type,
                initializer,
            },
        })
    }

    fn parse_assignment(&mut self) -> Result<Statement, ParseError> {
        let name = self.expect(TokenKind::Identifier, "binding name")?;
        let start = token_span(&name);
        self.expect(TokenKind::Equal, "`=`")?;
        let value = self.parse_expression()?;
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Statement {
            span: Span::cover(start, token_span(&end)),
            kind: StatementKind::Assignment { name: start, value },
        })
    }

    fn parse_path_assignment(&mut self) -> Result<Statement, ParseError> {
        let base = self.expect(TokenKind::Identifier, "binding name")?;
        let start = token_span(&base);
        let mut accesses = Vec::new();
        while matches!(
            self.current_token().kind,
            TokenKind::Dot | TokenKind::LeftBracket
        ) {
            if self.take_if(TokenKind::Dot) {
                let field = self.expect(TokenKind::Identifier, "field name")?;
                accesses.push(AssignmentAccess::Field(token_span(&field)));
            } else {
                self.expect(TokenKind::LeftBracket, "`[`")?;
                let index = self.parse_expression()?;
                self.expect(TokenKind::RightBracket, "`]`")?;
                accesses.push(AssignmentAccess::Index(index));
            }
        }
        self.expect(TokenKind::Equal, "`=`")?;
        let value = self.parse_expression()?;
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        let kind = if accesses.len() == 1 {
            match accesses.pop().expect("one access exists") {
                AssignmentAccess::Field(field) => StatementKind::FieldAssignment {
                    base: start,
                    field,
                    value,
                },
                AssignmentAccess::Index(index) => StatementKind::IndexAssignment {
                    base: start,
                    index,
                    value,
                },
            }
        } else {
            StatementKind::PathAssignment {
                base: start,
                accesses,
                value,
            }
        };
        Ok(Statement {
            span: Span::cover(start, token_span(&end)),
            kind,
        })
    }

    fn path_assignment_ahead(&self) -> bool {
        if !matches!(
            self.peek_token(1).kind,
            TokenKind::Dot | TokenKind::LeftBracket
        ) {
            return false;
        }

        let mut distance = 1usize;
        loop {
            match self.peek_token(distance).kind {
                TokenKind::Dot => {
                    if self.peek_token(distance + 1).kind != TokenKind::Identifier {
                        return false;
                    }
                    distance += 2;
                }
                TokenKind::LeftBracket => {
                    let mut depth = 0usize;
                    loop {
                        match self.peek_token(distance).kind {
                            TokenKind::LeftBracket => {
                                depth += 1;
                                distance += 1;
                            }
                            TokenKind::RightBracket => {
                                depth -= 1;
                                distance += 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            TokenKind::Eof => return false,
                            _ => distance += 1,
                        }
                    }
                }
                TokenKind::Equal => return true,
                _ => return false,
            }
        }
    }

    fn parse_print_statement(&mut self) -> Result<Statement, ParseError> {
        let start = self.advance();
        self.expect(TokenKind::LeftParen, "`(`")?;
        let value = self.parse_expression()?;
        self.expect(TokenKind::RightParen, "`)`")?;
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Statement {
            span: Span::cover(token_span(&start), token_span(&end)),
            kind: StatementKind::Print { value },
        })
    }

    fn parse_if_statement(&mut self) -> Result<Statement, ParseError> {
        let start = self.advance();
        self.expect(TokenKind::LeftParen, "`(`")?;
        let condition = self.parse_expression()?;
        self.expect(TokenKind::RightParen, "`)`")?;
        let then_block = self.parse_block()?;
        let else_block = if self.take_if(TokenKind::Else) {
            Some(self.parse_block()?)
        } else {
            None
        };
        let end = else_block
            .as_ref()
            .map_or(then_block.span, |block| block.span);

        Ok(Statement {
            span: Span::cover(token_span(&start), end),
            kind: StatementKind::If {
                condition,
                then_block,
                else_block,
            },
        })
    }

    fn parse_while_statement(&mut self) -> Result<Statement, ParseError> {
        let start = self.advance();
        self.expect(TokenKind::LeftParen, "`(`")?;
        let condition = self.parse_expression()?;
        self.expect(TokenKind::RightParen, "`)`")?;
        let body = self.parse_block()?;
        Ok(Statement {
            span: Span::cover(token_span(&start), body.span),
            kind: StatementKind::While { condition, body },
        })
    }

    fn parse_return_statement(&mut self) -> Result<Statement, ParseError> {
        let start = self.advance();
        let value = self.parse_expression()?;
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Statement {
            span: Span::cover(token_span(&start), token_span(&end)),
            kind: StatementKind::Return { value },
        })
    }

    fn parse_expression_statement(&mut self) -> Result<Statement, ParseError> {
        let expression = self.parse_expression()?;
        let end = self.expect(TokenKind::Semicolon, "`;`")?;
        Ok(Statement {
            span: Span::cover(expression.span, token_span(&end)),
            kind: StatementKind::Expression { expression },
        })
    }

    fn parse_expression(&mut self) -> Result<Expr, ParseError> {
        self.parse_logical_or()
    }

    fn parse_logical_or(&mut self) -> Result<Expr, ParseError> {
        self.parse_binary_chain(Self::parse_logical_and, &[TokenKind::OrOr])
    }

    fn parse_logical_and(&mut self) -> Result<Expr, ParseError> {
        self.parse_binary_chain(Self::parse_equality, &[TokenKind::AndAnd])
    }

    fn parse_equality(&mut self) -> Result<Expr, ParseError> {
        self.parse_binary_chain(
            Self::parse_comparison,
            &[TokenKind::EqualEqual, TokenKind::BangEqual],
        )
    }

    fn parse_comparison(&mut self) -> Result<Expr, ParseError> {
        self.parse_binary_chain(
            Self::parse_additive,
            &[
                TokenKind::Less,
                TokenKind::LessEqual,
                TokenKind::Greater,
                TokenKind::GreaterEqual,
            ],
        )
    }

    fn parse_additive(&mut self) -> Result<Expr, ParseError> {
        self.parse_binary_chain(
            Self::parse_multiplicative,
            &[TokenKind::Plus, TokenKind::Minus],
        )
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, ParseError> {
        self.parse_binary_chain(
            Self::parse_unary,
            &[TokenKind::Star, TokenKind::Slash, TokenKind::Percent],
        )
    }

    fn parse_binary_chain(
        &mut self,
        next: fn(&mut Self) -> Result<Expr, ParseError>,
        operators: &[TokenKind],
    ) -> Result<Expr, ParseError> {
        let mut expression = next(self)?;
        while operators.contains(&self.current_token().kind) {
            let operator_token = self.advance();
            let operator = binary_operator(operator_token.kind);
            let right = next(self)?;
            let span = Span::cover(expression.span, right.span);
            expression = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(expression),
                    operator,
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(expression)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        let token = self.current_token();
        let operator = match token.kind {
            TokenKind::Bang => UnaryOperator::Not,
            TokenKind::Minus => UnaryOperator::Negate,
            TokenKind::Await => UnaryOperator::Await,
            _ => return self.parse_primary(),
        };
        self.advance();
        let operand = self.parse_unary()?;
        Ok(Expr {
            span: Span::cover(token_span(&token), operand.span),
            kind: ExprKind::Unary {
                operator,
                operand: Box::new(operand),
            },
        })
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        let mut expression = self.parse_atom()?;
        loop {
            match self.current_token().kind {
                TokenKind::Dot => {
                    self.advance();
                    let field = self.expect(TokenKind::Identifier, "field name")?;
                    let span = Span::cover(expression.span, token_span(&field));
                    expression = Expr {
                        kind: ExprKind::FieldAccess {
                            base: Box::new(expression),
                            field: token_span(&field),
                        },
                        span,
                    };
                }
                TokenKind::LeftBracket => {
                    self.advance();
                    let index = self.parse_expression()?;
                    let end = self.expect(TokenKind::RightBracket, "`]`")?;
                    let span = Span::cover(expression.span, token_span(&end));
                    expression = Expr {
                        kind: ExprKind::Index {
                            base: Box::new(expression),
                            index: Box::new(index),
                        },
                        span,
                    };
                }
                _ => break,
            }
        }
        Ok(expression)
    }

    fn parse_atom(&mut self) -> Result<Expr, ParseError> {
        let token = self.current_token();
        match token.kind {
            TokenKind::LeftBracket => {
                let start = self.advance();
                let mut elements = Vec::new();
                if !self.check(TokenKind::RightBracket) {
                    loop {
                        elements.push(self.parse_expression()?);
                        if !self.take_if(TokenKind::Comma) {
                            break;
                        }
                        if self.check(TokenKind::RightBracket) {
                            break;
                        }
                    }
                }
                let end = self.expect(TokenKind::RightBracket, "`]`")?;
                Ok(Expr {
                    kind: ExprKind::ArrayLiteral { elements },
                    span: Span::cover(token_span(&start), token_span(&end)),
                })
            }
            TokenKind::IntLiteral => {
                self.advance();
                let literal = token_span(&token);
                Ok(Expr {
                    kind: ExprKind::IntegerLiteral { literal },
                    span: literal,
                })
            }
            TokenKind::StringLiteral => {
                self.advance();
                let literal = token_span(&token);
                Ok(Expr {
                    kind: ExprKind::StringLiteral { literal },
                    span: literal,
                })
            }
            TokenKind::True | TokenKind::False => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::BoolLiteral(token.kind == TokenKind::True),
                    span: token_span(&token),
                })
            }
            TokenKind::Identifier => self.parse_identifier_expression(),
            TokenKind::LeftParen => {
                let start = self.advance();
                let mut expression = self.parse_expression()?;
                let end = self.expect(TokenKind::RightParen, "`)`")?;
                expression.span = Span::cover(token_span(&start), token_span(&end));
                Ok(expression)
            }
            _ => Err(self.unexpected("expression")),
        }
    }

    fn parse_identifier_expression(&mut self) -> Result<Expr, ParseError> {
        let name_span = self.parse_qualified_name()?;

        if self.take_if(TokenKind::LeftBrace) {
            let mut fields = Vec::new();
            if !self.check(TokenKind::RightBrace) {
                loop {
                    let field_name = self.expect(TokenKind::Identifier, "field name")?;
                    self.expect(TokenKind::Colon, "`:`")?;
                    let value = self.parse_expression()?;
                    fields.push(FieldInitializer {
                        name: token_span(&field_name),
                        value,
                    });
                    if !self.take_if(TokenKind::Comma) {
                        break;
                    }
                }
            }
            let end = self.expect(TokenKind::RightBrace, "`}`")?;
            return Ok(Expr {
                kind: ExprKind::StructLiteral {
                    name: name_span,
                    fields,
                },
                span: Span::cover(name_span, token_span(&end)),
            });
        }

        if !self.take_if(TokenKind::LeftParen) {
            return Ok(Expr {
                kind: ExprKind::Variable { name: name_span },
                span: name_span,
            });
        }

        let mut arguments = Vec::new();
        if !self.check(TokenKind::RightParen) {
            loop {
                arguments.push(self.parse_expression()?);
                if !self.take_if(TokenKind::Comma) {
                    break;
                }
            }
        }
        let end = self.expect(TokenKind::RightParen, "`)`")?;
        Ok(Expr {
            kind: ExprKind::Call {
                name: name_span,
                arguments,
            },
            span: Span::cover(name_span, token_span(&end)),
        })
    }

    fn parse_qualified_name(&mut self) -> Result<Span, ParseError> {
        let first = self.expect(TokenKind::Identifier, "identifier")?;
        let mut span = token_span(&first);
        while self.take_if(TokenKind::DoubleColon) {
            let next = self.expect(TokenKind::Identifier, "identifier after `::`")?;
            span = Span::cover(span, token_span(&next));
        }
        Ok(span)
    }

    fn expect(&mut self, kind: TokenKind, expected: &'static str) -> Result<Token, ParseError> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            Err(self.unexpected(expected))
        }
    }

    fn unexpected(&self, expected: &'static str) -> ParseError {
        let token = self.current_token();
        ParseError {
            kind: ParseErrorKind::UnexpectedToken {
                expected,
                found: token.kind,
            },
            span: token_span(&token),
            line: token.line,
            column: token.column,
        }
    }

    fn take_if(&mut self, kind: TokenKind) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn check(&self, kind: TokenKind) -> bool {
        self.current_token().kind == kind
    }

    fn is_at_end(&self) -> bool {
        self.check(TokenKind::Eof)
    }

    fn current_token(&self) -> Token {
        self.tokens[self.current]
    }

    fn peek_token(&self, distance: usize) -> Token {
        self.tokens[(self.current + distance).min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let token = self.current_token();
        if token.kind != TokenKind::Eof {
            self.current += 1;
        }
        token
    }
}

fn token_span(token: &Token) -> Span {
    Span {
        offset: token.offset,
        length: token.length,
    }
}

fn binary_operator(kind: TokenKind) -> BinaryOperator {
    match kind {
        TokenKind::Plus => BinaryOperator::Add,
        TokenKind::Minus => BinaryOperator::Subtract,
        TokenKind::Star => BinaryOperator::Multiply,
        TokenKind::Slash => BinaryOperator::Divide,
        TokenKind::Percent => BinaryOperator::Remainder,
        TokenKind::EqualEqual => BinaryOperator::Equal,
        TokenKind::BangEqual => BinaryOperator::NotEqual,
        TokenKind::Less => BinaryOperator::Less,
        TokenKind::LessEqual => BinaryOperator::LessEqual,
        TokenKind::Greater => BinaryOperator::Greater,
        TokenKind::GreaterEqual => BinaryOperator::GreaterEqual,
        TokenKind::AndAnd => BinaryOperator::And,
        TokenKind::OrOr => BinaryOperator::Or,
        _ => unreachable!("only expression operators reach this function"),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse, AssignmentAccess, BinaryOperator, ExprKind, ParseErrorKind, StatementKind};

    #[test]
    fn parses_async_functions_and_await_expressions() {
        let program = parse(
            "async fn work() -> int { let value = await sleep(1); return value; }
             fn main() -> int { let task = work(); let value = await task; return value; }",
        )
        .unwrap();
        assert!(program.functions[0].is_async);
        assert!(!program.functions[1].is_async);
        assert!(matches!(
            &program.functions[0].body.statements[0].kind,
            StatementKind::Let { initializer, .. }
                if matches!(
                    initializer.kind,
                    ExprKind::Unary {
                        operator: super::UnaryOperator::Await,
                        ..
                    }
                )
        ));
    }

    #[test]
    fn parses_every_example_program() {
        for source in [
            include_str!("../../../../examples/hello.axl"),
            include_str!("../../../../examples/factorial.axl"),
            include_str!("../../../../examples/fizzbuzz.axl"),
        ] {
            parse(source).expect("example should parse");
        }
    }

    #[test]
    fn parses_functions_statements_and_calls() {
        let program = parse(
            "fn main(value: int) -> int {
                let result = double(value);
                result = result + 1;
                print(result);
                if (true) { return result; } else { return 0; }
            }",
        )
        .unwrap();

        assert_eq!(program.functions.len(), 1);
        let statements = &program.functions[0].body.statements;
        assert!(matches!(statements[0].kind, StatementKind::Let { .. }));
        assert!(matches!(
            statements[1].kind,
            StatementKind::Assignment { .. }
        ));
        assert!(matches!(statements[2].kind, StatementKind::Print { .. }));
        assert!(matches!(statements[3].kind, StatementKind::If { .. }));
    }

    #[test]
    fn parses_operator_precedence_and_left_associativity() {
        let program = parse("fn main() -> int { return 1 + 2 * 3 == 7 || false; }").unwrap();
        let StatementKind::Return { value } = &program.functions[0].body.statements[0].kind else {
            panic!("expected return statement");
        };

        let ExprKind::Binary {
            operator: BinaryOperator::Or,
            left,
            ..
        } = &value.kind
        else {
            panic!("expected logical-or expression");
        };
        let ExprKind::Binary {
            operator: BinaryOperator::Equal,
            left,
            ..
        } = &left.kind
        else {
            panic!("expected equality expression");
        };
        let ExprKind::Binary {
            operator: BinaryOperator::Add,
            right,
            ..
        } = &left.kind
        else {
            panic!("expected addition expression");
        };
        assert!(matches!(
            right.kind,
            ExprKind::Binary {
                operator: BinaryOperator::Multiply,
                ..
            }
        ));

        let program = parse("fn main() -> int { return 10 - 3 - 2; }").unwrap();
        let StatementKind::Return { value } = &program.functions[0].body.statements[0].kind else {
            panic!("expected return statement");
        };
        let ExprKind::Binary {
            operator: BinaryOperator::Subtract,
            left,
            right,
        } = &value.kind
        else {
            panic!("expected subtraction expression");
        };
        assert!(matches!(
            left.kind,
            ExprKind::Binary {
                operator: BinaryOperator::Subtract,
                ..
            }
        ));
        assert!(matches!(right.kind, ExprKind::IntegerLiteral { .. }));
    }

    #[test]
    fn preserves_literal_spans_inside_parentheses() {
        let source = "fn main() -> int { return (42); }";
        let program = parse(source).unwrap();
        let StatementKind::Return { value } = &program.functions[0].body.statements[0].kind else {
            panic!("expected return statement");
        };
        let ExprKind::IntegerLiteral { literal } = &value.kind else {
            panic!("expected integer literal");
        };
        assert_eq!(
            &source[literal.offset..literal.offset + literal.length],
            "42"
        );
        assert_eq!(
            &source[value.span.offset..value.span.offset + value.span.length],
            "(42)"
        );
    }

    #[test]
    fn parses_struct_declarations_literals_access_and_assignment() {
        let program = parse(
            "struct Point { x: int, y: int }
             fn main() -> int {
                 let p = Point { y: 2, x: 1 };
                 p.x = p.y + 3;
                 return p.x;
             }",
        )
        .unwrap();

        assert_eq!(program.structs.len(), 1);
        assert_eq!(program.structs[0].fields.len(), 2);

        let statements = &program.functions[0].body.statements;
        let StatementKind::Let { initializer, .. } = &statements[0].kind else {
            panic!("expected let statement");
        };
        let ExprKind::StructLiteral { fields, .. } = &initializer.kind else {
            panic!("expected struct literal");
        };
        assert_eq!(fields.len(), 2);
        assert!(matches!(
            statements[1].kind,
            StatementKind::FieldAssignment { .. }
        ));

        let StatementKind::Return { value } = &statements[2].kind else {
            panic!("expected return statement");
        };
        assert!(matches!(value.kind, ExprKind::FieldAccess { .. }));
    }

    #[test]
    fn parses_array_types_literals_indexing_and_assignment() {
        let program = parse(
            "fn main() -> int {
                 let xs: [int; 3] = [1, 2, 3];
                 xs[1] = xs[0] + xs[2];
                 return xs[1];
             }",
        )
        .unwrap();

        let statements = &program.functions[0].body.statements;
        let StatementKind::Let {
            declared_type: Some(declared_type),
            initializer,
            ..
        } = &statements[0].kind
        else {
            panic!("expected let with a declared array type");
        };
        assert!(matches!(
            declared_type.kind,
            super::TypeKind::Array { length: 3, .. }
        ));
        let ExprKind::ArrayLiteral { elements } = &initializer.kind else {
            panic!("expected array literal");
        };
        assert_eq!(elements.len(), 3);

        let StatementKind::IndexAssignment { index, .. } = &statements[1].kind else {
            panic!("expected index assignment");
        };
        assert!(matches!(index.kind, ExprKind::IntegerLiteral { .. }));

        let StatementKind::Return { value } = &statements[2].kind else {
            panic!("expected return statement");
        };
        assert!(matches!(value.kind, ExprKind::Index { .. }));
    }

    #[test]
    fn parses_nested_lvalue_assignments() {
        let program = parse(
            "fn main() -> int {
                 let a = 0;
                 a.b[1].c[0] = 5;
                 a[0][1] = 2;
                 return 0;
             }",
        )
        .unwrap();

        let statements = &program.functions[0].body.statements;
        let StatementKind::PathAssignment { accesses, .. } = &statements[1].kind else {
            panic!("expected a path assignment");
        };
        assert!(matches!(accesses[0], AssignmentAccess::Field(_)));
        assert!(matches!(accesses[1], AssignmentAccess::Index(_)));
        assert!(matches!(accesses[2], AssignmentAccess::Field(_)));
        assert!(matches!(accesses[3], AssignmentAccess::Index(_)));

        let StatementKind::PathAssignment { accesses, .. } = &statements[2].kind else {
            panic!("expected a path assignment");
        };
        assert!(matches!(accesses[0], AssignmentAccess::Index(_)));
        assert!(matches!(accesses[1], AssignmentAccess::Index(_)));
    }

    #[test]
    fn rejects_zero_length_array_types() {
        let error = parse("fn main() -> int { let xs: [int; 0] = [1]; return 0; }").unwrap_err();
        assert_eq!(error.kind, ParseErrorKind::InvalidArrayLength);
    }

    #[test]
    fn parses_imports_before_declarations() {
        let source = "import \"lib/math.axl\" as math;\nmod text;\nfn main() -> int { return 0; }";
        let program = parse(source).unwrap();
        assert_eq!(program.imports.len(), 2);
        assert_eq!(
            &source[program.imports[0].path.offset
                ..program.imports[0].path.offset + program.imports[0].path.length],
            "\"lib/math.axl\""
        );
        assert_eq!(
            &source[program.imports[0].alias.unwrap().offset
                ..program.imports[0].alias.unwrap().offset
                    + program.imports[0].alias.unwrap().length],
            "math"
        );
        assert!(program.imports[1].is_module);
        assert_eq!(program.functions.len(), 1);
    }

    #[test]
    fn reports_lexical_and_syntax_errors_at_their_positions() {
        let lexical_error = parse("fn main() -> int {\n    @\n}").unwrap_err();
        assert_eq!(
            lexical_error.kind,
            ParseErrorKind::Lexical(axle_lexer::TokenKind::UnknownCharacter)
        );
        assert_eq!((lexical_error.line, lexical_error.column), (2, 5));

        let syntax_error = parse("fn main() -> int {\n    return 1\n}").unwrap_err();
        assert!(matches!(
            syntax_error.kind,
            ParseErrorKind::UnexpectedToken { .. }
        ));
        assert_eq!((syntax_error.line, syntax_error.column), (3, 1));
    }
}
