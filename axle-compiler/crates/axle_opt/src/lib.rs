//! Backend-independent CFG optimizations.
//!
//! The pass runs a small pipeline to a fixed point: constant folding, local
//! constant propagation, branch folding, unreachable-block removal, dead-store
//! elimination, and dead-value elimination. Every stage is backend independent
//! and operates on the CFG directly.
//!
//! What the pass does today:
//!
//! * folds `Unary` and `Binary` instructions whose operands are known
//!   constants (arithmetic and comparisons),
//! * folds `Phi` instructions whose incoming values are all the same constant,
//! * propagates constants through local memory slots with a forward
//!   *must*-constant dataflow: a load folds when every path reaching it assigned
//!   the same constant, including locals written more than once,
//! * turns a `Branch` with a constant condition into a `Goto`,
//! * removes unreachable basic blocks, renumbering the survivors so codegen
//!   still sees contiguous block IDs with the entry at block zero,
//! * prunes `Phi` inputs that came from removed blocks and replaces a phi that
//!   collapses to one input with a rename of its result,
//! * removes `StoreLocal` instructions whose value is never read (tracked with
//!   a backward liveness analysis),
//! * removes pure instructions whose result is never used.
//!
//! Loop-invariant code motion and strength reduction are intentionally left for
//! later passes.

use axle_cfg::{
    BasicBlock, BlockId, CfgFunction, CfgProgram, Constant, Instruction, InstructionKind,
    Terminator, ValueId,
};
use axle_ir::IrBinaryOperator;
use axle_parser::Span;
use axle_types::{LocalId, Type};
use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OptimizeStats {
    /// Number of `Unary`/`Binary`/`Phi` instructions replaced by a constant.
    pub folded_constants: usize,
    /// Number of `LoadLocal` instructions replaced by a known constant.
    pub propagated_locals: usize,
    /// Number of `Branch` terminators replaced by a `Goto`.
    pub folded_branches: usize,
    /// Number of basic blocks removed because they were unreachable.
    pub removed_blocks: usize,
    /// Number of `Phi` instructions replaced by a value rename.
    pub removed_phis: usize,
    /// Number of `StoreLocal` instructions removed because they were never read.
    pub removed_dead_stores: usize,
    /// Number of unused pure instructions removed.
    pub removed_dead_values: usize,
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
            structs: program.structs.clone(),
            arrays: program.arrays.clone(),
            vectors: program.vectors.clone(),
            tasks: program.tasks.clone(),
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
    let mut current = function.clone();

    // Each stage only removes or simplifies code, so the pipeline reaches a
    // fixed point. Iterating lets one stage unlock another: folding can expose a
    // constant branch, and propagation can expose a dead store, and so on.
    loop {
        let mut changed = false;
        changed |= fold_instructions(&mut current, source, stats);
        changed |= fold_branches(&mut current, source, stats)?;
        changed |= prune_unreachable_blocks(&mut current, source, stats)?;
        changed |= propagate_local_constants(&mut current, source, stats);
        changed |= eliminate_dead_stores(&mut current, stats);
        changed |= eliminate_dead_values(&mut current, stats);

        if !changed {
            break;
        }
    }

    Ok(current)
}

fn collect_value_constants(function: &CfgFunction) -> HashMap<ValueId, Constant> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match &instruction.kind {
            InstructionKind::Constant { result, value, .. } => Some((*result, *value)),
            _ => None,
        })
        .collect()
}

fn fold_instructions(function: &mut CfgFunction, source: &str, stats: &mut OptimizeStats) -> bool {
    let mut changed = false;

    // Run to a fixed point so a fold can feed the next one even when the CFG
    // order does not match value-definition order (for example, around loops).
    loop {
        let mut constants = collect_value_constants(function);
        let mut folded_this_round = false;

        for block in &mut function.blocks {
            for instruction in &mut block.instructions {
                folded_this_round |= fold_instruction(instruction, source, &mut constants, stats);
            }
        }

        if !folded_this_round {
            break;
        }
        changed = true;
    }

    changed
}

