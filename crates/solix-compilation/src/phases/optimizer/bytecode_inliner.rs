//! Post-emission, post-link bytecode inliner (cross-library LTO).
//!
//! Runs immediately after static linking (`reachability.rs`) so small local and
//! statically imported dependency functions (including multi-return bodies and
//! closed-world devirtualized `CALL_VIRTUAL_DIRECT` methods) are inlined before
//! bytecode SROA, RLE, LICM, `FOR_LOOP_I32` fusion, and dead ARC cleanup.

#![forbid(unsafe_code)]

use super::bytecode_optimizer::{
    apply_pc_relocation, decode_jump_target, instruction_writes_register, relocate_jump_instruction,
};
use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
use solix_common::diagnostics::EmissionError;
use std::collections::{HashMap, HashSet};

/// Always-inline threshold (instruction count) matching the plan cost model.
const ALWAYS_INLINE_MAX_INSTS: usize = 12;
/// Loop-hot inline threshold (instruction count) for call sites inside loops.
const LOOP_HOT_INLINE_MAX_INSTS: usize = 35;
/// Maximum combined register frame size after inlining (`<= 200` leaves headroom under `u8`).
const MAX_CALLER_FRAME_REGS: usize = 200;
/// Absolute upper bound on a single caller's instruction count after inlining.
const MAX_CALLER_INSTS: usize = 1024;
/// Number of bottom-up inlining passes so leaf helpers compose into medium helpers.
const MAX_INLINE_PASSES: usize = 2;

/// Precomputed eligibility summary for a candidate callee function.
struct CalleeSummary {
    mutated_params_mask: u64,
    has_calls_or_windows: bool,
    has_static_relative_access: bool,
    has_throw: bool,
    can_zero_copy_params: bool,
    always_derefs_this: bool,
    this_field_probe: Option<(OpCode, u8, u16)>,
}

/// Runs post-emission cross-library bytecode inlining across `program.functions`.
///
/// Returns the total number of call sites inlined.
pub(super) fn inline_bytecode_program(
    program: &mut BinaryProgram,
    inline_threshold: usize,
) -> Result<usize, EmissionError> {
    if inline_threshold == 0 || program.functions.len() < 2 {
        return Ok(0);
    }

    let overridden_virtual_targets = collect_overridden_vtable_targets(&program.classes);
    let mut total_inlined = 0usize;

    for _pass in 0..MAX_INLINE_PASSES {
        // Snapshot candidate summaries once per pass so reads never alias mutable callers.
        let func_count = program.functions.len();
        let mut summaries: Vec<Option<CalleeSummary>> = Vec::with_capacity(func_count);
        for func in &program.functions {
            summaries.push(analyze_callee(func));
        }

        let snapshot: Vec<CompiledFunction> = program.functions.clone();
        let mut pass_inlined = 0usize;

        for (caller_id, caller) in program.functions.iter_mut().enumerate() {
            if caller.instructions.is_empty() || caller.instructions.len() > MAX_CALLER_INSTS {
                continue;
            }
            if is_non_inlinable_caller(&caller.symbol) {
                continue;
            }
            let count = inline_into_caller(
                caller_id,
                caller,
                &snapshot,
                &summaries,
                &overridden_virtual_targets,
            )?;
            pass_inlined += count;
        }

        total_inlined += pass_inlined;
        if pass_inlined == 0 {
            break;
        }
    }

    Ok(total_inlined)
}

fn is_non_inlinable_caller(symbol: &str) -> bool {
    symbol == "@init"
        || symbol.ends_with("::@init")
        || symbol == "<module_init>"
        || symbol.ends_with("::<module_init>")
}

fn is_forbidden_callee_symbol(symbol: &str) -> bool {
    symbol == "@init"
        || symbol.ends_with("::@init")
        || symbol == "<module_init>"
        || symbol.ends_with("::<module_init>")
        || symbol == "main"
        || symbol.ends_with("::main")
}

