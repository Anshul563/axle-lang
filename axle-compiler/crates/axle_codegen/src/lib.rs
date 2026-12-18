use axle_cfg::{
    BasicBlock, BlockId, CfgFunction, CfgProgram, CfgStruct, CfgVector, Constant, Instruction,
    InstructionKind, Terminator, ValueId,
};
use axle_ir::{IrBinaryOperator, IrUnaryOperator, ServiceBuiltin, TaskBuiltin};
use axle_parser::Span;
use axle_types::{ArrayId, FunctionId, LocalId, StructId, Type, VectorId};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenError {
    pub span: Span,
    pub message: String,
}

impl fmt::Display for CodegenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} at byte {}", self.message, self.span.offset)
    }
}

impl std::error::Error for CodegenError {}

struct AggregateEquality {
    span: Span,
    result: ValueId,
    operator: IrBinaryOperator,
    left: ValueId,
    right: ValueId,
    ty: Type,
}

struct AsyncFrameLayout {
    local_offsets: HashMap<LocalId, u64>,
    value_offsets: HashMap<ValueId, u64>,
    frame_size: u64,
}

#[derive(Clone, Copy)]
struct AsyncEntry {
    state: usize,
    block: BlockId,
    instruction: usize,
}

pub fn emit_qbe(program: &CfgProgram, source: &str) -> Result<String, CodegenError> {
    emit_qbe_unit(program, source, None, None, true, false)
}

/// Emits a small dependency-free C backend for scalar Axle programs.
/// This is the first native backend written inside the Axle compiler itself;
/// aggregate, async, and service instructions remain QBE-only.
pub fn emit_c(program: &CfgProgram, source: &str) -> Result<String, CodegenError> {
    emit_c_inner(program, source, None)
}

pub fn emit_c_with_source_path(
    program: &CfgProgram,
    source: &str,
    source_path: &str,
) -> Result<String, CodegenError> {
    emit_c_inner(program, source, Some(source_path))
}

fn emit_c_inner(
    program: &CfgProgram,
    source: &str,
    source_path: Option<&str>,
) -> Result<String, CodegenError> {
    let mut output = String::from(
        "#include <stdint.h>\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>\n\n",
    );
    output.push_str(&c_backend_helpers(program)?);

    let mut main_id = None;
    for function in &program.functions {
        let name = source_text(source, function.name)?;
        if name == "main" {
            main_id = Some(function.id.0);
        }
        if function.parameters.len() > 8 {
            return Err(CodegenError {
                span: function.name,
                message: "own native backend supports at most 8 parameters".to_owned(),
            });
        }
        let return_c = c_scalar_type(function.return_type);
        write!(output, "{return_c} axle_fn{}(", function.id.0)
            .expect("writing to a String cannot fail");
        for (index, parameter) in function.parameters.iter().enumerate() {
            if index != 0 {
                output.push_str(", ");
            }
            write!(
                output,
                "{} p{}",
                c_scalar_type(parameter.ty),
                parameter.index
            )
            .expect("writing to a String cannot fail");
        }
        let value_types = collect_value_types(function)?;
        let phi_edges = collect_c_phi_edges(function);
        let phi_results = collect_c_phi_results(function);
        output.push_str(") {\n");
        let local_identifiers = function
            .locals
            .iter()
            .map(|local| source_local_identifier(source, local))
            .collect::<Result<Vec<_>, _>>()?;
        let mut identifier_counts = HashMap::new();
        for identifier in &local_identifiers {
            *identifier_counts
                .entry(identifier.clone())
                .or_insert(0usize) += 1;
        }
        let local_names = function
            .locals
            .iter()
            .zip(local_identifiers)
            .map(|(local, identifier)| {
                let unique = identifier_counts[&identifier] == 1;
                let name = if unique && is_safe_c_local_name(&identifier) {
                    identifier
                } else {
                    format!("axle_local_{identifier}_{}", local.id.0)
                };
                (local.id, name)
            })
            .collect::<HashMap<_, _>>();
        for local in &function.locals {
            if c_scalar_type(local.ty) == "void*" {
                return Err(CodegenError {
                    span: local.name,
                    message: "own native backend does not support aggregate locals".to_owned(),
                });
            }
            writeln!(
                output,
                "    {} {};",
                c_scalar_type(local.ty),
                local_names[&local.id]
            )
            .expect("writing to a String cannot fail");
        }
        for parameter in &function.parameters {
            let local_name = local_names
                .get(&parameter.local)
                .ok_or_else(|| CodegenError {
                    span: parameter.span,
                    message: "parameter has no matching local slot".to_owned(),
                })?;
            writeln!(output, "    {local_name} = p{};", parameter.index)
                .expect("writing to a String cannot fail");
        }
        for (result, ty) in &phi_results {
            if c_scalar_type(*ty) == "void*" {
                return Err(CodegenError {
                    span: function.span,
                    message: "own native backend does not support aggregate values".to_owned(),
                });
            }
            writeln!(output, "    {} v{};", c_scalar_type(*ty), result.0)
                .expect("writing to a String cannot fail");
        }
        writeln!(output, "    goto block{};", function.entry.0)
            .expect("writing to a String cannot fail");
        let mut referenced_blocks = std::collections::HashSet::new();
        referenced_blocks.insert(function.entry);
        for block in &function.blocks {
            match &block.terminator {
                Terminator::Goto(target) => {
                    referenced_blocks.insert(*target);
                }
                Terminator::Branch {
                    then_block,
                    else_block,
                    ..
                } => {
                    referenced_blocks.insert(*then_block);
                    referenced_blocks.insert(*else_block);
                }
                Terminator::Return(_) | Terminator::Unreachable => {}
            }
        }
        for block in &function.blocks {
            if referenced_blocks.contains(&block.id) {
                if let Some(source_path) = source_path {
                    emit_c_line_directive(&mut output, source, source_path, block.span)?;
                }
                writeln!(output, "block{}:", block.id.0).expect("writing to a String cannot fail");
            } else {
                writeln!(output, "/* block{} */", block.id.0)
                    .expect("writing to a String cannot fail");
            }
            for instruction in &block.instructions {
                if let Some(source_path) = source_path {
                    emit_c_line_directive(&mut output, source, source_path, instruction.span)?;
                }
                emit_c_instruction(
                    instruction,
                    source,
                    &local_names,
                    &value_types,
                    &mut output,
                )?;
            }
            if let Some(source_path) = source_path {
                emit_c_line_directive(&mut output, source, source_path, block.span)?;
            }
            match &block.terminator {
                Terminator::Goto(target) => {
                    emit_c_phi_edge_assignments(
                        &phi_edges,
                        block.id,
                        *target,
                        "    ",
                        &mut output,
                    );
                    writeln!(output, "    goto block{};", target.0)
                        .expect("writing to a String cannot fail");
                }
                Terminator::Branch {
                    condition,
                    then_block,
                    else_block,
                } => {
                    let then_edges = phi_edges
                        .get(&(block.id, *then_block))
                        .is_some_and(|assignments| !assignments.is_empty());
                    let else_edges = phi_edges
                        .get(&(block.id, *else_block))
                        .is_some_and(|assignments| !assignments.is_empty());
                    if then_edges || else_edges {
                        writeln!(output, "    if (v{}) {{", condition.0)
                            .expect("writing to a String cannot fail");
                        emit_c_phi_edge_assignments(
                            &phi_edges,
                            block.id,
                            *then_block,
                            "        ",
                            &mut output,
                        );
                        writeln!(output, "        goto block{};", then_block.0)
                            .expect("writing to a String cannot fail");
                        output.push_str("    } else {\n");
                        emit_c_phi_edge_assignments(
                            &phi_edges,
                            block.id,
                            *else_block,
                            "        ",
                            &mut output,
                        );
                        writeln!(output, "        goto block{};", else_block.0)
                            .expect("writing to a String cannot fail");
                        output.push_str("    }\n");
                    } else {
                        writeln!(
                            output,
                            "    if (v{}) goto block{}; else goto block{};",
                            condition.0, then_block.0, else_block.0
                        )
                        .expect("writing to a String cannot fail");
                    }
                }
                Terminator::Return(value) => {
                    writeln!(output, "    return v{};", value.0)
                        .expect("writing to a String cannot fail");
                }
                Terminator::Unreachable => {
                    output.push_str("    abort();\n");
                }
            }
        }
        output.push_str("}\n\n");
        let _ = name;
    }
    let main_id = main_id.ok_or_else(|| CodegenError {
        span: program.span,
        message: "own native backend requires a main function".to_owned(),
    })?;
    output.push_str(&format!(
        "int main(void) {{\n\
    int64_t status = axle_fn{}();\n\
    return (int)status;\n\
}}\n",
        main_id
    ));
    Ok(output)
}

fn c_backend_helpers(program: &CfgProgram) -> Result<String, CodegenError> {
    let mut needs_bounds = false;
    let mut needs_length = false;
    let mut needs_equal = false;
    let mut needs_concat = false;
    let mut needs_substring = false;
    let mut needs_index_of = false;
    let mut needs_index = false;
    for function in &program.functions {
        let value_types = collect_value_types(function)?;
        for block in &function.blocks {
            for instruction in &block.instructions {
                match &instruction.kind {
                    InstructionKind::Binary {
                        operator: IrBinaryOperator::Add,
                        ty: Type::String,
                        ..
                    } => needs_concat = true,
                    InstructionKind::Binary {
                        operator: IrBinaryOperator::Equal | IrBinaryOperator::NotEqual,
                        left,
                        ..
                    } if value_types.get(left) == Some(&Type::String) => needs_equal = true,
                    InstructionKind::LoadIndex { base, .. }
                        if value_types.get(base) == Some(&Type::String) =>
                    {
                        needs_bounds = true;
                        needs_index = true;
                    }
                    InstructionKind::Length { value, .. }
                        if value_types.get(value) == Some(&Type::String) =>
                    {
                        needs_length = true;
                    }
                    InstructionKind::Substring { .. } => needs_substring = true,
                    InstructionKind::IndexOf { .. } => needs_index_of = true,
                    _ => {}
                }
            }
        }
    }

    let mut output = String::new();
    if needs_bounds {
        output.push_str(
            r#"static void axle_c_check_bounds(int64_t index, int64_t length) {
    if (index < 0 || index >= length) {
        fprintf(stderr, "axle: index out of bounds: %lld (length %lld)\n",
                (long long)index, (long long)length);
        exit(1);
    }
}

"#,
        );
    }
    if needs_length {
        output.push_str(
            r#"static int64_t axle_c_string_length(const char *text) {
    return (int64_t)strlen(text);
}

"#,
        );
    }
    if needs_equal {
        output.push_str(
            r#"static int32_t axle_c_string_equal(const char *left, const char *right) {
    return strcmp(left, right) == 0;
}

"#,
        );
    }
    if needs_concat {
        output.push_str(
            r#"static const char *axle_c_string_concat(const char *left, const char *right) {
    size_t left_length = strlen(left);
    size_t right_length = strlen(right);
    char *result = (char *)malloc(left_length + right_length + 1);
    if (result == NULL) {
        abort();
    }
    memcpy(result, left, left_length);
    memcpy(result + left_length, right, right_length);
    result[left_length + right_length] = '\0';
    return result;
}

"#,
        );
    }
    if needs_substring {
        output.push_str(
            r#"static const char *axle_c_substring(const char *text, int64_t start,
                                    int64_t length) {
    int64_t text_length = (int64_t)strlen(text);
    if (start < 0 || length < 0 || start > text_length
        || length > text_length - start) {
        fprintf(stderr, "axle: substring out of bounds\n");
        exit(1);
    }
    char *result = (char *)malloc((size_t)length + 1);
    if (result == NULL) {
        abort();
    }
    if (length != 0) {
        memcpy(result, text + start, (size_t)length);
    }
    result[length] = '\0';
    return result;
}

"#,
        );
    }
    if needs_index_of {
        output.push_str(
            r#"static int64_t axle_c_index_of(const char *text, const char *needle) {
    if (needle[0] == '\0') {
        return 0;
    }
    const char *found = strstr(text, needle);
    return found == NULL ? -1 : (int64_t)(found - text);
}

"#,
        );
    }
    if needs_index {
        output.push_str(
            r#"static int64_t axle_c_string_index(const char *text, int64_t index) {
    int64_t length = (int64_t)strlen(text);
    axle_c_check_bounds(index, length);
    return (int64_t)(unsigned char)text[index];
}

"#,
        );
    }
    Ok(output)
}

fn collect_c_phi_edges(
    function: &CfgFunction,
) -> HashMap<(BlockId, BlockId), Vec<(ValueId, ValueId)>> {
    let mut edges: HashMap<(BlockId, BlockId), Vec<(ValueId, ValueId)>> = HashMap::new();
    for block in &function.blocks {
        for instruction in &block.instructions {
            let InstructionKind::Phi {
                result, incoming, ..
            } = &instruction.kind
            else {
                continue;
            };
            for (predecessor, value) in incoming {
                edges
                    .entry((*predecessor, block.id))
                    .or_default()
                    .push((*result, *value));
            }
        }
    }
    edges
}

fn collect_c_phi_results(function: &CfgFunction) -> Vec<(ValueId, Type)> {
    let mut results = Vec::new();
    for block in &function.blocks {
        for instruction in &block.instructions {
            if let InstructionKind::Phi { result, ty, .. } = &instruction.kind {
                results.push((*result, *ty));
            }
        }
    }
    results
}

fn emit_c_phi_edge_assignments(
    edges: &HashMap<(BlockId, BlockId), Vec<(ValueId, ValueId)>>,
    predecessor: BlockId,
    successor: BlockId,
    indent: &str,
    output: &mut String,
) {
    let Some(assignments) = edges.get(&(predecessor, successor)) else {
        return;
    };
    for (result, value) in assignments {
        writeln!(output, "{indent}v{} = v{};", result.0, value.0)
            .expect("writing to a String cannot fail");
    }
}

fn source_local_identifier(
    source: &str,
    local: &axle_cfg::CfgLocal,
) -> Result<String, CodegenError> {
    let declaration = source_text(source, local.name)?.trim();
    let name = declaration
        .strip_prefix("let ")
        .map_or(declaration, |text| text.trim_start());
    let identifier = name
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '_')
        .collect::<String>();
    Ok(if identifier.is_empty() {
        "value".to_owned()
    } else {
        identifier
    })
}

fn is_safe_c_local_name(name: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "auto",
        "break",
        "case",
        "char",
        "const",
        "continue",
        "default",
        "do",
        "double",
        "else",
        "enum",
        "extern",
        "float",
        "for",
        "goto",
        "if",
        "inline",
        "int",
        "long",
        "register",
        "restrict",
        "return",
        "short",
        "signed",
        "sizeof",
        "static",
        "struct",
        "switch",
        "typedef",
        "union",
        "unsigned",
        "void",
        "volatile",
        "while",
        "abort",
        "int32_t",
        "int64_t",
        "printf",
        "size_t",
        "uint64_t",
        "NULL",
        "EOF",
        "stdin",
        "stdout",
        "stderr",
        "_Alignas",
        "_Alignof",
        "_Atomic",
        "_Bool",
        "_Complex",
        "_Generic",
        "_Imaginary",
        "_Noreturn",
        "_Static_assert",
        "_Thread_local",
    ];
    let generated_name = name
        .strip_prefix('v')
        .or_else(|| name.strip_prefix('p'))
        .is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
        });
    !name.starts_with('_')
        && !KEYWORDS.contains(&name)
        && !generated_name
        && !name.strip_prefix("axle_fn").is_some_and(|suffix| {
            !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
        })
}

fn emit_c_line_directive(
    output: &mut String,
    source: &str,
    source_path: &str,
    span: Span,
) -> Result<(), CodegenError> {
    let prefix = source.get(..span.offset).ok_or_else(|| CodegenError {
        span,
        message: "source span is outside the input".to_owned(),
    })?;
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let escaped_path = source_path
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    writeln!(output, "#line {line} \"{escaped_path}\"").expect("writing to a String cannot fail");
    Ok(())
}

fn c_scalar_type(ty: Type) -> &'static str {
    match ty {
        Type::Int => "int64_t",
        Type::Bool => "int32_t",
        Type::String => "const char*",
        _ => "void*",
    }
}