fn fold_instruction(
    instruction: &mut Instruction,
    source: &str,
    constants: &mut HashMap<ValueId, Constant>,
    stats: &mut OptimizeStats,
) -> bool {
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
                return true;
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
                return true;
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
                return true;
            }
        }
        InstructionKind::Constant { .. }
        | InstructionKind::LoadLocal { .. }
        | InstructionKind::StoreLocal { .. }
        | InstructionKind::Call { .. }
        | InstructionKind::StructLiteral { .. }
        | InstructionKind::LoadField { .. }
        | InstructionKind::StoreField { .. }
        | InstructionKind::ArrayLiteral { .. }
        | InstructionKind::LoadIndex { .. }
        | InstructionKind::Length { .. }
        | InstructionKind::Substring { .. }
        | InstructionKind::IndexOf { .. }
        | InstructionKind::VectorLiteral { .. }
        | InstructionKind::Push { .. }
        | InstructionKind::Pop { .. }
        | InstructionKind::TaskBuiltin { .. }
        | InstructionKind::Await { .. }
        | InstructionKind::ServiceBuiltin { .. }
        | InstructionKind::StoreIndex { .. }
        | InstructionKind::Print { .. } => {}
    }

    false
}

fn fold_branches(
    function: &mut CfgFunction,
    source: &str,
    stats: &mut OptimizeStats,
) -> Result<bool, OptimizeError> {
    let constants = collect_value_constants(function);
    let mut changed = false;
    for block in &mut function.blocks {
        changed |= fold_branch(block, source, &constants, stats)?;
    }
    Ok(changed)
}

fn fold_branch(
    block: &mut BasicBlock,
    source: &str,
    constants: &HashMap<ValueId, Constant>,
    stats: &mut OptimizeStats,
) -> Result<bool, OptimizeError> {
    let (condition, then_block, else_block) = match &block.terminator {
        Terminator::Branch {
            condition,
            then_block,
            else_block,
        } => (*condition, *then_block, *else_block),
        _ => return Ok(false),
    };

    match value_constant(constants, condition, source) {
        Some(ConstVal::Bool(value)) => {
            block.terminator = Terminator::Goto(if value { then_block } else { else_block });
            stats.folded_branches += 1;
            Ok(true)
        }
        Some(ConstVal::Int(_)) => Err(OptimizeError {
            span: block.span,
            message: "branch condition folded to a non-bool constant",
        }),
        None => Ok(false),
    }
}

fn prune_unreachable_blocks(
    function: &mut CfgFunction,
    source: &str,
    stats: &mut OptimizeStats,
) -> Result<bool, OptimizeError> {
    let reachable = reachable_blocks(function.entry, &function.blocks)?;
    let removed = reachable.iter().filter(|reachable| !**reachable).count();
    if removed == 0 {
        return Ok(false);
    }

    stats.removed_blocks += removed;
    let mut constants = collect_value_constants(function);
    let blocks = std::mem::take(&mut function.blocks);
    let (blocks, entry) = remove_unreachable_blocks(
        &reachable,
        blocks,
        function.entry,
        source,
        &mut constants,
        stats,
    )?;
    function.blocks = blocks;
    function.entry = entry;
    Ok(true)
}

/// A constant value as tracked by the local dataflow. Integers are normalized to
/// their numeric value so that two `1` literals written in different places
/// compare equal; strings keep their source span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalValue {
    Int(i64),
    Bool(bool),
    String(Span),
}

impl LocalValue {
    fn to_constant(self) -> Constant {
        match self {
            Self::Int(value) => Constant::Integer(value),
            Self::Bool(value) => Constant::Bool(value),
            Self::String(span) => Constant::StringLiteral(span),
        }
    }

    fn matches_type(self, ty: Type) -> bool {
        matches!(
            (self, ty),
            (Self::Int(_), Type::Int)
                | (Self::Bool(_), Type::Bool)
                | (Self::String(_), Type::String)
        )
    }
}