/// Computes the closed-world set of concrete vtable target function IDs that are
/// overridden by at least one subclass in `classes`.
fn collect_overridden_vtable_targets(
    classes: &[solix_common::bytecode::CompiledClass],
) -> HashSet<u32> {
    let mut class_by_id: HashMap<u32, &solix_common::bytecode::CompiledClass> =
        HashMap::with_capacity(classes.len());
    for cls in classes {
        class_by_id.insert(cls.vtable_id, cls);
    }

    let mut overridden = HashSet::new();
    let mut visited = HashSet::new();
    for child in classes {
        visited.clear();
        let mut base_opt = child.base_vtable_id;
        while let Some(base_id) = base_opt
            && visited.insert(base_id)
        {
            let Some(base) = class_by_id.get(&base_id) else {
                break;
            };
            for (slot, &base_fn) in base.vtable.iter().enumerate() {
                if base_fn == u32::MAX {
                    continue;
                }
                if let Some(&child_fn) = child.vtable.get(slot)
                    && child_fn != base_fn
                    && child_fn != u32::MAX
                {
                    overridden.insert(base_fn);
                }
            }
            base_opt = base.base_vtable_id;
        }
    }
    overridden
}

/// Analyzes a function with a strict allowlist of remappable opcodes.
/// Returns `None` if the function is ineligible for bytecode inlining.
fn analyze_callee(func: &CompiledFunction) -> Option<CalleeSummary> {
    if (func.attr_flags & solix_common::bytecode::ATTR_FLAG_NO_INLINE) != 0 {
        return None;
    }
    let max_insts = if (func.attr_flags & solix_common::bytecode::ATTR_FLAG_INLINE) != 0 {
        128
    } else {
        LOOP_HOT_INLINE_MAX_INSTS
    };
    if func.instructions.is_empty()
        || func.instructions.len() > max_insts
        || !func.exception_handlers.is_empty()
        || is_forbidden_callee_symbol(&func.symbol)
        || func.num_registers as usize > 128
    {
        return None;
    }

    let mut mutated_params_mask = 0u64;
    let mut has_calls_or_windows = false;
    let mut has_static_relative_access = false;
    let mut has_throw = false;
    let mut param_has_arc_or_move = false;
    let param_count = func.param_count;

    for (pc, inst) in func.instructions.iter().enumerate() {
        let op = OpCode::from_raw_u8(inst.raw_opcode())?;
        if !is_safely_remappable_opcode(op) {
            return None;
        }
        // Only allow internal jumps inside the callee's own instruction range.
        if decode_jump_target(*inst, pc, func.instructions.len())
            .is_some_and(|target| target > func.instructions.len())
        {
            return None;
        }
        match op {
            OpCode::CallDirect
            | OpCode::CallVirtual
            | OpCode::CallVirtualDirect
            | OpCode::CallInterface
            | OpCode::CallSymbol
            | OpCode::CallExtern
            | OpCode::CallCallable
            | OpCode::CallNativeDirect
            | OpCode::AllocArray
            | OpCode::PackClosure => {
                has_calls_or_windows = true;
            }
            OpCode::GetStatic
            | OpCode::SetStatic
            | OpCode::GetStaticDirect
            | OpCode::SetStaticDirect => {
                has_static_relative_access = true;
            }
            OpCode::IncRef | OpCode::DecRef => {
                if inst.dst() < param_count {
                    param_has_arc_or_move = true;
                }
            }
            OpCode::SetField => {
                if (inst.flags() & solix_common::bytecode::instruction::FLAG_MOVE) != 0
                    && inst.dst() < param_count
                {
                    param_has_arc_or_move = true;
                }
            }
            OpCode::SetArray
                if (inst.flags() & solix_common::bytecode::instruction::FLAG_MOVE) != 0
                    && inst.src2() < param_count =>
            {
                param_has_arc_or_move = true;
            }
            OpCode::Throw => {
                has_throw = true;
                // Avoid zero-copy aliasing a parameter into Throw so execute_throw_with_ownership
                // never clears a caller local register that might still be referenced on catch.
                if inst.dst() < param_count {
                    param_has_arc_or_move = true;
                }
            }
            _ => {}
        }
        for param_idx in 0..param_count.min(64) {
            if instruction_writes_register(inst, param_idx) {
                mutated_params_mask |= 1u64 << param_idx;
            }
        }
    }

    if solix_common::is_ctor_symbol(&func.symbol) && mutated_params_mask != 0 {
        return None;
    }

    let can_zero_copy_params =
        !has_calls_or_windows && !param_has_arc_or_move && (param_count as usize) <= 64;

    // Track whether `this` (param 0) is unconditionally dereferenced in the entry block,
    // or record a valid field load on `this` inside the callee to use as a null-trap probe.
    let mut always_derefs_this = false;
    let mut this_field_probe: Option<(OpCode, u8, u16)> = None;
    if param_count > 0 {
        let mut straight_line = true;
        let mut param0_written = false;
        for inst in &func.instructions {
            let Some(op) = OpCode::from_raw_u8(inst.raw_opcode()) else {
                break;
            };
            if !param0_written
                && matches!(
                    op,
                    OpCode::GetField | OpCode::GetFieldI32 | OpCode::GetFieldF64
                )
                && inst.src1() == 0
                && inst.src2() >= 8
            {
                if this_field_probe.is_none() {
                    this_field_probe = Some((op, inst.flags(), inst.src2()));
                }
                if straight_line {
                    always_derefs_this = true;
                }
            } else if straight_line
                && !param0_written
                && matches!(
                    op,
                    OpCode::SetField | OpCode::SetFieldI32 | OpCode::SetFieldF64
                )
                && inst.src1() == 0
            {
                always_derefs_this = true;
            }
            if matches!(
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
                    | OpCode::Return
                    | OpCode::ReturnValue
                    | OpCode::Throw
                    | OpCode::CallDirect
                    | OpCode::CallVirtualDirect
            ) {
                straight_line = false;
            }
            if instruction_writes_register(inst, 0) {
                param0_written = true;
            }
        }
    }

    Some(CalleeSummary {
        mutated_params_mask,
        has_calls_or_windows,
        has_static_relative_access,
        has_throw,
        can_zero_copy_params,
        always_derefs_this,
        this_field_probe,
    })
}