fn source_text(source: &str, span: Span) -> Result<&str, CodegenError> {
    let end = span
        .offset
        .checked_add(span.length)
        .ok_or_else(|| CodegenError {
            span,
            message: "source span overflow".to_owned(),
        })?;
    source.get(span.offset..end).ok_or_else(|| CodegenError {
        span,
        message: "source span is outside the input".to_owned(),
    })
}

fn emit_c_instruction(
    instruction: &Instruction,
    source: &str,
    local_names: &HashMap<LocalId, String>,
    value_types: &HashMap<ValueId, Type>,
    output: &mut String,
) -> Result<(), CodegenError> {
    match &instruction.kind {
        InstructionKind::Constant { result, ty, value } => {
            let text = match value {
                Constant::IntegerLiteral(span) => source_text(source, *span)?.to_owned(),
                Constant::Integer(value) => value.to_string(),
                Constant::Bool(value) => usize::from(*value).to_string(),
                Constant::StringLiteral(span) => {
                    let literal = source_text(source, *span)?;
                    literal.to_owned()
                }
            };
            writeln!(
                output,
                "    {} v{} = {};",
                c_scalar_type(*ty),
                result.0,
                text
            )
            .expect("writing to a String cannot fail");
        }
        InstructionKind::LoadLocal { result, local, ty } => {
            let local_name = local_names.get(local).ok_or_else(|| CodegenError {
                span: instruction.span,
                message: "load refers to a missing local slot".to_owned(),
            })?;
            writeln!(
                output,
                "    {} v{} = {local_name};",
                c_scalar_type(*ty),
                result.0
            )
            .expect("writing to a String cannot fail");
        }
        InstructionKind::StoreLocal { local, value } => {
            let local_name = local_names.get(local).ok_or_else(|| CodegenError {
                span: instruction.span,
                message: "store refers to a missing local slot".to_owned(),
            })?;
            writeln!(output, "    {local_name} = v{};", value.0)
                .expect("writing to a String cannot fail");
        }
        InstructionKind::Call {
            result,
            function,
            arguments,
            ty,
        } => {
            write!(
                output,
                "    {} v{} = axle_fn{}(",
                c_scalar_type(*ty),
                result.0,
                function.0
            )
            .expect("writing to a String cannot fail");
            for (index, argument) in arguments.iter().enumerate() {
                if index != 0 {
                    output.push_str(", ");
                }
                write!(output, "v{}", argument.0).expect("writing to a String cannot fail");
            }
            output.push_str(");\n");
        }
        InstructionKind::Unary {
            result,
            operator,
            operand,
            ty,
        } => {
            let expression = match operator {
                IrUnaryOperator::Negate => format!("-v{}", operand.0),
                IrUnaryOperator::Not => format!("!v{}", operand.0),
            };
            writeln!(
                output,
                "    {} v{} = {};",
                c_scalar_type(*ty),
                result.0,
                expression
            )
            .expect("writing to a String cannot fail");
        }
        InstructionKind::Binary {
            result,
            operator,
            left,
            right,
            ty,
        } => {
            let left_type = value_types.get(left).copied().ok_or_else(|| CodegenError {
                span: instruction.span,
                message: "binary operand has no value definition".to_owned(),
            })?;
            if *operator == IrBinaryOperator::Add && *ty == Type::String {
                writeln!(
                    output,
                    "    const char* v{} = axle_c_string_concat(v{}, v{});",
                    result.0, left.0, right.0
                )
                .expect("writing to a String cannot fail");
            } else if matches!(
                operator,
                IrBinaryOperator::Equal | IrBinaryOperator::NotEqual
            ) && left_type == Type::String
            {
                let equal = format!("axle_c_string_equal(v{}, v{})", left.0, right.0);
                let expression = if *operator == IrBinaryOperator::Equal {
                    equal
                } else {
                    format!("!{equal}")
                };
                writeln!(output, "    int32_t v{} = {};", result.0, expression)
                    .expect("writing to a String cannot fail");
            } else {
                let symbol = match operator {
                    IrBinaryOperator::Add => "+",
                    IrBinaryOperator::Subtract => "-",
                    IrBinaryOperator::Multiply => "*",
                    IrBinaryOperator::Divide => "/",
                    IrBinaryOperator::Remainder => "%",
                    IrBinaryOperator::Equal => "==",
                    IrBinaryOperator::NotEqual => "!=",
                    IrBinaryOperator::Less => "<",
                    IrBinaryOperator::LessEqual => "<=",
                    IrBinaryOperator::Greater => ">",
                    IrBinaryOperator::GreaterEqual => ">=",
                    IrBinaryOperator::And => "&&",
                    IrBinaryOperator::Or => "||",
                };
                writeln!(
                    output,
                    "    {} v{} = v{} {} v{};",
                    c_scalar_type(*ty),
                    result.0,
                    left.0,
                    symbol,
                    right.0
                )
                .expect("writing to a String cannot fail");
            }
        }
        InstructionKind::LoadIndex {
            result,
            base,
            index,
            ty,
        } => {
            let base_type = value_types.get(base).copied().ok_or_else(|| CodegenError {
                span: instruction.span,
                message: "index base has no value definition".to_owned(),
            })?;
            if base_type == Type::String && *ty == Type::Int {
                writeln!(
                    output,
                    "    int64_t v{} = axle_c_string_index(v{}, v{});",
                    result.0, base.0, index.0
                )
                .expect("writing to a String cannot fail");
            } else {
                return Err(CodegenError {
                    span: instruction.span,
                    message: "own native backend does not support aggregate indexing".to_owned(),
                });
            }
        }
        InstructionKind::Length { result, value } => {
            let ty = value_types.get(value).copied().ok_or_else(|| CodegenError {
                span: instruction.span,
                message: "length operand has no value definition".to_owned(),
            })?;
            if ty == Type::String {
                writeln!(
                    output,
                    "    int64_t v{} = axle_c_string_length(v{});",
                    result.0, value.0
                )
                .expect("writing to a String cannot fail");
            } else {
                return Err(CodegenError {
                    span: instruction.span,
                    message: "own native backend does not support aggregate lengths".to_owned(),
                });
            }
        }
        InstructionKind::Substring {
            result,
            text,
            start,
            length,
        } => {
            writeln!(
                output,
                "    const char* v{} = axle_c_substring(v{}, v{}, v{});",
                result.0, text.0, start.0, length.0
            )
            .expect("writing to a String cannot fail");
        }
        InstructionKind::IndexOf {
            result,
            text,
            needle,
        } => {
            writeln!(
                output,
                "    int64_t v{} = axle_c_index_of(v{}, v{});",
                result.0, text.0, needle.0
            )
            .expect("writing to a String cannot fail");
        }
        InstructionKind::Print { value } => {
            let ty = value_types.get(value).ok_or_else(|| CodegenError {
                span: instruction.span,
                message: "print refers to a value without a type".to_owned(),
            })?;
            match ty {
                Type::Int => {
                    writeln!(output, "    printf(\"%lld\\n\", (long long)v{});", value.0)
                        .expect("writing to a String cannot fail");
                }
                Type::Bool => {
                    writeln!(
                        output,
                        "    printf(\"%s\\n\", v{} ? \"true\" : \"false\");",
                        value.0
                    )
                    .expect("writing to a String cannot fail");
                }
                Type::String => {
                    writeln!(output, "    printf(\"%s\\n\", v{});", value.0)
                        .expect("writing to a String cannot fail");
                }
                _ => {
                    return Err(CodegenError {
                        span: instruction.span,
                        message: "own native backend does not support printing this value"
                            .to_owned(),
                    });
                }
            }
        }
        InstructionKind::Phi { .. } => {}
        _ => {
            return Err(CodegenError {
                span: instruction.span,
                message: "own native backend does not support this instruction".to_owned(),
            });
        }
    }
    Ok(())
}

pub fn emit_qbe_modules(
    program: &CfgProgram,
    source: &str,
    modules: &[axle_types::ModuleInfo],
) -> Result<Vec<String>, CodegenError> {
    if modules.is_empty() {
        return Ok(vec![emit_qbe_unit(
            program,
            source,
            None,
            Some(0),
            true,
            true,
        )?]);
    }
    modules
        .iter()
        .enumerate()
        .map(|(index, module)| {
            emit_qbe_unit(
                program,
                source,
                Some((module.start, module.end)),
                Some(index),
                module.name.is_empty(),
                true,
            )
        })
        .collect()
}

fn emit_qbe_unit(
    program: &CfgProgram,
    source: &str,
    span: Option<(usize, usize)>,
    module_index: Option<usize>,
    is_root: bool,
    export_functions: bool,
) -> Result<String, CodegenError> {
    let mut emitter = ModuleEmitter {
        program,
        source,
        span,
        module_index,
        export_functions,
        data_definitions: Vec::new(),
        next_string_id: 0,
        next_scratch_id: 0,
        next_label_id: 0,
    };

    let main_function = if is_root { emitter.find_main()? } else { None };
    let initializers = if is_root {
        emitter.find_initializers()?
    } else {
        Vec::new()
    };
    let mut functions = Vec::with_capacity(program.functions.len());
    for (index, function) in program.functions.iter().enumerate() {
        if function.id.0 != index {
            return Err(emitter.error(function.name, "function IDs must match their order"));
        }
        if !emitter.contains_function(function) {
            continue;
        }
        functions.push(emitter.emit_function(function)?);
    }

    let mut output = String::from("# Axle QBE IL (amd64 SysV)\n\n");
    for definition in emitter.data_definitions {
        output.push_str(&definition);
        output.push('\n');
    }
    for function in functions {
        output.push_str(&function);
        output.push('\n');
    }
    for function in &program.functions {
        if function.id.0 >= 16 {
            continue;
        }
        if function.parameters.len() == 2
            && function.parameters[0].ty == Type::HttpRequest
            && function.parameters[1].ty == Type::HttpResponse
            && function.return_type == Type::Int
        {
            writeln!(
                output,
                "export function w $axle_http_handler_{}(l %request, l %response) {{\n@entry\n\
\t%result =w call $axle_fn{}(l %request, l %response)\n\
\tret %result\n}}\n",
                function.id.0,
                function.id.0
            )
            .expect("writing to a String cannot fail");
        }
    }
    if let Some(function_id) = main_function {
        output.push_str(
            "export function w $main() {\n@axle_entry\n\
\t%axle_arena =l call $axle_arena_create()\n\
\t%axle_previous_arena =l call $axle_arena_enter(l %axle_arena)\n",
        );
        for initializer in initializers {
            writeln!(
                output,
                "\t%axle_init_result_{} =l call $axle_fn{}()\n\
\tjnz %axle_init_result_{}, @axle_init_failure_{}, @axle_init_next_{}\n\
@axle_init_failure_{}\n\
\t%axle_init_status_{} =w copy %axle_init_result_{}\n\
\tcall $axle_arena_leave(l %axle_previous_arena)\n\
\tcall $axle_arena_destroy(l %axle_arena)\n\
\tret %axle_init_status_{}\n\
@axle_init_next_{}",
                initializer.0,
                initializer.0,
                initializer.0,
                initializer.0,
                initializer.0,
                initializer.0,
                initializer.0,
                initializer.0,
                initializer.0,
                initializer.0,
            )
            .expect("writing to a String cannot fail");
        }
        writeln!(
            output,
            "\t%axle_main_result =l call $axle_fn{}()\n\
\t%axle_exit_status =w copy %axle_main_result\n\
\tcall $axle_arena_leave(l %axle_previous_arena)\n\
\tcall $axle_arena_destroy(l %axle_arena)\n\
\tret %axle_exit_status\n}}",
            function_id.0
        )
        .expect("writing to a String cannot fail");
    }
    Ok(output)
}

struct ModuleEmitter<'a> {
    program: &'a CfgProgram,
    source: &'a str,
    span: Option<(usize, usize)>,
    module_index: Option<usize>,
    export_functions: bool,
    data_definitions: Vec<String>,
    next_string_id: usize,
    next_scratch_id: usize,
    next_label_id: usize,
}

