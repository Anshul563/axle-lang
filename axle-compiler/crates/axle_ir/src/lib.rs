use axle_parser::{
    AssignmentAccess, BinaryOperator, Block, Expr, ExprKind, Program, Span, Statement, StatementKind,
    TypeRef, UnaryOperator,
};
use axle_types::{
    ArrayId, Builtin, FunctionId, LocalId, StructId, SymbolId, TaskId, Type, TypeInfo, VectorId,
};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrProgram {
    pub structs: Vec<IrStruct>,
    pub arrays: Vec<IrArray>,
    pub vectors: Vec<IrVector>,
    pub tasks: Vec<IrTask>,
    pub functions: Vec<IrFunction>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrStruct {
    pub id: StructId,
    pub name: Span,
    pub fields: Vec<IrStructField>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrStructField {
    pub name: Span,
    pub ty: Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrArray {
    pub id: ArrayId,
    pub element: Type,
    pub length: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrVector {
    pub id: VectorId,
    pub element: Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrTask {
    pub id: TaskId,
    pub result: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrFunction {
    pub id: FunctionId,
    pub name: Span,
    pub parameters: Vec<IrParameter>,
    pub return_type: Type,
    pub is_async: bool,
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
    FieldAssignment {
        local: LocalId,
        field: usize,
        value: IrExpr,
    },
    IndexAssignment {
        local: LocalId,
        index: IrExpr,
        value: IrExpr,
    },
    PathAssignment {
        local: LocalId,
        accesses: Vec<IrAssignmentAccess>,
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
pub enum IrAssignmentAccess {
    Field {
        field: usize,
        ty: Type,
    },
    Index {
        index: IrExpr,
        ty: Type,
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
    FieldAccess {
        base: Box<IrExpr>,
        field: usize,
    },
    Index {
        base: Box<IrExpr>,
        index: Box<IrExpr>,
    },
    ArrayLiteral {
        elements: Vec<IrExpr>,
    },
    StructLiteral {
        struct_id: StructId,
        fields: Vec<IrExpr>,
    },
    Length {
        value: Box<IrExpr>,
    },
    Substring {
        text: Box<IrExpr>,
        start: Box<IrExpr>,
        length: Box<IrExpr>,
    },
    IndexOf {
        text: Box<IrExpr>,
        needle: Box<IrExpr>,
    },
    VectorLiteral {
        vector_id: VectorId,
        elements: Vec<IrExpr>,
    },
    Push {
        vector: Box<IrExpr>,
        value: Box<IrExpr>,
    },
    Pop {
        vector: Box<IrExpr>,
    },
    TaskBuiltin {
        builtin: TaskBuiltin,
        argument: Box<IrExpr>,
    },
    Await {
        task: Box<IrExpr>,
    },
    ServiceBuiltin {
        builtin: ServiceBuiltin,
        arguments: Vec<IrExpr>,
        handler: Option<FunctionId>,
    },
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
pub enum TaskBuiltin {
    Spawn,
    Run,
    Sleep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceBuiltin {
    Log,
    TimeMonotonic,
    TimeUnix,
    TimeSleep,
    JsonParse,
    JsonSerialize,
    JsonObject,
    JsonArray,
    JsonString,
    JsonNumber,
    JsonBool,
    JsonObjectSet,
    JsonObjectGet,
    JsonArrayAppend,
    JsonArrayGet,
    MapNew,
    MapSet,
    MapGet,
    MapRemove,
    MapSize,
    SetNew,
    SetAdd,
    SetContains,
    SetRemove,
    SetSize,
    HttpRouterNew,
    HttpRouterAdd,
    HttpServe,
    HttpRequestMethod,
    HttpRequestPath,
    HttpRequestBody,
    HttpRequestHeader,
    HttpResponseStatus,
    HttpResponseBody,
    HttpResponseHeader,
    BuilderNew,
    BuilderAppend,
    BuilderToString,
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
    let structs = program
        .structs
        .iter()
        .enumerate()
        .map(|(index, declaration)| {
            let id = StructId(index);
            let fields = declaration
                .fields
                .iter()
                .map(|field| {
                    Ok(IrStructField {
                        name: field.name,
                        ty: lower_type(type_info, &field.ty)?,
                    })
                })
                .collect::<Result<_, LowerError>>()?;
            Ok(IrStruct {
                id,
                name: declaration.name,
                fields,
            })
        })
        .collect::<Result<_, LowerError>>()?;

    let arrays = type_info
        .arrays
        .iter()
        .enumerate()
        .map(|(index, array)| IrArray {
            id: ArrayId(index),
            element: array.element,
            length: array.length,
        })
        .collect();
    let vectors = type_info
        .vectors
        .iter()
        .enumerate()
        .map(|(index, vector)| IrVector {
            id: VectorId(index),
            element: vector.element,
        })
        .collect();
    let tasks = type_info
        .tasks
        .iter()
        .enumerate()
        .map(|(index, task)| IrTask {
            id: TaskId(index),
            result: task.result,
        })
        .collect();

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
                        ty: lower_type(type_info, &parameter.ty)?,
                        span: parameter.span,
                    })
                })
                .collect::<Result<_, LowerError>>()?;

            Ok(IrFunction {
                id,
                name: function.name,
                parameters,
                return_type: lower_type(type_info, &function.return_type)?,
                is_async: function.is_async,
                body: lower_block(&function.body, type_info)?,
                span: function.span,
            })
        })
        .collect::<Result<_, LowerError>>()?;

    Ok(IrProgram {
        structs,
        arrays,
        vectors,
        tasks,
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
        StatementKind::Let {
            name, initializer, ..
        } => IrStatementKind::Let {
            local: local_id(type_info, *name)?,
            initializer: lower_expression(initializer, type_info)?,
        },
        StatementKind::Assignment { name, value } => IrStatementKind::Assignment {
            local: local_id(type_info, *name)?,
            value: lower_expression(value, type_info)?,
        },
        StatementKind::FieldAssignment { base, field, value } => IrStatementKind::FieldAssignment {
            local: local_id(type_info, *base)?,
            field: field_index(type_info, *field)?,
            value: lower_expression(value, type_info)?,
        },
        StatementKind::IndexAssignment { base, index, value } => IrStatementKind::IndexAssignment {
            local: local_id(type_info, *base)?,
            index: lower_expression(index, type_info)?,
            value: lower_expression(value, type_info)?,
        },
        StatementKind::PathAssignment {
            base,
            accesses,
            value,
        } => {
            let local = local_id(type_info, *base)?;
            let base_type = type_info
                .expression_types
                .get(base)
                .copied()
                .ok_or(LowerError {
                    span: *base,
                    message: "missing assignment target type",
                })?;
            let accesses = lower_assignment_accesses(accesses, base_type, type_info)?;
            IrStatementKind::PathAssignment {
                local,
                accesses,
                value: lower_expression(value, type_info)?,
            }
        }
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

fn lower_assignment_accesses(
    accesses: &[AssignmentAccess],
    base_type: Type,
    type_info: &TypeInfo,
) -> Result<Vec<IrAssignmentAccess>, LowerError> {
    let mut current = base_type;
    let mut lowered = Vec::with_capacity(accesses.len());
    for access in accesses {
        match access {
            AssignmentAccess::Field(field) => {
                let (struct_id, field_index) = field_resolution(type_info, *field)?;
                let field_type = type_info
                    .structs
                    .get(struct_id.0)
                    .and_then(|definition| definition.fields.get(field_index))
                    .map(|definition| definition.ty)
                    .ok_or(LowerError {
                        span: *field,
                        message: "missing struct field type",
                    })?;
                lowered.push(IrAssignmentAccess::Field {
                    field: field_index,
                    ty: field_type,
                });
                current = field_type;
            }
            AssignmentAccess::Index(index) => {
                let lowered_index = lower_expression(index, type_info)?;
                let element_type = match current {
                    Type::Array(id) => type_info.arrays.get(id.0).map(|array| array.element),
                    Type::Vector(id) => type_info.vectors.get(id.0).map(|vector| vector.element),
                    _ => None,
                }
                .ok_or(LowerError {
                    span: index.span,
                    message: "index assignment base is not an array or vector",
                })?;
                lowered.push(IrAssignmentAccess::Index {
                    index: lowered_index,
                    ty: element_type,
                });
                current = element_type;
            }
        }
    }
    Ok(lowered)
}

fn lower_expression(expression: &Expr, type_info: &TypeInfo) -> Result<IrExpr, LowerError> {
    let kind = match &expression.kind {
        ExprKind::IntegerLiteral { literal } => IrExprKind::IntegerLiteral { literal: *literal },
        ExprKind::StringLiteral { literal } => IrExprKind::StringLiteral { literal: *literal },
        ExprKind::BoolLiteral(value) => IrExprKind::BoolLiteral(*value),
        ExprKind::Variable { name } => IrExprKind::Local(local_id(type_info, *name)?),
        ExprKind::FieldAccess { base, field } => IrExprKind::FieldAccess {
            base: Box::new(lower_expression(base, type_info)?),
            field: field_index(type_info, *field)?,
        },
        ExprKind::Index { base, index } => IrExprKind::Index {
            base: Box::new(lower_expression(base, type_info)?),
            index: Box::new(lower_expression(index, type_info)?),
        },
        ExprKind::ArrayLiteral { elements } => IrExprKind::ArrayLiteral {
            elements: elements
                .iter()
                .map(|element| lower_expression(element, type_info))
                .collect::<Result<_, _>>()?,
        },
        ExprKind::StructLiteral { name, fields } => {
            let struct_id = struct_id(type_info, *name)?;
            let field_count = type_info
                .structs
                .get(struct_id.0)
                .map_or(0, |definition| definition.fields.len());
            let mut lowered = vec![None; field_count];
            for initializer in fields {
                let (declared_struct, index) = field_resolution(type_info, initializer.name)?;
                if declared_struct != struct_id {
                    return Err(LowerError {
                        span: initializer.name,
                        message: "field initializer resolves to a different struct",
                    });
                }
                let value = lower_expression(&initializer.value, type_info)?;
                lowered[index] = Some(value);
            }
            let fields = lowered
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .ok_or(LowerError {
                    span: *name,
                    message: "struct literal is missing a field initializer",
                })?;
            IrExprKind::StructLiteral { struct_id, fields }
        }
        ExprKind::Call { name, arguments } => {
            if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(Builtin::Length))
            ) {
                let Some(argument) = arguments.first() else {
                    return Err(LowerError {
                        span: *name,
                        message: "builtin `len` is missing its argument",
                    });
                };
                IrExprKind::Length {
                    value: Box::new(lower_expression(argument, type_info)?),
                }
            } else if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(Builtin::Substring))
            ) {
                if arguments.len() != 3 {
                    return Err(LowerError {
                        span: *name,
                        message: "builtin `substring` must have exactly 3 arguments",
                    });
                }
                IrExprKind::Substring {
                    text: Box::new(lower_expression(&arguments[0], type_info)?),
                    start: Box::new(lower_expression(&arguments[1], type_info)?),
                    length: Box::new(lower_expression(&arguments[2], type_info)?),
                }
            } else if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(Builtin::IndexOf))
            ) {
                if arguments.len() != 2 {
                    return Err(LowerError {
                        span: *name,
                        message: "builtin `index_of` must have exactly 2 arguments",
                    });
                }
                IrExprKind::IndexOf {
                    text: Box::new(lower_expression(&arguments[0], type_info)?),
                    needle: Box::new(lower_expression(&arguments[1], type_info)?),
                }
            } else if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(Builtin::Vector))
            ) {
                let Type::Vector(vector_id) = type_info
                    .expression_types
                    .get(&expression.span)
                    .copied()
                    .ok_or(LowerError {
                        span: expression.span,
                        message: "vector literal is missing its expression type",
                    })?
                else {
                    return Err(LowerError {
                        span: expression.span,
                        message: "vector builtin returned a non-vector type",
                    });
                };
                IrExprKind::VectorLiteral {
                    vector_id,
                    elements: arguments
                        .iter()
                        .map(|argument| lower_expression(argument, type_info))
                        .collect::<Result<_, _>>()?,
                }
            } else if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(Builtin::Push))
            ) {
                if arguments.len() != 2 {
                    return Err(LowerError {
                        span: *name,
                        message: "builtin `push` must have exactly 2 arguments",
                    });
                }
                IrExprKind::Push {
                    vector: Box::new(lower_expression(&arguments[0], type_info)?),
                    value: Box::new(lower_expression(&arguments[1], type_info)?),
                }
            } else if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(Builtin::Pop))
            ) {
                if arguments.len() != 1 {
                    return Err(LowerError {
                        span: *name,
                        message: "builtin `pop` must have exactly 1 argument",
                    });
                }
                IrExprKind::Pop {
                    vector: Box::new(lower_expression(&arguments[0], type_info)?),
                }
            } else if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(Builtin::Spawn | Builtin::Run | Builtin::Sleep))
            ) {
                if arguments.len() != 1 {
                    return Err(LowerError {
                        span: *name,
                        message: "task builtin must have exactly 1 argument",
                    });
                }
                let builtin = match type_info.symbols.get(name) {
                    Some(SymbolId::Builtin(Builtin::Spawn)) => TaskBuiltin::Spawn,
                    Some(SymbolId::Builtin(Builtin::Run)) => TaskBuiltin::Run,
                    Some(SymbolId::Builtin(Builtin::Sleep)) => TaskBuiltin::Sleep,
                    _ => unreachable!(),
                };
                IrExprKind::TaskBuiltin {
                    builtin,
                    argument: Box::new(lower_expression(&arguments[0], type_info)?),
                }
            } else if matches!(
                type_info.symbols.get(name),
                Some(SymbolId::Builtin(
                    Builtin::Log
                    | Builtin::TimeMonotonic
                    | Builtin::TimeUnix
                    | Builtin::TimeSleep
                    | Builtin::JsonParse
                    | Builtin::JsonSerialize
                    | Builtin::JsonObject
                    | Builtin::JsonArray
                    | Builtin::JsonString
                    | Builtin::JsonNumber
                    | Builtin::JsonBool
                    | Builtin::JsonObjectSet
                    | Builtin::JsonObjectGet
                    | Builtin::JsonArrayAppend
                    | Builtin::JsonArrayGet
                    | Builtin::MapNew
                    | Builtin::MapSet
                    | Builtin::MapGet
                    | Builtin::MapRemove
                    | Builtin::MapSize
                    | Builtin::SetNew
                    | Builtin::SetAdd
                    | Builtin::SetContains
                    | Builtin::SetRemove
                    | Builtin::SetSize
                    | Builtin::HttpRouterNew
                    | Builtin::HttpRouterAdd
                    | Builtin::HttpServe
                    | Builtin::HttpRequestMethod
                    | Builtin::HttpRequestPath
                    | Builtin::HttpRequestBody
                    | Builtin::HttpRequestHeader
                    | Builtin::HttpResponseStatus
                    | Builtin::HttpResponseBody
                    | Builtin::HttpResponseHeader
                    | Builtin::BuilderNew
                    | Builtin::BuilderAppend
                    | Builtin::BuilderToString
                ))
            ) {
                let builtin = match type_info.symbols.get(name) {
                    Some(SymbolId::Builtin(Builtin::Log)) => ServiceBuiltin::Log,
                    Some(SymbolId::Builtin(Builtin::TimeMonotonic)) => ServiceBuiltin::TimeMonotonic,
                    Some(SymbolId::Builtin(Builtin::TimeUnix)) => ServiceBuiltin::TimeUnix,
                    Some(SymbolId::Builtin(Builtin::TimeSleep)) => ServiceBuiltin::TimeSleep,
                    Some(SymbolId::Builtin(Builtin::JsonParse)) => ServiceBuiltin::JsonParse,
                    Some(SymbolId::Builtin(Builtin::JsonSerialize)) => ServiceBuiltin::JsonSerialize,
                    Some(SymbolId::Builtin(Builtin::JsonObject)) => ServiceBuiltin::JsonObject,
                    Some(SymbolId::Builtin(Builtin::JsonArray)) => ServiceBuiltin::JsonArray,
                    Some(SymbolId::Builtin(Builtin::JsonString)) => ServiceBuiltin::JsonString,
                    Some(SymbolId::Builtin(Builtin::JsonNumber)) => ServiceBuiltin::JsonNumber,
                    Some(SymbolId::Builtin(Builtin::JsonBool)) => ServiceBuiltin::JsonBool,
                    Some(SymbolId::Builtin(Builtin::JsonObjectSet)) => ServiceBuiltin::JsonObjectSet,
                    Some(SymbolId::Builtin(Builtin::JsonObjectGet)) => ServiceBuiltin::JsonObjectGet,
                    Some(SymbolId::Builtin(Builtin::JsonArrayAppend)) => ServiceBuiltin::JsonArrayAppend,
                    Some(SymbolId::Builtin(Builtin::JsonArrayGet)) => ServiceBuiltin::JsonArrayGet,
                    Some(SymbolId::Builtin(Builtin::MapNew)) => ServiceBuiltin::MapNew,
                    Some(SymbolId::Builtin(Builtin::MapSet)) => ServiceBuiltin::MapSet,
                    Some(SymbolId::Builtin(Builtin::MapGet)) => ServiceBuiltin::MapGet,
                    Some(SymbolId::Builtin(Builtin::MapRemove)) => ServiceBuiltin::MapRemove,
                    Some(SymbolId::Builtin(Builtin::MapSize)) => ServiceBuiltin::MapSize,
                    Some(SymbolId::Builtin(Builtin::SetNew)) => ServiceBuiltin::SetNew,
                    Some(SymbolId::Builtin(Builtin::SetAdd)) => ServiceBuiltin::SetAdd,
                    Some(SymbolId::Builtin(Builtin::SetContains)) => ServiceBuiltin::SetContains,
                    Some(SymbolId::Builtin(Builtin::SetRemove)) => ServiceBuiltin::SetRemove,
                    Some(SymbolId::Builtin(Builtin::SetSize)) => ServiceBuiltin::SetSize,
                    Some(SymbolId::Builtin(Builtin::HttpRouterNew)) => ServiceBuiltin::HttpRouterNew,
                    Some(SymbolId::Builtin(Builtin::HttpRouterAdd)) => ServiceBuiltin::HttpRouterAdd,
                    Some(SymbolId::Builtin(Builtin::HttpServe)) => ServiceBuiltin::HttpServe,
                    Some(SymbolId::Builtin(Builtin::HttpRequestMethod)) => ServiceBuiltin::HttpRequestMethod,
                    Some(SymbolId::Builtin(Builtin::HttpRequestPath)) => ServiceBuiltin::HttpRequestPath,
                    Some(SymbolId::Builtin(Builtin::HttpRequestBody)) => ServiceBuiltin::HttpRequestBody,
                    Some(SymbolId::Builtin(Builtin::HttpRequestHeader)) => ServiceBuiltin::HttpRequestHeader,
                    Some(SymbolId::Builtin(Builtin::HttpResponseStatus)) => ServiceBuiltin::HttpResponseStatus,
                    Some(SymbolId::Builtin(Builtin::HttpResponseBody)) => ServiceBuiltin::HttpResponseBody,
                    Some(SymbolId::Builtin(Builtin::HttpResponseHeader)) => ServiceBuiltin::HttpResponseHeader,
                    Some(SymbolId::Builtin(Builtin::BuilderNew)) => ServiceBuiltin::BuilderNew,
                    Some(SymbolId::Builtin(Builtin::BuilderAppend)) => ServiceBuiltin::BuilderAppend,
                    Some(SymbolId::Builtin(Builtin::BuilderToString)) => ServiceBuiltin::BuilderToString,
                    _ => unreachable!(),
                };
                let handler = if builtin == ServiceBuiltin::HttpRouterAdd {
                    let span = arguments[3].span;
                    match type_info.symbols.get(&span) {
                        Some(SymbolId::Function(id)) => Some(*id),
                        _ => None,
                    }
                } else {
                    None
                };
                let arguments = arguments
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| builtin != ServiceBuiltin::HttpRouterAdd || *index != 3)
                    .map(|(_, argument)| argument)
                    .map(|argument| lower_expression(argument, type_info))
                    .collect::<Result<_, _>>()?;
                IrExprKind::ServiceBuiltin {
                    builtin,
                    arguments,
                    handler,
                }
            } else {
                IrExprKind::Call {
                    function: function_id(type_info, *name)?,
                    arguments: arguments
                        .iter()
                        .map(|argument| lower_expression(argument, type_info))
                        .collect::<Result<_, _>>()?,
                }
            }
        }
        ExprKind::Unary { operator, operand } if *operator == UnaryOperator::Await => {
            IrExprKind::Await {
                task: Box::new(lower_expression(operand, type_info)?),
            }
        }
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
        Some(SymbolId::Builtin(_) | SymbolId::Local(_) | SymbolId::Struct(_)) => Err(LowerError {
            span,
            message: "expected a function resolution",
        }),
        None => Err(LowerError {
            span,
            message: "missing function resolution",
        }),
    }
}

