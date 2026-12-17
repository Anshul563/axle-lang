use axle_ir::{
    IrAssignmentAccess, IrBinaryOperator, IrExpr, IrExprKind, IrFunction, IrProgram, IrStatement,
    IrStatementKind, IrUnaryOperator, ServiceBuiltin, TaskBuiltin,
};
use axle_parser::Span;
use axle_types::{ArrayId, FunctionId, LocalId, StructId, TaskId, Type, VectorId};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ValueId(pub usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgProgram {
    pub structs: Vec<CfgStruct>,
    pub arrays: Vec<CfgArray>,
    pub vectors: Vec<CfgVector>,
    pub tasks: Vec<CfgTask>,
    pub functions: Vec<CfgFunction>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CfgTask {
    pub id: TaskId,
    pub result: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgStruct {
    pub id: StructId,
    pub size: u64,
    pub fields: Vec<CfgStructField>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CfgStructField {
    pub ty: Type,
    pub offset: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CfgArray {
    pub id: ArrayId,
    pub element: Type,
    pub length: usize,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CfgVector {
    pub id: VectorId,
    pub element: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgFunction {
    pub id: FunctionId,
    pub name: Span,
    pub parameters: Vec<CfgParameter>,
    pub locals: Vec<CfgLocal>,
    pub return_type: Type,
    pub is_async: bool,
    pub entry: BlockId,
    pub blocks: Vec<BasicBlock>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CfgParameter {
    pub index: usize,
    pub local: LocalId,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CfgLocal {
    pub id: LocalId,
    pub ty: Type,
    pub name: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub kind: InstructionKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstructionKind {
    Constant {
        result: ValueId,
        ty: Type,
        value: Constant,
    },
    LoadLocal {
        result: ValueId,
        local: LocalId,
        ty: Type,
    },
    StoreLocal {
        local: LocalId,
        value: ValueId,
    },
    Call {
        result: ValueId,
        function: FunctionId,
        arguments: Vec<ValueId>,
        ty: Type,
    },
    Unary {
        result: ValueId,
        operator: IrUnaryOperator,
        operand: ValueId,
        ty: Type,
    },
    Binary {
        result: ValueId,
        operator: IrBinaryOperator,
        left: ValueId,
        right: ValueId,
        ty: Type,
    },
    Phi {
        result: ValueId,
        ty: Type,
        incoming: Vec<(BlockId, ValueId)>,
    },
    StructLiteral {
        result: ValueId,
        struct_id: StructId,
        fields: Vec<ValueId>,
    },
    ArrayLiteral {
        result: ValueId,
        array_id: ArrayId,
        elements: Vec<ValueId>,
    },
    LoadField {
        result: ValueId,
        base: ValueId,
        field: usize,
        ty: Type,
    },
    StoreField {
        base: ValueId,
        field: usize,
        value: ValueId,
    },
    LoadIndex {
        result: ValueId,
        base: ValueId,
        index: ValueId,
        ty: Type,
    },
    Length {
        result: ValueId,
        value: ValueId,
    },
    Substring {
        result: ValueId,
        text: ValueId,
        start: ValueId,
        length: ValueId,
    },
    IndexOf {
        result: ValueId,
        text: ValueId,
        needle: ValueId,
    },
    VectorLiteral {
        result: ValueId,
        vector_id: VectorId,
        elements: Vec<ValueId>,
    },
    Push {
        result: ValueId,
        vector: ValueId,
        value: ValueId,
    },
    Pop {
        result: ValueId,
        vector: ValueId,
        ty: Type,
    },
    TaskBuiltin {
        result: ValueId,
        builtin: TaskBuiltin,
        argument: ValueId,
        ty: Type,
    },
    Await {
        result: ValueId,
        task: ValueId,
        ty: Type,
    },
    ServiceBuiltin {
        result: ValueId,
        builtin: ServiceBuiltin,
        arguments: Vec<ValueId>,
        handler: Option<FunctionId>,
        ty: Type,
    },
    StoreIndex {
        base: ValueId,
        index: ValueId,
        value: ValueId,
    },
    Print {
        value: ValueId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constant {
    /// An integer literal that still refers to its source text. Codegen parses
    /// the text so it can report out-of-range literals and handle `i64::MIN`.
    IntegerLiteral(Span),
    /// An integer produced by constant folding. It has no source text.
    Integer(i64),
    StringLiteral(Span),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Terminator {
    Goto(BlockId),
    Branch {
        condition: ValueId,
        then_block: BlockId,
        else_block: BlockId,
    },
    Return(ValueId),
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CfgError {
    pub span: Span,
    pub message: &'static str,
}

impl fmt::Display for CfgError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} at byte {}", self.message, self.span.offset)
    }
}

impl std::error::Error for CfgError {}

pub fn lower(program: &IrProgram) -> Result<CfgProgram, CfgError> {
    let structs = program
        .structs
        .iter()
        .map(|declaration| {
            let fields = declaration
                .fields
                .iter()
                .enumerate()
                .map(|(index, field)| CfgStructField {
                    ty: field.ty,
                    offset: 8 * index as u64,
                })
                .collect::<Vec<_>>();
            let size = 8 * (declaration.fields.len().max(1)) as u64;
            CfgStruct {
                id: declaration.id,
                size,
                fields,
            }
        })
        .collect();
    let tasks = program
        .tasks
        .iter()
        .map(|task| CfgTask {
            id: task.id,
            result: task.result,
        })
        .collect();

    let arrays = program
        .arrays
        .iter()
        .map(|array| CfgArray {
            id: array.id,
            element: array.element,
            length: array.length,
            size: 8 * (array.length as u64),
        })
        .collect();
    let vectors = program
        .vectors
        .iter()
        .map(|vector| CfgVector {
            id: vector.id,
            element: vector.element,
        })
        .collect();

    let functions = program
        .functions
        .iter()
        .enumerate()
        .map(|(index, function)| {
            if function.id.0 != index {
                return Err(CfgError {
                    span: function.name,
                    message: "function ID does not match declaration order",
                });
            }
            lower_function(function, program.functions.len())
        })
        .collect::<Result<_, _>>()?;
    Ok(CfgProgram {
        structs,
        arrays,
        vectors,
        tasks,
        functions,
        span: program.span,
    })
}

fn lower_function(function: &IrFunction, function_count: usize) -> Result<CfgFunction, CfgError> {
    let mut builder = FunctionBuilder::new(function_count, function.body.span);
    let parameters = function
        .parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| {
            builder.register_local(parameter.id, parameter.ty, parameter.name)?;
            Ok(CfgParameter {
                index,
                local: parameter.id,
                ty: parameter.ty,
                span: parameter.span,
            })
        })
        .collect::<Result<_, CfgError>>()?;

    builder.lower_block(&function.body)?;
    if builder.current.is_some() {
        return Err(CfgError {
            span: function.body.span,
            message: "function can reach its end without returning",
        });
    }

    let (blocks, locals) = builder.finish()?;
    Ok(CfgFunction {
        id: function.id,
        name: function.name,
        parameters,
        locals,
        return_type: function.return_type,
        is_async: function.is_async,
        entry: BlockId(0),
        blocks,
        span: function.span,
    })
}

struct MutableBlock {
    instructions: Vec<Instruction>,
    terminator: Option<Terminator>,
    span: Span,
}

struct FunctionBuilder {
    function_count: usize,
    blocks: Vec<MutableBlock>,
    current: Option<BlockId>,
    next_value: usize,
    locals: Vec<CfgLocal>,
    local_types: HashMap<LocalId, Type>,
}

impl FunctionBuilder {
    fn new(function_count: usize, entry_span: Span) -> Self {
        Self {
            function_count,
            blocks: vec![MutableBlock {
                instructions: Vec::new(),
                terminator: None,
                span: entry_span,
            }],
            current: Some(BlockId(0)),
            next_value: 0,
            locals: Vec::new(),
            local_types: HashMap::new(),
        }
    }

    fn register_local(&mut self, id: LocalId, ty: Type, name: Span) -> Result<(), CfgError> {
        if self.local_types.contains_key(&id) {
            return Err(CfgError {
                span: name,
                message: "local ID is declared more than once in the IR",
            });
        }

        self.local_types.insert(id, ty);
        self.locals.push(CfgLocal { id, ty, name });
        Ok(())
    }

    fn create_block(&mut self, span: Span) -> BlockId {
        let id = BlockId(self.blocks.len());
        self.blocks.push(MutableBlock {
            instructions: Vec::new(),
            terminator: None,
            span,
        });
        id
    }

    fn set_current(&mut self, id: BlockId) -> Result<(), CfgError> {
        let Some(block) = self.blocks.get(id.0) else {
            return Err(CfgError {
                span: self.blocks[0].span,
                message: "control flow refers to a missing block",
            });
        };
        if block.terminator.is_some() {
            return Err(CfgError {
                span: block.span,
                message: "cannot continue in a terminated block",
            });
        }
        self.current = Some(id);
        Ok(())
    }

    fn current_id(&self) -> Result<BlockId, CfgError> {
        self.current.ok_or(CfgError {
            span: self.blocks[0].span,
            message: "attempted to emit instructions after a terminated block",
        })
    }

    fn fresh_value(&mut self) -> ValueId {
        let id = ValueId(self.next_value);
        self.next_value += 1;
        id
    }

    fn emit(&mut self, kind: InstructionKind, span: Span) -> Result<(), CfgError> {
        let id = self.current_id()?;
        let block = self.blocks.get_mut(id.0).ok_or(CfgError {
            span,
            message: "current block does not exist",
        })?;
        if block.terminator.is_some() {
            return Err(CfgError {
                span,
                message: "attempted to emit instructions after a block terminator",
            });
        }
        block.instructions.push(Instruction { kind, span });
        Ok(())
    }

    fn terminate(&mut self, terminator: Terminator, span: Span) -> Result<(), CfgError> {
        let id = self.current_id()?;
        let block = self.blocks.get_mut(id.0).ok_or(CfgError {
            span,
            message: "current block does not exist",
        })?;
        if block.terminator.is_some() {
            return Err(CfgError {
                span,
                message: "basic block already has a terminator",
            });
        }
        block.terminator = Some(terminator);
        self.current = None;
        Ok(())
    }

    fn lower_block(&mut self, block: &axle_ir::IrBlock) -> Result<(), CfgError> {
        for statement in &block.statements {
            if self.current.is_none() {
                break;
            }
            self.lower_statement(statement)?;
        }
        Ok(())
    }

    fn lower_statement(&mut self, statement: &IrStatement) -> Result<(), CfgError> {
        match &statement.kind {
            IrStatementKind::Let { local, initializer } => {
                self.register_local(*local, initializer.ty, statement.span)?;
                let value = self.lower_expression(initializer)?;
                self.emit(
                    InstructionKind::StoreLocal {
                        local: *local,
                        value,
                    },
                    statement.span,
                )?;
            }
            IrStatementKind::Assignment { local, value } => {
                self.require_local(*local, value.span)?;
                let value = self.lower_expression(value)?;
                self.emit(
                    InstructionKind::StoreLocal {
                        local: *local,
                        value,
                    },
                    statement.span,
                )?;
            }
            IrStatementKind::FieldAssignment {
                local,
                field,
                value,
            } => {
                let ty = self.require_local(*local, statement.span)?;
                if !matches!(ty, Type::Struct(_)) {
                    return Err(CfgError {
                        span: statement.span,
                        message: "field assignment base is not a struct local",
                    });
                }
                let base = self.fresh_value();
                self.emit(
                    InstructionKind::LoadLocal {
                        result: base,
                        local: *local,
                        ty,
                    },
                    statement.span,
                )?;
                let value = self.lower_expression(value)?;
                self.emit(
                    InstructionKind::StoreField {
                        base,
                        field: *field,
                        value,
                    },
                    statement.span,
                )?;
            }
            IrStatementKind::IndexAssignment {
                local,
                index,
                value,
            } => {
                let ty = self.require_local(*local, statement.span)?;
                if !matches!(ty, Type::Array(_) | Type::Vector(_)) {
                    return Err(CfgError {
                        span: statement.span,
                        message: "index assignment base is not an array local",
                    });
                }
                let base = self.fresh_value();
                self.emit(
                    InstructionKind::LoadLocal {
                        result: base,
                        local: *local,
                        ty,
                    },
                    statement.span,
                )?;
                let index = self.lower_expression(index)?;
                let value = self.lower_expression(value)?;
                self.emit(
                    InstructionKind::StoreIndex { base, index, value },
                    statement.span,
                )?;
            }
            IrStatementKind::PathAssignment {
                local,
                accesses,
                value,
            } => {
                if accesses.is_empty() {
                    return Err(CfgError {
                        span: statement.span,
                        message: "path assignment has no accesses",
                    });
                }
                let mut current = self.require_local(*local, statement.span)?;
                let initial = self.fresh_value();
                self.emit(
                    InstructionKind::LoadLocal {
                        result: initial,
                        local: *local,
                        ty: current,
                    },
                    statement.span,
                )?;
                let mut base = initial;
                for (position, access) in accesses.iter().enumerate() {
                    let is_last = position + 1 == accesses.len();
                    match access {
                        IrAssignmentAccess::Field { field, ty } => {
                            if !matches!(current, Type::Struct(_)) {
                                return Err(CfgError {
                                    span: statement.span,
                                    message: "field assignment base is not a struct",
                                });
                            }
                            if is_last {
                                let value = self.lower_expression(value)?;
                                self.emit(
                                    InstructionKind::StoreField {
                                        base,
                                        field: *field,
                                        value,
                                    },
                                    statement.span,
                                )?;
                            } else {
                                let result = self.fresh_value();
                                self.emit(
                                    InstructionKind::LoadField {
                                        result,
                                        base,
                                        field: *field,
                                        ty: *ty,
                                    },
                                    statement.span,
                                )?;
                                base = result;
                                current = *ty;
                            }
                        }
                        IrAssignmentAccess::Index { index, ty } => {
                            if !matches!(current, Type::Array(_) | Type::Vector(_)) {
                                return Err(CfgError {
                                    span: statement.span,
                                    message: "index assignment base is not an array or vector",
                                });
                            }
                            let index = self.lower_expression(index)?;
                            if is_last {
                                let value = self.lower_expression(value)?;
                                self.emit(
                                    InstructionKind::StoreIndex { base, index, value },
                                    statement.span,
                                )?;
                            } else {
                                let result = self.fresh_value();
                                self.emit(
                                    InstructionKind::LoadIndex {
                                        result,
                                        base,
                                        index,
                                        ty: *ty,
                                    },
                                    statement.span,
                                )?;
                                base = result;
                                current = *ty;
                            }
                        }
                    }
                }
            }
            IrStatementKind::Print { value } => {
                let value = self.lower_expression(value)?;
                self.emit(InstructionKind::Print { value }, statement.span)?;
            }
            IrStatementKind::If {
                condition,
                then_block,
                else_block,
            } => self.lower_if(condition, then_block, else_block.as_ref(), statement.span)?,
            IrStatementKind::While { condition, body } => {
                self.lower_while(condition, body, statement.span)?
            }
            IrStatementKind::Return { value } => {
                let value = self.lower_expression(value)?;
                self.terminate(Terminator::Return(value), statement.span)?;
            }
            IrStatementKind::Expression { expression } => {
                self.lower_expression(expression)?;
            }
        }
        Ok(())
    }

    fn lower_if(
        &mut self,
        condition: &IrExpr,
        then_ir: &axle_ir::IrBlock,
        else_ir: Option<&axle_ir::IrBlock>,
        span: Span,
    ) -> Result<(), CfgError> {
        let condition_value = self.lower_expression(condition)?;
        let then_id = self.create_block(then_ir.span);
        let else_id = else_ir.map(|block| self.create_block(block.span));
        let join_id = self.create_block(span);
        self.terminate(
            Terminator::Branch {
                condition: condition_value,
                then_block: then_id,
                else_block: else_id.unwrap_or(join_id),
            },
            span,
        )?;

        self.set_current(then_id)?;
        self.lower_block(then_ir)?;
        let then_reaches_join = self.current.is_some();
        if then_reaches_join {
            self.terminate(Terminator::Goto(join_id), then_ir.span)?;
        }

        let else_reaches_join = if let (Some(else_block), Some(else_id)) = (else_ir, else_id) {
            self.set_current(else_id)?;
            self.lower_block(else_block)?;
            let reaches_join = self.current.is_some();
            if reaches_join {
                self.terminate(Terminator::Goto(join_id), else_block.span)?;
            }
            reaches_join
        } else {
            true
        };

        if then_reaches_join || else_reaches_join {
            self.set_current(join_id)?;
        } else {
            self.blocks[join_id.0].terminator = Some(Terminator::Unreachable);
            self.current = None;
        }

        Ok(())
    }

    fn lower_while(
        &mut self,
        condition: &IrExpr,
        body: &axle_ir::IrBlock,
        span: Span,
    ) -> Result<(), CfgError> {
        let header_id = self.create_block(condition.span);
        let body_id = self.create_block(body.span);
        let exit_id = self.create_block(span);
        self.terminate(Terminator::Goto(header_id), span)?;

        self.set_current(header_id)?;
        let condition_value = self.lower_expression(condition)?;
        self.terminate(
            Terminator::Branch {
                condition: condition_value,
                then_block: body_id,
                else_block: exit_id,
            },
            condition.span,
        )?;

        self.set_current(body_id)?;
        self.lower_block(body)?;
        if self.current.is_some() {
            self.terminate(Terminator::Goto(header_id), body.span)?;
        }
        self.set_current(exit_id)?;
        Ok(())
    }

    fn lower_expression(&mut self, expression: &IrExpr) -> Result<ValueId, CfgError> {
        match &expression.kind {
            IrExprKind::IntegerLiteral { literal } => {
                self.emit_constant(expression, Constant::IntegerLiteral(*literal))
            }
            IrExprKind::StringLiteral { literal } => {
                self.emit_constant(expression, Constant::StringLiteral(*literal))
            }
            IrExprKind::BoolLiteral(value) => {
                self.emit_constant(expression, Constant::Bool(*value))
            }
            IrExprKind::Local(local) => {
                let ty = self.require_local(*local, expression.span)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::LoadLocal {
                        result,
                        local: *local,
                        ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::TaskBuiltin { builtin, argument } => {
                let argument = self.lower_expression(argument)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::TaskBuiltin {
                        result,
                        builtin: *builtin,
                        argument,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Await { task } => {
                let task = self.lower_expression(task)?;
                let await_block = self.create_block(expression.span);
                self.terminate(Terminator::Goto(await_block), expression.span)?;
                self.set_current(await_block)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::Await {
                        result,
                        task,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                let continuation = self.create_block(expression.span);
                self.terminate(Terminator::Goto(continuation), expression.span)?;
                self.set_current(continuation)?;
                Ok(result)
            }
            IrExprKind::ServiceBuiltin {
                builtin,
                arguments,
                handler,
            } => {
                let arguments = arguments
                    .iter()
                    .map(|argument| self.lower_expression(argument))
                    .collect::<Result<_, _>>()?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::ServiceBuiltin {
                        result,
                        builtin: *builtin,
                        arguments,
                        handler: *handler,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::VectorLiteral {
                vector_id,
                elements,
            } => {
                let elements = elements
                    .iter()
                    .map(|element| self.lower_expression(element))
                    .collect::<Result<_, _>>()?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::VectorLiteral {
                        result,
                        vector_id: *vector_id,
                        elements,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Push { vector, value } => {
                let vector = self.lower_expression(vector)?;
                let value = self.lower_expression(value)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::Push {
                        result,
                        vector,
                        value,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Pop { vector } => {
                let vector = self.lower_expression(vector)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::Pop {
                        result,
                        vector,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::FieldAccess { base, field } => {
                let base = self.lower_expression(base)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::LoadField {
                        result,
                        base,
                        field: *field,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Index { base, index } => {
                let base = self.lower_expression(base)?;
                let index = self.lower_expression(index)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::LoadIndex {
                        result,
                        base,
                        index,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Length { value } => {
                let value = self.lower_expression(value)?;
                let result = self.fresh_value();
                self.emit(InstructionKind::Length { result, value }, expression.span)?;
                Ok(result)
            }
            IrExprKind::Substring {
                text,
                start,
                length,
            } => {
                let text = self.lower_expression(text)?;
                let start = self.lower_expression(start)?;
                let length = self.lower_expression(length)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::Substring {
                        result,
                        text,
                        start,
                        length,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::IndexOf { text, needle } => {
                let text = self.lower_expression(text)?;
                let needle = self.lower_expression(needle)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::IndexOf {
                        result,
                        text,
                        needle,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::ArrayLiteral { elements } => {
                let Type::Array(array_id) = expression.ty else {
                    return Err(CfgError {
                        span: expression.span,
                        message: "array literal does not have an array type",
                    });
                };
                let elements = elements
                    .iter()
                    .map(|element| self.lower_expression(element))
                    .collect::<Result<_, _>>()?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::ArrayLiteral {
                        result,
                        array_id,
                        elements,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::StructLiteral { struct_id, fields } => {
                let fields = fields
                    .iter()
                    .map(|field| self.lower_expression(field))
                    .collect::<Result<_, _>>()?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::StructLiteral {
                        result,
                        struct_id: *struct_id,
                        fields,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Call {
                function,
                arguments,
            } => {
                if function.0 >= self.function_count {
                    return Err(CfgError {
                        span: expression.span,
                        message: "call refers to a missing function",
                    });
                }
                let arguments = arguments
                    .iter()
                    .map(|argument| self.lower_expression(argument))
                    .collect::<Result<_, _>>()?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::Call {
                        result,
                        function: *function,
                        arguments,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Unary { operator, operand } => {
                let operand = self.lower_expression(operand)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::Unary {
                        result,
                        operator: *operator,
                        operand,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
            IrExprKind::Binary {
                left,
                operator: IrBinaryOperator::And,
                right,
            } => self.lower_short_circuit(left, right, expression, false),
            IrExprKind::Binary {
                left,
                operator: IrBinaryOperator::Or,
                right,
            } => self.lower_short_circuit(left, right, expression, true),
            IrExprKind::Binary {
                left,
                operator,
                right,
            } => {
                let left = self.lower_expression(left)?;
                let right = self.lower_expression(right)?;
                let result = self.fresh_value();
                self.emit(
                    InstructionKind::Binary {
                        result,
                        operator: *operator,
                        left,
                        right,
                        ty: expression.ty,
                    },
                    expression.span,
                )?;
                Ok(result)
            }
        }
    }

    fn emit_constant(&mut self, expression: &IrExpr, value: Constant) -> Result<ValueId, CfgError> {
        let result = self.fresh_value();
        self.emit(
            InstructionKind::Constant {
                result,
                ty: expression.ty,
                value,
            },
            expression.span,
        )?;
        Ok(result)
    }

    fn lower_short_circuit(
        &mut self,
        left: &IrExpr,
        right: &IrExpr,
        expression: &IrExpr,
        is_or: bool,
    ) -> Result<ValueId, CfgError> {
        let condition = self.lower_expression(left)?;
        let rhs_id = self.create_block(right.span);
        let short_id = self.create_block(expression.span);
        let merge_id = self.create_block(expression.span);
        self.terminate(
            Terminator::Branch {
                condition,
                then_block: if is_or { short_id } else { rhs_id },
                else_block: if is_or { rhs_id } else { short_id },
            },
            expression.span,
        )?;

        self.set_current(short_id)?;
        let short_value = self.emit_constant(
            &IrExpr {
                kind: IrExprKind::BoolLiteral(is_or),
                ty: Type::Bool,
                span: expression.span,
            },
            Constant::Bool(is_or),
        )?;
        self.terminate(Terminator::Goto(merge_id), expression.span)?;

        self.set_current(rhs_id)?;
        let rhs_value = self.lower_expression(right)?;
        let rhs_end = self.current_id()?;
        self.terminate(Terminator::Goto(merge_id), expression.span)?;

        self.set_current(merge_id)?;
        let result = self.fresh_value();
        self.emit(
            InstructionKind::Phi {
                result,
                ty: expression.ty,
                incoming: vec![(short_id, short_value), (rhs_end, rhs_value)],
            },
            expression.span,
        )?;
        Ok(result)
    }

    fn require_local(&self, id: LocalId, span: Span) -> Result<Type, CfgError> {
        self.local_types.get(&id).copied().ok_or(CfgError {
            span,
            message: "local has no slot in the function",
        })
    }

    fn finish(self) -> Result<(Vec<BasicBlock>, Vec<CfgLocal>), CfgError> {
        let locals = self.locals;
        let blocks = self
            .blocks
            .into_iter()
            .enumerate()
            .map(|(index, block)| {
                let terminator = block.terminator.ok_or(CfgError {
                    span: block.span,
                    message: "basic block has no terminator",
                })?;
                Ok(BasicBlock {
                    id: BlockId(index),
                    instructions: block.instructions,
                    terminator,
                    span: block.span,
                })
            })
            .collect::<Result<_, _>>()?;
        Ok((blocks, locals))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axle_ir::lower as lower_ir;
    use axle_parser::parse;
    use axle_types::check;

    fn lower_source(source: &str) -> CfgProgram {
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        lower(&ir).expect("typed IR should lower to CFG")
    }

    #[test]
    fn lowers_loops_and_branches_to_terminated_blocks() {
        let cfg = lower_source(
            "fn main() -> int { let n = 3; while (n > 0) { if (n == 1) { print(n); } else { print(0); } n = n - 1; } return n; }",
        );
        let function = &cfg.functions[0];
        assert_eq!(function.entry, BlockId(0));
        assert!(function.blocks.iter().all(|block| {
            match block.terminator {
                Terminator::Goto(target) => target.0 < function.blocks.len(),
                Terminator::Branch {
                    then_block,
                    else_block,
                    ..
                } => then_block.0 < function.blocks.len() && else_block.0 < function.blocks.len(),
                Terminator::Return(_) | Terminator::Unreachable => true,
            }
        }));
        assert!(
            function
                .blocks
                .iter()
                .any(|block| matches!(block.terminator, Terminator::Branch { .. }))
        );
        assert!(function.blocks.iter().any(|block| {
            matches!(block.terminator, Terminator::Goto(target) if target == BlockId(1))
        }));
        assert!(
            function
                .blocks
                .iter()
                .any(|block| matches!(block.terminator, Terminator::Return(_)))
        );
    }

    #[test]
    fn preserves_short_circuit_logic_with_phi_values() {
        let cfg = lower_source(
            "fn test() -> bool { return true; }\
             fn main() -> int { if (test() && false || !test()) { return 1; } else { return 0; } }",
        );
        let instructions = cfg.functions[1]
            .blocks
            .iter()
            .flat_map(|block| &block.instructions);
        let phi_count = instructions
            .filter(|instruction| matches!(instruction.kind, InstructionKind::Phi { .. }))
            .count();
        assert_eq!(phi_count, 2);

        let branch_count = cfg.functions[1]
            .blocks
            .iter()
            .filter(|block| matches!(block.terminator, Terminator::Branch { .. }))
            .count();
        assert_eq!(branch_count, 3);
    }

    #[test]
    fn lowers_nested_assignment_paths_through_loads_and_stores() {
        let cfg = lower_source(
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
        let instructions: Vec<_> = cfg.functions[0]
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .collect();
        assert!(instructions.iter().any(|instruction| matches!(
            instruction.kind,
            InstructionKind::LoadField {
                field: 1,
                ty: Type::Array(_),
                ..
            }
        )));
        assert!(instructions.iter().any(|instruction| matches!(
            instruction.kind,
            InstructionKind::LoadIndex {
                ty: Type::Struct(_),
                ..
            }
        )));
        assert!(instructions.iter().any(|instruction| matches!(
            instruction.kind,
            InstructionKind::StoreField { field: 0, .. }
        )));
    }

    #[test]
    fn tracks_parameter_and_local_slots() {
        let cfg = lower_source(
            "fn main(input: int) -> int { let result = input + 1; result = result * 2; return result; }",
        );
        let function = &cfg.functions[0];
        assert_eq!(function.parameters[0].index, 0);
        assert_eq!(function.parameters[0].local, LocalId(0));
        assert_eq!(function.locals.len(), 2);
        assert_eq!(function.locals[1].id, LocalId(1));
        assert_eq!(function.locals[1].ty, Type::Int);
    }

    #[test]
    fn handles_if_without_else_and_fully_returning_branches() {
        let cfg = lower_source(
            "fn both(flag: bool) -> int { if (flag) { return 1; } else { return 2; } }\
             fn maybe(flag: bool) -> int { if (flag) { return 1; } return 2; }",
        );
        let both = &cfg.functions[0];
        let maybe = &cfg.functions[1];

        assert!(
            both.blocks
                .iter()
                .any(|block| matches!(block.terminator, Terminator::Unreachable))
        );
        assert!(
            !maybe
                .blocks
                .iter()
                .any(|block| matches!(block.terminator, Terminator::Unreachable))
        );
        assert!(maybe.blocks.iter().any(|block| {
            matches!(block.terminator, Terminator::Branch { else_block, .. }
                if matches!(maybe.blocks[else_block.0].terminator, Terminator::Return(_)))
        }));
    }

    #[test]
    fn rejects_an_ir_function_that_can_fall_through() {
        let function = IrFunction {
            id: FunctionId(0),
            name: Span {
                offset: 0,
                length: 1,
            },
            parameters: Vec::new(),
            return_type: Type::Int,
            is_async: false,
            body: axle_ir::IrBlock {
                statements: Vec::new(),
                span: Span {
                    offset: 0,
                    length: 1,
                },
            },
            span: Span {
                offset: 0,
                length: 1,
            },
        };
        let error = lower_function(&function, 1).expect_err("missing return should be rejected");
        assert_eq!(
            error.message,
            "function can reach its end without returning"
        );
    }

    #[test]
    fn lays_out_structs_and_lowers_field_operations() {
        let cfg = lower_source(
            "struct Point { x: int, y: bool }
             fn main() -> int {
                 let p = Point { x: 1, y: true };
                 p.y = false;
                 return p.x;
             }",
        );

        assert_eq!(cfg.structs.len(), 1);
        assert_eq!(cfg.structs[0].size, 16);
        assert_eq!(cfg.structs[0].fields[0].offset, 0);
        assert_eq!(cfg.structs[0].fields[0].ty, Type::Int);
        assert_eq!(cfg.structs[0].fields[1].offset, 8);
        assert_eq!(cfg.structs[0].fields[1].ty, Type::Bool);

        let instructions: Vec<&InstructionKind> = cfg.functions[0]
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .map(|instruction| &instruction.kind)
            .collect();

        assert!(instructions.iter().any(|kind| matches!(
            kind,
            InstructionKind::StructLiteral { fields, .. } if fields.len() == 2
        )));
        assert!(instructions.iter().any(|kind| matches!(
            kind,
            InstructionKind::LoadField {
                field: 0,
                ty: Type::Int,
                ..
            }
        )));
        assert!(
            instructions
                .iter()
                .any(|kind| matches!(kind, InstructionKind::StoreField { field: 1, .. }))
        );
    }

    #[test]
    fn lays_out_arrays_and_lowers_index_operations() {
        let cfg = lower_source(
            "fn main() -> int {
                 let xs: [int; 3] = [1, 2, 3];
                 xs[1] = xs[0] + xs[2];
                 return xs[1];
             }",
        );

        assert_eq!(cfg.arrays.len(), 1);
        assert_eq!(cfg.arrays[0].size, 24);
        assert_eq!(cfg.arrays[0].element, Type::Int);
        assert_eq!(cfg.arrays[0].length, 3);

        let instructions: Vec<&InstructionKind> = cfg.functions[0]
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .map(|instruction| &instruction.kind)
            .collect();

        assert!(instructions.iter().any(|kind| matches!(
            kind,
            InstructionKind::ArrayLiteral { elements, .. } if elements.len() == 3
        )));
        assert!(
            instructions
                .iter()
                .any(|kind| matches!(kind, InstructionKind::LoadIndex { ty: Type::Int, .. }))
        );
        assert!(
            instructions
                .iter()
                .any(|kind| matches!(kind, InstructionKind::StoreIndex { .. }))
        );
    }

    #[test]
    fn lowers_length_and_string_index_loads() {
        let cfg = lower_source(
            "fn main() -> int {
                 let text = \"Axle\";
                 print(len(text));
                 print(len([1, 2]));
                 return text[1];
             }",
        );

        let instructions: Vec<&InstructionKind> = cfg.functions[0]
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .map(|instruction| &instruction.kind)
            .collect();

        assert!(
            instructions
                .iter()
                .any(|kind| matches!(kind, InstructionKind::Length { .. }))
        );
        assert!(
            instructions
                .iter()
                .any(|kind| matches!(kind, InstructionKind::LoadIndex { ty: Type::Int, .. }))
        );
    }
}
