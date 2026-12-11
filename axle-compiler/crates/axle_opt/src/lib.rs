//! Backend-independent CFG optimizations.
//!
//! The first pass is deliberately small: it folds integer and boolean
//! constants and removes basic blocks that can no longer be reached. Because
//! Axle's CFG keeps locals in memory slots, folding only needs to reason about
//! temporary values (`ValueId`), which are defined exactly once. That keeps
//! the pass free of dataflow frameworks and easy to test.
//!
//! What the pass does today:
//!
//! * folds `Unary` and `Binary` instructions whose operands are known
//!   constants (arithmetic and comparisons),
//! * folds `Phi` instructions whose incoming values are all the same constant,
//! * turns a `Branch` with a constant condition into a `Goto`,
//! * removes unreachable basic blocks, renumbering the survivors so codegen
//!   still sees contiguous block IDs with the entry at block zero,
//! * prunes `Phi` inputs that came from removed blocks and replaces a phi that
//!   collapses to one input with a rename of its result.
//!
//! Dead-store elimination, local constant propagation, and branch-specific
//! cleanup are intentionally left for later passes.

use axle_cfg::{
    BasicBlock, BlockId, CfgFunction, CfgProgram, Constant, Instruction, InstructionKind,
    Terminator, ValueId,
};
use axle_ir::IrBinaryOperator;
use axle_parser::Span;
use axle_types::Type;
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OptimizeStats {
    /// Number of `Unary`/`Binary`/`Phi` instructions replaced by a constant.
    pub folded_constants: usize,
    /// Number of `Branch` terminators replaced by a `Goto`.
    pub folded_branches: usize,
    /// Number of basic blocks removed because they were unreachable.
    pub removed_blocks: usize,
    /// Number of `Phi` instructions replaced by a value rename.
    pub removed_phis: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizedProgram {
    pub program: CfgProgram,
    pub stats: OptimizeStats,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizeError {
    pub span: Span,
    pub message: &'static str,
}

impl fmt::Display for OptimizeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} at byte {}", self.message, self.span.offset)
    }
}

impl std::error::Error for OptimizeError {}

pub fn optimize(program: &CfgProgram, source: &str) -> Result<OptimizedProgram, OptimizeError> {
    let mut stats = OptimizeStats::default();
    let functions = program
        .functions
        .iter()
        .map(|function| optimize_function(function, source, &mut stats))
        .collect::<Result<_, _>>()?;

    Ok(OptimizedProgram {
        program: CfgProgram {
            functions,
            span: program.span,
        },
        stats,
    })
}

fn optimize_function(
    function: &CfgFunction,
    source: &str,
    stats: &mut OptimizeStats,
) -> Result<CfgFunction, OptimizeError> {
    let mut blocks = function.blocks.clone();
    let mut constants: HashMap<ValueId, Constant> = HashMap::new();

    // Gather every literal first so folding does not depend on the order in
    // which basic blocks happen to be stored.
    for block in &blocks {
        for instruction in &block.instructions {
            if let InstructionKind::Constant { result, value, .. } = &instruction.kind {
                constants.insert(*result, *value);
            }
        }
    }

    for block in &mut blocks {
        for instruction in &mut block.instructions {
            fold_instruction(instruction, source, &mut constants, stats);
        }
    }

    for block in &mut blocks {
        fold_branch(block, source, &constants, stats)?;
    }

    let reachable = reachable_blocks(function.entry, &blocks)?;
    let removed = reachable.iter().filter(|reachable| !**reachable).count();
    if removed == 0 {
        return Ok(CfgFunction {
            blocks,
            ..function.clone()
        });
    }

    stats.removed_blocks += removed;
    let (blocks, entry) = remove_unreachable_blocks(
        &reachable,
        blocks,
        function.entry,
        source,
        &mut constants,
        stats,
    )?;

    Ok(CfgFunction {
        id: function.id,
        name: function.name,
        parameters: function.parameters.clone(),
        locals: function.locals.clone(),
        return_type: function.return_type,
        entry,
        blocks,
        span: function.span,
    })
}