fn struct_id(type_info: &TypeInfo, span: Span) -> Result<StructId, LowerError> {
    match type_info.symbols.get(&span) {
        Some(SymbolId::Struct(id)) => Ok(*id),
        Some(SymbolId::Function(_) | SymbolId::Builtin(_) | SymbolId::Local(_)) => {
            Err(LowerError {
                span,
                message: "expected a struct resolution",
            })
        }
        None => Err(LowerError {
            span,
            message: "missing struct resolution",
        }),
    }
}

fn field_resolution(type_info: &TypeInfo, span: Span) -> Result<(StructId, usize), LowerError> {
    type_info
        .field_resolutions
        .get(&span)
        .copied()
        .ok_or(LowerError {
            span,
            message: "missing struct field resolution",
        })
}

fn field_index(type_info: &TypeInfo, span: Span) -> Result<usize, LowerError> {
    Ok(field_resolution(type_info, span)?.1)
}

fn local_id(type_info: &TypeInfo, span: Span) -> Result<LocalId, LowerError> {
    match type_info.symbols.get(&span) {
        Some(SymbolId::Local(id)) => Ok(*id),
        Some(SymbolId::Function(_) | SymbolId::Builtin(_) | SymbolId::Struct(_)) => {
            Err(LowerError {
                span,
                message: "expected a local resolution",
            })
        }
        None => Err(LowerError {
            span,
            message: "missing local resolution",
        }),
    }
}

