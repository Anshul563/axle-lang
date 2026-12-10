use axle_parser::{
    BinaryOperator, Block, Expr, ExprKind, Function, Program, Span, Statement, StatementKind,
    TypeKind, TypeRef, UnaryOperator,
};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
    String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolId {
    Function(FunctionId),
    Local(LocalId),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TypeInfo {
    pub expression_types: HashMap<Span, Type>,
    pub symbols: HashMap<Span, SymbolId>,
}

impl Type {
    fn from_ref(type_ref: TypeRef) -> Self {
        match type_ref.kind {
            TypeKind::Int => Self::Int,
            TypeKind::Bool => Self::Bool,
            TypeKind::String => Self::String,
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Int => "int",
            Self::Bool => "bool",
            Self::String => "string",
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
}

pub fn check(program: &Program, source: &str) -> Result<TypeInfo, Vec<TypeError>> {
    let mut checker = Checker::new(source);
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
    functions: HashMap<String, FunctionSignature>,
    scopes: Vec<HashMap<String, LocalSymbol>>,
    return_type: Option<Type>,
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
    fn new(source: &'a str) -> Self {
        Self {
            source,
            functions: HashMap::new(),
            scopes: Vec::new(),
            return_type: None,
            next_local_id: 0,
            type_info: TypeInfo::default(),
            errors: Vec::new(),
        }
    }

    fn collect_function_signatures(&mut self, program: &Program) {
        for (index, function) in program.functions.iter().enumerate() {
            let name = self.text(function.name).to_owned();
            let signature = FunctionSignature {
                id: FunctionId(index),
                parameters: function
                    .parameters
                    .iter()
                    .map(|parameter| Type::from_ref(parameter.ty))
                    .collect(),
                return_type: Type::from_ref(function.return_type),
            };
            let inserted = match self.functions.entry(name.clone()) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(signature);
                    self.type_info
                        .symbols
                        .insert(function.name, SymbolId::Function(FunctionId(index)));
                    true
                }
                std::collections::hash_map::Entry::Occupied(_) => false,
            };
            if !inserted {
                self.error(function.name, format!("duplicate function `{name}`"));
            }
        }
    }

    fn check_function(&mut self, function: &Function) {
        self.return_type = Some(Type::from_ref(function.return_type));
        self.next_local_id = 0;
        self.scopes.clear();
        self.scopes.push(HashMap::new());

        for parameter in &function.parameters {
            let name = self.text(parameter.name).to_owned();
            let inserted = match self
                .scopes
                .last_mut()
                .expect("function scope exists")
                .entry(name.clone())
            {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let id = LocalId(self.next_local_id);
                    self.next_local_id += 1;
                    entry.insert(LocalSymbol {
                        id,
                        ty: Type::from_ref(parameter.ty),
                    });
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
                    Type::from_ref(function.return_type)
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
            StatementKind::Let { name, initializer } => {
                let initializer_type = self.check_expression(initializer);
                let name_text = self.text(*name).to_owned();
                let is_duplicate = self
                    .scopes
                    .last()
                    .is_some_and(|scope| scope.contains_key(&name_text));

                if is_duplicate {
                    self.error(*name, format!("duplicate local `{name_text}`"));
                } else if let Some(ty) = initializer_type {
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
                    format!("{context} condition must be bool, found {actual}"),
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
            ExprKind::Call { name, arguments } => self.check_call(*name, arguments),
            ExprKind::Unary { operator, operand } => {
                let operand_type = self.check_expression(operand);
                let (expected, result) = match operator {
                    UnaryOperator::Negate => (Type::Int, Type::Int),
                    UnaryOperator::Not => (Type::Bool, Type::Bool),
                };
                self.require_type(
                    operand_type,
                    expected,
                    operand.span,
                    match operator {
                        UnaryOperator::Negate => "unary `-` operand",
                        UnaryOperator::Not => "`!` operand",
                    },
                )
                .map(|_| result)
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

    fn check_call(&mut self, name: Span, arguments: &[Expr]) -> Option<Type> {
        let function_name = self.text(name).to_owned();
        let Some(signature) = self.functions.get(&function_name).cloned() else {
            for argument in arguments {
                self.check_expression(argument);
            }
            self.error(name, format!("unknown function `{function_name}`"));
            return None;
        };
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

        Some(signature.return_type)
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

        match operator {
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
                            "equality operands must have the same type, found {left_type} and {right_type}"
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
                    "operator `{operator}` expects {expected} operands, found {left} and {right}"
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
                    format!("{context} must be {expected}, found {actual}"),
                );
                None
            }
            None => None,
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
    use super::{check, TypeError};
    use axle_parser::parse;

    fn check_source(source: &str) -> Result<(), Vec<TypeError>> {
        let program = parse(source).expect("test source should parse");
        check(&program, source).map(|_| ())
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
}