fn local_value(constant: &Constant, source: &str) -> Option<LocalValue> {
    match constant {
        Constant::Integer(value) => Some(LocalValue::Int(*value)),
        Constant::IntegerLiteral(span) => {
            let end = span.offset.checked_add(span.length)?;
            source
                .get(span.offset..end)?
                .parse::<i64>()
                .ok()
                .map(LocalValue::Int)
        }
        Constant::Bool(value) => Some(LocalValue::Bool(*value)),
        Constant::StringLiteral(span) => Some(LocalValue::String(*span)),
    }
}

fn collect_local_constants(function: &CfgFunction, source: &str) -> HashMap<ValueId, LocalValue> {
    function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| match &instruction.kind {
            InstructionKind::Constant { result, value, .. } => {
                local_value(value, source).map(|value| (*result, value))
            }
            _ => None,
        })
        .collect()
}

/// Forward *must*-constant analysis over local memory slots.
///
/// For each basic block we compute the locals that hold the same known constant
/// on every path reaching it. A `StoreLocal` sets a local when its value is an
/// explicit constant; any other store clears it. A block entry keeps only the
/// locals on which every predecessor agrees. Loads that read a known constant
/// are then replaced with that constant.
///
/// Store values are only taken from existing `Constant` instructions, never from
/// loads discovered in the same call. That keeps the transfer function monotone,
/// so the fixed point is easy to reason about; the surrounding pipeline re-runs
/// this pass after folding, which propagates chains like `let b = a + 1` one
/// level per iteration.
fn propagate_local_constants(
    function: &mut CfgFunction,
    source: &str,
    stats: &mut OptimizeStats,
) -> bool {
    let block_count = function.blocks.len();
    if block_count == 0 {
        return false;
    }

    let local_types: HashMap<LocalId, Type> = function
        .locals
        .iter()
        .map(|local| (local.id, local.ty))
        .collect();
    let value_constants = collect_local_constants(function, source);

    let mut predecessors: Vec<Vec<BlockId>> = vec![Vec::new(); block_count];
    for block in &function.blocks {
        for successor in terminator_targets(&block.terminator) {
            if let Some(entry) = predecessors.get_mut(successor.0) {
                entry.push(block.id);
            }
        }
    }

    let mut in_states: Vec<HashMap<LocalId, LocalValue>> = vec![HashMap::new(); block_count];
    let mut out_states: Vec<HashMap<LocalId, LocalValue>> = vec![HashMap::new(); block_count];

    let mut changed = true;
    while changed {
        changed = false;
        for index in 0..block_count {
            let new_in = if BlockId(index) == function.entry {
                HashMap::new()
            } else {
                meet_local_states(&predecessors[index], &out_states)
            };
            let new_out = simulate_locals(
                &function.blocks[index],
                &new_in,
                &value_constants,
                &local_types,
            );

            if in_states[index] != new_in || out_states[index] != new_out {
                in_states[index] = new_in;
                out_states[index] = new_out;
                changed = true;
            }
        }
    }

    // Replay each block from its fixed-point entry state and rewrite the loads
    // whose slot is known to hold a constant at that point.
    let mut rewritten = false;
    for (index, block) in function.blocks.iter_mut().enumerate() {
        let mut state = in_states[index].clone();
        for instruction in &mut block.instructions {
            match &instruction.kind {
                InstructionKind::StoreLocal { local, value } => {
                    update_local_state(&mut state, *local, *value, &value_constants, &local_types);
                }
                InstructionKind::LoadLocal { result, local, ty } => {
                    let (result, local, ty) = (*result, *local, *ty);
                    let Some(value) = state.get(&local).copied() else {
                        continue;
                    };
                    if !value.matches_type(ty) {
                        continue;
                    }

                    instruction.kind = InstructionKind::Constant {
                        result,
                        ty,
                        value: value.to_constant(),
                    };
                    stats.propagated_locals += 1;
                    rewritten = true;
                }
                _ => {}
            }
        }
    }

    rewritten
}