fn fold_instruction(
    instruction: &mut Instruction,
    source: &str,
    constants: &mut HashMap<ValueId, Constant>,
    stats: &mut OptimizeStats,
) {
    match instruction.kind.clone() {
        InstructionKind::Unary {
            result,
            operator,
            operand,
            ty,
        } => {
            if let Some(value) = fold_unary(operator, operand, ty, constants, source) {
                constants.insert(result, value);
                instruction.kind = InstructionKind::Constant { result, ty, value };
                stats.folded_constants += 1;
            }
        }
        InstructionKind::Binary {
            result,
            operator,
            left,
            right,
            ty,
        } => {
            if let Some(value) = fold_binary(operator, left, right, ty, constants, source) {
                constants.insert(result, value);
                instruction.kind = InstructionKind::Constant { result, ty, value };
                stats.folded_constants += 1;
            }
        }
        InstructionKind::Phi {
            result,
            ty,
            incoming,
        } => {
            if let Some(value) = fold_phi(&incoming, constants, source) {
                constants.insert(result, value);
                instruction.kind = InstructionKind::Constant { result, ty, value };
                stats.folded_constants += 1;
            }
        }
        InstructionKind::Constant { .. }
        | InstructionKind::LoadLocal { .. }
        | InstructionKind::StoreLocal { .. }
        | InstructionKind::Call { .. }
        | InstructionKind::Print { .. } => {}
    }
}

fn fold_branch(
    block: &mut BasicBlock,
    source: &str,
    constants: &HashMap<ValueId, Constant>,
    stats: &mut OptimizeStats,
) -> Result<(), OptimizeError> {
    let (condition, then_block, else_block) = match &block.terminator {
        Terminator::Branch {
            condition,
            then_block,
            else_block,
        } => (*condition, *then_block, *else_block),
        _ => return Ok(()),
    };

    match value_constant(constants, condition, source) {
        Some(ConstVal::Bool(value)) => {
            block.terminator = Terminator::Goto(if value { then_block } else { else_block });
            stats.folded_branches += 1;
            Ok(())
        }
        Some(ConstVal::Int(_)) => Err(OptimizeError {
            span: block.span,
            message: "branch condition folded to a non-bool constant",
        }),
        None => Ok(()),
    }
}

fn reachable_blocks(entry: BlockId, blocks: &[BasicBlock]) -> Result<Vec<bool>, OptimizeError> {
    let mut reachable = vec![false; blocks.len()];
    let mut stack = vec![entry];

    while let Some(id) = stack.pop() {
        let Some(slot) = reachable.get_mut(id.0) else {
            return Err(OptimizeError {
                span: Span {
                    offset: 0,
                    length: 0,
                },
                message: "control flow refers to a missing basic block",
            });
        };
        if *slot {
            continue;
        }
        *slot = true;

        match &blocks[id.0].terminator {
            Terminator::Goto(target) => stack.push(*target),
            Terminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                stack.push(*then_block);
                stack.push(*else_block);
            }
            Terminator::Return(_) | Terminator::Unreachable => {}
        }
    }

    Ok(reachable)
}

fn remove_unreachable_blocks(
    reachable: &[bool],
    blocks: Vec<BasicBlock>,
    old_entry: BlockId,
    source: &str,
    constants: &mut HashMap<ValueId, Constant>,
    stats: &mut OptimizeStats,
) -> Result<(Vec<BasicBlock>, BlockId), OptimizeError> {
    // Assign new IDs in declaration order so codegen's contiguous-ID invariant
    // continues to hold.
    let mut new_index: Vec<Option<BlockId>> = vec![None; blocks.len()];
    let mut next = 0;
    for (old, keep) in reachable.iter().enumerate() {
        if *keep {
            new_index[old] = Some(BlockId(next));
            next += 1;
        }
    }

    let entry = new_index
        .get(old_entry.0)
        .copied()
        .flatten()
        .ok_or_else(|| OptimizeError {
            span: blocks.get(old_entry.0).map_or(
                Span {
                    offset: 0,
                    length: 0,
                },
                |block| block.span,
            ),
            message: "the entry block is unreachable",
        })?;

    let mut renames: HashMap<ValueId, ValueId> = HashMap::new();
    let mut kept_blocks = Vec::with_capacity(next);

    for (old, block) in blocks.into_iter().enumerate() {
        if !reachable[old] {
            continue;
        }

        let mut instructions = Vec::with_capacity(block.instructions.len());
        for instruction in block.instructions {
            let Instruction { kind, span } = instruction;

            let (result, ty, incoming) = match kind {
                InstructionKind::Phi {
                    result,
                    ty,
                    incoming,
                } => (result, ty, incoming),
                other => {
                    instructions.push(Instruction { kind: other, span });
                    continue;
                }
            };

            let mut kept = Vec::with_capacity(incoming.len());
            for (predecessor, value) in incoming {
                if let Some(new_predecessor) = new_index.get(predecessor.0).copied().flatten() {
                    kept.push((new_predecessor, value));
                }
            }

            if kept.is_empty() {
                return Err(OptimizeError {
                    span,
                    message: "a reachable phi has no reachable inputs",
                });
            }

            if let Some(value) = fold_phi(&kept, constants, source) {
                constants.insert(result, value);
                instructions.push(Instruction {
                    kind: InstructionKind::Constant { result, ty, value },
                    span,
                });
                stats.folded_constants += 1;
            } else if kept.len() == 1 {
                renames.insert(result, kept[0].1);
                stats.removed_phis += 1;
            } else {
                instructions.push(Instruction {
                    kind: InstructionKind::Phi {
                        result,
                        ty,
                        incoming: kept,
                    },
                    span,
                });
            }
        }

        let terminator = remap_terminator(block.terminator, &new_index, block.span)?;
        kept_blocks.push(BasicBlock {
            id: BlockId(kept_blocks.len()),
            instructions,
            terminator,
            span: block.span,
        });
    }

    apply_renames(&mut kept_blocks, &renames)?;
    Ok((kept_blocks, entry))
}

