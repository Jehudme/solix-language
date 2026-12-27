//! Post-inlining bytecode Escape Analysis & Scalar Replacement of Aggregates (SROA).
//!
//! Runs immediately after `bytecode_inliner.rs` so newly exposed local allocations
//! (such as `Vector3` returned from an inlined `Chunk::center()` or tuples returned
//! from an inlined `localToGridCoords()`) are scalar-replaced into plain registers.

#![forbid(unsafe_code)]

use super::bytecode_optimizer::{instruction_reads_register, instruction_writes_register};
use solix_common::bytecode::{CompiledClass, CompiledFunction, Instruction, OpCode};
use std::collections::{HashMap, VecDeque};

/// Maximum register count supported by the fixed stack-array SROA analysis.
const MAX_SROA_REGS: usize = 256;
/// Maximum scalarized frame size (leaves headroom under the `u8` register limit).
const MAX_SROA_FRAME_REGS: usize = 250;

#[derive(Clone, Copy)]
struct AllocInfo {
    alloc_pc: usize,
    is_tuple: bool,
    tuple_len: u16,
}

fn build_cfg_successors(function: &CompiledFunction) -> Vec<Vec<usize>> {
    let inst_count = function.instructions.len();
    let mut successors = vec![Vec::new(); inst_count];
    for (pc, inst) in function.instructions.iter().enumerate() {
        let Some(op) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            continue;
        };
        let is_unconditional_terminator = matches!(
            op,
            OpCode::Jump
                | OpCode::Return
                | OpCode::ReturnValue
                | OpCode::Throw
                | OpCode::Exit
                | OpCode::TailCallDirect
        );
        if !is_unconditional_terminator && pc + 1 < inst_count {
            successors[pc].push(pc + 1);
        }
        if let Some(target_pc) =
            super::bytecode_optimizer::decode_jump_target(*inst, pc, inst_count)
            && target_pc < inst_count
            && !successors[pc].contains(&target_pc)
        {
            successors[pc].push(target_pc);
        }
        for handler in &function.exception_handlers {
            let try_start = handler.try_start_pc as usize;
            let try_end = handler.try_end_pc as usize;
            if pc >= try_start && pc < try_end {
                let handler_pc = handler.handler_pc as usize;
                if handler_pc < inst_count && !successors[pc].contains(&handler_pc) {
                    successors[pc].push(handler_pc);
                }
                if let Some(finally_pc_val) = handler.finally_pc {
                    let finally_pc = finally_pc_val as usize;
                    if finally_pc < inst_count && !successors[pc].contains(&finally_pc) {
                        successors[pc].push(finally_pc);
                    }
                }
            }
        }
    }
    successors
}

/// Returns a bitvec of PCs reachable from function entry (`pc = 0`) without executing `blocked_pc`.
/// Any PC with `result[pc] == true` is NOT strictly dominated by `blocked_pc`.
fn compute_reachable_without_pc(successors: &[Vec<usize>], blocked_pc: usize) -> Vec<bool> {
    let n = successors.len();
    let mut visited = vec![false; n];
    if n == 0 || blocked_pc == 0 {
        return visited;
    }
    let mut queue = VecDeque::new();
    visited[0] = true;
    queue.push_back(0);
    while let Some(pc) = queue.pop_front() {
        for &succ in &successors[pc] {
            if succ != blocked_pc && !visited[succ] {
                visited[succ] = true;
                queue.push_back(succ);
            }
        }
    }
    visited
}

fn is_control_flow_boundary(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::Jump
            | OpCode::JumpIfTrue
            | OpCode::JumpIfFalse
            | OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32
            | OpCode::JumpIfI32Imm
            | OpCode::JumpIfLtF64
            | OpCode::JumpIfLteF64
            | OpCode::JumpIfLtI64
            | OpCode::JumpIfLteI64
            | OpCode::ForLoopI32
            | OpCode::GetArrayJumpIfFalse
            | OpCode::GetArrayJumpIfTrue
            | OpCode::Switch
            | OpCode::Return
            | OpCode::ReturnValue
            | OpCode::Throw
            | OpCode::Exit
            | OpCode::TailCallDirect
    )
}