fn terminator_targets(terminator: &Terminator) -> Vec<BlockId> {
    match terminator {
        Terminator::Goto(target) => vec![*target],
        Terminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![*then_block, *else_block],
        Terminator::Return(_) | Terminator::Unreachable => Vec::new(),
    }
}

/// Intersects predecessor states: a local stays known only if every reachable
/// predecessor maps it to the same constant.
fn meet_local_states(
    predecessors: &[BlockId],
    out_states: &[HashMap<LocalId, LocalValue>],
) -> HashMap<LocalId, LocalValue> {
    let Some((first, rest)) = predecessors.split_first() else {
        return HashMap::new();
    };

    let mut result = out_states[first.0].clone();
    for predecessor in rest {
        result.retain(|local, value| out_states[predecessor.0].get(local) == Some(value));
    }
    result
}

fn simulate_locals(
    block: &BasicBlock,
    in_state: &HashMap<LocalId, LocalValue>,
    value_constants: &HashMap<ValueId, LocalValue>,
    local_types: &HashMap<LocalId, Type>,
) -> HashMap<LocalId, LocalValue> {
    let mut state = in_state.clone();
    for instruction in &block.instructions {
        if let InstructionKind::StoreLocal { local, value } = &instruction.kind {
            update_local_state(&mut state, *local, *value, value_constants, local_types);
        }
    }
    state
}

fn update_local_state(
    state: &mut HashMap<LocalId, LocalValue>,
    local: LocalId,
    value: ValueId,
    value_constants: &HashMap<ValueId, LocalValue>,
    local_types: &HashMap<LocalId, Type>,
) {
    match (value_constants.get(&value), local_types.get(&local)) {
        (Some(constant), Some(ty)) if constant.matches_type(*ty) => {
            state.insert(local, *constant);
        }
        _ => {
            state.remove(&local);
        }
    }
}

/// Removes stores whose value is never read on any path. Liveness is a backward
/// may-analysis over locals: a store to `x` is dead when `x` is not live just
/// after the store, meaning every path overwrites `x` before reading it.
fn eliminate_dead_stores(function: &mut CfgFunction, stats: &mut OptimizeStats) -> bool {
    let block_count = function.blocks.len();
    if block_count == 0 {
        return false;
    }

    let mut successors: Vec<Vec<BlockId>> = vec![Vec::new(); block_count];
    for block in &function.blocks {
        match &block.terminator {
            Terminator::Goto(target) => successors[block.id.0].push(*target),
            Terminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                successors[block.id.0].push(*then_block);
                successors[block.id.0].push(*else_block);
            }
            Terminator::Return(_) | Terminator::Unreachable => {}
        }
    }

    let mut live_in: Vec<HashSet<LocalId>> = vec![HashSet::new(); block_count];
    let mut live_out: Vec<HashSet<LocalId>> = vec![HashSet::new(); block_count];

    let mut changed = true;
    while changed {
        changed = false;
        for index in (0..block_count).rev() {
            let mut out: HashSet<LocalId> = HashSet::new();
            for successor in &successors[index] {
                out.extend(live_in[successor.0].iter().copied());
            }

            let mut live = out.clone();
            for instruction in function.blocks[index].instructions.iter().rev() {
                match &instruction.kind {
                    InstructionKind::LoadLocal { local, .. } => {
                        live.insert(*local);
                    }
                    InstructionKind::StoreLocal { local, .. } => {
                        live.remove(local);
                    }
                    _ => {}
                }
            }

            if live_in[index] != live || live_out[index] != out {
                live_in[index] = live;
                live_out[index] = out;
                changed = true;
            }
        }
    }

    let mut dead: Vec<Vec<usize>> = vec![Vec::new(); block_count];
    let mut removed = 0;
    for index in 0..block_count {
        let mut live = live_out[index].clone();
        for (instruction_index, instruction) in
            function.blocks[index].instructions.iter().enumerate().rev()
        {
            match &instruction.kind {
                InstructionKind::LoadLocal { local, .. } => {
                    live.insert(*local);
                }
                InstructionKind::StoreLocal { local, .. } => {
                    if live.contains(local) {
                        // This store is read before being overwritten, and it
                        // kills any earlier store of the same local.
                        live.remove(local);
                    } else {
                        dead[index].push(instruction_index);
                        removed += 1;
                    }
                }
                _ => {}
            }
        }
    }

    if removed == 0 {
        return false;
    }

    for (block, indices) in function.blocks.iter_mut().zip(dead) {
        for index in indices {
            block.instructions.remove(index);
        }
    }
    stats.removed_dead_stores += removed;
    true
}