fn remap_terminator(
    terminator: Terminator,
    new_index: &[Option<BlockId>],
    span: Span,
) -> Result<Terminator, OptimizeError> {
    let remap = |id: BlockId| {
        new_index.get(id.0).copied().flatten().ok_or(OptimizeError {
            span,
            message: "control flow refers to an unreachable basic block",
        })
    };

    match terminator {
        Terminator::Goto(target) => Ok(Terminator::Goto(remap(target)?)),
        Terminator::Branch {
            condition,
            then_block,
            else_block,
        } => Ok(Terminator::Branch {
            condition,
            then_block: remap(then_block)?,
            else_block: remap(else_block)?,
        }),
        Terminator::Return(value) => Ok(Terminator::Return(value)),
        Terminator::Unreachable => Ok(Terminator::Unreachable),
    }
}

fn apply_renames(
    blocks: &mut [BasicBlock],
    renames: &HashMap<ValueId, ValueId>,
) -> Result<(), OptimizeError> {
    if renames.is_empty() {
        return Ok(());
    }

    for block in blocks {
        for instruction in &mut block.instructions {
            match &mut instruction.kind {
                InstructionKind::Unary { operand, .. } => {
                    *operand = resolve_value(*operand, renames)?;
                }
                InstructionKind::Binary { left, right, .. } => {
                    *left = resolve_value(*left, renames)?;
                    *right = resolve_value(*right, renames)?;
                }
                InstructionKind::Call { arguments, .. } => {
                    for argument in arguments {
                        *argument = resolve_value(*argument, renames)?;
                    }
                }
                InstructionKind::StoreLocal { value, .. } => {
                    *value = resolve_value(*value, renames)?;
                }
                InstructionKind::Print { value } => {
                    *value = resolve_value(*value, renames)?;
                }
                InstructionKind::Phi { incoming, .. } => {
                    for (_, value) in incoming {
                        *value = resolve_value(*value, renames)?;
                    }
                }
                InstructionKind::Constant { .. } | InstructionKind::LoadLocal { .. } => {}
            }
        }

        match &mut block.terminator {
            Terminator::Branch { condition, .. } => {
                *condition = resolve_value(*condition, renames)?;
            }
            Terminator::Return(value) => {
                *value = resolve_value(*value, renames)?;
            }
            Terminator::Goto(_) | Terminator::Unreachable => {}
        }
    }

    Ok(())
}