/// Strict allowlist of opcodes whose register operands and jump offsets are
/// completely verified for safe inlining remapping.
fn is_safely_remappable_opcode(op: OpCode) -> bool {
    matches!(
        op,
        OpCode::Nop
            | OpCode::Mov
            | OpCode::LoadI32
            | OpCode::LoadI64
            | OpCode::LoadF64
            | OpCode::LoadBool
            | OpCode::LoadNull
            | OpCode::LoadConst
            | OpCode::AddI32
            | OpCode::SubI32
            | OpCode::MulI32
            | OpCode::DivI32
            | OpCode::ModI32
            | OpCode::NegI32
            | OpCode::AddI32Imm
            | OpCode::SubI32Imm
            | OpCode::MulI32Imm
            | OpCode::AddI64
            | OpCode::SubI64
            | OpCode::MulI64
            | OpCode::DivI64
            | OpCode::ModI64
            | OpCode::NegI64
            | OpCode::AddF64
            | OpCode::SubF64
            | OpCode::MulF64
            | OpCode::DivF64
            | OpCode::NegF64
            | OpCode::AddF64Imm
            | OpCode::SubF64Imm
            | OpCode::MulF64Imm
            | OpCode::Band
            | OpCode::Bor
            | OpCode::Bxor
            | OpCode::Bnot
            | OpCode::Shl
            | OpCode::Shr
            | OpCode::EqI32
            | OpCode::NeqI32
            | OpCode::LtI32
            | OpCode::LteI32
            | OpCode::GtI32
            | OpCode::GteI32
            | OpCode::EqI64
            | OpCode::NeqI64
            | OpCode::LtI64
            | OpCode::LteI64
            | OpCode::GtI64
            | OpCode::GteI64
            | OpCode::EqF64
            | OpCode::NeqF64
            | OpCode::LtF64
            | OpCode::LteF64
            | OpCode::GtF64
            | OpCode::GteF64
            | OpCode::EqRef
            | OpCode::NeqRef
            | OpCode::Not
            | OpCode::ConvIToF
            | OpCode::ConvFToI
            | OpCode::CastCheck
            | OpCode::Instanceof
            | OpCode::AllocObject
            | OpCode::AllocTuple
            | OpCode::GetField
            | OpCode::SetField
            | OpCode::GetFieldI32
            | OpCode::SetFieldI32
            | OpCode::GetFieldF64
            | OpCode::SetFieldF64
            | OpCode::GetArray
            | OpCode::SetArray
            | OpCode::ArrayLength
            | OpCode::GetStatic
            | OpCode::SetStatic
            | OpCode::GetStaticDirect
            | OpCode::SetStaticDirect
            | OpCode::GetStaticGlobal
            | OpCode::SetStaticGlobal
            | OpCode::IncRef
            | OpCode::DecRef
            | OpCode::Jump
            | OpCode::JumpIfTrue
            | OpCode::JumpIfFalse
            | OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32
            | OpCode::JumpIfI32Imm
            | OpCode::Return
            | OpCode::ReturnValue
            | OpCode::Throw
            | OpCode::CallDirect
            | OpCode::CallVirtualDirect
    )
}

