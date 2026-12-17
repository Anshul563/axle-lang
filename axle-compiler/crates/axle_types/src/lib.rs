use axle_parser::{
    AssignmentAccess, BinaryOperator, Block, Expr, ExprKind, Function, Program, Span, Statement,
    StatementKind, TypeKind, TypeRef, UnaryOperator,
};
use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModuleInfo {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub imports: HashMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StructId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArrayId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VectorId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TaskId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
    String,
    Struct(StructId),
    Array(ArrayId),
    Vector(VectorId),
    Task(TaskId),
    Json,
    Map,
    Set,
    HttpRequest,
    HttpResponse,
    HttpRouter,
    HttpServer,
    StringBuilder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(pub usize);

/// A compiler-provided function whose behavior is implemented in codegen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    Length,
    Substring,
    IndexOf,
    Vector,
    Push,
    Pop,
    Spawn,
    Run,
    Sleep,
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
pub enum SymbolId {
    Function(FunctionId),
    Builtin(Builtin),
    Local(LocalId),
    Struct(StructId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructFieldDefinition {
    pub name: Span,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructDefinition {
    pub name: Span,
    pub fields: Vec<StructFieldDefinition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrayDefinition {
    pub element: Type,
    pub length: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VectorDefinition {
    pub element: Type,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskDefinition {
    pub result: Type,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypeInfo {
    pub expression_types: HashMap<Span, Type>,
    pub symbols: HashMap<Span, SymbolId>,
    /// Resolved types for every `TypeRef` in the program.
    pub type_refs: HashMap<Span, Type>,
    /// Struct declarations in `StructId` order.
    pub structs: Vec<StructDefinition>,
    /// Array types in `ArrayId` order. Identical arrays share an ID.
    pub arrays: Vec<ArrayDefinition>,
    pub vectors: Vec<VectorDefinition>,
    pub tasks: Vec<TaskDefinition>,
    /// Resolves each struct-field name occurrence to its struct and field index.
    pub field_resolutions: HashMap<Span, (StructId, usize)>,
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Int => "int",
            Self::Bool => "bool",
            Self::String => "string",
            Self::Struct(_) => "struct",
            Self::Array(_) => "array",
            Self::Vector(_) => "vector",
            Self::Task(_) => "task",
            Self::Json => "Json",
            Self::Map => "Map",
            Self::Set => "Set",
            Self::HttpRequest => "HttpRequest",
            Self::HttpResponse => "HttpResponse",
            Self::HttpRouter => "HttpRouter",
            Self::HttpServer => "HttpServer",
            Self::StringBuilder => "StringBuilder",
        };
        formatter.write_str(name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeError {
    pub message: String,
    pub span: Span,
    pub line: usize,
    pub column: usize,
}

impl fmt::Display for TypeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TypeError {}

#[derive(Clone)]
struct FunctionSignature {
    id: FunctionId,
    parameters: Vec<Type>,
    return_type: Type,
    is_async: bool,
}

pub fn check(program: &Program, source: &str) -> Result<TypeInfo, Vec<TypeError>> {
    check_with_modules(program, source, &[])
}

pub fn check_with_modules(
    program: &Program,
    source: &str,
    modules: &[ModuleInfo],
) -> Result<TypeInfo, Vec<TypeError>> {
    let mut checker = Checker::new(source, modules);
    checker.collect_struct_definitions(program);
    checker.collect_function_signatures(program);

    for function in &program.functions {
        checker.check_function(function);
    }

    if checker.errors.is_empty() {
        Ok(checker.type_info)
    } else {
        Err(checker.errors)
    }
}

struct Checker<'a> {
    source: &'a str,
    modules: &'a [ModuleInfo],
    functions: HashMap<String, FunctionSignature>,
    function_visibility: HashMap<FunctionId, (String, bool)>,
    structs: HashMap<String, StructId>,
    struct_visibility: HashMap<StructId, (String, bool)>,
    scopes: Vec<HashMap<String, LocalSymbol>>,
    return_type: Option<Type>,
    is_async: bool,
    next_local_id: usize,
    type_info: TypeInfo,
    errors: Vec<TypeError>,
}

#[derive(Clone, Copy)]
struct LocalSymbol {
    id: LocalId,
    ty: Type,
}

impl<'a> Checker<'a> {
    fn new(source: &'a str, modules: &'a [ModuleInfo]) -> Self {
        Self {
            source,
            modules,
            functions: HashMap::new(),
            function_visibility: HashMap::new(),
            structs: HashMap::new(),
            struct_visibility: HashMap::new(),
            scopes: Vec::new(),
            return_type: None,
            is_async: false,
            next_local_id: 0,
            type_info: TypeInfo::default(),
            errors: Vec::new(),
        }
    }

    fn collect_struct_definitions(&mut self, program: &Program) {
        for (index, declaration) in program.structs.iter().enumerate() {
            let id = StructId(index);
            let module = self.module_at(declaration.name);
            let name = self.qualified_name(&module, self.text(declaration.name));
            self.structs.entry(name).or_insert(id);
            self.struct_visibility
                .insert(id, (module, declaration.is_public));
            self.type_info
                .symbols
                .insert(declaration.name, SymbolId::Struct(id));
        }

        for (index, declaration) in program.structs.iter().enumerate() {
            let id = StructId(index);
            let module = self.module_at(declaration.name);
            let qualified_name = self.qualified_name(&module, self.text(declaration.name));
            if self.structs.get(&qualified_name).copied() != Some(id) {
                self.error(
                    declaration.name,
                    format!("duplicate struct `{}`", self.text(declaration.name)),
                );
            }

            let mut fields = Vec::with_capacity(declaration.fields.len());
            let mut names = HashSet::new();
            for field in &declaration.fields {
                let field_name = self.text(field.name).to_owned();
                if !names.insert(field_name.clone()) {
                    self.error(field.name, format!("duplicate field `{field_name}`"));
                }
                let ty = self.resolve_type_ref(&field.ty).unwrap_or(Type::Int);
                if declaration.is_public && !self.type_is_public(ty) {
                    self.error(
                        field.ty.span,
                        "public struct field cannot expose a private type".to_owned(),
                    );
                }
                fields.push(StructFieldDefinition {
                    name: field.name,
                    ty,
                });
            }

            self.type_info.structs.push(StructDefinition {
                name: declaration.name,
                fields,
            });
        }
    }

    fn collect_function_signatures(&mut self, program: &Program) {
        for (index, function) in program.functions.iter().enumerate() {
            let module = self.module_at(function.name);
            let name = self.qualified_name(&module, self.text(function.name));
            let parameters: Vec<Type> = function
                .parameters
                .iter()
                .map(|parameter| self.resolve_type_ref(&parameter.ty).unwrap_or(Type::Int))
                .collect();
            let return_type = self
                .resolve_type_ref(&function.return_type)
                .unwrap_or(Type::Int);
            if self.text(function.name) == "init"
                && (!parameters.is_empty() || return_type != Type::Int)
            {
                self.error(
                    function.name,
                    "module initializer must have signature `fn init() -> int`".to_owned(),
                );
            }
            if function.is_public {
                for parameter in &function.parameters {
                    let ty = self
                        .type_info
                        .type_refs
                        .get(&parameter.ty.span)
                        .copied()
                        .unwrap_or(Type::Int);
                    if !self.type_is_public(ty) {
                        self.error(
                            parameter.ty.span,
                            "public function parameter cannot expose a private type".to_owned(),
                        );
                    }
                }
                if !self.type_is_public(return_type) {
                    self.error(
                        function.return_type.span,
                        "public function return type cannot expose a private type".to_owned(),
                    );
                }
            }
            let signature = FunctionSignature {
                id: FunctionId(index),
                parameters,
                return_type,
                is_async: function.is_async,
            };
            let id = FunctionId(index);
            self.function_visibility
                .insert(id, (module, function.is_public));
            let inserted = match self.functions.entry(name.clone()) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(signature);
                    self.type_info
                        .symbols
                        .insert(function.name, SymbolId::Function(id));
                    true
                }
                std::collections::hash_map::Entry::Occupied(_) => false,
            };
            if !inserted {
                self.error(function.name, format!("duplicate function `{name}`"));
            }
        }
    }

    fn resolve_type_ref(&mut self, type_ref: &TypeRef) -> Option<Type> {
        let ty = match &type_ref.kind {
            TypeKind::Int => Some(Type::Int),
            TypeKind::Bool => Some(Type::Bool),
            TypeKind::String => Some(Type::String),
            TypeKind::Named(name) => {
                let text = self.text(*name).to_owned();
                let builtin_type = match text.as_str() {
                    "Json" => Some(Type::Json),
                    "Map" => Some(Type::Map),
                    "Set" => Some(Type::Set),
                    "HttpRequest" => Some(Type::HttpRequest),
                    "HttpResponse" => Some(Type::HttpResponse),
                    "HttpRouter" => Some(Type::HttpRouter),
                    "HttpServer" => Some(Type::HttpServer),
                    "StringBuilder" => Some(Type::StringBuilder),
                    _ => None,
                };
                if let Some(ty) = builtin_type {
                    self.type_info.type_refs.insert(type_ref.span, ty);
                    return Some(ty);
                }
                let (qualified, external) = self.resolve_qualified(*name);
                match self.structs.get(&qualified).copied() {
                    Some(id) if !external || self.is_struct_public(id) => Some(Type::Struct(id)),
                    Some(_) => {
                        self.error(*name, format!("type `{text}` is private"));
                        None
                    }
                    None => {
                        self.error(*name, format!("unknown type `{text}`"));
                        None
                    }
                }
            }
            TypeKind::Array { element, length } => self
                .resolve_type_ref(element)
                .map(|element| self.array_type(element, *length)),
            TypeKind::Vector { element } => self
                .resolve_type_ref(element)
                .map(|element| self.vector_type(element)),
            TypeKind::Task { result } => self
                .resolve_type_ref(result)
                .map(|result| self.task_type(result)),
        };
        if let Some(ty) = ty {
            self.type_info.type_refs.insert(type_ref.span, ty);
        }
        ty
    }

    fn array_type(&mut self, element: Type, length: usize) -> Type {
        if let Some(index) = self
            .type_info
            .arrays
            .iter()
            .position(|array| array.element == element && array.length == length)
        {
            return Type::Array(ArrayId(index));
        }
        let id = ArrayId(self.type_info.arrays.len());
        self.type_info
            .arrays
            .push(ArrayDefinition { element, length });
        Type::Array(id)
    }

    fn vector_type(&mut self, element: Type) -> Type {
        if let Some(index) = self
            .type_info
            .vectors
            .iter()
            .position(|vector| vector.element == element)
        {
            return Type::Vector(VectorId(index));
        }
        let id = VectorId(self.type_info.vectors.len());
        self.type_info.vectors.push(VectorDefinition { element });
        Type::Vector(id)
    }

    fn task_type(&mut self, result: Type) -> Type {
        if let Some(index) = self
            .type_info
            .tasks
            .iter()
            .position(|task| task.result == result)
        {
            return Type::Task(TaskId(index));
        }
        let id = TaskId(self.type_info.tasks.len());
        self.type_info.tasks.push(TaskDefinition { result });
        Type::Task(id)
    }

    fn check_function(&mut self, function: &Function) {
        self.return_type = Some(
            self.type_info
                .type_refs
                .get(&function.return_type.span)
                .copied()
                .unwrap_or(Type::Int),
        );
        self.is_async = function.is_async;
        self.next_local_id = 0;
        self.scopes.clear();
        self.scopes.push(HashMap::new());

        for parameter in &function.parameters {
            let name = self.text(parameter.name).to_owned();
            let ty = self
                .type_info
                .type_refs
                .get(&parameter.ty.span)
                .copied()
                .unwrap_or(Type::Int);
            let inserted = match self
                .scopes
                .last_mut()
                .expect("function scope exists")
                .entry(name.clone())
            {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let id = LocalId(self.next_local_id);
                    self.next_local_id += 1;
                    entry.insert(LocalSymbol { id, ty });
                    self.type_info
                        .symbols
                        .insert(parameter.name, SymbolId::Local(id));
                    true
                }
                std::collections::hash_map::Entry::Occupied(_) => false,
            };
            if !inserted {
                self.error(parameter.name, format!("duplicate parameter `{name}`"));
            }
        }

        self.check_block(&function.body, false);
        if !block_always_returns(&function.body) {
            self.error(
                function.body.span,
                format!(
                    "function `{}` may finish without returning {}",
                    self.text(function.name),
                    self.type_text(self.return_type.unwrap_or(Type::Int))
                ),
            );
        }

        self.scopes.clear();
    }

    fn check_block(&mut self, block: &Block, create_scope: bool) {
        if create_scope {
            self.scopes.push(HashMap::new());
        }

        for statement in &block.statements {
            self.check_statement(statement);
        }

        if create_scope {
            self.scopes.pop();
        }
    }

    fn check_statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Let {
                name,
                declared_type,
                initializer,
            } => {
                let declared = declared_type
                    .as_ref()
                    .and_then(|declared| self.resolve_type_ref(declared));
                let initializer_type = self.check_expression(initializer);
                let ty = match (declared, initializer_type) {
                    (Some(declared), Some(actual)) => {
                        self.require_type(
                            Some(actual),
                            declared,
                            initializer.span,
                            "initializer value",
                        );
                        Some(declared)
                    }
                    (Some(declared), None) => Some(declared),
                    (None, actual) => actual,
                };
                let name_text = self.text(*name).to_owned();
                let is_duplicate = self
                    .scopes
                    .last()
                    .is_some_and(|scope| scope.contains_key(&name_text));

                if is_duplicate {
                    self.error(*name, format!("duplicate local `{name_text}`"));
                } else if let Some(ty) = ty {
                    let id = LocalId(self.next_local_id);
                    self.next_local_id += 1;
                    self.scopes
                        .last_mut()
                        .expect("function scope exists")
                        .insert(name_text, LocalSymbol { id, ty });
                    self.type_info.symbols.insert(*name, SymbolId::Local(id));
                }
            }
            StatementKind::Assignment { name, value } => {
                let name_text = self.text(*name).to_owned();
                let value_type = self.check_expression(value);
                match self.find_local(&name_text) {
                    None => self.error(*name, format!("unknown local `{name_text}`")),
                    Some(expected) => {
                        self.type_info
                            .symbols
                            .insert(*name, SymbolId::Local(expected.id));
                        self.require_type(value_type, expected.ty, value.span, "assignment value");
                    }
                }
            }
            StatementKind::FieldAssignment { base, field, value } => {
                let base_text = self.text(*base).to_owned();
                let value_type = self.check_expression(value);
                let Some(local) = self.find_local(&base_text) else {
                    self.error(*base, format!("unknown local `{base_text}`"));
                    return;
                };
                self.type_info
                    .symbols
                    .insert(*base, SymbolId::Local(local.id));
                let Type::Struct(id) = local.ty else {
                    self.error(
                        *base,
                        format!(
                            "field assignment requires a struct local, found {}",
                            self.type_text(local.ty)
                        ),
                    );
                    return;
                };
                let fields = self.struct_fields(id);
                let field_name = self.text(*field).to_owned();
                match fields
                    .iter()
                    .position(|candidate| self.text(candidate.name) == field_name)
                {
                    Some(index) => {
                        self.type_info.field_resolutions.insert(*field, (id, index));
                        self.require_type(
                            value_type,
                            fields[index].ty,
                            value.span,
                            "field assignment value",
                        );
                    }
                    None => self.error(
                        *field,
                        format!(
                            "struct `{}` has no field `{field_name}`",
                            self.type_text(local.ty)
                        ),
                    ),
                }
            }
            StatementKind::IndexAssignment { base, index, value } => {
                let base_text = self.text(*base).to_owned();
                let index_type = self.check_expression(index);
                self.require_type(index_type, Type::Int, index.span, "array index");
                let value_type = self.check_expression(value);
                let Some(local) = self.find_local(&base_text) else {
                    self.error(*base, format!("unknown local `{base_text}`"));
                    return;
                };
                self.type_info
                    .symbols
                    .insert(*base, SymbolId::Local(local.id));
                match local.ty {
                    Type::Array(id) => {
                        if let Some(array) = self.type_info.arrays.get(id.0).copied() {
                            self.require_type(
                                value_type,
                                array.element,
                                value.span,
                                "array element value",
                            );
                        }
                    }
                    Type::Vector(id) => {
                        if let Some(vector) = self.type_info.vectors.get(id.0).copied() {
                            self.require_type(
                                value_type,
                                vector.element,
                                value.span,
                                "vector element value",
                            );
                        }
                    }
                    other => {
                        self.error(
                            *base,
                            format!(
                                "index assignment requires an array or vector local, found {}",
                                self.type_text(other)
                            ),
                        );
                    }
                }
            }
            StatementKind::PathAssignment {
                base,
                accesses,
                value,
            } => {
                let base_text = self.text(*base).to_owned();
                let value_type = self.check_expression(value);
                let Some(local) = self.find_local(&base_text) else {
                    self.error(*base, format!("unknown local `{base_text}`"));
                    return;
                };
                self.type_info
                    .symbols
                    .insert(*base, SymbolId::Local(local.id));
                self.type_info.expression_types.insert(*base, local.ty);
                let mut current = local.ty;
                for access in accesses {
                    match access {
                        AssignmentAccess::Field(field) => {
                            let Type::Struct(id) = current else {
                                self.error(
                                    *field,
                                    format!(
                                        "field assignment requires a struct, found {}",
                                        self.type_text(current)
                                    ),
                                );
                                return;
                            };
                            let fields = self.struct_fields(id);
                            let field_name = self.text(*field).to_owned();
                            match fields
                                .iter()
                                .position(|candidate| self.text(candidate.name) == field_name)
                            {
                                Some(index) => {
                                    self.type_info.field_resolutions.insert(*field, (id, index));
                                    current = fields[index].ty;
                                }
                                None => {
                                    self.error(
                                        *field,
                                        format!(
                                            "struct `{}` has no field `{field_name}`",
                                            self.type_text(Type::Struct(id))
                                        ),
                                    );
                                    return;
                                }
                            }
                        }
                        AssignmentAccess::Index(index) => {
                            let index_type = self.check_expression(index);
                            self.require_type(
                                index_type,
                                Type::Int,
                                index.span,
                                "array index",
                            );
                            current = match current {
                                Type::Array(id) => match self.type_info.arrays.get(id.0) {
                                    Some(array) => array.element,
                                    None => return,
                                },
                                Type::Vector(id) => match self.type_info.vectors.get(id.0) {
                                    Some(vector) => vector.element,
                                    None => return,
                                },
                                other => {
                                    self.error(
                                        index.span,
                                        format!(
                                            "index assignment requires an array or vector, found {}",
                                            self.type_text(other)
                                        ),
                                    );
                                    return;
                                }
                            };
                        }
                    }
                }
                self.require_type(value_type, current, value.span, "assignment value");
            }
            StatementKind::Print { value } => {
                self.check_expression(value);
            }
            StatementKind::If {
                condition,
                then_block,
                else_block,
            } => {
                self.check_condition(condition, "if");
                self.check_block(then_block, true);
                if let Some(block) = else_block {
                    self.check_block(block, true);
                }
            }
            StatementKind::While { condition, body } => {
                self.check_condition(condition, "while");
                self.check_block(body, true);
            }
            StatementKind::Return { value } => {
                let actual = self.check_expression(value);
                if let Some(expected) = self.return_type {
                    self.require_type(actual, expected, value.span, "return value");
                }
            }
            StatementKind::Expression { expression } => {
                self.check_expression(expression);
            }
        }
    }

    fn check_condition(&mut self, expression: &Expr, context: &str) {
        let actual = self.check_expression(expression);
        if let Some(actual) = actual {
            if actual != Type::Bool {
                self.error(
                    expression.span,
                    format!(
                        "{context} condition must be bool, found {}",
                        self.type_text(actual)
                    ),
                );
            }
        }
    }

    fn check_expression(&mut self, expression: &Expr) -> Option<Type> {
        let ty = match &expression.kind {
            ExprKind::IntegerLiteral { .. } => Some(Type::Int),
            ExprKind::StringLiteral { .. } => Some(Type::String),
            ExprKind::BoolLiteral(_) => Some(Type::Bool),
            ExprKind::Variable { name } => {
                let name_text = self.text(*name).to_owned();
                match self.find_local(&name_text) {
                    Some(symbol) => {
                        self.type_info
                            .symbols
                            .insert(*name, SymbolId::Local(symbol.id));
                        Some(symbol.ty)
                    }
                    None => {
                        self.error(*name, format!("unknown local `{name_text}`"));
                        None
                    }
                }
            }
            ExprKind::FieldAccess { base, field } => self.check_field_access(base, *field),
            ExprKind::Index { base, index } => self.check_index(base, index),
            ExprKind::ArrayLiteral { elements } => {
                self.check_array_literal(expression.span, elements)
            }
            ExprKind::StructLiteral { name, fields } => self.check_struct_literal(*name, fields),
            ExprKind::Call { name, arguments } => self.check_call(*name, arguments),
            ExprKind::Unary { operator, operand } => {
                let operand_type = self.check_expression(operand);
                if *operator == UnaryOperator::Await {
                    if !self.is_async {
                        self.error(
                            expression.span,
                            "`await` is only allowed in async functions".to_owned(),
                        );
                    }
                    match operand_type {
                        Some(Type::Task(id)) => {
                            self.type_info.tasks.get(id.0).map(|task| task.result)
                        }
                        Some(other) => {
                            self.error(
                                operand.span,
                                format!("`await` expects a task, found {}", self.type_text(other)),
                            );
                            None
                        }
                        None => None,
                    }
                } else {
                let (expected, result) = match operator {
                    UnaryOperator::Negate => (Type::Int, Type::Int),
                    UnaryOperator::Not => (Type::Bool, Type::Bool),
                    UnaryOperator::Await => unreachable!(),
                };
                self.require_type(
                    operand_type,
                    expected,
                    operand.span,
                    match operator {
                        UnaryOperator::Negate => "unary `-` operand",
                        UnaryOperator::Not => "`!` operand",
                        UnaryOperator::Await => unreachable!(),
                    },
                )
                .map(|_| result)
                }
            }
            ExprKind::Binary {
                left,
                operator,
                right,
            } => self.check_binary(left, *operator, right, expression.span),
        };
        if let Some(ty) = ty {
            self.type_info.expression_types.insert(expression.span, ty);
        }
        ty
    }

    fn check_index(&mut self, base: &Expr, index: &Expr) -> Option<Type> {
        let base_type = self.check_expression(base);
        let index_type = self.check_expression(index);

        match base_type {
            Some(Type::Array(id)) => {
                self.require_type(index_type, Type::Int, index.span, "array index");
                self.type_info.arrays.get(id.0).map(|array| array.element)
            }
            Some(Type::Vector(id)) => {
                self.require_type(index_type, Type::Int, index.span, "vector index");
                self.type_info
                    .vectors
                    .get(id.0)
                    .map(|vector| vector.element)
            }
            Some(Type::String) => {
                self.require_type(index_type, Type::Int, index.span, "string index");
                Some(Type::Int)
            }
            Some(other) => {
                self.error(
                    base.span,
                    format!(
                        "indexing requires an array or string, found {}",
                        self.type_text(other)
                    ),
                );
                None
            }
            None => None,
        }
    }

    fn check_array_literal(&mut self, span: Span, elements: &[Expr]) -> Option<Type> {
        let Some(first) = elements.first() else {
            self.error(
                span,
                "array literals must have at least one element".to_owned(),
            );
            return None;
        };

        let element_type = self.check_expression(first)?;
        let mut consistent = true;
        for element in &elements[1..] {
            let actual = self.check_expression(element);
            if self
                .require_type(actual, element_type, element.span, "array element")
                .is_none()
            {
                consistent = false;
            }
        }

        consistent.then(|| self.array_type(element_type, elements.len()))
    }

    fn check_struct_literal(
        &mut self,
        name: Span,
        initializers: &[axle_parser::FieldInitializer],
    ) -> Option<Type> {
        let struct_name = self.text(name).to_owned();
        let (qualified_name, external) = self.resolve_qualified(name);
        let Some(id) = self.structs.get(&qualified_name).copied() else {
            for initializer in initializers {
                self.check_expression(&initializer.value);
            }
            self.error(name, format!("unknown struct `{struct_name}`"));
            return None;
        };
        if external && !self.is_struct_public(id) {
            self.error(name, format!("struct `{struct_name}` is private"));
            return None;
        }
        self.type_info.symbols.insert(name, SymbolId::Struct(id));
        let fields = self.struct_fields(id);
        let mut provided = vec![false; fields.len()];

        for initializer in initializers {
            let field_name = self.text(initializer.name).to_owned();
            match fields
                .iter()
                .position(|field| self.text(field.name) == field_name)
            {
                Some(index) => {
                    if provided[index] {
                        self.error(
                            initializer.name,
                            format!("duplicate field initializer `{field_name}`"),
                        );
                    }
                    provided[index] = true;
                    self.type_info
                        .field_resolutions
                        .insert(initializer.name, (id, index));
                    let actual = self.check_expression(&initializer.value);
                    self.require_type(
                        actual,
                        fields[index].ty,
                        initializer.value.span,
                        "field value",
                    );
                }
                None => {
                    self.check_expression(&initializer.value);
                    self.error(
                        initializer.name,
                        format!("struct `{struct_name}` has no field `{field_name}`"),
                    );
                }
            }
        }

        for (index, field) in fields.iter().enumerate() {
            if !provided[index] {
                self.error(
                    name,
                    format!(
                        "missing field `{}` in struct `{struct_name}`",
                        self.text(field.name)
                    ),
                );
            }
        }

        Some(Type::Struct(id))
    }

    fn check_field_access(&mut self, base: &Expr, field: Span) -> Option<Type> {
        let base_type = self.check_expression(base);
        let Some(Type::Struct(id)) = base_type else {
            if let Some(base_type) = base_type {
                self.error(
                    field,
                    format!(
                        "field access requires a struct, found {}",
                        self.type_text(base_type)
                    ),
                );
            }
            return None;
        };

        let fields = self.struct_fields(id);
        let field_name = self.text(field).to_owned();
        match fields
            .iter()
            .position(|candidate| self.text(candidate.name) == field_name)
        {
            Some(index) => {
                self.type_info.field_resolutions.insert(field, (id, index));
                Some(fields[index].ty)
            }
            None => {
                self.error(
                    field,
                    format!(
                        "struct `{}` has no field `{field_name}`",
                        self.type_text(Type::Struct(id))
                    ),
                );
                None
            }
        }
    }

    fn struct_fields(&self, id: StructId) -> Vec<StructFieldDefinition> {
        self.type_info
            .structs
            .get(id.0)
            .map(|definition| definition.fields.clone())
            .unwrap_or_default()
    }

    fn check_call(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        let function_name = self.text(name).to_owned();
        let (qualified_name, external) = self.resolve_qualified(name);
        let module = self.module_at(name);
        let local_name = self.qualified_name(&module, &function_name);
        if function_name == "init" {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(
                name,
                "`init` is called automatically and cannot be called directly".to_owned(),
            );
            return None;
        }
        if !external && function_name == "len" && !self.functions.contains_key(&local_name) {
            return self.check_length_builtin(name, arguments);
        }
        if !external && function_name == "substring" && !self.functions.contains_key(&local_name) {
            return self.check_substring_builtin(name, arguments);
        }
        if !external && function_name == "index_of" && !self.functions.contains_key(&local_name) {
            return self.check_index_of_builtin(name, arguments);
        }
        if !external && function_name == "vec" && !self.functions.contains_key(&local_name) {
            return self.check_vector_builtin(name, arguments);
        }
        if !external && function_name == "push" && !self.functions.contains_key(&local_name) {
            return self.check_push_builtin(name, arguments);
        }
        if !external && function_name == "pop" && !self.functions.contains_key(&local_name) {
            return self.check_pop_builtin(name, arguments);
        }
        if !external && function_name == "spawn" && !self.functions.contains_key(&local_name) {
            return self.check_task_builtin(name, arguments, Builtin::Spawn);
        }
        if !external && function_name == "run" && !self.functions.contains_key(&local_name) {
            return self.check_task_builtin(name, arguments, Builtin::Run);
        }
        if !external && function_name == "sleep" && !self.functions.contains_key(&local_name) {
            if arguments.len() != 1 {
                for argument in arguments {
                    self.check_expression(argument);
                }
                self.error(name, "builtin `sleep` expects 1 argument".to_owned());
                return None;
            }
            let actual = self.check_expression(&arguments[0]);
            self.require_type(actual, Type::Int, arguments[0].span, "`sleep` duration");
            if actual == Some(Type::Int) {
                self.type_info
                    .symbols
                    .insert(name, SymbolId::Builtin(Builtin::Sleep));
                return Some(self.task_type(Type::Int));
            }
            return None;
        }
        if !external {
            let builtin = match function_name.as_str() {
                "log" => Some(Builtin::Log),
                "time_monotonic_ms" => Some(Builtin::TimeMonotonic),
                "time_unix_ms" => Some(Builtin::TimeUnix),
                "time_sleep_ms" => Some(Builtin::TimeSleep),
                "json_parse" => Some(Builtin::JsonParse),
                "json_serialize" => Some(Builtin::JsonSerialize),
                "json_object" => Some(Builtin::JsonObject),
                "json_array" => Some(Builtin::JsonArray),
                "json_string" => Some(Builtin::JsonString),
                "json_number" => Some(Builtin::JsonNumber),
                "json_bool" => Some(Builtin::JsonBool),
                "json_object_set" => Some(Builtin::JsonObjectSet),
                "json_object_get" => Some(Builtin::JsonObjectGet),
                "json_array_append" => Some(Builtin::JsonArrayAppend),
                "json_array_get" => Some(Builtin::JsonArrayGet),
                "map_new" => Some(Builtin::MapNew),
                "map_set" => Some(Builtin::MapSet),
                "map_get" => Some(Builtin::MapGet),
                "map_remove" => Some(Builtin::MapRemove),
                "map_size" => Some(Builtin::MapSize),
                "set_new" => Some(Builtin::SetNew),
                "set_add" => Some(Builtin::SetAdd),
                "set_contains" => Some(Builtin::SetContains),
                "set_remove" => Some(Builtin::SetRemove),
                "set_size" => Some(Builtin::SetSize),
                "http_router_new" => Some(Builtin::HttpRouterNew),
                "http_router_add" => Some(Builtin::HttpRouterAdd),
                "http_serve" => Some(Builtin::HttpServe),
                "http_request_method" => Some(Builtin::HttpRequestMethod),
                "http_request_path" => Some(Builtin::HttpRequestPath),
                "http_request_body" => Some(Builtin::HttpRequestBody),
                "http_request_header" => Some(Builtin::HttpRequestHeader),
                "http_response_status" => Some(Builtin::HttpResponseStatus),
                "http_response_body" => Some(Builtin::HttpResponseBody),
                "http_response_header" => Some(Builtin::HttpResponseHeader),
                "builder_new" => Some(Builtin::BuilderNew),
                "builder_append" => Some(Builtin::BuilderAppend),
                "builder_to_string" => Some(Builtin::BuilderToString),
                _ => None,
            };
            if let Some(builtin) = builtin {
                return self.check_service_builtin(name, arguments, builtin);
            }
        }
        let Some(signature) = self.functions.get(&qualified_name).cloned() else {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(name, format!("unknown function `{function_name}`"));
            return None;
        };
        if external && !self.is_function_public(signature.id) {
            self.error(name, format!("function `{function_name}` is private"));
            return None;
        }
        self.type_info
            .symbols
            .insert(name, SymbolId::Function(signature.id));

        if arguments.len() != signature.parameters.len() {
            self.error(
                name,
                format!(
                    "function `{function_name}` expects {} argument(s), found {}",
                    signature.parameters.len(),
                    arguments.len()
                ),
            );
        }

        for (index, argument) in arguments.iter().enumerate() {
            let actual = self.check_expression(argument);
            if let Some(expected) = signature.parameters.get(index) {
                self.require_type(actual, *expected, argument.span, "function argument");
            }
        }

        if signature.is_async {
            Some(self.task_type(signature.return_type))
        } else {
            Some(signature.return_type)
        }
    }

    fn check_service_builtin(
        &mut self,
        name: Span,
        arguments: &[Expr],
        builtin: Builtin,
    ) -> Option<Type> {
        let result = match builtin {
            Builtin::Log => {
                self.require_arity(name, arguments, 2, "log")?;
                self.require_expr_type(&arguments[0], Type::Int, "log level");
                self.require_expr_type(&arguments[1], Type::String, "log message");
                Type::Int
            }
            Builtin::TimeMonotonic | Builtin::TimeUnix => {
                self.require_arity(name, arguments, 0, "time builtin")?;
                Type::Int
            }
            Builtin::TimeSleep => {
                self.require_arity(name, arguments, 1, "time_sleep_ms")?;
                self.require_expr_type(&arguments[0], Type::Int, "time_sleep_ms duration");
                Type::Int
            }
            Builtin::JsonParse => {
                self.require_arity(name, arguments, 1, "json_parse")?;
                self.require_expr_type(&arguments[0], Type::String, "json_parse text");
                Type::Json
            }
            Builtin::JsonSerialize => {
                self.require_arity(name, arguments, 1, "json_serialize")?;
                self.require_expr_type(&arguments[0], Type::Json, "json_serialize value");
                Type::String
            }
            Builtin::JsonObject | Builtin::JsonArray => {
                self.require_arity(name, arguments, 0, "json constructor")?;
                Type::Json
            }
            Builtin::JsonString => {
                self.require_arity(name, arguments, 1, "json_string")?;
                self.require_expr_type(&arguments[0], Type::String, "json_string value");
                Type::Json
            }
            Builtin::JsonNumber => {
                self.require_arity(name, arguments, 1, "json_number")?;
                self.require_expr_type(&arguments[0], Type::Int, "json_number value");
                Type::Json
            }
            Builtin::JsonBool => {
                self.require_arity(name, arguments, 1, "json_bool")?;
                self.require_expr_type(&arguments[0], Type::Bool, "json_bool value");
                Type::Json
            }
            Builtin::JsonObjectSet => {
                self.require_arity(name, arguments, 3, "json_object_set")?;
                self.require_expr_type(&arguments[0], Type::Json, "JSON object");
                self.require_expr_type(&arguments[1], Type::String, "JSON key");
                self.require_expr_type(&arguments[2], Type::Json, "JSON value");
                Type::Bool
            }
            Builtin::JsonObjectGet => {
                self.require_arity(name, arguments, 2, "json_object_get")?;
                self.require_expr_type(&arguments[0], Type::Json, "JSON object");
                self.require_expr_type(&arguments[1], Type::String, "JSON key");
                Type::Json
            }
            Builtin::JsonArrayAppend => {
                self.require_arity(name, arguments, 2, "json_array_append")?;
                self.require_expr_type(&arguments[0], Type::Json, "JSON array");
                self.require_expr_type(&arguments[1], Type::Json, "JSON value");
                Type::Bool
            }
            Builtin::JsonArrayGet => {
                self.require_arity(name, arguments, 2, "json_array_get")?;
                self.require_expr_type(&arguments[0], Type::Json, "JSON array");
                self.require_expr_type(&arguments[1], Type::Int, "JSON index");
                Type::Json
            }
            Builtin::MapNew => {
                self.require_arity(name, arguments, 0, "map_new")?;
                Type::Map
            }
            Builtin::MapSet => {
                self.require_arity(name, arguments, 3, "map_set")?;
                self.require_expr_type(&arguments[0], Type::Map, "map");
                self.require_expr_type(&arguments[1], Type::String, "map key");
                self.require_expr_type(&arguments[2], Type::Int, "map value");
                Type::Bool
            }
            Builtin::MapGet => {
                self.require_arity(name, arguments, 2, "map_get")?;
                self.require_expr_type(&arguments[0], Type::Map, "map");
                self.require_expr_type(&arguments[1], Type::String, "map key");
                Type::Int
            }
            Builtin::MapRemove => {
                self.require_arity(name, arguments, 2, "map_remove")?;
                self.require_expr_type(&arguments[0], Type::Map, "map");
                self.require_expr_type(&arguments[1], Type::String, "map key");
                Type::Bool
            }
            Builtin::MapSize => {
                self.require_arity(name, arguments, 1, "map_size")?;
                self.require_expr_type(&arguments[0], Type::Map, "map");
                Type::Int
            }
            Builtin::SetNew => {
                self.require_arity(name, arguments, 0, "set_new")?;
                Type::Set
            }
            Builtin::SetAdd | Builtin::SetRemove | Builtin::SetContains => {
                self.require_arity(name, arguments, 2, "set operation")?;
                self.require_expr_type(&arguments[0], Type::Set, "set");
                self.require_expr_type(&arguments[1], Type::String, "set key");
                Type::Bool
            }
            Builtin::SetSize => {
                self.require_arity(name, arguments, 1, "set_size")?;
                self.require_expr_type(&arguments[0], Type::Set, "set");
                Type::Int
            }
            Builtin::BuilderNew => {
                self.require_arity(name, arguments, 0, "builder_new")?;
                Type::StringBuilder
            }
            Builtin::BuilderAppend => {
                self.require_arity(name, arguments, 2, "builder_append")?;
                self.require_expr_type(&arguments[0], Type::StringBuilder, "string builder");
                self.require_expr_type(&arguments[1], Type::String, "appended text");
                Type::StringBuilder
            }
            Builtin::BuilderToString => {
                self.require_arity(name, arguments, 1, "builder_to_string")?;
                self.require_expr_type(&arguments[0], Type::StringBuilder, "string builder");
                Type::String
            }
            Builtin::HttpRequestMethod | Builtin::HttpRequestPath
            | Builtin::HttpRequestBody => {
                self.require_arity(name, arguments, 1, "HTTP request accessor")?;
                self.require_expr_type(&arguments[0], Type::HttpRequest, "HTTP request");
                Type::String
            }
            Builtin::HttpRequestHeader => {
                self.require_arity(name, arguments, 2, "http_request_header")?;
                self.require_expr_type(&arguments[0], Type::HttpRequest, "HTTP request");
                self.require_expr_type(&arguments[1], Type::String, "header name");
                Type::String
            }
            Builtin::HttpResponseStatus => {
                self.require_arity(name, arguments, 2, "http_response_status")?;
                self.require_expr_type(&arguments[0], Type::HttpResponse, "HTTP response");
                self.require_expr_type(&arguments[1], Type::Int, "HTTP status");
                Type::Int
            }
            Builtin::HttpResponseBody => {
                self.require_arity(name, arguments, 2, "http_response_body")?;
                self.require_expr_type(&arguments[0], Type::HttpResponse, "HTTP response");
                self.require_expr_type(&arguments[1], Type::String, "HTTP body");
                Type::Int
            }
            Builtin::HttpResponseHeader => {
                self.require_arity(name, arguments, 3, "http_response_header")?;
                self.require_expr_type(&arguments[0], Type::HttpResponse, "HTTP response");
                self.require_expr_type(&arguments[1], Type::String, "header name");
                self.require_expr_type(&arguments[2], Type::String, "header value");
                Type::Int
            }
            Builtin::HttpRouterNew => {
                self.require_arity(name, arguments, 0, "http_router_new")?;
                Type::HttpRouter
            }
            Builtin::HttpRouterAdd => {
                self.require_arity(name, arguments, 4, "http_router_add")?;
                self.require_expr_type(&arguments[0], Type::HttpRouter, "HTTP router");
                self.require_expr_type(&arguments[1], Type::String, "HTTP method");
                self.require_expr_type(&arguments[2], Type::String, "HTTP path");
                match &arguments[3].kind {
                    ExprKind::Variable { name } => {
                        let handler_name = self.text(*name).to_owned();
                        let (qualified, _) = self.resolve_qualified(*name);
                        let Some(signature) = self.functions.get(&qualified).cloned() else {
                            self.error(*name, format!("unknown route handler `{handler_name}`"));
                            return None;
                        };
                        self.type_info
                            .symbols
                            .insert(*name, SymbolId::Function(signature.id));
                        if signature.parameters.len() != 2
                            || signature.parameters[0] != Type::HttpRequest
                            || signature.parameters[1] != Type::HttpResponse
                            || signature.return_type != Type::Int
                        {
                            self.error(
                                *name,
                                "route handler must have signature `(HttpRequest, HttpResponse) -> int`"
                                    .to_owned(),
                            );
                            return None;
                        }
                    }
                    ExprKind::StringLiteral { literal } => {
                        let handler_name = self.text(*literal).to_owned();
                        let handler_name = handler_name
                            .strip_prefix('"')
                            .and_then(|text| text.strip_suffix('"'))
                            .unwrap_or("");
                        let mut found = false;
                        for (qualified, signature) in &self.functions {
                            if qualified.rsplit("::").next() == Some(handler_name)
                                && signature.parameters.len() == 2
                                && signature.parameters[0] == Type::HttpRequest
                                && signature.parameters[1] == Type::HttpResponse
                                && signature.return_type == Type::Int
                            {
                                found = true;
                                break;
                            }
                        }
                        if !found {
                            self.error(
                                *literal,
                                format!("unknown route handler `{handler_name}`"),
                            );
                            return None;
                        }
                        for (qualified, signature) in &self.functions {
                            if qualified.rsplit("::").next() == Some(handler_name) {
                                self.type_info
                                    .symbols
                                    .insert(arguments[3].span, SymbolId::Function(signature.id));
                                break;
                            }
                        }
                    }
                    _ => {
                        self.error(arguments[3].span, "route handler must be a named function".to_owned());
                        return None;
                    }
                }
                Type::Int
            }
            Builtin::HttpServe => {
                self.require_arity(name, arguments, 3, "http_serve")?;
                self.require_expr_type(&arguments[0], Type::HttpRouter, "HTTP router");
                self.require_expr_type(&arguments[1], Type::String, "listen address");
                self.require_expr_type(&arguments[2], Type::Int, "listen port");
                Type::Int
            }
            _ => return None,
        };
        self.type_info.symbols.insert(name, SymbolId::Builtin(builtin));
        Some(result)
    }

    fn require_arity(
        &mut self,
        name: Span,
        arguments: &[Expr],
        expected: usize,
        builtin: &str,
    ) -> Option<()> {
        if arguments.len() == expected {
            Some(())
        } else {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(
                name,
                format!("builtin `{builtin}` expects {expected} argument(s), found {}", arguments.len()),
            );
            None
        }
    }

    fn require_expr_type(&mut self, expression: &Expr, expected: Type, context: &str) {
        let actual = self.check_expression(expression);
        self.require_type(actual, expected, expression.span, context);
    }

    fn check_task_builtin(
        &mut self,
        name: Span,
        arguments: &[Expr],
        builtin: Builtin,
    ) -> Option<Type> {
        if arguments.len() != 1 {
            for argument in arguments {
                self.check_expression(argument);
            }
            let builtin_name = match builtin {
                Builtin::Spawn => "spawn",
                Builtin::Run => "run",
                _ => "task builtin",
            };
            self.error(
                name,
                format!("builtin `{builtin_name}` expects 1 argument"),
            );
            return None;
        }

        let argument_type = self.check_expression(&arguments[0]);
        let Some(Type::Task(id)) = argument_type else {
            self.error(arguments[0].span, "expected a task value".to_owned());
            return None;
        };
        let result = self.type_info.tasks.get(id.0).map(|task| task.result)?;
        self.type_info
            .symbols
            .insert(name, SymbolId::Builtin(builtin));
        Some(match builtin {
            Builtin::Spawn => Type::Task(id),
            Builtin::Run => result,
            _ => return None,
        })
    }

    fn check_length_builtin(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        if arguments.len() != 1 {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(
                name,
                format!(
                    "builtin `len` expects 1 argument, found {}",
                    arguments.len()
                ),
            );
            return None;
        }

        let argument = &arguments[0];
        let argument_type = self.check_expression(argument);
        match argument_type {
            Some(Type::String | Type::Array(_) | Type::Vector(_)) => {
                self.type_info
                    .symbols
                    .insert(name, SymbolId::Builtin(Builtin::Length));
                Some(Type::Int)
            }
            Some(other) => {
                self.error(
                    argument.span,
                    format!(
                        "`len` expects a string or array, found {}",
                        self.type_text(other)
                    ),
                );
                None
            }
            None => None,
        }
    }

    fn check_substring_builtin(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        if arguments.len() != 3 {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(
                name,
                format!(
                    "builtin `substring` expects 3 arguments, found {}",
                    arguments.len()
                ),
            );
            return None;
        }

        let text_type = self.check_expression(&arguments[0]);
        let start_type = self.check_expression(&arguments[1]);
        let length_type = self.check_expression(&arguments[2]);
        if text_type != Some(Type::String) {
            self.require_type(text_type, Type::String, arguments[0].span, "substring text");
        }
        self.require_type(start_type, Type::Int, arguments[1].span, "substring start");
        self.require_type(
            length_type,
            Type::Int,
            arguments[2].span,
            "substring length",
        );
        if text_type == Some(Type::String)
            && start_type == Some(Type::Int)
            && length_type == Some(Type::Int)
        {
            self.type_info
                .symbols
                .insert(name, SymbolId::Builtin(Builtin::Substring));
            Some(Type::String)
        } else {
            None
        }
    }

    fn check_index_of_builtin(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        if arguments.len() != 2 {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(
                name,
                format!(
                    "builtin `index_of` expects 2 arguments, found {}",
                    arguments.len()
                ),
            );
            return None;
        }

        let text_type = self.check_expression(&arguments[0]);
        let needle_type = self.check_expression(&arguments[1]);
        if text_type != Some(Type::String) {
            self.require_type(text_type, Type::String, arguments[0].span, "index_of text");
        }
        if needle_type != Some(Type::String) {
            self.require_type(
                needle_type,
                Type::String,
                arguments[1].span,
                "index_of needle",
            );
        }
        if text_type == Some(Type::String) && needle_type == Some(Type::String) {
            self.type_info
                .symbols
                .insert(name, SymbolId::Builtin(Builtin::IndexOf));
            Some(Type::Int)
        } else {
            None
        }
    }

    fn check_vector_builtin(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        let Some(first) = arguments.first() else {
            self.error(
                name,
                "builtin `vec` needs at least one initial element".to_owned(),
            );
            return None;
        };
        let element_type = self.check_expression(first)?;
        for argument in &arguments[1..] {
            let actual = self.check_expression(argument);
            self.require_type(actual, element_type, argument.span, "vector element");
        }
        self.type_info
            .symbols
            .insert(name, SymbolId::Builtin(Builtin::Vector));
        Some(self.vector_type(element_type))
    }

    fn check_push_builtin(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        if arguments.len() != 2 {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(
                name,
                format!(
                    "builtin `push` expects 2 arguments, found {}",
                    arguments.len()
                ),
            );
            return None;
        }
        let vector_type = self.check_expression(&arguments[0])?;
        let actual = self.check_expression(&arguments[1]);
        let Type::Vector(id) = vector_type else {
            self.error(
                arguments[0].span,
                "builtin `push` expects a vector".to_owned(),
            );
            return None;
        };
        let element = self
            .type_info
            .vectors
            .get(id.0)
            .map(|vector| vector.element)?;
        self.require_type(actual, element, arguments[1].span, "push value");
        self.type_info
            .symbols
            .insert(name, SymbolId::Builtin(Builtin::Push));
        Some(vector_type)
    }

    fn check_pop_builtin(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        if arguments.len() != 1 {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(
                name,
                format!(
                    "builtin `pop` expects 1 argument, found {}",
                    arguments.len()
                ),
            );
            return None;
        }
        let vector_type = self.check_expression(&arguments[0])?;
        let Type::Vector(id) = vector_type else {
            self.error(
                arguments[0].span,
                "builtin `pop` expects a vector".to_owned(),
            );
            return None;
        };
        let element = self
            .type_info
            .vectors
            .get(id.0)
            .map(|vector| vector.element)?;
        self.type_info
            .symbols
            .insert(name, SymbolId::Builtin(Builtin::Pop));
        Some(element)
    }

    fn check_binary(
        &mut self,
        left: &Expr,
        operator: BinaryOperator,
        right: &Expr,
        span: Span,
    ) -> Option<Type> {
        let left_type = self.check_expression(left);
        let right_type = self.check_expression(right);
        let (Some(left_type), Some(right_type)) = (left_type, right_type) else {
            return None;
        };
        if matches!(operator, BinaryOperator::Divide | BinaryOperator::Remainder)
            && self.integer_expression_is_zero(right)
        {
            self.error(
                right.span,
                format!(
                    "division or remainder by zero for operator `{}`",
                    operator_text(operator)
                ),
            );
            return None;
        }

        match operator {
            BinaryOperator::Add if left_type == Type::String || right_type == Type::String => {
                if left_type == Type::String && right_type == Type::String {
                    Some(Type::String)
                } else {
                    self.error(
                        span,
                        format!(
                            "operator `+` requires both operands to be int or both string, found {} and {}",
                            self.type_text(left_type),
                            self.type_text(right_type)
                        ),
                    );
                    None
                }
            }
            BinaryOperator::Add
            | BinaryOperator::Subtract
            | BinaryOperator::Multiply
            | BinaryOperator::Divide
            | BinaryOperator::Remainder => self.require_binary_types(
                left_type,
                right_type,
                Type::Int,
                Type::Int,
                span,
                operator_text(operator),
            ),
            BinaryOperator::Less
            | BinaryOperator::LessEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterEqual => self.require_binary_types(
                left_type,
                right_type,
                Type::Int,
                Type::Bool,
                span,
                operator_text(operator),
            ),
            BinaryOperator::And | BinaryOperator::Or => self.require_binary_types(
                left_type,
                right_type,
                Type::Bool,
                Type::Bool,
                span,
                operator_text(operator),
            ),
            BinaryOperator::Equal | BinaryOperator::NotEqual => {
                if left_type == right_type {
                    Some(Type::Bool)
                } else {
                    self.error(
                        span,
                        format!(
                            "equality operands must have the same type, found {} and {}",
                            self.type_text(left_type),
                            self.type_text(right_type)
                        ),
                    );
                    None
                }
            }
        }
    }

    fn require_binary_types(
        &mut self,
        left: Type,
        right: Type,
        expected: Type,
        result: Type,
        span: Span,
        operator: &str,
    ) -> Option<Type> {
        if left == expected && right == expected {
            Some(result)
        } else {
            self.error(
                span,
                format!(
                    "operator `{operator}` expects {} operands, found {} and {}",
                    self.type_text(expected),
                    self.type_text(left),
                    self.type_text(right)
                ),
            );
            None
        }
    }

    fn require_type(
        &mut self,
        actual: Option<Type>,
        expected: Type,
        span: Span,
        context: &str,
    ) -> Option<Type> {
        match actual {
            Some(actual) if actual == expected => Some(expected),
            Some(actual) => {
                self.error(
                    span,
                    format!(
                        "{context} must be {}, found {}",
                        self.type_text(expected),
                        self.type_text(actual)
                    ),
                );
                None
            }
            None => None,
        }
    }

    fn type_text(&self, ty: Type) -> String {
        match ty {
            Type::Struct(id) => self
                .type_info
                .structs
                .get(id.0)
                .map(|definition| self.text(definition.name).to_owned())
                .unwrap_or_else(|| "struct".to_owned()),
            Type::Array(id) => self
                .type_info
                .arrays
                .get(id.0)
                .map(|array| format!("[{}; {}]", self.type_text(array.element), array.length))
                .unwrap_or_else(|| "array".to_owned()),
            Type::Vector(id) => self
                .type_info
                .vectors
                .get(id.0)
                .map(|vector| format!("vec<{}>", self.type_text(vector.element)))
                .unwrap_or_else(|| "vector".to_owned()),
            Type::Task(id) => self
                .type_info
                .tasks
                .get(id.0)
                .map(|task| format!("task<{}>", self.type_text(task.result)))
                .unwrap_or_else(|| "task".to_owned()),
            other => other.to_string(),
        }
    }

    fn find_local(&self, name: &str) -> Option<LocalSymbol> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }

    fn text(&self, span: Span) -> &str {
        span.offset
            .checked_add(span.length)
            .and_then(|end| self.source.get(span.offset..end))
            .unwrap_or("")
    }

    fn module_at(&self, span: Span) -> String {
        self.modules
            .iter()
            .find(|module| span.offset >= module.start && span.offset < module.end)
            .map_or_else(String::new, |module| module.name.clone())
    }

    fn qualified_name(&self, module: &str, name: &str) -> String {
        if module.is_empty() {
            name.to_owned()
        } else {
            format!("{module}::{name}")
        }
    }

    fn resolve_qualified(&self, span: Span) -> (String, bool) {
        let text = self.text(span);
        let parts: Vec<_> = text.split("::").collect();
        let module = self.module_at(span);
        let Some(last) = parts.last().copied() else {
            return (String::new(), false);
        };
        if parts.len() == 1 {
            return (self.qualified_name(&module, last), false);
        }

        let mut target = module;
        for namespace in &parts[..parts.len() - 1] {
            let imported = self
                .modules
                .iter()
                .find(|candidate| candidate.name == target)
                .and_then(|candidate| candidate.imports.get(*namespace));
            let Some(imported) = imported else {
                return (format!("<unknown>::{text}"), true);
            };
            target = imported.clone();
        }
        (self.qualified_name(&target, last), true)
    }

    fn is_function_public(&self, id: FunctionId) -> bool {
        self.function_visibility
            .get(&id)
            .is_some_and(|(_, is_public)| *is_public)
    }

    fn is_struct_public(&self, id: StructId) -> bool {
        self.struct_visibility
            .get(&id)
            .is_some_and(|(_, is_public)| *is_public)
    }

    fn type_is_public(&self, ty: Type) -> bool {
        match ty {
            Type::Struct(id) => self.is_struct_public(id),
            Type::Array(id) => self
                .type_info
                .arrays
                .get(id.0)
                .is_some_and(|array| self.type_is_public(array.element)),
            Type::Vector(id) => self
                .type_info
                .vectors
                .get(id.0)
                .is_some_and(|vector| self.type_is_public(vector.element)),
            Type::Task(id) => self
                .type_info
                .tasks
                .get(id.0)
                .is_some_and(|task| self.type_is_public(task.result)),
            Type::Int | Type::Bool | Type::String
            | Type::Json | Type::Map | Type::Set
            | Type::HttpRequest | Type::HttpResponse
            | Type::HttpRouter | Type::HttpServer | Type::StringBuilder => true,
        }
    }

    fn integer_expression_is_zero(&self, expression: &Expr) -> bool {
        match &expression.kind {
            ExprKind::IntegerLiteral { literal } => {
                self.text(*literal).parse::<i64>().ok() == Some(0)
            }
            ExprKind::Unary {
                operator: UnaryOperator::Negate,
                operand,
            } => self.integer_expression_is_zero(operand),
            _ => false,
        }
    }

    fn error(&mut self, span: Span, message: String) {
        let (line, column) = position(self.source, span.offset);
        self.errors.push(TypeError {
            message,
            span,
            line,
            column,
        });
    }
}

fn position(source: &str, offset: usize) -> (usize, usize) {
    let prefix = source.get(..offset).unwrap_or("");
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let column = prefix
        .rsplit('\n')
        .next()
        .map_or(1, |line| line.chars().count() + 1);
    (line, column)
}

fn block_always_returns(block: &Block) -> bool {
    block.statements.iter().any(statement_always_returns)
}

fn statement_always_returns(statement: &Statement) -> bool {
    match &statement.kind {
        StatementKind::Return { .. } => true,
        StatementKind::If {
            then_block,
            else_block: Some(else_block),
            ..
        } => block_always_returns(then_block) && block_always_returns(else_block),
        _ => false,
    }
}

fn operator_text(operator: BinaryOperator) -> &'static str {
    match operator {
        BinaryOperator::Add => "+",
        BinaryOperator::Subtract => "-",
        BinaryOperator::Multiply => "*",
        BinaryOperator::Divide => "/",
        BinaryOperator::Remainder => "%",
        BinaryOperator::Equal => "==",
        BinaryOperator::NotEqual => "!=",
        BinaryOperator::Less => "<",
        BinaryOperator::LessEqual => "<=",
        BinaryOperator::Greater => ">",
        BinaryOperator::GreaterEqual => ">=",
        BinaryOperator::And => "&&",
        BinaryOperator::Or => "||",
    }
}

#[cfg(test)]
mod tests {
    use super::{check, check_with_modules, ModuleInfo, TypeError};
    use axle_parser::parse;
    use std::collections::HashMap;

    fn check_source(source: &str) -> Result<(), Vec<TypeError>> {
        let program = parse(source).expect("test source should parse");
        check(&program, source).map(|_| ())
    }

    #[test]
    fn checks_async_calls_sleep_and_await() {
        check_source(
            "async fn work() -> int { let value = await sleep(1); return value; }
             fn main() -> int { let task = work(); let value = run(task); return value; }",
        )
        .expect("async task source should type-check");
    }

    #[test]
    fn checks_backend_service_builtins_and_named_route_handler() {
        check_source(
            "fn hello(request: HttpRequest, response: HttpResponse) -> int {
                http_response_status(response, 200);
                http_response_body(response, \"ok\");
                return 0;
             }
             fn main() -> int {
                let router = http_router_new();
                http_router_add(router, \"GET\", \"/\", hello);
                let json = json_object();
                json_object_set(json, \"ok\", json_bool(true));
                let map = map_new();
                map_set(map, \"status\", 200);
                log(3, json_serialize(json));
                return http_serve(router, \"127.0.0.1\", 8080);
             }",
        )
        .expect("service source should type-check");
    }

    #[test]
    fn accepts_the_example_programs() {
        for source in [
            include_str!("../../../../examples/hello.axl"),
            include_str!("../../../../examples/factorial.axl"),
            include_str!("../../../../examples/fizzbuzz.axl"),
        ] {
            check_source(source).expect("example should type-check");
        }
    }

    #[test]
    fn resolves_imported_namespaces_and_enforces_public_visibility() {
        let library = "pub struct Point { x: int }\n\
                           fn hidden() -> int { return 1; }\n\
                           pub fn make() -> Point { return Point { x: 7 }; }\n";
        let root = "fn main() -> int {\n\
                        let point: geometry::Point = geometry::make();\n\
                        return point.x;\n\
                        }\n";
        let source = format!("{library}{root}");
        let program = parse(&source).expect("module source should parse");
        let mut root_imports = HashMap::new();
        root_imports.insert("geometry".to_owned(), "geometry".to_owned());
        let modules = [
            ModuleInfo {
                name: "geometry".to_owned(),
                start: 0,
                end: library.len(),
                imports: HashMap::new(),
            },
            ModuleInfo {
                name: String::new(),
                start: library.len(),
                end: source.len(),
                imports: root_imports,
            },
        ];

        check_with_modules(&program, &source, &modules)
            .expect("public functions and types should cross module boundaries");

        let private_source =
            format!("{library}fn main() -> int {{ return geometry::hidden(); }}\n");
        let private_program = parse(&private_source).expect("private access source should parse");
        let private_modules = [
            ModuleInfo {
                name: "geometry".to_owned(),
                start: 0,
                end: library.len(),
                imports: HashMap::new(),
            },
            ModuleInfo {
                name: String::new(),
                start: library.len(),
                end: private_source.len(),
                imports: [("geometry".to_owned(), "geometry".to_owned())]
                    .into_iter()
                    .collect(),
            },
        ];
        let errors = check_with_modules(&private_program, &private_source, &private_modules)
            .expect_err("private functions must not be visible to importing modules");
        assert!(errors
            .iter()
            .any(|error| error.message.contains("is private")));

        let leaked_type = "struct Secret { value: int }\n\
                           pub fn leak() -> Secret { return Secret { value: 1 }; }\n";
        let leaked_program = parse(leaked_type).expect("private type source should parse");
        let errors = check(&leaked_program, leaked_type)
            .expect_err("public signatures must not expose private structs");
        assert!(errors
            .iter()
            .any(|error| error.message.contains("private type")));
    }

    #[test]
    fn validates_module_initializer_signature() {
        let errors = check_source("fn init(value: int) -> int { return value; }")
            .expect_err("module initializers require no parameters");
        assert!(errors
            .iter()
            .any(|error| error.message.contains("module initializer")));

        let errors = check_source(
            "fn init() -> int { return 0; }\n\
             fn main() -> int { return init(); }",
        )
        .expect_err("module initializers cannot be called from source");
        assert!(errors
            .iter()
            .any(|error| error.message.contains("called automatically")));
    }

    #[test]
    fn rejects_bad_assignments_conditions_calls_and_returns() {
        let source = "fn identity(value: int) -> int {
                return value;
            }
            fn main() -> int {
                let flag = true;
                flag = 1;
                if (1) {}
                let result = identity(\"wrong\");
                return \"wrong\";
            }";
        let errors = check_source(source).unwrap_err();
        assert_eq!(errors.len(), 4);
        assert!(errors
            .iter()
            .any(|error| error.message.contains("assignment")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("condition")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("function argument")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("return value")));
    }

    #[test]
    fn enforces_lexical_scopes_and_all_path_returns() {
        let valid = "fn main() -> int {
                let value = 2;
                if (true) { let value = \"shadow\"; print(value); }
                return value;
            }";
        check_source(valid).expect("nested scopes may shadow outer locals");

        let duplicate = "fn main() -> int {
                let value = 1;
                let value = 2;
                return value;
            }";
        let errors = check_source(duplicate).unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("duplicate local")));

        let missing_return = "fn main(flag: bool) -> int {
                if (flag) { return 1; }
            }";
        let errors = check_source(missing_return).unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("without returning")));
    }

    #[test]
    fn reports_undefined_names_and_argument_count() {
        let source = "fn takes(value: int, enabled: bool) -> int {
                return value;
            }
            fn main() -> int {
                let value = takes(true);
                return missing();
            }";
        let errors = check_source(source).unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("expects 2 argument")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("unknown function")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("function argument")));
    }

    #[test]
    fn resolves_forward_calls_and_rejects_duplicate_declarations() {
        let forward_call = "fn main() -> int { return later(4); }
            fn later(value: int) -> int { return value; }";
        check_source(forward_call).expect("later function declarations are visible");

        let duplicate_function = "fn same() -> int { return 0; }
            fn same() -> int { return 1; }";
        let errors = check_source(duplicate_function).unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("duplicate function")));

        let duplicate_parameter = "fn same(value: int, value: int) -> int { return value; }";
        let errors = check_source(duplicate_parameter).unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("duplicate parameter")));
    }

    #[test]
    fn checks_unary_and_equality_operand_types() {
        check_source("fn main() -> bool { return !false; }")
            .expect("logical negation accepts bool values");

        let errors = check_source("fn main() -> bool { return \"one\" == 1; }").unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("equality operands must have the same type")));
    }

    #[test]
    fn computes_line_and_column_for_type_errors() {
        let source = "fn main() -> int {\n    let value = true;\n    return value;\n}";
        let errors = check_source(source).unwrap_err();
        let return_error = errors
            .iter()
            .find(|error| error.message.contains("return value"))
            .unwrap();
        assert_eq!((return_error.line, return_error.column), (3, 12));
    }

    #[test]
    fn checks_struct_literals_fields_and_assignments() {
        let valid = "struct Point { x: int, y: int }
            fn main() -> int {
                let p = Point { y: 2, x: 1 };
                p.x = p.x + 10;
                return p.x;
            }";
        check_source(valid).expect("struct programs should type-check");

        let errors = check_source(
            "struct Point { x: int, y: int }
             fn main() -> int {
                 let p = Point { x: 1, z: 2 };
                 p.missing = 1;
                 return p.y;
             }",
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("no field `z`")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("missing field `y`")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("no field `missing`")));
    }

    #[test]
    fn checks_nested_lvalue_assignments() {
        check_source(
            "struct Inner { value: int, flags: [bool; 2] }
             struct Outer { inner: Inner, cells: [Inner; 2] }
             fn main() -> int {
                 let outer = Outer {
                     inner: Inner { value: 1, flags: [false, true] },
                     cells: [
                         Inner { value: 2, flags: [true, false] },
                         Inner { value: 3, flags: [false, false] }
                     ]
                 };
                 outer.inner.value = 2;
                 outer.inner.flags[1] = false;
                 outer.cells[0].value = 3;
                 let rows = [[1, 2], [3, 4]];
                 rows[1][0] = 5;
                 let grid = vec(vec(1), vec(2));
                 grid[0][0] = 4;
                 return outer.cells[0].value;
             }",
        )
        .expect("nested lvalue assignments should type-check");

        let errors = check_source(
            "struct Inner { value: int, text: string }
             fn main() -> int {
                 let inner = Inner { value: 1, text: \"a\" };
                 inner.value.child = 2;
                 inner.text[0] = 3;
                 inner.value = true;
                 return 0;
             }",
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("field assignment requires a struct, found int")));
        assert!(errors.iter().any(|error| error
            .message
            .contains("index assignment requires an array or vector, found string")));
        assert!(errors.iter().any(|error| error
            .message
            .contains("assignment value must be int, found bool")));
    }

    #[test]
    fn rejects_duplicate_and_unknown_struct_declarations() {
        let errors = check_source(
            "struct Point { x: int, x: bool }
             struct Point { y: int }
             fn main() -> int { return 0; }",
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("duplicate field `x`")));
        assert!(errors
            .iter()
            .any(|error| error.message.contains("duplicate struct `Point`")));

        let errors = check_source(
            "struct Bad { value: Missing }
             fn main() -> int { return 0; }",
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("unknown type `Missing`")));
    }

    #[test]
    fn accepts_printing_struct_values() {
        check_source(
            "struct Point { x: int }
             fn main() -> int {
                 let p = Point { x: 1 };
                 print(p);
                 let values = [1, 2];
                 print(values);
                 let numbers = vec(1, 2);
                 print(numbers);
                 return 0;
             }",
        )
        .expect("struct, array, and vector values should type-check as printable");
    }

    #[test]
    fn accepts_struct_and_array_equality() {
        check_source(
            "struct Point { x: int, y: bool, label: string }
             fn main() -> int {
                 let a = Point { x: 1, y: true, label: \"a\" };
                 let b = Point { x: 1, y: true, label: \"a\" };
                 print(a == b);
                 print(a != b);

                 let left = [1, 2, 3];
                 let right = [1, 2, 3];
                 print(left == right);
                 print(left != right);

                 let flags = [true, false];
                 print(flags == flags);
                 let names = [\"Axle\", \"Lang\"];
                 print(names == names);

                 let numbers = vec(1, 2, 3);
                 let copy = vec(1, 2, 3);
                 print(numbers == copy);
                 print(numbers != copy);
                 let nested = vec(vec(1), vec(2));
                 print(nested == nested);
                 let points = vec(a, b);
                 print(points == points);
                 return 0;
             }",
        )
        .expect("struct, array, and vector equality should type-check");
    }

    #[test]
    fn accepts_struct_and_array_parameters_and_returns() {
        check_source(
            "struct Point { x: int, y: int }
             fn shift(point: Point, amount: int) -> Point {
                 point.x = point.x + amount;
                 return point;
             }
             fn sum(values: [int; 3]) -> int {
                 return values[0] + values[1] + values[2];
             }
             fn make() -> [int; 2] { return [1, 2]; }
             fn main() -> int {
                 let point = Point { x: 1, y: 2 };
                 let moved = shift(point, 10);
                 return sum([moved.x, moved.y, 0]);
             }",
        )
        .expect("struct and array values should cross function boundaries");
    }

    #[test]
    fn checks_string_concatenation() {
        check_source(
            "fn greet(name: string) -> int {
                 let message = \"Hello, \" + name + \"!\";
                 print(message + \"\");
                 return 0;
             }
             fn main() -> int { return greet(\"world\"); }",
        )
        .expect("string concatenation should type-check");

        let errors = check_source(
            "fn main() -> int {
                 let message = \"count: \" + 1;
                 print(message);
                 return 0;
             }",
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("both operands to be int or both string")));
    }

    #[test]
    fn checks_string_length_and_indexing() {
        check_source(
            "fn main() -> int {
                 let text = \"Axle\";
                 let values = [10, 20, 30];
                 print(len(text));
                 print(len(values));
                 print(len(\"\"));
                 print(text[0] + text[len(text) - 1]);
                 return 0;
             }",
        )
        .expect("string length and indexing should type-check");

        let errors = check_source("fn main() -> int { print(len(1)); return 0; }").unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("expects a string or array, found int")));

        let errors = check_source("fn main() -> int { print(len()); return 0; }").unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("expects 1 argument, found 0")));

        let errors = check_source(
            "fn main() -> int {
                 let text = \"Axle\";
                 print(text[true]);
                 return 0;
             }",
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("string index must be int, found bool")));

        let errors = check_source(
            "fn main() -> int {
                 let text = \"Axle\";
                 text[0] = 1;
                 return 0;
             }",
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("index assignment requires an array or vector local, found string")));
    }

    #[test]
    fn checks_array_types_literals_indexing_and_assignment() {
        let source = "fn main() -> int {
            let xs: [int; 3] = [1, 2, 3];
            xs[1] = xs[0] + xs[2];
            let copy = xs;
            copy[0] = 10;
            let flags = [true, false];
            flags[0] = !flags[0];
            return xs[1];
        }";
        let program = parse(source).expect("source should parse");
        let info = check(&program, source).expect("array programs should type-check");

        // The annotated type and the literal share one interned array type.
        assert_eq!(info.arrays.len(), 2);
        assert_eq!(info.arrays[0].element, super::Type::Int);
        assert_eq!(info.arrays[0].length, 3);
        assert_eq!(info.arrays[1].element, super::Type::Bool);
        assert_eq!(info.arrays[1].length, 2);
    }

    #[test]
    fn rejects_invalid_array_operations() {
        let errors = check_source("fn main() -> int { let xs = []; return 0; }").unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("at least one element")));

        let errors =
            check_source("fn main() -> int { let xs = [1, true]; return 0; }").unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("array element must be int, found bool")));

        let errors = check_source("fn main() -> int { let xs: [int; 2] = [1, 2, 3]; return 0; }")
            .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("must be [int; 2], found [int; 3]")));

        let errors = check_source(
            "fn main() -> int {
                let n = 1;
                print(n[0]);
                return 0;
            }",
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("indexing requires an array or string, found int")));

        let errors = check_source(
            "fn main() -> int {
                let xs = [1, 2];
                print(xs[true]);
                return 0;
            }",
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("array index must be int, found bool")));

        let errors = check_source(
            "fn main() -> int {
                let n = 1;
                n[0] = 2;
                return 0;
            }",
        )
        .unwrap_err();
        assert!(errors.iter().any(|error| error
            .message
            .contains("index assignment requires an array or vector local, found int")));
    }

    #[test]
    fn rejects_struct_fields_that_hold_arrays() {
        check_source(
            "struct Holder { values: [int; 2] }
             fn main() -> int { let holder = Holder { values: [1, 2] }; return holder.values[0]; }",
        )
        .expect("struct fields may hold fixed arrays");
    }

    #[test]
    fn accepts_nested_and_struct_arrays() {
        check_source(
            "fn main() -> int {
                let nested: [[int; 2]; 2] = [[1, 2], [3, 4]];
                return 0;
            }",
        )
        .expect("arrays may contain fixed arrays");

        check_source(
            "struct Point { x: int }
             fn main() -> int {
                 let points = [Point { x: 1 }];
                 return 0;
             }",
        )
        .expect("arrays may contain structs");

        check_source(
            "fn main() -> int {
                let a = [1, 2];
                print(a);
                return 0;
            }",
        )
        .expect("array values should type-check as printable");
    }

    #[test]
    fn checks_substring_builtin() {
        check_source(
            "fn main() -> int { let value = substring(\"Axle\", 1, 2); print(value); return 0; }",
        )
        .expect("substring should type-check");

        let errors =
            check_source("fn main() -> int { print(substring(\"Axle\", true, 2)); return 0; }")
                .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("substring start must be int")));
    }

    #[test]
    fn checks_index_of_builtin() {
        check_source(
            "fn main() -> int { print(index_of(\"banana\", \"na\")); return 0; }",
        )
        .expect("index_of should type-check");

        let errors =
            check_source("fn main() -> int { print(index_of(\"banana\", 1)); return 0; }")
                .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("index_of needle must be string")));
    }

    #[test]
    fn checks_string_builder_builtins() {
        check_source(
            "fn main() -> int {
                 let builder = builder_new();
                 builder_append(builder, \"Axle\");
                 print(builder_to_string(builder));
                 return 0;
             }",
        )
        .expect("string builder builtins should type-check");

        let errors = check_source(
            "fn main() -> int {
                 let builder = builder_new();
                 builder_append(builder, 1);
                 return 0;
             }",
        )
        .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("appended text must be string")));

        let errors = check_source("fn main() -> int { return builder_to_string(\"text\"); }")
            .unwrap_err();
        assert!(errors
            .iter()
            .any(|error| error.message.contains("string builder must be StringBuilder")));
    }

    #[test]
    fn rejects_literal_zero_divisors() {
        let divide = check_source("fn main() -> int { return 10 / 0; }").unwrap_err();
        assert!(divide
            .iter()
            .any(|error| error.message.contains("division or remainder by zero")));

        let remainder = check_source("fn main() -> int { return 10 % -0; }").unwrap_err();
        assert!(remainder
            .iter()
            .any(|error| error.message.contains("division or remainder by zero")));
    }
}