fn resolve_value(
    mut value: ValueId,
    renames: &HashMap<ValueId, ValueId>,
) -> Result<ValueId, OptimizeError> {
    for _ in 0..=renames.len() {
        match renames.get(&value) {
            Some(next) => value = *next,
            None => return Ok(value),
        }
    }

    Err(OptimizeError {
        span: Span {
            offset: 0,
            length: 0,
        },
        message: "cyclic value rename after phi removal",
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConstVal {
    Int(i64),
    Bool(bool),
}

impl ConstVal {
    fn to_constant(self) -> Constant {
        match self {
            Self::Int(value) => Constant::Integer(value),
            Self::Bool(value) => Constant::Bool(value),
        }
    }

    fn matches(self, ty: Type) -> bool {
        matches!(
            (self, ty),
            (Self::Int(_), Type::Int) | (Self::Bool(_), Type::Bool)
        )
    }
}

fn constant_value(constant: &Constant, source: &str) -> Option<ConstVal> {
    match constant {
        Constant::Integer(value) => Some(ConstVal::Int(*value)),
        Constant::IntegerLiteral(span) => {
            let end = span.offset.checked_add(span.length)?;
            source
                .get(span.offset..end)?
                .parse::<i64>()
                .ok()
                .map(ConstVal::Int)
        }
        Constant::Bool(value) => Some(ConstVal::Bool(*value)),
        Constant::StringLiteral(_) => None,
    }
}

fn value_constant(
    constants: &HashMap<ValueId, Constant>,
    value: ValueId,
    source: &str,
) -> Option<ConstVal> {
    constant_value(constants.get(&value)?, source)
}

fn fold_unary(
    operator: axle_ir::IrUnaryOperator,
    operand: ValueId,
    ty: Type,
    constants: &HashMap<ValueId, Constant>,
    source: &str,
) -> Option<Constant> {
    use axle_ir::IrUnaryOperator;

    let operand = value_constant(constants, operand, source)?;
    let folded = match (operator, operand) {
        (IrUnaryOperator::Negate, ConstVal::Int(value)) => ConstVal::Int(value.wrapping_neg()),
        (IrUnaryOperator::Not, ConstVal::Bool(value)) => ConstVal::Bool(!value),
        _ => return None,
    };

    folded.matches(ty).then(|| folded.to_constant())
}

fn fold_binary(
    operator: IrBinaryOperator,
    left: ValueId,
    right: ValueId,
    ty: Type,
    constants: &HashMap<ValueId, Constant>,
    source: &str,
) -> Option<Constant> {
    let left = value_constant(constants, left, source)?;
    let right = value_constant(constants, right, source)?;

    let folded = match (operator, left, right) {
        (IrBinaryOperator::Add, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Int(left.wrapping_add(right))
        }
        (IrBinaryOperator::Subtract, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Int(left.wrapping_sub(right))
        }
        (IrBinaryOperator::Multiply, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Int(left.wrapping_mul(right))
        }
        (IrBinaryOperator::Divide, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Int(left.checked_div(right)?)
        }
        (IrBinaryOperator::Remainder, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Int(left.checked_rem(right)?)
        }
        (IrBinaryOperator::Less, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Bool(left < right)
        }
        (IrBinaryOperator::LessEqual, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Bool(left <= right)
        }
        (IrBinaryOperator::Greater, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Bool(left > right)
        }
        (IrBinaryOperator::GreaterEqual, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Bool(left >= right)
        }
        (IrBinaryOperator::Equal, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Bool(left == right)
        }
        (IrBinaryOperator::NotEqual, ConstVal::Int(left), ConstVal::Int(right)) => {
            ConstVal::Bool(left != right)
        }
        (IrBinaryOperator::Equal, ConstVal::Bool(left), ConstVal::Bool(right)) => {
            ConstVal::Bool(left == right)
        }
        (IrBinaryOperator::NotEqual, ConstVal::Bool(left), ConstVal::Bool(right)) => {
            ConstVal::Bool(left != right)
        }
        _ => return None,
    };

    folded.matches(ty).then(|| folded.to_constant())
}

fn fold_phi(
    incoming: &[(BlockId, ValueId)],
    constants: &HashMap<ValueId, Constant>,
    source: &str,
) -> Option<Constant> {
    let mut values = incoming
        .iter()
        .map(|(_, value)| value_constant(constants, *value, source));

    let first = values.next()??;
    for value in values {
        if value? != first {
            return None;
        }
    }

    Some(first.to_constant())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axle_cfg::lower as lower_cfg;
    use axle_ir::lower as lower_ir;
    use axle_parser::parse;
    use axle_types::check;

    fn optimize_source(source: &str) -> (CfgProgram, OptimizeStats) {
        let program = parse(source).expect("source should parse");
        let type_info = check(&program, source).expect("source should type-check");
        let ir = lower_ir(&program, &type_info).expect("source should lower to typed IR");
        let cfg = lower_cfg(&ir).expect("typed IR should lower to CFG");
        let optimized = optimize(&cfg, source).expect("CFG should optimize");
        (optimized.program, optimized.stats)
    }

    fn instruction_count(
        program: &CfgProgram,
        predicate: impl Fn(&InstructionKind) -> bool,
    ) -> usize {
        program
            .functions
            .iter()
            .flat_map(|function| &function.blocks)
            .flat_map(|block| &block.instructions)
            .filter(|instruction| predicate(&instruction.kind))
            .count()
    }

    fn returned_value(program: &CfgProgram) -> ValueId {
        program.functions[0]
            .blocks
            .iter()
            .find_map(|block| match block.terminator {
                Terminator::Return(value) => Some(value),
                _ => None,
            })
            .expect("function should return a value")
    }

    fn value_is_constant(program: &CfgProgram, value: ValueId) -> Option<Constant> {
        program.functions[0]
            .blocks
            .iter()
            .flat_map(|block| &block.instructions)
            .find_map(|instruction| match instruction.kind {
                InstructionKind::Constant {
                    result,
                    value: constant,
                    ..
                } if result == value => Some(constant),
                _ => None,
            })
    }

    #[test]
    fn folds_literal_arithmetic_to_a_single_constant() {
        let (program, stats) = optimize_source("fn main() -> int { return 1 + 2 * 3; }");
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Binary { .. }
            )),
            0
        );
        assert!(stats.folded_constants >= 2);
        assert_eq!(
            value_is_constant(&program, returned_value(&program)),
            Some(Constant::Integer(7))
        );
    }

    #[test]
    fn folds_boolean_unary_and_comparisons() {
        let (program, _) = optimize_source("fn main() -> bool { return !(1 < 2) || false; }");
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Binary { .. }
            )),
            0
        );
        assert_eq!(
            value_is_constant(&program, returned_value(&program)),
            Some(Constant::Bool(false))
        );
    }

    #[test]
    fn folds_a_constant_condition_and_removes_the_dead_branch() {
        let (program, stats) = optimize_source(
            "fn main() -> int { if (true) { print(\"yes\"); } else { print(\"no\"); } return 0; }",
        );
        assert!(stats.folded_branches >= 1);
        assert!(stats.removed_blocks >= 1);
        assert!(program.functions[0]
            .blocks
            .iter()
            .all(|block| { !matches!(block.terminator, Terminator::Unreachable) }));
        assert!(program.functions[0]
            .blocks
            .iter()
            .all(|block| block.id.0 < program.functions[0].blocks.len()));
    }

    #[test]
    fn removes_unreachable_join_blocks_after_fully_returning_branches() {
        let (program, stats) = optimize_source(
            "fn main(flag: bool) -> int { if (flag) { return 1; } else { return 2; } }",
        );
        assert_eq!(program.functions[0].blocks.len(), 3);
        assert_eq!(stats.removed_blocks, 1);
        assert!(program.functions[0]
            .blocks
            .iter()
            .all(|block| !matches!(block.terminator, Terminator::Unreachable)));
        assert_eq!(program.functions[0].entry, BlockId(0));
        for (index, block) in program.functions[0].blocks.iter().enumerate() {
            assert_eq!(block.id, BlockId(index));
        }
    }

    #[test]
    fn collapses_a_phi_with_one_reachable_input() {
        let (program, stats) = optimize_source("fn main() -> bool { return true && false; }");
        assert_eq!(
            instruction_count(&program, |kind| matches!(kind, InstructionKind::Phi { .. })),
            0
        );
        assert!(stats.removed_blocks >= 1);
        assert_eq!(
            value_is_constant(&program, returned_value(&program)),
            Some(Constant::Bool(false))
        );
    }

    #[test]
    fn keeps_a_phi_when_inputs_are_not_constant() {
        let (program, stats) =
            optimize_source("fn main(left: bool, right: bool) -> bool { return left && right; }");
        assert_eq!(stats.folded_constants, 0);
        assert_eq!(
            instruction_count(&program, |kind| matches!(kind, InstructionKind::Phi { .. })),
            1
        );
        assert_eq!(program.functions[0].blocks.len(), 4);
    }

    #[test]
    fn does_not_fold_division_by_zero_or_string_equality() {
        let (program, _) = optimize_source("fn main() -> int { return 1 / 0; }");
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Binary {
                    operator: IrBinaryOperator::Divide,
                    ..
                }
            )),
            1
        );

        let (program, _) = optimize_source("fn main() -> bool { return \"same\" == \"same\"; }");
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Binary {
                    operator: IrBinaryOperator::Equal,
                    ..
                }
            )),
            1
        );
    }

    #[test]
    fn optimization_is_idempotent() {
        let source = "fn main() -> int {
            let total = 0;
            if (1 + 2 == 3) { total = 4 * 5; } else { total = 6; }
            return total;
        }";
        let (first, _) = optimize_source(source);
        let (second, stats) = {
            let optimized = optimize(&first, source).expect("second pass should succeed");
            (optimized.program, optimized.stats)
        };
        assert_eq!(first, second);
        assert_eq!(stats, OptimizeStats::default());
    }

    #[test]
    fn leaves_a_program_with_no_dead_code_unchanged() {
        let (program, stats) = optimize_source("fn main(value: int) -> int { return value + 1; }");
        assert_eq!(stats.folded_constants, 0);
        assert_eq!(stats.folded_branches, 0);
        assert_eq!(stats.removed_blocks, 0);
        assert_eq!(stats.removed_phis, 0);
        assert_eq!(program.functions[0].blocks.len(), 1);
    }
}