/// Computes a per-PC bitmap marking whether each PC is enclosed by any backward jump.
fn compute_in_loop_pcs(func: &CompiledFunction) -> Vec<bool> {
    let inst_count = func.instructions.len();
    let mut in_loop = vec![false; inst_count];
    for (pc, inst) in func.instructions.iter().enumerate() {
        if let Some(target_pc) = decode_jump_target(*inst, pc, inst_count)
            && target_pc <= pc
        {
            for slot in &mut in_loop[target_pc..=pc] {
                *slot = true;
            }
        }
    }
    in_loop
}

/// Computes the set of basic-block-local registers provably non-null at each PC so
/// `CallVirtualDirect` inlining never drops a `NullReferenceAccess` trap on a nullable receiver.
fn compute_non_null_at_call(instructions: &[Instruction]) -> Vec<HashSet<u16>> {
    let inst_count = instructions.len();
    let mut jump_targets = vec![false; inst_count];
    for (pc, inst) in instructions.iter().enumerate() {
        if let Some(target) = decode_jump_target(*inst, pc, inst_count)
            && target < inst_count
        {
            jump_targets[target] = true;
        }
    }
    let mut non_null: HashSet<u16> = HashSet::new();
    let mut snapshots = Vec::with_capacity(inst_count);
    for (pc, inst) in instructions.iter().enumerate() {
        if pc > 0 && jump_targets[pc] {
            non_null.clear();
        }
        let op = OpCode::from_raw_u8(inst.raw_opcode());
        if matches!(op, Some(OpCode::CallVirtualDirect)) {
            snapshots.push(non_null.clone());
        } else {
            snapshots.push(HashSet::new());
        }
        match op {
            Some(
                OpCode::AllocObject | OpCode::AllocArray | OpCode::AllocTuple | OpCode::PackClosure,
            ) => {
                non_null.insert(inst.dst());
            }
            Some(OpCode::Mov) => {
                if non_null.contains(&inst.src1()) {
                    non_null.insert(inst.dst());
                } else {
                    non_null.remove(&inst.dst());
                }
            }
            Some(
                OpCode::CallDirect
                | OpCode::CallVirtual
                | OpCode::CallVirtualDirect
                | OpCode::CallInterface
                | OpCode::CallSymbol
                | OpCode::CallExtern
                | OpCode::CallCallable
                | OpCode::CallNativeDirect,
            ) => {
                non_null.remove(&inst.call_dst());
            }
            Some(OpCode::Jump | OpCode::Return | OpCode::ReturnValue | OpCode::Throw) => {
                non_null.clear();
            }
            Some(OpCode::UnpackCaptures) => {
                let base = inst.arg_base();
                for offset in 0..u16::from(inst.arg_count()) {
                    non_null.remove(&base.saturating_add(offset));
                }
            }
            Some(OpCode::IncRef | OpCode::DecRef | OpCode::Nop) => {}
            _ => {
                non_null.remove(&inst.dst());
            }
        }
    }
    snapshots
}