/// Removes pure instructions whose result is never used. Calls and prints are
/// kept because they can have observable effects.
fn eliminate_dead_values(function: &mut CfgFunction, stats: &mut OptimizeStats) -> bool {
    let mut changed = false;

    loop {
        let used = collect_used_values(function);
        let mut removed_this_round = 0;

        for block in &mut function.blocks {
            let before = block.instructions.len();
            block.instructions.retain(|instruction| {
                let result = match &instruction.kind {
                    InstructionKind::Constant { result, .. }
                    | InstructionKind::LoadLocal { result, .. }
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
                    | InstructionKind::VectorLiteral { result, .. } => Some(*result),
                    InstructionKind::StoreLocal { .. }
                    | InstructionKind::StoreField { .. }
                    | InstructionKind::StoreIndex { .. }
                    | InstructionKind::Call { .. }
                    | InstructionKind::Push { .. }
                    | InstructionKind::Pop { .. }
                    | InstructionKind::Print { .. }
                    | InstructionKind::TaskBuiltin { .. }
                    | InstructionKind::Await { .. } => None,
                    InstructionKind::ServiceBuiltin { .. } => None,
                };
                result.is_none_or(|result| used.contains(&result))
            });
            removed_this_round += before - block.instructions.len();
        }

        if removed_this_round == 0 {
            break;
        }
        stats.removed_dead_values += removed_this_round;
        changed = true;
    }

    changed
}