fn lower_type(type_info: &TypeInfo, type_ref: &TypeRef) -> Result<Type, LowerError> {
    type_info
        .type_refs
        .get(&type_ref.span)
        .copied()
        .ok_or(LowerError {
            span: type_ref.span,
            message: "missing resolved type information",
        })
}

fn lower_unary_operator(operator: UnaryOperator) -> IrUnaryOperator {
    match operator {
        UnaryOperator::Negate => IrUnaryOperator::Negate,
        UnaryOperator::Not => IrUnaryOperator::Not,
        UnaryOperator::Await => unreachable!("await is lowered separately"),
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

    #[test]
    fn lowers_struct_declarations_literals_and_field_operations() {
        let ir = lower_source(
            "struct Point { x: int, y: bool }
             fn main() -> int {
                 let p = Point { y: true, x: 1 };
                 p.x = p.x + 1;
                 return p.x;
             }",
        );

        assert_eq!(ir.structs.len(), 1);
        assert_eq!(ir.structs[0].fields[0].ty, Type::Int);
        assert_eq!(ir.structs[0].fields[1].ty, Type::Bool);

        let statements = &ir.functions[0].body.statements;
        let IrStatementKind::Let {
            initializer:
                IrExpr {
                    kind: IrExprKind::StructLiteral { struct_id, fields },
                    ty,
                    ..
                },
            ..
        } = &statements[0].kind
        else {
            panic!("expected a struct literal initializer");
        };
        assert_eq!(*struct_id, StructId(0));
        assert_eq!(*ty, Type::Struct(StructId(0)));
        assert_eq!(fields.len(), 2);
        // Fields are reordered into declaration order.
        assert!(matches!(fields[0].kind, IrExprKind::IntegerLiteral { .. }));
        assert!(matches!(fields[1].kind, IrExprKind::BoolLiteral(true)));

        assert!(matches!(
            statements[1].kind,
            IrStatementKind::FieldAssignment { field: 0, .. }
        ));
        let IrStatementKind::Return {
            value:
                IrExpr {
                    kind: IrExprKind::FieldAccess { field: 0, .. },
                    ty: Type::Int,
                    ..
                },
        } = &statements[2].kind
        else {
            panic!("expected a field access return value");
        };
    }

    #[test]
    fn lowers_array_types_literals_indexing_and_assignment() {
        let ir = lower_source(
            "fn main() -> int {
                 let xs: [int; 3] = [1, 2, 3];
                 xs[1] = xs[0] + xs[2];
                 return xs[1];
             }",
        );

        assert_eq!(ir.arrays.len(), 1);
        assert_eq!(ir.arrays[0].element, Type::Int);
        assert_eq!(ir.arrays[0].length, 3);

        let statements = &ir.functions[0].body.statements;
        let IrStatementKind::Let {
            initializer:
                IrExpr {
                    kind: IrExprKind::ArrayLiteral { elements },
                    ty: Type::Array(array_id),
                    ..
                },
            ..
        } = &statements[0].kind
        else {
            panic!("expected an array literal initializer");
        };
        assert_eq!(*array_id, super::ArrayId(0));
        assert_eq!(elements.len(), 3);

        let IrStatementKind::IndexAssignment { index, .. } = &statements[1].kind else {
            panic!("expected an index assignment");
        };
        assert!(matches!(index.kind, IrExprKind::IntegerLiteral { .. }));

        let IrStatementKind::Return {
            value:
                IrExpr {
                    kind: IrExprKind::Index { .. },
                    ty: Type::Int,
                    ..
                },
        } = &statements[2].kind
        else {
            panic!("expected an index return value");
        };
    }

    #[test]
    fn lowers_nested_assignment_paths() {
        let ir = lower_source(
            "struct Inner { value: int }
             struct Outer { inner: Inner, cells: [Inner; 2] }
             fn main() -> int {
                 let outer = Outer {
                     inner: Inner { value: 1 },
                     cells: [Inner { value: 2 }, Inner { value: 3 }]
                 };
                 outer.cells[1].value = 5;
                 return 0;
             }",
        );

        let statements = &ir.functions[0].body.statements;
        let IrStatementKind::PathAssignment {
            local,
            accesses,
            value,
        } = &statements[1].kind
        else {
            panic!("expected a path assignment");
        };
        assert_eq!(*local, LocalId(0));
        assert_eq!(accesses.len(), 3);
        assert!(matches!(
            accesses[0],
            IrAssignmentAccess::Field { field: 1, ty: Type::Array(_) }
        ));
        assert!(matches!(
            accesses[1],
            IrAssignmentAccess::Index {
                ty: Type::Struct(_),
                ..
            }
        ));
        assert!(matches!(
            accesses[2],
            IrAssignmentAccess::Field {
                field: 0,
                ty: Type::Int
            }
        ));
        assert_eq!(value.ty, Type::Int);
    }

    #[test]
    fn lowers_length_builtin_and_string_indexing() {
        let ir = lower_source(
            "fn main() -> int {
                 let text = \"Axle\";
                 print(len(text));
                 print(len([1, 2]));
                 return text[0];
             }",
        );

        let statements = &ir.functions[0].body.statements;
        let IrStatementKind::Print {
            value:
                IrExpr {
                    kind: IrExprKind::Length { value },
                    ty: Type::Int,
                    ..
                },
        } = &statements[1].kind
        else {
            panic!("expected a length print");
        };
        assert_eq!(value.ty, Type::String);

        let IrStatementKind::Return {
            value:
                IrExpr {
                    kind: IrExprKind::Index { base, .. },
                    ty: Type::Int,
                    ..
                },
        } = &statements[3].kind
        else {
            panic!("expected a string index return value");
        };
        assert_eq!(base.ty, Type::String);
    }
}