impl ModuleEmitter<'_> {
    fn find_initializers(&self) -> Result<Vec<FunctionId>, CodegenError> {
        let mut initializers = Vec::new();
        for function in &self.program.functions {
            if self.source_text(function.name)? != "init" {
                continue;
            }
            if !function.parameters.is_empty() || function.return_type != Type::Int {
                return Err(self.error(
                    function.name,
                    "module initializer must have signature `fn init() -> int`",
                ));
            }
            initializers.push(function.id);
        }
        Ok(initializers)
    }

    fn find_main(&self) -> Result<Option<FunctionId>, CodegenError> {
        let mut main = None;
        for function in &self.program.functions {
            if !self.contains_function(function) {
                continue;
            }
            if self.source_text(function.name)? == "main" {
                if main.is_some() {
                    return Err(self.error(function.name, "duplicate `main` function"));
                }
                if !function.parameters.is_empty() || function.return_type != Type::Int {
                    return Err(self.error(
                        function.name,
                        "`main` must have signature `fn main() -> int` for the native entry point",
                    ));
                }
                main = Some(function.id);
            }
        }
        Ok(main)
    }

    fn contains_function(&self, function: &CfgFunction) -> bool {
        self.span
            .is_none_or(|(start, end)| function.name.offset >= start && function.name.offset < end)
    }

    fn emit_function(&mut self, function: &CfgFunction) -> Result<String, CodegenError> {
        if function.is_async {
            return self.emit_async_function(function);
        }
        self.validate_function(function)?;
        let value_types = collect_value_types(function)?;
        let negated_min_literals = collect_negated_min_literals(function, self.source);
        let locals: HashMap<LocalId, Type> = function
            .locals
            .iter()
            .map(|local| (local.id, local.ty))
            .collect();
        let mut output = String::new();

        write!(
            output,
            "{} {} $axle_fn{}(",
            if self.export_functions {
                "export function"
            } else {
                "function"
            },
            qbe_type(function.return_type),
            function.id.0
        )
        .expect("writing to a String cannot fail");
        for (index, parameter) in function.parameters.iter().enumerate() {
            if index != 0 {
                output.push_str(", ");
            }
            write!(output, "{} %p{}", qbe_type(parameter.ty), parameter.index)
                .expect("writing to a String cannot fail");
        }
        output.push_str(") {\n");

        for block in &function.blocks {
            writeln!(output, "@b{}", block.id.0).expect("writing to a String cannot fail");
            if block.id == function.entry {
                self.emit_entry_allocations(function, &mut output)?;
            }
            for instruction in &block.instructions {
                self.emit_instruction(
                    function,
                    instruction,
                    &locals,
                    &value_types,
                    &negated_min_literals,
                    &mut output,
                )?;
            }
            self.emit_terminator(function, block, &value_types, &mut output)?;
        }

        output.push_str("}\n");
        Ok(output)
    }

    fn emit_async_function(&mut self, function: &CfgFunction) -> Result<String, CodegenError> {
        self.validate_function(function)?;
        if !self
            .program
            .tasks
            .iter()
            .any(|task| task.result == function.return_type)
        {
            return Err(self.error(function.span, "async function task type was not registered"));
        }
        let async_result_size = match function.return_type {
            Type::Struct(id) => self.struct_layout(id, function.span)?.size,
            Type::Array(id) => self.array_layout(id, function.span)?.size,
            Type::Vector(_) => 8,
            Type::Task(_) | Type::Json | Type::Map | Type::Set
            | Type::HttpRequest | Type::HttpResponse
            | Type::HttpRouter | Type::HttpServer | Type::StringBuilder => 8,
            Type::Int | Type::String | Type::Bool => 8,
        };

        let value_types = collect_value_types(function)?;
        let negated_min_literals = collect_negated_min_literals(function, self.source);
        let locals: HashMap<LocalId, Type> = function
            .locals
            .iter()
            .map(|local| (local.id, local.ty))
            .collect();
        let layout = self.async_frame_layout(function, &value_types)?;

        let mut entries = vec![AsyncEntry {
            state: 0,
            block: function.entry,
            instruction: 0,
        }];
        let mut await_states = HashMap::new();
        for block in &function.blocks {
            for instruction in &block.instructions {
                if let InstructionKind::Await { result, .. } = instruction.kind {
                    let state = entries.len();
                    entries.push(AsyncEntry {
                        state,
                        block: block.id,
                        instruction: 0,
                    });
                    await_states.insert(result, state);
                }
            }
        }

        let mut output = String::new();
        write!(output, "function l $axle_fn{}(", function.id.0)
            .expect("writing to a String cannot fail");
        for (index, parameter) in function.parameters.iter().enumerate() {
            if index != 0 {
                output.push_str(", ");
            }
            write!(output, "{} %p{}", qbe_type(parameter.ty), parameter.index)
                .expect("writing to a String cannot fail");
        }
        output.push_str(") {\n@entry\n");
        writeln!(
            output,
            "\t%task =l call $axle_task_create(l $axle_fn{}_poll, l {}, l {})\n\
\t%frame =l call $axle_task_frame(l %task)",
            function.id.0, layout.frame_size, async_result_size
        )
        .expect("writing to a String cannot fail");

        for parameter in &function.parameters {
            let offset = layout.local_offsets[&parameter.local];
            let destination = self.offset_address("%frame", offset, &mut output);
            match parameter.ty {
                Type::Struct(_) | Type::Array(_) => {
                    self.emit_deep_copy(
                        &format!("%p{}", parameter.index),
                        &destination,
                        parameter.ty,
                        parameter.span,
                        &mut output,
                    )?;
                }
                _ => {
                    writeln!(
                        output,
                        "\t{} %p{}, {destination}",
                        store_instruction(parameter.ty),
                        parameter.index
                    )
                    .expect("writing to a String cannot fail");
                }
            }
        }
        output.push_str("\tret %task\n}\n\n");

        self.emit_async_dispatcher(function, &entries, &mut output);
        for entry in &entries {
            self.emit_async_state(
                function,
                *entry,
                &layout,
                &await_states,
                &locals,
                &value_types,
                &negated_min_literals,
                &mut output,
            )?;
        }
        Ok(output)
    }

    fn async_frame_layout(
        &mut self,
        function: &CfgFunction,
        value_types: &HashMap<ValueId, Type>,
    ) -> Result<AsyncFrameLayout, CodegenError> {
        let mut offset = 8_u64;
        let mut local_offsets = HashMap::new();
        for local in &function.locals {
            offset = align_eight(offset);
            local_offsets.insert(local.id, offset);
            let size = match local.ty {
                Type::Bool => 4,
                Type::Int | Type::String | Type::Vector(_) | Type::Task(_)
                | Type::Json | Type::Map | Type::Set
                | Type::HttpRequest | Type::HttpResponse
                | Type::HttpRouter | Type::HttpServer | Type::StringBuilder => 8,
                Type::Struct(id) => self.struct_layout(id, local.name)?.size,
                Type::Array(id) => self.array_layout(id, local.name)?.size,
            };
            offset = offset
                .checked_add(size.max(1))
                .ok_or_else(|| self.error(local.name, "async frame size overflow"))?;
        }

        let mut value_ids: Vec<_> = value_types.keys().copied().collect();
        value_ids.sort_by_key(|value| value.0);
        let mut value_offsets = HashMap::new();
        for value in value_ids {
            offset = align_eight(offset);
            value_offsets.insert(value, offset);
            offset = offset
                .checked_add(8)
                .ok_or_else(|| self.error(function.span, "async frame size overflow"))?;
        }
        Ok(AsyncFrameLayout {
            local_offsets,
            value_offsets,
            frame_size: align_eight(offset),
        })
    }

    fn emit_async_dispatcher(
        &mut self,
        function: &CfgFunction,
        entries: &[AsyncEntry],
        output: &mut String,
    ) {
        writeln!(
            output,
            "function w $axle_fn{}_poll(l %task) {{\n@entry\n\
\t%frame =l call $axle_task_frame(l %task)\n\
\t%state_addr =l add %frame, 0\n\
\t%state =l loadl %state_addr",
            function.id.0
        )
        .expect("writing to a String cannot fail");
        for entry in entries {
            let comparison = format!("%state_check_{}", entry.state);
            let next_label = format!("@state_check_{}", entry.state + 1);
            writeln!(
                output,
                "\t{comparison} =w ceql %state, {}\n\tjnz {comparison}, @state_call_{}, {next_label}\n\
@state_call_{}\n\
\t%state_result_{} =w call $axle_fn{}_state{}(l %task)\n\
\tret %state_result_{}\n{next_label}",
                entry.state,
                entry.state,
                entry.state,
                entry.state,
                function.id.0,
                entry.state,
                entry.state,
            )
            .expect("writing to a String cannot fail");
        }
        output.push_str("\tret -1\n}\n");
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_async_state(
        &mut self,
        function: &CfgFunction,
        entry: AsyncEntry,
        layout: &AsyncFrameLayout,
        await_states: &HashMap<ValueId, usize>,
        locals: &HashMap<LocalId, Type>,
        value_types: &HashMap<ValueId, Type>,
        negated_min_literals: &HashSet<ValueId>,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        if entry.instruction != 0 {
            return Err(self.error(function.span, "async resume points must start at a block boundary"));
        }
        let reachable = reachable_blocks(function, entry.block);
        let mut defined = HashSet::new();
        for block_id in &reachable {
            let block = &function.blocks[block_id.0];
            for instruction in &block.instructions {
                if let Some(result) = instruction_result(&instruction.kind) {
                    defined.insert(result);
                }
            }
        }

        writeln!(
            output,
            "\nfunction w $axle_fn{}_state{}(l %task) {{\n@entry\n\
\t%frame =l call $axle_task_frame(l %task)",
            function.id.0, entry.state
        )
        .expect("writing to a String cannot fail");
        let mut local_ids: Vec<_> = layout.local_offsets.keys().copied().collect();
        local_ids.sort_by_key(|local| local.0);
        for local in local_ids {
            writeln!(
                output,
                "\t%slot{} =l add %frame, {}",
                local.0, layout.local_offsets[&local]
            )
            .expect("writing to a String cannot fail");
        }

        let mut value_ids: Vec<_> = value_types.keys().copied().collect();
        value_ids.sort_by_key(|value| value.0);
        for value in &value_ids {
            if defined.contains(value) {
                continue;
            }
            let ty = value_types[value];
            let address = self.offset_address("%frame", layout.value_offsets[value], output);
            writeln!(
                output,
                "\t%v{} ={} {} {address}",
                value.0,
                qbe_type(ty),
                load_instruction(ty)
            )
            .expect("writing to a String cannot fail");
        }

        for block_id in &reachable {
            let block = &function.blocks[block_id.0];
            for instruction in &block.instructions {
                match &instruction.kind {
                    InstructionKind::StructLiteral {
                        result, struct_id, ..
                    } => {
                        let size = self.struct_layout(*struct_id, instruction.span)?.size;
                        writeln!(
                            output,
                            "\t%struct{} =l call $axle_alloc(l {size})",
                            result.0
                        )
                        .expect("writing to a String cannot fail");
                    }
                    InstructionKind::ArrayLiteral {
                        result, array_id, ..
                    } => {
                        let size = self.array_layout(*array_id, instruction.span)?.size;
                        writeln!(
                            output,
                            "\t%array{} =l call $axle_alloc(l {size})",
                            result.0
                        )
                        .expect("writing to a String cannot fail");
                    }
                    _ => {}
                }
            }
        }
        writeln!(output, "\tjmp @b{}", entry.block.0)
            .expect("writing to a String cannot fail");

        for block_id in &reachable {
            let block = &function.blocks[block_id.0];
            writeln!(output, "@b{}", block.id.0).expect("writing to a String cannot fail");
            for instruction in &block.instructions {
                if let InstructionKind::Await {
                    result,
                    task,
                    ty,
                } = &instruction.kind
                {
                    self.emit_await_instruction(
                        instruction.span,
                        *result,
                        *task,
                        *ty,
                        await_states,
                        output,
                    )?;
                } else if let InstructionKind::Phi {
                    result,
                    ty,
                    incoming,
                } = &instruction.kind
                {
                    let inputs: Vec<_> = incoming
                        .iter()
                        .filter(|(predecessor, _)| reachable.contains(predecessor))
                        .collect();
                    match inputs.as_slice() {
                        [(_, value)] => {
                            writeln!(
                                output,
                                "\t%v{} ={} copy %v{}",
                                result.0,
                                qbe_type(*ty),
                                value.0
                            )
                            .expect("writing to a String cannot fail");
                        }
                        [] => {
                            return Err(self.error(
                                instruction.span,
                                "async state contains a phi without reachable inputs",
                            ));
                        }
                        _ => {
                            let mut filtered = instruction.clone();
                            if let InstructionKind::Phi { incoming, .. } = &mut filtered.kind {
                                *incoming = inputs
                                    .iter()
                                    .map(|(block, value)| (*block, *value))
                                    .collect();
                            }
                            self.emit_instruction(
                                function,
                                &filtered,
                                locals,
                                value_types,
                                negated_min_literals,
                                output,
                            )?;
                        }
                    }
                } else {
                    self.emit_instruction(
                        function,
                        instruction,
                        locals,
                        value_types,
                        negated_min_literals,
                        output,
                    )?;
                }

                if let Some(result) = instruction_result(&instruction.kind) {
                    let ty = value_types[&result];
                    let address = self.offset_address(
                        "%frame",
                        layout.value_offsets[&result],
                        output,
                    );
                    writeln!(
                        output,
                        "\t{} %v{}, {address}",
                        store_instruction(ty),
                        result.0
                    )
                    .expect("writing to a String cannot fail");
                }
            }

            match &block.terminator {
                Terminator::Return(value) => {
                    let result_address = self.fresh_scratch();
                    writeln!(
                        output,
                        "\t{result_address} =l call $axle_task_result_storage(l %task)",
                    )
                    .expect("writing to a String cannot fail");
                    match function.return_type {
                        Type::Struct(_) | Type::Array(_) => {
                            self.emit_deep_copy(
                                &format!("%v{}", value.0),
                                &result_address,
                                function.return_type,
                                block.span,
                                output,
                            )?;
                        }
                        _ => {
                            writeln!(
                                output,
                                "\t{} %v{}, {result_address}",
                                store_instruction(function.return_type),
                                value.0
                            )
                            .expect("writing to a String cannot fail");
                        }
                    }
                    output.push_str("\tret 1\n");
                }
                Terminator::Unreachable => output.push_str("\tret -1\n"),
                _ => self.emit_terminator(function, block, value_types, output)?,
            }
        }
        output.push_str("}\n");
        Ok(())
    }

    fn emit_await_instruction(
        &mut self,
        span: Span,
        result: ValueId,
        task: ValueId,
        ty: Type,
        await_states: &HashMap<ValueId, usize>,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        let state = await_states
            .get(&result)
            .copied()
            .ok_or_else(|| self.error(span, "await state was not registered"))?;
        let status = self.fresh_scratch();
        let failed = self.fresh_scratch();
        let ready = self.fresh_scratch();
        let result_pointer = self.fresh_scratch();
        let state_address = self.fresh_scratch();
        writeln!(
            output,
            "\tcall $axle_task_spawn(l %v{task})\n\
\t{status} =w call $axle_task_status(l %v{task})\n\
\t{failed} =w ceqw {status}, -1\n\
\tjnz {failed}, @await_failed_{state}, @await_check_{state}\n\
@await_failed_{state}\n\tret -1\n\
@await_check_{state}\n\
\t{ready} =w ceqw {status}, 1\n\
\tjnz {ready}, @await_ready_{state}, @await_pending_{state}\n\
@await_pending_{state}\n\
\t{state_address} =l add %frame, 0\n\
\tstorel {state}, {state_address}\n\
\tret 0\n\
@await_ready_{state}\n\
\t{result_pointer} =l call $axle_task_result(l %v{task})",
            status = status,
            failed = failed,
            ready = ready,
            result_pointer = result_pointer,
            state_address = state_address,
            task = task.0,
        )
        .expect("writing to a String cannot fail");
        match ty {
            Type::Struct(_) | Type::Array(_) => {
                let copy = self.emit_value_copy_from_address(&result_pointer, ty, span, output)?;
                writeln!(output, "\t%v{} =l copy {copy}", result.0)
                    .expect("writing to a String cannot fail");
            }
            _ => {
                writeln!(
                    output,
                    "\t%v{} ={} {} {result_pointer}",
                    result.0,
                    qbe_type(ty),
                    load_instruction(ty)
                )
                .expect("writing to a String cannot fail");
            }
        }
        Ok(())
    }

    fn validate_function(&self, function: &CfgFunction) -> Result<(), CodegenError> {
        if function.blocks.is_empty() || function.entry != BlockId(0) {
            return Err(self.error(function.span, "function must have entry block zero"));
        }
        for (index, block) in function.blocks.iter().enumerate() {
            if block.id.0 != index {
                return Err(self.error(block.span, "basic block IDs must match their order"));
            }
            if matches!(&block.terminator, Terminator::Goto(BlockId(0)))
                || matches!(
                    &block.terminator,
                    Terminator::Branch {
                        then_block: BlockId(0),
                        ..
                    } | Terminator::Branch {
                        else_block: BlockId(0),
                        ..
                    }
                )
            {
                return Err(self.error(block.span, "control flow cannot jump to the entry block"));
            }
        }
        for (index, parameter) in function.parameters.iter().enumerate() {
            if parameter.index != index {
                return Err(self.error(parameter.span, "parameter indexes must be sequential"));
            }
            if !function
                .locals
                .iter()
                .any(|local| local.id == parameter.local && local.ty == parameter.ty)
            {
                return Err(self.error(parameter.span, "parameter has no matching local slot"));
            }
        }
        Ok(())
    }

    fn emit_entry_allocations(
        &mut self,
        function: &CfgFunction,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        for local in &function.locals {
            let (instruction, size) = match local.ty {
                Type::Bool => ("alloc4", 4),
                Type::Int | Type::String | Type::Vector(_) | Type::Task(_)
                | Type::Json | Type::Map | Type::Set
                | Type::HttpRequest | Type::HttpResponse
                | Type::HttpRouter | Type::HttpServer | Type::StringBuilder => ("alloc8", 8),
                Type::Struct(id) => {
                    let size = self.struct_layout(id, local.name)?.size;
                    writeln!(
                        output,
                        "\t%slot{} =l call $axle_alloc(l {size})",
                        local.id.0
                    )
                    .expect("writing to a String cannot fail");
                    continue;
                }
                Type::Array(id) => {
                    let size = self.array_layout(id, local.name)?.size;
                    writeln!(
                        output,
                        "\t%slot{} =l call $axle_alloc(l {size})",
                        local.id.0
                    )
                    .expect("writing to a String cannot fail");
                    continue;
                }
            };
            writeln!(output, "\t%slot{} =l {instruction} {size}", local.id.0)
                .expect("writing to a String cannot fail");
        }
        for block in &function.blocks {
            for instruction in &block.instructions {
                match &instruction.kind {
                    InstructionKind::StructLiteral {
                        result, struct_id, ..
                    } => {
                        let size = self.struct_layout(*struct_id, instruction.span)?.size;
                        writeln!(
                            output,
                            "\t%struct{} =l call $axle_alloc(l {size})",
                            result.0
                        )
                        .expect("writing to a String cannot fail");
                    }
                    InstructionKind::ArrayLiteral {
                        result, array_id, ..
                    } => {
                        let size = self.array_layout(*array_id, instruction.span)?.size;
                        writeln!(output, "\t%array{} =l call $axle_alloc(l {size})", result.0)
                            .expect("writing to a String cannot fail");
                    }
                    _ => {}
                }
            }
        }
        for parameter in &function.parameters {
            let local = function
                .locals
                .iter()
                .find(|local| local.id == parameter.local)
                .ok_or_else(|| {
                    self.error(parameter.span, "parameter has no matching local slot")
                })?;
            if local.ty != parameter.ty {
                return Err(self.error(parameter.span, "parameter and local slot types differ"));
            }
            match parameter.ty {
                Type::Struct(_) | Type::Array(_) => {
                    self.emit_deep_copy(
                        &format!("%p{}", parameter.index),
                        &format!("%slot{}", parameter.local.0),
                        parameter.ty,
                        parameter.span,
                        output,
                    )?;
                }
                _ => {
                    writeln!(
                        output,
                        "\t{} %p{}, %slot{}",
                        store_instruction(parameter.ty),
                        parameter.index,
                        parameter.local.0
                    )
                    .expect("writing to a String cannot fail");
                }
            }
        }
        Ok(())
    }

    fn emit_instruction(
        &mut self,
        function: &CfgFunction,
        instruction: &Instruction,
        locals: &HashMap<LocalId, Type>,
        value_types: &HashMap<ValueId, Type>,
        negated_min_literals: &HashSet<ValueId>,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        match &instruction.kind {
            InstructionKind::Constant { result, ty, value } => {
                let value = match value {
                    Constant::IntegerLiteral(span) => {
                        let text = self.source_text(*span)?;
                        match text.parse::<i64>() {
                            Ok(value) => value.to_string(),
                            Err(_)
                                if negated_min_literals.contains(result)
                                    && text.parse::<u64>().ok() == Some(1_u64 << 63) =>
                            {
                                i64::MIN.to_string()
                            }
                            Err(_) => {
                                return Err(self.error(
                                    *span,
                                    "integer literal is outside the signed 64-bit range",
                                ));
                            }
                        }
                    }
                    Constant::Integer(value) => {
                        if *ty != Type::Int {
                            return Err(
                                self.error(instruction.span, "integer constant has non-int type")
                            );
                        }
                        value.to_string()
                    }
                    Constant::Bool(value) => {
                        if *ty != Type::Bool {
                            return Err(
                                self.error(instruction.span, "boolean constant has non-bool type")
                            );
                        }
                        usize::from(*value).to_string()
                    }
                    Constant::StringLiteral(span) => {
                        if *ty != Type::String {
                            return Err(
                                self.error(instruction.span, "string constant has non-string type")
                            );
                        }
                        self.emit_string_constant(*span)?
                    }
                };
                writeln!(output, "\t%v{} ={} copy {value}", result.0, qbe_type(*ty))
                    .expect("writing to a String cannot fail");
            }
            InstructionKind::LoadLocal { result, local, ty } => {
                let local_type = self.local_type(locals, *local, instruction.span)?;
                if local_type != *ty {
                    return Err(self.error(instruction.span, "load type does not match local slot"));
                }
                if matches!(ty, Type::Struct(_) | Type::Array(_)) {
                    writeln!(output, "\t%v{} =l copy %slot{}", result.0, local.0)
                        .expect("writing to a String cannot fail");
                } else {
                    writeln!(
                        output,
                        "\t%v{} ={} {} %slot{}",
                        result.0,
                        qbe_type(*ty),
                        load_instruction(*ty),
                        local.0
                    )
                    .expect("writing to a String cannot fail");
                }
            }
            InstructionKind::StoreLocal { local, value } => {
                let ty = self.local_type(locals, *local, instruction.span)?;
                self.require_value_type(value_types, *value, ty, instruction.span)?;
                if matches!(ty, Type::Struct(_) | Type::Array(_)) {
                    self.emit_deep_copy(
                        &format!("%v{}", value.0),
                        &format!("%slot{}", local.0),
                        ty,
                        instruction.span,
                        output,
                    )?;
                } else {
                    writeln!(
                        output,
                        "\t{} %v{}, %slot{}",
                        store_instruction(ty),
                        value.0,
                        local.0
                    )
                    .expect("writing to a String cannot fail");
                }
            }
            InstructionKind::Call {
                result,
                function: function_id,
                arguments,
                ty,
            } => {
                let callee = self.function(*function_id, instruction.span)?;
                if arguments.len() != callee.parameters.len() {
                    return Err(self.error(
                        instruction.span,
                        "call argument count does not match function",
                    ));
                }
                let expected_type = if callee.is_async {
                    self.program
                        .tasks
                        .iter()
                        .position(|task| task.result == callee.return_type)
                        .map(|index| Type::Task(axle_types::TaskId(index)))
                        .ok_or_else(|| {
                            self.error(instruction.span, "async task result type is not registered")
                        })?
                } else {
                    callee.return_type
                };
                if expected_type != *ty {
                    return Err(
                        self.error(instruction.span, "call result type does not match function")
                    );
                }
                write!(
                    output,
                    "\t%v{} ={} call $axle_fn{}(",
                    result.0,
                    qbe_type(*ty),
                    function_id.0
                )
                .expect("writing to a String cannot fail");
                for (index, (argument, parameter)) in
                    arguments.iter().zip(&callee.parameters).enumerate()
                {
                    if index != 0 {
                        output.push_str(", ");
                    }
                    self.require_value_type(
                        value_types,
                        *argument,
                        parameter.ty,
                        instruction.span,
                    )?;
                    write!(output, "{} %v{}", qbe_type(parameter.ty), argument.0)
                        .expect("writing to a String cannot fail");
                }
                output.push_str(")\n");
            }
            InstructionKind::Unary {
                result,
                operator,
                operand,
                ty,
            } => {
                let operand_type = *value_types.get(operand).ok_or_else(|| {
                    self.error(instruction.span, "unary operand has no value definition")
                })?;
                let operation = match operator {
                    IrUnaryOperator::Negate if operand_type == Type::Int && *ty == Type::Int => {
                        "neg"
                    }
                    IrUnaryOperator::Not if operand_type == Type::Bool && *ty == Type::Bool => {
                        "ceqw"
                    }
                    _ => return Err(self.error(instruction.span, "invalid unary operation in CFG")),
                };
                if *operator == IrUnaryOperator::Not {
                    writeln!(output, "\t%v{} =w {operation} %v{}, 0", result.0, operand.0)
                        .expect("writing to a String cannot fail");
                } else if negated_min_literals.contains(operand) {
                    writeln!(output, "\t%v{} =l copy %v{}", result.0, operand.0)
                        .expect("writing to a String cannot fail");
                } else {
                    writeln!(output, "\t%v{} =l {operation} %v{}", result.0, operand.0)
                        .expect("writing to a String cannot fail");
                }
            }
            InstructionKind::Binary {
                result,
                operator,
                left,
                right,
                ty,
            } => self.emit_binary(
                instruction.span,
                *result,
                *operator,
                *left,
                *right,
                *ty,
                value_types,
                output,
            )?,
            InstructionKind::Phi {
                result,
                ty,
                incoming,
            } => {
                if incoming.len() < 2 {
                    return Err(self.error(instruction.span, "phi must have at least two inputs"));
                }
                write!(output, "\t%v{} ={} phi ", result.0, qbe_type(*ty))
                    .expect("writing to a String cannot fail");
                for (index, (block, value)) in incoming.iter().enumerate() {
                    if block.0 >= function.blocks.len() {
                        return Err(self.error(instruction.span, "phi refers to a missing block"));
                    }
                    self.require_value_type(value_types, *value, *ty, instruction.span)?;
                    if index != 0 {
                        output.push_str(", ");
                    }
                    write!(output, "@b{} %v{}", block.0, value.0)
                        .expect("writing to a String cannot fail");
                }
                output.push('\n');
            }
            InstructionKind::StructLiteral {
                result,
                struct_id,
                fields,
            } => {
                let layout = self.struct_layout(*struct_id, instruction.span)?;
                if fields.len() != layout.fields.len() {
                    return Err(self.error(
                        instruction.span,
                        "struct literal field count does not match its type",
                    ));
                }
                let layout_fields = layout.fields.clone();
                let destination = format!("%struct{}", result.0);
                for (value, field) in fields.iter().zip(&layout_fields) {
                    self.require_value_type(value_types, *value, field.ty, instruction.span)?;
                    self.emit_store_at(
                        &destination,
                        field.offset,
                        field.ty,
                        *value,
                        instruction.span,
                        output,
                    )?;
                }
                writeln!(output, "\t%v{} =l copy {destination}", result.0)
                    .expect("writing to a String cannot fail");
            }
            InstructionKind::LoadField {
                result,
                base,
                field,
                ty,
            } => {
                let base_type = *value_types.get(base).ok_or_else(|| {
                    self.error(instruction.span, "field base has no value definition")
                })?;
                let Type::Struct(id) = base_type else {
                    return Err(self.error(instruction.span, "field load base is not a struct"));
                };
                let layout = self.struct_layout(id, instruction.span)?;
                let field = *layout.fields.get(*field).ok_or_else(|| {
                    self.error(instruction.span, "field load refers to a missing field")
                })?;
                if field.ty != *ty {
                    return Err(
                        self.error(instruction.span, "field load type does not match field")
                    );
                }
                let address = self.field_address(*base, field.offset, output);
                writeln!(
                    output,
                    "\t%v{} ={} {} {address}",
                    result.0,
                    qbe_type(*ty),
                    load_instruction(*ty)
                )
                .expect("writing to a String cannot fail");
            }
            InstructionKind::StoreField { base, field, value } => {
                let base_type = *value_types.get(base).ok_or_else(|| {
                    self.error(instruction.span, "field base has no value definition")
                })?;
                let Type::Struct(id) = base_type else {
                    return Err(self.error(instruction.span, "field store base is not a struct"));
                };
                let layout = self.struct_layout(id, instruction.span)?;
                let field = *layout.fields.get(*field).ok_or_else(|| {
                    self.error(instruction.span, "field store refers to a missing field")
                })?;
                self.require_value_type(value_types, *value, field.ty, instruction.span)?;
                let address = self.field_address(*base, field.offset, output);
                self.emit_store_value(&address, field.ty, *value, instruction.span, output)?;
            }
            InstructionKind::ArrayLiteral {
                result,
                array_id,
                elements,
            } => {
                let layout = *self.array_layout(*array_id, instruction.span)?;
                if elements.len() != layout.length {
                    return Err(self.error(
                        instruction.span,
                        "array literal element count does not match its type",
                    ));
                }
                let destination = format!("%array{}", result.0);
                for (index, value) in elements.iter().enumerate() {
                    self.require_value_type(value_types, *value, layout.element, instruction.span)?;
                    self.emit_store_at(
                        &destination,
                        8 * index as u64,
                        layout.element,
                        *value,
                        instruction.span,
                        output,
                    )?;
                }
                writeln!(output, "\t%v{} =l copy {destination}", result.0)
                    .expect("writing to a String cannot fail");
            }
            InstructionKind::LoadIndex {
                result,
                base,
                index,
                ty,
            } => {
                let base_type = *value_types.get(base).ok_or_else(|| {
                    self.error(instruction.span, "index base has no value definition")
                })?;
                match base_type {
                    Type::Array(id) => {
                        let layout = *self.array_layout(id, instruction.span)?;
                        if layout.element != *ty {
                            return Err(self.error(
                                instruction.span,
                                "array element type does not match index load",
                            ));
                        }
                        self.require_value_type(value_types, *index, Type::Int, instruction.span)?;
                        writeln!(
                            output,
                            "\tcall $axle_check_bounds(l %v{}, l {})",
                            index.0, layout.length
                        )
                        .expect("writing to a String cannot fail");
                        let address = self.index_address(*base, *index, output);
                        writeln!(
                            output,
                            "\t%v{} ={} {} {address}",
                            result.0,
                            qbe_type(*ty),
                            load_instruction(*ty)
                        )
                        .expect("writing to a String cannot fail");
                    }
                    Type::String => {
                        if *ty != Type::Int {
                            return Err(
                                self.error(instruction.span, "string index must load an int value")
                            );
                        }
                        self.require_value_type(value_types, *index, Type::Int, instruction.span)?;
                        let data = self.fresh_scratch();
                        let address = self.fresh_scratch();
                        let length_address = self.fresh_scratch();
                        let length = self.fresh_scratch();
                        writeln!(output, "\t{data} =l loadl %v{}", base.0)
                            .expect("writing to a String cannot fail");
                        writeln!(output, "\t{length_address} =l add %v{}, 8", base.0)
                            .expect("writing to a String cannot fail");
                        writeln!(output, "\t{length} =l loadl {length_address}")
                            .expect("writing to a String cannot fail");
                        writeln!(
                            output,
                            "\tcall $axle_check_bounds(l %v{}, l {length})",
                            index.0
                        )
                        .expect("writing to a String cannot fail");
                        writeln!(output, "\t{address} =l add {data}, %v{}", index.0)
                            .expect("writing to a String cannot fail");
                        writeln!(output, "\t%v{} =l loadub {address}", result.0)
                            .expect("writing to a String cannot fail");
                    }
                    Type::Vector(id) => {
                        let layout = *self.vector_layout(id, instruction.span)?;
                        let address = self.fresh_scratch();
                        writeln!(
                            output,
                            "\t{address} =l call $axle_vec_get(l %v{}, l %v{})",
                            base.0, index.0
                        )
                        .expect("writing to a String cannot fail");
                        writeln!(
                            output,
                            "\t%v{} ={} {} {address}",
                            result.0,
                            qbe_type(layout.element),
                            load_instruction(layout.element)
                        )
                        .expect("writing to a String cannot fail");
                    }
                    _ => {
                        return Err(self.error(
                            instruction.span,
                            "index load base is not an array or string",
                        ));
                    }
                }
            }
            InstructionKind::Length { result, value } => {
                let base_type = *value_types.get(value).ok_or_else(|| {
                    self.error(instruction.span, "`len` operand has no value definition")
                })?;
                match base_type {
                    Type::String => {
                        let length_address = self.fresh_scratch();
                        writeln!(output, "\t{length_address} =l add %v{}, 8", value.0)
                            .expect("writing to a String cannot fail");
                        writeln!(output, "\t%v{} =l loadl {length_address}", result.0)
                            .expect("writing to a String cannot fail");
                    }
                    Type::Array(id) => {
                        let layout = self.array_layout(id, instruction.span)?;
                        writeln!(output, "\t%v{} =l copy {}", result.0, layout.length)
                            .expect("writing to a String cannot fail");
                    }
                    Type::Vector(_) => {
                        writeln!(
                            output,
                            "\t%v{} =l call $axle_vec_len(l %v{})",
                            result.0, value.0
                        )
                        .expect("writing to a String cannot fail");
                    }
                    _ => {
                        return Err(
                            self.error(instruction.span, "`len` operand is not an array or string")
                        );
                    }
                }
            }
            InstructionKind::Substring {
                result,
                text,
                start,
                length,
            } => {
                let text_type = *value_types.get(text).ok_or_else(|| {
                    self.error(instruction.span, "substring text has no value definition")
                })?;
                if text_type != Type::String {
                    return Err(self.error(instruction.span, "substring text must be a string"));
                }
                self.require_value_type(value_types, *start, Type::Int, instruction.span)?;
                self.require_value_type(value_types, *length, Type::Int, instruction.span)?;
                let (data, text_length) = self.emit_string_parts(*text, output)?;
                writeln!(
                    output,
                    "\t%v{} =l call $axle_string_substring(l {data}, l {text_length}, l %v{}, l %v{})",
                    result.0,
                    start.0,
                    length.0
                )
                .expect("writing to a String cannot fail");
            }
            InstructionKind::IndexOf {
                result,
                text,
                needle,
            } => {
                let text_type = *value_types.get(text).ok_or_else(|| {
                    self.error(instruction.span, "index_of text has no value definition")
                })?;
                if text_type != Type::String {
                    return Err(self.error(instruction.span, "index_of text must be a string"));
                }
                self.require_value_type(value_types, *needle, Type::String, instruction.span)?;
                let (text_data, text_length) = self.emit_string_parts(*text, output)?;
                let (needle_data, needle_length) = self.emit_string_parts(*needle, output)?;
                writeln!(
                    output,
                    "\t%v{} =l call $axle_string_index_of(l {text_data}, l {text_length}, l {needle_data}, l {needle_length})",
                    result.0
                )
                .expect("writing to a String cannot fail");
            }
            InstructionKind::VectorLiteral {
                result,
                vector_id,
                elements,
            } => {
                let vector = *self.vector_layout(*vector_id, instruction.span)?;
                writeln!(
                    output,
                    "\t%v{} =l call $axle_vec_create(l 8, l {})",
                    result.0,
                    elements.len().max(1)
                )
                .expect("writing to a String cannot fail");
                for value in elements {
                    self.require_value_type(value_types, *value, vector.element, instruction.span)?;
                    let slot = self.fresh_scratch();
                    writeln!(output, "\t{slot} =l alloc8 8")
                        .expect("writing to a String cannot fail");
                    self.emit_vector_element_store(
                        &slot,
                        vector.element,
                        *value,
                        instruction.span,
                        output,
                    )?;
                    writeln!(output, "\tcall $axle_vec_push(l %v{}, l {slot})", result.0)
                        .expect("writing to a String cannot fail");
                }
            }
            InstructionKind::Push {
                result,
                vector,
                value,
            } => {
                let vector_type = *value_types
                    .get(vector)
                    .ok_or_else(|| self.error(instruction.span, "push vector has no type"))?;
                let Type::Vector(id) = vector_type else {
                    return Err(self.error(instruction.span, "push base is not a vector"));
                };
                let vector_layout = *self.vector_layout(id, instruction.span)?;
                self.require_value_type(
                    value_types,
                    *value,
                    vector_layout.element,
                    instruction.span,
                )?;
                let slot = self.fresh_scratch();
                writeln!(output, "\t{slot} =l alloc8 8").expect("writing to a String cannot fail");
                self.emit_vector_element_store(
                    &slot,
                    vector_layout.element,
                    *value,
                    instruction.span,
                    output,
                )?;
                writeln!(output, "\tcall $axle_vec_push(l %v{}, l {slot})", vector.0)
                    .expect("writing to a String cannot fail");
                writeln!(output, "\t%v{} =l copy %v{}", result.0, vector.0)
                    .expect("writing to a String cannot fail");
            }
            InstructionKind::Pop { result, vector, ty } => {
                let slot = self.fresh_scratch();
                writeln!(output, "\t{slot} =l call $axle_vec_pop(l %v{})", vector.0)
                    .expect("writing to a String cannot fail");
                writeln!(
                    output,
                    "\t%v{} ={} {} {slot}",
                    result.0,
                    qbe_type(*ty),
                    load_instruction(*ty)
                )
                .expect("writing to a String cannot fail");
            }
            InstructionKind::TaskBuiltin {
                result,
                builtin,
                argument,
                ty,
            } => match builtin {
                TaskBuiltin::Spawn => {
                    writeln!(output, "\tcall $axle_task_spawn(l %v{})", argument.0)
                        .expect("writing to a String cannot fail");
                    writeln!(output, "\t%v{} =l copy %v{}", result.0, argument.0)
                        .expect("writing to a String cannot fail");
                }
                TaskBuiltin::Run => {
                    let result_pointer = self.fresh_scratch();
                    writeln!(
                        output,
                        "\t{result_pointer} =l call $axle_task_run_result(l %v{})",
                        argument.0
                    )
                    .expect("writing to a String cannot fail");
                    match ty {
                        Type::Struct(_) | Type::Array(_) => {
                            let copy = self.emit_value_copy_from_address(
                                &result_pointer,
                                *ty,
                                instruction.span,
                                output,
                            )?;
                            writeln!(output, "\t%v{} =l copy {copy}", result.0)
                                .expect("writing to a String cannot fail");
                        }
                        _ => {
                            writeln!(
                                output,
                                "\t%v{} ={} {} {result_pointer}",
                                result.0,
                                qbe_type(*ty),
                                load_instruction(*ty)
                            )
                            .expect("writing to a String cannot fail");
                        }
                    }
                }
                TaskBuiltin::Sleep => {
                    writeln!(
                        output,
                        "\t%v{} =l call $axle_sleep_task(l %v{})",
                        result.0, argument.0
                    )
                    .expect("writing to a String cannot fail");
                }
            },
            InstructionKind::ServiceBuiltin {
                result,
                builtin,
                arguments,
                handler,
                ty,
            } => {
                let call_name = match builtin {
                    ServiceBuiltin::Log => "$axle_log_builtin",
                    ServiceBuiltin::TimeMonotonic => "$axle_time_monotonic_builtin",
                    ServiceBuiltin::TimeUnix => "$axle_time_unix_builtin",
                    ServiceBuiltin::TimeSleep => "$axle_time_sleep_builtin",
                    ServiceBuiltin::JsonParse => "$axle_json_parse_builtin",
                    ServiceBuiltin::JsonSerialize => "$axle_json_serialize_builtin",
                    ServiceBuiltin::JsonObject => "$axle_json_object_builtin",
                    ServiceBuiltin::JsonArray => "$axle_json_array_builtin",
                    ServiceBuiltin::JsonString => "$axle_json_string_builtin",
                    ServiceBuiltin::JsonNumber => "$axle_json_number_builtin",
                    ServiceBuiltin::JsonBool => "$axle_json_bool_builtin",
                    ServiceBuiltin::JsonObjectSet => "$axle_json_object_set_builtin",
                    ServiceBuiltin::JsonObjectGet => "$axle_json_object_get_builtin",
                    ServiceBuiltin::JsonArrayAppend => "$axle_json_array_append_builtin",
                    ServiceBuiltin::JsonArrayGet => "$axle_json_array_get_builtin",
                    ServiceBuiltin::MapNew => "$axle_map_new_builtin",
                    ServiceBuiltin::MapSet => "$axle_map_set_builtin",
                    ServiceBuiltin::MapGet => "$axle_map_get_builtin",
                    ServiceBuiltin::MapRemove => "$axle_map_remove_builtin",
                    ServiceBuiltin::MapSize => "$axle_map_size_builtin",
                    ServiceBuiltin::SetNew => "$axle_set_new_builtin",
                    ServiceBuiltin::SetAdd => "$axle_set_add_builtin",
                    ServiceBuiltin::SetContains => "$axle_set_contains_builtin",
                    ServiceBuiltin::SetRemove => "$axle_set_remove_builtin",
                    ServiceBuiltin::SetSize => "$axle_set_size_builtin",
                    ServiceBuiltin::HttpRouterNew => "$axle_http_router_create",
                    ServiceBuiltin::HttpRouterAdd => "$axle_http_router_add_named_builtin",
                    ServiceBuiltin::HttpServe => "$axle_http_server_run_builtin",
                    ServiceBuiltin::HttpRequestMethod => "$axle_http_request_method_builtin",
                    ServiceBuiltin::HttpRequestPath => "$axle_http_request_path_builtin",
                    ServiceBuiltin::HttpRequestBody => "$axle_http_request_body_builtin",
                    ServiceBuiltin::HttpRequestHeader => "$axle_http_request_header_builtin",
                    ServiceBuiltin::HttpResponseStatus => "$axle_http_response_status_builtin",
                    ServiceBuiltin::HttpResponseBody => "$axle_http_response_body_builtin",
                    ServiceBuiltin::HttpResponseHeader => "$axle_http_response_header_builtin",
                    ServiceBuiltin::BuilderNew => "$axle_builder_new_builtin",
                    ServiceBuiltin::BuilderAppend => "$axle_builder_append_builtin",
                    ServiceBuiltin::BuilderToString => "$axle_builder_to_string_builtin",
                };
                write!(
                    output,
                    "\t%v{} ={} call ${}(",
                    result.0,
                    qbe_type(*ty),
                    call_name.trim_start_matches('$')
                )
                .expect("writing to a String cannot fail");
                for (index, argument) in arguments.iter().enumerate() {
                    if index != 0 {
                        output.push_str(", ");
                    }
                    let argument_type = *value_types
                        .get(argument)
                        .ok_or_else(|| self.error(instruction.span, "service argument has no type"))?;
                    write!(output, "{} %v{}", qbe_type(argument_type), argument.0)
                        .expect("writing to a String cannot fail");
                }
                if let Some(handler_id) = handler {
                    if !arguments.is_empty() {
                        output.push_str(", ");
                    }
                    write!(output, "l {}", handler_id.0)
                        .expect("writing to a String cannot fail");
                }
                output.push_str(")\n");
            }
            InstructionKind::Await { .. } => {
                return Err(self.error(
                    instruction.span,
                    "`await` codegen requires async state-machine lowering",
                ));
            }
            InstructionKind::StoreIndex { base, index, value } => {
                let base_type = *value_types.get(base).ok_or_else(|| {
                    self.error(instruction.span, "index base has no value definition")
                })?;
                match base_type {
                    Type::Array(id) => {
                        let layout = *self.array_layout(id, instruction.span)?;
                        self.require_value_type(
                            value_types,
                            *value,
                            layout.element,
                            instruction.span,
                        )?;
                        self.require_value_type(value_types, *index, Type::Int, instruction.span)?;
                        writeln!(
                            output,
                            "\tcall $axle_check_bounds(l %v{}, l {})",
                            index.0, layout.length
                        )
                        .expect("writing to a String cannot fail");
                        let address = self.index_address(*base, *index, output);
                        self.emit_store_value(
                            &address,
                            layout.element,
                            *value,
                            instruction.span,
                            output,
                        )?;
                    }
                    Type::Vector(id) => {
                        let layout = *self.vector_layout(id, instruction.span)?;
                        self.require_value_type(
                            value_types,
                            *value,
                            layout.element,
                            instruction.span,
                        )?;
                        self.require_value_type(value_types, *index, Type::Int, instruction.span)?;
                        let address = self.fresh_scratch();
                        writeln!(
                            output,
                            "\t{address} =l call $axle_vec_get(l %v{}, l %v{})",
                            base.0, index.0
                        )
                        .expect("writing to a String cannot fail");
                        self.emit_store_value(
                            &address,
                            layout.element,
                            *value,
                            instruction.span,
                            output,
                        )?;
                    }
                    _ => {
                        return Err(self.error(
                            instruction.span,
                            "index store base is not an array or vector",
                        ));
                    }
                }
            }
            InstructionKind::Print { value } => {
                let ty = *value_types.get(value).ok_or_else(|| {
                    self.error(instruction.span, "print operand has no value definition")
                })?;
                match ty {
                    Type::Int => {
                        writeln!(output, "\tcall $axle_print_int(l %v{})", value.0)
                            .expect("writing to a String cannot fail");
                    }
                    Type::Bool => {
                        writeln!(output, "\tcall $axle_print_bool(w %v{})", value.0)
                            .expect("writing to a String cannot fail");
                    }
                    Type::String => {
                        let (data, length) = self.emit_string_parts(*value, output)?;
                        writeln!(output, "\tcall $axle_print_string(l {data}, l {length})")
                            .expect("writing to a String cannot fail");
                    }
                    Type::Struct(_) | Type::Array(_) | Type::Vector(_) => {
                        self.emit_aggregate_print(instruction.span, *value, ty, output)?;
                        self.emit_raw_text("\n", output);
                    }
                    Type::Task(_) => {
                        return Err(self.error(instruction.span, "cannot print a task value"));
                    }
                    Type::Json
                    | Type::Map
                    | Type::Set
                    | Type::HttpRequest
                    | Type::HttpResponse
                    | Type::HttpRouter
                    | Type::HttpServer
                    | Type::StringBuilder => {
                        return Err(self.error(instruction.span, "cannot print a service value"));
                    }
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_binary(
        &mut self,
        span: Span,
        result: ValueId,
        operator: IrBinaryOperator,
        left: ValueId,
        right: ValueId,
        result_type: Type,
        value_types: &HashMap<ValueId, Type>,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        let left_type = *value_types
            .get(&left)
            .ok_or_else(|| self.error(span, "left operand has no value definition"))?;
        let right_type = *value_types
            .get(&right)
            .ok_or_else(|| self.error(span, "right operand has no value definition"))?;
        if left_type != right_type {
            return Err(self.error(span, "binary operands have different types"));
        }

        if operator == IrBinaryOperator::Add && left_type == Type::String {
            if result_type != Type::String {
                return Err(self.error(span, "string concatenation result must be string"));
            }
            let (left_data, left_length) = self.emit_string_parts(left, output)?;
            let (right_data, right_length) = self.emit_string_parts(right, output)?;
            writeln!(
                output,
                "\t%v{} =l call $axle_string_concat(l {left_data}, l {left_length}, l {right_data}, l {right_length})",
                result.0
            )
            .expect("writing to a String cannot fail");
            return Ok(());
        }

        if matches!(
            operator,
            IrBinaryOperator::Equal | IrBinaryOperator::NotEqual
        ) && left_type == Type::String
        {
            let (left_data, left_length) = self.emit_string_parts(left, output)?;
            let (right_data, right_length) = self.emit_string_parts(right, output)?;
            let equal_result = self.fresh_scratch();
            writeln!(
                output,
                "\t{equal_result} =w call $axle_string_equal(l {left_data}, l {left_length}, l {right_data}, l {right_length})"
            )
            .expect("writing to a String cannot fail");
            if operator == IrBinaryOperator::Equal {
                writeln!(output, "\t%v{} =w copy {equal_result}", result.0)
                    .expect("writing to a String cannot fail");
            } else {
                writeln!(output, "\t%v{} =w ceqw {equal_result}, 0", result.0)
                    .expect("writing to a String cannot fail");
            }
            if result_type != Type::Bool {
                return Err(self.error(span, "string comparison result must be bool"));
            }
            return Ok(());
        }

        if matches!(
            operator,
            IrBinaryOperator::Equal | IrBinaryOperator::NotEqual
        ) && matches!(
            left_type,
            Type::Struct(_) | Type::Array(_) | Type::Vector(_)
        ) {
            if result_type != Type::Bool {
                return Err(self.error(span, "aggregate comparison result must be bool"));
            }
            self.emit_aggregate_equality(
                AggregateEquality {
                    span,
                    result,
                    operator,
                    left,
                    right,
                    ty: left_type,
                },
                output,
            )?;
            return Ok(());
        }

        let (operation, output_type) = match operator {
            IrBinaryOperator::Add if left_type == Type::Int => ("add", Type::Int),
            IrBinaryOperator::Subtract if left_type == Type::Int => ("sub", Type::Int),
            IrBinaryOperator::Multiply if left_type == Type::Int => ("mul", Type::Int),
            IrBinaryOperator::Divide if left_type == Type::Int => ("div", Type::Int),
            IrBinaryOperator::Remainder if left_type == Type::Int => ("rem", Type::Int),
            IrBinaryOperator::Equal => (
                if left_type == Type::Bool {
                    "ceqw"
                } else {
                    "ceql"
                },
                Type::Bool,
            ),
            IrBinaryOperator::NotEqual => (
                if left_type == Type::Bool {
                    "cnew"
                } else {
                    "cnel"
                },
                Type::Bool,
            ),
            IrBinaryOperator::Less if left_type == Type::Int => ("csltl", Type::Bool),
            IrBinaryOperator::LessEqual if left_type == Type::Int => ("cslel", Type::Bool),
            IrBinaryOperator::Greater if left_type == Type::Int => ("csgtl", Type::Bool),
            IrBinaryOperator::GreaterEqual if left_type == Type::Int => ("csgel", Type::Bool),
            _ => return Err(self.error(span, "unsupported binary operation in CFG")),
        };
        if result_type != output_type {
            return Err(self.error(span, "binary result type does not match operator"));
        }
        if matches!(
            operator,
            IrBinaryOperator::Divide | IrBinaryOperator::Remainder
        ) {
            writeln!(output, "\tcall $axle_check_divisor(l %v{})", right.0)
                .expect("writing to a String cannot fail");
        }
        writeln!(
            output,
            "\t%v{} ={} {operation} %v{}, %v{}",
            result.0,
            qbe_type(output_type),
            left.0,
            right.0
        )
        .expect("writing to a String cannot fail");
        Ok(())
    }

    fn emit_aggregate_equality(
        &mut self,
        comparison: AggregateEquality,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        let AggregateEquality {
            span,
            result,
            operator,
            left,
            right,
            ty,
        } = comparison;
        let equal = self.emit_aggregate_equality_value(
            span,
            &format!("%v{}", left.0),
            &format!("%v{}", right.0),
            ty,
            output,
        )?;

        match operator {
            IrBinaryOperator::Equal => {
                writeln!(output, "\t%v{} =w copy {equal}", result.0)
                    .expect("writing to a String cannot fail");
            }
            IrBinaryOperator::NotEqual => {
                writeln!(output, "\t%v{} =w xor {equal}, 1", result.0)
                    .expect("writing to a String cannot fail");
            }
            _ => return Err(self.error(span, "aggregate comparison must be equality")),
        }
        Ok(())
    }

    fn emit_aggregate_equality_value(
        &mut self,
        span: Span,
        left_base: &str,
        right_base: &str,
        ty: Type,
        output: &mut String,
    ) -> Result<String, CodegenError> {
        let mut accumulated = self.fresh_scratch();
        writeln!(output, "\t{accumulated} =w copy 1").expect("writing to a String cannot fail");

        match ty {
            Type::Struct(id) => {
                let fields = self.struct_layout(id, span)?.fields.clone();
                for field in fields {
                    let left_address = self.offset_address(left_base, field.offset, output);
                    let right_address = self.offset_address(right_base, field.offset, output);
                    let equal = self.emit_slot_equality(
                        span,
                        &left_address,
                        &right_address,
                        field.ty,
                        output,
                    )?;
                    let next = self.fresh_scratch();
                    writeln!(output, "\t{next} =w and {accumulated}, {equal}")
                        .expect("writing to a String cannot fail");
                    accumulated = next;
                }
            }
            Type::Array(id) => {
                let array = *self.array_layout(id, span)?;
                for index in 0..array.length {
                    let offset = 8 * index as u64;
                    let left_address = self.offset_address(left_base, offset, output);
                    let right_address = self.offset_address(right_base, offset, output);
                    let equal = self.emit_slot_equality(
                        span,
                        &left_address,
                        &right_address,
                        array.element,
                        output,
                    )?;
                    let next = self.fresh_scratch();
                    writeln!(output, "\t{next} =w and {accumulated}, {equal}")
                        .expect("writing to a String cannot fail");
                    accumulated = next;
                }
            }
            Type::Vector(id) => {
                let element = self.vector_layout(id, span)?.element;
                accumulated = self.emit_vector_equality(
                    span,
                    left_base,
                    right_base,
                    element,
                    output,
                )?;
            }
            _ => {
                return Err(self.error(
                    span,
                    "aggregate comparison requires a struct, array, or vector",
                ));
            }
        }

        Ok(accumulated)
    }

    fn emit_vector_equality(
        &mut self,
        span: Span,
        left_base: &str,
        right_base: &str,
        element: Type,
        output: &mut String,
    ) -> Result<String, CodegenError> {
        let label_id = self.next_label_id;
        self.next_label_id += 1;
        let loop_label = format!("axle_vec_equal_{label_id}_loop");
        let body_label = format!("axle_vec_equal_{label_id}_body");
        let continue_label = format!("axle_vec_equal_{label_id}_continue");
        let equal_label = format!("axle_vec_equal_{label_id}_equal");
        let end_label = format!("axle_vec_equal_{label_id}_end");

        let result_slot = self.fresh_scratch();
        let index_slot = self.fresh_scratch();
        let zero = self.fresh_scratch();
        let left_length = self.fresh_scratch();
        let right_length = self.fresh_scratch();
        let same_length = self.fresh_scratch();
        writeln!(output, "\t{result_slot} =l alloc4 4")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tstorew 0, {result_slot}")
            .expect("writing to a String cannot fail");
        writeln!(output, "\t{index_slot} =l alloc8 8")
            .expect("writing to a String cannot fail");
        writeln!(output, "\t{zero} =l copy 0").expect("writing to a String cannot fail");
        writeln!(output, "\tstorel {zero}, {index_slot}")
            .expect("writing to a String cannot fail");
        writeln!(
            output,
            "\t{left_length} =l call $axle_vec_len(l {left_base})"
        )
        .expect("writing to a String cannot fail");
        writeln!(
            output,
            "\t{right_length} =l call $axle_vec_len(l {right_base})"
        )
        .expect("writing to a String cannot fail");
        writeln!(
            output,
            "\t{same_length} =w ceql {left_length}, {right_length}"
        )
        .expect("writing to a String cannot fail");
        writeln!(
            output,
            "\tjnz {same_length}, @{loop_label}, @{end_label}"
        )
        .expect("writing to a String cannot fail");

        let index = self.fresh_scratch();
        let condition = self.fresh_scratch();
        writeln!(output, "@{loop_label}").expect("writing to a String cannot fail");
        writeln!(output, "\t{index} =l loadl {index_slot}")
            .expect("writing to a String cannot fail");
        writeln!(output, "\t{condition} =w csltl {index}, {left_length}")
            .expect("writing to a String cannot fail");
        writeln!(
            output,
            "\tjnz {condition}, @{body_label}, @{equal_label}"
        )
        .expect("writing to a String cannot fail");

        writeln!(output, "@{body_label}").expect("writing to a String cannot fail");
        let left_slot = self.fresh_scratch();
        let right_slot = self.fresh_scratch();
        writeln!(
            output,
            "\t{left_slot} =l call $axle_vec_get(l {left_base}, l {index})"
        )
        .expect("writing to a String cannot fail");
        writeln!(
            output,
            "\t{right_slot} =l call $axle_vec_get(l {right_base}, l {index})"
        )
        .expect("writing to a String cannot fail");
        let element_equal =
            self.emit_slot_equality(span, &left_slot, &right_slot, element, output)?;
        writeln!(
            output,
            "\tjnz {element_equal}, @{continue_label}, @{end_label}"
        )
        .expect("writing to a String cannot fail");

        writeln!(output, "@{continue_label}").expect("writing to a String cannot fail");
        let next = self.fresh_scratch();
        writeln!(output, "\t{next} =l add {index}, 1")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tstorel {next}, {index_slot}")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tjmp @{loop_label}").expect("writing to a String cannot fail");

        writeln!(output, "@{equal_label}").expect("writing to a String cannot fail");
        writeln!(output, "\tstorew 1, {result_slot}")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tjmp @{end_label}").expect("writing to a String cannot fail");

        writeln!(output, "@{end_label}").expect("writing to a String cannot fail");
        let equal = self.fresh_scratch();
        writeln!(output, "\t{equal} =w loadw {result_slot}")
            .expect("writing to a String cannot fail");
        Ok(equal)
    }

    fn emit_slot_equality(
        &mut self,
        span: Span,
        left_address: &str,
        right_address: &str,
        ty: Type,
        output: &mut String,
    ) -> Result<String, CodegenError> {
        match ty {
            Type::Int => {
                let equal = self.fresh_scratch();
                let left = self.fresh_scratch();
                let right = self.fresh_scratch();
                writeln!(output, "\t{left} =l loadl {left_address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\t{right} =l loadl {right_address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\t{equal} =w ceql {left}, {right}")
                    .expect("writing to a String cannot fail");
                Ok(equal)
            }
            Type::Bool => {
                let equal = self.fresh_scratch();
                let left = self.fresh_scratch();
                let right = self.fresh_scratch();
                writeln!(output, "\t{left} =w loadw {left_address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\t{right} =w loadw {right_address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\t{equal} =w ceqw {left}, {right}")
                    .expect("writing to a String cannot fail");
                Ok(equal)
            }
            Type::String => {
                let equal = self.fresh_scratch();
                let left = self.fresh_scratch();
                let right = self.fresh_scratch();
                writeln!(output, "\t{left} =l loadl {left_address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\t{right} =l loadl {right_address}")
                    .expect("writing to a String cannot fail");
                let (left_data, left_length) = self.emit_string_parts_at(&left, output)?;
                let (right_data, right_length) = self.emit_string_parts_at(&right, output)?;
                writeln!(
                    output,
                    "\t{equal} =w call $axle_string_equal(l {left_data}, l {left_length}, l {right_data}, l {right_length})"
                )
                .expect("writing to a String cannot fail");
                Ok(equal)
            }
            Type::Struct(_) | Type::Array(_) | Type::Vector(_) => {
                let left = self.fresh_scratch();
                let right = self.fresh_scratch();
                writeln!(output, "\t{left} =l loadl {left_address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\t{right} =l loadl {right_address}")
                    .expect("writing to a String cannot fail");
                self.emit_aggregate_equality_value(span, &left, &right, ty, output)
            }
            _ => Err(self.error(
                span,
                "aggregate equality supports int, bool, string, struct, array, and vector values",
            )),
        }
    }

    fn offset_address(&mut self, base: &str, offset: u64, output: &mut String) -> String {
        if offset == 0 {
            return base.to_owned();
        }
        let address = self.fresh_scratch();
        writeln!(output, "\t{address} =l add {base}, {offset}")
            .expect("writing to a String cannot fail");
        address
    }

    fn emit_terminator(
        &mut self,
        function: &CfgFunction,
        block: &BasicBlock,
        value_types: &HashMap<ValueId, Type>,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        match &block.terminator {
            Terminator::Goto(target) => {
                self.require_block(function, *target, block.span)?;
                writeln!(output, "\tjmp @b{}", target.0).expect("writing to a String cannot fail");
            }
            Terminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                self.require_value_type(value_types, *condition, Type::Bool, block.span)?;
                self.require_block(function, *then_block, block.span)?;
                self.require_block(function, *else_block, block.span)?;
                writeln!(
                    output,
                    "\tjnz %v{}, @b{}, @b{}",
                    condition.0, then_block.0, else_block.0
                )
                .expect("writing to a String cannot fail");
            }
            Terminator::Return(value) => {
                self.require_value_type(value_types, *value, function.return_type, block.span)?;
                match function.return_type {
                    Type::Struct(_) | Type::Array(_) => {
                        self.emit_returned_copy(
                            *value,
                            function.return_type,
                            block.span,
                            output,
                        )?;
                    }
                    _ => {
                        writeln!(output, "\tret %v{}", value.0)
                            .expect("writing to a String cannot fail");
                    }
                }
            }
            Terminator::Unreachable => {
                output.push_str("\thlt\n");
            }
        }
        Ok(())
    }

    fn emit_string_constant(&mut self, span: Span) -> Result<String, CodegenError> {
        let contents = self
            .source_text(span)?
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'))
            .ok_or_else(|| self.error(span, "invalid string literal span"))?
            .as_bytes()
            .to_vec();
        let (bytes_name, header_name) = self.intern_bytes(&contents);
        self.data_definitions.push(format!(
            "data {header_name} = align 8 {{ l {bytes_name}, l {} }}\n",
            contents.len()
        ));
        Ok(header_name)
    }

    fn intern_bytes(&mut self, contents: &[u8]) -> (String, String) {
        let id = self.next_string_id;
        self.next_string_id += 1;
        let scope = self
            .module_index
            .map_or_else(String::new, |module| format!("{module}_"));
        let bytes_name = format!("$axle_string_bytes_{scope}{id}");
        let header_name = format!("$axle_string_{scope}{id}");
        let mut byte_definition = format!("data {bytes_name} = align 1 {{\n");
        if contents.is_empty() {
            byte_definition.push_str("\tb 0\n");
        } else {
            let chunks = contents.chunks(16);
            let chunk_count = chunks.len();
            for (chunk_index, chunk) in chunks.enumerate() {
                byte_definition.push('\t');
                for (index, byte) in chunk.iter().enumerate() {
                    if index != 0 {
                        byte_definition.push_str(", ");
                    }
                    write!(byte_definition, "b {byte}").expect("writing to a String cannot fail");
                }
                if chunk_index + 1 < chunk_count {
                    byte_definition.push(',');
                }
                byte_definition.push('\n');
            }
        }
        byte_definition.push_str("}\n");
        self.data_definitions.push(byte_definition);
        (bytes_name, header_name)
    }

    fn emit_string_parts(
        &mut self,
        value: ValueId,
        output: &mut String,
    ) -> Result<(String, String), CodegenError> {
        self.emit_string_parts_at(&format!("%v{}", value.0), output)
    }

    fn emit_string_parts_at(
        &mut self,
        value: &str,
        output: &mut String,
    ) -> Result<(String, String), CodegenError> {
        let data = self.fresh_scratch();
        let length_address = self.fresh_scratch();
        let length = self.fresh_scratch();
        writeln!(output, "\t{data} =l loadl {value}").expect("writing to a String cannot fail");
        writeln!(output, "\t{length_address} =l add {value}, 8")
            .expect("writing to a String cannot fail");
        writeln!(output, "\t{length} =l loadl {length_address}")
            .expect("writing to a String cannot fail");
        Ok((data, length))
    }

    fn emit_raw_text(&mut self, text: &str, output: &mut String) {
        let (bytes_name, _) = self.intern_bytes(text.as_bytes());
        writeln!(
            output,
            "\tcall $axle_print_string_raw(l {bytes_name}, l {})",
            text.len()
        )
        .expect("writing to a String cannot fail");
    }

    fn emit_aggregate_print(
        &mut self,
        span: Span,
        value: ValueId,
        ty: Type,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        self.emit_aggregate_print_at(span, &format!("%v{}", value.0), ty, output)
    }

    fn emit_aggregate_print_at(
        &mut self,
        span: Span,
        base: &str,
        ty: Type,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        match ty {
            Type::Struct(id) => {
                let fields = self.struct_layout(id, span)?.fields.clone();
                self.emit_raw_text("{", output);
                for (index, field) in fields.iter().enumerate() {
                    if index != 0 {
                        self.emit_raw_text(",", output);
                    }
                    self.emit_raw_text(" ", output);
                    let address = self.offset_address(base, field.offset, output);
                    self.emit_slot_print(span, &address, field.ty, output)?;
                }
                if !fields.is_empty() {
                    self.emit_raw_text(" ", output);
                }
                self.emit_raw_text("}", output);
            }
            Type::Array(id) => {
                let array = *self.array_layout(id, span)?;
                self.emit_raw_text("[", output);
                for index in 0..array.length {
                    if index != 0 {
                        self.emit_raw_text(", ", output);
                    }
                    let address = self.offset_address(base, 8 * index as u64, output);
                    self.emit_slot_print(span, &address, array.element, output)?;
                }
                self.emit_raw_text("]", output);
            }
            Type::Vector(id) => {
                let element = self.vector_layout(id, span)?.element;
                self.emit_vector_print_at(span, base, element, output)?;
            }
            _ => {
                return Err(self.error(span, "aggregate print requires a struct, array, or vector"));
            }
        }
        Ok(())
    }

    fn emit_vector_print_at(
        &mut self,
        span: Span,
        base: &str,
        element: Type,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        let label_id = self.next_label_id;
        self.next_label_id += 1;
        let loop_label = format!("axle_vec_print_{label_id}_loop");
        let body_label = format!("axle_vec_print_{label_id}_body");
        let separator_label = format!("axle_vec_print_{label_id}_separator");
        let element_label = format!("axle_vec_print_{label_id}_element");
        let end_label = format!("axle_vec_print_{label_id}_end");

        let length = self.fresh_scratch();
        let index_slot = self.fresh_scratch();
        let zero = self.fresh_scratch();
        writeln!(output, "\t{length} =l call $axle_vec_len(l {base})")
            .expect("writing to a String cannot fail");
        writeln!(output, "\t{zero} =l copy 0").expect("writing to a String cannot fail");
        writeln!(output, "\t{index_slot} =l alloc8 8")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tstorel {zero}, {index_slot}")
            .expect("writing to a String cannot fail");
        self.emit_raw_text("[", output);
        writeln!(output, "\tjmp @{loop_label}").expect("writing to a String cannot fail");

        let index = self.fresh_scratch();
        let condition = self.fresh_scratch();
        writeln!(output, "@{loop_label}").expect("writing to a String cannot fail");
        writeln!(output, "\t{index} =l loadl {index_slot}")
            .expect("writing to a String cannot fail");
        writeln!(output, "\t{condition} =w csltl {index}, {length}")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tjnz {condition}, @{body_label}, @{end_label}")
            .expect("writing to a String cannot fail");

        let has_previous = self.fresh_scratch();
        writeln!(output, "@{body_label}").expect("writing to a String cannot fail");
        writeln!(output, "\t{has_previous} =w csgtl {index}, 0")
            .expect("writing to a String cannot fail");
        writeln!(
            output,
            "\tjnz {has_previous}, @{separator_label}, @{element_label}"
        )
        .expect("writing to a String cannot fail");

        writeln!(output, "@{separator_label}").expect("writing to a String cannot fail");
        self.emit_raw_text(", ", output);
        writeln!(output, "\tjmp @{element_label}").expect("writing to a String cannot fail");

        writeln!(output, "@{element_label}").expect("writing to a String cannot fail");
        let slot = self.fresh_scratch();
        writeln!(
            output,
            "\t{slot} =l call $axle_vec_get(l {base}, l {index})"
        )
        .expect("writing to a String cannot fail");
        self.emit_slot_print(span, &slot, element, output)?;
        let next = self.fresh_scratch();
        writeln!(output, "\t{next} =l add {index}, 1")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tstorel {next}, {index_slot}")
            .expect("writing to a String cannot fail");
        writeln!(output, "\tjmp @{loop_label}").expect("writing to a String cannot fail");

        writeln!(output, "@{end_label}").expect("writing to a String cannot fail");
        self.emit_raw_text("]", output);
        Ok(())
    }

    fn emit_slot_print(
        &mut self,
        span: Span,
        address: &str,
        ty: Type,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        match ty {
            Type::Int => {
                let value = self.fresh_scratch();
                writeln!(output, "\t{value} =l loadl {address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\tcall $axle_print_int_raw(l {value})")
                    .expect("writing to a String cannot fail");
            }
            Type::Bool => {
                let value = self.fresh_scratch();
                writeln!(output, "\t{value} =w loadw {address}")
                    .expect("writing to a String cannot fail");
                writeln!(output, "\tcall $axle_print_bool_raw(w {value})")
                    .expect("writing to a String cannot fail");
            }
            Type::String => {
                let value = self.fresh_scratch();
                writeln!(output, "\t{value} =l loadl {address}")
                    .expect("writing to a String cannot fail");
                self.emit_raw_text("\"", output);
                let (data, length) = self.emit_string_parts_at(&value, output)?;
                writeln!(output, "\tcall $axle_print_string_raw(l {data}, l {length})")
                    .expect("writing to a String cannot fail");
                self.emit_raw_text("\"", output);
            }
            Type::Struct(_) | Type::Array(_) | Type::Vector(_) => {
                let nested = self.fresh_scratch();
                writeln!(output, "\t{nested} =l loadl {address}")
                    .expect("writing to a String cannot fail");
                self.emit_aggregate_print_at(span, &nested, ty, output)?;
            }
            _ => {
                return Err(self.error(span, "cannot print this aggregate element"));
            }
        }
        Ok(())
    }

    fn field_address(&mut self, base: ValueId, offset: u64, output: &mut String) -> String {
        if offset == 0 {
            return format!("%v{}", base.0);
        }
        let address = self.fresh_scratch();
        writeln!(output, "\t{address} =l add %v{}, {offset}", base.0)
            .expect("writing to a String cannot fail");
        address
    }

    fn index_address(&mut self, base: ValueId, index: ValueId, output: &mut String) -> String {
        let offset = self.fresh_scratch();
        writeln!(output, "\t{offset} =l mul %v{}, 8", index.0)
            .expect("writing to a String cannot fail");
        let address = self.fresh_scratch();
        writeln!(output, "\t{address} =l add %v{}, {offset}", base.0)
            .expect("writing to a String cannot fail");
        address
    }

    fn emit_store_at(
        &mut self,
        base: &str,
        offset: u64,
        ty: Type,
        value: ValueId,
        span: Span,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        let address = self.address_with_offset(base, offset, output);
        self.emit_store_value(&address, ty, value, span, output)
    }

    fn emit_store_value(
        &mut self,
        address: &str,
        ty: Type,
        value: ValueId,
        span: Span,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        if matches!(ty, Type::Struct(_) | Type::Array(_)) {
            let copy = self.emit_value_copy(value, ty, span, output)?;
            writeln!(output, "\tstorel {copy}, {address}")
                .expect("writing to a String cannot fail");
        } else {
            writeln!(
                output,
                "\t{} %v{}, {address}",
                store_instruction(ty),
                value.0
            )
            .expect("writing to a String cannot fail");
        }
        Ok(())
    }

    fn emit_vector_element_store(
        &mut self,
        slot: &str,
        element: Type,
        value: ValueId,
        span: Span,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        match element {
            Type::Bool => writeln!(output, "\tstorew %v{}, {slot}", value.0),
            Type::Struct(_) | Type::Array(_) => {
                let copy = self.emit_value_copy(value, element, span, output)?;
                writeln!(output, "\tstorel {copy}, {slot}")
            }
            _ => writeln!(output, "\tstorel %v{}, {slot}", value.0),
        }
        .expect("writing to a String cannot fail");
        Ok(())
    }

    /// Allocates a fresh arena block for `value` and recursively copies any
    /// nested struct or array storage into it. The returned address is the new
    /// copy.
    fn emit_value_copy(
        &mut self,
        value: ValueId,
        ty: Type,
        span: Span,
        output: &mut String,
    ) -> Result<String, CodegenError> {
        self.emit_value_copy_from_address(&format!("%v{}", value.0), ty, span, output)
    }

    fn emit_value_copy_from_address(
        &mut self,
        source: &str,
        ty: Type,
        span: Span,
        output: &mut String,
    ) -> Result<String, CodegenError> {
        let size = self.type_size(ty, span)?;
        let copy = self.fresh_scratch();
        writeln!(output, "\t{copy} =l call $axle_alloc(l {size})")
            .expect("writing to a String cannot fail");
        self.emit_deep_copy(source, &copy, ty, span, output)?;
        Ok(copy)
    }

    fn emit_returned_copy(
        &mut self,
        source: ValueId,
        ty: Type,
        span: Span,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        let result = self.emit_value_copy(source, ty, span, output)?;
        writeln!(output, "\tret {result}").expect("writing to a String cannot fail");
        Ok(())
    }

    fn type_size(&self, ty: Type, span: Span) -> Result<u64, CodegenError> {
        match ty {
            Type::Struct(id) => Ok(self.struct_layout(id, span)?.size),
            Type::Array(id) => Ok(self.array_layout(id, span)?.size),
            _ => Ok(8),
        }
    }

    fn emit_deep_copy(
        &mut self,
        source: &str,
        destination: &str,
        ty: Type,
        span: Span,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        match ty {
            Type::Struct(id) => {
                let fields = self.struct_layout(id, span)?.fields.clone();
                for field in fields {
                    self.emit_slot_copy(
                        source,
                        field.offset,
                        destination,
                        field.offset,
                        field.ty,
                        span,
                        output,
                    )?;
                }
            }
            Type::Array(id) => {
                let layout = *self.array_layout(id, span)?;
                for index in 0..layout.length {
                    let offset = 8 * index as u64;
                    self.emit_slot_copy(
                        source,
                        offset,
                        destination,
                        offset,
                        layout.element,
                        span,
                        output,
                    )?;
                }
            }
            _ => {
                let value = self.fresh_scratch();
                writeln!(
                    output,
                    "\t{value} ={} {} {source}",
                    qbe_type(ty),
                    load_instruction(ty)
                )
                .expect("writing to a String cannot fail");
                writeln!(output, "\t{} {value}, {destination}", store_instruction(ty))
                    .expect("writing to a String cannot fail");
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_slot_copy(
        &mut self,
        source: &str,
        source_offset: u64,
        destination: &str,
        destination_offset: u64,
        ty: Type,
        span: Span,
        output: &mut String,
    ) -> Result<(), CodegenError> {
        let source_address = self.address_with_offset(source, source_offset, output);
        let destination_address =
            self.address_with_offset(destination, destination_offset, output);
        if matches!(ty, Type::Struct(_) | Type::Array(_)) {
            let pointer = self.fresh_scratch();
            writeln!(output, "\t{pointer} =l loadl {source_address}")
                .expect("writing to a String cannot fail");
            let size = self.type_size(ty, span)?;
            let copy = self.fresh_scratch();
            writeln!(output, "\t{copy} =l call $axle_alloc(l {size})")
                .expect("writing to a String cannot fail");
            self.emit_deep_copy(&pointer, &copy, ty, span, output)?;
            writeln!(output, "\tstorel {copy}, {destination_address}")
                .expect("writing to a String cannot fail");
        } else {
            let value = self.fresh_scratch();
            writeln!(
                output,
                "\t{value} ={} {} {source_address}",
                qbe_type(ty),
                load_instruction(ty)
            )
            .expect("writing to a String cannot fail");
            writeln!(
                output,
                "\t{} {value}, {destination_address}",
                store_instruction(ty)
            )
            .expect("writing to a String cannot fail");
        }
        Ok(())
    }

    fn address_with_offset(&mut self, base: &str, offset: u64, output: &mut String) -> String {
        if offset == 0 {
            return base.to_owned();
        }
        let address = self.fresh_scratch();
        writeln!(output, "\t{address} =l add {base}, {offset}")
            .expect("writing to a String cannot fail");
        address
    }

    fn struct_layout(&self, id: StructId, span: Span) -> Result<&CfgStruct, CodegenError> {
        self.program
            .structs
            .get(id.0)
            .filter(|layout| layout.id == id)
            .ok_or_else(|| self.error(span, "struct has no layout"))
    }

    fn array_layout(&self, id: ArrayId, span: Span) -> Result<&axle_cfg::CfgArray, CodegenError> {
        self.program
            .arrays
            .get(id.0)
            .filter(|layout| layout.id == id)
            .ok_or_else(|| self.error(span, "array has no layout"))
    }

    fn vector_layout(&self, id: VectorId, span: Span) -> Result<&CfgVector, CodegenError> {
        self.program
            .vectors
            .get(id.0)
            .filter(|layout| layout.id == id)
            .ok_or_else(|| self.error(span, "vector has no layout"))
    }

    fn fresh_scratch(&mut self) -> String {
        let id = self.next_scratch_id;
        self.next_scratch_id += 1;
        format!("%cg{id}")
    }

    fn function(&self, id: FunctionId, span: Span) -> Result<&CfgFunction, CodegenError> {
        self.program
            .functions
            .get(id.0)
            .filter(|function| function.id == id)
            .ok_or_else(|| self.error(span, "call refers to a missing function"))
    }

    fn local_type(
        &self,
        locals: &HashMap<LocalId, Type>,
        id: LocalId,
        span: Span,
    ) -> Result<Type, CodegenError> {
        locals
            .get(&id)
            .copied()
            .ok_or_else(|| self.error(span, "instruction refers to a missing local slot"))
    }

    fn require_value_type(
        &self,
        value_types: &HashMap<ValueId, Type>,
        value: ValueId,
        expected: Type,
        span: Span,
    ) -> Result<(), CodegenError> {
        match value_types.get(&value) {
            Some(actual) if *actual == expected => Ok(()),
            Some(_) => Err(self.error(span, "value type does not match its use")),
            None => Err(self.error(span, "instruction refers to an undefined value")),
        }
    }

    fn require_block(
        &self,
        function: &CfgFunction,
        id: BlockId,
        span: Span,
    ) -> Result<(), CodegenError> {
        if function
            .blocks
            .get(id.0)
            .is_some_and(|block| block.id == id)
        {
            Ok(())
        } else {
            Err(self.error(span, "control flow refers to a missing block"))
        }
    }

    fn source_text(&self, span: Span) -> Result<&str, CodegenError> {
        let end = span
            .offset
            .checked_add(span.length)
            .ok_or_else(|| self.error(span, "source span is outside the input"))?;
        self.source
            .get(span.offset..end)
            .ok_or_else(|| self.error(span, "source span is outside the input"))
    }

    fn error(&self, span: Span, message: impl Into<String>) -> CodegenError {
        CodegenError {
            span,
            message: message.into(),
        }
    }
}

fn collect_value_types(function: &CfgFunction) -> Result<HashMap<ValueId, Type>, CodegenError> {
    let mut value_types = HashMap::new();
    for block in &function.blocks {
        for instruction in &block.instructions {
            let definition = match &instruction.kind {
                InstructionKind::Constant { result, ty, .. }
                | InstructionKind::LoadLocal { result, ty, .. }
                | InstructionKind::Call { result, ty, .. }
                | InstructionKind::Unary { result, ty, .. }
                | InstructionKind::Binary { result, ty, .. }
                | InstructionKind::Phi { result, ty, .. } => Some((*result, *ty)),
                InstructionKind::StructLiteral {
                    result, struct_id, ..
                } => Some((*result, Type::Struct(*struct_id))),
                InstructionKind::ArrayLiteral {
                    result, array_id, ..
                } => Some((*result, Type::Array(*array_id))),
                InstructionKind::LoadField { result, ty, .. }
                | InstructionKind::LoadIndex { result, ty, .. } => Some((*result, *ty)),
                InstructionKind::Length { result, .. } => Some((*result, Type::Int)),
                InstructionKind::Substring { result, .. } => Some((*result, Type::String)),
                InstructionKind::IndexOf { result, .. } => Some((*result, Type::Int)),
                InstructionKind::VectorLiteral {
                    result, vector_id, ..
                } => Some((*result, Type::Vector(*vector_id))),
                InstructionKind::Push { result, vector, .. } => {
                    value_types.get(vector).copied().map(|ty| (*result, ty))
                }
                InstructionKind::Pop { result, ty, .. }
                | InstructionKind::TaskBuiltin { result, ty, .. }
                | InstructionKind::Await { result, ty, .. }
                | InstructionKind::ServiceBuiltin { result, ty, .. } => Some((*result, *ty)),
                InstructionKind::StoreLocal { .. }
                | InstructionKind::StoreField { .. }
                | InstructionKind::StoreIndex { .. }
                | InstructionKind::Print { .. } => None,
            };
            if let Some((result, ty)) = definition
                && value_types.insert(result, ty).is_some()
            {
                return Err(CodegenError {
                    span: instruction.span,
                    message: "temporary value is defined more than once".to_owned(),
                });
            }
        }
    }
    Ok(value_types)
}

fn collect_negated_min_literals(function: &CfgFunction, source: &str) -> HashSet<ValueId> {
    let integer_constants: HashMap<ValueId, Span> = function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match &instruction.kind {
            InstructionKind::Constant {
                result,
                value: Constant::IntegerLiteral(span),
                ..
            } => Some((*result, *span)),
            _ => None,
        })
        .collect();
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match &instruction.kind {
            InstructionKind::Unary {
                operator: IrUnaryOperator::Negate,
                operand,
                ..
            } => integer_constants.get(operand).and_then(|span| {
                let end = span.offset.checked_add(span.length)?;
                let text = source.get(span.offset..end)?;
                (text.parse::<u64>().ok() == Some(1_u64 << 63)).then_some(*operand)
            }),
            _ => None,
        })
        .collect()
}

fn align_eight(offset: u64) -> u64 {
    (offset + 7) & !7
}

fn reachable_blocks(function: &CfgFunction, entry: BlockId) -> Vec<BlockId> {
    let mut reachable = vec![entry];
    let mut index = 0;
    while index < reachable.len() {
        let block_id = reachable[index];
        index += 1;
        if let Some(block) = function.blocks.get(block_id.0) {
            let successors: Vec<BlockId> = match &block.terminator {
                Terminator::Goto(target) => vec![*target],
                Terminator::Branch {
                    then_block,
                    else_block,
                    ..
                } => vec![*then_block, *else_block],
                Terminator::Return(_) | Terminator::Unreachable => Vec::new(),
            };
            for successor in successors {
                if !reachable.contains(&successor) {
                    reachable.push(successor);
                }
            }
        }
    }
    reachable
}

fn instruction_result(kind: &InstructionKind) -> Option<ValueId> {
    match kind {
        InstructionKind::Constant { result, .. }
        | InstructionKind::LoadLocal { result, .. }
        | InstructionKind::Call { result, .. }
        | InstructionKind::Unary { result, .. }
        | InstructionKind::Binary { result, .. }
        | InstructionKind::Phi { result, .. }
        | InstructionKind::StructLiteral { result, .. }
        | InstructionKind::ArrayLiteral { result, .. }
        | InstructionKind::LoadField { result, .. }
        | InstructionKind::LoadIndex { result, .. }
        | InstructionKind::Length { result, .. }
        | InstructionKind::Substring { result, .. }
        | InstructionKind::IndexOf { result, .. }
        | InstructionKind::VectorLiteral { result, .. }
        | InstructionKind::Push { result, .. }
        | InstructionKind::Pop { result, .. }
        | InstructionKind::TaskBuiltin { result, .. }
        | InstructionKind::Await { result, .. }
        | InstructionKind::ServiceBuiltin { result, .. } => Some(*result),
        InstructionKind::StoreLocal { .. }
        | InstructionKind::StoreField { .. }
        | InstructionKind::StoreIndex { .. }
        | InstructionKind::Print { .. } => None,
    }
}

fn qbe_type(ty: Type) -> &'static str {
    match ty {
        Type::Int | Type::String | Type::Struct(_) | Type::Array(_) | Type::Vector(_) | Type::Task(_)
        | Type::Json | Type::Map | Type::Set
        | Type::HttpRequest | Type::HttpResponse
        | Type::HttpRouter | Type::HttpServer | Type::StringBuilder => "l",
        Type::Bool => "w",
    }
}

fn load_instruction(ty: Type) -> &'static str {
    match ty {
        Type::Int | Type::String | Type::Struct(_) | Type::Array(_) | Type::Vector(_) | Type::Task(_)
        | Type::Json | Type::Map | Type::Set
        | Type::HttpRequest | Type::HttpResponse
        | Type::HttpRouter | Type::HttpServer | Type::StringBuilder => "loadl",
        Type::Bool => "loadw",
    }
}

fn store_instruction(ty: Type) -> &'static str {
    match ty {
        Type::Int | Type::String | Type::Struct(_) | Type::Array(_) | Type::Vector(_) | Type::Task(_)
        | Type::Json | Type::Map | Type::Set
        | Type::HttpRequest | Type::HttpResponse
        | Type::HttpRouter | Type::HttpServer | Type::StringBuilder => "storel",
        Type::Bool => "storew",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axle_cfg::lower as lower_cfg;
    use axle_ir::lower as lower_ir;
    use axle_parser::parse;
    use axle_types::check;

    fn emit_source(source: &str) -> Result<String, CodegenError> {
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        let cfg = lower_cfg(&ir).expect("typed IR should lower to CFG");
        emit_qbe(&cfg, source)
    }

    fn emit_c_source(source: &str) -> Result<String, CodegenError> {
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        let cfg = lower_cfg(&ir).expect("typed IR should lower to CFG");
        emit_c(&cfg, source)
    }

    #[test]
    fn emits_async_poll_and_state_functions() {
        let output = emit_source(
            "async fn work() -> int { let value = await sleep(1); return value; }\
             fn main() -> int { let task = work(); let value = run(task); return value; }",
        )
        .expect("async source should emit QBE");
        assert!(output.contains("$axle_fn0_poll"));
        assert!(output.contains("$axle_fn0_state"));
        assert!(output.contains("$axle_task_create"));
        assert!(output.contains("$axle_task_result_storage"));
    }

    #[test]
    fn emits_named_http_handler_and_service_calls() {
        let output = emit_source(
            "fn hello(request: HttpRequest, response: HttpResponse) -> int {
                http_response_status(response, 200);
                return 0;
             }
             fn main() -> int {
                let router = http_router_new();
                http_router_add(router, \"GET\", \"/\", hello);
                let json = json_object();
                log(3, json_serialize(json));
                return http_serve(router, \"127.0.0.1\", 8080);
             }",
        )
        .expect("service source should emit QBE");
        assert!(output.contains("$axle_http_handler_0"));
        assert!(output.contains("$axle_http_router_add_named_builtin"));
        assert!(output.contains("$axle_http_server_run_builtin"));
        assert!(output.contains("$axle_json_object_builtin"));
    }

    #[test]
    fn emits_c_debug_line_directives_for_axle_source() {
        let source =
            "fn main() -> int {\n    let value = 2;\n    print(value);\n    return 0;\n}\n";
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        let cfg = lower_cfg(&ir).expect("typed IR should lower to CFG");
        let output = emit_c_with_source_path(&cfg, source, "/tmp/example.axl")
            .expect("source should emit with debug locations");

        assert!(output.contains("#line 2 \"/tmp/example.axl\""));
        assert!(output.contains("#line 3 \"/tmp/example.axl\""));
        assert!(output.contains("#line 4 \"/tmp/example.axl\""));
        assert!(output.contains("int64_t value;"));
    }

    #[test]
    fn emits_c_prints_for_int_bool_and_string_values() {
        let source = "fn main() -> int { print(7); print(true); print(\"Axle\"); return 0; }";
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        let cfg = lower_cfg(&ir).expect("source should lower to CFG");
        let output = emit_c(&cfg, source).expect("source should emit through the C backend");

        assert!(output.contains("printf(\"%lld\\n\""));
        assert!(output.contains("\"true\" : \"false\""));
        assert!(output.contains("printf(\"%s\\n\", v"));
    }

    #[test]
    fn emits_c_phi_assignments_on_predecessor_edges() {
        let output = emit_c_source(
            "fn either(a: bool, b: bool) -> bool { return a || b; }\
             fn main() -> int { print(either(true, false)); return 0; }",
        )
        .expect("short-circuit code should emit through the C backend");

        assert!(output.contains("    int32_t v3;\n"), "{output}");
        assert!(output.contains("    v3 = v1;\n"), "{output}");
        assert!(output.contains("    v3 = v2;\n"), "{output}");
    }

    #[test]
    fn emits_c_string_operations_and_needed_helpers() {
        let output = emit_c_source(
            "fn main() -> int {\n\
                 let a = \"Axle\";\n\
                 let b = \"Lang\";\n\
                 print(a + b);\n\
                 print(len(a));\n\
                 print(a == b);\n\
                 print(a != b);\n\
                 print(a[0]);\n\
                 print(substring(a, 1, 2));\n\
                 print(index_of(a, \"x\"));\n\
                 return 0;\n\
             }",
        )
        .expect("string operations should emit through the C backend");

        assert!(output.contains("axle_c_string_concat(v"), "{output}");
        assert!(output.contains("axle_c_string_length(v"), "{output}");
        assert!(output.contains("axle_c_string_equal(v"), "{output}");
        assert!(output.contains("axle_c_string_index(v"), "{output}");
        assert!(output.contains("axle_c_substring(v"), "{output}");
        assert!(output.contains("axle_c_index_of(v"), "{output}");
        assert!(output.contains("axle_c_check_bounds(index, length)"), "{output}");

        let scalar = emit_c_source("fn main() -> int { print(1 == 1); return 0; }")
            .expect("scalar comparison should emit through the C backend");
        assert!(!scalar.contains("axle_c_"), "{scalar}");
    }

    #[test]
    fn emits_integer_functions_and_native_main_wrapper() {
        let output = emit_source(
            "fn double(value: int) -> int { return value * 2; }\
             fn main() -> int { print(double(21)); return 0; }",
        )
        .expect("source should emit QBE");

        assert!(output.contains("function l $axle_fn0(l %p0)"));
        assert!(output.contains("%v"));
        assert!(output.contains("mul %v"));
        assert!(output.contains("call $axle_print_int(l %v"));
        assert!(output.contains("export function w $main()"));
        assert!(output.contains("call $axle_fn1()"));
        assert!(output.contains("call $axle_arena_create()"));
        assert!(output.contains("call $axle_arena_enter(l %axle_arena)"));
        assert!(output.contains("call $axle_arena_destroy(l %axle_arena)"));
    }

    #[test]
    fn emits_short_circuit_control_flow_and_phi_values() {
        let output = emit_source(
            "fn ready() -> bool { return true; }\
             fn main() -> int { if (ready() && !false || false) { return 1; } else { return 0; } }",
        )
        .expect("source should emit QBE");

        assert!(output.contains("jnz %v"));
        assert!(output.contains("phi "));
        assert!(output.contains("ceqw "));
        assert!(output.contains("hlt"));
    }

    #[test]
    fn emits_qbe_arithmetic_and_integer_comparison_mnemonics() {
        let output = emit_source(
            "fn main() -> int { if (1 < 2 && 2 != 3) { print(1 + 2 * 3); } return 0; }",
        )
        .expect("source should emit QBE");

        assert!(output.contains("=w csltl "));
        assert!(output.contains("=w cnel "));
        assert!(output.contains("=l add "));
        assert!(output.contains("=l mul "));
    }

    #[test]
    fn emits_length_aware_utf8_strings_and_string_equality() {
        let output = emit_source(
            "fn main() -> int { let text = \"λAxle\"; print(text); print(text != \"different\"); if (text == \"λAxle\") { return 1; } else { return 0; } }",
        )
        .expect("source should emit QBE");

        assert!(output.contains("b 206, b 187, b 65, b 120, b 108, b 101"));
        assert!(output.contains("l 6"));
        assert!(output.contains("call $axle_print_string(l "));
        assert!(output.contains("call $axle_string_equal(l "));
        assert!(output.contains("=w ceqw "));
    }

    #[test]
    fn handles_signed_minimum_and_rejects_out_of_range_integer_literals() {
        let output = emit_source("fn main() -> int { return -9223372036854775808; }")
            .expect("minimum signed integer should emit");
        assert!(output.contains("copy -9223372036854775808"));

        let error = emit_source("fn main() -> int { return 9223372036854775808; }")
            .expect_err("positive value is outside signed 64-bit range");
        assert!(error.message.contains("outside the signed 64-bit range"));
    }

    #[test]
    fn requires_a_c_compatible_main_signature() {
        let error = emit_source("fn main(value: int) -> int { return value; }")
            .expect_err("main is not compatible with the native entry point");
        assert!(error.message.contains("fn main() -> int"));
    }

    #[test]
    fn emits_folded_constants_after_optimization() {
        let source = "fn main() -> int { return 1 + 2 * 3; }";
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        let cfg = lower_cfg(&ir).expect("typed IR should lower to CFG");
        let optimized = axle_opt::optimize(&cfg, source).expect("CFG should optimize");
        let output = emit_qbe(&optimized.program, source).expect("optimized CFG should emit QBE");

        assert!(output.contains("copy 7"));
        assert!(!output.contains(" =l add "));
        assert!(!output.contains(" =l mul "));
    }

    #[test]
    fn emits_propagated_local_constants_after_optimization() {
        let source = "fn main() -> int { let a = 2; let b = a * 3; return b; }";
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        let cfg = lower_cfg(&ir).expect("typed IR should lower to CFG");
        let optimized = axle_opt::optimize(&cfg, source).expect("CFG should optimize");
        let output = emit_qbe(&optimized.program, source).expect("optimized CFG should emit QBE");

        assert!(output.contains("copy 6"));
        assert!(!output.contains("loadl %slot"));
        assert!(!output.contains("storel"));
    }

    #[test]
    fn emits_struct_storage_field_access_and_copies() {
        let output = emit_source(
            "struct Point { x: int, y: int }
             fn main() -> int {
                 let p = Point { x: 1, y: 2 };
                 p.x = p.x + 1;
                 let q = p;
                 print(q.y);
                 return p.x;
             }",
        )
        .expect("struct source should emit QBE");

        assert!(output.contains("%slot0 =l call $axle_alloc(l 16)"));
        assert!(output.contains("%slot1 =l call $axle_alloc(l 16)"));
        assert!(output.contains("%struct"));
        assert!(output.contains("storel"));
        assert!(output.contains("loadl"));
        assert!(output.contains("call $axle_print_int(l %v"));
    }

    #[test]
    fn emits_nested_structs_and_aggregate_array_elements() {
        let output = emit_source(
            "struct Inner { value: int }
             struct Outer { inner: Inner, values: [int; 2] }
             fn main() -> int {
                 let inner = Inner { value: 7 };
                 let outer = Outer { inner: inner, values: [1, 2] };
                 let points = [inner, inner];
                 return outer.inner.value + points[1].value;
             }",
        )
        .expect("nested aggregate source should emit QBE");

        assert!(output.contains("%struct"));
        assert!(output.contains("%array"));
        assert!(output.contains("loadl"));
        assert!(output.contains("storel"));
    }

    #[test]
    fn emits_deep_copies_for_nested_aggregate_stores() {
        let output = emit_source(
            "struct Inner { value: int }
             struct Outer { inner: Inner }
             fn main() -> int {
                 let inner = Inner { value: 7 };
                 let outer = Outer { inner: inner };
                 inner.value = 9;
                 return outer.inner.value;
             }",
        )
        .expect("nested aggregate copies should emit QBE");

        let allocations = output.matches("call $axle_alloc").count();
        assert!(
            allocations >= 5,
            "expected copies of the inner record, got {allocations} allocations"
        );
        assert!(output.contains("loadl"));
        assert!(output.contains("storel"));
    }

    #[test]
    fn emits_nested_lvalue_assignment_loads_and_stores() {
        let output = emit_source(
            "struct Inner { value: int }
             struct Outer { inner: Inner, cells: [Inner; 2] }
             fn main() -> int {
                 let outer = Outer {
                     inner: Inner { value: 1 },
                     cells: [Inner { value: 2 }, Inner { value: 3 }]
                 };
                 outer.cells[1].value = 5;
                 return outer.cells[1].value;
             }",
        )
        .expect("nested lvalue assignments should emit QBE");

        assert!(output.contains("call $axle_check_bounds"));
        assert!(output.contains("=l loadl"));
        assert!(output.contains("storel"));
    }

    #[test]
    fn emits_array_storage_literals_and_index_access() {
        let output = emit_source(
            "fn main() -> int {
                 let xs: [int; 3] = [1, 2, 3];
                 xs[1] = xs[0] + xs[2];
                 let copy = xs;
                 return copy[1];
             }",
        )
        .expect("array source should emit QBE");

        assert!(output.contains("%slot0 =l call $axle_alloc(l 24)"));
        assert!(output.contains("%slot1 =l call $axle_alloc(l 24)"));
        assert!(output.contains("%array"));
        assert!(output.contains("mul %v"));
        assert!(output.contains("add %v"));
        assert!(output.contains("storel"));
        assert!(output.contains("loadl"));
    }

    #[test]
    fn emits_length_and_string_index_access() {
        let output = emit_source(
            "fn main() -> int {
                 let text = \"Axle\";
                 print(len(text));
                 print(len([1, 2]));
                 return text[1];
             }",
        )
        .expect("string operations should emit QBE");

        assert!(output.contains("call $axle_print_int(l %v"));
        assert!(output.contains("=l loadub"));
        assert!(output.contains("=l copy 2"));
    }

    #[test]
    fn emits_struct_and_array_equality() {
        let output = emit_source(
            "struct Point { x: int, label: string }
             fn main() -> int {
                 let a = Point { x: 1, label: \"a\" };
                 let b = Point { x: 1, label: \"a\" };
                 print(a == b);
                 let left = [1, 2];
                 let right = [1, 2];
                 print(left != right);
                 return 0;
             }",
        )
        .expect("aggregate equality should emit QBE");

        assert!(output.contains("=w ceql"));
        assert!(output.contains("call $axle_string_equal"));
        assert!(output.contains("=w and"));
        assert!(output.contains("=w xor"));
    }

    #[test]
    fn emits_vector_and_nested_equality_loops() {
        let output = emit_source(
            "struct Inner { value: int, flags: [bool; 2] }
             struct Outer { inner: Inner, label: string }
             fn main() -> int {
                 let a = Outer {
                     inner: Inner { value: 1, flags: [true, false] },
                     label: \"x\"
                 };
                 let b = Outer {
                     inner: Inner { value: 1, flags: [true, false] },
                     label: \"x\"
                 };
                 print(a == b);
                 let left = vec(1, 2);
                 let right = vec(1, 2);
                 print(left != right);
                 return 0;
             }",
        )
        .expect("vector and nested equality should emit QBE");

        assert!(output.contains("call $axle_vec_len"));
        assert!(output.contains("call $axle_vec_get"));
        assert!(output.contains("@axle_vec_equal_0_loop"));
        assert!(output.contains("=w ceql"));
        assert!(output.contains("call $axle_string_equal"));
    }

    #[test]
    fn emits_string_builder_calls() {
        let output = emit_source(
            "fn main() -> int {
                 let builder = builder_new();
                 builder_append(builder, \"Axle\");
                 print(builder_to_string(builder));
                 return 0;
             }",
        )
        .expect("string builder should emit QBE");

        assert!(output.contains("call $axle_builder_new_builtin"));
        assert!(output.contains("call $axle_builder_append_builtin"));
        assert!(output.contains("call $axle_builder_to_string_builtin"));
    }

    #[test]
    fn emits_string_index_of_call() {
        let output = emit_source(
            "fn main() -> int {
                 print(index_of(\"banana\", \"na\"));
                 return 0;
             }",
        )
        .expect("index_of should emit QBE");

        assert!(output.contains("call $axle_string_index_of"));
    }

    #[test]
    fn emits_struct_and_array_printing() {
        let output = emit_source(
            "struct Inner { value: int, label: string }
             struct Outer { inner: Inner, flags: [bool; 2] }
             fn main() -> int {
                 let inner = Inner { value: 7, label: \"axle\" };
                 let outer = Outer { inner: inner, flags: [true, false] };
                 print(outer);
                 print([1, 2, 3]);
                 return 0;
             }",
        )
        .expect("aggregate printing should emit QBE");

        assert!(output.contains("call $axle_print_int_raw"));
        assert!(output.contains("call $axle_print_bool_raw"));
        assert!(output.contains("call $axle_print_string_raw"));
    }

    #[test]
    fn emits_vector_printing_loops() {
        let output = emit_source(
            "fn main() -> int {
                 let numbers = vec(1, 2);
                 print(numbers);
                 return 0;
             }",
        )
        .expect("vector printing should emit QBE");

        assert!(output.contains("call $axle_vec_len"));
        assert!(output.contains("call $axle_vec_get"));
        assert!(output.contains("@axle_vec_print_0_loop"));
        assert!(output.contains("=w csltl"));
    }
}