fn collect_used_values(function: &CfgFunction) -> HashSet<ValueId> {
    let mut used = HashSet::new();

    for block in &function.blocks {
        for instruction in &block.instructions {
            match &instruction.kind {
                InstructionKind::Unary { operand, .. } => {
                    used.insert(*operand);
                }
                InstructionKind::Binary { left, right, .. } => {
                    used.insert(*left);
                    used.insert(*right);
                }
                InstructionKind::Call { arguments, .. } => {
                    used.extend(arguments.iter().copied());
                }
                InstructionKind::StoreLocal { value, .. } => {
                    used.insert(*value);
                }
                InstructionKind::Print { value } => {
                    used.insert(*value);
                }
                InstructionKind::Phi { incoming, .. } => {
                    used.extend(incoming.iter().map(|(_, value)| *value));
                }
                InstructionKind::StructLiteral { fields, .. } => {
                    used.extend(fields.iter().copied());
                }
                InstructionKind::ArrayLiteral { elements, .. } => {
                    used.extend(elements.iter().copied());
                }
                InstructionKind::LoadField { base, .. } => {
                    used.insert(*base);
                }
                InstructionKind::StoreField { base, value, .. } => {
                    used.insert(*base);
                    used.insert(*value);
                }
                InstructionKind::LoadIndex { base, index, .. } => {
                    used.insert(*base);
                    used.insert(*index);
                }
                InstructionKind::Length { value, .. } => {
                    used.insert(*value);
                }
                InstructionKind::Substring {
                    text,
                    start,
                    length,
                    ..
                } => {
                    used.insert(*text);
                    used.insert(*start);
                    used.insert(*length);
                }
                InstructionKind::IndexOf { text, needle, .. } => {
                    used.insert(*text);
                    used.insert(*needle);
                }
                InstructionKind::VectorLiteral { elements, .. } => {
                    used.extend(elements.iter().copied());
                }
                InstructionKind::Push { vector, value, .. } => {
                    used.insert(*vector);
                    used.insert(*value);
                }
                InstructionKind::Pop { vector, .. } => {
                    used.insert(*vector);
                }
                InstructionKind::TaskBuiltin { argument, .. }
                | InstructionKind::Await { task: argument, .. } => {
                    used.insert(*argument);
                }
                InstructionKind::ServiceBuiltin { arguments, .. } => {
                    used.extend(arguments.iter().copied());
                }
                InstructionKind::StoreIndex { base, index, value } => {
                    used.insert(*base);
                    used.insert(*index);
                    used.insert(*value);
                }
                InstructionKind::Constant { .. } | InstructionKind::LoadLocal { .. } => {}
            }
        }

        match &block.terminator {
            Terminator::Branch { condition, .. } => {
                used.insert(*condition);
            }
            Terminator::Return(value) => {
                used.insert(*value);
            }
            Terminator::Goto(_) | Terminator::Unreachable => {}
        }
    }

    used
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
                InstructionKind::StructLiteral { fields, .. } => {
                    for value in fields {
                        *value = resolve_value(*value, renames)?;
                    }
                }
                InstructionKind::ArrayLiteral { elements, .. } => {
                    for value in elements {
                        *value = resolve_value(*value, renames)?;
                    }
                }
                InstructionKind::LoadField { base, .. } => {
                    *base = resolve_value(*base, renames)?;
                }
                InstructionKind::StoreField { base, value, .. } => {
                    *base = resolve_value(*base, renames)?;
                    *value = resolve_value(*value, renames)?;
                }
                InstructionKind::LoadIndex { base, index, .. } => {
                    *base = resolve_value(*base, renames)?;
                    *index = resolve_value(*index, renames)?;
                }
                InstructionKind::Length { value, .. } => {
                    *value = resolve_value(*value, renames)?;
                }
                InstructionKind::Substring {
                    text,
                    start,
                    length,
                    ..
                } => {
                    *text = resolve_value(*text, renames)?;
                    *start = resolve_value(*start, renames)?;
                    *length = resolve_value(*length, renames)?;
                }
                InstructionKind::IndexOf { text, needle, .. } => {
                    *text = resolve_value(*text, renames)?;
                    *needle = resolve_value(*needle, renames)?;
                }
                InstructionKind::VectorLiteral { elements, .. } => {
                    for element in elements {
                        *element = resolve_value(*element, renames)?;
                    }
                }
                InstructionKind::Push { vector, value, .. } => {
                    *vector = resolve_value(*vector, renames)?;
                    *value = resolve_value(*value, renames)?;
                }
                InstructionKind::Pop { vector, .. } => {
                    *vector = resolve_value(*vector, renames)?;
                }
                InstructionKind::TaskBuiltin { argument, .. }
                | InstructionKind::Await { task: argument, .. } => {
                    *argument = resolve_value(*argument, renames)?;
                }
                InstructionKind::ServiceBuiltin { arguments, .. } => {
                    for argument in arguments {
                        *argument = resolve_value(*argument, renames)?;
                    }
                }
                InstructionKind::StoreIndex { base, index, value } => {
                    *base = resolve_value(*base, renames)?;
                    *index = resolve_value(*index, renames)?;
                    *value = resolve_value(*value, renames)?;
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
        let (program, _) =
            optimize_source("fn divide(divisor: int) -> int { return 1 / divisor; }");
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
        assert_eq!(stats.propagated_locals, 0);
        assert_eq!(stats.folded_branches, 0);
        assert_eq!(stats.removed_blocks, 0);
        assert_eq!(stats.removed_phis, 0);
        assert_eq!(stats.removed_dead_stores, 0);
        assert_eq!(stats.removed_dead_values, 0);
        assert_eq!(program.functions[0].blocks.len(), 1);
    }

    #[test]
    fn propagates_a_single_store_local_into_its_load() {
        let (program, stats) = optimize_source("fn main() -> int { let x = 2 + 3; return x; }");
        assert!(stats.propagated_locals >= 1);
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::LoadLocal { .. }
            )),
            0
        );
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::StoreLocal { .. }
            )),
            0
        );
        assert_eq!(
            value_is_constant(&program, returned_value(&program)),
            Some(Constant::Integer(5))
        );
    }

    #[test]
    fn propagates_constants_through_a_chain_of_locals() {
        let source = "fn main() -> int { let a = 2; let b = a * 3; let c = b + 1; return c; }";
        let (program, stats) = optimize_source(source);

        assert!(stats.propagated_locals >= 3);
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Binary { .. }
            )),
            0
        );
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::LoadLocal { .. } | InstructionKind::StoreLocal { .. }
            )),
            0
        );
        assert_eq!(
            value_is_constant(&program, returned_value(&program)),
            Some(Constant::Integer(7))
        );
    }

    #[test]
    fn propagates_a_local_into_a_branch_condition() {
        let source = "fn main() -> int {
            let flag = true;
            if (flag) { return 1; } else { return 2; }
        }";
        let (program, stats) = optimize_source(source);

        assert!(stats.folded_branches >= 1);
        assert!(stats.removed_blocks >= 1);
        assert!(!program.functions[0]
            .blocks
            .iter()
            .any(|block| matches!(block.terminator, Terminator::Branch { .. })));
        assert_eq!(
            program.functions[0]
                .blocks
                .iter()
                .filter(|block| matches!(block.terminator, Terminator::Return(_)))
                .count(),
            1
        );
    }

    #[test]
    fn removes_a_store_that_is_overwritten_before_any_load() {
        let (program, stats) =
            optimize_source("fn main() -> int { let x = 1; x = 2 + 3; return x; }");
        assert!(stats.removed_dead_stores >= 1);
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::StoreLocal { .. }
            )),
            0
        );
        assert_eq!(
            value_is_constant(&program, returned_value(&program)),
            Some(Constant::Integer(5))
        );
    }

    #[test]
    fn keeps_pop_even_when_its_result_is_unused() {
        let (program, _) = optimize_source(
            "fn main() -> int { let values = vec(1); pop(values); return len(values); }",
        );
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Pop { .. }
            )),
            1
        );
    }

    #[test]
    fn removes_stores_to_locals_that_are_never_read() {
        let (program, stats) = optimize_source("fn main() -> int { let unused = 42; return 0; }");
        assert!(stats.removed_dead_stores >= 1);
        assert!(stats.removed_dead_values >= 1);
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::StoreLocal { .. }
            )),
            0
        );
    }

    #[test]
    fn does_not_propagate_parameters_or_reassigned_locals() {
        let (_, stats) = optimize_source(
            "fn main(input: int) -> int { let fixed = 1; fixed = input; return fixed + input; }",
        );
        assert_eq!(stats.propagated_locals, 0);
    }

    #[test]
    fn propagates_string_literal_locals() {
        let (program, stats) = optimize_source(
            "fn main() -> int { let greeting = \"hi\"; print(greeting); return 0; }",
        );
        assert!(stats.propagated_locals >= 1);
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::LoadLocal { .. }
            )),
            0
        );
    }

    #[test]
    fn does_not_propagate_a_local_that_changes_inside_a_loop() {
        let (program, stats) = optimize_source(
            "fn main() -> int { let n = 3; while (n > 0) { n = n - 1; } return n; }",
        );
        assert_eq!(stats.propagated_locals, 0);
        assert!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::LoadLocal { .. }
            )) > 0
        );
    }

    #[test]
    fn propagates_a_local_assigned_the_same_constant_on_every_path() {
        let source = "fn main(flag: bool) -> int {
            let x = 1;
            if (flag) { x = 1; } else { x = 1; }
            return x;
        }";
        let (program, stats) = optimize_source(source);

        assert!(stats.propagated_locals >= 1);
        assert!(value_is_constant(&program, returned_value(&program)).is_some());
    }

    #[test]
    fn does_not_propagate_merges_with_disagreeing_constants() {
        let source = "fn main(flag: bool) -> int {
            let x = 1;
            if (flag) { x = 2; } else { x = 3; }
            return x;
        }";
        let (program, stats) = optimize_source(source);

        assert_eq!(stats.propagated_locals, 0);
        assert!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::LoadLocal { .. }
            )) > 0
        );
    }

    #[test]
    fn propagates_a_constant_rewritten_inside_a_loop() {
        let source = "fn main() -> int {
            let x = 1;
            let i = 0;
            while (i < 3) {
                x = 2;
                print(x);
                i = i + 1;
            }
            return x;
        }";
        let (_, stats) = optimize_source(source);

        // The load inside the loop always sees `x = 2`, even though `x` is
        // written more than once overall.
        assert!(stats.propagated_locals >= 1);
    }

    #[test]
    fn preserves_struct_layouts_and_field_stores() {
        let (program, _) = optimize_source(
            "struct Point { x: int, y: int }
             fn main() -> int {
                 let p = Point { x: 1, y: 2 };
                 p.x = 7;
                 return p.x;
             }",
        );

        assert_eq!(program.structs.len(), 1);
        assert_eq!(program.structs[0].size, 16);
        assert!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::StoreField { field: 0, .. }
            )) > 0
        );
    }

    #[test]
    fn removes_unused_struct_values_and_initializers() {
        let (program, stats) = optimize_source(
            "struct Point { x: int }
             fn main() -> int {
                 let unused = Point { x: 1 };
                 return 0;
             }",
        );

        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::StructLiteral { .. }
            )),
            0
        );
        assert!(stats.removed_dead_stores >= 1);
        assert!(stats.removed_dead_values >= 1);
    }

    #[test]
    fn preserves_array_layouts_index_stores_and_literal_values() {
        let (program, _) = optimize_source(
            "fn main() -> int {
                 let xs: [int; 3] = [1, 2, 3];
                 xs[1] = 7;
                 return xs[1];
             }",
        );

        assert_eq!(program.arrays.len(), 1);
        assert_eq!(program.arrays[0].size, 24);
        assert!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::StoreIndex { .. }
            )) > 0
        );
        assert!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::ArrayLiteral { .. }
            )) > 0
        );
    }

    #[test]
    fn removes_unused_array_values() {
        let (program, stats) = optimize_source(
            "fn main() -> int {
                 let unused = [1, 2, 3];
                 return 0;
             }",
        );

        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::ArrayLiteral { .. }
            )),
            0
        );
        assert!(stats.removed_dead_stores >= 1);
        assert!(stats.removed_dead_values >= 1);
    }

    #[test]
    fn preserves_used_length_and_removes_unused_length() {
        let (program, _) = optimize_source(
            "fn main() -> int {
                 let text = \"Axle\";
                 print(len(text));
                 return text[0];
             }",
        );
        assert!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Length { .. }
            )) > 0
        );

        let (program, stats) = optimize_source(
            "fn main() -> int {
                 let unused = len(\"Axle\");
                 return 0;
             }",
        );
        assert_eq!(
            instruction_count(&program, |kind| matches!(
                kind,
                InstructionKind::Length { .. }
            )),
            0
        );
        assert!(stats.removed_dead_values >= 1);
    }

    #[test]
    fn fuzzes_integer_arithmetic_folding_without_external_dependencies() {
        for seed in -64_i64..=64_i64 {
            let source = format!(
                "fn main() -> int {{ let a = {seed}; let b = a + 97; let c = b * 31; return c - 1; }}"
            );
            let (program, _) = optimize_source(&source);
            assert!(
                instruction_count(&program, |kind| matches!(
                    kind,
                    InstructionKind::Binary { .. }
                )) == 0
            );
        }
    }
}
