use axle_parser::{
    BinaryOperator, Block, Expr, ExprKind, Program, Span, Statement, StatementKind, TypeKind,
    TypeRef, UnaryOperator,
};
use axle_types::{FunctionId, LocalId, SymbolId, Type, TypeInfo};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrProgram {
    pub functions: Vec<IrFunction>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrFunction {
    pub id: FunctionId,
    pub name: Span,
    pub parameters: Vec<IrParameter>,
    pub return_type: Type,
    pub body: IrBlock,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrParameter {
    pub id: LocalId,
    pub name: Span,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrBlock {
    pub statements: Vec<IrStatement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrStatement {
    pub kind: IrStatementKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrStatementKind {
    Let {
        local: LocalId,
        initializer: IrExpr,
    },
    Assignment {
        local: LocalId,
        value: IrExpr,
    },
    Print {
        value: IrExpr,
    },
    If {
        condition: IrExpr,
        then_block: IrBlock,
        else_block: Option<IrBlock>,
    },
    While {
        condition: IrExpr,
        body: IrBlock,
    },
    Return {
        value: IrExpr,
    },
    Expression {
        expression: IrExpr,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrExpr {
    pub kind: IrExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrExprKind {
    IntegerLiteral {
        literal: Span,
    },
    StringLiteral {
        literal: Span,
    },
    BoolLiteral(bool),
    Local(LocalId),
    Call {
        function: FunctionId,
        arguments: Vec<IrExpr>,
    },
    Unary {
        operator: IrUnaryOperator,
        operand: Box<IrExpr>,
    },
    Binary {
        left: Box<IrExpr>,
        operator: IrBinaryOperator,
        right: Box<IrExpr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrUnaryOperator {
    Negate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrBinaryOperator {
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
pub struct LowerError {
    pub span: Span,
    pub message: &'static str,
}

impl fmt::Display for LowerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} at byte {}", self.message, self.span.offset)
    }
}

impl std::error::Error for LowerError {}

pub fn lower(program: &Program, type_info: &TypeInfo) -> Result<IrProgram, LowerError> {
    let functions = program
        .functions
        .iter()
        .enumerate()
        .map(|(index, function)| {
            let id = function_id(type_info, function.name)?;
            if id.0 != index {
                return Err(LowerError {
                    span: function.name,
                    message: "function resolution does not match declaration order",
                });
            }

            let parameters = function
                .parameters
                .iter()
                .map(|parameter| {
                    Ok(IrParameter {
                        id: local_id(type_info, parameter.name)?,
                        name: parameter.name,
                        ty: lower_type(parameter.ty),
                        span: parameter.span,
                    })
                })
                .collect::<Result<_, LowerError>>()?;

            Ok(IrFunction {
                id,
                name: function.name,
                parameters,
                return_type: lower_type(function.return_type),
                body: lower_block(&function.body, type_info)?,
                span: function.span,
            })
        })
        .collect::<Result<_, LowerError>>()?;

    Ok(IrProgram {
        functions,
        span: program.span,
    })
}

fn lower_block(block: &Block, type_info: &TypeInfo) -> Result<IrBlock, LowerError> {
    let statements = block
        .statements
        .iter()
        .map(|statement| lower_statement(statement, type_info))
        .collect::<Result<_, _>>()?;
    Ok(IrBlock {
        statements,
        span: block.span,
    })
}

fn lower_statement(statement: &Statement, type_info: &TypeInfo) -> Result<IrStatement, LowerError> {
    let kind = match &statement.kind {
        StatementKind::Let { name, initializer } => IrStatementKind::Let {
            local: local_id(type_info, *name)?,
            initializer: lower_expression(initializer, type_info)?,
        },
        StatementKind::Assignment { name, value } => IrStatementKind::Assignment {
            local: local_id(type_info, *name)?,
            value: lower_expression(value, type_info)?,
        },
        StatementKind::Print { value } => IrStatementKind::Print {
            value: lower_expression(value, type_info)?,
        },
        StatementKind::If {
            condition,
            then_block,
            else_block,
        } => IrStatementKind::If {
            condition: lower_expression(condition, type_info)?,
            then_block: lower_block(then_block, type_info)?,
            else_block: else_block
                .as_ref()
                .map(|block| lower_block(block, type_info))
                .transpose()?,
        },
        StatementKind::While { condition, body } => IrStatementKind::While {
            condition: lower_expression(condition, type_info)?,
            body: lower_block(body, type_info)?,
        },
        StatementKind::Return { value } => IrStatementKind::Return {
            value: lower_expression(value, type_info)?,
        },
        StatementKind::Expression { expression } => IrStatementKind::Expression {
            expression: lower_expression(expression, type_info)?,
        },
    };
    Ok(IrStatement {
        kind,
        span: statement.span,
    })
}

fn lower_expression(expression: &Expr, type_info: &TypeInfo) -> Result<IrExpr, LowerError> {
    let kind = match &expression.kind {
        ExprKind::IntegerLiteral { literal } => IrExprKind::IntegerLiteral { literal: *literal },
        ExprKind::StringLiteral { literal } => IrExprKind::StringLiteral { literal: *literal },
        ExprKind::BoolLiteral(value) => IrExprKind::BoolLiteral(*value),
        ExprKind::Variable { name } => IrExprKind::Local(local_id(type_info, *name)?),
        ExprKind::Call { name, arguments } => IrExprKind::Call {
            function: function_id(type_info, *name)?,
            arguments: arguments
                .iter()
                .map(|argument| lower_expression(argument, type_info))
                .collect::<Result<_, _>>()?,
        },
        ExprKind::Unary { operator, operand } => IrExprKind::Unary {
            operator: lower_unary_operator(*operator),
            operand: Box::new(lower_expression(operand, type_info)?),
        },
        ExprKind::Binary {
            left,
            operator,
            right,
        } => IrExprKind::Binary {
            left: Box::new(lower_expression(left, type_info)?),
            operator: lower_binary_operator(*operator),
            right: Box::new(lower_expression(right, type_info)?),
        },
    };
    let ty = type_info
        .expression_types
        .get(&expression.span)
        .copied()
        .ok_or(LowerError {
            span: expression.span,
            message: "missing expression type information",
        })?;
    Ok(IrExpr {
        kind,
        ty,
        span: expression.span,
    })
}

fn function_id(type_info: &TypeInfo, span: Span) -> Result<FunctionId, LowerError> {
    match type_info.symbols.get(&span) {
        Some(SymbolId::Function(id)) => Ok(*id),
        Some(SymbolId::Local(_)) => Err(LowerError {
            span,
            message: "expected a function resolution",
        }),
        None => Err(LowerError {
            span,
            message: "missing function resolution",
        }),
    }
}

fn local_id(type_info: &TypeInfo, span: Span) -> Result<LocalId, LowerError> {
    match type_info.symbols.get(&span) {
        Some(SymbolId::Local(id)) => Ok(*id),
        Some(SymbolId::Function(_)) => Err(LowerError {
            span,
            message: "expected a local resolution",
        }),
        None => Err(LowerError {
            span,
            message: "missing local resolution",
        }),
    }
}

fn lower_type(type_ref: TypeRef) -> Type {
    match type_ref.kind {
        TypeKind::Int => Type::Int,
        TypeKind::Bool => Type::Bool,
        TypeKind::String => Type::String,
    }
}

fn lower_unary_operator(operator: UnaryOperator) -> IrUnaryOperator {
    match operator {
        UnaryOperator::Negate => IrUnaryOperator::Negate,
        UnaryOperator::Not => IrUnaryOperator::Not,
    }
}

fn lower_binary_operator(operator: BinaryOperator) -> IrBinaryOperator {
    match operator {
        BinaryOperator::Add => IrBinaryOperator::Add,
        BinaryOperator::Subtract => IrBinaryOperator::Subtract,
        BinaryOperator::Multiply => IrBinaryOperator::Multiply,
        BinaryOperator::Divide => IrBinaryOperator::Divide,
        BinaryOperator::Remainder => IrBinaryOperator::Remainder,
        BinaryOperator::Equal => IrBinaryOperator::Equal,
        BinaryOperator::NotEqual => IrBinaryOperator::NotEqual,
        BinaryOperator::Less => IrBinaryOperator::Less,
        BinaryOperator::LessEqual => IrBinaryOperator::LessEqual,
        BinaryOperator::Greater => IrBinaryOperator::Greater,
        BinaryOperator::GreaterEqual => IrBinaryOperator::GreaterEqual,
        BinaryOperator::And => IrBinaryOperator::And,
        BinaryOperator::Or => IrBinaryOperator::Or,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axle_parser::parse;
    use axle_types::check;

    fn lower_source(source: &str) -> IrProgram {
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        lower(&program, &type_info).expect("source should lower")
    }

    #[test]
    fn lowers_resolved_calls_and_scoped_locals() {
        let ir = lower_source(
            "fn caller(value: int) -> int { let result = callee(value); return result; }\
             fn callee(value: int) -> int { return value + 1; }",
        );

        assert_eq!(ir.functions[0].id, FunctionId(0));
        assert_eq!(ir.functions[1].id, FunctionId(1));
        assert_eq!(ir.functions[0].parameters[0].id, LocalId(0));

        let IrStatementKind::Let {
            local,
            initializer:
                IrExpr {
                    kind: IrExprKind::Call { function, .. },
                    ty,
                    ..
                },
        } = &ir.functions[0].body.statements[0].kind
        else {
            panic!("expected local initialized by a function call");
        };
        assert_eq!(*local, LocalId(1));
        assert_eq!(*function, FunctionId(1));
        assert_eq!(*ty, Type::Int);

        let IrStatementKind::Return {
            value:
                IrExpr {
                    kind: IrExprKind::Local(returned),
                    ..
                },
        } = &ir.functions[0].body.statements[1].kind
        else {
            panic!("expected return of a resolved local");
        };
        assert_eq!(*returned, LocalId(1));
    }

    #[test]
    fn keeps_literal_spans_and_structured_control_flow() {
        let source = "fn main() -> int { let value = (42); if (true) { value = value + 1; } else { print(\"no\"); } while (value < 50) { value = value + 1; } return value; }";
        let ir = lower_source(source);
        let statements = &ir.functions[0].body.statements;

        let IrStatementKind::Let {
            initializer:
                IrExpr {
                    kind: IrExprKind::IntegerLiteral { literal },
                    ..
                },
            ..
        } = statements[0].kind
        else {
            panic!("expected an integer literal initializer");
        };
        assert_eq!(
            &source[literal.offset..literal.offset + literal.length],
            "42"
        );

        assert!(matches!(statements[1].kind, IrStatementKind::If { .. }));
        assert!(matches!(statements[2].kind, IrStatementKind::While { .. }));
        assert!(matches!(statements[3].kind, IrStatementKind::Return { .. }));
    }

    #[test]
    fn reports_missing_resolution_metadata_without_panicking() {
        let source = "fn main() -> int { return 1; }";
        let program = parse(source).expect("source should parse");

        let error = lower(&program, &TypeInfo::default()).expect_err("metadata is missing");
        assert_eq!(error.span, program.functions[0].name);
        assert_eq!(error.message, "missing function resolution");
    }
}