/// Performs two-pass O(N) escape analysis and scalar replacement on a single function.
///
/// Returns the number of eliminated `ALLOC_OBJECT` / `ALLOC_TUPLE` instructions.
pub(super) fn apply_bytecode_sroa(
    function: &mut CompiledFunction,
    classes: &[CompiledClass],
) -> usize {
    let inst_count = function.instructions.len();
    if inst_count < 2 || (function.num_registers as usize) > MAX_SROA_REGS {
        return 0;
    }
    // `decode_jump_target` does not enumerate `Switch` dispatch tables, so skip conservatively.
    if function
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::Switch as u8)
    {
        return 0;
    }

    let cfg_successors = build_cfg_successors(function);
    // Mark PCs with explicit branch/handler incoming edges (not just sequential fallthrough).
    let mut has_non_fallthrough_pred = vec![false; inst_count];
    for (pc, succs) in cfg_successors.iter().enumerate() {
        for &succ in succs {
            if succ != pc + 1 {
                has_non_fallthrough_pred[succ] = true;
            }
        }
    }

    let mut has_destructor_by_vtable: HashMap<u32, bool> = HashMap::new();
    for cls in classes {
        has_destructor_by_vtable.insert(cls.vtable_id, cls.destructor_id.is_some());
    }

    // Track single-definition candidate allocations and basic-block integer constants
    // (for resolving constant tuple element indices in `SetArray` / `GetArray`).
    let mut candidates = [None::<AllocInfo>; MAX_SROA_REGS];
    let mut escaped = [false; MAX_SROA_REGS];
    let mut def_count = [0u16; MAX_SROA_REGS];
    let mut const_i32 = [None::<i32>; MAX_SROA_REGS];
    let mut known_null = [false; MAX_SROA_REGS];

    // Also identify which registers are allocated inside a loop body.
    let mut in_loop = vec![false; inst_count];
    for (pc, inst) in function.instructions.iter().enumerate() {
        if let Some(target_pc) =
            super::bytecode_optimizer::decode_jump_target(*inst, pc, inst_count)
            && target_pc <= pc
        {
            for slot in &mut in_loop[target_pc..=pc] {
                *slot = true;
            }
        }
    }

    // Pass 1a: Collect true single-def allocation candidates across the entire function
    // so reads/writes appearing before `alloc_pc` in textual order are never missed,
    // and `LoadI32` / `LoadNull` definitions are properly counted.
    let mut any_candidate = false;
    for (pc, inst) in function.instructions.iter().enumerate() {
        let Some(op) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            continue;
        };
        if op == OpCode::UnpackCaptures {
            let base = inst.arg_base() as usize;
            let count = inst.arg_count() as usize;
            for reg in base..base.saturating_add(count).min(MAX_SROA_REGS) {
                def_count[reg] = def_count[reg].saturating_add(1);
                if candidates[reg].is_some() {
                    escaped[reg] = true;
                }
            }
        } else if let OpCode::AllocObject = op {
            let dst = inst.dst() as usize;
            let vtable_id = u32::from(inst.src1());
            if dst < MAX_SROA_REGS {
                def_count[dst] = def_count[dst].saturating_add(1);
                let has_dtor = has_destructor_by_vtable
                    .get(&vtable_id)
                    .copied()
                    .unwrap_or(true);
                let in_exception_try = function.exception_handlers.iter().any(|handler| {
                    pc >= handler.try_start_pc as usize
                        && pc < handler.try_end_pc as usize
                        && handler.try_ref_regs.contains(&(dst as u16))
                });
                if def_count[dst] == 1 && !has_dtor && !in_exception_try {
                    candidates[dst] = Some(AllocInfo {
                        alloc_pc: pc,
                        is_tuple: false,
                        tuple_len: 0,
                    });
                    any_candidate = true;
                } else {
                    escaped[dst] = true;
                }
            }
        } else if let OpCode::AllocTuple = op {
            let dst = inst.dst() as usize;
            let tuple_len = inst.src1();
            if dst < MAX_SROA_REGS {
                def_count[dst] = def_count[dst].saturating_add(1);
                let in_exception_try = function.exception_handlers.iter().any(|handler| {
                    pc >= handler.try_start_pc as usize
                        && pc < handler.try_end_pc as usize
                        && handler.try_ref_regs.contains(&(dst as u16))
                });
                if def_count[dst] == 1 && tuple_len <= 16 && !in_exception_try {
                    candidates[dst] = Some(AllocInfo {
                        alloc_pc: pc,
                        is_tuple: true,
                        tuple_len,
                    });
                    any_candidate = true;
                } else {
                    escaped[dst] = true;
                }
            }
        } else {
            for reg in 0..(function.num_registers as usize).min(MAX_SROA_REGS) {
                if instruction_writes_register(inst, reg as u16) {
                    def_count[reg] = def_count[reg].saturating_add(1);
                    if candidates[reg].is_some() {
                        escaped[reg] = true;
                    }
                }
            }
        }
    }

    if !any_candidate {
        return 0;
    }

    // Pass 1b: Mark escapes against the full function-wide candidate set.
    for (pc, inst) in function.instructions.iter().enumerate() {
        if has_non_fallthrough_pred[pc] {
            const_i32 = [None; MAX_SROA_REGS];
            known_null = [false; MAX_SROA_REGS];
        }
        let Some(op) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            continue;
        };
        match op {
            OpCode::LoadI32 => {
                let dst = inst.dst() as usize;
                if dst < MAX_SROA_REGS {
                    const_i32[dst] = Some(inst.imm32_signed());
                    known_null[dst] = false;
                }
            }
            OpCode::LoadNull => {
                let dst = inst.dst() as usize;
                if dst < MAX_SROA_REGS {
                    known_null[dst] = true;
                    const_i32[dst] = None;
                }
            }
            OpCode::AllocObject | OpCode::AllocTuple => {
                let dst = inst.dst() as usize;
                if dst < MAX_SROA_REGS {
                    const_i32[dst] = None;
                    known_null[dst] = false;
                }
            }
            OpCode::GetField | OpCode::GetFieldI32 | OpCode::GetFieldF64 => {
                let dst = inst.dst() as usize;
                let base = inst.src1() as usize;
                if base < MAX_SROA_REGS && candidates[base].is_some_and(|info| info.is_tuple) {
                    escaped[base] = true;
                }
                if dst < MAX_SROA_REGS {
                    const_i32[dst] = None;
                    known_null[dst] = false;
                }
            }
            OpCode::SetField | OpCode::SetFieldI32 | OpCode::SetFieldF64 => {
                let val = inst.dst() as usize;
                let base = inst.src1() as usize;
                let flags = inst.flags();
                let is_weak = op == OpCode::SetField
                    && (flags & solix_common::bytecode::instruction::FLAG_WEAK) != 0;
                let is_move = op == OpCode::SetField
                    && (flags & solix_common::bytecode::instruction::FLAG_MOVE) != 0;
                let field_tag = (flags >> 1) & 0x0F;
                let is_ref_or_untagged_field =
                    op == OpCode::SetField && (field_tag == 0 || field_tag == 12);
                let is_ref_val =
                    op == OpCode::SetField && function.reference_registers.contains(&(val as u16));
                // Storing a candidate into another object field escapes it.
                if val < MAX_SROA_REGS && candidates[val].is_some() {
                    escaped[val] = true;
                }
                if base < MAX_SROA_REGS
                    && (is_move
                        || is_weak
                        || is_ref_val
                        || is_ref_or_untagged_field
                        || candidates[base].is_some_and(|info| info.is_tuple))
                {
                    escaped[base] = true;
                }
            }
            OpCode::GetTuple => {
                let dst = inst.dst() as usize;
                let base = inst.src1() as usize;
                let idx = inst.src2();
                if base < MAX_SROA_REGS
                    && let Some(info) = candidates[base]
                    && (!info.is_tuple || idx >= info.tuple_len)
                {
                    escaped[base] = true;
                }
                if dst < MAX_SROA_REGS {
                    const_i32[dst] = None;
                    known_null[dst] = false;
                }
            }
            OpCode::SetArray => {
                let base = inst.dst() as usize;
                let idx_reg = inst.src1() as usize;
                let val_reg = inst.src2() as usize;
                if val_reg < MAX_SROA_REGS && candidates[val_reg].is_some() {
                    escaped[val_reg] = true;
                }
                if base < MAX_SROA_REGS
                    && let Some(info) = candidates[base]
                {
                    let is_ref_store =
                        (inst.flags() & solix_common::bytecode::instruction::FLAG_MOVE) != 0
                            || function.reference_registers.contains(&(val_reg as u16))
                            || ((inst.flags() >> 1) & 0x0F) == 12
                            || ((inst.flags() >> 1) & 0x0F) == 0;
                    let idx_ok = info.is_tuple
                        && !is_ref_store
                        && idx_reg < MAX_SROA_REGS
                        && const_i32[idx_reg].is_some_and(|idx_val| {
                            idx_val >= 0 && (idx_val as u16) < info.tuple_len
                        });
                    if !idx_ok {
                        escaped[base] = true;
                    }
                }
            }
            OpCode::GetArray => {
                let dst = inst.dst() as usize;
                let base = inst.src1() as usize;
                let idx_reg = inst.src2() as usize;
                if base < MAX_SROA_REGS
                    && let Some(info) = candidates[base]
                {
                    let idx_ok = info.is_tuple
                        && idx_reg < MAX_SROA_REGS
                        && const_i32[idx_reg].is_some_and(|idx_val| {
                            idx_val >= 0 && (idx_val as u16) < info.tuple_len
                        });
                    if !idx_ok {
                        escaped[base] = true;
                    }
                }
                if dst < MAX_SROA_REGS {
                    const_i32[dst] = None;
                    known_null[dst] = false;
                }
            }
            OpCode::IncRef | OpCode::DecRef => {
                // Safe no-op on scalarized non-escaping allocations (dominance verified below).
            }
            OpCode::EqRef | OpCode::NeqRef => {
                let dst = inst.dst() as usize;
                let s1 = inst.src1() as usize;
                let s2 = inst.src2() as usize;
                let s1_is_cand = s1 < MAX_SROA_REGS && candidates[s1].is_some();
                let s2_is_cand = s2 < MAX_SROA_REGS && candidates[s2].is_some();
                if s1_is_cand && !(s2 < MAX_SROA_REGS && known_null[s2]) {
                    escaped[s1] = true;
                }
                if s2_is_cand && !(s1 < MAX_SROA_REGS && known_null[s1]) {
                    escaped[s2] = true;
                }
                if dst < MAX_SROA_REGS {
                    const_i32[dst] = None;
                    known_null[dst] = false;
                }
            }
            _ => {
                // Any other read of a candidate escapes it.
                for reg in 0..MAX_SROA_REGS {
                    if candidates[reg].is_some()
                        && !escaped[reg]
                        && instruction_reads_register(inst, reg as u16)
                    {
                        escaped[reg] = true;
                    }
                }
                // Any other write to a register invalidates per-block constant/null tracking.
                for reg in 0..(function.num_registers as usize).min(MAX_SROA_REGS) {
                    if instruction_writes_register(inst, reg as u16) {
                        const_i32[reg] = None;
                        known_null[reg] = false;
                    }
                }
            }
        }
        // Reset per-block constant/null tracking on control-flow boundaries.
        if is_control_flow_boundary(op) {
            const_i32 = [None; MAX_SROA_REGS];
            known_null = [false; MAX_SROA_REGS];
        }
    }

    // Collect non-escaping candidates and check register budget.
    let mut eligible = [false; MAX_SROA_REGS];
    let mut any_eligible = false;
    for reg in 0..MAX_SROA_REGS {
        if let Some(info) = candidates[reg]
            && !escaped[reg]
            && def_count[reg] == 1
        {
            // Conservative: if a candidate is allocated inside a loop and referenced outside it,
            // skip SROA for safety.
            if in_loop[info.alloc_pc]
                && function.instructions.iter().enumerate().any(|(pc, inst)| {
                    !in_loop[pc]
                        && pc != info.alloc_pc
                        && instruction_reads_register(inst, reg as u16)
                })
            {
                continue;
            }
            // Require `info.alloc_pc` to strictly dominate every reachable read of `reg`
            // so a branch-local allocation can never overwrite or bypass a merge-point read.
            let reachable_without_alloc =
                compute_reachable_without_pc(&cfg_successors, info.alloc_pc);
            if function.instructions.iter().enumerate().any(|(pc, inst)| {
                pc != info.alloc_pc
                    && reachable_without_alloc[pc]
                    && instruction_reads_register(inst, reg as u16)
            }) {
                continue;
            }
            eligible[reg] = true;
            any_eligible = true;
        }
    }
    if !any_eligible {
        return 0;
    }

    // Map `(cand_reg, field_offset_or_tuple_idx) -> scalar_reg`.
    let mut field_to_reg: HashMap<(u16, u16), u16> = HashMap::new();
    let mut next_free_reg = function.num_registers as usize;
    let mut const_i32_pass2 = [None::<i32>; MAX_SROA_REGS];
    let mut ref_scalar_regs: Vec<u16> = Vec::new();
    let mut eliminated = 0usize;

    // Pre-assign scalar registers so we can abort cleanly if frame budget is exceeded.
    for (pc, inst) in function.instructions.iter().enumerate() {
        if has_non_fallthrough_pred[pc] {
            const_i32_pass2 = [None; MAX_SROA_REGS];
        }
        let Some(op) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            continue;
        };
        if op == OpCode::LoadI32 && (inst.dst() as usize) < MAX_SROA_REGS {
            const_i32_pass2[inst.dst() as usize] = Some(inst.imm32_signed());
        } else if op != OpCode::SetArray
            && op != OpCode::GetArray
            && op != OpCode::IncRef
            && op != OpCode::DecRef
        {
            for (reg, slot) in const_i32_pass2
                .iter_mut()
                .enumerate()
                .take((function.num_registers as usize).min(MAX_SROA_REGS))
            {
                if instruction_writes_register(inst, reg as u16) {
                    *slot = None;
                }
            }
        }
        let key_opt = match op {
            OpCode::GetField | OpCode::GetFieldI32 | OpCode::GetFieldF64 => {
                let base_reg = inst.src1();
                if (base_reg as usize) < MAX_SROA_REGS && eligible[base_reg as usize] {
                    Some((base_reg, inst.src2()))
                } else {
                    None
                }
            }
            OpCode::SetField | OpCode::SetFieldI32 | OpCode::SetFieldF64 => {
                let base_reg = inst.src1();
                if (base_reg as usize) < MAX_SROA_REGS && eligible[base_reg as usize] {
                    Some((base_reg, inst.src2()))
                } else {
                    None
                }
            }
            OpCode::GetTuple => {
                let base_reg = inst.src1();
                if (base_reg as usize) < MAX_SROA_REGS && eligible[base_reg as usize] {
                    Some((base_reg, inst.src2()))
                } else {
                    None
                }
            }
            OpCode::SetArray => {
                let base_reg = inst.dst();
                let idx_r = inst.src1() as usize;
                if (base_reg as usize) < MAX_SROA_REGS
                    && eligible[base_reg as usize]
                    && idx_r < MAX_SROA_REGS
                    && let Some(idx_val) = const_i32_pass2[idx_r]
                {
                    Some((base_reg, idx_val as u16))
                } else {
                    None
                }
            }
            OpCode::GetArray => {
                let base_reg = inst.src1();
                let idx_r = inst.src2() as usize;
                if (base_reg as usize) < MAX_SROA_REGS
                    && eligible[base_reg as usize]
                    && idx_r < MAX_SROA_REGS
                    && let Some(idx_val) = const_i32_pass2[idx_r]
                {
                    Some((base_reg, idx_val as u16))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((base_reg, off)) = key_opt
            && !field_to_reg.contains_key(&(base_reg, off))
        {
            if next_free_reg >= MAX_SROA_FRAME_REGS {
                eligible[base_reg as usize] = false;
                continue;
            }
            let s_reg = next_free_reg as u16;
            next_free_reg += 1;
            field_to_reg.insert((base_reg, off), s_reg);
            if op == OpCode::SetField
                && (inst.flags() & solix_common::bytecode::instruction::FLAG_MOVE) != 0
            {
                // Moved reference into scalarized field: keep ownership tracked.
                ref_scalar_regs.push(s_reg);
            }
        }
        if is_control_flow_boundary(op) {
            const_i32_pass2 = [None; MAX_SROA_REGS];
        }
    }

    // Pass 2: Rewrite allocations and field/tuple accesses in place.
    const_i32_pass2 = [None; MAX_SROA_REGS];
    let mut known_null_pass2 = [false; MAX_SROA_REGS];
    for (pc, inst) in function.instructions.iter_mut().enumerate() {
        if has_non_fallthrough_pred[pc] {
            const_i32_pass2 = [None; MAX_SROA_REGS];
            known_null_pass2 = [false; MAX_SROA_REGS];
        }
        let Some(op) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            continue;
        };
        match op {
            OpCode::LoadI32 if (inst.dst() as usize) < MAX_SROA_REGS => {
                const_i32_pass2[inst.dst() as usize] = Some(inst.imm32_signed());
                known_null_pass2[inst.dst() as usize] = false;
            }
            OpCode::LoadNull if (inst.dst() as usize) < MAX_SROA_REGS => {
                known_null_pass2[inst.dst() as usize] = true;
                const_i32_pass2[inst.dst() as usize] = None;
            }
            OpCode::AllocObject | OpCode::AllocTuple
                if (inst.dst() as usize) < MAX_SROA_REGS && eligible[inst.dst() as usize] =>
            {
                let dst = inst.dst() as usize;
                const_i32_pass2[dst] = None;
                known_null_pass2[dst] = false;
                *inst = Instruction::format_a(OpCode::Nop, 0, 0, 0, 0);
                eliminated += 1;
            }
            OpCode::IncRef | OpCode::DecRef
                if (inst.dst() as usize) < MAX_SROA_REGS && eligible[inst.dst() as usize] =>
            {
                *inst = Instruction::format_a(OpCode::Nop, 0, 0, 0, 0);
            }
            OpCode::EqRef | OpCode::NeqRef => {
                let dst = inst.dst() as usize;
                let s1 = inst.src1() as usize;
                let s2 = inst.src2() as usize;
                let is_cand_null = (s1 < MAX_SROA_REGS
                    && eligible[s1]
                    && s2 < MAX_SROA_REGS
                    && known_null_pass2[s2])
                    || (s2 < MAX_SROA_REGS
                        && eligible[s2]
                        && s1 < MAX_SROA_REGS
                        && known_null_pass2[s1]);
                if is_cand_null {
                    let result_bool = u32::from(op == OpCode::NeqRef);
                    *inst = Instruction::format_b(OpCode::LoadBool, 0, inst.dst(), result_bool);
                }
                if dst < MAX_SROA_REGS {
                    const_i32_pass2[dst] = None;
                    known_null_pass2[dst] = false;
                }
            }
            OpCode::GetField | OpCode::GetFieldI32 | OpCode::GetFieldF64
                if (inst.src1() as usize) < MAX_SROA_REGS && eligible[inst.src1() as usize] =>
            {
                let dst = inst.dst() as usize;
                if let Some(&s_reg) = field_to_reg.get(&(inst.src1(), inst.src2())) {
                    *inst = Instruction::format_a(OpCode::Mov, 0, inst.dst(), s_reg, 0);
                }
                if dst < MAX_SROA_REGS {
                    const_i32_pass2[dst] = None;
                    known_null_pass2[dst] = false;
                }
            }
            OpCode::SetField | OpCode::SetFieldI32 | OpCode::SetFieldF64
                if (inst.src1() as usize) < MAX_SROA_REGS && eligible[inst.src1() as usize] =>
            {
                if let Some(&s_reg) = field_to_reg.get(&(inst.src1(), inst.src2())) {
                    *inst = Instruction::format_a(OpCode::Mov, 0, s_reg, inst.dst(), 0);
                }
            }
            OpCode::GetTuple
                if (inst.src1() as usize) < MAX_SROA_REGS && eligible[inst.src1() as usize] =>
            {
                let dst = inst.dst() as usize;
                if let Some(&s_reg) = field_to_reg.get(&(inst.src1(), inst.src2())) {
                    *inst = Instruction::format_a(OpCode::Mov, 0, inst.dst(), s_reg, 0);
                }
                if dst < MAX_SROA_REGS {
                    const_i32_pass2[dst] = None;
                    known_null_pass2[dst] = false;
                }
            }
            OpCode::SetArray
                if (inst.dst() as usize) < MAX_SROA_REGS && eligible[inst.dst() as usize] =>
            {
                let idx_r = inst.src1() as usize;
                if idx_r < MAX_SROA_REGS
                    && let Some(idx_val) = const_i32_pass2[idx_r]
                    && let Some(&s_reg) = field_to_reg.get(&(inst.dst(), idx_val as u16))
                {
                    *inst = Instruction::format_a(OpCode::Mov, 0, s_reg, inst.src2(), 0);
                }
            }
            OpCode::GetArray
                if (inst.src1() as usize) < MAX_SROA_REGS && eligible[inst.src1() as usize] =>
            {
                let dst = inst.dst() as usize;
                let idx_r = inst.src2() as usize;
                if idx_r < MAX_SROA_REGS
                    && let Some(idx_val) = const_i32_pass2[idx_r]
                    && let Some(&s_reg) = field_to_reg.get(&(inst.src1(), idx_val as u16))
                {
                    *inst = Instruction::format_a(OpCode::Mov, 0, inst.dst(), s_reg, 0);
                }
                if dst < MAX_SROA_REGS {
                    const_i32_pass2[dst] = None;
                    known_null_pass2[dst] = false;
                }
            }
            _ => {
                for reg in 0..(function.num_registers as usize).min(MAX_SROA_REGS) {
                    if instruction_writes_register(inst, reg as u16) {
                        const_i32_pass2[reg] = None;
                        known_null_pass2[reg] = false;
                    }
                }
                if is_control_flow_boundary(op) {
                    const_i32_pass2 = [None; MAX_SROA_REGS];
                    known_null_pass2 = [false; MAX_SROA_REGS];
                }
            }
        }
    }

    if eliminated > 0 {
        function.num_registers = function.num_registers.max(next_free_reg as u16);
        function
            .reference_registers
            .retain(|&reg| (reg as usize) >= MAX_SROA_REGS || !eligible[reg as usize]);
        for s_reg in ref_scalar_regs {
            if !function.reference_registers.contains(&s_reg) {
                function.reference_registers.push(s_reg);
            }
        }
    }
    eliminated
}