fn inline_into_caller(
    caller_id: usize,
    caller: &mut CompiledFunction,
    snapshot: &[CompiledFunction],
    summaries: &[Option<CalleeSummary>],
    overridden_virtual_targets: &HashSet<u32>,
) -> Result<usize, EmissionError> {
    let orig_len = caller.instructions.len();
    if caller
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::Switch as u8)
    {
        return Ok(0);
    }
    let in_loop_pcs = compute_in_loop_pcs(caller);
    let non_null_at_call = compute_non_null_at_call(&caller.instructions);
    let growth_cap = orig_len.saturating_mul(2).clamp(64, MAX_CALLER_INSTS);

    let mut rebuilt: Vec<(Instruction, Option<usize>)> = Vec::with_capacity(orig_len + 16);
    let mut old_pc_to_new_pc = vec![u32::MAX; orig_len + 1];
    let mut next_free_reg = caller.num_registers as usize;
    let mut inlined_count = 0usize;
    let mut new_ref_regs: Vec<u16> = Vec::new();

    for (old_pc, &inst) in caller.instructions.iter().enumerate() {
        old_pc_to_new_pc[old_pc] = rebuilt.len() as u32;
        let raw_op = inst.raw_opcode();
        let is_direct = raw_op == OpCode::CallDirect as u8;
        let is_virtual_direct = raw_op == OpCode::CallVirtualDirect as u8;

        if is_direct || is_virtual_direct {
            let target_id = inst.call_target() as usize;
            let callee_ok = target_id != caller_id
                && target_id < snapshot.len()
                && (!is_virtual_direct
                    || !overridden_virtual_targets.contains(&(target_id as u32)));
            if callee_ok && let Some(summary) = summaries[target_id].as_ref() {
                let callee = &snapshot[target_id];
                let callee_len = callee.instructions.len();
                let arg_count = inst.arg_count() as usize;
                let arg_base = inst.arg_base();
                let call_dst = inst.call_dst();
                let receiver_known_non_null = !is_virtual_direct
                    || summary.always_derefs_this
                    || (arg_count > 0 && non_null_at_call[old_pc].contains(&arg_base));
                let null_probe_opt = if !receiver_known_non_null && arg_count > 0 {
                    summary.this_field_probe
                } else {
                    None
                };
                if !receiver_known_non_null && null_probe_opt.is_none() {
                    // Cannot preserve `NullReferenceAccess` without a valid field probe on `this`.
                    let caller_target = decode_jump_target(inst, old_pc, orig_len);
                    rebuilt.push((inst, caller_target));
                    continue;
                }
                let extra_null_regs = usize::from(null_probe_opt.is_some());
                let cost_ok = callee_len <= ALWAYS_INLINE_MAX_INSTS
                    || (callee_len <= LOOP_HOT_INLINE_MAX_INSTS && in_loop_pcs[old_pc])
                    || ((callee.attr_flags & solix_common::bytecode::ATTR_FLAG_INLINE) != 0);
                let static_ok = !summary.has_static_relative_access
                    || callee.static_base_offset == caller.static_base_offset;
                let arity_ok = arg_count == callee.param_count as usize;
                let frame_ok = next_free_reg + callee.num_registers as usize + extra_null_regs
                    <= MAX_CALLER_FRAME_REGS;
                let growth_ok = rebuilt.len() + callee_len + 4 + extra_null_regs <= growth_cap;
                // If the callee can throw/trap and holds its own owned ref registers, skip inlining
                // inside a caller try block so catch unwinding cannot leak callee-owned locals.
                let callee_may_trap = summary.has_throw
                    || callee.instructions.iter().any(|callee_inst| {
                        matches!(
                            OpCode::from_raw_u8(callee_inst.raw_opcode()),
                            Some(
                                OpCode::DivI32
                                    | OpCode::ModI32
                                    | OpCode::DivI64
                                    | OpCode::ModI64
                                    | OpCode::GetField
                                    | OpCode::SetField
                                    | OpCode::GetFieldI32
                                    | OpCode::SetFieldI32
                                    | OpCode::GetFieldF64
                                    | OpCode::SetFieldF64
                                    | OpCode::GetArray
                                    | OpCode::SetArray
                                    | OpCode::ArrayLength
                                    | OpCode::CastCheck
                                    | OpCode::CallDirect
                                    | OpCode::CallVirtualDirect
                                    | OpCode::CallSymbol
                                    | OpCode::CallExtern
                            )
                        )
                    });
                let throw_ok = !callee_may_trap
                    || callee.reference_registers.is_empty()
                    || !caller.exception_handlers.iter().any(|handler| {
                        old_pc >= handler.try_start_pc as usize
                            && old_pc < handler.try_end_pc as usize
                    });

                if cost_ok && static_ok && arity_ok && frame_ok && growth_ok && throw_ok {
                    // Build register mapping table for this callee instance.
                    let base = next_free_reg as u16;
                    if let Some((probe_op, probe_flags, probe_offset)) = null_probe_opt {
                        let null_check_reg = base + callee.num_registers;
                        // Reuse a verified field load from `this` to trap `NullReferenceAccess`.
                        // `OpCode::GetField` returns a borrowed reference (no `IncRef`), so do NOT
                        // emit `DecRef` or add `null_check_reg` to `new_ref_regs`.
                        rebuilt.push((
                            Instruction::format_a(
                                probe_op,
                                probe_flags,
                                null_check_reg,
                                arg_base,
                                probe_offset,
                            ),
                            None,
                        ));
                    }
                    let mut reg_map = [0u16; 256];
                    let callee_reg_count = callee.num_registers as usize;
                    for (reg_idx, slot) in reg_map
                        .iter_mut()
                        .enumerate()
                        .take(callee_reg_count.min(256))
                    {
                        *slot = base + reg_idx as u16;
                    }

                    // Zero-copy unmutated parameters for pure leaf callees.
                    let mut copied_params = Vec::new();
                    for (param_idx, slot) in reg_map.iter_mut().enumerate().take(arg_count) {
                        let caller_arg = arg_base + param_idx as u16;
                        let is_mutated = param_idx < 64
                            && (summary.mutated_params_mask & (1u64 << param_idx)) != 0;
                        if summary.can_zero_copy_params && !is_mutated {
                            *slot = caller_arg;
                        } else {
                            let dst_param = base + param_idx as u16;
                            *slot = dst_param;
                            copied_params.push((dst_param, caller_arg, param_idx as u16));
                        }
                    }

                    // Emit parameter copies (and IncRef for copied ref params).
                    for (dst_param, caller_arg, orig_p) in copied_params {
                        rebuilt.push((
                            Instruction::format_a(OpCode::Mov, 0, dst_param, caller_arg, 0),
                            None,
                        ));
                        if callee.reference_registers.contains(&orig_p) {
                            rebuilt.push((
                                Instruction::format_a(OpCode::IncRef, 0, dst_param, 0, 0),
                                None,
                            ));
                        }
                    }

                    // Track owned ref registers copied into the caller frame.
                    for &ref_reg in &callee.reference_registers {
                        if !summary.can_zero_copy_params
                            || ref_reg >= callee.param_count
                            || (ref_reg < 64
                                && (summary.mutated_params_mask & (1u64 << ref_reg)) != 0)
                        {
                            let mapped = reg_map[ref_reg as usize];
                            if !caller.reference_registers.contains(&mapped)
                                && !new_ref_regs.contains(&mapped)
                            {
                                new_ref_regs.push(mapped);
                            }
                        }
                    }

                    // First pass over callee: record expanded PC positions for local jump patching.
                    let mut callee_expanded: Vec<(Instruction, Option<usize>)> =
                        Vec::with_capacity(callee_len + 2);
                    let mut callee_pc_map = vec![0usize; callee_len + 1];
                    for (c_pc, &c_inst) in callee.instructions.iter().enumerate() {
                        callee_pc_map[c_pc] = callee_expanded.len();
                        let c_op = OpCode::from_raw_u8(c_inst.raw_opcode()).unwrap_or(OpCode::Nop);
                        let is_last = c_pc + 1 == callee_len;
                        match c_op {
                            OpCode::ReturnValue => {
                                let orig_src = c_inst.dst();
                                let src = remap_reg(orig_src, &reg_map);
                                if src != call_dst {
                                    callee_expanded.push((
                                        Instruction::format_a(OpCode::Mov, 0, call_dst, src, 0),
                                        None,
                                    ));
                                    if new_ref_regs.contains(&src) {
                                        callee_expanded.push((
                                            Instruction::format_b(OpCode::LoadNull, 0, src, 0),
                                            None,
                                        ));
                                    }
                                }
                                if !is_last {
                                    // Jump to callee exit (index `callee_len` in `callee_pc_map`).
                                    callee_expanded.push((
                                        Instruction::format_c(OpCode::Jump, 0, 0, 0),
                                        Some(callee_len),
                                    ));
                                }
                            }
                            OpCode::Return => {
                                if !is_last {
                                    callee_expanded.push((
                                        Instruction::format_c(OpCode::Jump, 0, 0, 0),
                                        Some(callee_len),
                                    ));
                                }
                            }
                            _ => {
                                let local_target = decode_jump_target(c_inst, c_pc, callee_len);
                                let remapped = remap_callee_inst(
                                    c_inst,
                                    c_op,
                                    &reg_map,
                                    base,
                                    summary.has_calls_or_windows,
                                );
                                callee_expanded.push((remapped, local_target));
                            }
                        }
                    }
                    let exit_offset = callee_expanded.len();
                    callee_pc_map[callee_len] = exit_offset;

                    // Patch callee-internal jumps right away in O(callee_len).
                    let splice_start = rebuilt.len();
                    for (local_idx, (c_inst, target_opt)) in callee_expanded.into_iter().enumerate()
                    {
                        let mut final_inst = c_inst;
                        if let Some(target_c_pc) = target_opt {
                            let target_local = callee_pc_map
                                .get(target_c_pc)
                                .copied()
                                .unwrap_or(exit_offset);
                            final_inst = relocate_jump_instruction(
                                final_inst,
                                splice_start + local_idx,
                                (splice_start + target_local) as u32,
                            )?;
                        }
                        rebuilt.push((final_inst, None));
                    }

                    next_free_reg += callee_reg_count + extra_null_regs;
                    inlined_count += 1;
                    continue;
                }
            }
        }

        let caller_target = decode_jump_target(inst, old_pc, orig_len);
        rebuilt.push((inst, caller_target));
    }

    if inlined_count == 0 {
        return Ok(0);
    }

    old_pc_to_new_pc[orig_len] = rebuilt.len() as u32;
    let mut final_instructions = Vec::with_capacity(rebuilt.len());
    for (new_pc, (inst, target_opt)) in rebuilt.into_iter().enumerate() {
        let mut final_inst = inst;
        if let Some(target_old_pc) = target_opt {
            let target_new_pc = if target_old_pc < old_pc_to_new_pc.len() {
                old_pc_to_new_pc[target_old_pc]
            } else {
                old_pc_to_new_pc[orig_len]
            };
            final_inst = relocate_jump_instruction(final_inst, new_pc, target_new_pc)?;
        }
        final_instructions.push(final_inst);
    }

    caller.num_registers = caller.num_registers.max(next_free_reg as u16);
    caller.reference_registers.extend(new_ref_regs);
    apply_pc_relocation(caller, final_instructions, &old_pc_to_new_pc);
    Ok(inlined_count)
}

#[inline]
fn remap_reg(reg: u16, reg_map: &[u16; 256]) -> u16 {
    if (reg as usize) < 256 {
        reg_map[reg as usize]
    } else {
        reg
    }
}

fn remap_callee_inst(
    inst: Instruction,
    op: OpCode,
    reg_map: &[u16; 256],
    base: u16,
    has_calls_or_windows: bool,
) -> Instruction {
    match op {
        OpCode::Nop => inst,
        // Format-B (immediate) ops: remap `dst` only.
        OpCode::LoadI32
        | OpCode::LoadI64
        | OpCode::LoadF64
        | OpCode::LoadBool
        | OpCode::LoadNull
        | OpCode::LoadConst
        | OpCode::GetStatic
        | OpCode::SetStatic
        | OpCode::GetStaticDirect
        | OpCode::SetStaticDirect
        | OpCode::GetStaticGlobal
        | OpCode::SetStaticGlobal => Instruction::format_b(
            op,
            inst.flags(),
            remap_reg(inst.dst(), reg_map),
            inst.imm32(),
        ),
        // Format-C unconditional/conditional jumps:
        OpCode::Jump => inst,
        OpCode::JumpIfTrue | OpCode::JumpIfFalse => Instruction::format_c(
            op,
            inst.flags(),
            remap_reg(inst.cond_reg(), reg_map),
            inst.jump_offset(),
        ),
        // Format-A single-register ops (`dst` only):
        OpCode::IncRef | OpCode::DecRef | OpCode::Throw => {
            Instruction::format_a(op, inst.flags(), remap_reg(inst.dst(), reg_map), 0, 0)
        }
        // Format-A (`dst`, `src1`, immediate `src2`):
        OpCode::AddI32Imm
        | OpCode::SubI32Imm
        | OpCode::MulI32Imm
        | OpCode::AddF64Imm
        | OpCode::SubF64Imm
        | OpCode::MulF64Imm
        | OpCode::CastCheck
        | OpCode::Instanceof
        | OpCode::GetField
        | OpCode::SetField
        | OpCode::GetFieldI32
        | OpCode::SetFieldI32
        | OpCode::GetFieldF64
        | OpCode::SetFieldF64
        | OpCode::AllocObject
        | OpCode::AllocTuple => {
            let src1 = if matches!(op, OpCode::AllocObject | OpCode::AllocTuple) {
                inst.src1()
            } else {
                remap_reg(inst.src1(), reg_map)
            };
            Instruction::format_a(
                op,
                inst.flags(),
                remap_reg(inst.dst(), reg_map),
                src1,
                inst.src2(),
            )
        }
        // `JumpIfI32Imm` encodes `dst` = register, `src1` = i16 imm, `src2` = jump offset.
        OpCode::JumpIfI32Imm => Instruction::format_a(
            op,
            inst.flags(),
            remap_reg(inst.dst(), reg_map),
            inst.src1(),
            inst.src2(),
        ),
        // Format-A (`dst`, `src1`, immediate jump offset in `src2`):
        OpCode::JumpIfLtI32
        | OpCode::JumpIfLteI32
        | OpCode::JumpIfGtI32
        | OpCode::JumpIfGteI32
        | OpCode::JumpIfEqI32
        | OpCode::JumpIfNeqI32 => Instruction::format_a(
            op,
            inst.flags(),
            remap_reg(inst.dst(), reg_map),
            remap_reg(inst.src1(), reg_map),
            inst.src2(),
        ),
        // Call instructions (window is contiguous because `has_calls_or_windows` disables zero-copy):
        OpCode::CallDirect | OpCode::CallVirtualDirect => {
            debug_assert!(has_calls_or_windows);
            Instruction::format_call(
                op,
                base + inst.call_dst(),
                inst.call_target(),
                base + inst.arg_base(),
                inst.arg_count(),
            )
        }
        // Format-A two-operand (`dst`, `src1`, 0) ops:
        OpCode::Mov
        | OpCode::NegI32
        | OpCode::NegI64
        | OpCode::NegF64
        | OpCode::Bnot
        | OpCode::Not
        | OpCode::ConvIToF
        | OpCode::ConvFToI
        | OpCode::ArrayLength => Instruction::format_a(
            op,
            inst.flags(),
            remap_reg(inst.dst(), reg_map),
            remap_reg(inst.src1(), reg_map),
            0,
        ),
        // All remaining allowlisted Format-A 3-register ops (`dst`, `src1`, `src2`):
        _ => Instruction::format_a(
            op,
            inst.flags(),
            remap_reg(inst.dst(), reg_map),
            remap_reg(inst.src1(), reg_map),
            remap_reg(inst.src2(), reg_map),
        ),
    }
}
