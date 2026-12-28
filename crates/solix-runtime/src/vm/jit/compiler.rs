//! Bytecode-to-Cranelift IR translator for Solix `CompiledFunction`s.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::vm::engine::VirtualMachine;
use crate::vm::jit::{JitCompileState, JitFuncSig, RegType};
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    AbiParam, AtomicRmwOp, Block, BlockArg, InstBuilder, MemFlagsData, Signature, Value as ClifVal,
    types,
};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext, Variable};
use cranelift_module::{FuncId, Linkage, Module};
use solix_common::bytecode::{CompiledFunction, OpCode};
use solix_common::types::{PrimitiveKind, Type};
use std::collections::HashMap;
use std::time::Instant;

/// Ensures `func_id` is compiled (or marked `Unsupported` if ineligible) and returns its pointer & signature.
pub(crate) fn ensure_compiled(
    vm: &mut VirtualMachine,
    func_id: u32,
) -> Option<(*const u8, JitFuncSig)> {
    let jit_engine_arc = std::sync::Arc::clone(&vm.jit_engine);
    let mut engine_guard = jit_engine_arc
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let engine = engine_guard.as_mut()?;
    ensure_compiled_locked(vm, engine, func_id)
}

fn tiered_disqualification_reason(
    compiled_fn: &CompiledFunction,
    sig_info: &InferredFunctionTypes,
) -> Option<String> {
    let inst_count = compiled_fn.instructions.len();
    let num_regs = compiled_fn.num_registers as usize;
    if inst_count > 4096 {
        return Some(format!("tiered cap: inst_count {inst_count} > 4096"));
    }
    if inst_count > 2048 && num_regs > 128 {
        return Some(format!(
            "tiered cap: inst_count {inst_count} > 2048 with {num_regs} regs > 128"
        ));
    }
    if num_regs > 256 {
        return Some(format!("tiered cap: num_registers {num_regs} > 256"));
    }
    if compiled_fn.exception_handlers.len() > 16 {
        return Some(format!(
            "tiered cap: {} exception handlers > 16",
            compiled_fn.exception_handlers.len()
        ));
    }
    let boxed_bit = 1u8 << RegType::Boxed.to_code();
    let active_regs = sig_info
        .used_masks
        .iter()
        .filter(|&&mask| mask != 0)
        .count();
    let boxed_regs = sig_info
        .used_masks
        .iter()
        .filter(|&&mask| (mask & boxed_bit) != 0)
        .count();
    if active_regs > 0 && boxed_regs * 2 > active_regs {
        return Some(format!(
            "tiered cap: high Boxed ratio ({boxed_regs}/{active_regs})"
        ));
    }
    None
}

pub(crate) fn ensure_compiled_with_context(
    context: &crate::context::RuntimeContext,
    jit_mode: crate::options::JitMode,
    jit_strict: bool,
    engine: &mut crate::vm::jit::JitEngine,
    func_id: u32,
) -> Option<(*const u8, JitFuncSig)> {
    ensure_compiled_inner(context, jit_mode, jit_strict, None, None, engine, func_id)
}

/// Compiles a standalone OSR entry point starting at `target_pc` for `func_id`,
/// publishing its function pointer and register layout into `engine.shared`.
pub(crate) fn ensure_osr_compiled_with_context(
    context: &crate::context::RuntimeContext,
    jit_mode: crate::options::JitMode,
    jit_strict: bool,
    engine: &mut crate::vm::jit::JitEngine,
    func_id: u32,
    target_pc: usize,
) -> Option<*const u8> {
    use std::sync::atomic::Ordering;

    if jit_mode != crate::options::JitMode::Tiered || jit_strict {
        return None;
    }
    let idx = func_id as usize;
    let compiled_fn = context.all_functions.get(idx)?.clone();
    let meta = context.function_meta.get(idx)?.clone();
    if meta.native_fn.is_some()
        || !compiled_fn.exception_handlers.is_empty()
        || target_pc >= compiled_fn.instructions.len()
    {
        return None;
    }

    let const_pool = context.get_constant_pool(meta.binary_id);
    let mut infer_reason = String::new();
    let sig_info = infer_signature_and_types(
        func_id,
        &compiled_fn,
        const_pool,
        context,
        &engine.slots,
        &mut infer_reason,
    )?;
    if tiered_disqualification_reason(&compiled_fn, &sig_info).is_some() {
        return None;
    }

    let ptr_ty = engine.module.target_config().pointer_type();
    let call_conv = engine.module.isa().default_call_conv();
    let mut osr_sig = Signature::new(call_conv);
    osr_sig.params.push(AbiParam::new(ptr_ty)); // ctx_ptr
    osr_sig.params.push(AbiParam::new(ptr_ty)); // reg_words_ptr
    osr_sig.returns.push(AbiParam::new(types::I64));

    let fn_name = format!("solix_jit_osr_{func_id}_{target_pc}");
    let osr_clif_id = engine
        .module
        .declare_function(&fn_name, Linkage::Local, &osr_sig)
        .ok()?;

    let mut clif_ctx = engine.module.make_context();
    clif_ctx.func.signature = osr_sig;
    let mut fb_ctx = FunctionBuilderContext::new();
    if translate_function(
        func_id,
        &compiled_fn,
        meta.binary_id as u32,
        const_pool,
        None,
        context,
        None,
        &sig_info,
        osr_clif_id,
        None,
        &mut clif_ctx.func,
        &mut fb_ctx,
        engine,
        Some(target_pc),
    )
    .is_err()
    {
        return None;
    }
    if engine
        .module
        .define_function(osr_clif_id, &mut clif_ctx)
        .is_err()
    {
        return None;
    }
    engine.module.clear_context(&mut clif_ctx);
    if engine.module.finalize_definitions().is_err() {
        return None;
    }
    let osr_ptr = engine.module.get_finalized_function(osr_clif_id);
    if osr_ptr.is_null() {
        return None;
    }

    let reg_codes: Vec<u8> = sig_info
        .used_masks
        .iter()
        .map(|&mask| {
            if mask == 0 {
                5
            } else if mask.count_ones() > 1 || (mask & (1u8 << RegType::Boxed.to_code())) != 0 {
                RegType::Boxed.to_code() as u8
            } else {
                mask.trailing_zeros() as u8
            }
        })
        .collect();
    let _ = engine.shared.osr_reg_types[idx].set(reg_codes);
    let ret_code = if sig_info.func_sig.returns_bool {
        5u8
    } else {
        sig_info
            .func_sig
            .return_type
            .map_or(6u8, |ty| ty.to_code() as u8)
    };
    engine.shared.osr_ret_types[idx].store(ret_code, Ordering::Release);
    engine.shared.osr_pcs[idx].store(target_pc as u32, Ordering::Release);
    engine.shared.osr_ptrs[idx].store(osr_ptr as usize, Ordering::Release);
    Some(osr_ptr)
}

fn ensure_compiled_locked(
    vm: &VirtualMachine,
    engine: &mut crate::vm::jit::JitEngine,
    func_id: u32,
) -> Option<(*const u8, JitFuncSig)> {
    let jit_mode = vm.effective_jit_mode(func_id);
    let meta = vm.context.function_meta.get(func_id as usize)?;
    let const_pool_cache = vm.const_pool_cache.get(meta.binary_id).map(Vec::as_slice);
    let monomorphic_caches = vm
        .monomorphic_call_caches
        .get(func_id as usize)
        .map(Vec::as_slice);
    ensure_compiled_inner(
        &vm.context,
        jit_mode,
        vm.jit_strict,
        const_pool_cache,
        monomorphic_caches,
        engine,
        func_id,
    )
}

#[allow(clippy::too_many_arguments)]
/// Returns `true` for tiny forwarding wrappers (such as `println` or I/O
/// stubs) whose body only dispatches to `CallSymbol`/`CallExtern` and returns.
/// `Tiered` mode skips precompiling these so cold exit/I/O wrappers do not pay
/// Cranelift compile time unless they become hot on their own.
fn is_native_forwarding_stub(func: &CompiledFunction) -> bool {
    if func.instructions.len() > 4 {
        return false;
    }
    let mut saw_native_call = false;
    for inst in &func.instructions {
        match OpCode::from_raw_u8(inst.raw_opcode()) {
            Some(OpCode::CallSymbol | OpCode::CallExtern) => saw_native_call = true,
            Some(OpCode::Mov | OpCode::Return | OpCode::ReturnValue) => {}
            _ => return false,
        }
    }
    saw_native_call
}

fn ensure_compiled_inner(
    context: &crate::context::RuntimeContext,
    jit_mode: crate::options::JitMode,
    jit_strict: bool,
    const_pool_cache: Option<&[crate::Value]>,
    monomorphic_caches: Option<&[Option<crate::vm::engine::MonomorphicCallSite>]>,
    engine: &mut crate::vm::jit::JitEngine,
    func_id: u32,
) -> Option<(*const u8, JitFuncSig)> {
    let idx = func_id as usize;
    if jit_mode == crate::options::JitMode::Off {
        engine.mark_unsupported(idx);
        return None;
    }
    let state = engine.slots.get(idx)?.state;
    match state {
        JitCompileState::Compiled => {
            let slot = &engine.slots[idx];
            return Some((slot.ptr, slot.sig.clone()?));
        }
        JitCompileState::Unsupported => return None,
        JitCompileState::Pending => {}
    }

    let start_time = Instant::now();
    let compiled_fn = context.all_functions.get(idx)?.clone();
    let meta = context.function_meta.get(idx)?.clone();
    if meta.native_fn.is_some() {
        engine.mark_unsupported(idx);
        return None;
    }
    if compiled_fn.instructions.is_empty() {
        engine.mark_unsupported_with_reason(idx, "empty function body".to_string());
        return None;
    }

    let const_pool = context.get_constant_pool(meta.binary_id);
    let mut infer_reason = String::new();
    let Some(sig_info) = infer_signature_and_types(
        func_id,
        &compiled_fn,
        const_pool,
        context,
        &engine.slots,
        &mut infer_reason,
    ) else {
        let detail = if infer_reason.is_empty() {
            format!(
                "infer_signature_and_types failed (regs={}, insts={})",
                compiled_fn.num_registers,
                compiled_fn.instructions.len()
            )
        } else {
            infer_reason
        };
        engine.mark_unsupported_with_reason(idx, detail);
        return None;
    };

    if !jit_strict
        && jit_mode == crate::options::JitMode::Tiered
        && let Some(reason) = tiered_disqualification_reason(&compiled_fn, &sig_info)
    {
        engine.mark_unsupported_with_reason(idx, reason);
        return None;
    }

    let clif_sig = {
        let ptr_ty = engine.module.target_config().pointer_type();
        let call_conv = engine.module.isa().default_call_conv();
        let mut clif_sig = Signature::new(call_conv);
        clif_sig.params.push(AbiParam::new(ptr_ty)); // ctx_ptr
        if compiled_fn.param_count <= 4 {
            for _ in 0..4 {
                clif_sig.params.push(AbiParam::new(types::I64));
            }
        } else {
            clif_sig.params.push(AbiParam::new(ptr_ty)); // args_ptr
            clif_sig.params.push(AbiParam::new(types::I32)); // arg_count
        }
        clif_sig.returns.push(AbiParam::new(types::I64));
        clif_sig
    };

    let clif_func_id = {
        let fn_name = format!("solix_jit_fn_{func_id}");
        let Ok(id) = engine
            .module
            .declare_function(&fn_name, Linkage::Local, &clif_sig)
        else {
            engine.mark_unsupported_with_reason(idx, "Cranelift declare_function failed");
            return None;
        };
        engine.slots[idx].clif_id = Some(id);
        engine.slots[idx].sig = Some(sig_info.func_sig.clone());
        engine.compiling_depth += 1;
        id
    };

    if jit_mode == crate::options::JitMode::Eager
        || (jit_mode == crate::options::JitMode::Tiered && engine.compiling_depth <= 2)
    {
        let mut direct_callees: Vec<u32> = Vec::new();
        for inst in &compiled_fn.instructions {
            match OpCode::from_raw_u8(inst.raw_opcode()) {
                Some(OpCode::CallDirect | OpCode::TailCallDirect | OpCode::CallVirtualDirect) => {
                    let target_id = u32::from(inst.call_target());
                    if target_id != func_id && !direct_callees.contains(&target_id) {
                        direct_callees.push(target_id);
                    }
                }
                Some(OpCode::CallExtern | OpCode::CallSymbol) => {
                    if let Some(sym) = resolve_const_symbol(const_pool, inst.call_target() as usize)
                        && let Some(target_id) = context.resolve_function_symbol(sym)
                        && target_id != func_id
                        && !direct_callees.contains(&target_id)
                    {
                        direct_callees.push(target_id);
                    }
                }
                _ => {}
            }
        }
        if let Some(mono_sites) = monomorphic_caches {
            for site in mono_sites.iter().flatten() {
                if site.expected_vtable_id != u32::MAX {
                    let target_id = site.target_func_id;
                    if target_id != func_id && !direct_callees.contains(&target_id) {
                        direct_callees.push(target_id);
                    }
                }
            }
        }
        for target_id in direct_callees {
            let tiered_tiny_ok = jit_mode != crate::options::JitMode::Tiered
                || context
                    .all_functions
                    .get(target_id as usize)
                    .is_some_and(|callee| {
                        callee.instructions.len() <= 64 && !is_native_forwarding_stub(callee)
                    });
            let should_precompile = tiered_tiny_ok
                && engine.slots.get(target_id as usize).is_some_and(|slot| {
                    slot.state == JitCompileState::Pending && slot.clif_id.is_none()
                });
            if should_precompile {
                let _ = ensure_compiled_inner(
                    context,
                    jit_mode,
                    jit_strict,
                    const_pool_cache,
                    None,
                    engine,
                    target_id,
                );
            }
        }
    }

    let has_self_direct_call =
        !engine.metering_enabled && should_emit_no_poll_self_body(&compiled_fn, func_id);
    let inner_self_clif_id = if has_self_direct_call {
        engine
            .module
            .declare_function(
                &format!("solix_jit_fn_{func_id}_inner"),
                Linkage::Local,
                &clif_sig,
            )
            .ok()
    } else {
        None
    };

    let mut clif_ctx = engine.module.make_context();
    clif_ctx.func.signature = clif_sig.clone();

    let mut fb_ctx = FunctionBuilderContext::new();
    let (target_clif_id, emit_wrapper) = if let Some(inner_id) = inner_self_clif_id {
        (inner_id, true)
    } else {
        (clif_func_id, false)
    };
    let build_ok = translate_function(
        func_id,
        &compiled_fn,
        meta.binary_id as u32,
        const_pool,
        const_pool_cache,
        context,
        monomorphic_caches,
        &sig_info,
        clif_func_id,
        inner_self_clif_id,
        &mut clif_ctx.func,
        &mut fb_ctx,
        engine,
        None,
    );

    if build_ok.is_err() {
        engine.mark_unsupported_with_reason(idx, "translate_function failed");
        engine.compiling_depth = engine.compiling_depth.saturating_sub(1);
        if engine.compiling_depth == 0 {
            finalize_pending_definitions(engine);
        }
        return None;
    }

    if engine
        .module
        .define_function(target_clif_id, &mut clif_ctx)
        .is_err()
    {
        engine.mark_unsupported_with_reason(idx, "Cranelift define_function failed");
        engine.compiling_depth = engine.compiling_depth.saturating_sub(1);
        if engine.compiling_depth == 0 {
            finalize_pending_definitions(engine);
        }
        return None;
    }
    engine.module.clear_context(&mut clif_ctx);

    if emit_wrapper {
        // Emit a tiny public entry wrapper that performs `entry_safepoint_poll`
        // once on external entry and then forwards into the no-poll self-recursive
        // inner function (eliminating millions of redundant entry polls in `fib`/`ack`).
        clif_ctx.func.signature = clif_sig;
        let ptr_ty = engine.module.target_config().pointer_type();
        let mut wrap_fb_ctx = FunctionBuilderContext::new();
        let mut builder = FunctionBuilder::new(&mut clif_ctx.func, &mut wrap_fb_ctx);
        let entry_blk = builder.create_block();
        builder.append_block_params_for_function_params(entry_blk);
        builder.switch_to_block(entry_blk);
        let params: Vec<ClifVal> = builder.block_params(entry_blk).to_vec();
        let ctx_ptr = params[0];

        let rt_safepoint_poll_ref = engine
            .module
            .declare_func_in_func(engine.rt_symbols.rt_safepoint_poll, builder.func);
        let safepoint_ptr_off =
            std::mem::offset_of!(crate::vm::jit::JitContext, safepoint_ptr) as i32;
        let safepoint_ptr_val = builder.ins().load(
            ptr_ty,
            MemFlagsData::trusted().with_readonly(true),
            ctx_ptr,
            safepoint_ptr_off,
        );
        let flags_word = builder
            .ins()
            .load(types::I32, MemFlagsData::new(), safepoint_ptr_val, 0);
        let has_work = builder.ins().icmp_imm_s(IntCC::NotEqual, flags_word, 0);
        let poll_blk = builder.create_block();
        let call_blk = builder.create_block();
        let abort_blk = builder.create_block();
        builder.ins().brif(has_work, poll_blk, &[], call_blk, &[]);

        builder.switch_to_block(poll_blk);
        let is_entry_poll = builder.ins().iconst(types::I8, 1);
        let poll_call = builder
            .ins()
            .call(rt_safepoint_poll_ref, &[ctx_ptr, is_entry_poll]);
        let poll_ret = builder.inst_results(poll_call)[0];
        let trapped = builder.ins().icmp_imm_s(IntCC::NotEqual, poll_ret, 0);
        builder.ins().brif(trapped, abort_blk, &[], call_blk, &[]);

        builder.switch_to_block(abort_blk);
        let zero_ret = builder.ins().iconst(types::I64, 0);
        builder.ins().return_(&[zero_ret]);

        builder.switch_to_block(call_blk);
        let inner_ref = engine
            .module
            .declare_func_in_func(target_clif_id, builder.func);
        let call_inst = builder.ins().call(inner_ref, &params);
        let ret_val = builder.inst_results(call_inst)[0];
        builder.ins().return_(&[ret_val]);
        builder.seal_all_blocks();
        builder.finalize(engine.module.target_config());

        if engine
            .module
            .define_function(clif_func_id, &mut clif_ctx)
            .is_err()
        {
            engine.mark_unsupported_with_reason(idx, "Cranelift define_function wrapper failed");
            engine.compiling_depth = engine.compiling_depth.saturating_sub(1);
            if engine.compiling_depth == 0 {
                finalize_pending_definitions(engine);
            }
            return None;
        }
        engine.module.clear_context(&mut clif_ctx);
    }
    engine.pending_finalization.push(idx);
    engine.compiling_depth = engine.compiling_depth.saturating_sub(1);
    if engine.compiling_depth == 0 {
        finalize_pending_definitions(engine);
    }

    let slot = &engine.slots[idx];
    if slot.state != JitCompileState::Compiled || slot.ptr.is_null() {
        return None;
    }
    let elapsed_ns = start_time.elapsed().as_nanos() as u64;
    engine.compile_time_ns += elapsed_ns;
    engine.shared.record_compile_time(elapsed_ns);
    Some((slot.ptr, sig_info.func_sig))
}

/// Finalizes all functions defined during the current recursive `ensure_compiled_locked` batch.
///
/// Marks every pending slot as `Unsupported` if `finalize_definitions()` fails or yields a null
/// pointer, ensuring no `Compiled` slot ever holds a null function pointer.
fn finalize_pending_definitions(engine: &mut crate::vm::jit::JitEngine) {
    if engine.pending_finalization.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut engine.pending_finalization);
    if engine.module.finalize_definitions().is_err() {
        for pending_idx in pending {
            engine
                .mark_unsupported_with_reason(pending_idx, "Cranelift finalize_definitions failed");
        }
        return;
    }
    for pending_idx in pending {
        let slot_clif_id = engine.slots.get(pending_idx).and_then(|slot| slot.clif_id);
        let ptr = slot_clif_id.map_or(std::ptr::null(), |id| {
            engine.module.get_finalized_function(id)
        });
        if ptr.is_null() {
            engine
                .mark_unsupported_with_reason(pending_idx, "Cranelift finalized pointer was null");
            continue;
        }
        if let Some(slot) = engine.slots.get_mut(pending_idx) {
            slot.ptr = ptr;
            if slot.state != JitCompileState::Compiled {
                slot.state = JitCompileState::Compiled;
                engine.compiled_count += 1;
            }
            if let Some(sig) = slot.sig.as_ref()
                && let Some(sig_cell) = engine.shared.sigs.get(pending_idx)
            {
                let _ = sig_cell.set(sig.clone());
            }
            if let Some(ptr_atom) = engine.shared.ptrs.get(pending_idx) {
                ptr_atom.store(ptr as usize, std::sync::atomic::Ordering::Release);
            }
            if let Some(state_atom) = engine.shared.states.get(pending_idx) {
                state_atom.store(
                    crate::vm::jit::JitSharedTable::STATE_COMPILED,
                    std::sync::atomic::Ordering::Release,
                );
            }
        }
    }
}

const MAX_JIT_CALL_ARGS: usize = 21;

#[derive(Clone, Copy, Default)]
struct InstTypeInfo {
    dst_ty: Option<RegType>,
    src_ty: Option<RegType>,
    src2_ty: Option<RegType>,
    call_args: [Option<RegType>; MAX_JIT_CALL_ARGS],
    bool_args: u32,
}

struct InferredFunctionTypes {
    used_masks: Vec<u8>,
    inst_types: Vec<InstTypeInfo>,
    func_sig: JitFuncSig,
    reachable_inst: Vec<bool>,
}

struct VarTable {
    slots: Vec<[Option<Variable>; 5]>,
    raw_i64_slots: Vec<Option<(Variable, Variable)>>,
    ctx_ptr: ClifVal,
    unwind_blk: Block,
    rt_trap_type_mismatch: cranelift_codegen::ir::FuncRef,
    rt_drain_pending_native_error: cranelift_codegen::ir::FuncRef,
    rt_trap_stack_overflow: cranelift_codegen::ir::FuncRef,
    rt_box_i64: cranelift_codegen::ir::FuncRef,
}

impl VarTable {
    fn get(&self, reg: u16, reg_ty: RegType) -> Variable {
        // Every `(reg, reg_ty)` read/written by a lowered instruction is marked in `used_masks`.
        self.slots[reg as usize][reg_ty.to_code() as usize].unwrap_or_else(|| Variable::from_u32(0))
    }

    fn get_opt(&self, reg: u16, reg_ty: RegType) -> Option<Variable> {
        self.slots
            .get(reg as usize)
            .and_then(|slot| slot[reg_ty.to_code() as usize])
    }

    #[inline(always)]
    fn is_boxed(&self, reg: u16) -> bool {
        self.get_opt(reg, RegType::Boxed).is_some()
    }

    /// Reads `(reg, reg_ty)`, unboxing from the `Boxed` slot when `reg` is dynamically boxed.
    fn use_val(&self, builder: &mut FunctionBuilder<'_>, reg: u16, reg_ty: RegType) -> ClifVal {
        if let Some(boxed_var) = self.get_opt(reg, RegType::Boxed) {
            if let Some(Some((i64_var, is_i64_var))) = self.raw_i64_slots.get(reg as usize) {
                let is_raw = builder.use_var(*is_i64_var);
                if reg_ty == RegType::I64 {
                    let raw_blk = builder.create_block();
                    let unbox_blk = builder.create_block();
                    let join_blk = builder.create_block();
                    builder.append_block_param(join_blk, types::I64);
                    builder.ins().brif(is_raw, raw_blk, &[], unbox_blk, &[]);
                    builder.switch_to_block(raw_blk);
                    let raw_i64 = builder.use_var(*i64_var);
                    builder.ins().jump(join_blk, &[BlockArg::Value(raw_i64)]);
                    builder.switch_to_block(unbox_blk);
                    let boxed = builder.use_var(boxed_var);
                    let unboxed = emit_unbox_value(
                        builder,
                        self.ctx_ptr,
                        boxed,
                        RegType::I64,
                        self.rt_trap_type_mismatch,
                        self.unwind_blk,
                    );
                    builder.ins().jump(join_blk, &[BlockArg::Value(unboxed)]);
                    builder.switch_to_block(join_blk);
                    return builder.block_params(join_blk)[0];
                }
                let raw_blk = builder.create_block();
                let boxed_blk = builder.create_block();
                let join_blk = builder.create_block();
                builder.append_block_param(join_blk, types::I64);
                builder.ins().brif(is_raw, raw_blk, &[], boxed_blk, &[]);
                builder.switch_to_block(raw_blk);
                let raw_i64 = builder.use_var(*i64_var);
                let boxed_from_i64 =
                    emit_box_value(builder, raw_i64, RegType::I64, false, self.rt_box_i64);
                builder
                    .ins()
                    .jump(join_blk, &[BlockArg::Value(boxed_from_i64)]);
                builder.switch_to_block(boxed_blk);
                let boxed_existing = builder.use_var(boxed_var);
                builder
                    .ins()
                    .jump(join_blk, &[BlockArg::Value(boxed_existing)]);
                builder.switch_to_block(join_blk);
                let boxed = builder.block_params(join_blk)[0];
                if reg_ty == RegType::Boxed {
                    return boxed;
                }
                return emit_unbox_value(
                    builder,
                    self.ctx_ptr,
                    boxed,
                    reg_ty,
                    self.rt_trap_type_mismatch,
                    self.unwind_blk,
                );
            }
            let boxed = builder.use_var(boxed_var);
            if reg_ty == RegType::Boxed {
                return boxed;
            }
            return emit_unbox_value(
                builder,
                self.ctx_ptr,
                boxed,
                reg_ty,
                self.rt_trap_type_mismatch,
                self.unwind_blk,
            );
        }
        if reg_ty == RegType::Boxed {
            for candidate in [RegType::I32, RegType::I64, RegType::F64, RegType::Ref] {
                if let Some(var) = self.get_opt(reg, candidate) {
                    let val = builder.use_var(var);
                    return emit_box_value(builder, val, candidate, false, self.rt_box_i64);
                }
            }
            return builder
                .ins()
                .iconst(types::I64, crate::Value::TAG_NULL as i64);
        }
        builder.use_var(self.get(reg, reg_ty))
    }

    /// Reads an optional `Ref` address for `IncRef`/`DecRef`, returning `0` when a `Boxed`
    /// register currently holds a non-`Ref` value (matching interpreter no-op semantics).
    fn extract_optional_ref_addr(&self, builder: &mut FunctionBuilder<'_>, reg: u16) -> ClifVal {
        if let Some(boxed_var) = self.get_opt(reg, RegType::Boxed) {
            let boxed = builder.use_var(boxed_var);
            let tag = builder
                .ins()
                .band_imm_u(boxed, crate::Value::TAG_MASK as i64);
            let is_ref = builder
                .ins()
                .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_REF as i64);
            let raw_addr = builder.ins().ireduce(types::I32, boxed);
            let zero = builder.ins().iconst(types::I32, 0);
            return builder.ins().select(is_ref, raw_addr, zero);
        }
        builder.use_var(self.get(reg, RegType::Ref))
    }

    /// Zeroes `(reg, RegType::Ref)` (or stores `TAG_NULL` if `Boxed`), mirroring the
    /// interpreter's single-tagged-slot `Value` overwrite on non-`Ref` or void writes.
    fn clear_ref_if_present(&self, builder: &mut FunctionBuilder<'_>, reg: u16) {
        if let Some(boxed_var) = self.get_opt(reg, RegType::Boxed) {
            if let Some(Some((_, is_i64_var))) = self.raw_i64_slots.get(reg as usize) {
                let zero_flag = builder.ins().iconst(types::I8, 0);
                builder.def_var(*is_i64_var, zero_flag);
            }
            let null_boxed = builder
                .ins()
                .iconst(types::I64, crate::Value::TAG_NULL as i64);
            builder.def_var(boxed_var, null_boxed);
            return;
        }
        if let Some(ref_var) = self.get_opt(reg, RegType::Ref) {
            let zero_ref = builder.ins().iconst(types::I32, 0);
            builder.def_var(ref_var, zero_ref);
        }
    }

    /// Defines a boolean register, boxing with `TAG_BOOL` when the slot is `RegType::Boxed`.
    fn def_bool(&self, builder: &mut FunctionBuilder<'_>, reg: u16, val: ClifVal) {
        if let Some(boxed_var) = self.get_opt(reg, RegType::Boxed) {
            if let Some(Some((_, is_i64_var))) = self.raw_i64_slots.get(reg as usize) {
                let zero_flag = builder.ins().iconst(types::I8, 0);
                builder.def_var(*is_i64_var, zero_flag);
            }
            let boxed = emit_box_value(builder, val, RegType::I32, true, self.rt_box_i64);
            builder.def_var(boxed_var, boxed);
            return;
        }
        builder.def_var(self.get(reg, RegType::I32), val);
        self.clear_ref_if_present(builder, reg);
    }

    /// Defines `(reg, reg_ty)` with `val`, boxing into `Boxed` when `reg` is dynamically boxed
    /// or clearing any stale `(reg, RegType::Ref)` slot when `reg_ty != RegType::Ref`.
    fn def(&self, builder: &mut FunctionBuilder<'_>, reg: u16, reg_ty: RegType, val: ClifVal) {
        if let Some(boxed_var) = self.get_opt(reg, RegType::Boxed) {
            if let Some(Some((i64_var, is_i64_var))) = self.raw_i64_slots.get(reg as usize) {
                if reg_ty == RegType::I64 {
                    builder.def_var(*i64_var, val);
                    let one_flag = builder.ins().iconst(types::I8, 1);
                    builder.def_var(*is_i64_var, one_flag);
                    let null_boxed = builder
                        .ins()
                        .iconst(types::I64, crate::Value::TAG_NULL as i64);
                    builder.def_var(boxed_var, null_boxed);
                    return;
                }
                let zero_flag = builder.ins().iconst(types::I8, 0);
                builder.def_var(*is_i64_var, zero_flag);
            }
            let boxed = emit_box_value(builder, val, reg_ty, false, self.rt_box_i64);
            builder.def_var(boxed_var, boxed);
            return;
        }
        builder.def_var(self.get(reg, reg_ty), val);
        if reg_ty != RegType::Ref {
            self.clear_ref_if_present(builder, reg);
        }
    }
}

fn emit_boxed_is_falsy(builder: &mut FunctionBuilder<'_>, boxed: ClifVal) -> ClifVal {
    let mut is_falsy = builder.ins().icmp_imm_s(IntCC::Equal, boxed, 0);
    for sentinel in [
        crate::Value::TAG_NULL,
        crate::Value::TAG_BOOL,
        crate::Value::TAG_I32,
        crate::Value::TAG_I64,
        crate::Value::TAG_REF,
        crate::Value::TAG_F64_ZERO,
        crate::Value::CANONICAL_NAN,
        0x8000_0000_0000_0000u64,
    ] {
        let eq = builder
            .ins()
            .icmp_imm_s(IntCC::Equal, boxed, sentinel as i64);
        is_falsy = builder.ins().bor(is_falsy, eq);
    }
    is_falsy
}

fn emit_is_array_header_tag(builder: &mut FunctionBuilder<'_>, tag_nibble: ClifVal) -> ClifVal {
    let is_ref = builder.ins().icmp_imm_s(
        IntCC::Equal,
        tag_nibble,
        i64::from(crate::memory::BlockTag::ArrayRef.to_u8()),
    );
    let is_prim = builder.ins().icmp_imm_s(
        IntCC::Equal,
        tag_nibble,
        i64::from(crate::memory::BlockTag::ArrayPrimitive.to_u8()),
    );
    builder.ins().bor(is_ref, is_prim)
}

fn emit_box_value(
    builder: &mut FunctionBuilder<'_>,
    val: ClifVal,
    from_ty: RegType,
    is_bool: bool,
    rt_box_i64: cranelift_codegen::ir::FuncRef,
) -> ClifVal {
    match from_ty {
        RegType::Boxed => val,
        RegType::I32 => {
            let ext = builder.ins().uextend(types::I64, val);
            if is_bool {
                let bit = builder.ins().band_imm_u(ext, 1);
                builder.ins().bor_imm_u(bit, crate::Value::TAG_BOOL as i64)
            } else {
                builder.ins().bor_imm_u(ext, crate::Value::TAG_I32 as i64)
            }
        }
        RegType::I64 => {
            let call = builder.ins().call(rt_box_i64, &[val]);
            builder.inst_results(call)[0]
        }
        RegType::F64 => {
            let is_nan = builder.ins().fcmp(FloatCC::Unordered, val, val);
            let bits = builder.ins().bitcast(types::I64, MemFlagsData::new(), val);
            let is_zero = builder.ins().icmp_imm_s(IntCC::Equal, bits, 0);
            let zero_tag = builder
                .ins()
                .iconst(types::I64, crate::Value::TAG_F64_ZERO as i64);
            let non_nan = builder.ins().select(is_zero, zero_tag, bits);
            let canon_nan = builder
                .ins()
                .iconst(types::I64, crate::Value::CANONICAL_NAN as i64);
            builder.ins().select(is_nan, canon_nan, non_nan)
        }
        RegType::Ref => {
            let is_null = builder.ins().icmp_imm_s(IntCC::Equal, val, 0);
            let fn_bit = builder
                .ins()
                .band_imm_u(val, i64::from(crate::vm::jit::JIT_FNPTR_BIT as i32));
            let is_fnptr = builder.ins().icmp_imm_s(IntCC::NotEqual, fn_bit, 0);
            let ext_ref = builder.ins().uextend(types::I64, val);
            let ref_tagged = builder
                .ins()
                .bor_imm_u(ext_ref, crate::Value::TAG_REF as i64);
            let fn_id = builder
                .ins()
                .band_imm_u(val, i64::from(!(crate::vm::jit::JIT_FNPTR_BIT as i32)));
            let ext_fn = builder.ins().uextend(types::I64, fn_id);
            let fn_tagged = builder
                .ins()
                .bor_imm_u(ext_fn, crate::Value::TAG_FNPTR as i64);
            let non_null_val = builder.ins().select(is_fnptr, fn_tagged, ref_tagged);
            let null_tag = builder
                .ins()
                .iconst(types::I64, crate::Value::TAG_NULL as i64);
            builder.ins().select(is_null, null_tag, non_null_val)
        }
    }
}

fn emit_unbox_value(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    boxed: ClifVal,
    to_ty: RegType,
    rt_trap_type_mismatch: cranelift_codegen::ir::FuncRef,
    unwind_blk: Block,
) -> ClifVal {
    match to_ty {
        RegType::Boxed => boxed,
        RegType::I32 => {
            let tag = builder
                .ins()
                .band_imm_u(boxed, crate::Value::TAG_MASK as i64);
            let is_i32 = builder
                .ins()
                .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_I32 as i64);
            let is_bool =
                builder
                    .ins()
                    .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_BOOL as i64);
            let ok = builder.ins().bor(is_i32, is_bool);
            let ok_blk = builder.create_block();
            let trap_blk = builder.create_block();
            builder.ins().brif(ok, ok_blk, &[], trap_blk, &[]);
            builder.switch_to_block(trap_blk);
            let code = builder.ins().iconst(types::I32, i64::from(to_ty.to_code()));
            builder
                .ins()
                .call(rt_trap_type_mismatch, &[ctx_ptr, boxed, code]);
            builder.ins().jump(unwind_blk, &[]);
            builder.switch_to_block(ok_blk);
            builder.ins().ireduce(types::I32, boxed)
        }
        RegType::I64 => {
            let tag = builder
                .ins()
                .band_imm_u(boxed, crate::Value::TAG_MASK as i64);
            let is_i32 = builder
                .ins()
                .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_I32 as i64);
            let is_i64 = builder
                .ins()
                .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_I64 as i64);
            let i32_part = builder.ins().ireduce(types::I32, boxed);
            let i32_sext = builder.ins().sextend(types::I64, i32_part);
            let shl = builder.ins().ishl_imm_u(boxed, 16);
            let i64_sext = builder.ins().sshr_imm_s(shl, 16);
            let ok = builder.ins().bor(is_i32, is_i64);
            let ok_blk = builder.create_block();
            let trap_blk = builder.create_block();
            builder.ins().brif(ok, ok_blk, &[], trap_blk, &[]);
            builder.switch_to_block(trap_blk);
            let code = builder.ins().iconst(types::I32, i64::from(to_ty.to_code()));
            builder
                .ins()
                .call(rt_trap_type_mismatch, &[ctx_ptr, boxed, code]);
            builder.ins().jump(unwind_blk, &[]);
            builder.switch_to_block(ok_blk);
            builder.ins().select(is_i32, i32_sext, i64_sext)
        }
        RegType::F64 => {
            let zero_f = builder.ins().f64const(0.0);
            let is_zero =
                builder
                    .ins()
                    .icmp_imm_s(IntCC::Equal, boxed, crate::Value::TAG_F64_ZERO as i64);
            let nan_bits = builder
                .ins()
                .band_imm_u(boxed, 0x7FF8_0000_0000_0000_u64 as i64);
            let is_not_nan_tag = builder.ins().icmp_imm_s(
                IntCC::NotEqual,
                nan_bits,
                0x7FF8_0000_0000_0000_u64 as i64,
            );
            let is_canon_nan =
                builder
                    .ins()
                    .icmp_imm_s(IntCC::Equal, boxed, crate::Value::CANONICAL_NAN as i64);
            let is_f64 = builder.ins().bor(is_not_nan_tag, is_canon_nan);
            let ok = builder.ins().bor(is_zero, is_f64);
            let ok_blk = builder.create_block();
            let trap_blk = builder.create_block();
            builder.ins().brif(ok, ok_blk, &[], trap_blk, &[]);
            builder.switch_to_block(trap_blk);
            let code = builder.ins().iconst(types::I32, i64::from(to_ty.to_code()));
            builder
                .ins()
                .call(rt_trap_type_mismatch, &[ctx_ptr, boxed, code]);
            builder.ins().jump(unwind_blk, &[]);
            builder.switch_to_block(ok_blk);
            let raw_f = builder
                .ins()
                .bitcast(types::F64, MemFlagsData::new(), boxed);
            builder.ins().select(is_zero, zero_f, raw_f)
        }
        RegType::Ref => {
            let is_null_zero = builder.ins().icmp_imm_s(IntCC::Equal, boxed, 0);
            let is_null_tag =
                builder
                    .ins()
                    .icmp_imm_s(IntCC::Equal, boxed, crate::Value::TAG_NULL as i64);
            let is_null = builder.ins().bor(is_null_zero, is_null_tag);
            let tag = builder
                .ins()
                .band_imm_u(boxed, crate::Value::TAG_MASK as i64);
            let is_ref = builder
                .ins()
                .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_REF as i64);
            let is_fnptr =
                builder
                    .ins()
                    .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_FNPTR as i64);
            let ok1 = builder.ins().bor(is_null, is_ref);
            let ok = builder.ins().bor(ok1, is_fnptr);
            let ok_blk = builder.create_block();
            let trap_blk = builder.create_block();
            builder.ins().brif(ok, ok_blk, &[], trap_blk, &[]);
            builder.switch_to_block(trap_blk);
            let code = builder.ins().iconst(types::I32, i64::from(to_ty.to_code()));
            builder
                .ins()
                .call(rt_trap_type_mismatch, &[ctx_ptr, boxed, code]);
            builder.ins().jump(unwind_blk, &[]);
            builder.switch_to_block(ok_blk);
            let low32 = builder.ins().ireduce(types::I32, boxed);
            let fn_tagged32 = builder
                .ins()
                .bor_imm_u(low32, i64::from(crate::vm::jit::JIT_FNPTR_BIT as i32));
            let non_null32 = builder.ins().select(is_fnptr, fn_tagged32, low32);
            let zero32 = builder.ins().iconst(types::I32, 0);
            builder.ins().select(is_null, zero32, non_null32)
        }
    }
}

fn reg_type_to_clif(reg_ty: RegType) -> types::Type {
    match reg_ty {
        RegType::I32 | RegType::Ref => types::I32,
        RegType::I64 | RegType::Boxed => types::I64,
        RegType::F64 => types::F64,
    }
}

fn reg_type_from_declared_type(ty: &Type) -> Option<RegType> {
    match ty {
        Type::Primitive(kind) => match kind {
            PrimitiveKind::Bool
            | PrimitiveKind::Char
            | PrimitiveKind::Int8
            | PrimitiveKind::Int16
            | PrimitiveKind::Int32
            | PrimitiveKind::UInt8
            | PrimitiveKind::UInt16
            | PrimitiveKind::UInt32 => Some(RegType::I32),
            PrimitiveKind::Int64 | PrimitiveKind::UInt64 => Some(RegType::I64),
            PrimitiveKind::Float32 | PrimitiveKind::Float64 => Some(RegType::F64),
            PrimitiveKind::TuplePrimitive => Some(RegType::Ref),
            PrimitiveKind::Void => None,
        },
        Type::Enum { .. } => Some(RegType::I32),
        Type::Class { .. }
        | Type::Interface { .. }
        | Type::Array { .. }
        | Type::Tuple(_)
        | Type::FunctionPointer { .. }
        | Type::Null => Some(RegType::Ref),
        Type::Alias { target_type, .. } => reg_type_from_declared_type(target_type),
        Type::GenericParameter { .. } | Type::Unresolved(_) | Type::Error => None,
    }
}

fn declared_type_is_bool(ty: &Type) -> bool {
    match ty {
        Type::Primitive(PrimitiveKind::Bool) => true,
        Type::Alias { target_type, .. } => declared_type_is_bool(target_type),
        _ => false,
    }
}

fn resolve_const_symbol(
    const_pool: Option<&solix_common::bytecode::ConstantPool>,
    pool_idx: usize,
) -> Option<&str> {
    match const_pool?.get(pool_idx)? {
        solix_common::bytecode::ConstantPoolValue::String(sym) => Some(sym.as_str()),
        _ => None,
    }
}

fn infer_signature_and_types(
    func_id: u32,
    compiled_fn: &CompiledFunction,
    const_pool: Option<&solix_common::bytecode::ConstantPool>,
    context: &crate::RuntimeContext,
    engine_slots: &[crate::vm::jit::JitFunctionSlot],
    failure_reason: &mut String,
) -> Option<InferredFunctionTypes> {
    for inst in &compiled_fn.instructions {
        let raw_op = inst.raw_opcode();
        if raw_op == OpCode::PackClosure as u8 && inst.arg_count() > 16 {
            *failure_reason = format!(
                "PackClosure capture count {} exceeds JIT limit (16)",
                inst.arg_count()
            );
            return None;
        }
        if raw_op == OpCode::UnpackCaptures as u8 && inst.arg_count() > 21 {
            *failure_reason = format!(
                "UnpackCaptures capture count {} exceeds JIT limit (21)",
                inst.arg_count()
            );
            return None;
        }
    }
    let mut last_pc = 0usize;
    let res = infer_signature_and_types_inner(
        func_id,
        compiled_fn,
        const_pool,
        context,
        engine_slots,
        failure_reason,
        &mut last_pc,
    );
    if res.is_none() && failure_reason.is_empty() {
        let op = compiled_fn
            .instructions
            .get(last_pc)
            .and_then(|i| OpCode::from_raw_u8(i.raw_opcode()));
        *failure_reason = format!(
            "early None at pc {last_pc} ({op:?}, regs={}, insts={})",
            compiled_fn.num_registers,
            compiled_fn.instructions.len()
        );
    }
    res
}

fn infer_signature_and_types_inner(
    func_id: u32,
    compiled_fn: &CompiledFunction,
    const_pool: Option<&solix_common::bytecode::ConstantPool>,
    context: &crate::RuntimeContext,
    engine_slots: &[crate::vm::jit::JitFunctionSlot],
    failure_reason: &mut String,
    last_pc: &mut usize,
) -> Option<InferredFunctionTypes> {
    let num_regs = (compiled_fn.num_registers as usize).max(compiled_fn.param_count as usize);
    let param_count = compiled_fn.param_count as usize;
    let inst_count = compiled_fn.instructions.len();
    let mut used_masks: Vec<u8> = vec![0; num_regs];
    let mut param_types: Vec<Option<RegType>> = vec![None; param_count];
    let mut inst_types: Vec<InstTypeInfo> = vec![InstTypeInfo::default(); inst_count];
    let mut return_type: Option<RegType> = None;
    let mut returns_bool: Option<bool> = None;
    let mut is_bool_reg: Vec<bool> = vec![false; num_regs];
    let mut has_return = false;
    let mut local_static_types: std::collections::HashMap<u32, RegType> =
        std::collections::HashMap::new();

    let parameter_offset = if compiled_fn.parameter_types.len() == param_count {
        Some(0)
    } else if !compiled_fn.parameter_types.is_empty()
        && compiled_fn.parameter_types.len() + 1 == param_count
    {
        Some(1)
    } else {
        None
    };
    if let Some(parameter_offset) = parameter_offset {
        if parameter_offset == 1 && param_count > 0 {
            param_types[0] = Some(RegType::Ref);
        }
        for (index, declared_type) in compiled_fn.parameter_types.iter().enumerate() {
            let register = index + parameter_offset;
            if let Some(reg_type) = reg_type_from_declared_type(declared_type)
                && register < param_count
            {
                param_types[register] = Some(reg_type);
                if declared_type_is_bool(declared_type) {
                    is_bool_reg[register] = true;
                }
            }
        }
    }
    let declared_param_types = param_types.clone();

    if !compiled_fn.symbol.contains('<') {
        for &ref_reg in &compiled_fn.reference_registers {
            let idx = ref_reg as usize;
            if idx < num_regs {
                let already_non_ref = idx < param_count
                    && param_types[idx].is_some()
                    && param_types[idx] != Some(RegType::Ref);
                if !already_non_ref {
                    used_masks[idx] |= 1 << RegType::Ref.to_code();
                    if idx < param_count && param_types[idx].is_none() {
                        param_types[idx] = Some(RegType::Ref);
                    }
                }
            }
        }
    }

    let mut is_block_start = vec![false; inst_count];
    if inst_count > 0 {
        is_block_start[0] = true;
    }
    for handler in &compiled_fn.exception_handlers {
        let h_pc = handler.handler_pc as usize;
        if h_pc < inst_count {
            is_block_start[h_pc] = true;
        }
        if let Some(f_pc) = handler.finally_pc
            && (f_pc as usize) < inst_count
        {
            is_block_start[f_pc as usize] = true;
        }
        let catch_reg = handler.catch_reg as usize;
        if catch_reg < num_regs {
            used_masks[catch_reg] |= 1 << RegType::Ref.to_code();
        }
    }
    for (pc, inst) in compiled_fn.instructions.iter().enumerate() {
        let opcode = OpCode::from_raw_u8(inst.raw_opcode())?;
        match opcode {
            OpCode::Jump | OpCode::Switch => {
                let target = ((pc as i32) + inst.jump_offset()) as usize;
                if target >= inst_count {
                    return None;
                }
                is_block_start[target] = true;
            }
            OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
                let target = ((pc as i32) + inst.jump_offset()) as usize;
                if target >= inst_count || pc + 1 >= inst_count {
                    return None;
                }
                is_block_start[target] = true;
                is_block_start[pc + 1] = true;
            }
            OpCode::JumpIfI32Imm
            | OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32
            | OpCode::JumpIfLtI64
            | OpCode::JumpIfLteI64
            | OpCode::JumpIfLtF64
            | OpCode::JumpIfLteF64
            | OpCode::ForLoopI32
            | OpCode::GetArrayJumpIfFalse
            | OpCode::GetArrayJumpIfTrue => {
                let target = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                if target >= inst_count || pc + 1 >= inst_count {
                    return None;
                }
                is_block_start[target] = true;
                is_block_start[pc + 1] = true;
            }
            _ => {}
        }
    }

    let mark_read = |reg: u16,
                     ty: RegType,
                     used: &mut [u8],
                     cur: &mut [Option<RegType>],
                     params: &mut [Option<RegType>],
                     written: &[bool]|
     -> bool {
        let idx = reg as usize;
        if idx >= used.len() {
            return false;
        }
        used[idx] |= 1 << ty.to_code();
        if cur[idx].is_some_and(|prev| prev != ty)
            || (cur[idx].is_none() && (idx >= params.len() || written[idx]))
            || (idx < params.len()
                && !written[idx]
                && params[idx].is_some_and(|param_ty| param_ty != ty))
        {
            used[idx] |= 1 << RegType::Boxed.to_code();
        }
        if idx < params.len() && !written[idx] && params[idx].is_none() {
            params[idx] = Some(ty);
        }
        if cur[idx].is_none() {
            cur[idx] = Some(ty);
        }
        true
    };

    let mark_write = |reg: u16,
                      ty: RegType,
                      used: &mut [u8],
                      cur: &mut [Option<RegType>],
                      written: &mut [bool]|
     -> bool {
        let idx = reg as usize;
        if idx >= used.len() {
            return false;
        }
        used[idx] |= 1 << ty.to_code();
        cur[idx] = Some(ty);
        if idx < written.len() {
            written[idx] = true;
        }
        true
    };

    let mut reachable_inst = vec![false; inst_count];
    for _iter in 0..3 {
        // Recompute per-instruction bool_args on each inference pass so stale bits from
        // earlier passes never survive register overwrites.
        for inst_ty in &mut inst_types {
            inst_ty.bool_args = 0;
        }
        let mut block_in: Vec<Option<Vec<Option<RegType>>>> = vec![None; inst_count];
        let mut block_written: Vec<Option<Vec<bool>>> = vec![None; inst_count];
        if inst_count > 0 {
            let mut entry_ty = vec![None; num_regs];
            for &ref_reg in &compiled_fn.reference_registers {
                let idx = ref_reg as usize;
                if idx < num_regs {
                    entry_ty[idx] = Some(RegType::Ref);
                }
            }
            for (idx, &pty) in param_types.iter().enumerate() {
                if pty.is_some() {
                    entry_ty[idx] = pty;
                }
            }
            block_in[0] = Some(entry_ty);
            block_written[0] = Some(vec![false; param_count]);
        }
        let mut worklist: Vec<usize> = if inst_count > 0 { vec![0] } else { Vec::new() };
        let mut in_queue = vec![false; inst_count];
        if inst_count > 0 {
            in_queue[0] = true;
        }

        let join_block = |target: usize,
                          cur: &[Option<RegType>],
                          written: &[bool],
                          b_in: &mut [Option<Vec<Option<RegType>>>],
                          b_written: &mut [Option<Vec<bool>>],
                          wl: &mut Vec<usize>,
                          inq: &mut [bool]| {
            let mut changed = false;
            match (&mut b_in[target], &mut b_written[target]) {
                (None, _) => {
                    b_in[target] = Some(cur.to_vec());
                    b_written[target] = Some(written.to_vec());
                    changed = true;
                }
                (Some(ex_ty), Some(ex_wr)) => {
                    for (slot, &inc) in ex_ty.iter_mut().zip(cur.iter()) {
                        if slot.is_some() && *slot != inc {
                            *slot = None;
                            changed = true;
                        }
                    }
                    for (slot, &inc) in ex_wr.iter_mut().zip(written.iter()) {
                        if !*slot && inc {
                            *slot = true;
                            changed = true;
                        }
                    }
                }
                _ => {}
            }
            if changed && !inq[target] {
                inq[target] = true;
                wl.push(target);
            }
        };

        while let Some(block_pc) = worklist.pop() {
            in_queue[block_pc] = false;
            let Some(mut current_ty) = block_in[block_pc].clone() else {
                continue;
            };
            let Some(mut written_param) = block_written[block_pc].clone() else {
                continue;
            };
            for pc in block_pc..inst_count {
                *last_pc = pc;
                if pc > block_pc && is_block_start[pc] {
                    join_block(
                        pc,
                        &current_ty,
                        &written_param,
                        &mut block_in,
                        &mut block_written,
                        &mut worklist,
                        &mut in_queue,
                    );
                    break;
                }
                reachable_inst[pc] = true;
                let inst = compiled_fn.instructions[pc];
                let opcode = OpCode::from_raw_u8(inst.raw_opcode())?;
                if matches!(
                    opcode,
                    OpCode::AddI32
                        | OpCode::SubI32
                        | OpCode::MulI32
                        | OpCode::DivI32
                        | OpCode::ModI32
                        | OpCode::DivU32
                        | OpCode::ModU32
                        | OpCode::Band
                        | OpCode::Bor
                        | OpCode::Bxor
                        | OpCode::Shl
                        | OpCode::Shr
                        | OpCode::Lshr
                        | OpCode::NegI32
                        | OpCode::Bnot
                        | OpCode::AddI32Imm
                        | OpCode::SubI32Imm
                        | OpCode::MulI32Imm
                        | OpCode::ModI32Imm
                        | OpCode::AddBandI32
                        | OpCode::AddI64
                        | OpCode::SubI64
                        | OpCode::MulI64
                        | OpCode::DivI64
                        | OpCode::ModI64
                        | OpCode::DivU64
                        | OpCode::ModU64
                        | OpCode::NegI64
                        | OpCode::AddI64Imm
                        | OpCode::AddF64
                        | OpCode::SubF64
                        | OpCode::MulF64
                        | OpCode::DivF64
                        | OpCode::ModF64
                        | OpCode::NegF64
                        | OpCode::AddF64Imm
                        | OpCode::SubF64Imm
                        | OpCode::MulF64Imm
                        | OpCode::MulAddF64
                        | OpCode::ConvIToF
                        | OpCode::ConvFToI
                        | OpCode::ArrayLength
                        | OpCode::GetFieldI32
                        | OpCode::GetFieldF64
                        | OpCode::GetStatic
                        | OpCode::GetStaticDirect
                        | OpCode::GetStaticGlobal
                        | OpCode::AllocObject
                        | OpCode::AllocObjectExtern
                        | OpCode::AllocArray
                        | OpCode::AllocTuple
                        | OpCode::CastCheck
                        | OpCode::ForLoopI32
                        | OpCode::LoadConst
                        | OpCode::LoadI32
                        | OpCode::LoadI64
                        | OpCode::LoadF64
                        | OpCode::LoadNull
                ) && let Some(is_bool) = is_bool_reg.get_mut(inst.dst() as usize)
                {
                    *is_bool = false;
                }
                match opcode {
                    OpCode::Nop | OpCode::Jump | OpCode::Switch => {}
                    OpCode::Mov => {
                        let src_idx = inst.src1() as usize;
                        let dst_idx = inst.dst() as usize;
                        if src_idx >= num_regs || dst_idx >= num_regs {
                            return None;
                        }
                        // Only adopt the source register's type (or downstream consumer type), never
                        // stale types previously held in `dst`.
                        let chosen = current_ty[src_idx].or(inst_types[pc].dst_ty).or_else(|| {
                            infer_next_consumer_type(&compiled_fn.instructions, pc, inst.dst())
                        });
                        if let Some(reg_ty) = chosen {
                            inst_types[pc].src_ty = Some(reg_ty);
                            inst_types[pc].dst_ty = Some(reg_ty);
                            mark_read(
                                inst.src1(),
                                reg_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            );
                            mark_write(
                                inst.dst(),
                                reg_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            );
                            if dst_idx < is_bool_reg.len() && src_idx < is_bool_reg.len() {
                                is_bool_reg[dst_idx] = is_bool_reg[src_idx];
                            }
                        } else {
                            current_ty[dst_idx] = None;
                            if dst_idx < written_param.len() {
                                written_param[dst_idx] = true;
                            }
                        }
                    }
                    OpCode::LoadI32 | OpCode::LoadBool => {
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = opcode == OpCode::LoadBool;
                        }
                        if !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::LoadI64 => {
                        if !mark_write(
                            inst.dst(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::LoadF64 => {
                        inst_types[pc].dst_ty = Some(RegType::F64);
                        if !mark_write(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::LoadNull => {
                        if !mark_write(
                            inst.dst(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::LoadConst => {
                        use solix_common::bytecode::ConstantPoolValue;
                        let const_ty =
                            match const_pool.and_then(|pool| pool.get(inst.imm32() as usize)) {
                                Some(ConstantPoolValue::Int64(_)) => RegType::I64,
                                Some(ConstantPoolValue::Float64(_)) => RegType::F64,
                                _ => RegType::Ref,
                            };
                        inst_types[pc].dst_ty = Some(const_ty);
                        if !mark_write(
                            inst.dst(),
                            const_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AddI32
                    | OpCode::SubI32
                    | OpCode::MulI32
                    | OpCode::DivI32
                    | OpCode::ModI32
                    | OpCode::DivU32
                    | OpCode::ModU32 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::Band | OpCode::Bor | OpCode::Bxor => {
                        // Avoid locking unknown polymorphic operands to I32 before backedges
                        // propagate I64; widen mixed I32/I64 operands to I64 to match `fast.rs`.
                        let lhs_ty = current_ty.get(inst.src1() as usize).copied().flatten();
                        let rhs_ty = current_ty.get(inst.src2() as usize).copied().flatten();
                        let op_ty_opt =
                            if lhs_ty == Some(RegType::I64) || rhs_ty == Some(RegType::I64) {
                                Some(RegType::I64)
                            } else {
                                lhs_ty
                                    .or(rhs_ty)
                                    .or(inst_types[pc].dst_ty)
                                    .or_else(|| {
                                        infer_next_consumer_type(
                                            &compiled_fn.instructions,
                                            pc,
                                            inst.dst(),
                                        )
                                    })
                                    .or(if _iter == 2 { Some(RegType::I32) } else { None })
                            };
                        if let Some(op_ty) = op_ty_opt {
                            let src1_ty = lhs_ty.unwrap_or(op_ty);
                            let src2_ty = rhs_ty.unwrap_or(op_ty);
                            inst_types[pc].src_ty = Some(src1_ty);
                            inst_types[pc].src2_ty = Some(src2_ty);
                            inst_types[pc].dst_ty = Some(op_ty);
                            if !mark_read(
                                inst.src1(),
                                src1_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            ) || !mark_read(
                                inst.src2(),
                                src2_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            ) || !mark_write(
                                inst.dst(),
                                op_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            ) {
                                return None;
                            }
                        }
                    }
                    OpCode::Shl | OpCode::Shr | OpCode::Lshr => {
                        let lhs_ty_opt = current_ty
                            .get(inst.src1() as usize)
                            .copied()
                            .flatten()
                            .or(inst_types[pc].dst_ty)
                            .or_else(|| {
                                infer_next_consumer_type(&compiled_fn.instructions, pc, inst.dst())
                            })
                            .or(if _iter == 2 { Some(RegType::I32) } else { None });
                        let rhs_ty_opt = current_ty
                            .get(inst.src2() as usize)
                            .copied()
                            .flatten()
                            .or(if _iter == 2 { Some(RegType::I32) } else { None });
                        if let (Some(lhs_ty), Some(rhs_ty)) = (lhs_ty_opt, rhs_ty_opt) {
                            inst_types[pc].src_ty = Some(lhs_ty);
                            inst_types[pc].src2_ty = Some(rhs_ty);
                            inst_types[pc].dst_ty = Some(lhs_ty);
                            if !mark_read(
                                inst.src1(),
                                lhs_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            ) || !mark_read(
                                inst.src2(),
                                rhs_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            ) || !mark_write(
                                inst.dst(),
                                lhs_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            ) {
                                return None;
                            }
                        }
                    }
                    OpCode::NegI32 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::Bnot => {
                        let op_ty_opt = current_ty
                            .get(inst.src1() as usize)
                            .copied()
                            .flatten()
                            .or(inst_types[pc].dst_ty)
                            .or_else(|| {
                                infer_next_consumer_type(&compiled_fn.instructions, pc, inst.dst())
                            })
                            .or(if _iter == 2 { Some(RegType::I32) } else { None });
                        if let Some(op_ty) = op_ty_opt {
                            inst_types[pc].src_ty = Some(op_ty);
                            inst_types[pc].dst_ty = Some(op_ty);
                            if !mark_read(
                                inst.src1(),
                                op_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            ) || !mark_write(
                                inst.dst(),
                                op_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            ) {
                                return None;
                            }
                        }
                    }
                    OpCode::Not => {
                        let src_ty_opt = current_ty
                            .get(inst.src1() as usize)
                            .copied()
                            .flatten()
                            .or(inst_types[pc].src_ty)
                            .or(if _iter == 2 { Some(RegType::I32) } else { None });
                        let Some(src_ty) = src_ty_opt else {
                            continue;
                        };
                        inst_types[pc].src_ty = Some(src_ty);
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = true;
                        }
                        if !mark_read(
                            inst.src1(),
                            src_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AddI32Imm
                    | OpCode::SubI32Imm
                    | OpCode::MulI32Imm
                    | OpCode::ModI32Imm => {
                        if !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AddBandI32 => {
                        if !mark_read(
                            u16::from(inst.flags()),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AddI64
                    | OpCode::SubI64
                    | OpCode::MulI64
                    | OpCode::DivI64
                    | OpCode::ModI64
                    | OpCode::DivU64
                    | OpCode::ModU64 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::NegI64 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AddI64Imm => {
                        if !mark_read(
                            inst.src1(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AddF64
                    | OpCode::SubF64
                    | OpCode::MulF64
                    | OpCode::DivF64
                    | OpCode::ModF64 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::NegF64 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AddF64Imm | OpCode::SubF64Imm | OpCode::MulF64Imm => {
                        if !mark_read(
                            inst.src1(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::MulAddF64 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            u16::from(inst.flags()),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::EqI32
                    | OpCode::NeqI32
                    | OpCode::LtI32
                    | OpCode::LteI32
                    | OpCode::GtI32
                    | OpCode::GteI32
                    | OpCode::LtU32
                    | OpCode::LteU32
                    | OpCode::GtU32
                    | OpCode::GteU32
                    | OpCode::EqBool
                    | OpCode::NeqBool => {
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = true;
                        }
                        if !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::EqI64
                    | OpCode::NeqI64
                    | OpCode::LtI64
                    | OpCode::LteI64
                    | OpCode::GtI64
                    | OpCode::GteI64
                    | OpCode::LtU64
                    | OpCode::LteU64
                    | OpCode::GtU64
                    | OpCode::GteU64 => {
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = true;
                        }
                        if !mark_read(
                            inst.src1(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::LtF64
                    | OpCode::LteF64
                    | OpCode::GtF64
                    | OpCode::GteF64
                    | OpCode::EqF64
                    | OpCode::NeqF64 => {
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = true;
                        }
                        if !mark_read(
                            inst.src1(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
                        let cond_ty = current_ty
                            .get(inst.dst() as usize)
                            .copied()
                            .flatten()
                            .unwrap_or(RegType::I32);
                        inst_types[pc].src_ty = Some(cond_ty);
                        if !mark_read(
                            inst.dst(),
                            cond_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::JumpIfI32Imm => {
                        if !mark_read(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::JumpIfLtI32
                    | OpCode::JumpIfLteI32
                    | OpCode::JumpIfGtI32
                    | OpCode::JumpIfGteI32
                    | OpCode::JumpIfEqI32
                    | OpCode::JumpIfNeqI32 => {
                        if !mark_read(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::JumpIfLtI64 | OpCode::JumpIfLteI64 => {
                        if !mark_read(
                            inst.dst(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src1(),
                            RegType::I64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::JumpIfLtF64 | OpCode::JumpIfLteF64 => {
                        if !mark_read(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src1(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::ForLoopI32 => {
                        if !mark_read(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                        if (inst.flags() & 0x80) != 0
                            && !mark_read(
                                u16::from(inst.flags() & 0x1F),
                                RegType::I32,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            )
                        {
                            return None;
                        }
                        mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        );
                    }
                    OpCode::ConvIToF => {
                        let src_ty = current_ty
                            .get(inst.src1() as usize)
                            .copied()
                            .flatten()
                            .unwrap_or(RegType::I32);
                        inst_types[pc].src_ty = Some(src_ty);
                        if !mark_read(
                            inst.src1(),
                            src_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::ConvFToI => {
                        let dst_ty =
                            infer_next_consumer_type(&compiled_fn.instructions, pc, inst.dst())
                                .or(inst_types[pc].dst_ty)
                                .unwrap_or(RegType::I64);
                        inst_types[pc].dst_ty = Some(dst_ty);
                        if !mark_read(
                            inst.src1(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            dst_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::CastCheck => {
                        let tag = inst.flags();
                        let dst_ty = match tag {
                            1..=3 | 5..=7 | 11 | 12 => RegType::I32,
                            4 | 8 => RegType::I64,
                            9 | 10 => RegType::F64,
                            13 | 14 => RegType::Ref,
                            _ => {
                                infer_next_consumer_type(&compiled_fn.instructions, pc, inst.dst())
                                    .unwrap_or(RegType::Ref)
                            }
                        };
                        let src_reg = inst.src1() as usize;
                        let src_ty = if tag == 11
                            && current_ty[src_reg] == Some(RegType::I32)
                            && is_bool_reg.get(src_reg).copied().unwrap_or(false)
                        {
                            RegType::I32
                        } else if matches!(tag, 1..=10 | 12) {
                            current_ty[src_reg]
                                .filter(|ty| {
                                    matches!(ty, RegType::I32 | RegType::I64 | RegType::F64)
                                })
                                .unwrap_or(RegType::Boxed)
                        } else {
                            current_ty[src_reg].unwrap_or(RegType::Boxed)
                        };
                        inst_types[pc].src_ty = Some(src_ty);
                        inst_types[pc].dst_ty = Some(dst_ty);
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = tag == 11;
                        }
                        if !mark_read(
                            inst.src1(),
                            src_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            dst_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::AllocObject | OpCode::AllocObjectExtern | OpCode::AllocArray => {
                        if opcode == OpCode::AllocArray
                            && !mark_read(
                                inst.src1(),
                                RegType::I32,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            )
                        {
                            return None;
                        }
                        if !mark_write(
                            inst.dst(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::ArrayLength => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::GetFieldI32 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::GetFieldF64 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::SetFieldI32 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::SetFieldF64 => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.dst(),
                            RegType::F64,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::IncRef | OpCode::DecRef => {
                        let ty = match current_ty.get(inst.dst() as usize).copied().flatten() {
                            Some(RegType::Ref) => RegType::Ref,
                            _ => RegType::Boxed,
                        };
                        if !mark_read(
                            inst.dst(),
                            ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::EqRef | OpCode::NeqRef | OpCode::EqString | OpCode::NeqString => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = true;
                        }
                    }
                    OpCode::GetField => {
                        let raw_flags = inst.flags();
                        let is_generic_fn = compiled_fn.symbol.contains('<');
                        let (field_ty, is_bool_field) = if (raw_flags & 1) != 0 {
                            (RegType::Ref, false)
                        } else {
                            match raw_flags {
                                2 | 4 | 6 | 8 | 10 | 12 | 22 => (RegType::I32, raw_flags == 22),
                                14 | 16 => (RegType::I64, false),
                                18 | 20 => (RegType::F64, false),
                                24 if is_generic_fn => (RegType::Boxed, false),
                                24 => (RegType::Ref, false),
                                _ => {
                                    let inferred = infer_next_consumer_type(
                                        &compiled_fn.instructions,
                                        pc,
                                        inst.dst(),
                                    )
                                    .unwrap_or(RegType::Boxed);
                                    (inferred, false)
                                }
                            }
                        };
                        inst_types[pc].dst_ty = Some(field_ty);
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = is_bool_field;
                        }
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            field_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::SetField => {
                        let raw_flags = inst.flags();
                        let is_generic_fn = compiled_fn.symbol.contains('<');
                        let field_tag =
                            (raw_flags & !solix_common::bytecode::instruction::FLAG_MOVE) >> 1;
                        let field_ty =
                            if (raw_flags & solix_common::bytecode::instruction::FLAG_WEAK) != 0 {
                                RegType::Ref
                            } else {
                                match field_tag {
                                    1..=6 | 11 => RegType::I32,
                                    7 | 8 => RegType::I64,
                                    9 | 10 => RegType::F64,
                                    12 if is_generic_fn => current_ty
                                        .get(inst.dst() as usize)
                                        .copied()
                                        .flatten()
                                        .unwrap_or(RegType::Boxed),
                                    12 => RegType::Ref,
                                    _ => current_ty
                                        .get(inst.dst() as usize)
                                        .copied()
                                        .flatten()
                                        .unwrap_or(RegType::Boxed),
                                }
                            };
                        inst_types[pc].src_ty = Some(field_ty);
                        if field_ty == RegType::I32
                            && (field_tag == 11
                                || is_bool_reg
                                    .get(inst.dst() as usize)
                                    .copied()
                                    .unwrap_or(false))
                        {
                            inst_types[pc].bool_args |= 1;
                        }
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.dst(),
                            field_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::GetArray => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                        let dst_ty =
                            infer_next_consumer_type(&compiled_fn.instructions, pc, inst.dst())
                                .or(inst_types[pc].dst_ty);
                        if let Some(ty) = dst_ty {
                            inst_types[pc].dst_ty = Some(ty);
                            mark_write(
                                inst.dst(),
                                ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            );
                        } else if let Some(slot) = current_ty.get_mut(inst.dst() as usize) {
                            *slot = None;
                        }
                    }
                    OpCode::SetArray => {
                        if !mark_read(
                            inst.dst(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                        if let Some(val_ty) =
                            current_ty.get(inst.src2() as usize).copied().flatten()
                        {
                            inst_types[pc].src_ty = Some(val_ty);
                            if val_ty == RegType::I32
                                && is_bool_reg
                                    .get(inst.src2() as usize)
                                    .copied()
                                    .unwrap_or(false)
                            {
                                inst_types[pc].bool_args |= 1;
                            }
                            mark_read(
                                inst.src2(),
                                val_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            );
                        }
                    }
                    OpCode::GetArrayJumpIfFalse | OpCode::GetArrayJumpIfTrue => {
                        if !mark_read(
                            inst.dst(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src1(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::GetStatic | OpCode::GetStaticDirect | OpCode::GetStaticGlobal => {
                        let dst = inst.dst();
                        if (dst as usize) >= num_regs {
                            return None;
                        }
                        let static_slot_key = match opcode {
                            OpCode::GetStatic => {
                                Some(compiled_fn.static_base_offset + inst.imm32())
                            }
                            OpCode::GetStaticDirect => Some(inst.imm32()),
                            OpCode::GetStaticGlobal => {
                                resolve_const_symbol(const_pool, inst.imm32() as usize)
                                    .and_then(|sym| context.resolve_static_slot(sym))
                            }
                            _ => None,
                        };
                        let dst_ty = infer_next_consumer_type(&compiled_fn.instructions, pc, dst)
                            .or(inst_types[pc].dst_ty)
                            .or_else(|| {
                                static_slot_key
                                    .and_then(|key| local_static_types.get(&key).copied())
                            });
                        if let Some(ty) = dst_ty {
                            inst_types[pc].dst_ty = Some(ty);
                            if !mark_write(
                                dst,
                                ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            ) {
                                return None;
                            }
                        } else {
                            inst_types[pc].dst_ty = Some(RegType::Boxed);
                            if !mark_write(
                                dst,
                                RegType::Boxed,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            ) {
                                return None;
                            }
                        }
                    }
                    OpCode::SetStatic | OpCode::SetStaticDirect | OpCode::SetStaticGlobal => {
                        let src_reg = inst.dst();
                        if (src_reg as usize) >= num_regs {
                            return None;
                        }
                        let inferred = current_ty[src_reg as usize].or_else(|| {
                            if compiled_fn.reference_registers.contains(&src_reg) {
                                Some(RegType::Ref)
                            } else {
                                None
                            }
                        });
                        if let Some(ty) = inferred {
                            if let Some(slot_key) = match opcode {
                                OpCode::SetStatic => {
                                    Some(compiled_fn.static_base_offset + inst.imm32())
                                }
                                OpCode::SetStaticDirect => Some(inst.imm32()),
                                OpCode::SetStaticGlobal => {
                                    resolve_const_symbol(const_pool, inst.imm32() as usize)
                                        .and_then(|sym| context.resolve_static_slot(sym))
                                }
                                _ => None,
                            } {
                                local_static_types.insert(slot_key, ty);
                            }
                            inst_types[pc].src_ty = Some(ty);
                            if ty == RegType::I32
                                && is_bool_reg.get(src_reg as usize).copied().unwrap_or(false)
                            {
                                inst_types[pc].bool_args = 1;
                            }
                            if !mark_read(
                                src_reg,
                                ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            ) {
                                return None;
                            }
                        }
                    }
                    OpCode::PackClosure => {
                        let cap_base = inst.arg_base() as usize;
                        let cap_count = inst.arg_count() as usize;
                        if cap_count > 16 || cap_base + cap_count > num_regs {
                            return None;
                        }
                        for cap_idx in 0..cap_count {
                            let reg = (cap_base + cap_idx) as u16;
                            let inferred = current_ty[cap_base + cap_idx].or_else(|| {
                                if compiled_fn.reference_registers.contains(&reg) {
                                    Some(RegType::Ref)
                                } else {
                                    None
                                }
                            });
                            if let Some(ty) = inferred {
                                inst_types[pc].call_args[cap_idx] = Some(ty);
                                if ty == RegType::I32
                                    && is_bool_reg
                                        .get(cap_base + cap_idx)
                                        .copied()
                                        .unwrap_or(false)
                                {
                                    inst_types[pc].bool_args |= 1u32 << cap_idx;
                                }
                                mark_read(
                                    reg,
                                    ty,
                                    &mut used_masks,
                                    &mut current_ty,
                                    &mut param_types,
                                    &written_param,
                                );
                            }
                        }
                        if inst.call_dst() as usize != u16::MAX as usize
                            && let Some(is_bool) = is_bool_reg.get_mut(inst.call_dst() as usize)
                        {
                            *is_bool = false;
                        }
                        if !mark_write(
                            inst.call_dst(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::CallDirect
                    | OpCode::TailCallDirect
                    | OpCode::CallNativeDirect
                    | OpCode::CallSymbol
                    | OpCode::CallExtern
                    | OpCode::CallVirtual
                    | OpCode::CallVirtualDirect
                    | OpCode::CallInterface
                    | OpCode::CallCallable => {
                        let is_method_call = matches!(
                            opcode,
                            OpCode::CallVirtual | OpCode::CallVirtualDirect | OpCode::CallInterface
                        );
                        let is_self_call =
                            matches!(opcode, OpCode::CallDirect | OpCode::TailCallDirect)
                                && u32::from(inst.call_target()) == func_id;
                        if opcode == OpCode::CallCallable
                            && !mark_read(
                                inst.call_target(),
                                RegType::Ref,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            )
                        {
                            return None;
                        }
                        let arg_base = inst.arg_base() as usize;
                        let arg_count = inst.arg_count() as usize;
                        if arg_count > MAX_JIT_CALL_ARGS
                            || arg_base + arg_count > num_regs
                            || (is_method_call && arg_count == 0)
                        {
                            return None;
                        }
                        for arg_idx in 0..arg_count {
                            let reg = (arg_base + arg_idx) as u16;
                            let inferred = if is_method_call && arg_idx == 0 {
                                Some(RegType::Ref)
                            } else {
                                current_ty[arg_base + arg_idx].or_else(|| {
                                    if is_self_call {
                                        param_types.get(arg_idx).copied().flatten()
                                    } else {
                                        None
                                    }
                                })
                            };
                            if let Some(ty) = inferred {
                                inst_types[pc].call_args[arg_idx] = Some(ty);
                                if ty == RegType::I32
                                    && arg_idx < MAX_JIT_CALL_ARGS
                                    && is_bool_reg
                                        .get(arg_base + arg_idx)
                                        .copied()
                                        .unwrap_or(false)
                                {
                                    inst_types[pc].bool_args |= 1u32 << arg_idx;
                                }
                                mark_read(
                                    reg,
                                    ty,
                                    &mut used_masks,
                                    &mut current_ty,
                                    &mut param_types,
                                    &written_param,
                                );
                            }
                        }
                        let call_dst = inst.call_dst() as usize;
                        if opcode == OpCode::TailCallDirect {
                            let target_ret_ty = engine_slots
                                .get(inst.call_target() as usize)
                                .and_then(|slot| slot.sig.as_ref())
                                .and_then(|sig| sig.return_type)
                                .or_else(|| {
                                    context
                                        .all_functions
                                        .get(inst.call_target() as usize)
                                        .and_then(|func| {
                                            reg_type_from_declared_type(&func.return_type)
                                        })
                                });
                            let declared_ret_ty =
                                reg_type_from_declared_type(&compiled_fn.return_type);
                            let dst_ty = declared_ret_ty
                                .or(inst_types[pc].dst_ty)
                                .or(return_type)
                                .or(target_ret_ty)
                                .or(if is_self_call { return_type } else { None })
                                .or_else(|| {
                                    infer_next_consumer_type(
                                        &compiled_fn.instructions,
                                        pc,
                                        inst.call_dst(),
                                    )
                                })
                                .or_else(|| {
                                    if compiled_fn
                                        .instructions
                                        .get(pc + 1)
                                        .and_then(|next| OpCode::from_raw_u8(next.raw_opcode()))
                                        == Some(OpCode::ReturnValue)
                                    {
                                        reg_type_from_declared_type(&compiled_fn.return_type)
                                    } else {
                                        None
                                    }
                                });
                            if let Some(ty) = dst_ty {
                                inst_types[pc].dst_ty = Some(ty);
                                if return_type.is_none() {
                                    return_type = Some(ty);
                                }
                                if !mark_write(
                                    inst.call_dst(),
                                    ty,
                                    &mut used_masks,
                                    &mut current_ty,
                                    &mut written_param,
                                ) {
                                    return None;
                                }
                            }
                            has_return = true;
                        } else if call_dst < num_regs {
                            let (sync_ret_ty, sync_ret_is_bool) = if opcode == OpCode::CallSymbol {
                                const_pool
                                    .and_then(|pool| pool.get(inst.call_target() as usize))
                                    .and_then(|const_val| match const_val {
                                        solix_common::bytecode::ConstantPoolValue::String(sym) => {
                                            Some((
                                                infer_sync_call_symbol_return_type(sym),
                                                infer_sync_call_symbol_returns_bool(sym),
                                            ))
                                        }
                                        _ => None,
                                    })
                                    .unwrap_or((None, false))
                            } else {
                                (None, false)
                            };
                            let direct_target_id = if matches!(
                                opcode,
                                OpCode::CallDirect
                                    | OpCode::CallNativeDirect
                                    | OpCode::CallVirtualDirect
                            ) {
                                Some(inst.call_target() as usize)
                            } else if opcode == OpCode::CallExtern {
                                resolve_const_symbol(const_pool, inst.call_target() as usize)
                                    .and_then(|sym| context.resolve_function_symbol(sym))
                                    .map(|gid| gid as usize)
                            } else {
                                None
                            };
                            let (virtual_common_ret_ty, virtual_all_bool) = if opcode
                                == OpCode::CallVirtual
                            {
                                let vtable_slot = (inst.call_target() & 0x7FFF) as usize;
                                let mut common_ty: Option<Option<RegType>> = None;
                                let mut all_bool: Option<bool> = None;
                                for row in &context.flat_vtables {
                                    if let Some(&gid) = row.get(vtable_slot) {
                                        let tid = gid as usize;
                                        let is_b = engine_slots
                                            .get(tid)
                                            .and_then(|slot| slot.sig.as_ref())
                                            .is_some_and(|sig| sig.returns_bool)
                                            || context.all_functions.get(tid).is_some_and(|func| {
                                                declared_type_is_bool(&func.return_type)
                                            });
                                        all_bool = Some(all_bool.unwrap_or(true) && is_b);
                                        let cand_ty = engine_slots
                                            .get(tid)
                                            .and_then(|slot| slot.sig.as_ref())
                                            .and_then(|sig| sig.return_type)
                                            .or_else(|| {
                                                context.all_functions.get(tid).and_then(|func| {
                                                    reg_type_from_declared_type(&func.return_type)
                                                })
                                            });
                                        common_ty = Some(match common_ty {
                                            None => cand_ty,
                                            Some(prev) if prev == cand_ty => prev,
                                            Some(_) => None,
                                        });
                                    }
                                }
                                (common_ty.flatten(), all_bool.unwrap_or(false))
                            } else if opcode == OpCode::CallInterface {
                                let iface_id = (inst.call_target() >> 8) as usize;
                                let iface_slot = (inst.call_target() & 0xFF) as usize;
                                let mut common_ty: Option<Option<RegType>> = None;
                                let mut all_bool: Option<bool> = None;
                                for ifaces in &context.flat_itables {
                                    if let Some(&gid) =
                                        ifaces.get(iface_id).and_then(|row| row.get(iface_slot))
                                    {
                                        let tid = gid as usize;
                                        let is_b = engine_slots
                                            .get(tid)
                                            .and_then(|slot| slot.sig.as_ref())
                                            .is_some_and(|sig| sig.returns_bool)
                                            || context.all_functions.get(tid).is_some_and(|func| {
                                                declared_type_is_bool(&func.return_type)
                                            });
                                        all_bool = Some(all_bool.unwrap_or(true) && is_b);
                                        let cand_ty = engine_slots
                                            .get(tid)
                                            .and_then(|slot| slot.sig.as_ref())
                                            .and_then(|sig| sig.return_type)
                                            .or_else(|| {
                                                context.all_functions.get(tid).and_then(|func| {
                                                    reg_type_from_declared_type(&func.return_type)
                                                })
                                            });
                                        common_ty = Some(match common_ty {
                                            None => cand_ty,
                                            Some(prev) if prev == cand_ty => prev,
                                            Some(_) => None,
                                        });
                                    }
                                }
                                (common_ty.flatten(), all_bool.unwrap_or(false))
                            } else {
                                (None, false)
                            };
                            let target_returns_bool = virtual_all_bool
                                || direct_target_id.is_some_and(|tid| {
                                    engine_slots
                                        .get(tid)
                                        .and_then(|slot| slot.sig.as_ref())
                                        .is_some_and(|sig| sig.returns_bool)
                                        || context.all_functions.get(tid).is_some_and(|func| {
                                            declared_type_is_bool(&func.return_type)
                                        })
                                });
                            if let Some(is_bool) = is_bool_reg.get_mut(call_dst) {
                                *is_bool = sync_ret_is_bool || target_returns_bool;
                            }
                            let dst_ty = sync_ret_ty
                                .or_else(|| {
                                    infer_next_consumer_type(
                                        &compiled_fn.instructions,
                                        pc,
                                        inst.call_dst(),
                                    )
                                })
                                .or(inst_types[pc].dst_ty)
                                .or_else(|| {
                                    let next = compiled_fn.instructions.get(pc + 1)?;
                                    if OpCode::from_raw_u8(next.raw_opcode())
                                        == Some(OpCode::ReturnValue)
                                        && next.dst() == inst.call_dst()
                                    {
                                        reg_type_from_declared_type(&compiled_fn.return_type)
                                    } else {
                                        None
                                    }
                                })
                                .or(virtual_common_ret_ty)
                                .or_else(|| {
                                    direct_target_id.and_then(|tid| {
                                        engine_slots
                                            .get(tid)
                                            .and_then(|slot| slot.sig.as_ref())
                                            .and_then(|sig| sig.return_type)
                                            .or_else(|| {
                                                if is_method_call
                                                    && compiled_fn.symbol.contains('<')
                                                {
                                                    None
                                                } else {
                                                    context.all_functions.get(tid).and_then(
                                                        |func| {
                                                            reg_type_from_declared_type(
                                                                &func.return_type,
                                                            )
                                                        },
                                                    )
                                                }
                                            })
                                    })
                                })
                                .or(if is_self_call { return_type } else { None })
                                .or_else(|| {
                                    infer_next_consumer_type(
                                        &compiled_fn.instructions,
                                        pc,
                                        inst.call_dst(),
                                    )
                                });
                            if let Some(ty) = dst_ty {
                                inst_types[pc].dst_ty = Some(ty);
                                mark_write(
                                    inst.call_dst(),
                                    ty,
                                    &mut used_masks,
                                    &mut current_ty,
                                    &mut written_param,
                                );
                            } else {
                                current_ty[call_dst] = None;
                                if call_dst < written_param.len() {
                                    written_param[call_dst] = true;
                                }
                            }
                            if opcode == OpCode::TailCallDirect {
                                has_return = true;
                            }
                        }
                    }
                    OpCode::Throw => {
                        has_return = true;
                        let exc_reg = inst.dst();
                        let exc_ty = current_ty
                            .get(exc_reg as usize)
                            .copied()
                            .flatten()
                            .unwrap_or(RegType::Ref);
                        inst_types[pc].src_ty = Some(exc_ty);
                        if !mark_read(
                            exc_reg,
                            exc_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::Return => {
                        has_return = true;
                    }
                    OpCode::AllocTuple => {
                        if !mark_write(
                            inst.dst(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::GetTuple => {
                        let dst_ty = inst_types[pc]
                            .dst_ty
                            .or_else(|| {
                                infer_next_consumer_type(&compiled_fn.instructions, pc, inst.dst())
                            })
                            .unwrap_or(RegType::Boxed);
                        inst_types[pc].dst_ty = Some(dst_ty);
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            dst_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::TupleInstanceof => {
                        if !mark_read(
                            inst.src1(),
                            RegType::Ref,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_read(
                            inst.src2(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = true;
                        }
                    }
                    OpCode::Instanceof => {
                        let src_ty = current_ty
                            .get(inst.src1() as usize)
                            .copied()
                            .flatten()
                            .unwrap_or(RegType::Ref);
                        inst_types[pc].src_ty = Some(src_ty);
                        if !mark_read(
                            inst.src1(),
                            src_ty,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) || !mark_write(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut written_param,
                        ) {
                            return None;
                        }
                        if (inst.dst() as usize) < is_bool_reg.len() {
                            is_bool_reg[inst.dst() as usize] = true;
                        }
                    }
                    OpCode::UnpackCaptures => {
                        let cap_base = inst.arg_base() as usize;
                        let cap_count = inst.arg_count() as usize;
                        if cap_count > 16 || cap_base + cap_count > num_regs {
                            return None;
                        }
                        for (cap_idx, cap_ty_slot) in inst_types[pc]
                            .call_args
                            .iter_mut()
                            .enumerate()
                            .take(cap_count)
                        {
                            let reg = (cap_base + cap_idx) as u16;
                            let cap_ty = (*cap_ty_slot)
                                .or_else(|| {
                                    infer_next_consumer_type(&compiled_fn.instructions, pc, reg)
                                })
                                .unwrap_or(RegType::Boxed);
                            *cap_ty_slot = Some(cap_ty);
                            if !mark_write(
                                reg,
                                cap_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut written_param,
                            ) {
                                return None;
                            }
                        }
                    }
                    OpCode::Exit => {
                        has_return = true;
                        if !mark_read(
                            inst.dst(),
                            RegType::I32,
                            &mut used_masks,
                            &mut current_ty,
                            &mut param_types,
                            &written_param,
                        ) {
                            return None;
                        }
                    }
                    OpCode::ReturnValue => {
                        has_return = true;
                        let reg_is_bool = is_bool_reg
                            .get(inst.dst() as usize)
                            .copied()
                            .unwrap_or(false);
                        returns_bool = match returns_bool {
                            None => Some(reg_is_bool),
                            Some(prev) => Some(prev && reg_is_bool),
                        };
                        let chosen = current_ty
                            .get(inst.dst() as usize)
                            .copied()
                            .flatten()
                            .or(return_type);
                        if let Some(ty) = chosen {
                            let effective_ty = if let Some(prev) = return_type
                                && prev != ty
                            {
                                return_type = Some(RegType::Boxed);
                                RegType::Boxed
                            } else {
                                return_type = Some(ty);
                                ty
                            };
                            inst_types[pc].src_ty = Some(effective_ty);
                            inst_types[pc].bool_args = u32::from(reg_is_bool);
                            mark_read(
                                inst.dst(),
                                effective_ty,
                                &mut used_masks,
                                &mut current_ty,
                                &mut param_types,
                                &written_param,
                            );
                        }
                    }
                    #[allow(unreachable_patterns)]
                    other => {
                        *failure_reason = format!("unsupported opcode {other:?} at pc {pc}");
                        return None;
                    }
                }
                if !compiled_fn.exception_handlers.is_empty() {
                    let cur_pc = pc as u32;
                    for handler in &compiled_fn.exception_handlers {
                        if cur_pc >= handler.try_start_pc && cur_pc < handler.try_end_pc {
                            let h_pc = handler.handler_pc as usize;
                            if h_pc < inst_count {
                                let mut handler_ty = current_ty.clone();
                                if (handler.catch_reg as usize) < handler_ty.len() {
                                    handler_ty[handler.catch_reg as usize] = Some(RegType::Ref);
                                }
                                join_block(
                                    h_pc,
                                    &handler_ty,
                                    &written_param,
                                    &mut block_in,
                                    &mut block_written,
                                    &mut worklist,
                                    &mut in_queue,
                                );
                            }
                        }
                    }
                }
                match opcode {
                    OpCode::Jump | OpCode::Switch => {
                        let target = ((pc as i32) + inst.jump_offset()) as usize;
                        join_block(
                            target,
                            &current_ty,
                            &written_param,
                            &mut block_in,
                            &mut block_written,
                            &mut worklist,
                            &mut in_queue,
                        );
                        break;
                    }
                    OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
                        let target = ((pc as i32) + inst.jump_offset()) as usize;
                        join_block(
                            target,
                            &current_ty,
                            &written_param,
                            &mut block_in,
                            &mut block_written,
                            &mut worklist,
                            &mut in_queue,
                        );
                        join_block(
                            pc + 1,
                            &current_ty,
                            &written_param,
                            &mut block_in,
                            &mut block_written,
                            &mut worklist,
                            &mut in_queue,
                        );
                        break;
                    }
                    OpCode::JumpIfI32Imm
                    | OpCode::JumpIfLtI32
                    | OpCode::JumpIfLteI32
                    | OpCode::JumpIfGtI32
                    | OpCode::JumpIfGteI32
                    | OpCode::JumpIfEqI32
                    | OpCode::JumpIfNeqI32
                    | OpCode::JumpIfLtI64
                    | OpCode::JumpIfLteI64
                    | OpCode::JumpIfLtF64
                    | OpCode::JumpIfLteF64
                    | OpCode::ForLoopI32
                    | OpCode::GetArrayJumpIfFalse
                    | OpCode::GetArrayJumpIfTrue => {
                        let target = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                        join_block(
                            target,
                            &current_ty,
                            &written_param,
                            &mut block_in,
                            &mut block_written,
                            &mut worklist,
                            &mut in_queue,
                        );
                        join_block(
                            pc + 1,
                            &current_ty,
                            &written_param,
                            &mut block_in,
                            &mut block_written,
                            &mut worklist,
                            &mut in_queue,
                        );
                        break;
                    }
                    OpCode::Return
                    | OpCode::ReturnValue
                    | OpCode::TailCallDirect
                    | OpCode::Throw
                    | OpCode::Exit => {
                        break;
                    }
                    _ => {}
                }
            }
        }
        let boxed_bit = 1u8 << RegType::Boxed.to_code();
        for (idx, param_ty) in param_types.iter_mut().enumerate() {
            let mask = used_masks.get(idx).copied().unwrap_or(0);
            if (mask & boxed_bit) != 0 || (mask & !boxed_bit).count_ones() > 1 {
                *param_ty = Some(RegType::Boxed);
            }
        }
    }

    if !has_return {
        *failure_reason = "no reachable Return/ReturnValue/TailCallDirect/Throw".to_string();
        return None;
    }

    let mut resolved_params = param_types;

    for (pc, inst) in compiled_fn.instructions.iter().enumerate() {
        if !reachable_inst[pc] {
            continue;
        }
        let opcode = OpCode::from_raw_u8(inst.raw_opcode())?;
        match opcode {
            OpCode::Mov => {
                let chosen = inst_types[pc]
                    .src_ty
                    .or(inst_types[pc].dst_ty)
                    .unwrap_or(RegType::Boxed);
                inst_types[pc].src_ty = Some(chosen);
                inst_types[pc].dst_ty = Some(chosen);
                if chosen == RegType::Boxed {
                    used_masks[inst.src1() as usize] |= 1 << RegType::Boxed.to_code();
                    used_masks[inst.dst() as usize] |= 1 << RegType::Boxed.to_code();
                }
            }
            OpCode::GetArray => {
                if inst_types[pc].dst_ty.is_none() {
                    inst_types[pc].dst_ty = Some(RegType::Boxed);
                    used_masks[inst.dst() as usize] |= 1 << RegType::Boxed.to_code();
                }
            }
            OpCode::SetArray
            | OpCode::SetField
            | OpCode::SetStatic
            | OpCode::SetStaticDirect
            | OpCode::SetStaticGlobal => {
                if inst_types[pc].src_ty.is_none() {
                    inst_types[pc].src_ty = Some(RegType::Boxed);
                    let src_reg = match opcode {
                        OpCode::SetArray => inst.src2(),
                        OpCode::SetField => inst.dst(),
                        _ => inst.dst(),
                    };
                    if (src_reg as usize) < used_masks.len() {
                        used_masks[src_reg as usize] |= 1 << RegType::Boxed.to_code();
                    }
                }
            }
            OpCode::ReturnValue => {
                if inst_types[pc].src_ty.is_none() {
                    let ret_ty = return_type.unwrap_or(RegType::Boxed);
                    inst_types[pc].src_ty = Some(ret_ty);
                    return_type = Some(ret_ty);
                    if (inst.dst() as usize) < used_masks.len() {
                        used_masks[inst.dst() as usize] |= 1 << ret_ty.to_code();
                    }
                }
            }
            OpCode::PackClosure => {
                let cap_count = inst.arg_count() as usize;
                let arg_base = inst.arg_base() as usize;
                for (cap_idx, cap_ty) in inst_types[pc]
                    .call_args
                    .iter_mut()
                    .take(cap_count.min(16))
                    .enumerate()
                {
                    if cap_ty.is_none() {
                        *cap_ty = Some(RegType::Boxed);
                        if arg_base + cap_idx < used_masks.len() {
                            used_masks[arg_base + cap_idx] |= 1 << RegType::Boxed.to_code();
                        }
                    }
                }
            }
            OpCode::CallDirect
            | OpCode::TailCallDirect
            | OpCode::CallNativeDirect
            | OpCode::CallSymbol
            | OpCode::CallExtern
            | OpCode::CallVirtual
            | OpCode::CallVirtualDirect
            | OpCode::CallInterface
            | OpCode::CallCallable => {
                let arg_count = inst.arg_count() as usize;
                let arg_base = inst.arg_base() as usize;
                for (arg_idx, arg_ty) in inst_types[pc]
                    .call_args
                    .iter_mut()
                    .take(arg_count.min(MAX_JIT_CALL_ARGS))
                    .enumerate()
                {
                    if arg_ty.is_none() {
                        *arg_ty = Some(RegType::Boxed);
                        if arg_base + arg_idx < used_masks.len() {
                            used_masks[arg_base + arg_idx] |= 1 << RegType::Boxed.to_code();
                        }
                    }
                }
                if opcode == OpCode::TailCallDirect {
                    if inst_types[pc].dst_ty.is_none()
                        && compiled_fn
                            .instructions
                            .get(pc + 1)
                            .and_then(|next| OpCode::from_raw_u8(next.raw_opcode()))
                            == Some(OpCode::ReturnValue)
                    {
                        let ret_ty = return_type.unwrap_or(RegType::Boxed);
                        inst_types[pc].dst_ty = Some(ret_ty);
                        return_type = Some(ret_ty);
                    }
                } else if inst_types[pc].dst_ty.is_none()
                    && is_reg_used_after(&compiled_fn.instructions, pc, inst.call_dst())
                {
                    let target_is_void = match opcode {
                        OpCode::CallDirect | OpCode::CallNativeDirect => context
                            .all_functions
                            .get(inst.call_target() as usize)
                            .is_some_and(|func| {
                                matches!(
                                    func.return_type,
                                    solix_common::Type::Primitive(
                                        solix_common::PrimitiveKind::Void
                                    )
                                ) && !func.symbol.contains('<')
                                    && !func.instructions.iter().any(|inst_item| {
                                        OpCode::from_raw_u8(inst_item.raw_opcode())
                                            == Some(OpCode::ReturnValue)
                                    })
                            }),
                        OpCode::CallExtern => {
                            resolve_const_symbol(const_pool, inst.call_target() as usize)
                                .and_then(|sym| context.resolve_function_symbol(sym))
                                .and_then(|gid| context.all_functions.get(gid as usize))
                                .is_some_and(|func| {
                                    matches!(
                                        func.return_type,
                                        solix_common::Type::Primitive(
                                            solix_common::PrimitiveKind::Void
                                        )
                                    ) && !func.symbol.contains('<')
                                        && !func.instructions.iter().any(|inst_item| {
                                            OpCode::from_raw_u8(inst_item.raw_opcode())
                                                == Some(OpCode::ReturnValue)
                                        })
                                })
                        }
                        _ => false,
                    };
                    if !target_is_void {
                        inst_types[pc].dst_ty = Some(RegType::Boxed);
                        if (inst.call_dst() as usize) < used_masks.len() {
                            used_masks[inst.call_dst() as usize] |= 1 << RegType::Boxed.to_code();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    for (reg, mask) in used_masks.iter_mut().enumerate() {
        let is_boxed = (*mask & (1 << RegType::Boxed.to_code())) != 0;
        if is_boxed {
            *mask = 1 << RegType::Boxed.to_code();
            if reg < param_count && declared_param_types[reg].is_none() {
                resolved_params[reg] = Some(RegType::Boxed);
            }
        }
    }

    let returns_bool = if declared_type_is_bool(&compiled_fn.return_type) {
        true
    } else if reg_type_from_declared_type(&compiled_fn.return_type).is_some() {
        false
    } else {
        returns_bool == Some(true) && return_type == Some(RegType::I32)
    };
    Some(InferredFunctionTypes {
        used_masks,
        inst_types,
        func_sig: JitFuncSig {
            param_types: resolved_params,
            return_type,
            returns_bool: returns_bool && return_type == Some(RegType::I32),
        },
        reachable_inst,
    })
}

fn infer_next_consumer_type(
    instructions: &[solix_common::bytecode::Instruction],
    def_pc: usize,
    mut reg: u16,
) -> Option<RegType> {
    for inst in instructions.iter().skip(def_pc + 1) {
        let opcode = OpCode::from_raw_u8(inst.raw_opcode())?;
        if opcode == OpCode::Mov && inst.src1() == reg {
            reg = inst.dst();
            continue;
        }
        match opcode {
            OpCode::AddI32
            | OpCode::SubI32
            | OpCode::MulI32
            | OpCode::DivI32
            | OpCode::ModI32
            | OpCode::DivU32
            | OpCode::ModU32
            | OpCode::EqI32
            | OpCode::NeqI32
            | OpCode::LtI32
            | OpCode::LteI32
            | OpCode::GtI32
            | OpCode::GteI32
            | OpCode::LtU32
            | OpCode::LteU32
            | OpCode::GtU32
            | OpCode::GteU32
            | OpCode::EqBool
            | OpCode::NeqBool
                if inst.src1() == reg || inst.src2() == reg =>
            {
                return Some(RegType::I32);
            }
            OpCode::AddI32Imm
            | OpCode::SubI32Imm
            | OpCode::MulI32Imm
            | OpCode::ModI32Imm
            | OpCode::NegI32
            | OpCode::AllocArray
                if inst.src1() == reg =>
            {
                return Some(RegType::I32);
            }
            // Bitwise/logical ops (`Band`, `Bor`, `Bxor`, `Shl`, `Shr`, `Lshr`, `Bnot`, `Not`)
            // are polymorphic over I32 and I64; never force I32 here lest 64-bit values truncate.
            OpCode::Band
            | OpCode::Bor
            | OpCode::Bxor
            | OpCode::Shl
            | OpCode::Shr
            | OpCode::Lshr
            | OpCode::Bnot
            | OpCode::Not
                if inst.src1() == reg || inst.src2() == reg =>
            {
                return None;
            }
            OpCode::AddBandI32
                if inst.src1() == reg || inst.src2() == reg || u16::from(inst.flags()) == reg =>
            {
                return Some(RegType::I32);
            }
            OpCode::AddI64
            | OpCode::SubI64
            | OpCode::MulI64
            | OpCode::DivI64
            | OpCode::ModI64
            | OpCode::DivU64
            | OpCode::ModU64
            | OpCode::EqI64
            | OpCode::NeqI64
            | OpCode::LtI64
            | OpCode::LteI64
            | OpCode::GtI64
            | OpCode::GteI64
            | OpCode::LtU64
            | OpCode::LteU64
            | OpCode::GtU64
            | OpCode::GteU64
                if inst.src1() == reg || inst.src2() == reg =>
            {
                return Some(RegType::I64);
            }
            OpCode::AddI64Imm | OpCode::NegI64 if inst.src1() == reg => {
                return Some(RegType::I64);
            }
            OpCode::AddF64
            | OpCode::SubF64
            | OpCode::MulF64
            | OpCode::DivF64
            | OpCode::ModF64
            | OpCode::EqF64
            | OpCode::NeqF64
            | OpCode::LtF64
            | OpCode::LteF64
            | OpCode::GtF64
            | OpCode::GteF64
                if inst.src1() == reg || inst.src2() == reg =>
            {
                return Some(RegType::F64);
            }
            OpCode::AddF64Imm
            | OpCode::SubF64Imm
            | OpCode::MulF64Imm
            | OpCode::NegF64
            | OpCode::ConvFToI
                if inst.src1() == reg =>
            {
                return Some(RegType::F64);
            }
            OpCode::MulAddF64
                if inst.src1() == reg || inst.src2() == reg || u16::from(inst.flags()) == reg =>
            {
                return Some(RegType::F64);
            }
            OpCode::GetFieldI32
            | OpCode::GetFieldF64
            | OpCode::GetField
            | OpCode::ArrayLength
            | OpCode::SetFieldI32
            | OpCode::SetFieldF64
            | OpCode::SetField
            | OpCode::GetArray
                if inst.src1() == reg =>
            {
                return Some(RegType::Ref);
            }
            OpCode::GetArray if inst.src2() == reg => return Some(RegType::I32),
            OpCode::SetArray | OpCode::GetArrayJumpIfFalse | OpCode::GetArrayJumpIfTrue
                if inst.dst() == reg =>
            {
                return Some(RegType::Ref);
            }
            OpCode::SetArray | OpCode::GetArrayJumpIfFalse | OpCode::GetArrayJumpIfTrue
                if inst.src1() == reg =>
            {
                return Some(RegType::I32);
            }
            // `IncRef`/`DecRef` are no-ops on non-`Ref` values (see `fast.rs` and
            // `extract_optional_ref_addr`), so they must not force generic registers to `Ref`.
            OpCode::IncRef | OpCode::DecRef if inst.dst() == reg => {}
            OpCode::SetFieldI32 if inst.dst() == reg => return Some(RegType::I32),
            OpCode::SetFieldF64 if inst.dst() == reg => return Some(RegType::F64),
            OpCode::SetField if inst.dst() == reg => {
                let tag = (inst.flags() & !solix_common::bytecode::instruction::FLAG_MOVE) >> 1;
                return match tag {
                    1..=6 | 11 => Some(RegType::I32),
                    7 | 8 => Some(RegType::I64),
                    9 | 10 => Some(RegType::F64),
                    12 => Some(RegType::Ref),
                    _ => None,
                };
            }
            OpCode::CastCheck if inst.src1() == reg => match inst.flags() {
                11 => return Some(RegType::I32),
                0 | 13 | 14 => return Some(RegType::Ref),
                _ => return None,
            },
            OpCode::CallCallable if inst.call_target() == reg => return Some(RegType::Ref),
            OpCode::ForLoopI32 if inst.dst() == reg || inst.src1() == reg => {
                return Some(RegType::I32);
            }
            OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32
                if inst.dst() == reg || inst.src1() == reg =>
            {
                return Some(RegType::I32);
            }
            OpCode::JumpIfI32Imm | OpCode::JumpIfTrue | OpCode::JumpIfFalse
                if inst.dst() == reg =>
            {
                return Some(RegType::I32);
            }
            OpCode::JumpIfLtI64 | OpCode::JumpIfLteI64
                if inst.dst() == reg || inst.src1() == reg =>
            {
                return Some(RegType::I64);
            }
            OpCode::JumpIfLtF64 | OpCode::JumpIfLteF64
                if inst.dst() == reg || inst.src1() == reg =>
            {
                return Some(RegType::F64);
            }
            OpCode::EqRef | OpCode::NeqRef | OpCode::EqString | OpCode::NeqString
                if inst.src1() == reg || inst.src2() == reg =>
            {
                return Some(RegType::Ref);
            }
            OpCode::CallVirtual | OpCode::CallVirtualDirect | OpCode::CallInterface
                if inst.arg_base() == reg && inst.arg_count() >= 1 =>
            {
                return Some(RegType::Ref);
            }
            OpCode::Jump | OpCode::Return | OpCode::ReturnValue | OpCode::TailCallDirect => {
                return None;
            }
            OpCode::Mov
            | OpCode::LoadI32
            | OpCode::LoadI64
            | OpCode::LoadBool
            | OpCode::LoadNull
            | OpCode::LoadF64
            | OpCode::LoadConst
            | OpCode::GetStatic
            | OpCode::GetStaticDirect
            | OpCode::GetStaticGlobal
            | OpCode::AddI32
            | OpCode::SubI32
            | OpCode::MulI32
            | OpCode::DivI32
            | OpCode::ModI32
            | OpCode::DivU32
            | OpCode::ModU32
            | OpCode::Band
            | OpCode::Bor
            | OpCode::Bxor
            | OpCode::Shl
            | OpCode::Shr
            | OpCode::Lshr
            | OpCode::NegI32
            | OpCode::Bnot
            | OpCode::Not
            | OpCode::AddI32Imm
            | OpCode::SubI32Imm
            | OpCode::MulI32Imm
            | OpCode::ModI32Imm
            | OpCode::AddBandI32
            | OpCode::AddI64
            | OpCode::SubI64
            | OpCode::MulI64
            | OpCode::DivI64
            | OpCode::ModI64
            | OpCode::DivU64
            | OpCode::ModU64
            | OpCode::NegI64
            | OpCode::AddI64Imm
            | OpCode::AddF64
            | OpCode::SubF64
            | OpCode::MulF64
            | OpCode::DivF64
            | OpCode::ModF64
            | OpCode::NegF64
            | OpCode::AddF64Imm
            | OpCode::SubF64Imm
            | OpCode::MulF64Imm
            | OpCode::MulAddF64
            | OpCode::EqI32
            | OpCode::NeqI32
            | OpCode::LtI32
            | OpCode::LteI32
            | OpCode::GtI32
            | OpCode::GteI32
            | OpCode::LtU32
            | OpCode::LteU32
            | OpCode::GtU32
            | OpCode::GteU32
            | OpCode::EqI64
            | OpCode::NeqI64
            | OpCode::LtI64
            | OpCode::LteI64
            | OpCode::GtI64
            | OpCode::GteI64
            | OpCode::LtU64
            | OpCode::LteU64
            | OpCode::GtU64
            | OpCode::GteU64
            | OpCode::EqBool
            | OpCode::NeqBool
            | OpCode::EqF64
            | OpCode::NeqF64
            | OpCode::LtF64
            | OpCode::LteF64
            | OpCode::GtF64
            | OpCode::GteF64
            | OpCode::ConvIToF
            | OpCode::ConvFToI
            | OpCode::CastCheck
            | OpCode::AllocObject
            | OpCode::AllocArray
            | OpCode::GetFieldI32
            | OpCode::GetFieldF64
            | OpCode::GetField
            | OpCode::EqRef
            | OpCode::NeqRef
            | OpCode::EqString
            | OpCode::NeqString
            | OpCode::ArrayLength
            | OpCode::GetArray
                if inst.dst() == reg =>
            {
                return None;
            }
            OpCode::CallDirect
            | OpCode::CallNativeDirect
            | OpCode::CallSymbol
            | OpCode::CallExtern
            | OpCode::CallCallable
            | OpCode::CallVirtual
            | OpCode::CallInterface
            | OpCode::CallVirtualDirect
            | OpCode::PackClosure
                if inst.call_dst() == reg
                    || (inst.arg_count() > 0
                        && reg >= inst.arg_base()
                        && reg < inst.arg_base().saturating_add(u16::from(inst.arg_count()))) =>
            {
                return None;
            }
            _ => {}
        }
    }
    None
}

fn is_direct_jit_sig_compatible(
    target_sig: &JitFuncSig,
    arg_count: usize,
    inst_ty: InstTypeInfo,
    is_tail_call: bool,
    is_dst_used: bool,
) -> bool {
    if !is_tail_call
        && !is_dst_used
        && matches!(target_sig.return_type, Some(RegType::Ref | RegType::Boxed))
    {
        return false;
    }
    arg_count <= MAX_JIT_CALL_ARGS
        && target_sig.param_types.len() == arg_count
        && target_sig
            .param_types
            .iter()
            .enumerate()
            .all(|(idx, param_ty_opt)| {
                param_ty_opt.is_none_or(|param_ty| {
                    inst_ty.call_args[idx].unwrap_or(RegType::Boxed) == param_ty
                })
            })
        && ((is_tail_call && inst_ty.dst_ty != Some(RegType::Boxed))
            || (inst_ty.dst_ty.is_none()
                && !matches!(target_sig.return_type, Some(RegType::Ref | RegType::Boxed)))
            || (target_sig.return_type.is_none() && inst_ty.dst_ty != Some(RegType::Boxed))
            || target_sig.return_type == inst_ty.dst_ty)
}

/// Returns `true` when a small function (`<= 64` insts) makes a direct
/// self-recursive call, making it eligible for a no-poll inner body called from
/// a safepoint-checked public entry wrapper.
fn should_emit_no_poll_self_body(func: &CompiledFunction, func_id: u32) -> bool {
    func.instructions.len() <= 64
        && func.instructions.iter().any(|inst| {
            OpCode::from_raw_u8(inst.raw_opcode()) == Some(OpCode::CallDirect)
                && u32::from(inst.call_target()) == func_id
        })
}

#[allow(clippy::too_many_arguments)]
fn translate_function(
    func_id: u32,
    compiled_fn: &CompiledFunction,
    binary_id: u32,
    const_pool: Option<&solix_common::bytecode::ConstantPool>,
    const_pool_cache: Option<&[crate::Value]>,
    context: &crate::RuntimeContext,
    monomorphic_caches: Option<&[Option<crate::vm::engine::MonomorphicCallSite>]>,
    types_info: &InferredFunctionTypes,
    self_clif_id: FuncId,
    no_poll_self_clif_id: Option<FuncId>,
    clif_func: &mut cranelift_codegen::ir::Function,
    fb_ctx: &mut FunctionBuilderContext,
    engine: &mut crate::vm::jit::JitEngine,
    osr_pc: Option<usize>,
) -> Result<(), ()> {
    let target_config = engine.module.target_config();
    let ptr_ty = target_config.pointer_type();
    let inst_count = compiled_fn.instructions.len();
    if inst_count == 0 {
        return Err(());
    }

    let mut block_pcs: Vec<usize> = vec![0];
    for (pc, inst) in compiled_fn.instructions.iter().enumerate() {
        let Some(opcode) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            return Err(());
        };
        match opcode {
            OpCode::Jump | OpCode::Switch => {
                let target = ((pc as i32) + inst.jump_offset()) as usize;
                block_pcs.push(target);
                if pc + 1 < inst_count {
                    block_pcs.push(pc + 1);
                }
            }
            OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
                let target = ((pc as i32) + inst.jump_offset()) as usize;
                block_pcs.push(target);
                if pc + 1 < inst_count {
                    block_pcs.push(pc + 1);
                }
            }
            OpCode::JumpIfI32Imm
            | OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32
            | OpCode::JumpIfLtI64
            | OpCode::JumpIfLteI64
            | OpCode::JumpIfLtF64
            | OpCode::JumpIfLteF64
            | OpCode::GetArrayJumpIfFalse
            | OpCode::GetArrayJumpIfTrue
            | OpCode::ForLoopI32 => {
                let target = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                block_pcs.push(target);
                if pc + 1 < inst_count {
                    block_pcs.push(pc + 1);
                }
            }
            OpCode::Return | OpCode::ReturnValue if pc + 1 < inst_count => {
                block_pcs.push(pc + 1);
            }
            _ => {}
        }
    }
    for handler in &compiled_fn.exception_handlers {
        let h_pc = handler.handler_pc as usize;
        if h_pc < inst_count {
            block_pcs.push(h_pc);
        }
        if let Some(f_pc) = handler.finally_pc
            && (f_pc as usize) < inst_count
        {
            block_pcs.push(f_pc as usize);
        }
    }
    if let Some(target_pc) = osr_pc {
        block_pcs.push(target_pc);
    }
    block_pcs.sort_unstable();
    block_pcs.dedup();

    let mut builder = FunctionBuilder::new(clif_func, fb_ctx);
    let mut blocks_by_pc: HashMap<usize, Block> = HashMap::new();
    for &b_pc in &block_pcs {
        if b_pc < inst_count {
            blocks_by_pc.insert(b_pc, builder.create_block());
        }
    }

    // Compute exact CFG reachability from entry (plus exception handlers and OSR
    // target) so dead self-loops left behind by constant branch folding (where
    // `infer_types` never populated `inst_types[pc]`) are emitted as a single
    // `trap` instead of falling back to `Variable::from_u32(0)`.
    let has_switch = compiled_fn
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::Switch as u8);
    let mut reachable_pcs = vec![has_switch; inst_count];
    if !has_switch {
        let mut reach_stack: Vec<usize> = vec![0];
        if let Some(target_pc) = osr_pc
            && target_pc < inst_count
        {
            reach_stack.push(target_pc);
        }
        for handler in &compiled_fn.exception_handlers {
            let h_pc = handler.handler_pc as usize;
            if h_pc < inst_count {
                reach_stack.push(h_pc);
            }
            if let Some(f_pc) = handler.finally_pc
                && (f_pc as usize) < inst_count
            {
                reach_stack.push(f_pc as usize);
            }
        }
        while let Some(cur_pc) = reach_stack.pop() {
            if cur_pc >= inst_count || reachable_pcs[cur_pc] {
                continue;
            }
            reachable_pcs[cur_pc] = true;
            let cur_inst = compiled_fn.instructions[cur_pc];
            let Some(cur_op) = OpCode::from_raw_u8(cur_inst.raw_opcode()) else {
                continue;
            };
            if let Some(tgt) = decode_jit_branch_target(cur_inst, cur_pc, inst_count)
                && tgt < inst_count
            {
                reach_stack.push(tgt);
            }
            let is_uncond_term = matches!(
                cur_op,
                OpCode::Jump
                    | OpCode::Return
                    | OpCode::ReturnValue
                    | OpCode::Throw
                    | OpCode::TailCallDirect
            );
            if !is_uncond_term && cur_pc + 1 < inst_count {
                reach_stack.push(cur_pc + 1);
            }
        }
    }

    let fn_entry = builder.create_block();
    builder.append_block_params_for_function_params(fn_entry);
    builder.switch_to_block(fn_entry);

    let ctx_ptr = builder.block_params(fn_entry)[0];
    let rt_trap_type_mismatch = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_trap_type_mismatch, builder.func);
    let rt_drain_pending_native_error = engine.module.declare_func_in_func(
        engine.rt_symbols.rt_drain_pending_native_error,
        builder.func,
    );
    let rt_trap_stack_overflow = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_trap_stack_overflow, builder.func);
    let rt_box_i64 = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_box_i64, builder.func);
    let unwind_blk = builder.create_block();
    let mut vars = VarTable {
        slots: vec![[None; 5]; types_info.used_masks.len()],
        raw_i64_slots: vec![None; types_info.used_masks.len()],
        ctx_ptr,
        unwind_blk,
        rt_trap_type_mismatch,
        rt_drain_pending_native_error,
        rt_trap_stack_overflow,
        rt_box_i64,
    };
    let all_reg_types = [
        RegType::I32,
        RegType::I64,
        RegType::F64,
        RegType::Ref,
        RegType::Boxed,
    ];
    for (reg_idx, &mask) in types_info.used_masks.iter().enumerate() {
        let param_ty = types_info
            .func_sig
            .param_types
            .get(reg_idx)
            .copied()
            .flatten();
        let is_boxed = (mask & (1u8 << RegType::Boxed.to_code())) != 0
            || (osr_pc.is_some() && mask.count_ones() > 1);
        let effective_mask = if is_boxed {
            1u8 << RegType::Boxed.to_code()
        } else if let Some(pty) = param_ty {
            mask | (1u8 << pty.to_code())
        } else {
            mask
        };
        for reg_ty in all_reg_types {
            let code = reg_ty.to_code() as usize;
            if (effective_mask & (1u8 << code)) == 0 {
                continue;
            }
            let var = builder.declare_var(reg_type_to_clif(reg_ty));
            vars.slots[reg_idx][code] = Some(var);
            if is_boxed && reg_ty == RegType::Boxed {
                let i64_var = builder.declare_var(types::I64);
                let is_i64_var = builder.declare_var(types::I8);
                let zero_i64 = builder.ins().iconst(types::I64, 0);
                let zero_flag = builder.ins().iconst(types::I8, 0);
                builder.def_var(i64_var, zero_i64);
                builder.def_var(is_i64_var, zero_flag);
                vars.raw_i64_slots[reg_idx] = Some((i64_var, is_i64_var));
            }
            if let Some(_target_pc) = osr_pc {
                let primary_ty = if is_boxed {
                    RegType::Boxed
                } else {
                    RegType::from_code(effective_mask.trailing_zeros())
                };
                if reg_ty == primary_ty {
                    let reg_words_ptr = builder.block_params(fn_entry)[1];
                    let raw_word = builder.ins().load(
                        types::I64,
                        MemFlagsData::new(),
                        reg_words_ptr,
                        (reg_idx * 8) as i32,
                    );
                    let decoded = decode_raw_word(&mut builder, raw_word, reg_ty);
                    vars.def(&mut builder, reg_idx as u16, reg_ty, decoded);
                } else {
                    let zero_val = match reg_ty {
                        RegType::I32 | RegType::Ref => builder.ins().iconst(types::I32, 0),
                        RegType::I64 => builder.ins().iconst(types::I64, 0),
                        RegType::F64 => builder.ins().f64const(0.0),
                        RegType::Boxed => builder
                            .ins()
                            .iconst(types::I64, crate::Value::TAG_NULL as i64),
                    };
                    builder.def_var(var, zero_val);
                }
            } else if let Some(pty) = param_ty
                && (reg_ty == pty || (is_boxed && reg_ty == RegType::Boxed))
            {
                let raw_arg = if compiled_fn.param_count <= 4 {
                    builder.block_params(fn_entry)[1 + reg_idx]
                } else {
                    let args_ptr = builder.block_params(fn_entry)[1];
                    builder.ins().load(
                        types::I64,
                        MemFlagsData::new(),
                        args_ptr,
                        (reg_idx * 8) as i32,
                    )
                };
                let typed_arg = match pty {
                    RegType::I32 | RegType::Ref => builder.ins().ireduce(types::I32, raw_arg),
                    RegType::I64 | RegType::Boxed => raw_arg,
                    RegType::F64 => builder
                        .ins()
                        .bitcast(types::F64, MemFlagsData::new(), raw_arg),
                };
                vars.def(&mut builder, reg_idx as u16, pty, typed_arg);
            } else {
                let zero_val = match reg_ty {
                    RegType::I32 | RegType::Ref => builder.ins().iconst(types::I32, 0),
                    RegType::I64 => builder.ins().iconst(types::I64, 0),
                    RegType::F64 => builder.ins().f64const(0.0),
                    RegType::Boxed => builder
                        .ins()
                        .iconst(types::I64, crate::Value::TAG_NULL as i64),
                };
                builder.def_var(var, zero_val);
            }
        }
    }
    let rt_safepoint_poll_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_safepoint_poll, builder.func);
    let rt_budget_refill_ref = if engine.metering_enabled {
        Some(
            engine
                .module
                .declare_func_in_func(engine.rt_symbols.rt_budget_refill_or_trap, builder.func),
        )
    } else {
        None
    };
    let gas_remaining_off = std::mem::offset_of!(crate::vm::jit::JitContext, gas_remaining) as i32;
    let safepoint_ptr_off = std::mem::offset_of!(crate::vm::jit::JitContext, safepoint_ptr) as i32;
    let safepoint_ptr_val = builder.ins().load(
        ptr_ty,
        MemFlagsData::trusted().with_readonly(true),
        ctx_ptr,
        safepoint_ptr_off,
    );

    let active_pc_var = if compiled_fn.exception_handlers.is_empty() {
        None
    } else {
        let pc_var = builder.declare_var(types::I32);
        let zero_pc = builder.ins().iconst(types::I32, 0);
        builder.def_var(pc_var, zero_pc);
        Some(pc_var)
    };
    let body_entry_block = blocks_by_pc[&osr_pc.unwrap_or(0)];
    let has_self_tail_call = compiled_fn.instructions.iter().any(|inst| {
        OpCode::from_raw_u8(inst.raw_opcode()) == Some(OpCode::TailCallDirect)
            && u32::from(inst.call_target()) == func_id
    });
    let has_non_tail_call = compiled_fn.instructions.iter().any(|inst| {
        matches!(
            OpCode::from_raw_u8(inst.raw_opcode()),
            Some(
                OpCode::CallDirect
                    | OpCode::CallCallable
                    | OpCode::CallExtern
                    | OpCode::CallSymbol
                    | OpCode::CallVirtual
                    | OpCode::CallInterface
                    | OpCode::CallVirtualDirect
                    | OpCode::CallNativeDirect
            )
        )
    });
    // Avoid keeping a countdown variable live across non-tail calls (which
    // forces callee-save spills/reloads on every recursive frame, e.g. `ack`).
    let tail_poll_countdown_var = if has_self_tail_call && !has_non_tail_call {
        let var = builder.declare_var(types::I32);
        let init_val = builder.ins().iconst(types::I32, 63);
        builder.def_var(var, init_val);
        Some(var)
    } else {
        None
    };
    if no_poll_self_clif_id.is_some() {
        builder.ins().jump(body_entry_block, &[]);
    } else {
        if let Some(refill_ref) = rt_budget_refill_ref {
            let entry_op_cost = compiled_fn.instructions.len().clamp(1, 64) as i64;
            let gas_cur =
                builder
                    .ins()
                    .load(types::I64, MemFlagsData::new(), ctx_ptr, gas_remaining_off);
            let gas_next = builder.ins().iadd_imm_s(gas_cur, -entry_op_cost);
            builder
                .ins()
                .store(MemFlagsData::new(), gas_next, ctx_ptr, gas_remaining_off);
            let out_of_gas = builder
                .ins()
                .icmp_imm_s(IntCC::SignedLessThanOrEqual, gas_next, 0);
            let refill_blk = builder.create_block();
            let cont_blk = builder.create_block();
            builder
                .ins()
                .brif(out_of_gas, refill_blk, &[], cont_blk, &[]);
            builder.switch_to_block(refill_blk);
            let refill_call = builder.ins().call(refill_ref, &[ctx_ptr]);
            let refill_ret = builder.inst_results(refill_call)[0];
            let refill_trapped = builder.ins().icmp_imm_s(IntCC::NotEqual, refill_ret, 0);
            let gas_abort_blk = builder.create_block();
            builder
                .ins()
                .brif(refill_trapped, gas_abort_blk, &[], cont_blk, &[]);
            builder.switch_to_block(gas_abort_blk);
            builder.ins().jump(unwind_blk, &[]);
            builder.switch_to_block(cont_blk);
        }
        let entry_flags_word =
            builder
                .ins()
                .load(types::I32, MemFlagsData::new(), safepoint_ptr_val, 0);
        let entry_has_work = builder
            .ins()
            .icmp_imm_s(IntCC::NotEqual, entry_flags_word, 0);
        let entry_poll_blk = builder.create_block();
        builder
            .ins()
            .brif(entry_has_work, entry_poll_blk, &[], body_entry_block, &[]);
        builder.switch_to_block(entry_poll_blk);
        let is_entry_poll = builder.ins().iconst(types::I8, 1);
        let entry_poll_call = builder
            .ins()
            .call(rt_safepoint_poll_ref, &[ctx_ptr, is_entry_poll]);
        let entry_poll_ret = builder.inst_results(entry_poll_call)[0];
        let entry_trapped = builder.ins().icmp_imm_s(IntCC::NotEqual, entry_poll_ret, 0);
        let entry_abort_blk = builder.create_block();
        builder
            .ins()
            .brif(entry_trapped, entry_abort_blk, &[], body_entry_block, &[]);
        builder.switch_to_block(entry_abort_blk);
        builder.ins().jump(unwind_blk, &[]);
    }

    builder.switch_to_block(blocks_by_pc[&0]);

    let self_func_ref = engine
        .module
        .declare_func_in_func(no_poll_self_clif_id.unwrap_or(self_clif_id), builder.func);
    let rt_load_const_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_load_const, builder.func);
    let rt_alloc_obj_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_alloc_object, builder.func);
    let rt_alloc_arr_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_alloc_array, builder.func);
    let rt_inc_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_inc_ref, builder.func);
    let rt_dec_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_dec_ref, builder.func);
    let rt_get_tuple_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_get_tuple, builder.func);
    let rt_tuple_instanceof_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_tuple_instanceof, builder.func);
    let rt_instanceof_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_instanceof, builder.func);
    let rt_unpack_captures_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_unpack_captures, builder.func);
    let rt_get_field_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_get_field_slow, builder.func);
    let rt_set_field_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_set_field_slow, builder.func);
    let rt_exit_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_exit, builder.func);
    let rt_alloc_tuple_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_alloc_tuple, builder.func);
    let rt_cast_check_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_cast_check, builder.func);
    let rt_match_exc_ref = engine.module.declare_func_in_func(
        engine.rt_symbols.rt_match_jit_exception_handler,
        builder.func,
    );
    let rt_acquire_spin_lock_slow = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_acquire_spin_lock_slow, builder.func);
    let rt_call_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_call_slow, builder.func);
    let rt_call_symbol_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_call_symbol_slow, builder.func);
    let rt_call_virtual_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_call_virtual_slow, builder.func);
    let rt_call_interface_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_call_interface_slow, builder.func);
    let rt_resolve_jit_virtual_fn_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_resolve_jit_virtual_fn, builder.func);
    let rt_resolve_jit_interface_fn_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_resolve_jit_interface_fn, builder.func);
    let rt_resolve_jit_direct_fn_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_resolve_jit_direct_fn, builder.func);
    let rt_prepare_cabi_call_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_prepare_cabi_call, builder.func);
    let jit_call_sig_ref = {
        let mut sig = Signature::new(engine.module.isa().default_call_conv());
        sig.params.push(AbiParam::new(ptr_ty));
        for _ in 0..4 {
            sig.params.push(AbiParam::new(types::I64));
        }
        sig.returns.push(AbiParam::new(types::I64));
        builder.import_signature(sig)
    };
    let rt_set_field_ref_fn = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_set_field_ref, builder.func);
    let rt_get_array_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_get_array_slow, builder.func);
    let rt_set_array_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_set_array_slow, builder.func);
    let rt_string_eq_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_string_eq, builder.func);
    let rt_trap_null_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_trap_null, builder.func);
    let rt_trap_div_zero_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_trap_div_zero, builder.func);
    let rt_trap_oob_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_trap_oob, builder.func);
    let rt_trap_neg_shift_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_trap_neg_shift, builder.func);
    let rt_get_static_slot_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_get_static_slot, builder.func);
    let rt_get_static_global_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_get_static_global, builder.func);
    let rt_set_static_slot_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_set_static_slot, builder.func);
    let rt_set_static_global_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_set_static_global, builder.func);
    let rt_call_callable_slow_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_call_callable_slow, builder.func);
    let rt_pack_closure_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_pack_closure, builder.func);
    let rt_throw_ref = engine
        .module
        .declare_func_in_func(engine.rt_symbols.rt_throw, builder.func);

    macro_rules! emit_backedge_jump {
        ($cur_pc:expr, $target_pc:expr, $target_blk:expr) => {
            if $target_pc <= $cur_pc {
                if let Some(refill_ref) = rt_budget_refill_ref {
                    let backedge_cost = ($cur_pc.saturating_sub($target_pc) + 1).max(1) as i64;
                    let gas_cur = builder.ins().load(
                        types::I64,
                        MemFlagsData::new(),
                        ctx_ptr,
                        gas_remaining_off,
                    );
                    let gas_next = builder.ins().iadd_imm_s(gas_cur, -backedge_cost);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), gas_next, ctx_ptr, gas_remaining_off);
                    let out_of_gas =
                        builder
                            .ins()
                            .icmp_imm_s(IntCC::SignedLessThanOrEqual, gas_next, 0);
                    let refill_blk = builder.create_block();
                    let after_gas_blk = builder.create_block();
                    builder
                        .ins()
                        .brif(out_of_gas, refill_blk, &[], after_gas_blk, &[]);
                    builder.switch_to_block(refill_blk);
                    let refill_call = builder.ins().call(refill_ref, &[ctx_ptr]);
                    let refill_ret = builder.inst_results(refill_call)[0];
                    let refill_trapped = builder.ins().icmp_imm_s(IntCC::NotEqual, refill_ret, 0);
                    let gas_abort_blk = builder.create_block();
                    builder
                        .ins()
                        .brif(refill_trapped, gas_abort_blk, &[], after_gas_blk, &[]);
                    builder.switch_to_block(gas_abort_blk);
                    builder.ins().jump(unwind_blk, &[]);
                    builder.switch_to_block(after_gas_blk);
                }
                let flags_word =
                    builder
                        .ins()
                        .load(types::I32, MemFlagsData::new(), safepoint_ptr_val, 0);
                let has_work = builder.ins().icmp_imm_s(IntCC::NotEqual, flags_word, 0);
                let poll_blk = builder.create_block();
                builder
                    .ins()
                    .brif(has_work, poll_blk, &[], $target_blk, &[]);
                builder.switch_to_block(poll_blk);
                let is_entry_poll = builder.ins().iconst(types::I8, 0);
                let poll_call = builder
                    .ins()
                    .call(rt_safepoint_poll_ref, &[ctx_ptr, is_entry_poll]);
                let poll_ret = builder.inst_results(poll_call)[0];
                let trapped = builder.ins().icmp_imm_s(IntCC::NotEqual, poll_ret, 0);
                let abort_blk = builder.create_block();
                builder
                    .ins()
                    .brif(trapped, abort_blk, &[], $target_blk, &[]);
                builder.switch_to_block(abort_blk);
                builder.ins().jump(unwind_blk, &[]);
            } else {
                builder.ins().jump($target_blk, &[]);
            }
        };
    }

    macro_rules! emit_cond_branch {
        ($cur_pc:expr, $taken:expr, $target_pc:expr, $target_blk:expr, $next_blk:expr) => {
            if $target_pc <= $cur_pc {
                let check_blk = builder.create_block();
                builder.ins().brif($taken, check_blk, &[], $next_blk, &[]);
                builder.switch_to_block(check_blk);
                emit_backedge_jump!($cur_pc, $target_pc, $target_blk);
            } else {
                builder.ins().brif($taken, $target_blk, &[], $next_blk, &[]);
            }
        };
    }

    let hoist_specs_by_hdr: HashMap<usize, LoopArrayHoistSpec> =
        analyze_hoistable_loop_arrays(compiled_fn, types_info, &vars, osr_pc)
            .into_iter()
            .map(|spec| (spec.header_pc, spec))
            .collect();
    let mut preheader_by_hdr: HashMap<usize, Block> = HashMap::new();
    for &header_pc in hoist_specs_by_hdr.keys() {
        preheader_by_hdr.insert(header_pc, builder.create_block());
    }
    let resolve_target_blk = |from_pc: usize, target_pc: usize| -> Block {
        if target_pc > from_pc
            && let Some(&preheader_blk) = preheader_by_hdr.get(&target_pc)
        {
            preheader_blk
        } else {
            blocks_by_pc[&target_pc]
        }
    };
    let mut active_hoisted_loops: Vec<ActiveHoistedLoop> = Vec::new();

    let mut block_terminated = false;
    let can_realloc = function_can_reallocate_heap(&compiled_fn.instructions, types_info);
    let hoisted_heap_base = if can_realloc {
        None
    } else {
        Some(builder.ins().load(ptr_ty, MemFlagsData::new(), ctx_ptr, 0))
    };
    let mut opt_state = BlockOptState::new(hoisted_heap_base, unwind_blk);

    for (pc, inst) in compiled_fn.instructions.iter().enumerate() {
        if pc > 0
            && let Some(&next_blk) = blocks_by_pc.get(&pc)
        {
            let entry_blk = preheader_by_hdr.get(&pc).copied().unwrap_or(next_blk);
            if !block_terminated {
                builder.ins().jump(entry_blk, &[]);
            }
            active_hoisted_loops.retain(|entry| pc <= entry.back_pc);
            if let Some(loop_spec) = hoist_specs_by_hdr.get(&pc) {
                builder.switch_to_block(entry_blk);
                let loop_heap_base = active_hoisted_loops
                    .last()
                    .map(|entry| entry.loop_heap_base)
                    .or(hoisted_heap_base)
                    .unwrap_or_else(|| builder.ins().load(ptr_ty, MemFlagsData::new(), ctx_ptr, 0));
                let heap_len_off =
                    std::mem::offset_of!(crate::vm::jit::JitContext, heap_len) as i32;
                let heap_len =
                    builder
                        .ins()
                        .load(ptr_ty, MemFlagsData::new(), ctx_ptr, heap_len_off);
                let limit = builder.ins().iadd_imm_s(heap_len, -15);
                let mut hoisted_arrays = Vec::with_capacity(loop_spec.array_regs.len());
                for &arr_reg in &loop_spec.array_regs {
                    let arr = vars.use_val(&mut builder, arr_reg, RegType::Ref);
                    let non_null = builder.ins().icmp_imm_s(IntCC::NotEqual, arr, 0);
                    let arr_ext = builder.ins().uextend(ptr_ty, arr);
                    let shifted = builder.ins().iadd_imm_s(arr_ext, -8);
                    let in_heap = builder.ins().icmp(IntCC::UnsignedLessThan, shifted, limit);
                    let can_read = builder.ins().band(non_null, in_heap);

                    let ok_blk = builder.create_block();
                    let bad_blk = builder.create_block();
                    let join_blk = builder.create_block();
                    builder.append_block_param(join_blk, types::I8);
                    builder.append_block_param(join_blk, ptr_ty);
                    builder.append_block_param(join_blk, types::I32);
                    builder.append_block_param(join_blk, types::I8);
                    builder.append_block_param(join_blk, types::I32);
                    builder.ins().brif(can_read, ok_blk, &[], bad_blk, &[]);

                    builder.switch_to_block(ok_blk);
                    let ok_arr_ptr = builder.ins().iadd(loop_heap_base, arr_ext);
                    let tag_byte =
                        builder
                            .ins()
                            .load(types::I8, MemFlagsData::new(), ok_arr_ptr, -1);
                    let tag_shift = builder.ins().ushr_imm_u(tag_byte, 4);
                    let tag_nibble = builder.ins().band_imm_u(tag_shift, 0x0F);
                    let is_arr = emit_is_array_header_tag(&mut builder, tag_nibble);
                    let ok_elem_sz =
                        builder
                            .ins()
                            .load(types::I8, MemFlagsData::new(), ok_arr_ptr, 4);
                    let ok_elem_ty_tag =
                        builder
                            .ins()
                            .load(types::I8, MemFlagsData::new(), ok_arr_ptr, 7);
                    let ok_elem_ty_tag_u = builder.ins().uextend(types::I32, ok_elem_ty_tag);
                    let ok_arr_len =
                        builder
                            .ins()
                            .load(types::I32, MemFlagsData::new(), ok_arr_ptr, 0);
                    builder.ins().jump(
                        join_blk,
                        &[
                            BlockArg::Value(is_arr),
                            BlockArg::Value(ok_arr_ptr),
                            BlockArg::Value(ok_arr_len),
                            BlockArg::Value(ok_elem_sz),
                            BlockArg::Value(ok_elem_ty_tag_u),
                        ],
                    );

                    builder.switch_to_block(bad_blk);
                    let zero_i8 = builder.ins().iconst(types::I8, 0);
                    let zero_ptr = builder.ins().iconst(ptr_ty, 0);
                    let zero_i32 = builder.ins().iconst(types::I32, 0);
                    builder.ins().jump(
                        join_blk,
                        &[
                            BlockArg::Value(zero_i8),
                            BlockArg::Value(zero_ptr),
                            BlockArg::Value(zero_i32),
                            BlockArg::Value(zero_i8),
                            BlockArg::Value(zero_i32),
                        ],
                    );

                    builder.switch_to_block(join_blk);
                    let params = builder.block_params(join_blk);
                    let is_arr_valid = params[0];
                    let arr_ptr = params[1];
                    let arr_len = params[2];
                    let elem_sz = params[3];
                    let elem_ty_tag_u = params[4];
                    let is_4b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 4);
                    let not_f32 = builder.ins().icmp_imm_s(IntCC::NotEqual, elem_ty_tag_u, 9);
                    let is_4b_kind = builder.ins().band(is_4b, not_f32);
                    let is_4b_int = builder.ins().band(is_arr_valid, is_4b_kind);
                    let is_1b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 1);
                    let is_1b_arr = builder.ins().band(is_arr_valid, is_1b);
                    let is_bool_tag = builder.ins().icmp_imm_s(IntCC::Equal, elem_ty_tag_u, 11);
                    let is_1b_bool = builder.ins().band(is_1b_arr, is_bool_tag);
                    hoisted_arrays.push(HoistedArrayHeader {
                        arr_reg,
                        is_arr_valid,
                        arr_ptr,
                        arr_len,
                        elem_sz,
                        elem_ty_tag_u,
                        is_4b_int,
                        is_1b_arr,
                        is_1b_bool,
                    });
                }
                active_hoisted_loops.push(ActiveHoistedLoop {
                    back_pc: loop_spec.back_pc,
                    loop_heap_base,
                    arrays: hoisted_arrays,
                });
                builder.ins().jump(next_blk, &[]);
            }
            opt_state.hoisted_heap_base = active_hoisted_loops
                .last()
                .map(|entry| entry.loop_heap_base)
                .or(hoisted_heap_base);
            builder.switch_to_block(next_blk);
            block_terminated = false;
            opt_state.reset_block();
        }
        if block_terminated {
            continue;
        }
        if !reachable_pcs[pc] {
            builder
                .ins()
                .trap(cranelift_codegen::ir::TrapCode::unwrap_user(1));
            block_terminated = true;
            continue;
        }
        if let Some(pc_var) = active_pc_var {
            let pc_val = builder.ins().iconst(types::I32, i64::from(pc as u32));
            builder.def_var(pc_var, pc_val);
        }

        let opcode = OpCode::from_raw_u8(inst.raw_opcode()).ok_or(())?;
        let inst_ty = types_info.inst_types[pc];
        if !matches!(opcode, OpCode::Nop | OpCode::SetArray | OpCode::GetArray) {
            opt_state.invalidate_array_reg(inst.dst());
        }
        match opcode {
            OpCode::Nop => {}
            OpCode::Mov => {
                let mov_ty = inst_ty.dst_ty.unwrap_or(RegType::I32);
                let val = vars.use_val(&mut builder, inst.src1(), mov_ty);
                vars.def(&mut builder, inst.dst(), mov_ty, val);
                if mov_ty == RegType::Ref {
                    let src_non_null = opt_state.is_non_null(inst.src1());
                    opt_state.set_non_null(inst.dst(), src_non_null);
                } else {
                    opt_state.clear_non_null(inst.dst());
                }
            }
            OpCode::LoadI32 => {
                let val = builder
                    .ins()
                    .iconst(types::I32, i64::from(inst.imm32_signed()));
                vars.def(&mut builder, inst.dst(), RegType::I32, val);
            }
            OpCode::LoadI64 => {
                let val = builder
                    .ins()
                    .iconst(types::I64, i64::from(inst.imm32_signed()));
                vars.def(&mut builder, inst.dst(), RegType::I64, val);
            }
            OpCode::LoadBool => {
                let val = builder
                    .ins()
                    .iconst(types::I32, if inst.imm32() != 0 { 1 } else { 0 });
                vars.def_bool(&mut builder, inst.dst(), val);
            }
            OpCode::LoadNull => {
                let val = builder.ins().iconst(types::I32, 0);
                vars.def(&mut builder, inst.dst(), RegType::Ref, val);
            }
            OpCode::LoadF64 => {
                use solix_common::bytecode::ConstantPoolValue;
                if let Some(ConstantPoolValue::Float64(bits)) =
                    const_pool.and_then(|pool| pool.get(inst.imm32() as usize))
                {
                    let val = builder.ins().f64const(f64::from_bits(*bits));
                    vars.def(&mut builder, inst.dst(), RegType::F64, val);
                } else {
                    let bin_arg = builder.ins().iconst(types::I32, i64::from(binary_id));
                    let idx_arg = builder.ins().iconst(types::I32, i64::from(inst.imm32()));
                    let call = builder
                        .ins()
                        .call(rt_load_const_ref, &[ctx_ptr, bin_arg, idx_arg]);
                    let raw_word = builder.inst_results(call)[0];
                    let typed = decode_raw_word(&mut builder, raw_word, RegType::F64);
                    vars.def(&mut builder, inst.dst(), RegType::F64, typed);
                }
            }
            OpCode::LoadConst => {
                use solix_common::bytecode::ConstantPoolValue;
                let dst_ty = inst_ty.dst_ty.unwrap_or(RegType::I64);
                if dst_ty == RegType::Ref
                    && let Some(crate::Value::Ref(addr)) =
                        const_pool_cache.and_then(|cache| cache.get(inst.imm32() as usize))
                {
                    let val = builder.ins().iconst(types::I32, i64::from(*addr));
                    vars.def(&mut builder, inst.dst(), RegType::Ref, val);
                } else {
                    match const_pool.and_then(|pool| pool.get(inst.imm32() as usize)) {
                        Some(ConstantPoolValue::Int64(num)) if dst_ty == RegType::I64 => {
                            let val = builder.ins().iconst(types::I64, *num);
                            vars.def(&mut builder, inst.dst(), RegType::I64, val);
                        }
                        Some(ConstantPoolValue::Float64(bits)) if dst_ty == RegType::F64 => {
                            let val = builder.ins().f64const(f64::from_bits(*bits));
                            vars.def(&mut builder, inst.dst(), RegType::F64, val);
                        }
                        _ => {
                            let bin_arg = builder.ins().iconst(types::I32, i64::from(binary_id));
                            let idx_arg = builder.ins().iconst(types::I32, i64::from(inst.imm32()));
                            let call = builder
                                .ins()
                                .call(rt_load_const_ref, &[ctx_ptr, bin_arg, idx_arg]);
                            let raw_word = builder.inst_results(call)[0];
                            let typed = decode_raw_word(&mut builder, raw_word, dst_ty);
                            vars.def(&mut builder, inst.dst(), dst_ty, typed);
                        }
                    }
                }
            }
            OpCode::AddI32 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I32);
                let res = builder.ins().iadd(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::I32, res);
            }
            OpCode::SubI32 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I32);
                let res = builder.ins().isub(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::I32, res);
            }
            OpCode::MulI32 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I32);
                let res = builder.ins().imul(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::I32, res);
            }
            OpCode::DivI32 | OpCode::ModI32 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I32);
                let is_zero = builder.ins().icmp_imm_s(IntCC::Equal, rhs, 0);
                let trap_blk = builder.create_block();
                let non_zero_blk = builder.create_block();
                let min_neg1_blk = builder.create_block();
                let div_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I32);
                builder
                    .ins()
                    .brif(is_zero, trap_blk, &[], non_zero_blk, &[]);

                builder.switch_to_block(trap_blk);
                builder.ins().call(rt_trap_div_zero_ref, &[ctx_ptr]);
                builder.ins().jump(unwind_blk, &[]);

                builder.switch_to_block(non_zero_blk);
                let is_min = builder
                    .ins()
                    .icmp_imm_s(IntCC::Equal, lhs, i64::from(i32::MIN));
                let is_neg1 = builder.ins().icmp_imm_s(IntCC::Equal, rhs, -1);
                let is_overflow = builder.ins().band(is_min, is_neg1);
                builder
                    .ins()
                    .brif(is_overflow, min_neg1_blk, &[], div_blk, &[]);

                builder.switch_to_block(min_neg1_blk);
                let ovf_val = if opcode == OpCode::DivI32 {
                    builder.ins().iconst(types::I32, i64::from(i32::MIN))
                } else {
                    builder.ins().iconst(types::I32, 0)
                };
                builder.ins().jump(merge_blk, &[BlockArg::Value(ovf_val)]);

                builder.switch_to_block(div_blk);
                let res = if opcode == OpCode::DivI32 {
                    builder.ins().sdiv(lhs, rhs)
                } else {
                    builder.ins().srem(lhs, rhs)
                };
                builder.ins().jump(merge_blk, &[BlockArg::Value(res)]);

                builder.switch_to_block(merge_blk);
                let merged = builder.block_params(merge_blk)[0];
                vars.def(&mut builder, inst.dst(), RegType::I32, merged);
            }
            OpCode::Band | OpCode::Bor | OpCode::Bxor => {
                let op_ty = inst_ty.dst_ty.unwrap_or(RegType::I32);
                let src1_ty = inst_ty.src_ty.unwrap_or(op_ty);
                let src2_ty = inst_ty.src2_ty.unwrap_or(op_ty);
                let mut lhs = vars.use_val(&mut builder, inst.src1(), src1_ty);
                let mut rhs = vars.use_val(&mut builder, inst.src2(), src2_ty);
                if op_ty == RegType::I64 {
                    if src1_ty == RegType::I32 {
                        lhs = builder.ins().sextend(types::I64, lhs);
                    }
                    if src2_ty == RegType::I32 {
                        rhs = builder.ins().sextend(types::I64, rhs);
                    }
                } else if op_ty == RegType::I32 {
                    if src1_ty == RegType::I64 {
                        lhs = builder.ins().ireduce(types::I32, lhs);
                    }
                    if src2_ty == RegType::I64 {
                        rhs = builder.ins().ireduce(types::I32, rhs);
                    }
                }
                let res = match opcode {
                    OpCode::Band => builder.ins().band(lhs, rhs),
                    OpCode::Bor => builder.ins().bor(lhs, rhs),
                    _ => builder.ins().bxor(lhs, rhs),
                };
                vars.def(&mut builder, inst.dst(), op_ty, res);
            }
            OpCode::Shl | OpCode::Shr | OpCode::Lshr => {
                let lhs_ty = inst_ty.dst_ty.unwrap_or(RegType::I32);
                let rhs_ty = inst_ty.src2_ty.unwrap_or(RegType::I32);
                let lhs = vars.use_val(&mut builder, inst.src1(), lhs_ty);
                let rhs = vars.use_val(&mut builder, inst.src2(), rhs_ty);
                let is_neg = builder.ins().icmp_imm_s(IntCC::SignedLessThan, rhs, 0);
                let trap_blk = builder.create_block();
                let ok_blk = builder.create_block();
                builder.ins().brif(is_neg, trap_blk, &[], ok_blk, &[]);
                builder.switch_to_block(trap_blk);
                builder.ins().call(rt_trap_neg_shift_ref, &[ctx_ptr]);
                builder.ins().jump(unwind_blk, &[]);

                builder.switch_to_block(ok_blk);
                let shift_mask = if lhs_ty == RegType::I64 { 63 } else { 31 };
                let masked_rhs = builder.ins().band_imm_u(rhs, shift_mask);
                let res = match opcode {
                    OpCode::Shl => builder.ins().ishl(lhs, masked_rhs),
                    OpCode::Shr => builder.ins().sshr(lhs, masked_rhs),
                    _ => builder.ins().ushr(lhs, masked_rhs),
                };
                vars.def(&mut builder, inst.dst(), lhs_ty, res);
            }
            OpCode::NegI32 => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let res = builder.ins().ineg(src);
                vars.def(&mut builder, inst.dst(), RegType::I32, res);
            }
            OpCode::Bnot => {
                let op_ty = inst_ty.dst_ty.unwrap_or(RegType::I32);
                let src = vars.use_val(&mut builder, inst.src1(), op_ty);
                let res = builder.ins().bnot(src);
                vars.def(&mut builder, inst.dst(), op_ty, res);
            }
            OpCode::Not => {
                let src_ty = inst_ty.src_ty.unwrap_or(RegType::I32);
                let src = vars.use_val(&mut builder, inst.src1(), src_ty);
                let is_false = if src_ty == RegType::F64 {
                    let zero_f64 = builder.ins().f64const(0.0);
                    builder.ins().fcmp(FloatCC::UnorderedOrEqual, src, zero_f64)
                } else if src_ty == RegType::Boxed {
                    emit_boxed_is_falsy(&mut builder, src)
                } else {
                    builder.ins().icmp_imm_s(IntCC::Equal, src, 0)
                };
                let res = builder.ins().uextend(types::I32, is_false);
                vars.def_bool(&mut builder, inst.dst(), res);
            }
            OpCode::AddI32Imm => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let res = builder.ins().iadd_imm_s(src, i64::from(inst.src2() as i16));
                vars.def(&mut builder, inst.dst(), RegType::I32, res);
            }
            OpCode::SubI32Imm => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let res = builder
                    .ins()
                    .iadd_imm_s(src, -i64::from(inst.src2() as i16));
                vars.def(&mut builder, inst.dst(), RegType::I32, res);
            }
            OpCode::MulI32Imm => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let res = builder.ins().imul_imm_s(src, i64::from(inst.src2() as i16));
                vars.def(&mut builder, inst.dst(), RegType::I32, res);
            }
            OpCode::ModI32Imm => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let divisor = inst.src2() as i16 as i32;
                if divisor == 0 {
                    builder.ins().call(rt_trap_div_zero_ref, &[ctx_ptr]);
                    builder.ins().jump(unwind_blk, &[]);
                    block_terminated = true;
                } else if divisor == 1 || divisor == -1 {
                    let zero = builder.ins().iconst(types::I32, 0);
                    vars.def(&mut builder, inst.dst(), RegType::I32, zero);
                } else if divisor > 0 && (divisor as u32).is_power_of_two() {
                    let shift = i64::from((divisor as u32).trailing_zeros());
                    let mask = i64::from(divisor - 1);
                    let sign = builder.ins().sshr_imm_u(src, 31);
                    let adjust = builder.ins().ushr_imm_u(sign, 32 - shift);
                    let biased = builder.ins().iadd(src, adjust);
                    let masked = builder.ins().band_imm_u(biased, mask);
                    let res = builder.ins().isub(masked, adjust);
                    vars.def(&mut builder, inst.dst(), RegType::I32, res);
                } else {
                    let (magic, shift) = signed_div_magic_i32(divisor);
                    let magic_val = builder.ins().iconst(types::I32, i64::from(magic));
                    let mut quot = builder.ins().smulhi(src, magic_val);
                    if divisor > 0 && magic < 0 {
                        quot = builder.ins().iadd(quot, src);
                    } else if divisor < 0 && magic > 0 {
                        quot = builder.ins().isub(quot, src);
                    }
                    if shift > 0 {
                        quot = builder.ins().sshr_imm_u(quot, i64::from(shift));
                    }
                    let sign_bit = builder.ins().ushr_imm_u(quot, 31);
                    let trunc_quot = builder.ins().iadd(quot, sign_bit);
                    let prod = builder.ins().imul_imm_s(trunc_quot, i64::from(divisor));
                    let res = builder.ins().isub(src, prod);
                    vars.def(&mut builder, inst.dst(), RegType::I32, res);
                }
            }
            OpCode::AddBandI32 => {
                let acc = vars.use_val(&mut builder, u16::from(inst.flags()), RegType::I32);
                let val = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let mask = vars.use_val(&mut builder, inst.src2(), RegType::I32);
                let sum = builder.ins().iadd(acc, val);
                let masked = builder.ins().band(sum, mask);
                vars.def(&mut builder, inst.dst(), RegType::I32, masked);
            }
            OpCode::AddI64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I64);
                let res = builder.ins().iadd(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::I64, res);
            }
            OpCode::SubI64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I64);
                let res = builder.ins().isub(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::I64, res);
            }
            OpCode::MulI64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I64);
                let res = builder.ins().imul(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::I64, res);
            }
            OpCode::DivI64 | OpCode::ModI64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I64);
                let is_zero = builder.ins().icmp_imm_s(IntCC::Equal, rhs, 0);
                let trap_blk = builder.create_block();
                let non_zero_blk = builder.create_block();
                let min_neg1_blk = builder.create_block();
                let div_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I64);
                builder
                    .ins()
                    .brif(is_zero, trap_blk, &[], non_zero_blk, &[]);

                builder.switch_to_block(trap_blk);
                builder.ins().call(rt_trap_div_zero_ref, &[ctx_ptr]);
                builder.ins().jump(unwind_blk, &[]);

                builder.switch_to_block(non_zero_blk);
                let is_min = builder.ins().icmp_imm_s(IntCC::Equal, lhs, i64::MIN);
                let is_neg1 = builder.ins().icmp_imm_s(IntCC::Equal, rhs, -1);
                let is_ovf = builder.ins().band(is_min, is_neg1);
                builder.ins().brif(is_ovf, min_neg1_blk, &[], div_blk, &[]);

                builder.switch_to_block(min_neg1_blk);
                let ovf_val = if opcode == OpCode::DivI64 {
                    builder.ins().iconst(types::I64, i64::MIN)
                } else {
                    builder.ins().iconst(types::I64, 0)
                };
                builder.ins().jump(merge_blk, &[BlockArg::Value(ovf_val)]);

                builder.switch_to_block(div_blk);
                let res = if opcode == OpCode::DivI64 {
                    builder.ins().sdiv(lhs, rhs)
                } else {
                    builder.ins().srem(lhs, rhs)
                };
                builder.ins().jump(merge_blk, &[BlockArg::Value(res)]);

                builder.switch_to_block(merge_blk);
                let merged = builder.block_params(merge_blk)[0];
                vars.def(&mut builder, inst.dst(), RegType::I64, merged);
            }
            OpCode::DivU32 | OpCode::ModU32 | OpCode::DivU64 | OpCode::ModU64 => {
                let is_64 = matches!(opcode, OpCode::DivU64 | OpCode::ModU64);
                let reg_ty = if is_64 { RegType::I64 } else { RegType::I32 };
                let clif_ty = if is_64 { types::I64 } else { types::I32 };
                let lhs = vars.use_val(&mut builder, inst.src1(), reg_ty);
                let rhs = vars.use_val(&mut builder, inst.src2(), reg_ty);
                let is_zero = builder.ins().icmp_imm_s(IntCC::Equal, rhs, 0);
                let trap_blk = builder.create_block();
                let div_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, clif_ty);
                builder.ins().brif(is_zero, trap_blk, &[], div_blk, &[]);

                builder.switch_to_block(trap_blk);
                builder.ins().call(rt_trap_div_zero_ref, &[ctx_ptr]);
                builder.ins().jump(unwind_blk, &[]);

                builder.switch_to_block(div_blk);
                let res = if matches!(opcode, OpCode::DivU32 | OpCode::DivU64) {
                    builder.ins().udiv(lhs, rhs)
                } else {
                    builder.ins().urem(lhs, rhs)
                };
                builder.ins().jump(merge_blk, &[BlockArg::Value(res)]);

                builder.switch_to_block(merge_blk);
                let merged = builder.block_params(merge_blk)[0];
                vars.def(&mut builder, inst.dst(), reg_ty, merged);
            }
            OpCode::NegI64 => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let res = builder.ins().ineg(src);
                vars.def(&mut builder, inst.dst(), RegType::I64, res);
            }
            OpCode::AddI64Imm => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let res = builder.ins().iadd_imm_s(src, i64::from(inst.src2() as i16));
                vars.def(&mut builder, inst.dst(), RegType::I64, res);
            }
            OpCode::AddF64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::F64);
                let res = builder.ins().fadd(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::SubF64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::F64);
                let res = builder.ins().fsub(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::MulF64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::F64);
                let res = builder.ins().fmul(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::DivF64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::F64);
                let res = builder.ins().fdiv(lhs, rhs);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::ModF64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::F64);
                let quotient = builder.ins().fdiv(lhs, rhs);
                let truncated = builder.ins().trunc(quotient);
                let product = builder.ins().fmul(truncated, rhs);
                let res = builder.ins().fsub(lhs, product);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::NegF64 => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let res = builder.ins().fneg(src);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::AddF64Imm | OpCode::SubF64Imm | OpCode::MulF64Imm => {
                use solix_common::bytecode::ConstantPoolValue;
                let const_f64 = if let Some(ConstantPoolValue::Float64(bits)) =
                    const_pool.and_then(|pool| pool.get(inst.src2() as usize))
                {
                    builder.ins().f64const(f64::from_bits(*bits))
                } else {
                    let bin_arg = builder.ins().iconst(types::I32, i64::from(binary_id));
                    let idx_arg = builder.ins().iconst(types::I32, i64::from(inst.src2()));
                    let call = builder
                        .ins()
                        .call(rt_load_const_ref, &[ctx_ptr, bin_arg, idx_arg]);
                    let raw_word = builder.inst_results(call)[0];
                    builder
                        .ins()
                        .bitcast(types::F64, MemFlagsData::new(), raw_word)
                };
                let src_f64 = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let res = match opcode {
                    OpCode::AddF64Imm => builder.ins().fadd(src_f64, const_f64),
                    OpCode::SubF64Imm => builder.ins().fsub(src_f64, const_f64),
                    _ => builder.ins().fmul(src_f64, const_f64),
                };
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::MulAddF64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::F64);
                let acc = vars.use_val(&mut builder, u16::from(inst.flags()), RegType::F64);
                let prod = builder.ins().fmul(lhs, rhs);
                let res = builder.ins().fadd(prod, acc);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::EqI32
            | OpCode::NeqI32
            | OpCode::LtI32
            | OpCode::LteI32
            | OpCode::GtI32
            | OpCode::GteI32
            | OpCode::LtU32
            | OpCode::LteU32
            | OpCode::GtU32
            | OpCode::GteU32
            | OpCode::EqBool
            | OpCode::NeqBool => {
                if matches!(opcode, OpCode::EqI32 | OpCode::NeqI32)
                    && (vars.is_boxed(inst.src1()) || vars.is_boxed(inst.src2()))
                {
                    let lhs = vars.use_val(&mut builder, inst.src1(), RegType::Boxed);
                    let rhs = vars.use_val(&mut builder, inst.src2(), RegType::Boxed);
                    let rt_eq_ref = engine
                        .module
                        .declare_func_in_func(engine.rt_symbols.rt_values_equal, builder.func);
                    let call = builder.ins().call(rt_eq_ref, &[lhs, rhs]);
                    let eq = builder.inst_results(call)[0];
                    let res = if opcode == OpCode::NeqI32 {
                        let one = builder.ins().iconst(types::I32, 1);
                        builder.ins().bxor(eq, one)
                    } else {
                        eq
                    };
                    vars.def_bool(&mut builder, inst.dst(), res);
                } else {
                    let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                    let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I32);
                    let cc = match opcode {
                        OpCode::EqI32 | OpCode::EqBool => IntCC::Equal,
                        OpCode::NeqI32 | OpCode::NeqBool => IntCC::NotEqual,
                        OpCode::LtI32 => IntCC::SignedLessThan,
                        OpCode::LteI32 => IntCC::SignedLessThanOrEqual,
                        OpCode::GtI32 => IntCC::SignedGreaterThan,
                        OpCode::GteI32 => IntCC::SignedGreaterThanOrEqual,
                        OpCode::LtU32 => IntCC::UnsignedLessThan,
                        OpCode::LteU32 => IntCC::UnsignedLessThanOrEqual,
                        OpCode::GtU32 => IntCC::UnsignedGreaterThan,
                        _ => IntCC::UnsignedGreaterThanOrEqual,
                    };
                    let cmp = builder.ins().icmp(cc, lhs, rhs);
                    let res = builder.ins().uextend(types::I32, cmp);
                    vars.def_bool(&mut builder, inst.dst(), res);
                }
            }
            OpCode::EqI64
            | OpCode::NeqI64
            | OpCode::LtI64
            | OpCode::LteI64
            | OpCode::GtI64
            | OpCode::GteI64
            | OpCode::LtU64
            | OpCode::LteU64
            | OpCode::GtU64
            | OpCode::GteU64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::I64);
                let cc = match opcode {
                    OpCode::EqI64 => IntCC::Equal,
                    OpCode::NeqI64 => IntCC::NotEqual,
                    OpCode::LtI64 => IntCC::SignedLessThan,
                    OpCode::LteI64 => IntCC::SignedLessThanOrEqual,
                    OpCode::GtI64 => IntCC::SignedGreaterThan,
                    OpCode::GteI64 => IntCC::SignedGreaterThanOrEqual,
                    OpCode::LtU64 => IntCC::UnsignedLessThan,
                    OpCode::LteU64 => IntCC::UnsignedLessThanOrEqual,
                    OpCode::GtU64 => IntCC::UnsignedGreaterThan,
                    _ => IntCC::UnsignedGreaterThanOrEqual,
                };
                let cmp = builder.ins().icmp(cc, lhs, rhs);
                let res = builder.ins().uextend(types::I32, cmp);
                vars.def_bool(&mut builder, inst.dst(), res);
            }
            OpCode::EqF64
            | OpCode::NeqF64
            | OpCode::LtF64
            | OpCode::LteF64
            | OpCode::GtF64
            | OpCode::GteF64 => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::F64);
                let cc = match opcode {
                    OpCode::EqF64 => FloatCC::Equal,
                    OpCode::NeqF64 => FloatCC::NotEqual,
                    OpCode::LtF64 => FloatCC::LessThan,
                    OpCode::LteF64 => FloatCC::LessThanOrEqual,
                    OpCode::GtF64 => FloatCC::GreaterThan,
                    _ => FloatCC::GreaterThanOrEqual,
                };
                let cmp = builder.ins().fcmp(cc, lhs, rhs);
                let res = builder.ins().uextend(types::I32, cmp);
                vars.def_bool(&mut builder, inst.dst(), res);
            }
            OpCode::ConvIToF => {
                let src_ty = inst_ty.src_ty.unwrap_or(RegType::I32);
                let src = vars.use_val(&mut builder, inst.src1(), src_ty);
                let res = builder.ins().fcvt_from_sint(types::F64, src);
                vars.def(&mut builder, inst.dst(), RegType::F64, res);
            }
            OpCode::ConvFToI => {
                let src = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let dst_ty = inst_ty.dst_ty.unwrap_or(RegType::I64);
                let res = builder
                    .ins()
                    .fcvt_to_sint_sat(reg_type_to_clif(dst_ty), src);
                vars.def(&mut builder, inst.dst(), dst_ty, res);
            }
            OpCode::CastCheck => {
                let src_ty = inst_ty.src_ty.unwrap_or(RegType::F64);
                let dst_ty = inst_ty.dst_ty.unwrap_or(RegType::I32);
                let (tag, target_vt_u32) = if inst.flags() == 14 {
                    let sym_str = match const_pool.and_then(|pool| pool.get(inst.src2() as usize)) {
                        Some(solix_common::bytecode::ConstantPoolValue::String(sym)) => {
                            sym.as_str()
                        }
                        _ => return Err(()),
                    };
                    let (resolved_vt, _) = context
                        .resolve_vtable_info_for_binary(binary_id as usize, sym_str)
                        .ok_or(())?;
                    (0u8, resolved_vt)
                } else {
                    (inst.flags(), u32::from(inst.src2()))
                };
                let src_is_unsigned = inst.flags() != 14 && inst.src2() == 1;
                let src = vars.use_val(&mut builder, inst.src1(), src_ty);
                let use_inline = matches!(tag, 1..=12)
                    && matches!(src_ty, RegType::I32 | RegType::I64 | RegType::F64)
                    && (tag != 11 || src_ty == RegType::I32);
                if !use_inline {
                    let raw_val = encode_raw_word(&mut builder, src, src_ty);
                    let val_ty_code = builder
                        .ins()
                        .iconst(types::I32, i64::from(src_ty.to_code()));
                    let tag_val = builder.ins().iconst(types::I8, i64::from(tag));
                    let target_vt = builder.ins().iconst(types::I32, i64::from(target_vt_u32));
                    let dst_ty_code = builder
                        .ins()
                        .iconst(types::I32, i64::from(dst_ty.to_code()));
                    let call = builder.ins().call(
                        rt_cast_check_ref,
                        &[
                            ctx_ptr,
                            raw_val,
                            val_ty_code,
                            tag_val,
                            target_vt,
                            dst_ty_code,
                        ],
                    );
                    let ret_raw = builder.inst_results(call)[0];
                    emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                    let typed = decode_raw_word(&mut builder, ret_raw, dst_ty);
                    vars.def(&mut builder, inst.dst(), dst_ty, typed);
                } else {
                    let res = match tag {
                        1 | 2 | 5 | 6 => {
                            let as_i32 = match src_ty {
                                RegType::I32 => src,
                                RegType::I64 => builder.ins().ireduce(types::I32, src),
                                RegType::F64 => {
                                    let (min_val, max_val, is_signed) = match tag {
                                        1 => (i64::from(i8::MIN), i64::from(i8::MAX), true),
                                        2 => (i64::from(i16::MIN), i64::from(i16::MAX), true),
                                        5 => (0i64, i64::from(u8::MAX), false),
                                        _ => (0i64, i64::from(u16::MAX), false),
                                    };
                                    let raw = if is_signed {
                                        builder.ins().fcvt_to_sint_sat(types::I32, src)
                                    } else {
                                        builder.ins().fcvt_to_uint_sat(types::I32, src)
                                    };
                                    if is_signed {
                                        let min_c = builder.ins().iconst(types::I32, min_val);
                                        let max_c = builder.ins().iconst(types::I32, max_val);
                                        let ge_min = builder.ins().smax(raw, min_c);
                                        builder.ins().smin(ge_min, max_c)
                                    } else {
                                        let max_c = builder.ins().iconst(types::I32, max_val);
                                        builder.ins().umin(raw, max_c)
                                    }
                                }
                                RegType::Ref => src,
                                RegType::Boxed => emit_unbox_value(
                                    &mut builder,
                                    ctx_ptr,
                                    src,
                                    RegType::I32,
                                    vars.rt_trap_type_mismatch,
                                    unwind_blk,
                                ),
                            };
                            match tag {
                                1 => {
                                    let low = builder.ins().ireduce(types::I8, as_i32);
                                    builder.ins().sextend(types::I32, low)
                                }
                                2 => {
                                    let low = builder.ins().ireduce(types::I16, as_i32);
                                    builder.ins().sextend(types::I32, low)
                                }
                                5 => builder.ins().band_imm_u(as_i32, 0xFF),
                                _ => builder.ins().band_imm_u(as_i32, 0xFFFF),
                            }
                        }
                        9 => match src_ty {
                            RegType::I32 | RegType::I64 => {
                                let f32_val = if src_is_unsigned {
                                    builder.ins().fcvt_from_uint(types::F32, src)
                                } else {
                                    builder.ins().fcvt_from_sint(types::F32, src)
                                };
                                builder.ins().fpromote(types::F64, f32_val)
                            }
                            RegType::F64 => {
                                let f32_val = builder.ins().fdemote(types::F32, src);
                                builder.ins().fpromote(types::F64, f32_val)
                            }
                            RegType::Ref => src,
                            RegType::Boxed => {
                                let f64_val = emit_unbox_value(
                                    &mut builder,
                                    ctx_ptr,
                                    src,
                                    RegType::F64,
                                    vars.rt_trap_type_mismatch,
                                    unwind_blk,
                                );
                                let f32_val = builder.ins().fdemote(types::F32, f64_val);
                                builder.ins().fpromote(types::F64, f32_val)
                            }
                        },
                        11 => {
                            let nz = builder.ins().icmp_imm_s(IntCC::NotEqual, src, 0);
                            builder.ins().uextend(types::I32, nz)
                        }
                        _ => match (src_ty, dst_ty) {
                            (RegType::F64, RegType::I32 | RegType::I64) => {
                                if tag == 7 || tag == 8 || tag == 12 {
                                    builder
                                        .ins()
                                        .fcvt_to_uint_sat(reg_type_to_clif(dst_ty), src)
                                } else {
                                    builder
                                        .ins()
                                        .fcvt_to_sint_sat(reg_type_to_clif(dst_ty), src)
                                }
                            }
                            (RegType::I32, RegType::I64) => {
                                if src_is_unsigned {
                                    builder.ins().uextend(types::I64, src)
                                } else {
                                    builder.ins().sextend(types::I64, src)
                                }
                            }
                            (RegType::I64, RegType::I32) => builder.ins().ireduce(types::I32, src),
                            (RegType::I32 | RegType::I64, RegType::F64) => {
                                if src_is_unsigned {
                                    builder.ins().fcvt_from_uint(types::F64, src)
                                } else {
                                    builder.ins().fcvt_from_sint(types::F64, src)
                                }
                            }
                            _ => src,
                        },
                    };
                    if tag == 11 && dst_ty == RegType::I32 {
                        vars.def_bool(&mut builder, inst.dst(), res);
                    } else {
                        vars.def(&mut builder, inst.dst(), dst_ty, res);
                    }
                }
            }
            OpCode::Jump | OpCode::Switch => {
                let target_pc = ((pc as i32) + inst.jump_offset()) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                emit_backedge_jump!(pc, target_pc, target_blk);
                block_terminated = true;
            }
            OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
                let cond_ty = inst_ty.src_ty.unwrap_or(RegType::I32);
                let cond = vars.use_val(&mut builder, inst.dst(), cond_ty);
                let taken = if cond_ty == RegType::F64 {
                    let zero_f64 = builder.ins().f64const(0.0);
                    let fcc = if opcode == OpCode::JumpIfTrue {
                        FloatCC::OrderedNotEqual
                    } else {
                        FloatCC::UnorderedOrEqual
                    };
                    builder.ins().fcmp(fcc, cond, zero_f64)
                } else if cond_ty == RegType::Boxed {
                    let is_falsy = emit_boxed_is_falsy(&mut builder, cond);
                    if opcode == OpCode::JumpIfTrue {
                        let zero_i8 = builder.ins().iconst(types::I8, 0);
                        builder.ins().icmp(IntCC::Equal, is_falsy, zero_i8)
                    } else {
                        is_falsy
                    }
                } else {
                    let cc = if opcode == OpCode::JumpIfTrue {
                        IntCC::NotEqual
                    } else {
                        IntCC::Equal
                    };
                    builder.ins().icmp_imm_s(cc, cond, 0)
                };
                let target_pc = ((pc as i32) + inst.jump_offset()) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                let next_blk = resolve_target_blk(pc, pc + 1);
                emit_cond_branch!(pc, taken, target_pc, target_blk, next_blk);
                block_terminated = true;
            }
            OpCode::JumpIfI32Imm => {
                let val = vars.use_val(&mut builder, inst.dst(), RegType::I32);
                let imm = i64::from(inst.src1() as i16);
                let cc = match inst.flags() {
                    0 => IntCC::Equal,
                    1 => IntCC::NotEqual,
                    2 => IntCC::SignedLessThan,
                    3 => IntCC::SignedLessThanOrEqual,
                    4 => IntCC::SignedGreaterThan,
                    _ => IntCC::SignedGreaterThanOrEqual,
                };
                let taken = builder.ins().icmp_imm_s(cc, val, imm);
                let target_pc = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                let next_blk = resolve_target_blk(pc, pc + 1);
                emit_cond_branch!(pc, taken, target_pc, target_blk, next_blk);
                block_terminated = true;
            }
            OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32 => {
                let lhs = vars.use_val(&mut builder, inst.dst(), RegType::I32);
                let rhs = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let cc = match opcode {
                    OpCode::JumpIfLtI32 => IntCC::SignedLessThan,
                    OpCode::JumpIfLteI32 => IntCC::SignedLessThanOrEqual,
                    OpCode::JumpIfGtI32 => IntCC::SignedGreaterThan,
                    OpCode::JumpIfGteI32 => IntCC::SignedGreaterThanOrEqual,
                    OpCode::JumpIfEqI32 => IntCC::Equal,
                    _ => IntCC::NotEqual,
                };
                let taken = builder.ins().icmp(cc, lhs, rhs);
                let target_pc = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                let next_blk = resolve_target_blk(pc, pc + 1);
                emit_cond_branch!(pc, taken, target_pc, target_blk, next_blk);
                block_terminated = true;
            }
            OpCode::JumpIfLtI64 | OpCode::JumpIfLteI64 => {
                let lhs = vars.use_val(&mut builder, inst.dst(), RegType::I64);
                let rhs = vars.use_val(&mut builder, inst.src1(), RegType::I64);
                let cc = if opcode == OpCode::JumpIfLtI64 {
                    IntCC::SignedLessThan
                } else {
                    IntCC::SignedLessThanOrEqual
                };
                let taken = builder.ins().icmp(cc, lhs, rhs);
                let target_pc = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                let next_blk = resolve_target_blk(pc, pc + 1);
                emit_cond_branch!(pc, taken, target_pc, target_blk, next_blk);
                block_terminated = true;
            }
            OpCode::JumpIfLtF64 | OpCode::JumpIfLteF64 => {
                let lhs = vars.use_val(&mut builder, inst.dst(), RegType::F64);
                let rhs = vars.use_val(&mut builder, inst.src1(), RegType::F64);
                let cc = if opcode == OpCode::JumpIfLtF64 {
                    FloatCC::LessThan
                } else {
                    FloatCC::LessThanOrEqual
                };
                let taken = builder.ins().fcmp(cc, lhs, rhs);
                let target_pc = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                let next_blk = resolve_target_blk(pc, pc + 1);
                emit_cond_branch!(pc, taken, target_pc, target_blk, next_blk);
                block_terminated = true;
            }
            OpCode::ForLoopI32 => {
                let flags = inst.flags();
                let step = if (flags & 0x80) == 0 {
                    builder.ins().iconst(types::I32, 1)
                } else {
                    vars.use_val(&mut builder, u16::from(flags & 0x1F), RegType::I32)
                };
                let cur_idx = vars.use_val(&mut builder, inst.dst(), RegType::I32);
                let next_idx = builder.ins().iadd(cur_idx, step);
                vars.def(&mut builder, inst.dst(), RegType::I32, next_idx);
                let bound = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let cur_i64 = builder.ins().sextend(types::I64, cur_idx);
                let step_i64 = builder.ins().sextend(types::I64, step);
                let next_i64 = builder.ins().iadd(cur_i64, step_i64);
                let bound_i64 = builder.ins().sextend(types::I64, bound);
                let cc = if (flags & 0x40) == 0 {
                    IntCC::SignedLessThan
                } else {
                    IntCC::SignedLessThanOrEqual
                };
                let keep_going = builder.ins().icmp(cc, next_i64, bound_i64);
                let target_pc = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                let next_blk = resolve_target_blk(pc, pc + 1);
                emit_cond_branch!(pc, keep_going, target_pc, target_blk, next_blk);
                block_terminated = true;
            }
            OpCode::AllocObject | OpCode::AllocObjectExtern => {
                use crate::memory::{BlockHeader, BlockTag};
                use crate::vm::jit::JitContext;

                let (vtable_id, payload_size, is_pod) = if opcode == OpCode::AllocObjectExtern {
                    let sym = resolve_const_symbol(const_pool, inst.imm32() as usize).ok_or(())?;
                    let (vt, sz) = context.resolve_vtable_info(sym).ok_or(())?;
                    let pod = context
                        .get_class_by_vtable_id(vt)
                        .is_some_and(|cls| cls.is_pod());
                    (vt, sz.max(8), pod)
                } else {
                    (u32::from(inst.src1()), inst.src2() as usize, inst.is_pod())
                };
                let aligned_payload = ((payload_size + 7) & !7).max(8);
                let required_block = 8 + aligned_payload;
                let tag = if is_pod {
                    BlockTag::ObjectPod
                } else {
                    BlockTag::Object
                };
                let header_u64 =
                    u64::from_le_bytes(BlockHeader::new(payload_size as u32, tag, 1).to_bytes());

                let cursor_off = std::mem::offset_of!(JitContext, bump_cursor) as i32;
                let limit_off = std::mem::offset_of!(JitContext, bump_limit) as i32;
                let static_off = std::mem::offset_of!(JitContext, static_size) as i32;
                let heap_off = std::mem::offset_of!(JitContext, heap_ptr) as i32;
                let count_off = std::mem::offset_of!(JitContext, jit_alloc_count) as i32;
                let bytes_off = std::mem::offset_of!(JitContext, jit_alloc_bytes) as i32;

                let bump_check_blk = builder.create_block();
                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I32);

                if required_block <= 256 {
                    let class_index = (required_block / 8) - 1;
                    let ql_ptr_off = std::mem::offset_of!(JitContext, quick_lists_ptr) as i32;
                    let ql_cnt_off = std::mem::offset_of!(JitContext, quick_list_counts_ptr) as i32;
                    let ql_ptr =
                        builder
                            .ins()
                            .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, ql_ptr_off);
                    let ql_slot_off = (class_index * 4) as i32;
                    let cached_payload = builder.ins().load(
                        types::I32,
                        MemFlagsData::trusted(),
                        ql_ptr,
                        ql_slot_off,
                    );
                    let has_cached = builder.ins().icmp_imm_s(IntCC::NotEqual, cached_payload, 0);
                    let quick_blk = builder.create_block();
                    builder
                        .ins()
                        .brif(has_cached, quick_blk, &[], bump_check_blk, &[]);

                    builder.switch_to_block(quick_blk);
                    builder.seal_block(quick_blk);
                    let heap_base =
                        builder
                            .ins()
                            .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, heap_off);
                    let cached_ext = builder.ins().uextend(types::I64, cached_payload);
                    let payload_ptr = builder.ins().iadd(heap_base, cached_ext);
                    let next_cached =
                        builder
                            .ins()
                            .load(types::I32, MemFlagsData::new(), payload_ptr, 0);
                    builder
                        .ins()
                        .store(MemFlagsData::trusted(), next_cached, ql_ptr, ql_slot_off);
                    let ql_cnt_ptr =
                        builder
                            .ins()
                            .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, ql_cnt_off);
                    let ql_cnt_slot_off = (class_index * 2) as i32;
                    let cur_qcnt = builder.ins().load(
                        types::I16,
                        MemFlagsData::trusted(),
                        ql_cnt_ptr,
                        ql_cnt_slot_off,
                    );
                    let new_qcnt = builder.ins().iadd_imm_s(cur_qcnt, -1);
                    builder.ins().store(
                        MemFlagsData::trusted(),
                        new_qcnt,
                        ql_cnt_ptr,
                        ql_cnt_slot_off,
                    );
                    let cur_cnt =
                        builder
                            .ins()
                            .load(types::I64, MemFlagsData::new(), ctx_ptr, count_off);
                    let new_cnt = builder.ins().iadd_imm_s(cur_cnt, 1);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), new_cnt, ctx_ptr, count_off);
                    let cur_bytes =
                        builder
                            .ins()
                            .load(types::I64, MemFlagsData::new(), ctx_ptr, bytes_off);
                    let new_bytes = builder.ins().iadd_imm_s(cur_bytes, required_block as i64);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), new_bytes, ctx_ptr, bytes_off);
                    let qblock_ptr = builder.ins().iadd_imm_s(payload_ptr, -8);
                    let qhdr_const = builder.ins().iconst(types::I64, header_u64 as i64);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), qhdr_const, qblock_ptr, 0);
                    let qvtable_const = builder.ins().iconst(types::I32, i64::from(vtable_id));
                    builder
                        .ins()
                        .store(MemFlagsData::new(), qvtable_const, qblock_ptr, 8);
                    let qzero_i64 = builder.ins().iconst(types::I64, 0);
                    let mut qz_off = 12i32;
                    while qz_off + 8 <= required_block as i32 {
                        builder
                            .ins()
                            .store(MemFlagsData::new(), qzero_i64, qblock_ptr, qz_off);
                        qz_off += 8;
                    }
                    if qz_off + 4 <= required_block as i32 {
                        let qzero_i32 = builder.ins().iconst(types::I32, 0);
                        builder
                            .ins()
                            .store(MemFlagsData::new(), qzero_i32, qblock_ptr, qz_off);
                    }
                    emit_clear_freed_bit_always(&mut builder, ctx_ptr, ptr_ty, cached_payload);
                    builder
                        .ins()
                        .jump(merge_blk, &[BlockArg::Value(cached_payload)]);
                } else {
                    builder.ins().jump(bump_check_blk, &[]);
                }

                builder.switch_to_block(bump_check_blk);
                builder.seal_block(bump_check_blk);
                let cursor =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, cursor_off);
                let limit = builder
                    .ins()
                    .load(types::I64, MemFlagsData::new(), ctx_ptr, limit_off);
                let new_cursor = builder.ins().iadd_imm_s(cursor, required_block as i64);
                let fits = builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThanOrEqual, new_cursor, limit);
                builder.ins().brif(fits, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_cursor, ctx_ptr, cursor_off);
                let cur_cnt =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, count_off);
                let new_cnt = builder.ins().iadd_imm_s(cur_cnt, 1);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_cnt, ctx_ptr, count_off);
                let cur_bytes =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, bytes_off);
                let new_bytes = builder.ins().iadd_imm_s(cur_bytes, required_block as i64);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_bytes, ctx_ptr, bytes_off);

                let static_sz =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, static_off);
                let block_abs = builder.ins().iadd(static_sz, cursor);
                let heap_base = builder
                    .ins()
                    .load(ptr_ty, MemFlagsData::new(), ctx_ptr, heap_off);
                let block_ptr = builder.ins().iadd(heap_base, block_abs);
                let hdr_const = builder.ins().iconst(types::I64, header_u64 as i64);
                builder
                    .ins()
                    .store(MemFlagsData::new(), hdr_const, block_ptr, 0);
                let vtable_const = builder.ins().iconst(types::I32, i64::from(vtable_id));
                builder
                    .ins()
                    .store(MemFlagsData::new(), vtable_const, block_ptr, 8);
                let zero_i64 = builder.ins().iconst(types::I64, 0);
                let mut z_off = 12i32;
                while z_off + 8 <= required_block as i32 {
                    builder
                        .ins()
                        .store(MemFlagsData::new(), zero_i64, block_ptr, z_off);
                    z_off += 8;
                }
                if z_off + 4 <= required_block as i32 {
                    let zero_i32 = builder.ins().iconst(types::I32, 0);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), zero_i32, block_ptr, z_off);
                }
                let payload_abs = builder.ins().iadd_imm_s(block_abs, 8);
                let payload_i32 = builder.ins().ireduce(types::I32, payload_abs);
                emit_clear_freed_bit(&mut builder, ctx_ptr, ptr_ty, payload_i32);
                builder
                    .ins()
                    .jump(merge_blk, &[BlockArg::Value(payload_i32)]);

                builder.switch_to_block(slow_blk);
                let vtable = builder.ins().iconst(types::I32, i64::from(vtable_id));
                let size = builder.ins().iconst(types::I32, payload_size as i64);
                let is_pod_val = builder.ins().iconst(types::I8, i64::from(u8::from(is_pod)));
                let call = builder
                    .ins()
                    .call(rt_alloc_obj_ref, &[ctx_ptr, vtable, size, is_pod_val]);
                let slow_addr = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                builder.ins().jump(merge_blk, &[BlockArg::Value(slow_addr)]);

                builder.switch_to_block(merge_blk);
                let merged_addr = builder.block_params(merge_blk)[0];
                vars.def(&mut builder, inst.dst(), RegType::Ref, merged_addr);
                opt_state.invalidate_heap();
                opt_state.set_non_null(inst.dst(), true);
            }
            OpCode::AllocArray => {
                use crate::memory::{BlockTag, GcColor};
                use crate::vm::jit::JitContext;

                let raw_len = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let type_tag = inst.flags();
                let (elem_size, vtable_id) = if type_tag >= 0x80 {
                    (8usize, inst.src2())
                } else {
                    ((inst.src2() as usize).max(1), 0u16)
                };

                let non_neg = builder
                    .ins()
                    .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, raw_len, 0);
                let len_i64 = builder.ins().uextend(types::I64, raw_len);
                let elem_bytes = builder.ins().imul_imm_s(len_i64, elem_size as i64);
                let payload_size = builder.ins().iadd_imm_s(elem_bytes, 8);
                let aligned_plus = builder.ins().iadd_imm_s(payload_size, 7);
                let aligned_payload = builder.ins().band_imm_u(aligned_plus, -8);
                let required_block = builder.ins().iadd_imm_s(aligned_payload, 8);

                let cursor_off = std::mem::offset_of!(JitContext, bump_cursor) as i32;
                let limit_off = std::mem::offset_of!(JitContext, bump_limit) as i32;
                let static_off = std::mem::offset_of!(JitContext, static_size) as i32;
                let heap_off = std::mem::offset_of!(JitContext, heap_ptr) as i32;
                let count_off = std::mem::offset_of!(JitContext, jit_alloc_count) as i32;
                let bytes_off = std::mem::offset_of!(JitContext, jit_alloc_bytes) as i32;

                let cursor =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, cursor_off);
                let limit = builder
                    .ins()
                    .load(types::I64, MemFlagsData::new(), ctx_ptr, limit_off);
                let new_cursor = builder.ins().iadd(cursor, required_block);
                let fits_bump =
                    builder
                        .ins()
                        .icmp(IntCC::UnsignedLessThanOrEqual, new_cursor, limit);
                let fits_len = builder.ins().icmp_imm_s(
                    IntCC::UnsignedLessThanOrEqual,
                    payload_size,
                    i64::from(u32::MAX),
                );
                let can_fast_step1 = builder.ins().band(non_neg, fits_bump);
                let can_fast = builder.ins().band(can_fast_step1, fits_len);

                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I32);
                builder.ins().brif(can_fast, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_cursor, ctx_ptr, cursor_off);
                let cur_cnt =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, count_off);
                let new_cnt = builder.ins().iadd_imm_s(cur_cnt, 1);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_cnt, ctx_ptr, count_off);
                let cur_bytes =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, bytes_off);
                let new_bytes = builder.ins().iadd(cur_bytes, required_block);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_bytes, ctx_ptr, bytes_off);

                let static_sz =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, static_off);
                let block_abs = builder.ins().iadd(static_sz, cursor);
                let heap_base = builder
                    .ins()
                    .load(ptr_ty, MemFlagsData::new(), ctx_ptr, heap_off);
                let block_ptr = builder.ins().iadd(heap_base, block_abs);

                let payload_size_i32 = builder.ins().ireduce(types::I32, payload_size);
                builder
                    .ins()
                    .store(MemFlagsData::new(), payload_size_i32, block_ptr, 0);
                let arr_block_tag = if crate::memory::layout::is_ref_array_type_tag(type_tag) {
                    BlockTag::ArrayRef
                } else {
                    BlockTag::ArrayPrimitive
                };
                let tag_and_ref_u32: u32 = ((u32::from(arr_block_tag.to_u8()) & 0x0F) << 28)
                    | ((u32::from(GcColor::Black.to_u8()) & 0x03) << 26)
                    | 1;
                let tag_and_ref = builder.ins().iconst(types::I32, i64::from(tag_and_ref_u32));
                builder
                    .ins()
                    .store(MemFlagsData::new(), tag_and_ref, block_ptr, 4);
                builder
                    .ins()
                    .store(MemFlagsData::new(), raw_len, block_ptr, 8);
                let meta2_u32: u32 =
                    (elem_size as u32) | (u32::from(vtable_id) << 8) | (u32::from(type_tag) << 24);
                let meta2 = builder.ins().iconst(types::I32, i64::from(meta2_u32));
                builder
                    .ins()
                    .store(MemFlagsData::new(), meta2, block_ptr, 12);

                let zero_ptr = builder.ins().iadd_imm_s(block_ptr, 16);
                let zero_bytes = builder.ins().iadd_imm_s(required_block, -16);
                let zero_u8 = builder.ins().iconst(types::I8, 0);
                builder.call_memset(engine.module.target_config(), zero_ptr, zero_u8, zero_bytes);

                let payload_abs = builder.ins().iadd_imm_s(block_abs, 8);
                let payload_i32 = builder.ins().ireduce(types::I32, payload_abs);
                emit_clear_freed_bit(&mut builder, ctx_ptr, ptr_ty, payload_i32);
                builder
                    .ins()
                    .jump(merge_blk, &[BlockArg::Value(payload_i32)]);

                builder.switch_to_block(slow_blk);
                let elem_sz_val = builder.ins().iconst(types::I32, elem_size as i64);
                let type_tag_val = builder.ins().iconst(types::I32, i64::from(type_tag));
                let vtable_val = builder.ins().iconst(types::I32, i64::from(vtable_id));
                let call = builder.ins().call(
                    rt_alloc_arr_ref,
                    &[ctx_ptr, raw_len, elem_sz_val, type_tag_val, vtable_val],
                );
                let slow_addr = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                builder.ins().jump(merge_blk, &[BlockArg::Value(slow_addr)]);

                builder.switch_to_block(merge_blk);
                let merged_addr = builder.block_params(merge_blk)[0];
                vars.def(&mut builder, inst.dst(), RegType::Ref, merged_addr);
                opt_state.invalidate_heap();
                opt_state.set_non_null(inst.dst(), true);
            }
            OpCode::GetFieldI32 | OpCode::GetFieldF64 => {
                let obj = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                opt_state.ensure_non_null(
                    &mut builder,
                    ctx_ptr,
                    inst.src1(),
                    obj,
                    rt_trap_null_ref,
                );
                let (read_ty, dst_ty, field_width) = if opcode == OpCode::GetFieldI32 {
                    (types::I32, RegType::I32, 4i64)
                } else {
                    (types::F64, RegType::F64, 8i64)
                };
                let obj_ext = builder.ins().uextend(ptr_ty, obj);
                let field_off = inst.src2() as i32;
                emit_heap_bounds_guard(
                    &mut builder,
                    ctx_ptr,
                    ptr_ty,
                    obj_ext,
                    i64::from(field_off) + field_width,
                    rt_trap_null_ref,
                    unwind_blk,
                );
                let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                let ptr = builder.ins().iadd(heap_base, obj_ext);
                let val = builder
                    .ins()
                    .load(read_ty, MemFlagsData::new(), ptr, field_off);
                vars.def(&mut builder, inst.dst(), dst_ty, val);
                opt_state.clear_non_null(inst.dst());
            }
            OpCode::SetFieldI32 | OpCode::SetFieldF64 => {
                let obj = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                opt_state.ensure_non_null(
                    &mut builder,
                    ctx_ptr,
                    inst.src1(),
                    obj,
                    rt_trap_null_ref,
                );
                let (val_ty, field_width) = if opcode == OpCode::SetFieldI32 {
                    (RegType::I32, 4i64)
                } else {
                    (RegType::F64, 8i64)
                };
                let obj_ext = builder.ins().uextend(ptr_ty, obj);
                let field_off = inst.src2() as i32;
                emit_heap_bounds_guard(
                    &mut builder,
                    ctx_ptr,
                    ptr_ty,
                    obj_ext,
                    i64::from(field_off) + field_width,
                    rt_trap_null_ref,
                    unwind_blk,
                );
                let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                let ptr = builder.ins().iadd(heap_base, obj_ext);
                let val = vars.use_val(&mut builder, inst.dst(), val_ty);
                builder
                    .ins()
                    .store(MemFlagsData::new(), val, ptr, field_off);
            }
            OpCode::GetField => {
                let obj = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                opt_state.ensure_non_null(
                    &mut builder,
                    ctx_ptr,
                    inst.src1(),
                    obj,
                    rt_trap_null_ref,
                );
                let raw_flags = inst.flags();
                let dst_ty = inst_ty.dst_ty.unwrap_or(RegType::Boxed);
                let is_fast_tag = (raw_flags & 1) == 0
                    && matches!(
                        raw_flags,
                        2 | 4 | 6 | 8 | 10 | 12 | 14 | 16 | 18 | 20 | 22 | 24
                    )
                    && !(raw_flags == 24 && dst_ty == RegType::Boxed);
                if !is_fast_tag {
                    let off_val = builder.ins().iconst(types::I32, i64::from(inst.src2()));
                    let flags_val = builder.ins().iconst(types::I8, i64::from(raw_flags));
                    let ty_code_val = builder
                        .ins()
                        .iconst(types::I32, i64::from(dst_ty.to_code()));
                    let call = builder.ins().call(
                        rt_get_field_slow_ref,
                        &[ctx_ptr, obj, off_val, flags_val, ty_code_val],
                    );
                    let ret_raw = builder.inst_results(call)[0];
                    emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                    let typed = decode_raw_word(&mut builder, ret_raw, dst_ty);
                    vars.def(&mut builder, inst.dst(), dst_ty, typed);
                    opt_state.clear_non_null(inst.dst());
                } else {
                    let field_width = match raw_flags {
                        2 | 4 | 22 => 1i64,
                        6 | 8 => 2i64,
                        10 | 12 | 18 => 4i64,
                        14 | 16 | 20 | 24 => 8i64,
                        #[allow(unreachable_patterns)]
                        _ => return Err(()),
                    };
                    let obj_ext = builder.ins().uextend(ptr_ty, obj);
                    let field_off = inst.src2() as i32;
                    emit_heap_bounds_guard(
                        &mut builder,
                        ctx_ptr,
                        ptr_ty,
                        obj_ext,
                        i64::from(field_off) + field_width,
                        rt_trap_null_ref,
                        unwind_blk,
                    );
                    let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                    let ptr = builder.ins().iadd(heap_base, obj_ext);
                    match inst.flags() {
                        2 => {
                            let raw =
                                builder
                                    .ins()
                                    .load(types::I8, MemFlagsData::new(), ptr, field_off);
                            let val = builder.ins().sextend(types::I32, raw);
                            vars.def(&mut builder, inst.dst(), RegType::I32, val);
                        }
                        4 => {
                            let raw =
                                builder
                                    .ins()
                                    .load(types::I8, MemFlagsData::new(), ptr, field_off);
                            let val = builder.ins().uextend(types::I32, raw);
                            vars.def(&mut builder, inst.dst(), RegType::I32, val);
                        }
                        6 => {
                            let raw =
                                builder
                                    .ins()
                                    .load(types::I16, MemFlagsData::new(), ptr, field_off);
                            let val = builder.ins().sextend(types::I32, raw);
                            vars.def(&mut builder, inst.dst(), RegType::I32, val);
                        }
                        8 => {
                            let raw =
                                builder
                                    .ins()
                                    .load(types::I16, MemFlagsData::new(), ptr, field_off);
                            let val = builder.ins().uextend(types::I32, raw);
                            vars.def(&mut builder, inst.dst(), RegType::I32, val);
                        }
                        10 | 12 => {
                            let val =
                                builder
                                    .ins()
                                    .load(types::I32, MemFlagsData::new(), ptr, field_off);
                            vars.def(&mut builder, inst.dst(), RegType::I32, val);
                        }
                        14 | 16 => {
                            let val =
                                builder
                                    .ins()
                                    .load(types::I64, MemFlagsData::new(), ptr, field_off);
                            vars.def(&mut builder, inst.dst(), RegType::I64, val);
                        }
                        18 => {
                            let f32_val =
                                builder
                                    .ins()
                                    .load(types::F32, MemFlagsData::new(), ptr, field_off);
                            let val = builder.ins().fpromote(types::F64, f32_val);
                            vars.def(&mut builder, inst.dst(), RegType::F64, val);
                        }
                        20 => {
                            let val =
                                builder
                                    .ins()
                                    .load(types::F64, MemFlagsData::new(), ptr, field_off);
                            vars.def(&mut builder, inst.dst(), RegType::F64, val);
                        }
                        22 => {
                            let raw =
                                builder
                                    .ins()
                                    .load(types::I8, MemFlagsData::new(), ptr, field_off);
                            let nz = builder.ins().icmp_imm_s(IntCC::NotEqual, raw, 0);
                            let val = builder.ins().uextend(types::I32, nz);
                            vars.def_bool(&mut builder, inst.dst(), val);
                        }
                        24 => {
                            let raw =
                                builder
                                    .ins()
                                    .load(types::I64, MemFlagsData::new(), ptr, field_off);
                            let tag = builder.ins().ushr_imm_u(raw, 48);
                            let is_fn = builder.ins().icmp_imm_s(IntCC::Equal, tag, 0x7FFB);
                            let raw_32 = builder.ins().ireduce(types::I32, raw);
                            let fn_bit = builder
                                .ins()
                                .iconst(types::I32, i64::from(crate::vm::jit::JIT_FNPTR_BIT));
                            let fn_32 = builder.ins().bor(raw_32, fn_bit);
                            let addr = builder.ins().select(is_fn, fn_32, raw_32);
                            vars.def(&mut builder, inst.dst(), RegType::Ref, addr);
                        }
                        #[allow(unreachable_patterns)]
                        _ => return Err(()),
                    }
                    opt_state.clear_non_null(inst.dst());
                }
            }
            OpCode::SetField => {
                let raw_flags = inst.flags();
                let is_weak = (raw_flags & solix_common::bytecode::instruction::FLAG_WEAK) != 0;
                let is_move = (raw_flags & solix_common::bytecode::instruction::FLAG_MOVE) != 0;
                let field_tag = (raw_flags & !solix_common::bytecode::instruction::FLAG_MOVE) >> 1;
                let obj = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                opt_state.ensure_non_null(
                    &mut builder,
                    ctx_ptr,
                    inst.src1(),
                    obj,
                    rt_trap_null_ref,
                );
                let val_ty = inst_ty.src_ty.unwrap_or(RegType::Boxed);
                let val = vars.use_val(&mut builder, inst.dst(), val_ty);
                if is_weak
                    || !matches!(field_tag, 1..=12)
                    || (field_tag == 12 && val_ty != RegType::Ref)
                {
                    if is_move && val_ty == RegType::Ref {
                        let null_val = builder.ins().iconst(types::I32, 0);
                        vars.def(&mut builder, inst.dst(), RegType::Ref, null_val);
                        opt_state.clear_non_null(inst.dst());
                    }
                    let off_val = builder.ins().iconst(types::I32, i64::from(inst.src2()));
                    let flags_val = builder.ins().iconst(types::I8, i64::from(raw_flags));
                    let raw_val = encode_raw_word(&mut builder, val, val_ty);
                    let ty_code_val = builder.ins().iconst(
                        types::I32,
                        i64::from(val_ty.to_code()) | (i64::from(inst_ty.bool_args) << 16),
                    );
                    let call = builder.ins().call(
                        rt_set_field_slow_ref,
                        &[ctx_ptr, obj, off_val, flags_val, raw_val, ty_code_val],
                    );
                    let trapped = builder.inst_results(call)[0];
                    let is_trap = builder.ins().icmp_imm_s(IntCC::NotEqual, trapped, 0);
                    let trap_blk = builder.create_block();
                    let ok_blk = builder.create_block();
                    builder.ins().brif(is_trap, trap_blk, &[], ok_blk, &[]);
                    builder.switch_to_block(trap_blk);
                    builder.ins().jump(unwind_blk, &[]);
                    builder.switch_to_block(ok_blk);
                    opt_state.invalidate_heap();
                } else if field_tag == 12 {
                    if is_move && val_ty == RegType::Ref {
                        let null_val = builder.ins().iconst(types::I32, 0);
                        vars.def(&mut builder, inst.dst(), RegType::Ref, null_val);
                        // Moving the reference clears the source register to null, so any
                        // cached non-null fact for that register is no longer valid.
                        opt_state.clear_non_null(inst.dst());
                    }
                    let off_val = builder.ins().iconst(types::I32, i64::from(inst.src2()));
                    let move_val = builder
                        .ins()
                        .iconst(types::I8, i64::from(u8::from(is_move)));
                    builder
                        .ins()
                        .call(rt_set_field_ref_fn, &[ctx_ptr, obj, off_val, val, move_val]);
                    emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                    opt_state.invalidate_heap();
                } else {
                    let obj_ext = builder.ins().uextend(ptr_ty, obj);
                    let field_off = inst.src2() as i32;
                    let field_width = match field_tag {
                        1 | 2 | 11 => 1i64,
                        3 | 4 => 2i64,
                        5 | 6 | 9 => 4i64,
                        7 | 8 | 10 => 8i64,
                        #[allow(unreachable_patterns)]
                        _ => return Err(()),
                    };
                    emit_heap_bounds_guard(
                        &mut builder,
                        ctx_ptr,
                        ptr_ty,
                        obj_ext,
                        i64::from(field_off) + field_width,
                        rt_trap_null_ref,
                        unwind_blk,
                    );
                    let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                    let ptr = builder.ins().iadd(heap_base, obj_ext);
                    let store_val = match field_tag {
                        1 | 2 => builder.ins().ireduce(types::I8, val),
                        3 | 4 => builder.ins().ireduce(types::I16, val),
                        9 => builder.ins().fdemote(types::F32, val),
                        11 => builder.ins().icmp_imm_s(IntCC::NotEqual, val, 0),
                        _ => val,
                    };
                    builder
                        .ins()
                        .store(MemFlagsData::new(), store_val, ptr, field_off);
                }
            }
            OpCode::EqRef | OpCode::NeqRef => {
                let cc = if opcode == OpCode::EqRef {
                    IntCC::Equal
                } else {
                    IntCC::NotEqual
                };
                let cmp = if vars.is_boxed(inst.src1()) || vars.is_boxed(inst.src2()) {
                    let lhs = if vars.is_boxed(inst.src1()) {
                        vars.use_val(&mut builder, inst.src1(), RegType::Boxed)
                    } else {
                        let ref_val = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                        emit_box_value(&mut builder, ref_val, RegType::Ref, false, vars.rt_box_i64)
                    };
                    let rhs = if vars.is_boxed(inst.src2()) {
                        vars.use_val(&mut builder, inst.src2(), RegType::Boxed)
                    } else {
                        let ref_val = vars.use_val(&mut builder, inst.src2(), RegType::Ref);
                        emit_box_value(&mut builder, ref_val, RegType::Ref, false, vars.rt_box_i64)
                    };
                    builder.ins().icmp(cc, lhs, rhs)
                } else {
                    let lhs = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                    let rhs = vars.use_val(&mut builder, inst.src2(), RegType::Ref);
                    builder.ins().icmp(cc, lhs, rhs)
                };
                let res = builder.ins().uextend(types::I32, cmp);
                vars.def_bool(&mut builder, inst.dst(), res);
            }
            OpCode::EqString | OpCode::NeqString => {
                let lhs = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                let rhs = vars.use_val(&mut builder, inst.src2(), RegType::Ref);
                let same_ptr = builder.ins().icmp(IntCC::Equal, lhs, rhs);

                let same_blk = builder.create_block();
                let diff_ptr_blk = builder.create_block();
                let non_null_blk = builder.create_block();
                let slow_eq_blk = builder.create_block();
                let neq_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I32);

                builder
                    .ins()
                    .brif(same_ptr, same_blk, &[], diff_ptr_blk, &[]);

                builder.switch_to_block(same_blk);
                let one_val = builder.ins().iconst(types::I32, 1);
                builder.ins().jump(merge_blk, &[BlockArg::Value(one_val)]);

                builder.switch_to_block(diff_ptr_blk);
                let lhs_zero = builder.ins().icmp_imm_s(IntCC::Equal, lhs, 0);
                let rhs_zero = builder.ins().icmp_imm_s(IntCC::Equal, rhs, 0);
                let any_zero = builder.ins().bor(lhs_zero, rhs_zero);
                builder
                    .ins()
                    .brif(any_zero, neq_blk, &[], non_null_blk, &[]);

                builder.switch_to_block(non_null_blk);
                let heap_base = opt_state.peek_or_load_heap_base(&mut builder, ctx_ptr, ptr_ty);
                let lhs_ext = builder.ins().uextend(ptr_ty, lhs);
                let rhs_ext = builder.ins().uextend(ptr_ty, rhs);
                let lhs_ptr = builder.ins().iadd(heap_base, lhs_ext);
                let rhs_ptr = builder.ins().iadd(heap_base, rhs_ext);
                let lhs_len = builder
                    .ins()
                    .load(types::I32, MemFlagsData::new(), lhs_ptr, -8);
                let rhs_len = builder
                    .ins()
                    .load(types::I32, MemFlagsData::new(), rhs_ptr, -8);
                let len_eq = builder.ins().icmp(IntCC::Equal, lhs_len, rhs_len);
                let short_check_blk = builder.create_block();
                let loop_hdr_blk = builder.create_block();
                let loop_body_blk = builder.create_block();
                builder.append_block_param(loop_hdr_blk, types::I32);
                builder
                    .ins()
                    .brif(len_eq, short_check_blk, &[], neq_blk, &[]);

                builder.switch_to_block(short_check_blk);
                let is_empty = builder.ins().icmp_imm_s(IntCC::Equal, lhs_len, 0);
                let non_empty_len_blk = builder.create_block();
                builder
                    .ins()
                    .brif(is_empty, same_blk, &[], non_empty_len_blk, &[]);

                builder.switch_to_block(non_empty_len_blk);
                let is_short =
                    builder
                        .ins()
                        .icmp_imm_s(IntCC::UnsignedLessThanOrEqual, lhs_len, 16);
                let zero_idx = builder.ins().iconst(types::I32, 0);
                builder.ins().brif(
                    is_short,
                    loop_hdr_blk,
                    &[BlockArg::Value(zero_idx)],
                    slow_eq_blk,
                    &[],
                );

                builder.switch_to_block(loop_hdr_blk);
                let byte_idx = builder.block_params(loop_hdr_blk)[0];
                let more_bytes = builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThan, byte_idx, lhs_len);
                builder
                    .ins()
                    .brif(more_bytes, loop_body_blk, &[], same_blk, &[]);

                builder.switch_to_block(loop_body_blk);
                let idx_ext = builder.ins().uextend(ptr_ty, byte_idx);
                let lhs_char_ptr = builder.ins().iadd(lhs_ptr, idx_ext);
                let rhs_char_ptr = builder.ins().iadd(rhs_ptr, idx_ext);
                let lhs_byte = builder
                    .ins()
                    .load(types::I8, MemFlagsData::new(), lhs_char_ptr, 0);
                let rhs_byte = builder
                    .ins()
                    .load(types::I8, MemFlagsData::new(), rhs_char_ptr, 0);
                let bytes_match = builder.ins().icmp(IntCC::Equal, lhs_byte, rhs_byte);
                let next_idx = builder.ins().iadd_imm_s(byte_idx, 1);
                builder.ins().brif(
                    bytes_match,
                    loop_hdr_blk,
                    &[BlockArg::Value(next_idx)],
                    neq_blk,
                    &[],
                );

                builder.switch_to_block(neq_blk);
                let zero_val = builder.ins().iconst(types::I32, 0);
                builder.ins().jump(merge_blk, &[BlockArg::Value(zero_val)]);

                builder.switch_to_block(slow_eq_blk);
                let call = builder.ins().call(rt_string_eq_ref, &[ctx_ptr, lhs, rhs]);
                let eq_byte = builder.inst_results(call)[0];
                let eq_i32 = builder.ins().uextend(types::I32, eq_byte);
                builder.ins().jump(merge_blk, &[BlockArg::Value(eq_i32)]);

                builder.switch_to_block(merge_blk);
                let eq_res = builder.block_params(merge_blk)[0];
                let res = if opcode == OpCode::EqString {
                    eq_res
                } else {
                    builder.ins().bxor_imm_u(eq_res, 1)
                };
                vars.def_bool(&mut builder, inst.dst(), res);
            }
            OpCode::ArrayLength => {
                use crate::memory::BlockTag;

                let arr = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                opt_state.ensure_non_null(
                    &mut builder,
                    ctx_ptr,
                    inst.src1(),
                    arr,
                    rt_trap_null_ref,
                );
                let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                emit_heap_addr_guard(
                    &mut builder,
                    ctx_ptr,
                    ptr_ty,
                    arr,
                    rt_trap_null_ref,
                    unwind_blk,
                );
                let arr_ext = builder.ins().uextend(ptr_ty, arr);
                let arr_ptr = builder.ins().iadd(heap_base, arr_ext);
                let tag_byte = builder
                    .ins()
                    .load(types::I8, MemFlagsData::new(), arr_ptr, -1);
                let tag_shift = builder.ins().ushr_imm_u(tag_byte, 4);
                let tag_nibble = builder.ins().band_imm_u(tag_shift, 0x0F);
                let is_str = builder.ins().icmp_imm_s(
                    IntCC::Equal,
                    tag_nibble,
                    i64::from(BlockTag::String.to_u8()),
                );
                let str_len = builder
                    .ins()
                    .load(types::I32, MemFlagsData::new(), arr_ptr, -8);
                let arr_len = builder
                    .ins()
                    .load(types::I32, MemFlagsData::new(), arr_ptr, 0);
                let final_len = builder.ins().select(is_str, str_len, arr_len);
                vars.def(&mut builder, inst.dst(), RegType::I32, final_len);
                opt_state.clear_non_null(inst.dst());
            }
            OpCode::GetArray => {
                let dst_ty = inst_ty.dst_ty.unwrap_or(RegType::I32);
                let hoisted_arr = find_hoisted_array(&active_hoisted_loops, inst.src1());
                let cached_bounds = if dst_ty == RegType::I32 {
                    opt_state
                        .checked_array_bounds
                        .and_then(|(c_arr, c_idx, c_ptr, c_sz, c_tag)| {
                            if c_arr == inst.src1() && c_idx == inst.src2() {
                                Some((c_ptr, c_sz, c_tag))
                            } else {
                                None
                            }
                        })
                } else {
                    None
                };
                let arr = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                if hoisted_arr.is_none() {
                    opt_state.ensure_non_null(
                        &mut builder,
                        ctx_ptr,
                        inst.src1(),
                        arr,
                        rt_trap_null_ref,
                    );
                }
                let idx_i32 = vars.use_val(&mut builder, inst.src2(), RegType::I32);

                let (arr_ptr, elem_sz, elem_ty_tag_u, is_arr_opt, arr_len_opt, in_bounds_opt) =
                    if let Some((c_ptr, c_sz, c_tag)) = cached_bounds {
                        (c_ptr, c_sz, c_tag, None, None, None)
                    } else if let Some(hoisted) = hoisted_arr {
                        let in_bounds =
                            builder
                                .ins()
                                .icmp(IntCC::UnsignedLessThan, idx_i32, hoisted.arr_len);
                        (
                            hoisted.arr_ptr,
                            hoisted.elem_sz,
                            hoisted.elem_ty_tag_u,
                            Some(hoisted.is_arr_valid),
                            Some(hoisted.arr_len),
                            Some(in_bounds),
                        )
                    } else {
                        let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                        emit_heap_addr_guard(
                            &mut builder,
                            ctx_ptr,
                            ptr_ty,
                            arr,
                            rt_trap_null_ref,
                            unwind_blk,
                        );
                        let arr_ext = builder.ins().uextend(ptr_ty, arr);
                        let arr_ptr = builder.ins().iadd(heap_base, arr_ext);
                        let tag_byte =
                            builder
                                .ins()
                                .load(types::I8, MemFlagsData::new(), arr_ptr, -1);
                        let tag_shift = builder.ins().ushr_imm_u(tag_byte, 4);
                        let tag_nibble = builder.ins().band_imm_u(tag_shift, 0x0F);
                        let is_arr = emit_is_array_header_tag(&mut builder, tag_nibble);
                        let elem_sz =
                            builder
                                .ins()
                                .load(types::I8, MemFlagsData::new(), arr_ptr, 4);
                        let elem_ty_tag =
                            builder
                                .ins()
                                .load(types::I8, MemFlagsData::new(), arr_ptr, 7);
                        let elem_ty_tag_u = builder.ins().uextend(types::I32, elem_ty_tag);
                        let arr_len =
                            builder
                                .ins()
                                .load(types::I32, MemFlagsData::new(), arr_ptr, 0);
                        let in_bounds =
                            builder
                                .ins()
                                .icmp(IntCC::UnsignedLessThan, idx_i32, arr_len);
                        (
                            arr_ptr,
                            elem_sz,
                            elem_ty_tag_u,
                            Some(is_arr),
                            Some(arr_len),
                            Some(in_bounds),
                        )
                    };

                let arr_blk = builder.create_block();
                let bounds_ok_blk = builder.create_block();
                let oob_blk = builder.create_block();
                let fast_load_blk = builder.create_block();
                let fast_1b_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, reg_type_to_clif(dst_ty));

                match dst_ty {
                    RegType::I64 | RegType::F64 | RegType::Ref => {
                        let (Some(is_arr), Some(in_bounds)) = (is_arr_opt, in_bounds_opt) else {
                            return Err(());
                        };
                        let is_8b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 8);
                        let tag_ok = match dst_ty {
                            RegType::F64 => {
                                builder.ins().icmp_imm_s(IntCC::Equal, elem_ty_tag_u, 10)
                            }
                            RegType::Ref => builder.ins().icmp_imm_s(
                                IntCC::SignedGreaterThanOrEqual,
                                elem_ty_tag_u,
                                13,
                            ),
                            _ => {
                                let not_zero =
                                    builder.ins().icmp_imm_s(IntCC::NotEqual, elem_ty_tag_u, 0);
                                let not_f64 =
                                    builder.ins().icmp_imm_s(IntCC::NotEqual, elem_ty_tag_u, 10);
                                let not_ref = builder.ins().icmp_imm_s(
                                    IntCC::SignedLessThan,
                                    elem_ty_tag_u,
                                    13,
                                );
                                let ok1 = builder.ins().band(not_zero, not_f64);
                                builder.ins().band(ok1, not_ref)
                            }
                        };
                        let fast_sz_tag = builder.ins().band(is_8b, tag_ok);
                        let fast_hdr = builder.ins().band(is_arr, fast_sz_tag);
                        builder.ins().brif(fast_hdr, arr_blk, &[], slow_blk, &[]);

                        builder.switch_to_block(arr_blk);
                        builder
                            .ins()
                            .brif(in_bounds, fast_load_blk, &[], oob_blk, &[]);

                        builder.switch_to_block(bounds_ok_blk);
                        builder.ins().jump(slow_blk, &[]);
                        builder.switch_to_block(fast_1b_blk);
                        builder.ins().jump(slow_blk, &[]);

                        builder.switch_to_block(fast_load_blk);
                        let idx_ext = builder.ins().uextend(ptr_ty, idx_i32);
                        let off8 = builder.ins().ishl_imm_u(idx_ext, 3);
                        let ptr8 = builder.ins().iadd(arr_ptr, off8);
                        let loaded = if dst_ty == RegType::F64 {
                            builder.ins().load(types::F64, MemFlagsData::new(), ptr8, 8)
                        } else if dst_ty == RegType::I64 {
                            builder.ins().load(types::I64, MemFlagsData::new(), ptr8, 8)
                        } else if dst_ty == RegType::Ref {
                            let raw = builder.ins().load(types::I64, MemFlagsData::new(), ptr8, 8);
                            // Preserve Value::FnPtr (upper 16-bit tag 0x7FFB) using JIT_FNPTR_BIT
                            // so function IDs are not misinterpreted as heap offsets.
                            let tag = builder.ins().ushr_imm_u(raw, 48);
                            let is_fn = builder.ins().icmp_imm_s(IntCC::Equal, tag, 0x7FFB);
                            let raw_32 = builder.ins().ireduce(types::I32, raw);
                            let fn_bit = builder
                                .ins()
                                .iconst(types::I32, i64::from(crate::vm::jit::JIT_FNPTR_BIT));
                            let fn_32 = builder.ins().bor(raw_32, fn_bit);
                            builder.ins().select(is_fn, fn_32, raw_32)
                        } else {
                            let raw = builder.ins().load(types::I64, MemFlagsData::new(), ptr8, 8);
                            builder.ins().ireduce(types::I32, raw)
                        };
                        builder.ins().jump(merge_blk, &[BlockArg::Value(loaded)]);
                    }
                    RegType::I32 => {
                        if let (Some(is_arr), Some(in_bounds)) = (is_arr_opt, in_bounds_opt) {
                            builder.ins().brif(is_arr, arr_blk, &[], slow_blk, &[]);

                            builder.switch_to_block(arr_blk);
                            builder
                                .ins()
                                .brif(in_bounds, bounds_ok_blk, &[], oob_blk, &[]);
                        } else {
                            builder.ins().jump(bounds_ok_blk, &[]);
                            builder.switch_to_block(arr_blk);
                            builder.ins().jump(bounds_ok_blk, &[]);
                        }

                        builder.switch_to_block(bounds_ok_blk);
                        let (is_4b_int, is_1b) = if let Some(hoisted) = hoisted_arr {
                            (hoisted.is_4b_int, hoisted.is_1b_arr)
                        } else {
                            let is_4b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 4);
                            let not_f32 =
                                builder.ins().icmp_imm_s(IntCC::NotEqual, elem_ty_tag_u, 9);
                            (
                                builder.ins().band(is_4b, not_f32),
                                builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 1),
                            )
                        };
                        let check_1b_blk = builder.create_block();
                        builder
                            .ins()
                            .brif(is_4b_int, fast_load_blk, &[], check_1b_blk, &[]);
                        builder.switch_to_block(check_1b_blk);
                        builder.ins().brif(is_1b, fast_1b_blk, &[], slow_blk, &[]);

                        builder.switch_to_block(fast_load_blk);
                        let idx_ext4 = builder.ins().uextend(ptr_ty, idx_i32);
                        let off4 = builder.ins().ishl_imm_u(idx_ext4, 2);
                        let ptr4 = builder.ins().iadd(arr_ptr, off4);
                        let val4 = builder.ins().load(types::I32, MemFlagsData::new(), ptr4, 8);
                        builder.ins().jump(merge_blk, &[BlockArg::Value(val4)]);

                        builder.switch_to_block(fast_1b_blk);
                        let idx_ext1 = builder.ins().uextend(ptr_ty, idx_i32);
                        let ptr1 = builder.ins().iadd(arr_ptr, idx_ext1);
                        let val1 = builder.ins().load(types::I8, MemFlagsData::new(), ptr1, 8);
                        let is_bool = builder.ins().icmp_imm_s(IntCC::Equal, elem_ty_tag_u, 11);
                        let is_u8 = builder.ins().icmp_imm_s(IntCC::Equal, elem_ty_tag_u, 5);
                        // Normalize bool[] (tag 11) bytes via val != 0 to match jit_get_array_slow.
                        let val1_bool = builder.ins().icmp_imm_s(IntCC::NotEqual, val1, 0);
                        let val1_bool_i32 = builder.ins().uextend(types::I32, val1_bool);
                        let val1_u = builder.ins().uextend(types::I32, val1);
                        let val1_s = builder.ins().sextend(types::I32, val1);
                        let non_bool = builder.ins().select(is_u8, val1_u, val1_s);
                        let val1_i32 = builder.ins().select(is_bool, val1_bool_i32, non_bool);
                        builder.ins().jump(merge_blk, &[BlockArg::Value(val1_i32)]);
                    }
                    RegType::Boxed => {
                        let (Some(is_arr), Some(in_bounds)) = (is_arr_opt, in_bounds_opt) else {
                            return Err(());
                        };
                        builder.ins().brif(is_arr, arr_blk, &[], slow_blk, &[]);
                        builder.switch_to_block(arr_blk);
                        builder.ins().brif(in_bounds, slow_blk, &[], oob_blk, &[]);
                    }
                }

                builder.switch_to_block(oob_blk);
                let idx_i64_oob = builder.ins().sextend(types::I64, idx_i32);
                let len_i64_oob = if let Some(arr_len) = arr_len_opt {
                    builder.ins().uextend(types::I64, arr_len)
                } else {
                    builder.ins().iconst(types::I64, 0)
                };
                builder
                    .ins()
                    .call(rt_trap_oob_ref, &[ctx_ptr, idx_i64_oob, len_i64_oob]);
                builder.ins().jump(unwind_blk, &[]);

                builder.switch_to_block(slow_blk);
                let idx_i64_slow = builder.ins().sextend(types::I64, idx_i32);
                let ty_code_val = builder
                    .ins()
                    .iconst(types::I32, i64::from(dst_ty.to_code()));
                let call = builder.ins().call(
                    rt_get_array_slow_ref,
                    &[ctx_ptr, arr, idx_i64_slow, ty_code_val],
                );
                let raw_word = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                let typed = decode_raw_word(&mut builder, raw_word, dst_ty);
                builder.ins().jump(merge_blk, &[BlockArg::Value(typed)]);

                builder.switch_to_block(merge_blk);
                let merged_val = builder.block_params(merge_blk)[0];
                vars.def(&mut builder, inst.dst(), dst_ty, merged_val);
                opt_state.clear_non_null(inst.dst());
            }
            OpCode::SetArray => {
                let hoisted_arr = find_hoisted_array(&active_hoisted_loops, inst.dst());
                let arr = vars.use_val(&mut builder, inst.dst(), RegType::Ref);
                let val_ty = inst_ty.src_ty.unwrap_or(RegType::Boxed);
                if hoisted_arr.is_none() || matches!(val_ty, RegType::Ref | RegType::Boxed) {
                    opt_state.ensure_non_null(
                        &mut builder,
                        ctx_ptr,
                        inst.dst(),
                        arr,
                        rt_trap_null_ref,
                    );
                }
                let idx_i32 = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let val = vars.use_val(&mut builder, inst.src2(), val_ty);

                if matches!(val_ty, RegType::Ref | RegType::Boxed) {
                    let idx_i64 = builder.ins().sextend(types::I64, idx_i32);
                    let raw_val = encode_raw_word(&mut builder, val, val_ty);
                    let ty_code_val = builder.ins().iconst(
                        types::I32,
                        i64::from(val_ty.to_code()) | (i64::from(inst_ty.bool_args) << 16),
                    );
                    let is_move =
                        (inst.flags() & solix_common::bytecode::instruction::FLAG_MOVE) != 0;
                    if is_move && matches!(val_ty, RegType::Ref | RegType::Boxed) {
                        if val_ty == RegType::Ref {
                            let null_val = builder.ins().iconst(types::I32, 0);
                            vars.def(&mut builder, inst.src2(), RegType::Ref, null_val);
                        } else {
                            vars.clear_ref_if_present(&mut builder, inst.src2());
                        }
                        // Moving the reference clears the source register to null, so any
                        // cached non-null fact for that register is no longer valid.
                        opt_state.clear_non_null(inst.src2());
                    }
                    let move_val = builder
                        .ins()
                        .iconst(types::I8, i64::from(u8::from(is_move)));
                    builder.ins().call(
                        rt_set_array_slow_ref,
                        &[ctx_ptr, arr, idx_i64, raw_val, ty_code_val, move_val],
                    );
                    emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                    opt_state.invalidate_heap();
                } else {
                    let (arr_ptr, is_arr, elem_sz, arr_len, elem_ty_tag_u) =
                        if let Some(hoisted) = hoisted_arr {
                            (
                                hoisted.arr_ptr,
                                hoisted.is_arr_valid,
                                hoisted.elem_sz,
                                hoisted.arr_len,
                                hoisted.elem_ty_tag_u,
                            )
                        } else {
                            let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                            let arr_ext = builder.ins().uextend(ptr_ty, arr);
                            let arr_ptr = builder.ins().iadd(heap_base, arr_ext);
                            let tag_byte =
                                builder
                                    .ins()
                                    .load(types::I8, MemFlagsData::new(), arr_ptr, -1);
                            let tag_shift = builder.ins().ushr_imm_u(tag_byte, 4);
                            let tag_nibble = builder.ins().band_imm_u(tag_shift, 0x0F);
                            let is_arr = emit_is_array_header_tag(&mut builder, tag_nibble);
                            let elem_sz =
                                builder
                                    .ins()
                                    .load(types::I8, MemFlagsData::new(), arr_ptr, 4);
                            let arr_len =
                                builder
                                    .ins()
                                    .load(types::I32, MemFlagsData::new(), arr_ptr, 0);
                            let elem_ty_tag =
                                builder
                                    .ins()
                                    .load(types::I8, MemFlagsData::new(), arr_ptr, 7);
                            let elem_ty_tag_u = builder.ins().uextend(types::I32, elem_ty_tag);
                            (arr_ptr, is_arr, elem_sz, arr_len, elem_ty_tag_u)
                        };

                    let arr_blk = builder.create_block();
                    let bounds_ok_blk = builder.create_block();
                    let oob_blk = builder.create_block();
                    let fast_store_blk = builder.create_block();
                    let fast_1b_blk = builder.create_block();
                    let slow_blk = builder.create_block();
                    let done_blk = builder.create_block();

                    let in_bounds = builder
                        .ins()
                        .icmp(IntCC::UnsignedLessThan, idx_i32, arr_len);
                    match val_ty {
                        RegType::I32 => {
                            builder.ins().brif(is_arr, arr_blk, &[], slow_blk, &[]);

                            builder.switch_to_block(arr_blk);
                            builder
                                .ins()
                                .brif(in_bounds, bounds_ok_blk, &[], oob_blk, &[]);

                            builder.switch_to_block(bounds_ok_blk);
                            if inst_ty.bool_args != 0 {
                                let is_bool_arr = if let Some(hoisted) = hoisted_arr {
                                    hoisted.is_1b_bool
                                } else {
                                    let is_1b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 1);
                                    let is_bool_tag =
                                        builder.ins().icmp_imm_s(IntCC::Equal, elem_ty_tag_u, 11);
                                    builder.ins().band(is_1b, is_bool_tag)
                                };
                                builder
                                    .ins()
                                    .brif(is_bool_arr, fast_1b_blk, &[], slow_blk, &[]);
                            } else {
                                let (is_4b_int, is_1b) = if let Some(hoisted) = hoisted_arr {
                                    (hoisted.is_4b_int, hoisted.is_1b_arr)
                                } else {
                                    let is_4b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 4);
                                    let not_f32 =
                                        builder.ins().icmp_imm_s(IntCC::NotEqual, elem_ty_tag_u, 9);
                                    (
                                        builder.ins().band(is_4b, not_f32),
                                        builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 1),
                                    )
                                };
                                let check_1b_blk = builder.create_block();
                                builder.ins().brif(
                                    is_4b_int,
                                    fast_store_blk,
                                    &[],
                                    check_1b_blk,
                                    &[],
                                );
                                builder.switch_to_block(check_1b_blk);
                                builder.ins().brif(is_1b, fast_1b_blk, &[], slow_blk, &[]);
                            }

                            builder.switch_to_block(fast_store_blk);
                            let idx_ext4 = builder.ins().uextend(ptr_ty, idx_i32);
                            let off4 = builder.ins().ishl_imm_u(idx_ext4, 2);
                            let ptr4 = builder.ins().iadd(arr_ptr, off4);
                            builder.ins().store(MemFlagsData::new(), val, ptr4, 8);
                            builder.ins().jump(done_blk, &[]);

                            builder.switch_to_block(fast_1b_blk);
                            let idx_ext1 = builder.ins().uextend(ptr_ty, idx_i32);
                            let ptr1 = builder.ins().iadd(arr_ptr, idx_ext1);
                            let raw_byte = builder.ins().ireduce(types::I8, val);
                            // Normalize bool[] (tag 11) stores to canonical {0, 1} bytes.
                            let is_bool = builder.ins().icmp_imm_s(IntCC::Equal, elem_ty_tag_u, 11);
                            let norm_bool = builder.ins().icmp_imm_s(IntCC::NotEqual, val, 0);
                            let byte_val = builder.ins().select(is_bool, norm_bool, raw_byte);
                            builder.ins().store(MemFlagsData::new(), byte_val, ptr1, 8);
                            builder.ins().jump(done_blk, &[]);
                        }
                        RegType::I64 | RegType::F64 => {
                            let is_8b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 8);
                            let tag_ok = if val_ty == RegType::F64 {
                                builder.ins().icmp_imm_s(IntCC::Equal, elem_ty_tag_u, 10)
                            } else {
                                let not_zero =
                                    builder.ins().icmp_imm_s(IntCC::NotEqual, elem_ty_tag_u, 0);
                                let not_f64 =
                                    builder.ins().icmp_imm_s(IntCC::NotEqual, elem_ty_tag_u, 10);
                                let not_ref = builder.ins().icmp_imm_s(
                                    IntCC::SignedLessThan,
                                    elem_ty_tag_u,
                                    13,
                                );
                                let ok1 = builder.ins().band(not_zero, not_f64);
                                builder.ins().band(ok1, not_ref)
                            };
                            let fast_sz_tag = builder.ins().band(is_8b, tag_ok);
                            let fast_hdr = builder.ins().band(is_arr, fast_sz_tag);
                            builder.ins().brif(fast_hdr, arr_blk, &[], slow_blk, &[]);

                            builder.switch_to_block(arr_blk);
                            builder
                                .ins()
                                .brif(in_bounds, fast_store_blk, &[], oob_blk, &[]);

                            builder.switch_to_block(bounds_ok_blk);
                            builder.ins().jump(slow_blk, &[]);
                            builder.switch_to_block(fast_1b_blk);
                            builder.ins().jump(slow_blk, &[]);

                            builder.switch_to_block(fast_store_blk);
                            let idx_ext8 = builder.ins().uextend(ptr_ty, idx_i32);
                            let off8 = builder.ins().ishl_imm_u(idx_ext8, 3);
                            let ptr8 = builder.ins().iadd(arr_ptr, off8);
                            builder.ins().store(MemFlagsData::new(), val, ptr8, 8);
                            builder.ins().jump(done_blk, &[]);
                        }
                        RegType::Ref | RegType::Boxed => {}
                    }

                    builder.switch_to_block(oob_blk);
                    let idx_i64_oob = builder.ins().sextend(types::I64, idx_i32);
                    let len_i64_oob = builder.ins().uextend(types::I64, arr_len);
                    builder
                        .ins()
                        .call(rt_trap_oob_ref, &[ctx_ptr, idx_i64_oob, len_i64_oob]);
                    builder.ins().jump(unwind_blk, &[]);

                    builder.switch_to_block(slow_blk);
                    let idx_i64_slow = builder.ins().sextend(types::I64, idx_i32);
                    let raw_val = encode_raw_word(&mut builder, val, val_ty);
                    let ty_code_val = builder.ins().iconst(
                        types::I32,
                        i64::from(val_ty.to_code()) | (i64::from(inst_ty.bool_args) << 16),
                    );
                    let is_move =
                        (inst.flags() & solix_common::bytecode::instruction::FLAG_MOVE) != 0;
                    let move_val = builder
                        .ins()
                        .iconst(types::I8, i64::from(u8::from(is_move)));
                    builder.ins().call(
                        rt_set_array_slow_ref,
                        &[ctx_ptr, arr, idx_i64_slow, raw_val, ty_code_val, move_val],
                    );
                    emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                    builder.ins().jump(done_blk, &[]);

                    builder.switch_to_block(done_blk);
                    // Slow path can mutate/reallocate heap state, so never cache pre-call `arr_ptr`.
                    opt_state.checked_array_bounds = None;
                }
            }
            OpCode::GetArrayJumpIfFalse | OpCode::GetArrayJumpIfTrue => {
                let hoisted_arr = find_hoisted_array(&active_hoisted_loops, inst.dst());
                let arr = vars.use_val(&mut builder, inst.dst(), RegType::Ref);
                if hoisted_arr.is_none() {
                    opt_state.ensure_non_null(
                        &mut builder,
                        ctx_ptr,
                        inst.dst(),
                        arr,
                        rt_trap_null_ref,
                    );
                }
                let idx_i32 = vars.use_val(&mut builder, inst.src1(), RegType::I32);
                let (arr_ptr, is_fast, hoisted_len) = if let Some(hoisted) = hoisted_arr {
                    (hoisted.arr_ptr, hoisted.is_1b_arr, Some(hoisted.arr_len))
                } else {
                    let heap_base = opt_state.get_heap_base(&mut builder, ctx_ptr, ptr_ty);
                    emit_heap_addr_guard(
                        &mut builder,
                        ctx_ptr,
                        ptr_ty,
                        arr,
                        rt_trap_null_ref,
                        unwind_blk,
                    );
                    let arr_ext = builder.ins().uextend(ptr_ty, arr);
                    let arr_ptr = builder.ins().iadd(heap_base, arr_ext);
                    let tag_byte = builder
                        .ins()
                        .load(types::I8, MemFlagsData::new(), arr_ptr, -1);
                    let tag_shift = builder.ins().ushr_imm_u(tag_byte, 4);
                    let tag_nibble = builder.ins().band_imm_u(tag_shift, 0x0F);
                    let is_arr = emit_is_array_header_tag(&mut builder, tag_nibble);
                    let elem_sz = builder
                        .ins()
                        .load(types::I8, MemFlagsData::new(), arr_ptr, 4);
                    let is_1b = builder.ins().icmp_imm_s(IntCC::Equal, elem_sz, 1);
                    (arr_ptr, builder.ins().band(is_arr, is_1b), None)
                };

                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let oob_blk = builder.create_block();
                let ok_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I32);

                builder.ins().brif(is_fast, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                let arr_len = hoisted_len.unwrap_or_else(|| {
                    builder
                        .ins()
                        .load(types::I32, MemFlagsData::new(), arr_ptr, 0)
                });
                let in_bounds = builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThan, idx_i32, arr_len);
                builder.ins().brif(in_bounds, ok_blk, &[], oob_blk, &[]);

                builder.switch_to_block(oob_blk);
                let idx_i64_oob = builder.ins().sextend(types::I64, idx_i32);
                let len_i64_oob = builder.ins().uextend(types::I64, arr_len);
                builder
                    .ins()
                    .call(rt_trap_oob_ref, &[ctx_ptr, idx_i64_oob, len_i64_oob]);
                builder.ins().jump(unwind_blk, &[]);

                builder.switch_to_block(ok_blk);
                let idx_ext = builder.ins().uextend(ptr_ty, idx_i32);
                let elem_ptr = builder.ins().iadd(arr_ptr, idx_ext);
                let elem_byte = builder
                    .ins()
                    .load(types::I8, MemFlagsData::new(), elem_ptr, 8);
                let elem_i32 = builder.ins().uextend(types::I32, elem_byte);
                builder.ins().jump(merge_blk, &[BlockArg::Value(elem_i32)]);

                builder.switch_to_block(slow_blk);
                let idx_i64_slow = builder.ins().sextend(types::I64, idx_i32);
                let ty_code_val = builder
                    .ins()
                    .iconst(types::I32, i64::from(RegType::I32.to_code()));
                let slow_call = builder.ins().call(
                    rt_get_array_slow_ref,
                    &[ctx_ptr, arr, idx_i64_slow, ty_code_val],
                );
                let slow_raw = builder.inst_results(slow_call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                let slow_i32 = builder.ins().ireduce(types::I32, slow_raw);
                builder.ins().jump(merge_blk, &[BlockArg::Value(slow_i32)]);

                builder.switch_to_block(merge_blk);
                let merged_val = builder.block_params(merge_blk)[0];
                let cc = if opcode == OpCode::GetArrayJumpIfFalse {
                    IntCC::Equal
                } else {
                    IntCC::NotEqual
                };
                let taken = builder.ins().icmp_imm_s(cc, merged_val, 0);
                let target_pc = ((pc as i32) + (inst.src2() as i16 as i32)) as usize;
                let target_blk = resolve_target_blk(pc, target_pc);
                let next_blk = resolve_target_blk(pc, pc + 1);
                emit_cond_branch!(pc, taken, target_pc, target_blk, next_blk);
                block_terminated = true;
            }
            OpCode::IncRef => {
                use crate::memory::MAX_REF_COUNT;

                let addr = vars.extract_optional_ref_addr(&mut builder, inst.dst());
                let is_null = builder
                    .ins()
                    .icmp_imm_s(IntCC::SignedLessThanOrEqual, addr, 0);
                let non_null_blk = builder.create_block();
                let fast_blk = builder.create_block();
                let check_immortal_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let done_blk = builder.create_block();

                builder
                    .ins()
                    .brif(is_null, done_blk, &[], non_null_blk, &[]);

                builder.switch_to_block(non_null_blk);
                let heap_base = opt_state.peek_or_load_heap_base(&mut builder, ctx_ptr, ptr_ty);
                let addr_ext = builder.ins().uextend(ptr_ty, addr);
                let payload_ptr = builder.ins().iadd(heap_base, addr_ext);
                let mt_blk = builder.create_block();
                let single_thread_blk = builder.create_block();
                emit_multithreaded_guard(&mut builder, ctx_ptr, ptr_ty, mt_blk, single_thread_blk);

                builder.switch_to_block(mt_blk);
                let mt_word_ptr = builder.ins().iadd_imm_s(payload_ptr, -4);
                let mt_word =
                    builder
                        .ins()
                        .atomic_load(types::I32, MemFlagsData::trusted(), mt_word_ptr);
                let mt_rc = builder.ins().band_imm_u(mt_word, i64::from(MAX_REF_COUNT));
                let mt_rc_sub1 = builder.ins().iadd_imm_s(mt_rc, -1);
                let mt_can_fast = builder.ins().icmp_imm_s(
                    IntCC::UnsignedLessThan,
                    mt_rc_sub1,
                    i64::from(MAX_REF_COUNT - 2),
                );
                let mt_cas_blk = builder.create_block();
                let mt_check_immortal_blk = builder.create_block();
                builder
                    .ins()
                    .brif(mt_can_fast, mt_cas_blk, &[], mt_check_immortal_blk, &[]);

                builder.switch_to_block(mt_cas_blk);
                let mt_cleared_color = builder
                    .ins()
                    .band_imm_u(mt_word, i64::from(0xF3FF_FFFF_u32));
                let mt_updated = builder.ins().iadd_imm_s(mt_cleared_color, 1);
                let mt_cas_old = builder.ins().atomic_cas(
                    MemFlagsData::trusted(),
                    mt_word_ptr,
                    mt_word,
                    mt_updated,
                );
                let mt_cas_ok = builder.ins().icmp(IntCC::Equal, mt_cas_old, mt_word);
                builder.ins().brif(mt_cas_ok, done_blk, &[], slow_blk, &[]);

                builder.switch_to_block(mt_check_immortal_blk);
                let mt_is_immortal =
                    builder
                        .ins()
                        .icmp_imm_s(IntCC::Equal, mt_rc, i64::from(MAX_REF_COUNT));
                builder
                    .ins()
                    .brif(mt_is_immortal, done_blk, &[], slow_blk, &[]);

                builder.switch_to_block(single_thread_blk);
                let word = builder
                    .ins()
                    .load(types::I32, MemFlagsData::new(), payload_ptr, -4);
                let rc = builder.ins().band_imm_u(word, i64::from(MAX_REF_COUNT));
                let rc_sub1 = builder.ins().iadd_imm_s(rc, -1);
                let can_fast = builder.ins().icmp_imm_s(
                    IntCC::UnsignedLessThan,
                    rc_sub1,
                    i64::from(MAX_REF_COUNT - 2),
                );
                builder
                    .ins()
                    .brif(can_fast, fast_blk, &[], check_immortal_blk, &[]);

                builder.switch_to_block(fast_blk);
                let cleared_color = builder.ins().band_imm_u(word, i64::from(0xF3FF_FFFF_u32));
                let updated = builder.ins().iadd_imm_s(cleared_color, 1);
                builder
                    .ins()
                    .store(MemFlagsData::new(), updated, payload_ptr, -4);
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(check_immortal_blk);
                let is_immortal =
                    builder
                        .ins()
                        .icmp_imm_s(IntCC::Equal, rc, i64::from(MAX_REF_COUNT));
                builder
                    .ins()
                    .brif(is_immortal, done_blk, &[], slow_blk, &[]);

                builder.switch_to_block(slow_blk);
                builder.ins().call(rt_inc_ref, &[ctx_ptr, addr]);
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(done_blk);
            }
            OpCode::DecRef => {
                use crate::memory::MAX_REF_COUNT;
                use crate::vm::jit::JitContext;

                let addr = vars.extract_optional_ref_addr(&mut builder, inst.dst());
                let is_null = builder
                    .ins()
                    .icmp_imm_s(IntCC::SignedLessThanOrEqual, addr, 0);
                let non_null_blk = builder.create_block();
                let check_cc_blk = builder.create_block();
                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let done_blk = builder.create_block();

                builder
                    .ins()
                    .brif(is_null, done_blk, &[], non_null_blk, &[]);

                builder.switch_to_block(non_null_blk);
                let heap_base = opt_state.peek_or_load_heap_base(&mut builder, ctx_ptr, ptr_ty);
                let addr_ext = builder.ins().uextend(ptr_ty, addr);
                let payload_ptr = builder.ins().iadd(heap_base, addr_ext);
                let mt_blk = builder.create_block();
                let single_thread_blk = builder.create_block();
                emit_multithreaded_guard(&mut builder, ctx_ptr, ptr_ty, mt_blk, single_thread_blk);

                builder.switch_to_block(mt_blk);
                let mt_word_ptr = builder.ins().iadd_imm_s(payload_ptr, -4);
                let mt_word =
                    builder
                        .ins()
                        .atomic_load(types::I32, MemFlagsData::trusted(), mt_word_ptr);
                let mt_rc = builder.ins().band_imm_u(mt_word, i64::from(MAX_REF_COUNT));
                let mt_rc_sub2 = builder.ins().iadd_imm_s(mt_rc, -2);
                let mt_can_fast_rc = builder.ins().icmp_imm_s(
                    IntCC::UnsignedLessThan,
                    mt_rc_sub2,
                    i64::from(MAX_REF_COUNT - 2),
                );
                let mt_check_tag_blk = builder.create_block();
                let mt_check_immortal_blk = builder.create_block();
                builder.ins().brif(
                    mt_can_fast_rc,
                    mt_check_tag_blk,
                    &[],
                    mt_check_immortal_blk,
                    &[],
                );

                builder.switch_to_block(mt_check_immortal_blk);
                let mt_is_immortal =
                    builder
                        .ins()
                        .icmp_imm_s(IntCC::Equal, mt_rc, i64::from(MAX_REF_COUNT));
                builder
                    .ins()
                    .brif(mt_is_immortal, done_blk, &[], slow_blk, &[]);

                builder.switch_to_block(mt_check_tag_blk);
                let mt_tag = builder.ins().ushr_imm_u(mt_word, 28);
                let is_acyclic_prim = builder.ins().icmp_imm_s(
                    IntCC::Equal,
                    mt_tag,
                    i64::from(crate::memory::BlockTag::ArrayPrimitive.to_u8()),
                );
                let is_acyclic_pod = builder.ins().icmp_imm_s(
                    IntCC::Equal,
                    mt_tag,
                    i64::from(crate::memory::BlockTag::ObjectPod.to_u8()),
                );
                let is_acyclic_str = builder.ins().icmp_imm_s(
                    IntCC::Equal,
                    mt_tag,
                    i64::from(crate::memory::BlockTag::String.to_u8()),
                );
                let ac1 = builder.ins().bor(is_acyclic_prim, is_acyclic_pod);
                let is_acyclic_tag = builder.ins().bor(ac1, is_acyclic_str);
                let mt_cas_blk = builder.create_block();
                builder
                    .ins()
                    .brif(is_acyclic_tag, mt_cas_blk, &[], slow_blk, &[]);

                builder.switch_to_block(mt_cas_blk);
                let mt_updated = builder.ins().iadd_imm_s(mt_word, -1);
                let mt_cas_old = builder.ins().atomic_cas(
                    MemFlagsData::trusted(),
                    mt_word_ptr,
                    mt_word,
                    mt_updated,
                );
                let mt_cas_ok = builder.ins().icmp(IntCC::Equal, mt_cas_old, mt_word);
                builder.ins().brif(mt_cas_ok, done_blk, &[], slow_blk, &[]);

                builder.switch_to_block(single_thread_blk);
                let word = builder
                    .ins()
                    .load(types::I32, MemFlagsData::new(), payload_ptr, -4);
                let rc = builder.ins().band_imm_u(word, i64::from(MAX_REF_COUNT));
                let rc_sub2 = builder.ins().iadd_imm_s(rc, -2);
                let can_fast_rc = builder.ins().icmp_imm_s(
                    IntCC::UnsignedLessThan,
                    rc_sub2,
                    i64::from(MAX_REF_COUNT - 2),
                );
                builder
                    .ins()
                    .brif(can_fast_rc, check_cc_blk, &[], slow_blk, &[]);

                builder.switch_to_block(check_cc_blk);
                let cc_off = std::mem::offset_of!(JitContext, cycle_collector_enabled) as i32;
                let cc_enabled =
                    builder
                        .ins()
                        .load(types::I8, MemFlagsData::new(), ctx_ptr, cc_off);
                let cc_off_flag = builder.ins().icmp_imm_s(IntCC::Equal, cc_enabled, 0);
                let check_acyclic_blk = builder.create_block();
                builder
                    .ins()
                    .brif(cc_off_flag, fast_blk, &[], check_acyclic_blk, &[]);

                builder.switch_to_block(check_acyclic_blk);
                let st_tag = builder.ins().ushr_imm_u(word, 28);
                let st_is_prim = builder.ins().icmp_imm_s(
                    IntCC::Equal,
                    st_tag,
                    i64::from(crate::memory::BlockTag::ArrayPrimitive.to_u8()),
                );
                let st_is_pod = builder.ins().icmp_imm_s(
                    IntCC::Equal,
                    st_tag,
                    i64::from(crate::memory::BlockTag::ObjectPod.to_u8()),
                );
                let st_is_str = builder.ins().icmp_imm_s(
                    IntCC::Equal,
                    st_tag,
                    i64::from(crate::memory::BlockTag::String.to_u8()),
                );
                let st_ac1 = builder.ins().bor(st_is_prim, st_is_pod);
                let st_is_acyclic = builder.ins().bor(st_ac1, st_is_str);
                builder
                    .ins()
                    .brif(st_is_acyclic, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                let updated = builder.ins().iadd_imm_s(word, -1);
                builder
                    .ins()
                    .store(MemFlagsData::new(), updated, payload_ptr, -4);
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(slow_blk);
                builder.ins().call(rt_dec_ref, &[ctx_ptr, addr]);
                let dec_trap_off =
                    std::mem::offset_of!(crate::vm::jit::JitContext, has_trap) as i32;
                let dec_has_trap =
                    builder
                        .ins()
                        .load(types::I8, MemFlagsData::new(), ctx_ptr, dec_trap_off);
                let dec_trapped = builder.ins().icmp_imm_s(IntCC::NotEqual, dec_has_trap, 0);
                let dec_trap_blk = builder.create_block();
                builder
                    .ins()
                    .brif(dec_trapped, dec_trap_blk, &[], done_blk, &[]);
                builder.switch_to_block(dec_trap_blk);
                vars.clear_ref_if_present(&mut builder, inst.dst());
                builder.ins().jump(unwind_blk, &[]);

                builder.switch_to_block(done_blk);
                if !is_reg_used_after_reachable(
                    &compiled_fn.instructions,
                    &types_info.reachable_inst,
                    pc,
                    inst.dst(),
                ) {
                    vars.clear_ref_if_present(&mut builder, inst.dst());
                }
                opt_state.invalidate_heap();
            }
            OpCode::CallDirect | OpCode::TailCallDirect | OpCode::CallExtern => {
                let resolved_extern_id = if opcode == OpCode::CallExtern {
                    resolve_const_symbol(const_pool, inst.call_target() as usize)
                        .and_then(|sym| context.resolve_function_symbol(sym))
                } else {
                    Some(u32::from(inst.call_target()))
                };
                let arg_base = inst.arg_base() as usize;
                let arg_count = inst.arg_count() as usize;
                let call_dst = inst.call_dst() as usize;

                if let Some(target_id) = resolved_extern_id {
                    if opcode != OpCode::TailCallDirect
                        && let Some(intrinsic) = context.lookup_func_intrinsic(target_id)
                        && try_emit_jit_intrinsic(
                            &mut builder,
                            intrinsic,
                            arg_base,
                            arg_count,
                            call_dst,
                            &vars,
                            inst_ty,
                        )
                    {
                        opt_state.clear_non_null(call_dst as u16);
                    } else if opcode == OpCode::TailCallDirect
                        && engine
                            .slots
                            .get(target_id as usize)
                            .and_then(|slot| slot.clif_id)
                            == Some(self_clif_id)
                        && arg_count == types_info.func_sig.param_types.len()
                        && arg_count <= MAX_JIT_CALL_ARGS
                    {
                        let mut next_params: [Option<(u16, RegType, ClifVal)>; MAX_JIT_CALL_ARGS] =
                            [None; MAX_JIT_CALL_ARGS];
                        let mut all_match = true;
                        for (arg_idx, &param_ty_opt) in
                            types_info.func_sig.param_types.iter().enumerate()
                        {
                            let Some(param_ty) = param_ty_opt else {
                                continue;
                            };
                            let reg_ty = inst_ty.call_args[arg_idx].unwrap_or(RegType::Boxed);
                            if reg_ty != param_ty {
                                all_match = false;
                                break;
                            }
                            let arg_val =
                                vars.use_val(&mut builder, (arg_base + arg_idx) as u16, reg_ty);
                            next_params[arg_idx] = Some((arg_idx as u16, param_ty, arg_val));
                        }
                        if all_match {
                            for (arg_idx, next_param) in next_params.into_iter().enumerate() {
                                if let Some((param_reg, param_ty, next_val)) = next_param {
                                    vars.def(&mut builder, param_reg, param_ty, next_val);
                                    if types_info.func_sig.param_types[arg_idx]
                                        != Some(RegType::Ref)
                                    {
                                        vars.clear_ref_if_present(&mut builder, arg_idx as u16);
                                    }
                                }
                            }
                            if !compiled_fn.reference_registers.is_empty() {
                                let zero_ref = builder.ins().iconst(types::I32, 0);
                                for &ref_reg in &compiled_fn.reference_registers {
                                    if (ref_reg as usize) >= arg_count {
                                        vars.def(&mut builder, ref_reg, RegType::Ref, zero_ref);
                                    }
                                }
                            }
                            if let Some(countdown_var) = tail_poll_countdown_var {
                                let cur_cnt = builder.use_var(countdown_var);
                                let next_cnt = builder.ins().iadd_imm_s(cur_cnt, -1);
                                let poll_now = builder.ins().icmp_imm_s(IntCC::Equal, cur_cnt, 0);
                                let poll_blk = builder.create_block();
                                let skip_blk = builder.create_block();
                                builder.ins().brif(poll_now, poll_blk, &[], skip_blk, &[]);
                                builder.switch_to_block(skip_blk);
                                builder.seal_block(skip_blk);
                                builder.def_var(countdown_var, next_cnt);
                                builder.ins().jump(body_entry_block, &[]);
                                builder.switch_to_block(poll_blk);
                                builder.seal_block(poll_blk);
                                let reset_cnt = builder.ins().iconst(types::I32, 63);
                                builder.def_var(countdown_var, reset_cnt);
                                let backedge_pc: usize = 0;
                                emit_backedge_jump!(pc, backedge_pc, body_entry_block);
                            } else if pc > 0
                                && matches!(
                                    OpCode::from_raw_u8(
                                        compiled_fn.instructions[pc - 1].raw_opcode()
                                    ),
                                    Some(
                                        OpCode::CallDirect
                                            | OpCode::CallCallable
                                            | OpCode::CallExtern
                                            | OpCode::CallSymbol
                                            | OpCode::CallVirtual
                                            | OpCode::CallInterface
                                            | OpCode::CallVirtualDirect
                                            | OpCode::CallNativeDirect
                                    )
                                )
                            {
                                // The immediately preceding call already polled safepoints on
                                // entry, so jump directly without allocating a live countdown.
                                builder.ins().jump(body_entry_block, &[]);
                            } else {
                                let backedge_pc: usize = 0;
                                emit_backedge_jump!(pc, backedge_pc, body_entry_block);
                            }
                            block_terminated = true;
                        } else {
                            emit_slow_call_dispatch(
                                &mut builder,
                                rt_call_slow_ref,
                                ctx_ptr,
                                ptr_ty,
                                None,
                                target_id,
                                None,
                                arg_base,
                                arg_count,
                                call_dst,
                                false,
                                true,
                                &vars,
                                inst_ty,
                                unwind_blk,
                            );
                            block_terminated = true;
                        }
                    } else if let Some(target_slot) = engine.slots.get(target_id as usize)
                        && let Some(target_clif_id) = target_slot.clif_id
                        && (target_clif_id == self_clif_id
                            || target_slot.state == JitCompileState::Compiled
                            || engine.pending_finalization.contains(&(target_id as usize)))
                        && target_slot.sig.as_ref().is_some_and(|target_sig| {
                            is_direct_jit_sig_compatible(
                                target_sig,
                                arg_count,
                                inst_ty,
                                opcode == OpCode::TailCallDirect,
                                is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16),
                            )
                        })
                    {
                        let target_ref = if target_clif_id == self_clif_id {
                            self_func_ref
                        } else {
                            engine
                                .module
                                .declare_func_in_func(target_clif_id, builder.func)
                        };
                        let call = emit_direct_jit_call(
                            &mut builder,
                            target_ref,
                            ctx_ptr,
                            ptr_ty,
                            arg_base,
                            arg_count,
                            &vars,
                            inst_ty,
                        );
                        let ret_raw = builder.inst_results(call)[0];
                        emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                        if opcode == OpCode::TailCallDirect {
                            builder.ins().return_(&[ret_raw]);
                            block_terminated = true;
                        } else if let Some(dst_ty) = inst_ty.dst_ty {
                            let typed = decode_raw_word(&mut builder, ret_raw, dst_ty);
                            vars.def(&mut builder, call_dst as u16, dst_ty, typed);
                        } else {
                            vars.clear_ref_if_present(&mut builder, call_dst as u16);
                        }
                    } else if opcode != OpCode::TailCallDirect
                        && arg_count <= 4
                        && !context
                            .function_meta
                            .get(target_id as usize)
                            .is_some_and(|meta| meta.native_fn.is_some())
                    {
                        let is_dst_used =
                            is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16);
                        let pic_slot_ptr = engine.alloc_pic_slot(target_id);
                        emit_auto_upgrading_direct_call(
                            &mut builder,
                            rt_resolve_jit_direct_fn_ref,
                            rt_call_slow_ref,
                            jit_call_sig_ref,
                            ctx_ptr,
                            ptr_ty,
                            target_id,
                            arg_base,
                            arg_count,
                            call_dst,
                            is_dst_used,
                            pic_slot_ptr,
                            &vars,
                            inst_ty,
                            unwind_blk,
                        );
                    } else {
                        let is_dst_used =
                            is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16);
                        let native_cb = context
                            .function_meta
                            .get(target_id as usize)
                            .and_then(|meta| meta.native_fn);
                        let target_sym = context
                            .all_functions
                            .get(target_id as usize)
                            .map_or("", |func| func.symbol.as_str());
                        let target_binary_id = context
                            .function_meta
                            .get(target_id as usize)
                            .map_or(binary_id as usize, |meta| meta.binary_id);
                        if try_emit_direct_native_call(
                            &mut builder,
                            engine.module.isa().default_call_conv(),
                            context,
                            target_binary_id,
                            target_sym,
                            rt_prepare_cabi_call_ref,
                            ctx_ptr,
                            ptr_ty,
                            arg_base,
                            arg_count,
                            call_dst,
                            opcode == OpCode::TailCallDirect,
                            &vars,
                            inst_ty,
                            unwind_blk,
                        ) {
                            opt_state.invalidate_heap();
                            if opcode == OpCode::TailCallDirect {
                                block_terminated = true;
                            }
                        } else if native_cb.is_some() {
                            return Err(());
                        } else {
                            emit_slow_call_dispatch(
                                &mut builder,
                                rt_call_slow_ref,
                                ctx_ptr,
                                ptr_ty,
                                None,
                                target_id,
                                None,
                                arg_base,
                                arg_count,
                                call_dst,
                                is_dst_used,
                                opcode == OpCode::TailCallDirect,
                                &vars,
                                inst_ty,
                                unwind_blk,
                            );
                            if opcode == OpCode::TailCallDirect {
                                block_terminated = true;
                            }
                        }
                    }
                } else {
                    // Direct host native symbol via CallExtern (not in context.all_functions).
                    let is_dst_used =
                        is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16);
                    emit_slow_call_dispatch(
                        &mut builder,
                        rt_call_symbol_slow_ref,
                        ctx_ptr,
                        ptr_ty,
                        Some(binary_id),
                        u32::from(inst.call_target()),
                        None,
                        arg_base,
                        arg_count,
                        call_dst,
                        is_dst_used,
                        false,
                        &vars,
                        inst_ty,
                        unwind_blk,
                    );
                }
            }
            OpCode::CallNativeDirect => {
                let target_id = inst.call_target() as u32;
                let arg_base = inst.arg_base() as usize;
                let arg_count = inst.arg_count() as usize;
                let call_dst = inst.call_dst() as usize;
                let target_sym = context
                    .all_functions
                    .get(target_id as usize)
                    .map_or("", |func| func.symbol.as_str());
                let target_binary_id = context
                    .function_meta
                    .get(target_id as usize)
                    .map_or(binary_id as usize, |meta| meta.binary_id);
                if try_emit_direct_native_call(
                    &mut builder,
                    engine.module.isa().default_call_conv(),
                    context,
                    target_binary_id,
                    target_sym,
                    rt_prepare_cabi_call_ref,
                    ctx_ptr,
                    ptr_ty,
                    arg_base,
                    arg_count,
                    call_dst,
                    false,
                    &vars,
                    inst_ty,
                    unwind_blk,
                ) {
                    opt_state.invalidate_heap();
                    opt_state.clear_non_null(call_dst as u16);
                } else {
                    return Err(());
                }
            }
            OpCode::CallSymbol => {
                let sym_idx = inst.call_target() as u32;
                let arg_base = inst.arg_base() as usize;
                let arg_count = inst.arg_count() as usize;
                let call_dst = inst.call_dst() as usize;
                let sym_name = match const_pool.and_then(|pool| pool.get(sym_idx as usize)) {
                    Some(solix_common::bytecode::ConstantPoolValue::String(text)) => text.as_str(),
                    _ => "",
                };
                if let Some(intrinsic) = context.lookup_symbol_intrinsic(sym_name)
                    && try_emit_jit_intrinsic(
                        &mut builder,
                        intrinsic,
                        arg_base,
                        arg_count,
                        call_dst,
                        &vars,
                        inst_ty,
                    )
                {
                } else if !try_emit_sync_call_symbol(
                    &mut builder,
                    &mut opt_state,
                    ctx_ptr,
                    ptr_ty,
                    sym_name,
                    binary_id,
                    sym_idx,
                    arg_base,
                    arg_count,
                    call_dst,
                    is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16),
                    &vars,
                    inst_ty,
                    rt_trap_null_ref,
                    rt_inc_ref,
                    rt_dec_ref,
                    rt_acquire_spin_lock_slow,
                    rt_call_symbol_slow_ref,
                ) {
                    let target_binary_id = context
                        .resolve_binary_id_for_hashed_symbol(sym_name)
                        .unwrap_or(binary_id as usize);
                    let native_cb = context.native_registry.resolve_symbol_for_binary(
                        target_binary_id,
                        sym_name,
                        false,
                    );
                    if try_emit_direct_native_call(
                        &mut builder,
                        engine.module.isa().default_call_conv(),
                        context,
                        target_binary_id,
                        sym_name,
                        rt_prepare_cabi_call_ref,
                        ctx_ptr,
                        ptr_ty,
                        arg_base,
                        arg_count,
                        call_dst,
                        false,
                        &vars,
                        inst_ty,
                        unwind_blk,
                    ) {
                        opt_state.invalidate_heap();
                    } else if native_cb.is_some() {
                        return Err(());
                    } else {
                        let is_dst_used =
                            is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16);
                        emit_slow_call_dispatch(
                            &mut builder,
                            rt_call_symbol_slow_ref,
                            ctx_ptr,
                            ptr_ty,
                            Some(binary_id),
                            sym_idx,
                            None,
                            arg_base,
                            arg_count,
                            call_dst,
                            is_dst_used,
                            false,
                            &vars,
                            inst_ty,
                            unwind_blk,
                        );
                    }
                }
            }
            OpCode::CallVirtual | OpCode::CallVirtualDirect => {
                let raw_target = inst.call_target() as u32;
                let arg_base = inst.arg_base() as usize;
                let arg_count = inst.arg_count() as usize;
                let call_dst = inst.call_dst() as usize;
                let is_dst_used = is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16);
                let mono_site = monomorphic_caches
                    .and_then(|sites| sites.get(pc).copied().flatten())
                    .filter(|site| site.expected_vtable_id != u32::MAX);
                if opcode == OpCode::CallVirtualDirect && mono_site.is_none() {
                    if arg_count >= 1 {
                        let recv = vars.use_val(&mut builder, arg_base as u16, RegType::Ref);
                        opt_state.ensure_non_null(
                            &mut builder,
                            ctx_ptr,
                            arg_base as u16,
                            recv,
                            rt_trap_null_ref,
                        );
                        emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                    }
                    if let Some(target_slot) = engine.slots.get(raw_target as usize)
                        && let Some(target_clif_id) = target_slot.clif_id
                        && (target_clif_id == self_clif_id
                            || target_slot.state == JitCompileState::Compiled
                            || engine.pending_finalization.contains(&(raw_target as usize)))
                        && target_slot.sig.as_ref().is_some_and(|target_sig| {
                            is_direct_jit_sig_compatible(
                                target_sig,
                                arg_count,
                                inst_ty,
                                false,
                                is_dst_used,
                            )
                        })
                    {
                        let target_ref = if target_clif_id == self_clif_id {
                            self_func_ref
                        } else {
                            engine
                                .module
                                .declare_func_in_func(target_clif_id, builder.func)
                        };
                        let call = emit_direct_jit_call(
                            &mut builder,
                            target_ref,
                            ctx_ptr,
                            ptr_ty,
                            arg_base,
                            arg_count,
                            &vars,
                            inst_ty,
                        );
                        let ret_raw = builder.inst_results(call)[0];
                        emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                        if let Some(dst_ty) = inst_ty.dst_ty {
                            let typed = decode_raw_word(&mut builder, ret_raw, dst_ty);
                            vars.def(&mut builder, call_dst as u16, dst_ty, typed);
                        } else {
                            vars.clear_ref_if_present(&mut builder, call_dst as u16);
                        }
                    } else {
                        emit_slow_call_dispatch(
                            &mut builder,
                            rt_call_slow_ref,
                            ctx_ptr,
                            ptr_ty,
                            None,
                            raw_target,
                            None,
                            arg_base,
                            arg_count,
                            call_dst,
                            is_dst_used,
                            false,
                            &vars,
                            inst_ty,
                            unwind_blk,
                        );
                    }
                    opt_state.invalidate_heap();
                    opt_state.clear_non_null(call_dst as u16);
                } else {
                    let effective_target =
                        mono_site.map_or(raw_target, |site| u32::from(site.original_slot) | 0x8000);
                    let mono_clif = mono_site.and_then(|site| {
                        let target_idx = site.target_func_id as usize;
                        let slot = engine.slots.get(target_idx)?;
                        let clif_id = slot.clif_id?;
                        if clif_id != self_clif_id
                            && slot.state != JitCompileState::Compiled
                            && !engine.pending_finalization.contains(&target_idx)
                        {
                            return None;
                        }
                        let target_sig = slot.sig.as_ref()?;
                        if !is_direct_jit_sig_compatible(
                            target_sig,
                            arg_count,
                            inst_ty,
                            false,
                            is_dst_used,
                        ) {
                            return None;
                        }
                        Some((site.expected_vtable_id, clif_id))
                    });
                    let mono_target_ref = mono_clif.map(|(expected_vt, target_clif_id)| {
                        let func_ref = if target_clif_id == self_clif_id {
                            self_func_ref
                        } else {
                            engine
                                .module
                                .declare_func_in_func(target_clif_id, builder.func)
                        };
                        (expected_vt, func_ref)
                    });
                    let pic_slot_ptr = if mono_target_ref.is_none() {
                        Some(engine.alloc_pic_slot(u32::MAX))
                    } else {
                        None
                    };
                    emit_virtual_or_interface_call(
                        &mut builder,
                        rt_resolve_jit_virtual_fn_ref,
                        rt_call_virtual_slow_ref,
                        jit_call_sig_ref,
                        rt_trap_null_ref,
                        ctx_ptr,
                        ptr_ty,
                        effective_target,
                        arg_base,
                        arg_count,
                        call_dst,
                        is_dst_used,
                        mono_target_ref,
                        pic_slot_ptr,
                        &vars,
                        inst_ty,
                        &mut opt_state,
                    );
                }
            }
            OpCode::CallInterface => {
                let target = inst.call_target() as u32;
                let arg_base = inst.arg_base() as usize;
                let arg_count = inst.arg_count() as usize;
                let call_dst = inst.call_dst() as usize;
                let is_dst_used = is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16);
                let pic_slot_ptr = Some(engine.alloc_pic_slot(u32::MAX));
                emit_virtual_or_interface_call(
                    &mut builder,
                    rt_resolve_jit_interface_fn_ref,
                    rt_call_interface_slow_ref,
                    jit_call_sig_ref,
                    rt_trap_null_ref,
                    ctx_ptr,
                    ptr_ty,
                    target,
                    arg_base,
                    arg_count,
                    call_dst,
                    is_dst_used,
                    None,
                    pic_slot_ptr,
                    &vars,
                    inst_ty,
                    &mut opt_state,
                );
            }
            OpCode::GetStatic | OpCode::GetStaticDirect | OpCode::GetStaticGlobal => {
                let direct_slot = match opcode {
                    OpCode::GetStatic => Some(compiled_fn.static_base_offset + inst.imm32()),
                    OpCode::GetStaticDirect => Some(inst.imm32()),
                    OpCode::GetStaticGlobal => {
                        resolve_const_symbol(const_pool, inst.imm32() as usize)
                            .and_then(|sym| context.resolve_static_slot(sym))
                    }
                    _ => unreachable!(),
                };
                let reg_ty_code = inst_ty.dst_ty.map_or(4, RegType::to_code);
                let ty_val = builder.ins().iconst(types::I32, i64::from(reg_ty_code));
                let call = if let Some(slot_id) = direct_slot {
                    let slot = builder.ins().iconst(types::I32, i64::from(slot_id));
                    builder
                        .ins()
                        .call(rt_get_static_slot_ref, &[ctx_ptr, slot, ty_val])
                } else {
                    let bin_val = builder.ins().iconst(types::I32, i64::from(binary_id));
                    let pool_idx = builder.ins().iconst(types::I32, i64::from(inst.imm32()));
                    builder.ins().call(
                        rt_get_static_global_ref,
                        &[ctx_ptr, bin_val, pool_idx, ty_val],
                    )
                };
                let raw = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                if let Some(dst_ty) = inst_ty.dst_ty {
                    let typed = decode_raw_word(&mut builder, raw, dst_ty);
                    vars.def(&mut builder, inst.dst(), dst_ty, typed);
                } else {
                    vars.clear_ref_if_present(&mut builder, inst.dst());
                }
                opt_state.clear_non_null(inst.dst());
            }
            OpCode::SetStatic | OpCode::SetStaticDirect | OpCode::SetStaticGlobal => {
                let direct_slot = match opcode {
                    OpCode::SetStatic => Some(compiled_fn.static_base_offset + inst.imm32()),
                    OpCode::SetStaticDirect => Some(inst.imm32()),
                    OpCode::SetStaticGlobal => {
                        resolve_const_symbol(const_pool, inst.imm32() as usize)
                            .and_then(|sym| context.resolve_static_slot(sym))
                    }
                    _ => unreachable!(),
                };
                let src_ty = inst_ty.src_ty.unwrap_or(RegType::Boxed);
                let src_val = vars.use_val(&mut builder, inst.dst(), src_ty);
                let raw_val = encode_raw_word(&mut builder, src_val, src_ty);
                let ty_val = builder
                    .ins()
                    .iconst(types::I32, i64::from(src_ty.to_code()));
                let is_bool_val = builder
                    .ins()
                    .iconst(types::I8, i64::from(u8::from(inst_ty.bool_args != 0)));
                if let Some(slot_id) = direct_slot {
                    let slot = builder.ins().iconst(types::I32, i64::from(slot_id));
                    builder.ins().call(
                        rt_set_static_slot_ref,
                        &[ctx_ptr, slot, raw_val, ty_val, is_bool_val],
                    );
                } else {
                    let bin_val = builder.ins().iconst(types::I32, i64::from(binary_id));
                    let pool_idx = builder.ins().iconst(types::I32, i64::from(inst.imm32()));
                    builder.ins().call(
                        rt_set_static_global_ref,
                        &[ctx_ptr, bin_val, pool_idx, raw_val, ty_val, is_bool_val],
                    );
                }
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                opt_state.invalidate_heap();
            }
            OpCode::PackClosure => {
                let target_lambda_id = inst.call_target() as u32;
                let cap_base = inst.arg_base() as usize;
                let cap_count = inst.arg_count() as usize;
                let call_dst = inst.call_dst() as usize;
                if cap_count == 0 {
                    let fn_ref_bits = crate::vm::jit::JIT_FNPTR_BIT | target_lambda_id;
                    let fn_ref_val = builder.ins().iconst(types::I32, i64::from(fn_ref_bits));
                    vars.def(&mut builder, call_dst as u16, RegType::Ref, fn_ref_val);
                    opt_state.set_non_null(call_dst as u16, true);
                    continue;
                }
                let slot_bytes = (cap_count.max(1) * 8) as u32;
                let caps_slot =
                    builder.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
                        cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
                        slot_bytes,
                        3,
                    ));
                let mut cap_types_mask: u64 = 0;
                for (cap_idx, cap_ty_opt) in
                    inst_ty.call_args.iter().enumerate().take(cap_count.min(16))
                {
                    let reg_ty = cap_ty_opt.unwrap_or(RegType::Boxed);
                    let reg_val = vars.use_val(&mut builder, (cap_base + cap_idx) as u16, reg_ty);
                    cap_types_mask |= u64::from(reg_ty.to_code()) << (cap_idx * 3);
                    let raw_val = encode_raw_word(&mut builder, reg_val, reg_ty);
                    builder
                        .ins()
                        .stack_store(types::I64, raw_val, caps_slot, (cap_idx * 8) as i32);
                }
                let caps_addr = builder.ins().stack_addr(ptr_ty, caps_slot, 0);
                let lambda_val = builder
                    .ins()
                    .iconst(types::I32, i64::from(target_lambda_id));
                let cnt_val = builder.ins().iconst(types::I32, cap_count.min(16) as i64);
                // Encode each capture's RegType in bits 0..47 (3 bits/capture) and its
                // is_bool flag in bits 48..63 so rt_pack_closure boxes bools as Value::Bool.
                cap_types_mask |= u64::from(inst_ty.bool_args) << 48;
                let mask_val = builder.ins().iconst(types::I64, cap_types_mask as i64);
                let call = builder.ins().call(
                    rt_pack_closure_ref,
                    &[ctx_ptr, lambda_val, caps_addr, cnt_val, mask_val],
                );
                let closure_addr = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                vars.def(&mut builder, call_dst as u16, RegType::Ref, closure_addr);
                opt_state.invalidate_heap();
                opt_state.clear_non_null(call_dst as u16);
            }
            OpCode::CallCallable => {
                let r_callee = inst.call_target();
                let arg_base = inst.arg_base() as usize;
                let arg_count = inst.arg_count() as usize;
                let call_dst = inst.call_dst() as usize;
                let is_dst_used = is_reg_used_after(&compiled_fn.instructions, pc, call_dst as u16);
                let callee_val = vars.use_val(&mut builder, r_callee, RegType::Ref);
                opt_state.ensure_non_null(
                    &mut builder,
                    ctx_ptr,
                    r_callee,
                    callee_val,
                    rt_trap_null_ref,
                );
                emit_slow_call_dispatch(
                    &mut builder,
                    rt_call_callable_slow_ref,
                    ctx_ptr,
                    ptr_ty,
                    None,
                    0,
                    Some(callee_val),
                    arg_base,
                    arg_count,
                    call_dst,
                    is_dst_used,
                    false,
                    &vars,
                    inst_ty,
                    unwind_blk,
                );
                opt_state.invalidate_heap();
                opt_state.clear_non_null(call_dst as u16);
            }
            OpCode::Throw => {
                let exc_ty = inst_ty.src_ty.unwrap_or(RegType::Ref);
                let exc_val = vars.use_val(&mut builder, inst.dst(), exc_ty);
                let exc_raw = encode_raw_word(&mut builder, exc_val, exc_ty);
                let ty_code = builder
                    .ins()
                    .iconst(types::I32, i64::from(exc_ty.to_code()));
                let is_borrowed = (inst.dst() < compiled_fn.param_count)
                    && !compiled_fn.reference_registers.contains(&inst.dst());
                let borrowed_val = builder
                    .ins()
                    .iconst(types::I8, i64::from(u8::from(is_borrowed)));
                builder
                    .ins()
                    .call(rt_throw_ref, &[ctx_ptr, exc_raw, ty_code, borrowed_val]);
                if !is_borrowed && matches!(exc_ty, RegType::Ref | RegType::Boxed) {
                    vars.clear_ref_if_present(&mut builder, inst.dst());
                }
                builder.ins().jump(unwind_blk, &[]);
                block_terminated = true;
            }
            OpCode::Return => {
                let zero_ret = builder.ins().iconst(types::I64, 0);
                builder.ins().return_(&[zero_ret]);
                block_terminated = true;
            }
            OpCode::AllocTuple => {
                use crate::memory::{BlockHeader, BlockTag};
                use crate::vm::jit::JitContext;

                let tuple_count = usize::from(inst.src1());
                let payload_size = 8 + tuple_count * 16;
                let aligned_payload = ((payload_size + 7) & !7).max(8);
                let required_block = 8 + aligned_payload;
                let header_u64 = u64::from_le_bytes(
                    BlockHeader::new(payload_size as u32, BlockTag::Tuple, 1).to_bytes(),
                );

                let cursor_off = std::mem::offset_of!(JitContext, bump_cursor) as i32;
                let limit_off = std::mem::offset_of!(JitContext, bump_limit) as i32;
                let static_off = std::mem::offset_of!(JitContext, static_size) as i32;
                let heap_off = std::mem::offset_of!(JitContext, heap_ptr) as i32;
                let count_off = std::mem::offset_of!(JitContext, jit_alloc_count) as i32;
                let bytes_off = std::mem::offset_of!(JitContext, jit_alloc_bytes) as i32;

                let bump_check_blk = builder.create_block();
                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let merge_blk = builder.create_block();
                builder.append_block_param(merge_blk, types::I32);

                if required_block <= 256 {
                    let class_index = (required_block / 8) - 1;
                    let ql_ptr_off = std::mem::offset_of!(JitContext, quick_lists_ptr) as i32;
                    let ql_cnt_off = std::mem::offset_of!(JitContext, quick_list_counts_ptr) as i32;
                    let ql_ptr =
                        builder
                            .ins()
                            .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, ql_ptr_off);
                    let ql_slot_off = (class_index * 4) as i32;
                    let cached_payload = builder.ins().load(
                        types::I32,
                        MemFlagsData::trusted(),
                        ql_ptr,
                        ql_slot_off,
                    );
                    let has_cached = builder.ins().icmp_imm_s(IntCC::NotEqual, cached_payload, 0);
                    let quick_blk = builder.create_block();
                    builder
                        .ins()
                        .brif(has_cached, quick_blk, &[], bump_check_blk, &[]);

                    builder.switch_to_block(quick_blk);
                    builder.seal_block(quick_blk);
                    let heap_base =
                        builder
                            .ins()
                            .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, heap_off);
                    let cached_ext = builder.ins().uextend(types::I64, cached_payload);
                    let payload_ptr = builder.ins().iadd(heap_base, cached_ext);
                    let next_cached =
                        builder
                            .ins()
                            .load(types::I32, MemFlagsData::new(), payload_ptr, 0);
                    builder
                        .ins()
                        .store(MemFlagsData::trusted(), next_cached, ql_ptr, ql_slot_off);
                    let ql_cnt_ptr =
                        builder
                            .ins()
                            .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, ql_cnt_off);
                    let ql_cnt_slot_off = (class_index * 2) as i32;
                    let cur_qcnt = builder.ins().load(
                        types::I16,
                        MemFlagsData::trusted(),
                        ql_cnt_ptr,
                        ql_cnt_slot_off,
                    );
                    let new_qcnt = builder.ins().iadd_imm_s(cur_qcnt, -1);
                    builder.ins().store(
                        MemFlagsData::trusted(),
                        new_qcnt,
                        ql_cnt_ptr,
                        ql_cnt_slot_off,
                    );
                    let cur_cnt =
                        builder
                            .ins()
                            .load(types::I64, MemFlagsData::new(), ctx_ptr, count_off);
                    let new_cnt = builder.ins().iadd_imm_s(cur_cnt, 1);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), new_cnt, ctx_ptr, count_off);
                    let cur_bytes =
                        builder
                            .ins()
                            .load(types::I64, MemFlagsData::new(), ctx_ptr, bytes_off);
                    let new_bytes = builder.ins().iadd_imm_s(cur_bytes, required_block as i64);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), new_bytes, ctx_ptr, bytes_off);
                    let qblock_ptr = builder.ins().iadd_imm_s(payload_ptr, -8);
                    let qhdr_const = builder.ins().iconst(types::I64, header_u64 as i64);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), qhdr_const, qblock_ptr, 0);
                    let qmeta_word = (u64::from(tuple_count as u32)) | (16u64 << 32);
                    let qmeta_const = builder.ins().iconst(types::I64, qmeta_word as i64);
                    builder
                        .ins()
                        .store(MemFlagsData::new(), qmeta_const, qblock_ptr, 8);
                    let qzero_val = builder.ins().iconst(types::I64, 0);
                    let mut qzero_off = 16i32;
                    while qzero_off < (8 + aligned_payload) as i32 {
                        builder
                            .ins()
                            .store(MemFlagsData::new(), qzero_val, qblock_ptr, qzero_off);
                        qzero_off += 8;
                    }
                    emit_clear_freed_bit_always(&mut builder, ctx_ptr, ptr_ty, cached_payload);
                    builder
                        .ins()
                        .jump(merge_blk, &[BlockArg::Value(cached_payload)]);
                } else {
                    builder.ins().jump(bump_check_blk, &[]);
                }

                builder.switch_to_block(bump_check_blk);
                builder.seal_block(bump_check_blk);
                let cursor =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, cursor_off);
                let limit = builder
                    .ins()
                    .load(types::I64, MemFlagsData::new(), ctx_ptr, limit_off);
                let new_cursor = builder.ins().iadd_imm_s(cursor, required_block as i64);
                let fits = builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThanOrEqual, new_cursor, limit);
                builder.ins().brif(fits, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_cursor, ctx_ptr, cursor_off);
                let cur_cnt =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, count_off);
                let new_cnt = builder.ins().iadd_imm_s(cur_cnt, 1);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_cnt, ctx_ptr, count_off);
                let cur_bytes =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, bytes_off);
                let new_bytes = builder.ins().iadd_imm_s(cur_bytes, required_block as i64);
                builder
                    .ins()
                    .store(MemFlagsData::new(), new_bytes, ctx_ptr, bytes_off);

                let static_sz =
                    builder
                        .ins()
                        .load(types::I64, MemFlagsData::new(), ctx_ptr, static_off);
                let block_abs = builder.ins().iadd(static_sz, cursor);
                let heap_base = builder
                    .ins()
                    .load(ptr_ty, MemFlagsData::new(), ctx_ptr, heap_off);
                let block_ptr = builder.ins().iadd(heap_base, block_abs);

                let header_const = builder.ins().iconst(types::I64, header_u64 as i64);
                builder
                    .ins()
                    .store(MemFlagsData::new(), header_const, block_ptr, 0);
                let meta_word = (u64::from(tuple_count as u32)) | (16u64 << 32);
                let meta_const = builder.ins().iconst(types::I64, meta_word as i64);
                builder
                    .ins()
                    .store(MemFlagsData::new(), meta_const, block_ptr, 8);
                let zero_val = builder.ins().iconst(types::I64, 0);
                let mut zero_off = 16i32;
                while zero_off < (8 + aligned_payload) as i32 {
                    builder
                        .ins()
                        .store(MemFlagsData::new(), zero_val, block_ptr, zero_off);
                    zero_off += 8;
                }
                let payload_abs = builder.ins().iadd_imm_s(block_abs, 8);
                let payload_i32 = builder.ins().ireduce(types::I32, payload_abs);
                emit_clear_freed_bit(&mut builder, ctx_ptr, ptr_ty, payload_i32);
                builder
                    .ins()
                    .jump(merge_blk, &[BlockArg::Value(payload_i32)]);

                builder.switch_to_block(slow_blk);
                let cnt_val = builder.ins().iconst(types::I32, tuple_count as i64);
                let call = builder.ins().call(rt_alloc_tuple_ref, &[ctx_ptr, cnt_val]);
                let slow_addr = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                builder.ins().jump(merge_blk, &[BlockArg::Value(slow_addr)]);

                builder.switch_to_block(merge_blk);
                let tuple_addr = builder.block_params(merge_blk)[0];
                vars.def(&mut builder, inst.dst(), RegType::Ref, tuple_addr);
                opt_state.invalidate_heap();
                opt_state.set_non_null(inst.dst(), true);
            }
            OpCode::GetTuple => {
                let tuple_addr = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                let dst_ty = inst_ty.dst_ty.unwrap_or(RegType::Boxed);
                let idx_val = builder.ins().iconst(types::I32, i64::from(inst.src2()));
                let ty_code_val = builder
                    .ins()
                    .iconst(types::I32, i64::from(dst_ty.to_code()));
                let call = builder.ins().call(
                    rt_get_tuple_ref,
                    &[ctx_ptr, tuple_addr, idx_val, ty_code_val],
                );
                let ret_raw = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                let typed = decode_raw_word(&mut builder, ret_raw, dst_ty);
                vars.def(&mut builder, inst.dst(), dst_ty, typed);
                opt_state.clear_non_null(inst.dst());
            }
            OpCode::TupleInstanceof => {
                let tuple_addr = vars.use_val(&mut builder, inst.src1(), RegType::Ref);
                let idx_val = vars.use_val(&mut builder, inst.src2(), RegType::I32);
                let flags_val = builder.ins().iconst(types::I8, i64::from(inst.flags()));
                let call = builder.ins().call(
                    rt_tuple_instanceof_ref,
                    &[ctx_ptr, tuple_addr, idx_val, flags_val],
                );
                let res_i8 = builder.inst_results(call)[0];
                emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                let res_i32 = builder.ins().uextend(types::I32, res_i8);
                vars.def_bool(&mut builder, inst.dst(), res_i32);
            }
            OpCode::Instanceof => {
                use crate::memory::BlockTag;

                let src_ty = inst_ty.src_ty.unwrap_or(RegType::Ref);
                let src_val = vars.use_val(&mut builder, inst.src1(), src_ty);
                let (flags_u8, target_vt) = if inst.flags() == 14 {
                    let sym_str = match const_pool.and_then(|pool| pool.get(inst.src2() as usize)) {
                        Some(solix_common::bytecode::ConstantPoolValue::String(sym)) => {
                            sym.as_str()
                        }
                        _ => return Err(()),
                    };
                    if let Some((resolved_vt, _)) =
                        context.resolve_vtable_info_for_binary(binary_id as usize, sym_str)
                    {
                        (0u8, resolved_vt)
                    } else {
                        let zero_i32 = builder.ins().iconst(types::I32, 0);
                        vars.def_bool(&mut builder, inst.dst(), zero_i32);
                        continue;
                    }
                } else {
                    (inst.flags(), u32::from(inst.src2()))
                };

                if src_ty == RegType::Ref {
                    let non_null_blk = builder.create_block();
                    let null_blk = builder.create_block();
                    let merge_blk = builder.create_block();
                    builder.append_block_param(merge_blk, types::I32);

                    let is_null = builder.ins().icmp_imm_s(IntCC::Equal, src_val, 0);
                    builder
                        .ins()
                        .brif(is_null, null_blk, &[], non_null_blk, &[]);

                    builder.switch_to_block(null_blk);
                    let zero_i32 = builder.ins().iconst(types::I32, 0);
                    builder.ins().jump(merge_blk, &[BlockArg::Value(zero_i32)]);

                    builder.switch_to_block(non_null_blk);
                    let heap_base = opt_state.peek_or_load_heap_base(&mut builder, ctx_ptr, ptr_ty);
                    let addr_ext = builder.ins().uextend(ptr_ty, src_val);
                    let obj_ptr = builder.ins().iadd(heap_base, addr_ext);
                    let tag_word = builder
                        .ins()
                        .load(types::I32, MemFlagsData::new(), obj_ptr, -4);
                    let tag_shifted = builder.ins().ushr_imm_u(tag_word, 28);
                    let tag_byte = builder.ins().band_imm_u(tag_shifted, 0x0F);

                    if flags_u8 == 13 {
                        let is_str = builder.ins().icmp_imm_s(
                            IntCC::Equal,
                            tag_byte,
                            i64::from(BlockTag::String.to_u8()),
                        );
                        let res_i32 = builder.ins().uextend(types::I32, is_str);
                        builder.ins().jump(merge_blk, &[BlockArg::Value(res_i32)]);
                    } else {
                        let is_obj = builder.ins().icmp_imm_s(
                            IntCC::Equal,
                            tag_byte,
                            i64::from(BlockTag::Object.to_u8()),
                        );
                        let is_pod = builder.ins().icmp_imm_s(
                            IntCC::Equal,
                            tag_byte,
                            i64::from(BlockTag::ObjectPod.to_u8()),
                        );
                        let is_any_obj = builder.ins().bor(is_obj, is_pod);
                        let check_vt_blk = builder.create_block();
                        builder
                            .ins()
                            .brif(is_any_obj, check_vt_blk, &[], null_blk, &[]);

                        builder.switch_to_block(check_vt_blk);
                        let obj_vt =
                            builder
                                .ins()
                                .load(types::I32, MemFlagsData::new(), obj_ptr, 0);
                        let exact_match =
                            builder
                                .ins()
                                .icmp_imm_s(IntCC::Equal, obj_vt, i64::from(target_vt));
                        let hit_blk = builder.create_block();
                        let slow_blk = builder.create_block();
                        builder.ins().brif(exact_match, hit_blk, &[], slow_blk, &[]);

                        builder.switch_to_block(hit_blk);
                        let one_i32 = builder.ins().iconst(types::I32, 1);
                        builder.ins().jump(merge_blk, &[BlockArg::Value(one_i32)]);

                        builder.switch_to_block(slow_blk);
                        let raw_val = encode_raw_word(&mut builder, src_val, src_ty);
                        let ty_code_val = builder
                            .ins()
                            .iconst(types::I32, i64::from(src_ty.to_code()));
                        let flags_val = builder.ins().iconst(types::I8, i64::from(flags_u8));
                        let vt_val = builder.ins().iconst(types::I32, i64::from(target_vt));
                        let call = builder.ins().call(
                            rt_instanceof_ref,
                            &[ctx_ptr, raw_val, ty_code_val, flags_val, vt_val],
                        );
                        let res_i8 = builder.inst_results(call)[0];
                        emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                        let slow_i32 = builder.ins().uextend(types::I32, res_i8);
                        builder.ins().jump(merge_blk, &[BlockArg::Value(slow_i32)]);
                    }

                    builder.switch_to_block(merge_blk);
                    let res_i32 = builder.block_params(merge_blk)[0];
                    vars.def_bool(&mut builder, inst.dst(), res_i32);
                } else {
                    let raw_val = encode_raw_word(&mut builder, src_val, src_ty);
                    let ty_code_val = builder
                        .ins()
                        .iconst(types::I32, i64::from(src_ty.to_code()));
                    let flags_val = builder.ins().iconst(types::I8, i64::from(flags_u8));
                    let vt_val = builder.ins().iconst(types::I32, i64::from(target_vt));
                    let call = builder.ins().call(
                        rt_instanceof_ref,
                        &[ctx_ptr, raw_val, ty_code_val, flags_val, vt_val],
                    );
                    let res_i8 = builder.inst_results(call)[0];
                    emit_trap_return_check(&mut builder, ctx_ptr, unwind_blk);
                    let res_i32 = builder.ins().uextend(types::I32, res_i8);
                    vars.def_bool(&mut builder, inst.dst(), res_i32);
                }
            }
            OpCode::UnpackCaptures => {
                let cap_base = inst.arg_base() as usize;
                let cap_count = inst.arg_count() as usize;
                if cap_count > 0 {
                    let slot_bytes = (cap_count * 8) as u32;
                    let out_slot =
                        builder.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
                            cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
                            slot_bytes,
                            3,
                        ));
                    let mut cap_types_mask: u64 = 0;
                    for (cap_idx, cap_ty_opt) in
                        inst_ty.call_args.iter().enumerate().take(cap_count.min(21))
                    {
                        let cap_ty = cap_ty_opt.unwrap_or(RegType::Boxed);
                        cap_types_mask |= u64::from(cap_ty.to_code()) << (cap_idx * 3);
                    }
                    let out_addr = builder.ins().stack_addr(ptr_ty, out_slot, 0);
                    let cnt_val = builder.ins().iconst(types::I32, cap_count as i64);
                    let mask_val = builder.ins().iconst(types::I64, cap_types_mask as i64);
                    let call = builder.ins().call(
                        rt_unpack_captures_ref,
                        &[ctx_ptr, out_addr, cnt_val, mask_val],
                    );
                    let trapped = builder.inst_results(call)[0];
                    let is_trap = builder.ins().icmp_imm_s(IntCC::NotEqual, trapped, 0);
                    let trap_blk = builder.create_block();
                    let ok_blk = builder.create_block();
                    builder.ins().brif(is_trap, trap_blk, &[], ok_blk, &[]);
                    builder.switch_to_block(trap_blk);
                    builder.ins().jump(unwind_blk, &[]);
                    builder.switch_to_block(ok_blk);
                    for (cap_idx, cap_ty_opt) in
                        inst_ty.call_args.iter().enumerate().take(cap_count)
                    {
                        let cap_ty = cap_ty_opt.unwrap_or(RegType::Boxed);
                        let raw_val = builder.ins().stack_load(
                            ptr_ty,
                            types::I64,
                            out_slot,
                            (cap_idx * 8) as i32,
                        );
                        let typed = decode_raw_word(&mut builder, raw_val, cap_ty);
                        vars.def(&mut builder, (cap_base + cap_idx) as u16, cap_ty, typed);
                        opt_state.clear_non_null((cap_base + cap_idx) as u16);
                    }
                }
            }
            OpCode::Exit => {
                let code = vars.use_val(&mut builder, inst.dst(), RegType::I32);
                builder.ins().call(rt_exit_ref, &[ctx_ptr, code]);
                let zero_ret = builder.ins().iconst(types::I64, 0);
                builder.ins().return_(&[zero_ret]);
                block_terminated = true;
            }
            OpCode::ReturnValue => {
                let reg_ty = inst_ty.src_ty.unwrap_or(RegType::Boxed);
                let reg_val = vars.use_val(&mut builder, inst.dst(), reg_ty);
                let is_bool_ret = reg_ty == RegType::I32 && (inst_ty.bool_args & 1) != 0;
                let ret_raw = if types_info.func_sig.return_type == Some(RegType::Boxed)
                    && reg_ty != RegType::Boxed
                {
                    emit_box_value(&mut builder, reg_val, reg_ty, is_bool_ret, vars.rt_box_i64)
                } else {
                    encode_raw_word(&mut builder, reg_val, reg_ty)
                };
                builder.ins().return_(&[ret_raw]);
                block_terminated = true;
            }
            #[allow(unreachable_patterns)]
            _ => return Err(()),
        }

        match opcode {
            OpCode::CallDirect
            | OpCode::TailCallDirect
            | OpCode::CallNativeDirect
            | OpCode::CallSymbol
            | OpCode::CallExtern => {
                opt_state.invalidate_heap();
                opt_state.clear_non_null(inst.call_dst());
            }
            OpCode::LoadNull | OpCode::LoadConst => {
                opt_state.clear_non_null(inst.dst());
            }
            _ => {}
        }
    }

    if !block_terminated {
        let zero_ret = builder.ins().iconst(types::I64, 0);
        builder.ins().return_(&[zero_ret]);
    }

    builder.switch_to_block(unwind_blk);
    if let Some(pc_var) = active_pc_var {
        let out_exc_slot =
            builder.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
                cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
                8,
                3,
            ));
        let out_exc_addr = builder.ins().stack_addr(ptr_ty, out_exc_slot, 0);
        let func_id_val = builder.ins().iconst(types::I32, i64::from(func_id));
        let cur_pc_val = builder.use_var(pc_var);
        let match_call = builder.ins().call(
            rt_match_exc_ref,
            &[ctx_ptr, func_id_val, cur_pc_val, out_exc_addr],
        );
        let handler_idx = builder.inst_results(match_call)[0];
        let is_matched = builder
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThanOrEqual, handler_idx, 0);
        let matched_blk = builder.create_block();
        let uncaught_blk = builder.create_block();
        builder
            .ins()
            .brif(is_matched, matched_blk, &[], uncaught_blk, &[]);

        builder.switch_to_block(matched_blk);
        let caught_exc_addr = builder
            .ins()
            .stack_load(ptr_ty, types::I32, out_exc_slot, 0);
        for (idx, handler) in compiled_fn.exception_handlers.iter().enumerate() {
            let h_pc = handler.handler_pc as usize;
            let Some(&target_blk) = blocks_by_pc.get(&h_pc) else {
                continue;
            };
            let is_this = builder
                .ins()
                .icmp_imm_s(IntCC::Equal, handler_idx, idx as i64);
            let catch_blk = builder.create_block();
            let next_chk_blk = builder.create_block();
            builder
                .ins()
                .brif(is_this, catch_blk, &[], next_chk_blk, &[]);
            builder.switch_to_block(catch_blk);
            for &try_reg in &handler.try_ref_regs {
                if try_reg != handler.catch_reg {
                    emit_release_local_ref_reg(&mut builder, ctx_ptr, rt_dec_ref, &vars, try_reg);
                    vars.clear_ref_if_present(&mut builder, try_reg);
                }
            }
            if compiled_fn.reference_registers.contains(&handler.catch_reg)
                || vars.is_boxed(handler.catch_reg)
            {
                emit_release_local_ref_reg(
                    &mut builder,
                    ctx_ptr,
                    rt_dec_ref,
                    &vars,
                    handler.catch_reg,
                );
                vars.clear_ref_if_present(&mut builder, handler.catch_reg);
            }
            vars.def(
                &mut builder,
                handler.catch_reg,
                RegType::Ref,
                caught_exc_addr,
            );
            builder.ins().jump(target_blk, &[]);
            builder.switch_to_block(next_chk_blk);
        }
        builder.ins().jump(uncaught_blk, &[]);
        builder.switch_to_block(uncaught_blk);
    }
    for &reg in &compiled_fn.reference_registers {
        if reg < compiled_fn.param_count
            && !is_param_reg_overwritten(&compiled_fn.instructions, reg)
        {
            continue;
        }
        emit_release_local_ref_reg(&mut builder, ctx_ptr, rt_dec_ref, &vars, reg);
    }
    let unwind_zero_ret = builder.ins().iconst(types::I64, 0);
    builder.ins().return_(&[unwind_zero_ret]);

    builder.seal_all_blocks();
    builder.finalize(target_config);
    Ok(())
}

fn emit_release_local_ref_reg(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    rt_dec_ref: cranelift_codegen::ir::FuncRef,
    vars: &VarTable,
    reg: u16,
) {
    if let Some(boxed_var) = vars.get_opt(reg, RegType::Boxed) {
        let boxed = builder.use_var(boxed_var);
        let tag = builder
            .ins()
            .band_imm_u(boxed, crate::Value::TAG_MASK as i64);
        let is_ref = builder
            .ins()
            .icmp_imm_s(IntCC::Equal, tag, crate::Value::TAG_REF as i64);
        let addr = builder.ins().ireduce(types::I32, boxed);
        let is_pos = builder.ins().icmp_imm_s(IntCC::SignedGreaterThan, addr, 0);
        let should_dec = builder.ins().band(is_ref, is_pos);
        let dec_blk = builder.create_block();
        let next_reg_blk = builder.create_block();
        builder
            .ins()
            .brif(should_dec, dec_blk, &[], next_reg_blk, &[]);
        builder.switch_to_block(dec_blk);
        builder.ins().call(rt_dec_ref, &[ctx_ptr, addr]);
        builder.ins().jump(next_reg_blk, &[]);
        builder.switch_to_block(next_reg_blk);
    } else if let Some(ref_var) = vars.get_opt(reg, RegType::Ref) {
        let addr = builder.use_var(ref_var);
        let is_non_null = builder.ins().icmp_imm_s(IntCC::SignedGreaterThan, addr, 0);
        let dec_blk = builder.create_block();
        let next_reg_blk = builder.create_block();
        builder
            .ins()
            .brif(is_non_null, dec_blk, &[], next_reg_blk, &[]);
        builder.switch_to_block(dec_blk);
        builder.ins().call(rt_dec_ref, &[ctx_ptr, addr]);
        builder.ins().jump(next_reg_blk, &[]);
        builder.switch_to_block(next_reg_blk);
    }
}

fn encode_raw_word(builder: &mut FunctionBuilder<'_>, val: ClifVal, reg_ty: RegType) -> ClifVal {
    match reg_ty {
        RegType::I32 | RegType::Ref => builder.ins().uextend(types::I64, val),
        RegType::I64 | RegType::Boxed => val,
        RegType::F64 => builder.ins().bitcast(types::I64, MemFlagsData::new(), val),
    }
}

fn decode_raw_word(builder: &mut FunctionBuilder<'_>, raw: ClifVal, reg_ty: RegType) -> ClifVal {
    match reg_ty {
        RegType::I32 | RegType::Ref => builder.ins().ireduce(types::I32, raw),
        RegType::I64 | RegType::Boxed => raw,
        RegType::F64 => builder.ins().bitcast(types::F64, MemFlagsData::new(), raw),
    }
}

struct BlockOptState {
    hoisted_heap_base: Option<ClifVal>,
    block_heap_base: Option<ClifVal>,
    non_null_mask: u128,
    checked_array_bounds: Option<(u16, u16, ClifVal, ClifVal, ClifVal)>,
    unwind_blk: Block,
}

impl BlockOptState {
    fn new(hoisted_heap_base: Option<ClifVal>, unwind_blk: Block) -> Self {
        Self {
            hoisted_heap_base,
            block_heap_base: hoisted_heap_base,
            non_null_mask: 0,
            checked_array_bounds: None,
            unwind_blk,
        }
    }

    fn reset_block(&mut self) {
        self.block_heap_base = self.hoisted_heap_base;
        self.non_null_mask = 0;
        self.checked_array_bounds = None;
    }

    fn invalidate_heap(&mut self) {
        self.block_heap_base = self.hoisted_heap_base;
        self.checked_array_bounds = None;
    }

    fn invalidate_array_reg(&mut self, reg: u16) {
        if let Some((arr_reg, idx_reg, _, _, _)) = self.checked_array_bounds
            && (arr_reg == reg || idx_reg == reg)
        {
            self.checked_array_bounds = None;
        }
    }

    fn is_non_null(&self, reg: u16) -> bool {
        let idx = usize::from(reg);
        idx < 128 && (self.non_null_mask & (1u128 << idx)) != 0
    }

    fn set_non_null(&mut self, reg: u16, non_null: bool) {
        let idx = usize::from(reg);
        if idx >= 128 {
            return;
        }
        if non_null {
            self.non_null_mask |= 1u128 << idx;
        } else {
            self.non_null_mask &= !(1u128 << idx);
        }
    }

    fn clear_non_null(&mut self, reg: u16) {
        self.set_non_null(reg, false);
        self.invalidate_array_reg(reg);
    }

    fn ensure_non_null(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        ctx_ptr: ClifVal,
        reg: u16,
        obj: ClifVal,
        rt_trap_null_ref: cranelift_codegen::ir::FuncRef,
    ) {
        if self.is_non_null(reg) {
            return;
        }
        emit_null_check(builder, ctx_ptr, obj, rt_trap_null_ref, self.unwind_blk);
        self.set_non_null(reg, true);
    }

    fn get_heap_base(
        &mut self,
        builder: &mut FunctionBuilder<'_>,
        ctx_ptr: ClifVal,
        ptr_ty: types::Type,
    ) -> ClifVal {
        if let Some(base) = self.block_heap_base {
            return base;
        }
        let base = builder.ins().load(ptr_ty, MemFlagsData::new(), ctx_ptr, 0);
        self.block_heap_base = Some(base);
        base
    }

    fn peek_or_load_heap_base(
        &self,
        builder: &mut FunctionBuilder<'_>,
        ctx_ptr: ClifVal,
        ptr_ty: types::Type,
    ) -> ClifVal {
        if let Some(base) = self.block_heap_base {
            return base;
        }
        builder.ins().load(ptr_ty, MemFlagsData::new(), ctx_ptr, 0)
    }
}

struct LoopArrayHoistSpec {
    header_pc: usize,
    back_pc: usize,
    array_regs: Vec<u16>,
}

struct HoistedArrayHeader {
    arr_reg: u16,
    is_arr_valid: ClifVal,
    arr_ptr: ClifVal,
    arr_len: ClifVal,
    elem_sz: ClifVal,
    elem_ty_tag_u: ClifVal,
    is_4b_int: ClifVal,
    is_1b_arr: ClifVal,
    is_1b_bool: ClifVal,
}

struct ActiveHoistedLoop {
    back_pc: usize,
    loop_heap_base: ClifVal,
    arrays: Vec<HoistedArrayHeader>,
}

#[inline]
fn find_hoisted_array(
    active_loops: &[ActiveHoistedLoop],
    arr_reg: u16,
) -> Option<&HoistedArrayHeader> {
    for active_loop in active_loops.iter().rev() {
        if let Some(header) = active_loop
            .arrays
            .iter()
            .find(|candidate| candidate.arr_reg == arr_reg)
        {
            return Some(header);
        }
    }
    None
}

fn decode_jit_branch_target(
    inst: solix_common::bytecode::Instruction,
    pc: usize,
    inst_count: usize,
) -> Option<usize> {
    let opcode = OpCode::from_raw_u8(inst.raw_opcode())?;
    let target = match opcode {
        OpCode::Jump | OpCode::Switch | OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
            (pc as i32) + inst.jump_offset()
        }
        OpCode::JumpIfI32Imm
        | OpCode::JumpIfLtI32
        | OpCode::JumpIfLteI32
        | OpCode::JumpIfGtI32
        | OpCode::JumpIfGteI32
        | OpCode::JumpIfEqI32
        | OpCode::JumpIfNeqI32
        | OpCode::JumpIfLtI64
        | OpCode::JumpIfLteI64
        | OpCode::JumpIfLtF64
        | OpCode::JumpIfLteF64
        | OpCode::GetArrayJumpIfFalse
        | OpCode::GetArrayJumpIfTrue
        | OpCode::ForLoopI32 => (pc as i32) + (inst.src2() as i16 as i32),
        _ => return None,
    };
    if target >= 0 && (target as usize) < inst_count {
        Some(target as usize)
    } else {
        None
    }
}

fn instruction_writes_reg_jit(inst: &solix_common::bytecode::Instruction, reg: u16) -> bool {
    let Some(opcode) = OpCode::from_raw_u8(inst.raw_opcode()) else {
        return true;
    };
    match opcode {
        OpCode::Nop
        | OpCode::Jump
        | OpCode::Switch
        | OpCode::JumpIfTrue
        | OpCode::JumpIfFalse
        | OpCode::JumpIfI32Imm
        | OpCode::JumpIfLtI32
        | OpCode::JumpIfLteI32
        | OpCode::JumpIfGtI32
        | OpCode::JumpIfGteI32
        | OpCode::JumpIfEqI32
        | OpCode::JumpIfNeqI32
        | OpCode::JumpIfLtI64
        | OpCode::JumpIfLteI64
        | OpCode::JumpIfLtF64
        | OpCode::JumpIfLteF64
        | OpCode::GetArrayJumpIfTrue
        | OpCode::GetArrayJumpIfFalse
        | OpCode::Return
        | OpCode::ReturnValue
        | OpCode::Throw
        | OpCode::Exit
        | OpCode::IncRef
        | OpCode::DecRef
        | OpCode::SetField
        | OpCode::SetFieldI32
        | OpCode::SetFieldF64
        | OpCode::SetArray
        | OpCode::SetStatic
        | OpCode::SetStaticDirect
        | OpCode::SetStaticGlobal => false,
        OpCode::UnpackCaptures => {
            let base = inst.arg_base();
            let count = inst.arg_count() as u16;
            reg >= base && reg < base.saturating_add(count)
        }
        OpCode::CallDirect
        | OpCode::TailCallDirect
        | OpCode::CallNativeDirect
        | OpCode::CallSymbol
        | OpCode::CallExtern
        | OpCode::CallVirtual
        | OpCode::CallVirtualDirect
        | OpCode::CallInterface
        | OpCode::CallCallable
        | OpCode::PackClosure => inst.call_dst() == reg,
        _ => inst.dst() == reg,
    }
}

fn instruction_can_reallocate_heap(
    inst: &solix_common::bytecode::Instruction,
    inst_ty: InstTypeInfo,
) -> bool {
    let Some(opcode) = OpCode::from_raw_u8(inst.raw_opcode()) else {
        return true;
    };
    match opcode {
        OpCode::AllocObject
        | OpCode::AllocObjectExtern
        | OpCode::AllocArray
        | OpCode::AllocTuple
        | OpCode::PackClosure
        | OpCode::DecRef
        | OpCode::CallDirect
        | OpCode::TailCallDirect
        | OpCode::CallNativeDirect
        | OpCode::CallSymbol
        | OpCode::CallVirtual
        | OpCode::CallVirtualDirect
        | OpCode::CallInterface
        | OpCode::CallCallable
        | OpCode::Throw => true,
        OpCode::SetField => {
            let raw_flags = inst.flags();
            let field_tag = (raw_flags & !solix_common::bytecode::instruction::FLAG_MOVE) >> 1;
            field_tag == 12
        }
        OpCode::SetArray => matches!(inst_ty.src_ty, Some(RegType::Ref | RegType::Boxed)),
        OpCode::SetStatic | OpCode::SetStaticDirect | OpCode::SetStaticGlobal => true,
        _ => false,
    }
}

/// Identifies single-entry, non-reallocating loops whose invariant array registers
/// can have their heap address guard and header metadata hoisted into a preheader block.
fn analyze_hoistable_loop_arrays(
    compiled_fn: &CompiledFunction,
    types_info: &InferredFunctionTypes,
    vars: &VarTable,
    osr_pc: Option<usize>,
) -> Vec<LoopArrayHoistSpec> {
    const MAX_HOISTED_ARRAYS_PER_LOOP: usize = 8;

    let instructions = &compiled_fn.instructions;
    let inst_count = instructions.len();
    if inst_count < 2 {
        return Vec::new();
    }

    let targets: Vec<Option<usize>> = instructions
        .iter()
        .enumerate()
        .map(|(pc, &inst)| decode_jit_branch_target(inst, pc, inst_count))
        .collect();

    let mut max_back_by_hdr: HashMap<usize, usize> = HashMap::new();
    for (pc, target_opt) in targets.iter().enumerate() {
        if let Some(target_pc) = *target_opt
            && target_pc <= pc
        {
            max_back_by_hdr
                .entry(target_pc)
                .and_modify(|existing| *existing = (*existing).max(pc))
                .or_insert(pc);
        }
    }

    let mut candidates: Vec<(usize, usize)> = max_back_by_hdr.into_iter().collect();
    candidates.sort_by_key(|&(header_pc, back_pc)| (header_pc, std::cmp::Reverse(back_pc)));

    let mut specs: Vec<LoopArrayHoistSpec> = Vec::new();
    for (header_pc, back_pc) in candidates {
        if header_pc == 0 {
            continue;
        }
        if osr_pc.is_some_and(|entry_pc| entry_pc >= header_pc && entry_pc <= back_pc) {
            continue;
        }
        let overlaps_handler = compiled_fn.exception_handlers.iter().any(|handler| {
            let h_pc = handler.handler_pc as usize;
            let f_in = handler
                .finally_pc
                .is_some_and(|f_pc| (f_pc as usize) >= header_pc && (f_pc as usize) <= back_pc);
            let try_overlaps =
                (header_pc as u32) < handler.try_end_pc && (back_pc as u32) >= handler.try_start_pc;
            (h_pc >= header_pc && h_pc <= back_pc) || f_in || try_overlaps
        });
        if overlaps_handler {
            continue;
        }
        let can_realloc = (header_pc..=back_pc).any(|pc| {
            instruction_can_reallocate_heap(&instructions[pc], types_info.inst_types[pc])
        });
        if can_realloc {
            continue;
        }
        let has_external_interior_entry = targets.iter().enumerate().any(|(pc, target_opt)| {
            if pc >= header_pc && pc <= back_pc {
                return false;
            }
            target_opt.is_some_and(|target_pc| target_pc > header_pc && target_pc <= back_pc)
        });
        if has_external_interior_entry {
            continue;
        }

        let mut array_regs: Vec<u16> = Vec::new();
        for inst in &instructions[header_pc..=back_pc] {
            let Some(opcode) = OpCode::from_raw_u8(inst.raw_opcode()) else {
                continue;
            };
            let arr_reg = match opcode {
                OpCode::GetArray => inst.src1(),
                OpCode::SetArray | OpCode::GetArrayJumpIfFalse | OpCode::GetArrayJumpIfTrue => {
                    inst.dst()
                }
                _ => continue,
            };
            if array_regs.contains(&arr_reg) {
                continue;
            }
            if vars.get_opt(arr_reg, RegType::Ref).is_none() || vars.is_boxed(arr_reg) {
                continue;
            }
            let already_hoisted = specs.iter().any(|parent| {
                parent.header_pc <= header_pc
                    && back_pc <= parent.back_pc
                    && parent.array_regs.contains(&arr_reg)
            });
            if already_hoisted {
                continue;
            }
            if instructions[header_pc..=back_pc]
                .iter()
                .any(|body_inst| instruction_writes_reg_jit(body_inst, arr_reg))
            {
                continue;
            }
            array_regs.push(arr_reg);
            if array_regs.len() >= MAX_HOISTED_ARRAYS_PER_LOOP {
                break;
            }
        }

        if !array_regs.is_empty() {
            specs.push(LoopArrayHoistSpec {
                header_pc,
                back_pc,
                array_regs,
            });
        }
    }

    specs
}

fn function_can_reallocate_heap(
    instructions: &[solix_common::bytecode::Instruction],
    types_info: &InferredFunctionTypes,
) -> bool {
    instructions
        .iter()
        .enumerate()
        .any(|(pc, inst)| instruction_can_reallocate_heap(inst, types_info.inst_types[pc]))
}

fn emit_heap_addr_guard(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    addr: ClifVal,
    rt_trap_null_ref: cranelift_codegen::ir::FuncRef,
    unwind_blk: Block,
) {
    let heap_len_off = std::mem::offset_of!(crate::vm::jit::JitContext, heap_len) as i32;
    let heap_len = builder
        .ins()
        .load(ptr_ty, MemFlagsData::new(), ctx_ptr, heap_len_off);
    let addr_ext = builder.ins().uextend(ptr_ty, addr);
    let heap_too_small = builder
        .ins()
        .icmp_imm_s(IntCC::UnsignedLessThan, heap_len, 15);
    let shifted = builder.ins().iadd_imm_s(addr_ext, -8);
    let limit = builder.ins().iadd_imm_s(heap_len, -15);
    let oob_range = builder
        .ins()
        .icmp(IntCC::UnsignedGreaterThanOrEqual, shifted, limit);
    let is_oob = builder.ins().bor(heap_too_small, oob_range);
    let trap_blk = builder.create_block();
    let ok_blk = builder.create_block();
    builder.ins().brif(is_oob, trap_blk, &[], ok_blk, &[]);
    builder.switch_to_block(trap_blk);
    builder.ins().call(rt_trap_null_ref, &[ctx_ptr]);
    builder.ins().jump(unwind_blk, &[]);
    builder.switch_to_block(ok_blk);
}

fn is_param_reg_overwritten(
    instructions: &[solix_common::bytecode::Instruction],
    reg: u16,
) -> bool {
    instructions.iter().any(|inst| {
        let Some(op) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            return false;
        };
        match op {
            OpCode::Nop
            | OpCode::Jump
            | OpCode::Switch
            | OpCode::JumpIfTrue
            | OpCode::JumpIfFalse
            | OpCode::JumpIfI32Imm
            | OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfLtF64
            | OpCode::JumpIfLteF64
            | OpCode::JumpIfLtI64
            | OpCode::JumpIfLteI64
            | OpCode::GetArrayJumpIfTrue
            | OpCode::GetArrayJumpIfFalse
            | OpCode::Return
            | OpCode::ReturnValue
            | OpCode::Throw
            | OpCode::Exit
            | OpCode::IncRef
            | OpCode::DecRef
            | OpCode::SetField
            | OpCode::SetFieldI32
            | OpCode::SetFieldF64
            | OpCode::SetArray
            | OpCode::SetStatic
            | OpCode::SetStaticDirect
            | OpCode::SetStaticGlobal => false,
            OpCode::CallDirect
            | OpCode::TailCallDirect
            | OpCode::CallNativeDirect
            | OpCode::CallSymbol
            | OpCode::CallExtern
            | OpCode::CallVirtual
            | OpCode::CallVirtualDirect
            | OpCode::CallInterface
            | OpCode::CallCallable
            | OpCode::PackClosure => inst.call_dst() == reg,
            _ => inst.dst() == reg,
        }
    })
}

fn emit_null_check(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    obj: ClifVal,
    rt_trap_null_ref: cranelift_codegen::ir::FuncRef,
    unwind_blk: Block,
) {
    let is_null = builder.ins().icmp_imm_s(IntCC::Equal, obj, 0);
    let trap_blk = builder.create_block();
    let ok_blk = builder.create_block();
    builder.ins().brif(is_null, trap_blk, &[], ok_blk, &[]);
    builder.switch_to_block(trap_blk);
    builder.ins().call(rt_trap_null_ref, &[ctx_ptr]);
    builder.ins().jump(unwind_blk, &[]);
    builder.switch_to_block(ok_blk);
}

fn is_reg_used_after(
    instructions: &[solix_common::bytecode::Instruction],
    call_pc: usize,
    reg: u16,
) -> bool {
    is_reg_used_after_impl(instructions, None, call_pc, reg)
}

fn is_reg_used_after_reachable(
    instructions: &[solix_common::bytecode::Instruction],
    reachable_inst: &[bool],
    call_pc: usize,
    reg: u16,
) -> bool {
    is_reg_used_after_impl(instructions, Some(reachable_inst), call_pc, reg)
}

fn is_reg_used_after_impl(
    instructions: &[solix_common::bytecode::Instruction],
    reachable_inst: Option<&[bool]>,
    call_pc: usize,
    reg: u16,
) -> bool {
    let mut saw_branch = false;
    for (offset, inst) in instructions.iter().skip(call_pc + 1).enumerate() {
        let cur_pc = call_pc + 1 + offset;
        if reachable_inst.is_some_and(|reach_map| !reach_map.get(cur_pc).copied().unwrap_or(true)) {
            continue;
        }
        let Some(opcode) = OpCode::from_raw_u8(inst.raw_opcode()) else {
            return true;
        };
        match opcode {
            OpCode::AddI32
            | OpCode::SubI32
            | OpCode::MulI32
            | OpCode::DivI32
            | OpCode::ModI32
            | OpCode::DivU32
            | OpCode::ModU32
            | OpCode::Band
            | OpCode::Bor
            | OpCode::Bxor
            | OpCode::Shl
            | OpCode::Shr
            | OpCode::Lshr
            | OpCode::AddI64
            | OpCode::SubI64
            | OpCode::MulI64
            | OpCode::DivI64
            | OpCode::ModI64
            | OpCode::DivU64
            | OpCode::ModU64
            | OpCode::AddF64
            | OpCode::SubF64
            | OpCode::MulF64
            | OpCode::DivF64
            | OpCode::ModF64
            | OpCode::EqI32
            | OpCode::NeqI32
            | OpCode::LtI32
            | OpCode::LteI32
            | OpCode::GtI32
            | OpCode::GteI32
            | OpCode::LtU32
            | OpCode::LteU32
            | OpCode::GtU32
            | OpCode::GteU32
            | OpCode::EqI64
            | OpCode::NeqI64
            | OpCode::LtI64
            | OpCode::LteI64
            | OpCode::GtI64
            | OpCode::GteI64
            | OpCode::LtU64
            | OpCode::LteU64
            | OpCode::GtU64
            | OpCode::GteU64
            | OpCode::EqBool
            | OpCode::NeqBool
            | OpCode::EqF64
            | OpCode::NeqF64
            | OpCode::LtF64
            | OpCode::LteF64
            | OpCode::GtF64
            | OpCode::GteF64
            | OpCode::EqRef
            | OpCode::NeqRef
            | OpCode::EqString
            | OpCode::NeqString
            | OpCode::GetArray
                if inst.src1() == reg || inst.src2() == reg =>
            {
                return true;
            }
            OpCode::Mov
            | OpCode::NegI32
            | OpCode::Bnot
            | OpCode::Not
            | OpCode::AddI32Imm
            | OpCode::SubI32Imm
            | OpCode::MulI32Imm
            | OpCode::ModI32Imm
            | OpCode::AddI64Imm
            | OpCode::NegF64
            | OpCode::AddF64Imm
            | OpCode::SubF64Imm
            | OpCode::MulF64Imm
            | OpCode::ConvIToF
            | OpCode::ConvFToI
            | OpCode::CastCheck
            | OpCode::AllocArray
            | OpCode::GetFieldI32
            | OpCode::GetFieldF64
            | OpCode::GetField
            | OpCode::GetTuple
            | OpCode::Instanceof
            | OpCode::ArrayLength
                if inst.src1() == reg =>
            {
                return true;
            }
            OpCode::ReturnValue
            | OpCode::Throw
            | OpCode::Exit
            | OpCode::JumpIfTrue
            | OpCode::JumpIfFalse
            | OpCode::JumpIfI32Imm
            | OpCode::IncRef
            | OpCode::DecRef
                if inst.dst() == reg =>
            {
                return true;
            }
            OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32
            | OpCode::JumpIfLtI64
            | OpCode::JumpIfLteI64
            | OpCode::JumpIfLtF64
            | OpCode::JumpIfLteF64
            | OpCode::SetField
            | OpCode::SetFieldI32
            | OpCode::SetFieldF64
            | OpCode::GetArrayJumpIfFalse
            | OpCode::GetArrayJumpIfTrue
            | OpCode::TupleInstanceof
                if inst.dst() == reg || inst.src1() == reg =>
            {
                return true;
            }
            OpCode::ForLoopI32
                if inst.dst() == reg
                    || inst.src1() == reg
                    || ((inst.flags() & 0x80) != 0 && u16::from(inst.flags() & 0x1F) == reg) =>
            {
                return true;
            }
            OpCode::SetArray if inst.dst() == reg || inst.src1() == reg || inst.src2() == reg => {
                return true;
            }
            OpCode::MulAddF64 | OpCode::AddBandI32
                if inst.src1() == reg || inst.src2() == reg || u16::from(inst.flags()) == reg =>
            {
                return true;
            }
            OpCode::CallDirect
            | OpCode::TailCallDirect
            | OpCode::CallNativeDirect
            | OpCode::CallSymbol
            | OpCode::CallExtern
            | OpCode::CallVirtual
            | OpCode::CallVirtualDirect
            | OpCode::CallInterface
            | OpCode::CallCallable
            | OpCode::PackClosure => {
                if opcode == OpCode::CallCallable && inst.call_target() == reg {
                    return true;
                }
                let base = inst.arg_base();
                let count = u16::from(inst.arg_count());
                if reg >= base && reg < base.saturating_add(count) {
                    return true;
                }
                if !saw_branch && (opcode == OpCode::TailCallDirect || inst.call_dst() == reg) {
                    return false;
                }
            }
            OpCode::SetStatic | OpCode::SetStaticDirect | OpCode::SetStaticGlobal
                if inst.dst() == reg =>
            {
                return true;
            }
            OpCode::GetStatic | OpCode::GetStaticDirect | OpCode::GetStaticGlobal
                if !saw_branch && inst.dst() == reg =>
            {
                return false;
            }
            OpCode::Jump | OpCode::JumpIfTrue | OpCode::JumpIfFalse => {
                let target = (cur_pc as i32) + inst.jump_offset();
                if target <= call_pc as i32 {
                    return true;
                }
                saw_branch = true;
            }
            OpCode::JumpIfI32Imm
            | OpCode::JumpIfLtI32
            | OpCode::JumpIfLteI32
            | OpCode::JumpIfGtI32
            | OpCode::JumpIfGteI32
            | OpCode::JumpIfEqI32
            | OpCode::JumpIfNeqI32
            | OpCode::JumpIfLtI64
            | OpCode::JumpIfLteI64
            | OpCode::JumpIfLtF64
            | OpCode::JumpIfLteF64
            | OpCode::GetArrayJumpIfFalse
            | OpCode::GetArrayJumpIfTrue
            | OpCode::ForLoopI32 => {
                let target = (cur_pc as i32) + i32::from(inst.src2() as i16);
                if target <= call_pc as i32 {
                    return true;
                }
                saw_branch = true;
            }
            OpCode::Return | OpCode::ReturnValue if !saw_branch => {
                return false;
            }
            _ if !saw_branch && inst.dst() == reg => {
                return false;
            }
            _ => {}
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn emit_auto_upgrading_direct_call(
    builder: &mut FunctionBuilder<'_>,
    resolve_direct_ref: cranelift_codegen::ir::FuncRef,
    slow_callee_ref: cranelift_codegen::ir::FuncRef,
    jit_call_sig_ref: cranelift_codegen::ir::SigRef,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    target_id: u32,
    arg_base: usize,
    arg_count: usize,
    call_dst: usize,
    is_dst_used: bool,
    pic_slot_ptr: *const crate::vm::jit::JitPicSlot,
    vars: &VarTable,
    inst_ty: InstTypeInfo,
    unwind_blk: cranelift_codegen::ir::Block,
) {
    use crate::vm::jit::{JitPicEntry, JitPicSlot};

    let mut call_args = [builder.ins().iconst(types::I64, 0); 5];
    call_args[0] = ctx_ptr;
    let mut arg_types_mask: u32 = 0;
    for (arg_idx, arg_ty_opt) in inst_ty.call_args.iter().enumerate().take(arg_count.min(4)) {
        let reg_ty = arg_ty_opt.unwrap_or(RegType::Boxed);
        arg_types_mask |= reg_ty.to_code() << (arg_idx * 3);
        let reg_val = vars.use_val(builder, (arg_base + arg_idx) as u16, reg_ty);
        call_args[1 + arg_idx] = encode_raw_word(builder, reg_val, reg_ty);
    }
    let expected_ret_code = if is_dst_used {
        inst_ty.dst_ty.map_or(5, RegType::to_code)
    } else {
        5
    };

    let pic_ptr = builder.ins().iconst(ptr_ty, pic_slot_ptr as usize as i64);
    let fn_ptr_off = (std::mem::offset_of!(JitPicSlot, entries)
        + std::mem::offset_of!(JitPicEntry, fn_ptr)) as i64;
    let fn_slot_addr = builder.ins().iadd_imm_s(pic_ptr, fn_ptr_off);
    let cached_fn = builder
        .ins()
        .atomic_load(ptr_ty, MemFlagsData::trusted(), fn_slot_addr);
    let has_cached = builder.ins().icmp_imm_s(IntCC::NotEqual, cached_fn, 0);

    let fast_ind_blk = builder.create_block();
    let miss_blk = builder.create_block();
    let indirect_blk = builder.create_block();
    builder.append_block_param(indirect_blk, ptr_ty);
    let slow_blk = builder.create_block();
    let merge_blk = builder.create_block();
    builder.append_block_param(merge_blk, types::I64);

    builder
        .ins()
        .brif(has_cached, fast_ind_blk, &[], miss_blk, &[]);

    builder.switch_to_block(fast_ind_blk);
    builder
        .ins()
        .jump(indirect_blk, &[BlockArg::Value(cached_fn)]);

    builder.switch_to_block(miss_blk);
    let target_val = builder.ins().iconst(types::I32, i64::from(target_id));
    let cnt_val = builder.ins().iconst(types::I32, arg_count as i64);
    let mask_val = builder.ins().iconst(types::I32, i64::from(arg_types_mask));
    let ret_val = builder
        .ins()
        .iconst(types::I32, i64::from(expected_ret_code));
    let resolve_call = builder.ins().call(
        resolve_direct_ref,
        &[ctx_ptr, target_val, cnt_val, mask_val, ret_val],
    );
    let resolved_fn = builder.inst_results(resolve_call)[0];
    let is_jit = builder.ins().icmp_imm_s(IntCC::NotEqual, resolved_fn, 0);
    let cache_and_jump_blk = builder.create_block();
    builder
        .ins()
        .brif(is_jit, cache_and_jump_blk, &[], slow_blk, &[]);

    builder.switch_to_block(cache_and_jump_blk);
    builder
        .ins()
        .atomic_store(MemFlagsData::trusted(), resolved_fn, fn_slot_addr);
    builder
        .ins()
        .jump(indirect_blk, &[BlockArg::Value(resolved_fn)]);

    builder.switch_to_block(indirect_blk);
    let target_fn = builder.block_params(indirect_blk)[0];
    emit_jit_depth_enter(
        builder,
        ctx_ptr,
        ptr_ty,
        vars.rt_trap_stack_overflow,
        unwind_blk,
    );
    let ind_call = builder
        .ins()
        .call_indirect(jit_call_sig_ref, target_fn, &call_args);
    let ind_ret = builder.inst_results(ind_call)[0];
    emit_trap_return_check(builder, ctx_ptr, unwind_blk);
    builder.ins().jump(merge_blk, &[BlockArg::Value(ind_ret)]);

    builder.switch_to_block(slow_blk);
    emit_slow_call_dispatch(
        builder,
        slow_callee_ref,
        ctx_ptr,
        ptr_ty,
        None,
        target_id,
        None,
        arg_base,
        arg_count,
        call_dst,
        is_dst_used,
        false,
        vars,
        inst_ty,
        unwind_blk,
    );
    let slow_ret = if let Some(dst_ty) = inst_ty.dst_ty {
        let val = vars.use_val(builder, call_dst as u16, dst_ty);
        encode_raw_word(builder, val, dst_ty)
    } else {
        builder.ins().iconst(types::I64, 0)
    };
    builder.ins().jump(merge_blk, &[BlockArg::Value(slow_ret)]);

    builder.switch_to_block(merge_blk);
    let ret_raw = builder.block_params(merge_blk)[0];
    if let Some(dst_ty) = inst_ty.dst_ty {
        let typed = decode_raw_word(builder, ret_raw, dst_ty);
        vars.def(builder, call_dst as u16, dst_ty, typed);
    } else if is_dst_used {
        vars.clear_ref_if_present(builder, call_dst as u16);
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_virtual_or_interface_call(
    builder: &mut FunctionBuilder<'_>,
    resolve_jit_ref: cranelift_codegen::ir::FuncRef,
    slow_callee_ref: cranelift_codegen::ir::FuncRef,
    jit_call_sig_ref: cranelift_codegen::ir::SigRef,
    rt_trap_null_ref: cranelift_codegen::ir::FuncRef,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    target_id: u32,
    arg_base: usize,
    arg_count: usize,
    call_dst: usize,
    is_dst_used: bool,
    mono_target: Option<(u32, cranelift_codegen::ir::FuncRef)>,
    pic_slot_ptr: Option<*const crate::vm::jit::JitPicSlot>,
    vars: &VarTable,
    inst_ty: InstTypeInfo,
    opt_state: &mut BlockOptState,
) {
    let obj = vars.use_val(builder, arg_base as u16, RegType::Ref);
    opt_state.ensure_non_null(builder, ctx_ptr, arg_base as u16, obj, rt_trap_null_ref);
    if arg_count > 4 {
        emit_slow_call_dispatch(
            builder,
            slow_callee_ref,
            ctx_ptr,
            ptr_ty,
            None,
            target_id,
            None,
            arg_base,
            arg_count,
            call_dst,
            is_dst_used,
            false,
            vars,
            inst_ty,
            opt_state.unwind_blk,
        );
        opt_state.invalidate_heap();
        opt_state.clear_non_null(call_dst as u16);
        return;
    }

    let mut call_args = [builder.ins().iconst(types::I64, 0); 5];
    call_args[0] = ctx_ptr;
    let mut arg_types_mask: u32 = 0;
    for (arg_idx, arg_ty_opt) in inst_ty.call_args.iter().enumerate().take(arg_count.min(4)) {
        let reg_ty = arg_ty_opt.unwrap_or(RegType::Boxed);
        arg_types_mask |= reg_ty.to_code() << (arg_idx * 3);
        let reg_val = vars.use_val(builder, (arg_base + arg_idx) as u16, reg_ty);
        call_args[1 + arg_idx] = encode_raw_word(builder, reg_val, reg_ty);
    }
    let expected_ret_code = if is_dst_used {
        inst_ty.dst_ty.map_or(5, RegType::to_code)
    } else {
        5
    };

    let merge_blk = builder.create_block();
    builder.append_block_param(merge_blk, types::I64);
    let resolve_blk = builder.create_block();
    let indirect_blk = builder.create_block();
    builder.append_block_param(indirect_blk, ptr_ty);

    if let Some((expected_vtable_id, direct_ref)) = mono_target {
        let heap_base = opt_state.get_heap_base(builder, ctx_ptr, ptr_ty);
        emit_heap_addr_guard(
            builder,
            ctx_ptr,
            ptr_ty,
            obj,
            rt_trap_null_ref,
            opt_state.unwind_blk,
        );
        let obj_ext = builder.ins().uextend(ptr_ty, obj);
        let obj_ptr = builder.ins().iadd(heap_base, obj_ext);
        let actual_vt = builder
            .ins()
            .load(types::I32, MemFlagsData::new(), obj_ptr, 0);
        let is_hit =
            builder
                .ins()
                .icmp_imm_s(IntCC::Equal, actual_vt, i64::from(expected_vtable_id));
        let mono_blk = builder.create_block();
        builder.ins().brif(is_hit, mono_blk, &[], resolve_blk, &[]);

        builder.switch_to_block(mono_blk);
        emit_jit_depth_enter(
            builder,
            ctx_ptr,
            ptr_ty,
            vars.rt_trap_stack_overflow,
            opt_state.unwind_blk,
        );
        let direct_call = builder.ins().call(direct_ref, &call_args);
        let ret_raw = builder.inst_results(direct_call)[0];
        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
        builder.ins().jump(merge_blk, &[BlockArg::Value(ret_raw)]);

        builder.switch_to_block(resolve_blk);
        let target_val = builder.ins().iconst(types::I32, i64::from(target_id));
        let cnt_val = builder.ins().iconst(types::I32, arg_count as i64);
        let mask_val = builder.ins().iconst(types::I32, i64::from(arg_types_mask));
        let ret_val = builder
            .ins()
            .iconst(types::I32, i64::from(expected_ret_code));
        let null_pic_ptr = builder.ins().iconst(ptr_ty, 0);
        let resolve_call = builder.ins().call(
            resolve_jit_ref,
            &[
                ctx_ptr,
                obj,
                target_val,
                cnt_val,
                mask_val,
                ret_val,
                null_pic_ptr,
            ],
        );
        let fn_ptr = builder.inst_results(resolve_call)[0];
        let is_jit = builder.ins().icmp_imm_s(IntCC::NotEqual, fn_ptr, 0);
        let slow_blk = builder.create_block();
        builder.ins().brif(
            is_jit,
            indirect_blk,
            &[BlockArg::Value(fn_ptr)],
            slow_blk,
            &[],
        );

        builder.switch_to_block(indirect_blk);
        let ind_fn = builder.block_params(indirect_blk)[0];
        emit_jit_depth_enter(
            builder,
            ctx_ptr,
            ptr_ty,
            vars.rt_trap_stack_overflow,
            opt_state.unwind_blk,
        );
        let ind_call = builder
            .ins()
            .call_indirect(jit_call_sig_ref, ind_fn, &call_args);
        let ind_ret = builder.inst_results(ind_call)[0];
        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
        builder.ins().jump(merge_blk, &[BlockArg::Value(ind_ret)]);

        builder.switch_to_block(slow_blk);
        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
        emit_slow_call_dispatch(
            builder,
            slow_callee_ref,
            ctx_ptr,
            ptr_ty,
            None,
            target_id,
            None,
            arg_base,
            arg_count,
            call_dst,
            is_dst_used,
            false,
            vars,
            inst_ty,
            opt_state.unwind_blk,
        );
        let slow_ret = if let Some(dst_ty) = inst_ty.dst_ty {
            let val = vars.use_val(builder, call_dst as u16, dst_ty);
            encode_raw_word(builder, val, dst_ty)
        } else {
            builder.ins().iconst(types::I64, 0)
        };
        builder.ins().jump(merge_blk, &[BlockArg::Value(slow_ret)]);
    } else if let Some(slot_ptr) = pic_slot_ptr {
        use crate::vm::jit::{JIT_PIC_ENTRY_COUNT, JitPicEntry, JitPicSlot};

        let heap_base = opt_state.get_heap_base(builder, ctx_ptr, ptr_ty);
        emit_heap_addr_guard(
            builder,
            ctx_ptr,
            ptr_ty,
            obj,
            rt_trap_null_ref,
            opt_state.unwind_blk,
        );
        let obj_ext = builder.ins().uextend(ptr_ty, obj);
        let obj_ptr = builder.ins().iadd(heap_base, obj_ext);
        let actual_vt = builder
            .ins()
            .load(types::I32, MemFlagsData::new(), obj_ptr, 0);

        let pic_ptr = builder.ins().iconst(ptr_ty, slot_ptr as usize as i64);
        let entries_off = std::mem::offset_of!(JitPicSlot, entries);
        let entry_stride = std::mem::size_of::<JitPicEntry>();
        let vt_off = std::mem::offset_of!(JitPicEntry, vtable_id);
        let fn_off = std::mem::offset_of!(JitPicEntry, fn_ptr);

        for entry_index in 0..JIT_PIC_ENTRY_COUNT {
            let entry_base_off = (entries_off + entry_index * entry_stride) as i64;
            let vt_addr = builder
                .ins()
                .iadd_imm_s(pic_ptr, entry_base_off + vt_off as i64);
            let cached_vt = builder
                .ins()
                .atomic_load(types::I32, MemFlagsData::trusted(), vt_addr);
            let vt_match = builder.ins().icmp(IntCC::Equal, actual_vt, cached_vt);
            let hit_blk = builder.create_block();
            let next_blk = if entry_index + 1 < JIT_PIC_ENTRY_COUNT {
                builder.create_block()
            } else {
                resolve_blk
            };
            builder.ins().brif(vt_match, hit_blk, &[], next_blk, &[]);
            builder.switch_to_block(hit_blk);
            let fn_addr = builder
                .ins()
                .iadd_imm_s(pic_ptr, entry_base_off + fn_off as i64);
            // Acquire load on `vtable_id` pairs with Release writes in `JitPicSlot::insert`,
            // guaranteeing `fn_ptr` is initialized and immutable for `actual_vt`.
            let cached_fn = builder
                .ins()
                .atomic_load(ptr_ty, MemFlagsData::trusted(), fn_addr);
            builder
                .ins()
                .jump(indirect_blk, &[BlockArg::Value(cached_fn)]);
            if entry_index + 1 < JIT_PIC_ENTRY_COUNT {
                builder.switch_to_block(next_blk);
            }
        }

        builder.switch_to_block(resolve_blk);
        let target_val = builder.ins().iconst(types::I32, i64::from(target_id));
        let cnt_val = builder.ins().iconst(types::I32, arg_count as i64);
        let mask_val = builder.ins().iconst(types::I32, i64::from(arg_types_mask));
        let ret_val = builder
            .ins()
            .iconst(types::I32, i64::from(expected_ret_code));
        let resolve_call = builder.ins().call(
            resolve_jit_ref,
            &[
                ctx_ptr, obj, target_val, cnt_val, mask_val, ret_val, pic_ptr,
            ],
        );
        let fn_ptr = builder.inst_results(resolve_call)[0];
        let is_jit = builder.ins().icmp_imm_s(IntCC::NotEqual, fn_ptr, 0);
        let slow_blk = builder.create_block();
        builder.ins().brif(
            is_jit,
            indirect_blk,
            &[BlockArg::Value(fn_ptr)],
            slow_blk,
            &[],
        );

        builder.switch_to_block(indirect_blk);
        let ind_fn = builder.block_params(indirect_blk)[0];
        emit_jit_depth_enter(
            builder,
            ctx_ptr,
            ptr_ty,
            vars.rt_trap_stack_overflow,
            opt_state.unwind_blk,
        );
        let ind_call = builder
            .ins()
            .call_indirect(jit_call_sig_ref, ind_fn, &call_args);
        let ind_ret = builder.inst_results(ind_call)[0];
        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
        builder.ins().jump(merge_blk, &[BlockArg::Value(ind_ret)]);

        builder.switch_to_block(slow_blk);
        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
        emit_slow_call_dispatch(
            builder,
            slow_callee_ref,
            ctx_ptr,
            ptr_ty,
            None,
            target_id,
            None,
            arg_base,
            arg_count,
            call_dst,
            is_dst_used,
            false,
            vars,
            inst_ty,
            opt_state.unwind_blk,
        );
        let slow_ret = if let Some(dst_ty) = inst_ty.dst_ty {
            let val = vars.use_val(builder, call_dst as u16, dst_ty);
            encode_raw_word(builder, val, dst_ty)
        } else {
            builder.ins().iconst(types::I64, 0)
        };
        builder.ins().jump(merge_blk, &[BlockArg::Value(slow_ret)]);
    } else {
        builder.ins().jump(resolve_blk, &[]);
        builder.switch_to_block(resolve_blk);
        let target_val = builder.ins().iconst(types::I32, i64::from(target_id));
        let cnt_val = builder.ins().iconst(types::I32, arg_count as i64);
        let mask_val = builder.ins().iconst(types::I32, i64::from(arg_types_mask));
        let ret_val = builder
            .ins()
            .iconst(types::I32, i64::from(expected_ret_code));
        let null_pic_ptr = builder.ins().iconst(ptr_ty, 0);
        let resolve_call = builder.ins().call(
            resolve_jit_ref,
            &[
                ctx_ptr,
                obj,
                target_val,
                cnt_val,
                mask_val,
                ret_val,
                null_pic_ptr,
            ],
        );
        let fn_ptr = builder.inst_results(resolve_call)[0];
        let is_jit = builder.ins().icmp_imm_s(IntCC::NotEqual, fn_ptr, 0);
        let slow_blk = builder.create_block();
        builder.ins().brif(
            is_jit,
            indirect_blk,
            &[BlockArg::Value(fn_ptr)],
            slow_blk,
            &[],
        );

        builder.switch_to_block(indirect_blk);
        let ind_fn = builder.block_params(indirect_blk)[0];
        emit_jit_depth_enter(
            builder,
            ctx_ptr,
            ptr_ty,
            vars.rt_trap_stack_overflow,
            opt_state.unwind_blk,
        );
        let ind_call = builder
            .ins()
            .call_indirect(jit_call_sig_ref, ind_fn, &call_args);
        let ind_ret = builder.inst_results(ind_call)[0];
        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
        builder.ins().jump(merge_blk, &[BlockArg::Value(ind_ret)]);

        builder.switch_to_block(slow_blk);
        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
        emit_slow_call_dispatch(
            builder,
            slow_callee_ref,
            ctx_ptr,
            ptr_ty,
            None,
            target_id,
            None,
            arg_base,
            arg_count,
            call_dst,
            is_dst_used,
            false,
            vars,
            inst_ty,
            opt_state.unwind_blk,
        );
        let slow_ret = if let Some(dst_ty) = inst_ty.dst_ty {
            let val = vars.use_val(builder, call_dst as u16, dst_ty);
            encode_raw_word(builder, val, dst_ty)
        } else {
            builder.ins().iconst(types::I64, 0)
        };
        builder.ins().jump(merge_blk, &[BlockArg::Value(slow_ret)]);
    }

    builder.switch_to_block(merge_blk);
    let merged_raw = builder.block_params(merge_blk)[0];
    if let Some(dst_ty) = inst_ty.dst_ty {
        let typed = decode_raw_word(builder, merged_raw, dst_ty);
        vars.def(builder, call_dst as u16, dst_ty, typed);
    } else if is_dst_used {
        vars.clear_ref_if_present(builder, call_dst as u16);
    }
    opt_state.invalidate_heap();
    opt_state.clear_non_null(call_dst as u16);
}

/// Emits a direct JIT call using the 4-register ABI for `0..=4` arguments or the
/// stack-buffer `(ctx_ptr, args_ptr, arg_count)` ABI for `> 4` arguments.
#[allow(clippy::too_many_arguments)]
fn emit_jit_depth_enter(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    rt_trap_stack_overflow: cranelift_codegen::ir::FuncRef,
    unwind_blk: Block,
) {
    use crate::vm::jit::JitContext;

    // Zero-store native stack-pointer guard against read-only `stack_limit`:
    // avoids the serial `call_depth` store-to-load forwarding chain across
    // deep recursive calls while preserving `StackOverflow` (R0002) traps.
    let limit_off = std::mem::offset_of!(JitContext, stack_limit) as i32;
    let stack_limit = builder.ins().load(
        ptr_ty,
        MemFlagsData::trusted().with_readonly(true),
        ctx_ptr,
        limit_off,
    );
    let cur_sp = builder.ins().get_stack_pointer(ptr_ty);
    let at_limit = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, cur_sp, stack_limit);
    let overflow_blk = builder.create_block();
    let ok_blk = builder.create_block();
    builder.ins().brif(at_limit, overflow_blk, &[], ok_blk, &[]);
    builder.switch_to_block(overflow_blk);
    builder.ins().call(rt_trap_stack_overflow, &[ctx_ptr]);
    builder.ins().jump(unwind_blk, &[]);
    builder.switch_to_block(ok_blk);
}

#[allow(clippy::too_many_arguments)]
fn emit_direct_jit_call(
    builder: &mut FunctionBuilder<'_>,
    callee_ref: cranelift_codegen::ir::FuncRef,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    arg_base: usize,
    arg_count: usize,
    vars: &VarTable,
    inst_ty: InstTypeInfo,
) -> cranelift_codegen::ir::Inst {
    emit_jit_depth_enter(
        builder,
        ctx_ptr,
        ptr_ty,
        vars.rt_trap_stack_overflow,
        vars.unwind_blk,
    );
    if arg_count <= 4 {
        let mut call_args = [builder.ins().iconst(types::I64, 0); 5];
        call_args[0] = ctx_ptr;
        for (arg_idx, arg_ty_opt) in inst_ty.call_args.iter().enumerate().take(arg_count) {
            let reg_ty = arg_ty_opt.unwrap_or(RegType::Boxed);
            let reg_val = vars.use_val(builder, (arg_base + arg_idx) as u16, reg_ty);
            call_args[1 + arg_idx] = encode_raw_word(builder, reg_val, reg_ty);
        }
        builder.ins().call(callee_ref, &call_args)
    } else {
        let slot_bytes = (arg_count * 8) as u32;
        let args_slot = builder.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
            cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
            slot_bytes,
            3,
        ));
        for (arg_idx, arg_ty_opt) in inst_ty.call_args.iter().enumerate().take(arg_count) {
            let reg_ty = arg_ty_opt.unwrap_or(RegType::Boxed);
            let reg_val = vars.use_val(builder, (arg_base + arg_idx) as u16, reg_ty);
            let raw_val = encode_raw_word(builder, reg_val, reg_ty);
            builder
                .ins()
                .stack_store(types::I64, raw_val, args_slot, (arg_idx * 8) as i32);
        }
        let args_addr = builder.ins().stack_addr(ptr_ty, args_slot, 0);
        let cnt_val = builder.ins().iconst(types::I32, arg_count as i64);
        builder
            .ins()
            .call(callee_ref, &[ctx_ptr, args_addr, cnt_val])
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_slow_call_dispatch(
    builder: &mut FunctionBuilder<'_>,
    callee_ref: cranelift_codegen::ir::FuncRef,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    binary_id: Option<u32>,
    target_id: u32,
    dynamic_target: Option<ClifVal>,
    arg_base: usize,
    arg_count: usize,
    call_dst: usize,
    is_dst_used: bool,
    is_tail: bool,
    vars: &VarTable,
    inst_ty: InstTypeInfo,
    unwind_blk: Block,
) {
    let slot_bytes = (arg_count.max(1) * 8) as u32;
    let args_slot = builder.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
        cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
        slot_bytes,
        3,
    ));
    let out_slot = builder.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
        cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
        8,
        3,
    ));
    let mut arg_types_mask: u64 = 0;
    for (arg_idx, arg_ty_opt) in inst_ty
        .call_args
        .iter()
        .enumerate()
        .take(arg_count.min(MAX_JIT_CALL_ARGS))
    {
        let reg_ty = arg_ty_opt.unwrap_or(RegType::Boxed);
        let reg_val = vars.use_val(builder, (arg_base + arg_idx) as u16, reg_ty);
        arg_types_mask |= u64::from(reg_ty.to_code()) << (arg_idx * 3);
        let raw_val = encode_raw_word(builder, reg_val, reg_ty);
        builder
            .ins()
            .stack_store(types::I64, raw_val, args_slot, (arg_idx * 8) as i32);
    }
    let ret_type_code = if is_dst_used || is_tail {
        inst_ty.dst_ty.map_or(5, RegType::to_code)
    } else {
        5
    };
    let zero_init = builder.ins().iconst(types::I64, 0);
    builder
        .ins()
        .stack_store(types::I64, zero_init, out_slot, 0);
    let args_addr = builder.ins().stack_addr(ptr_ty, args_slot, 0);
    let out_addr = builder.ins().stack_addr(ptr_ty, out_slot, 0);
    let target_val =
        dynamic_target.unwrap_or_else(|| builder.ins().iconst(types::I32, i64::from(target_id)));
    let cnt_val = builder.ins().iconst(types::I32, arg_count as i64);
    let mask_val = builder.ins().iconst(types::I64, arg_types_mask as i64);
    let ret_ty_val = builder.ins().iconst(
        types::I32,
        i64::from(ret_type_code) | (i64::from(inst_ty.bool_args) << 4),
    );
    let call = if let Some(bin_id) = binary_id {
        let bin_val = builder.ins().iconst(types::I32, i64::from(bin_id));
        builder.ins().call(
            callee_ref,
            &[
                ctx_ptr, bin_val, target_val, args_addr, cnt_val, out_addr, mask_val, ret_ty_val,
            ],
        )
    } else {
        builder.ins().call(
            callee_ref,
            &[
                ctx_ptr, target_val, args_addr, cnt_val, out_addr, mask_val, ret_ty_val,
            ],
        )
    };
    let trapped = builder.inst_results(call)[0];
    let is_trap = builder.ins().icmp_imm_s(IntCC::NotEqual, trapped, 0);
    let trap_blk = builder.create_block();
    let ok_blk = builder.create_block();
    builder.ins().brif(is_trap, trap_blk, &[], ok_blk, &[]);
    builder.switch_to_block(trap_blk);
    builder.ins().jump(unwind_blk, &[]);
    builder.switch_to_block(ok_blk);
    let ret_raw = builder.ins().stack_load(ptr_ty, types::I64, out_slot, 0);
    if is_tail {
        builder.ins().return_(&[ret_raw]);
    } else if let Some(dst_ty) = inst_ty.dst_ty {
        let typed = decode_raw_word(builder, ret_raw, dst_ty);
        vars.def(builder, call_dst as u16, dst_ty, typed);
    } else if is_dst_used {
        vars.clear_ref_if_present(builder, call_dst as u16);
    }
}

fn emit_heap_bounds_guard(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    obj_ext: ClifVal,
    required_end_delta: i64,
    rt_trap_null_ref: cranelift_codegen::ir::FuncRef,
    unwind_blk: Block,
) {
    let heap_len_off = std::mem::offset_of!(crate::vm::jit::JitContext, heap_len) as i32;
    let heap_len = builder
        .ins()
        .load(ptr_ty, MemFlagsData::new(), ctx_ptr, heap_len_off);
    let end_off = builder.ins().iadd_imm_s(obj_ext, required_end_delta);
    let in_bounds = builder
        .ins()
        .icmp(IntCC::UnsignedLessThanOrEqual, end_off, heap_len);
    let trap_blk = builder.create_block();
    let ok_blk = builder.create_block();
    builder.ins().brif(in_bounds, ok_blk, &[], trap_blk, &[]);
    builder.switch_to_block(trap_blk);
    builder.ins().call(rt_trap_null_ref, &[ctx_ptr]);
    builder.ins().jump(unwind_blk, &[]);
    builder.switch_to_block(ok_blk);
}

fn emit_trap_return_check(builder: &mut FunctionBuilder<'_>, ctx_ptr: ClifVal, unwind_blk: Block) {
    let trap_off = std::mem::offset_of!(crate::vm::jit::JitContext, has_trap) as i32;
    let has_trap = builder
        .ins()
        .load(types::I8, MemFlagsData::new(), ctx_ptr, trap_off);
    let trapped = builder.ins().icmp_imm_s(IntCC::NotEqual, has_trap, 0);
    let trap_blk = builder.create_block();
    let ok_blk = builder.create_block();
    builder.ins().brif(trapped, trap_blk, &[], ok_blk, &[]);
    builder.switch_to_block(trap_blk);
    builder.ins().jump(unwind_blk, &[]);
    builder.switch_to_block(ok_blk);
}

fn emit_multithreaded_guard(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    multithreaded_blk: cranelift_codegen::ir::Block,
    single_thread_blk: cranelift_codegen::ir::Block,
) {
    let mt_ptr_off = std::mem::offset_of!(crate::vm::jit::JitContext, is_multithreaded_ptr) as i32;
    let mt_ptr = builder
        .ins()
        .load(ptr_ty, MemFlagsData::new(), ctx_ptr, mt_ptr_off);
    let mt_flag = builder
        .ins()
        .load(types::I8, MemFlagsData::new(), mt_ptr, 0);
    let is_mt = builder.ins().icmp_imm_s(IntCC::NotEqual, mt_flag, 0);
    builder
        .ins()
        .brif(is_mt, multithreaded_blk, &[], single_thread_blk, &[]);
}

fn signed_div_magic_i32(divisor: i32) -> (i32, u32) {
    let abs_div = divisor.unsigned_abs();
    let base_t = 0x8000_0000u32.wrapping_add((divisor as u32) >> 31);
    let anc = base_t - 1 - (base_t % abs_div);
    let mut shift_p: u32 = 31;
    let mut quot1 = 0x8000_0000u32 / anc;
    let mut rem1 = 0x8000_0000u32 - quot1 * anc;
    let mut quot2 = 0x8000_0000u32 / abs_div;
    let mut rem2 = 0x8000_0000u32 - quot2 * abs_div;
    loop {
        shift_p += 1;
        quot1 <<= 1;
        rem1 <<= 1;
        if rem1 >= anc {
            quot1 += 1;
            rem1 -= anc;
        }
        quot2 <<= 1;
        rem2 <<= 1;
        if rem2 >= abs_div {
            quot2 += 1;
            rem2 -= abs_div;
        }
        let delta = abs_div - rem2;
        if quot1 < delta || (quot1 == delta && rem1 == 0) {
            continue;
        }
        break;
    }
    let mut magic_u32 = quot2 + 1;
    if divisor < 0 {
        magic_u32 = magic_u32.wrapping_neg();
    }
    (magic_u32 as i32, shift_p - 32)
}

#[derive(Clone, Copy)]
enum SyncAtomicKind {
    Int8,
    UInt8,
    Bool,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Int64,
    UInt64,
    Float32,
    Float64,
    Ref,
}

fn parse_sync_symbol<'a>(sym_name: &'a str, class_prefix: &str) -> Option<(&'a str, &'a str)> {
    let clean = sym_name.split(['(', '/']).next().unwrap_or(sym_name);
    let prefix_pos = clean.find(class_prefix)?;
    if prefix_pos > 0 && !clean[..prefix_pos].ends_with("::") {
        return None;
    }
    let after_prefix = &clean[prefix_pos + class_prefix.len()..];
    if !after_prefix.starts_with('<') {
        return None;
    }
    let mut depth: usize = 0;
    let mut close_idx: Option<usize> = None;
    for (idx, ch_val) in after_prefix.char_indices() {
        match ch_val {
            '<' => depth += 1,
            '>' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    close_idx = Some(idx);
                    break;
                }
            }
            _ => {}
        }
    }
    let close_pos = close_idx?;
    let type_arg = after_prefix[1..close_pos].trim();
    let method_part = after_prefix[close_pos + 1..].strip_prefix("::")?;
    Some((type_arg, method_part))
}

fn infer_sync_call_symbol_return_type(sym_name: &str) -> Option<RegType> {
    if let Some((type_arg, method_name)) = parse_sync_symbol(sym_name, "Atomic") {
        if method_name == "native_compare_exchange" {
            return Some(RegType::I32);
        }
        if matches!(
            method_name,
            "native_load"
                | "native_exchange"
                | "native_fetch_add"
                | "native_fetch_sub"
                | "native_fetch_and"
                | "native_fetch_or"
                | "native_fetch_xor"
        ) {
            return classify_atomic_type_arg(type_arg).map(|kind| match kind {
                SyncAtomicKind::Int64 | SyncAtomicKind::UInt64 => RegType::I64,
                SyncAtomicKind::Float32 | SyncAtomicKind::Float64 => RegType::F64,
                SyncAtomicKind::Ref => RegType::Ref,
                _ => RegType::I32,
            });
        }
    }
    if let Some((_, method_name)) = parse_sync_symbol(sym_name, "Mutex")
        && matches!(
            method_name,
            "native_try_read_lock"
                | "native_try_read_lock_for"
                | "native_try_write_lock"
                | "native_try_write_lock_for"
                | "native_is_poisoned"
        )
    {
        return Some(RegType::I32);
    }
    None
}

fn infer_sync_call_symbol_returns_bool(sym_name: &str) -> bool {
    if let Some((type_arg, method_name)) = parse_sync_symbol(sym_name, "Atomic") {
        if method_name == "native_compare_exchange" {
            return true;
        }
        if matches!(method_name, "native_load" | "native_exchange") {
            return matches!(
                classify_atomic_type_arg(type_arg),
                Some(SyncAtomicKind::Bool)
            );
        }
    }
    if let Some((_, method_name)) = parse_sync_symbol(sym_name, "Mutex")
        && matches!(
            method_name,
            "native_try_read_lock"
                | "native_try_read_lock_for"
                | "native_try_write_lock"
                | "native_try_write_lock_for"
                | "native_is_poisoned"
        )
    {
        return true;
    }
    false
}

fn classify_atomic_type_arg(type_arg: &str) -> Option<SyncAtomicKind> {
    match type_arg {
        "int8" => Some(SyncAtomicKind::Int8),
        "uint8" => Some(SyncAtomicKind::UInt8),
        "bool" => Some(SyncAtomicKind::Bool),
        "int16" => Some(SyncAtomicKind::Int16),
        "uint16" => Some(SyncAtomicKind::UInt16),
        "int32" => Some(SyncAtomicKind::Int32),
        "uint32" => Some(SyncAtomicKind::UInt32),
        "int64" => Some(SyncAtomicKind::Int64),
        "uint64" => Some(SyncAtomicKind::UInt64),
        "float32" => Some(SyncAtomicKind::Float32),
        "float64" => Some(SyncAtomicKind::Float64),
        "char" => None,
        _ => Some(SyncAtomicKind::Ref),
    }
}

fn decode_loaded_atomic_to_reg(
    builder: &mut FunctionBuilder<'_>,
    kind: SyncAtomicKind,
    raw_loaded: ClifVal,
) -> (RegType, ClifVal) {
    match kind {
        SyncAtomicKind::Int8 => (RegType::I32, builder.ins().sextend(types::I32, raw_loaded)),
        SyncAtomicKind::UInt8 => (RegType::I32, builder.ins().uextend(types::I32, raw_loaded)),
        SyncAtomicKind::Bool => {
            let zero_i8 = builder.ins().iconst(types::I8, 0);
            let nonzero = builder.ins().icmp(IntCC::NotEqual, raw_loaded, zero_i8);
            (RegType::I32, builder.ins().uextend(types::I32, nonzero))
        }
        SyncAtomicKind::Int16 => (RegType::I32, builder.ins().sextend(types::I32, raw_loaded)),
        SyncAtomicKind::UInt16 => (RegType::I32, builder.ins().uextend(types::I32, raw_loaded)),
        SyncAtomicKind::Int32 | SyncAtomicKind::UInt32 => (RegType::I32, raw_loaded),
        SyncAtomicKind::Int64 | SyncAtomicKind::UInt64 => (RegType::I64, raw_loaded),
        SyncAtomicKind::Float32 => {
            let f32_val = builder
                .ins()
                .bitcast(types::F32, MemFlagsData::new(), raw_loaded);
            (RegType::F64, builder.ins().fpromote(types::F64, f32_val))
        }
        SyncAtomicKind::Float64 => (
            RegType::F64,
            builder
                .ins()
                .bitcast(types::F64, MemFlagsData::new(), raw_loaded),
        ),
        SyncAtomicKind::Ref => (RegType::Ref, raw_loaded),
    }
}

fn encode_reg_for_atomic(
    builder: &mut FunctionBuilder<'_>,
    kind: SyncAtomicKind,
    arg_reg: u16,
    arg_ty: RegType,
    vars: &VarTable,
) -> ClifVal {
    let raw_val = vars.use_val(builder, arg_reg, arg_ty);
    match kind {
        SyncAtomicKind::Int8 | SyncAtomicKind::UInt8 => builder.ins().ireduce(types::I8, raw_val),
        SyncAtomicKind::Bool => {
            // Normalize truthy integers (e.g. 2 or 256) to canonical {0, 1} I8 so
            // Atomic<bool> compare_exchange(true, ...) matches interpreter semantics.
            builder.ins().icmp_imm_s(IntCC::NotEqual, raw_val, 0)
        }
        SyncAtomicKind::Int16 | SyncAtomicKind::UInt16 => {
            builder.ins().ireduce(types::I16, raw_val)
        }
        SyncAtomicKind::Int32 | SyncAtomicKind::UInt32 => {
            if arg_ty == RegType::I64 {
                builder.ins().ireduce(types::I32, raw_val)
            } else {
                raw_val
            }
        }
        SyncAtomicKind::Int64 | SyncAtomicKind::UInt64 => {
            if arg_ty == RegType::I32 {
                builder.ins().sextend(types::I64, raw_val)
            } else {
                raw_val
            }
        }
        SyncAtomicKind::Float32 => {
            let f32_val = builder.ins().fdemote(types::F32, raw_val);
            builder
                .ins()
                .bitcast(types::I32, MemFlagsData::new(), f32_val)
        }
        SyncAtomicKind::Float64 => builder
            .ins()
            .bitcast(types::I64, MemFlagsData::new(), raw_val),
        SyncAtomicKind::Ref => raw_val,
    }
}

fn atomic_clif_type(kind: SyncAtomicKind) -> types::Type {
    match kind {
        SyncAtomicKind::Int8 | SyncAtomicKind::UInt8 | SyncAtomicKind::Bool => types::I8,
        SyncAtomicKind::Int16 | SyncAtomicKind::UInt16 => types::I16,
        SyncAtomicKind::Int32 | SyncAtomicKind::UInt32 | SyncAtomicKind::Float32 => types::I32,
        SyncAtomicKind::Int64
        | SyncAtomicKind::UInt64
        | SyncAtomicKind::Float64
        | SyncAtomicKind::Ref => types::I64,
    }
}

fn emit_spin_lock_acquire(
    builder: &mut FunctionBuilder<'_>,
    lock_ptr: ClifVal,
    rt_acquire_spin_lock_slow: cranelift_codegen::ir::FuncRef,
    after_block: Block,
) {
    let slow_block = builder.create_block();
    let zero_i32 = builder.ins().iconst(types::I32, 0);
    let one_i32 = builder.ins().iconst(types::I32, 1);
    let prev = builder
        .ins()
        .atomic_cas(MemFlagsData::trusted(), lock_ptr, zero_i32, one_i32);
    let acquired = builder.ins().icmp(IntCC::Equal, prev, zero_i32);
    builder
        .ins()
        .brif(acquired, after_block, &[], slow_block, &[]);

    builder.switch_to_block(slow_block);
    builder.seal_block(slow_block);
    builder.ins().call(rt_acquire_spin_lock_slow, &[lock_ptr]);
    builder.ins().jump(after_block, &[]);

    builder.switch_to_block(after_block);
    builder.seal_block(after_block);
}

fn try_emit_jit_intrinsic(
    builder: &mut FunctionBuilder<'_>,
    intrinsic: crate::context::JitIntrinsic,
    arg_base: usize,
    arg_count: usize,
    call_dst: usize,
    vars: &VarTable,
    inst_ty: InstTypeInfo,
) -> bool {
    use crate::context::JitIntrinsic;

    match intrinsic {
        JitIntrinsic::SqrtF64
        | JitIntrinsic::FloorF64
        | JitIntrinsic::CeilF64
        | JitIntrinsic::TruncF64
        | JitIntrinsic::RoundF64
        | JitIntrinsic::ToRadiansF64
        | JitIntrinsic::ToDegreesF64 => {
            if arg_count != 1
                || inst_ty.call_args[0] != Some(RegType::F64)
                || inst_ty.dst_ty != Some(RegType::F64)
            {
                return false;
            }
            let arg_val = vars.use_val(builder, arg_base as u16, RegType::F64);
            let res_val = match intrinsic {
                JitIntrinsic::SqrtF64 => builder.ins().sqrt(arg_val),
                JitIntrinsic::FloorF64 => builder.ins().floor(arg_val),
                JitIntrinsic::CeilF64 => builder.ins().ceil(arg_val),
                JitIntrinsic::TruncF64 => builder.ins().trunc(arg_val),
                JitIntrinsic::RoundF64 => builder.ins().nearest(arg_val),
                JitIntrinsic::ToRadiansF64 => {
                    let scale = builder.ins().f64const(std::f64::consts::PI / 180.0);
                    builder.ins().fmul(arg_val, scale)
                }
                JitIntrinsic::ToDegreesF64 => {
                    let scale = builder.ins().f64const(180.0 / std::f64::consts::PI);
                    builder.ins().fmul(arg_val, scale)
                }
                _ => return false,
            };
            vars.def(builder, call_dst as u16, RegType::F64, res_val);
            true
        }
        JitIntrinsic::CopySignF64 => {
            if arg_count != 2
                || inst_ty.call_args[0] != Some(RegType::F64)
                || inst_ty.call_args[1] != Some(RegType::F64)
                || inst_ty.dst_ty != Some(RegType::F64)
            {
                return false;
            }
            let lhs_val = vars.use_val(builder, arg_base as u16, RegType::F64);
            let rhs_val = vars.use_val(builder, (arg_base + 1) as u16, RegType::F64);
            let res_val = builder.ins().fcopysign(lhs_val, rhs_val);
            vars.def(builder, call_dst as u16, RegType::F64, res_val);
            true
        }
        JitIntrinsic::Abs => {
            if arg_count != 1 {
                return false;
            }
            if inst_ty.call_args[0] == Some(RegType::F64) && inst_ty.dst_ty == Some(RegType::F64) {
                let arg_val = vars.use_val(builder, arg_base as u16, RegType::F64);
                let res_val = builder.ins().fabs(arg_val);
                vars.def(builder, call_dst as u16, RegType::F64, res_val);
                return true;
            }
            if let Some(int_ty @ (RegType::I32 | RegType::I64)) = inst_ty.call_args[0]
                && inst_ty.dst_ty == Some(int_ty)
            {
                let arg_val = vars.use_val(builder, arg_base as u16, int_ty);
                let is_neg = builder.ins().icmp_imm_s(IntCC::SignedLessThan, arg_val, 0);
                let neg_val = builder.ins().ineg(arg_val);
                let res_val = builder.ins().select(is_neg, neg_val, arg_val);
                vars.def(builder, call_dst as u16, int_ty, res_val);
                return true;
            }
            false
        }
        JitIntrinsic::Sign => {
            if arg_count != 1 || inst_ty.dst_ty != inst_ty.call_args[0] {
                return false;
            }
            match inst_ty.call_args[0] {
                Some(RegType::F64) => {
                    let arg_val = vars.use_val(builder, arg_base as u16, RegType::F64);
                    let zero_f = builder.ins().f64const(0.0);
                    let pos_f = builder.ins().f64const(1.0);
                    let neg_f = builder.ins().f64const(-1.0);
                    let is_pos = builder.ins().fcmp(FloatCC::GreaterThan, arg_val, zero_f);
                    let is_neg = builder.ins().fcmp(FloatCC::LessThan, arg_val, zero_f);
                    let neg_or_zero = builder.ins().select(is_neg, neg_f, zero_f);
                    let res_val = builder.ins().select(is_pos, pos_f, neg_or_zero);
                    vars.def(builder, call_dst as u16, RegType::F64, res_val);
                    true
                }
                Some(int_ty @ (RegType::I32 | RegType::I64)) => {
                    let clif_ty = reg_type_to_clif(int_ty);
                    let arg_val = vars.use_val(builder, arg_base as u16, int_ty);
                    let zero_i = builder.ins().iconst(clif_ty, 0);
                    let pos_i = builder.ins().iconst(clif_ty, 1);
                    let neg_i = builder.ins().iconst(clif_ty, -1);
                    let is_pos = builder
                        .ins()
                        .icmp_imm_s(IntCC::SignedGreaterThan, arg_val, 0);
                    let is_neg = builder.ins().icmp_imm_s(IntCC::SignedLessThan, arg_val, 0);
                    let neg_or_zero = builder.ins().select(is_neg, neg_i, zero_i);
                    let res_val = builder.ins().select(is_pos, pos_i, neg_or_zero);
                    vars.def(builder, call_dst as u16, int_ty, res_val);
                    true
                }
                _ => false,
            }
        }
        JitIntrinsic::Min | JitIntrinsic::Max => {
            if arg_count != 2 || inst_ty.call_args[0] != inst_ty.call_args[1] {
                return false;
            }
            if inst_ty.call_args[0] == Some(RegType::F64) && inst_ty.dst_ty == Some(RegType::F64) {
                let lhs_val = vars.use_val(builder, arg_base as u16, RegType::F64);
                let rhs_val = vars.use_val(builder, (arg_base + 1) as u16, RegType::F64);
                let res_val = if intrinsic == JitIntrinsic::Min {
                    builder.ins().fmin(lhs_val, rhs_val)
                } else {
                    builder.ins().fmax(lhs_val, rhs_val)
                };
                vars.def(builder, call_dst as u16, RegType::F64, res_val);
                return true;
            }
            if let Some(int_ty @ (RegType::I32 | RegType::I64)) = inst_ty.call_args[0]
                && inst_ty.dst_ty == Some(int_ty)
            {
                let lhs_val = vars.use_val(builder, arg_base as u16, int_ty);
                let rhs_val = vars.use_val(builder, (arg_base + 1) as u16, int_ty);
                let cond = if intrinsic == JitIntrinsic::Min {
                    IntCC::SignedLessThan
                } else {
                    IntCC::SignedGreaterThan
                };
                let pick_lhs = builder.ins().icmp(cond, lhs_val, rhs_val);
                let res_val = builder.ins().select(pick_lhs, lhs_val, rhs_val);
                vars.def(builder, call_dst as u16, int_ty, res_val);
                return true;
            }
            false
        }
        JitIntrinsic::Clamp => {
            if arg_count != 3
                || inst_ty.call_args[0] != inst_ty.call_args[1]
                || inst_ty.call_args[0] != inst_ty.call_args[2]
                || inst_ty.dst_ty != inst_ty.call_args[0]
            {
                return false;
            }
            match inst_ty.call_args[0] {
                Some(RegType::F64) => {
                    let val = vars.use_val(builder, arg_base as u16, RegType::F64);
                    let lo = vars.use_val(builder, (arg_base + 1) as u16, RegType::F64);
                    let hi = vars.use_val(builder, (arg_base + 2) as u16, RegType::F64);
                    let clamped_lo = builder.ins().fmax(val, lo);
                    let res_val = builder.ins().fmin(clamped_lo, hi);
                    vars.def(builder, call_dst as u16, RegType::F64, res_val);
                    true
                }
                Some(int_ty @ (RegType::I32 | RegType::I64)) => {
                    let val = vars.use_val(builder, arg_base as u16, int_ty);
                    let lo = vars.use_val(builder, (arg_base + 1) as u16, int_ty);
                    let hi = vars.use_val(builder, (arg_base + 2) as u16, int_ty);
                    let lt_lo = builder.ins().icmp(IntCC::SignedLessThan, val, lo);
                    let after_lo = builder.ins().select(lt_lo, lo, val);
                    let gt_hi = builder.ins().icmp(IntCC::SignedGreaterThan, after_lo, hi);
                    let res_val = builder.ins().select(gt_hi, hi, after_lo);
                    vars.def(builder, call_dst as u16, int_ty, res_val);
                    true
                }
                _ => false,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn try_emit_direct_native_call(
    builder: &mut FunctionBuilder<'_>,
    call_conv: cranelift_codegen::isa::CallConv,
    context: &crate::context::RuntimeContext,
    target_binary_id: usize,
    sym_name: &str,
    rt_prepare_cabi_call_ref: cranelift_codegen::ir::FuncRef,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    arg_base: usize,
    arg_count: usize,
    call_dst: usize,
    is_tail: bool,
    vars: &VarTable,
    _inst_ty: InstTypeInfo,
    unwind_blk: cranelift_codegen::ir::Block,
) -> bool {
    // 3B. Unboxed scalar/void/Ref C-ABI fast path (zero SolixCValue boxing)
    let is_qualified = sym_name.contains("::") || sym_name.contains('.');
    if let Some((fn_ptr_addr, unboxed_sig)) = context.native_registry.resolve_unboxed_c_for_binary(
        target_binary_id,
        sym_name,
        !sym_name.is_empty() && !is_qualified,
    ) && arg_count <= crate::vm::jit::MAX_JIT_CALL_ARGS
    {
        use crate::native::UnboxedAbiType;
        use crate::vm::jit::JitContext;
        use cranelift_codegen::ir::{AbiParam, Signature};

        let expected_solix_args = unboxed_sig.params.len()
            + usize::from(unboxed_sig.passes_this_ref && unboxed_sig.is_instance);
        if arg_count != expected_solix_args {
            return false;
        }
        for &abi_ty in &unboxed_sig.params {
            if abi_ty == UnboxedAbiType::Void {
                return false;
            }
        }

        let mut clif_sig = Signature::new(call_conv);
        let mut call_args = Vec::with_capacity(
            arg_count
                + usize::from(unboxed_sig.takes_vm_ctx)
                + usize::from(unboxed_sig.passes_this_ref),
        );
        if unboxed_sig.takes_vm_ctx {
            let c_ctx_off = std::mem::offset_of!(JitContext, c_vm_context_ptr) as i32;
            let alloc_cnt_off = std::mem::offset_of!(JitContext, jit_alloc_count) as i32;
            let cached_c_ctx = builder
                .ins()
                .load(ptr_ty, MemFlagsData::new(), ctx_ptr, c_ctx_off);
            let cur_alloc_cnt =
                builder
                    .ins()
                    .load(types::I64, MemFlagsData::new(), ctx_ptr, alloc_cnt_off);
            let has_c_ctx = builder.ins().icmp_imm_s(IntCC::NotEqual, cached_c_ctx, 0);
            let no_pending_alloc = builder.ins().icmp_imm_s(IntCC::Equal, cur_alloc_cnt, 0);
            let fast_ready = builder.ins().band(has_c_ctx, no_pending_alloc);

            let prep_blk = builder.create_block();
            let ready_blk = builder.create_block();
            builder.append_block_param(ready_blk, ptr_ty);
            builder.ins().brif(
                fast_ready,
                ready_blk,
                &[BlockArg::Value(cached_c_ctx)],
                prep_blk,
                &[],
            );

            builder.switch_to_block(prep_blk);
            let prep_call = builder.ins().call(rt_prepare_cabi_call_ref, &[ctx_ptr]);
            let prepared_c_ctx = builder.inst_results(prep_call)[0];
            builder
                .ins()
                .jump(ready_blk, &[BlockArg::Value(prepared_c_ctx)]);

            builder.switch_to_block(ready_blk);
            let vm_ctx_arg = builder.block_params(ready_blk)[0];
            clif_sig.params.push(AbiParam::new(ptr_ty));
            call_args.push(vm_ctx_arg);
        }

        let mut solix_arg_offset = 0usize;
        if unboxed_sig.passes_this_ref {
            clif_sig.params.push(AbiParam::new(types::I32));
            let this_val = if unboxed_sig.is_instance {
                solix_arg_offset = 1;
                vars.use_val(builder, arg_base as u16, RegType::Ref)
            } else {
                builder.ins().iconst(types::I32, 0)
            };
            call_args.push(this_val);
        }

        for (param_idx, &abi_ty) in unboxed_sig.params.iter().enumerate() {
            let src_reg = (arg_base + solix_arg_offset + param_idx) as u16;
            match abi_ty {
                UnboxedAbiType::Void => return false,
                UnboxedAbiType::Bool => {
                    clif_sig.params.push(AbiParam::new(types::I8));
                    let raw_bool = vars.use_val(builder, src_reg, RegType::I32);
                    let nonzero = builder.ins().icmp_imm_s(IntCC::NotEqual, raw_bool, 0);
                    call_args.push(builder.ins().uextend(types::I8, nonzero));
                }
                UnboxedAbiType::I32 => {
                    clif_sig.params.push(AbiParam::new(types::I32));
                    call_args.push(vars.use_val(builder, src_reg, RegType::I32));
                }
                UnboxedAbiType::I64 => {
                    clif_sig.params.push(AbiParam::new(types::I64));
                    call_args.push(vars.use_val(builder, src_reg, RegType::I64));
                }
                UnboxedAbiType::F32 => {
                    clif_sig.params.push(AbiParam::new(types::F32));
                    let f64_val = vars.use_val(builder, src_reg, RegType::F64);
                    call_args.push(builder.ins().fdemote(types::F32, f64_val));
                }
                UnboxedAbiType::F64 => {
                    clif_sig.params.push(AbiParam::new(types::F64));
                    call_args.push(vars.use_val(builder, src_reg, RegType::F64));
                }
                UnboxedAbiType::Ref => {
                    clif_sig.params.push(AbiParam::new(types::I32));
                    call_args.push(vars.use_val(builder, src_reg, RegType::Ref));
                }
                UnboxedAbiType::Any => {
                    clif_sig.params.push(AbiParam::new(types::I64));
                    let arg_slot = solix_arg_offset + param_idx;
                    let arg_ty = _inst_ty
                        .call_args
                        .get(arg_slot)
                        .copied()
                        .flatten()
                        .unwrap_or(RegType::Boxed);
                    let is_bool_arg = arg_ty == RegType::I32
                        && arg_slot < 32
                        && (_inst_ty.bool_args & (1u32 << arg_slot)) != 0;
                    let typed_val = vars.use_val(builder, src_reg, arg_ty);
                    call_args.push(emit_box_value(
                        builder,
                        typed_val,
                        arg_ty,
                        is_bool_arg,
                        vars.rt_box_i64,
                    ));
                }
            }
        }
        match unboxed_sig.ret {
            UnboxedAbiType::Void => {}
            UnboxedAbiType::Bool => {
                clif_sig.returns.push(AbiParam::new(types::I8));
            }
            UnboxedAbiType::I32 | UnboxedAbiType::Ref => {
                clif_sig.returns.push(AbiParam::new(types::I32));
            }
            UnboxedAbiType::I64 | UnboxedAbiType::Any => {
                clif_sig.returns.push(AbiParam::new(types::I64));
            }
            UnboxedAbiType::F32 => clif_sig.returns.push(AbiParam::new(types::F32)),
            UnboxedAbiType::F64 => clif_sig.returns.push(AbiParam::new(types::F64)),
        }

        let sig_ref = builder.import_signature(clif_sig);
        let target_ptr = builder.ins().iconst(ptr_ty, fn_ptr_addr as i64);
        let call = builder.ins().call_indirect(sig_ref, target_ptr, &call_args);
        if unboxed_sig.takes_vm_ctx {
            let boxed_ret = match unboxed_sig.ret {
                UnboxedAbiType::Ref => {
                    let res_val = builder.inst_results(call)[0];
                    let ext = builder.ins().uextend(types::I64, res_val);
                    let tag = builder
                        .ins()
                        .iconst(types::I64, crate::value::Value::TAG_REF as i64);
                    let zero = builder.ins().iconst(types::I64, 0);
                    let is_null = builder.ins().icmp_imm_s(IntCC::Equal, res_val, 0);
                    let tagged = builder.ins().bor(tag, ext);
                    builder.ins().select(is_null, zero, tagged)
                }
                UnboxedAbiType::Any => builder.inst_results(call)[0],
                _ => builder.ins().iconst(types::I64, 0),
            };
            builder
                .ins()
                .call(vars.rt_drain_pending_native_error, &[ctx_ptr, boxed_ret]);
            emit_trap_return_check(builder, ctx_ptr, unwind_blk);
        }
        let tail_raw = match unboxed_sig.ret {
            UnboxedAbiType::Void => {
                if !is_tail {
                    vars.clear_ref_if_present(builder, call_dst as u16);
                }
                builder.ins().iconst(types::I64, 0)
            }
            UnboxedAbiType::Bool => {
                let raw_i8 = builder.inst_results(call)[0];
                let non_zero = builder.ins().icmp_imm_s(IntCC::NotEqual, raw_i8, 0);
                let norm_i32 = builder.ins().uextend(types::I32, non_zero);
                if !is_tail {
                    vars.def_bool(builder, call_dst as u16, norm_i32);
                }
                encode_raw_word(builder, norm_i32, RegType::I32)
            }
            UnboxedAbiType::I32 => {
                let res_val = builder.inst_results(call)[0];
                if !is_tail {
                    vars.def(builder, call_dst as u16, RegType::I32, res_val);
                }
                encode_raw_word(builder, res_val, RegType::I32)
            }
            UnboxedAbiType::I64 => {
                let res_val = builder.inst_results(call)[0];
                if !is_tail {
                    vars.def(builder, call_dst as u16, RegType::I64, res_val);
                }
                encode_raw_word(builder, res_val, RegType::I64)
            }
            UnboxedAbiType::F32 => {
                let f32_val = builder.inst_results(call)[0];
                let f64_val = builder.ins().fpromote(types::F64, f32_val);
                if !is_tail {
                    vars.def(builder, call_dst as u16, RegType::F64, f64_val);
                }
                encode_raw_word(builder, f64_val, RegType::F64)
            }
            UnboxedAbiType::F64 => {
                let res_val = builder.inst_results(call)[0];
                if !is_tail {
                    vars.def(builder, call_dst as u16, RegType::F64, res_val);
                }
                encode_raw_word(builder, res_val, RegType::F64)
            }
            UnboxedAbiType::Ref => {
                let res_val = builder.inst_results(call)[0];
                if !is_tail {
                    vars.def(builder, call_dst as u16, RegType::Ref, res_val);
                }
                encode_raw_word(builder, res_val, RegType::Ref)
            }
            UnboxedAbiType::Any => {
                let res_val = builder.inst_results(call)[0];
                if !is_tail {
                    if vars.is_boxed(call_dst as u16) {
                        vars.def(builder, call_dst as u16, RegType::Boxed, res_val);
                    } else if let Some(dst_ty) = _inst_ty.dst_ty {
                        let unboxed = emit_unbox_value(
                            builder,
                            ctx_ptr,
                            res_val,
                            dst_ty,
                            vars.rt_trap_type_mismatch,
                            unwind_blk,
                        );
                        vars.def(builder, call_dst as u16, dst_ty, unboxed);
                    }
                }
                res_val
            }
        };
        if is_tail {
            builder.ins().return_(&[tail_raw]);
        }
        return true;
    }

    false
}

#[allow(clippy::too_many_arguments)]
fn try_emit_sync_call_symbol(
    builder: &mut FunctionBuilder<'_>,
    opt_state: &mut BlockOptState,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    sym_name: &str,
    binary_id: u32,
    sym_idx: u32,
    arg_base: usize,
    arg_count: usize,
    call_dst: usize,
    is_dst_used: bool,
    vars: &VarTable,
    inst_ty: InstTypeInfo,
    rt_trap_null_ref: cranelift_codegen::ir::FuncRef,
    rt_inc_ref: cranelift_codegen::ir::FuncRef,
    rt_dec_ref: cranelift_codegen::ir::FuncRef,
    rt_acquire_spin_lock_slow: cranelift_codegen::ir::FuncRef,
    rt_call_symbol_slow_ref: cranelift_codegen::ir::FuncRef,
) -> bool {
    if let Some((type_arg, method_name)) = parse_sync_symbol(sym_name, "Atomic") {
        let Some(kind) = classify_atomic_type_arg(type_arg) else {
            return false;
        };
        let is_handled = match method_name {
            "native_load" => arg_count == 1,
            "native_store" | "native_exchange" => arg_count == 2,
            "native_compare_exchange" => arg_count == 3,
            "native_fetch_add" | "native_fetch_sub" | "native_fetch_and" | "native_fetch_or"
            | "native_fetch_xor" => {
                arg_count == 2
                    && !matches!(
                        kind,
                        SyncAtomicKind::Float32 | SyncAtomicKind::Float64 | SyncAtomicKind::Bool
                    )
            }
            _ => false,
        };
        if !is_handled {
            return false;
        }
        let obj_reg = arg_base as u16;
        let obj_val = vars.use_val(builder, obj_reg, RegType::Ref);
        opt_state.ensure_non_null(builder, ctx_ptr, obj_reg, obj_val, rt_trap_null_ref);
        let heap_base = opt_state.get_heap_base(builder, ctx_ptr, ptr_ty);
        let obj_ext = builder.ins().uextend(ptr_ty, obj_val);
        let obj_ptr = builder.ins().iadd(heap_base, obj_ext);
        let lock_ptr = builder.ins().iadd_imm_s(obj_ptr, 8);
        let val_ptr = builder.ins().iadd_imm_s(obj_ptr, 16);

        if matches!(kind, SyncAtomicKind::Ref) {
            let arg1_non_ref = inst_ty.call_args[1].is_some_and(|ty| ty != RegType::Ref);
            let dst_non_ref = inst_ty.dst_ty.is_some_and(|ty| ty != RegType::Ref);
            if arg1_non_ref
                || (matches!(method_name, "native_load" | "native_exchange") && dst_non_ref)
            {
                return false;
            }
            match method_name {
                "native_load" if arg_count == 1 => {
                    let locked_blk = builder.create_block();
                    emit_spin_lock_acquire(
                        builder,
                        lock_ptr,
                        rt_acquire_spin_lock_slow,
                        locked_blk,
                    );
                    let raw_i64 =
                        builder
                            .ins()
                            .load(types::I64, MemFlagsData::trusted(), val_ptr, 0);
                    let child_addr = builder.ins().ireduce(types::I32, raw_i64);
                    if is_dst_used {
                        builder.ins().call(rt_inc_ref, &[ctx_ptr, child_addr]);
                    }
                    let zero_i32 = builder.ins().iconst(types::I32, 0);
                    builder
                        .ins()
                        .atomic_store(MemFlagsData::trusted(), zero_i32, lock_ptr);
                    if is_dst_used {
                        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
                        vars.def(builder, call_dst as u16, RegType::Ref, child_addr);
                    }
                    opt_state.invalidate_heap();
                    return true;
                }
                "native_store" if arg_count == 2 => {
                    let desired_ty = inst_ty.call_args[1].unwrap_or(RegType::Ref);
                    let desired_addr = vars.use_val(builder, (arg_base + 1) as u16, desired_ty);
                    builder.ins().call(rt_inc_ref, &[ctx_ptr, desired_addr]);
                    emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
                    let locked_blk = builder.create_block();
                    emit_spin_lock_acquire(
                        builder,
                        lock_ptr,
                        rt_acquire_spin_lock_slow,
                        locked_blk,
                    );
                    let desired_i64 = encode_ref_addr_to_tagged_i64(builder, desired_addr);
                    let old_i64 = builder.ins().atomic_rmw(
                        types::I64,
                        MemFlagsData::trusted(),
                        AtomicRmwOp::Xchg,
                        val_ptr,
                        desired_i64,
                    );
                    let zero_i32 = builder.ins().iconst(types::I32, 0);
                    builder
                        .ins()
                        .atomic_store(MemFlagsData::trusted(), zero_i32, lock_ptr);
                    let old_addr = builder.ins().ireduce(types::I32, old_i64);
                    builder.ins().call(rt_dec_ref, &[ctx_ptr, old_addr]);
                    emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
                    opt_state.invalidate_heap();
                    return true;
                }
                "native_exchange" if arg_count == 2 => {
                    let desired_ty = inst_ty.call_args[1].unwrap_or(RegType::Ref);
                    let desired_addr = vars.use_val(builder, (arg_base + 1) as u16, desired_ty);
                    builder.ins().call(rt_inc_ref, &[ctx_ptr, desired_addr]);
                    emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
                    let locked_blk = builder.create_block();
                    emit_spin_lock_acquire(
                        builder,
                        lock_ptr,
                        rt_acquire_spin_lock_slow,
                        locked_blk,
                    );
                    let desired_i64 = encode_ref_addr_to_tagged_i64(builder, desired_addr);
                    let old_i64 = builder.ins().atomic_rmw(
                        types::I64,
                        MemFlagsData::trusted(),
                        AtomicRmwOp::Xchg,
                        val_ptr,
                        desired_i64,
                    );
                    let zero_i32 = builder.ins().iconst(types::I32, 0);
                    builder
                        .ins()
                        .atomic_store(MemFlagsData::trusted(), zero_i32, lock_ptr);
                    let old_addr = builder.ins().ireduce(types::I32, old_i64);
                    if is_dst_used {
                        vars.def(builder, call_dst as u16, RegType::Ref, old_addr);
                    } else {
                        builder.ins().call(rt_dec_ref, &[ctx_ptr, old_addr]);
                        emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
                    }
                    opt_state.invalidate_heap();
                    return true;
                }
                "native_compare_exchange" if arg_count == 3 => {
                    let exp_ty = inst_ty.call_args[1].unwrap_or(RegType::Ref);
                    let des_ty = inst_ty.call_args[2].unwrap_or(RegType::Ref);
                    let expected_addr = vars.use_val(builder, (arg_base + 1) as u16, exp_ty);
                    let desired_addr = vars.use_val(builder, (arg_base + 2) as u16, des_ty);

                    let locked_blk = builder.create_block();
                    let match_blk = builder.create_block();
                    let inc_trap_blk = builder.create_block();
                    let inc_ok_blk = builder.create_block();
                    let miss_blk = builder.create_block();
                    let merge_blk = builder.create_block();
                    merge_blk_add_param(builder, merge_blk, types::I32);

                    emit_spin_lock_acquire(
                        builder,
                        lock_ptr,
                        rt_acquire_spin_lock_slow,
                        locked_blk,
                    );
                    let cur_i64 =
                        builder
                            .ins()
                            .load(types::I64, MemFlagsData::trusted(), val_ptr, 0);
                    let cur_addr = builder.ins().ireduce(types::I32, cur_i64);
                    let is_eq = builder.ins().icmp(IntCC::Equal, cur_addr, expected_addr);
                    builder.ins().brif(is_eq, match_blk, &[], miss_blk, &[]);

                    builder.switch_to_block(match_blk);
                    builder.seal_block(match_blk);
                    builder.ins().call(rt_inc_ref, &[ctx_ptr, desired_addr]);
                    let trap_off =
                        std::mem::offset_of!(crate::vm::jit::JitContext, has_trap) as i32;
                    let has_trap =
                        builder
                            .ins()
                            .load(types::I8, MemFlagsData::new(), ctx_ptr, trap_off);
                    let is_inc_trap = builder.ins().icmp_imm_s(IntCC::NotEqual, has_trap, 0);
                    builder
                        .ins()
                        .brif(is_inc_trap, inc_trap_blk, &[], inc_ok_blk, &[]);

                    builder.switch_to_block(inc_trap_blk);
                    builder.seal_block(inc_trap_blk);
                    let zero_trap = builder.ins().iconst(types::I32, 0);
                    builder
                        .ins()
                        .atomic_store(MemFlagsData::trusted(), zero_trap, lock_ptr);
                    builder.ins().jump(opt_state.unwind_blk, &[]);

                    builder.switch_to_block(inc_ok_blk);
                    builder.seal_block(inc_ok_blk);
                    let desired_i64 = encode_ref_addr_to_tagged_i64(builder, desired_addr);
                    builder
                        .ins()
                        .store(MemFlagsData::trusted(), desired_i64, val_ptr, 0);
                    let zero_match = builder.ins().iconst(types::I32, 0);
                    builder
                        .ins()
                        .atomic_store(MemFlagsData::trusted(), zero_match, lock_ptr);
                    builder.ins().call(rt_dec_ref, &[ctx_ptr, cur_addr]);
                    emit_trap_return_check(builder, ctx_ptr, opt_state.unwind_blk);
                    let one_bool = builder.ins().iconst(types::I32, 1);
                    builder.ins().jump(merge_blk, &[BlockArg::Value(one_bool)]);

                    builder.switch_to_block(miss_blk);
                    builder.seal_block(miss_blk);
                    let zero_miss = builder.ins().iconst(types::I32, 0);
                    builder
                        .ins()
                        .atomic_store(MemFlagsData::trusted(), zero_miss, lock_ptr);
                    let zero_bool = builder.ins().iconst(types::I32, 0);
                    builder.ins().jump(merge_blk, &[BlockArg::Value(zero_bool)]);

                    builder.switch_to_block(merge_blk);
                    builder.seal_block(merge_blk);
                    if is_dst_used {
                        let swapped = builder.block_params(merge_blk)[0];
                        vars.def_bool(builder, call_dst as u16, swapped);
                    }
                    opt_state.invalidate_heap();
                    return true;
                }
                _ => return false,
            }
        }

        // Primitive Atomic<T> fast paths.
        let clif_ty = atomic_clif_type(kind);
        match method_name {
            "native_load" if arg_count == 1 => {
                let loaded = builder
                    .ins()
                    .atomic_load(clif_ty, MemFlagsData::trusted(), val_ptr);
                let (dst_ty, dst_val) = decode_loaded_atomic_to_reg(builder, kind, loaded);
                if is_dst_used {
                    if matches!(kind, SyncAtomicKind::Bool) {
                        vars.def_bool(builder, call_dst as u16, dst_val);
                    } else {
                        vars.def(builder, call_dst as u16, dst_ty, dst_val);
                    }
                }
                opt_state.invalidate_heap();
                return true;
            }
            "native_store" if arg_count == 2 => {
                let arg_ty = inst_ty.call_args[1].unwrap_or(RegType::I64);
                let raw_store =
                    encode_reg_for_atomic(builder, kind, (arg_base + 1) as u16, arg_ty, vars);
                builder
                    .ins()
                    .atomic_store(MemFlagsData::trusted(), raw_store, val_ptr);
                opt_state.invalidate_heap();
                return true;
            }
            "native_exchange" if arg_count == 2 => {
                let arg_ty = inst_ty.call_args[1].unwrap_or(RegType::I64);
                let raw_store =
                    encode_reg_for_atomic(builder, kind, (arg_base + 1) as u16, arg_ty, vars);
                let prev = builder.ins().atomic_rmw(
                    clif_ty,
                    MemFlagsData::trusted(),
                    AtomicRmwOp::Xchg,
                    val_ptr,
                    raw_store,
                );
                let (dst_ty, dst_val) = decode_loaded_atomic_to_reg(builder, kind, prev);
                if is_dst_used {
                    if matches!(kind, SyncAtomicKind::Bool) {
                        vars.def_bool(builder, call_dst as u16, dst_val);
                    } else {
                        vars.def(builder, call_dst as u16, dst_ty, dst_val);
                    }
                }
                opt_state.invalidate_heap();
                return true;
            }
            "native_compare_exchange" if arg_count == 3 => {
                let exp_ty = inst_ty.call_args[1].unwrap_or(RegType::I64);
                let des_ty = inst_ty.call_args[2].unwrap_or(RegType::I64);
                let exp_bits =
                    encode_reg_for_atomic(builder, kind, (arg_base + 1) as u16, exp_ty, vars);
                let des_bits =
                    encode_reg_for_atomic(builder, kind, (arg_base + 2) as u16, des_ty, vars);
                let prev =
                    builder
                        .ins()
                        .atomic_cas(MemFlagsData::trusted(), val_ptr, exp_bits, des_bits);
                if is_dst_used {
                    let swapped = builder.ins().icmp(IntCC::Equal, prev, exp_bits);
                    let swapped_i32 = builder.ins().uextend(types::I32, swapped);
                    vars.def_bool(builder, call_dst as u16, swapped_i32);
                }
                opt_state.invalidate_heap();
                return true;
            }
            "native_fetch_add" | "native_fetch_sub" | "native_fetch_and" | "native_fetch_or"
            | "native_fetch_xor"
                if arg_count == 2
                    && !matches!(
                        kind,
                        SyncAtomicKind::Float32 | SyncAtomicKind::Float64 | SyncAtomicKind::Bool
                    ) =>
            {
                let rmw_op = match method_name {
                    "native_fetch_add" => AtomicRmwOp::Add,
                    "native_fetch_sub" => AtomicRmwOp::Sub,
                    "native_fetch_and" => AtomicRmwOp::And,
                    "native_fetch_or" => AtomicRmwOp::Or,
                    _ => AtomicRmwOp::Xor,
                };
                let arg_ty = inst_ty.call_args[1].unwrap_or(RegType::I64);
                let rhs = encode_reg_for_atomic(builder, kind, (arg_base + 1) as u16, arg_ty, vars);
                let prev = builder.ins().atomic_rmw(
                    clif_ty,
                    MemFlagsData::trusted(),
                    rmw_op,
                    val_ptr,
                    rhs,
                );
                let (dst_ty, dst_val) = decode_loaded_atomic_to_reg(builder, kind, prev);
                if is_dst_used {
                    vars.def(builder, call_dst as u16, dst_ty, dst_val);
                }
                opt_state.invalidate_heap();
                return true;
            }
            _ => return false,
        }
    }

    let mutex_parsed = parse_sync_symbol(sym_name, "Mutex")
        .or_else(|| parse_sync_symbol(sym_name, "WriteLock"))
        .or_else(|| parse_sync_symbol(sym_name, "ReadLock"));
    if let Some((_type_arg, method_name)) = mutex_parsed {
        let is_handled = match method_name {
            "native_write_lock" | "native_read_lock" => arg_count == 1,
            "native_write_unlock" => arg_count == 2,
            "native_read_unlock" => arg_count == 1,
            _ => false,
        };
        if !is_handled {
            return false;
        }
        let mutex_reg = arg_base as u16;
        let mutex_val = vars.use_val(builder, mutex_reg, RegType::Ref);
        opt_state.ensure_non_null(builder, ctx_ptr, mutex_reg, mutex_val, rt_trap_null_ref);
        let heap_base = opt_state.get_heap_base(builder, ctx_ptr, ptr_ty);
        let mutex_ext = builder.ins().uextend(ptr_ty, mutex_val);
        let mutex_ptr = builder.ins().iadd(heap_base, mutex_ext);
        let state_ptr = builder.ins().iadd_imm_s(mutex_ptr, 8);
        let owner_ptr = builder.ins().iadd_imm_s(mutex_ptr, 16);
        let tid_off = std::mem::offset_of!(crate::vm::jit::JitContext, current_thread_id) as i32;

        match method_name {
            "native_write_lock" if arg_count == 1 => {
                let fast_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let done_blk = builder.create_block();

                let zero_i32 = builder.ins().iconst(types::I32, 0);
                let writer_bit = builder
                    .ins()
                    .iconst(types::I32, i64::from(0x8000_0000u32 as i32));
                let prev = builder.ins().atomic_cas(
                    MemFlagsData::trusted(),
                    state_ptr,
                    zero_i32,
                    writer_bit,
                );
                let ok = builder.ins().icmp(IntCC::Equal, prev, zero_i32);
                builder.ins().brif(ok, fast_blk, &[], slow_blk, &[]);

                builder.switch_to_block(fast_blk);
                builder.seal_block(fast_blk);
                let tid = builder
                    .ins()
                    .load(types::I64, MemFlagsData::trusted(), ctx_ptr, tid_off);
                // Atomic store matches sync_builtins.rs owner_tid Release/Acquire protocol.
                builder
                    .ins()
                    .atomic_store(MemFlagsData::trusted(), tid, owner_ptr);
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(slow_blk);
                builder.seal_block(slow_blk);
                emit_slow_call_dispatch(
                    builder,
                    rt_call_symbol_slow_ref,
                    ctx_ptr,
                    ptr_ty,
                    Some(binary_id),
                    sym_idx,
                    None,
                    arg_base,
                    arg_count,
                    call_dst,
                    is_dst_used,
                    false,
                    vars,
                    inst_ty,
                    opt_state.unwind_blk,
                );
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(done_blk);
                builder.seal_block(done_blk);
                opt_state.invalidate_heap();
                return true;
            }
            "native_read_lock" if arg_count == 1 => {
                let try_cas_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let done_blk = builder.create_block();

                let cur = builder
                    .ins()
                    .atomic_load(types::I32, MemFlagsData::trusted(), state_ptr);
                // Fast path is valid only when WRITER_BIT/WAITER_BIT/POISON_BIT are clear
                // AND reader count is strictly below READER_MASK (0x1FFF_FFFF) so cur + 1
                // cannot overflow into POISON_BIT.
                let reader_mask_val = builder.ins().iconst(types::I32, 0x1FFF_FFFF_i64);
                let uncontended = builder
                    .ins()
                    .icmp(IntCC::UnsignedLessThan, cur, reader_mask_val);
                builder
                    .ins()
                    .brif(uncontended, try_cas_blk, &[], slow_blk, &[]);

                builder.switch_to_block(try_cas_blk);
                builder.seal_block(try_cas_blk);
                let next = builder.ins().iadd_imm_s(cur, 1);
                let prev = builder
                    .ins()
                    .atomic_cas(MemFlagsData::trusted(), state_ptr, cur, next);
                let ok = builder.ins().icmp(IntCC::Equal, prev, cur);
                builder.ins().brif(ok, done_blk, &[], slow_blk, &[]);

                builder.switch_to_block(slow_blk);
                builder.seal_block(slow_blk);
                emit_slow_call_dispatch(
                    builder,
                    rt_call_symbol_slow_ref,
                    ctx_ptr,
                    ptr_ty,
                    Some(binary_id),
                    sym_idx,
                    None,
                    arg_base,
                    arg_count,
                    call_dst,
                    is_dst_used,
                    false,
                    vars,
                    inst_ty,
                    opt_state.unwind_blk,
                );
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(done_blk);
                builder.seal_block(done_blk);
                opt_state.invalidate_heap();
                return true;
            }
            "native_write_unlock" if arg_count == 2 => {
                let check_owner_blk = builder.create_block();
                let try_cas_blk = builder.create_block();
                let restore_owner_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let done_blk = builder.create_block();

                let check_abort_ty = inst_ty
                    .call_args
                    .get(1)
                    .copied()
                    .flatten()
                    .unwrap_or(RegType::I32);
                let check_abort_val = vars.use_val(builder, (arg_base + 1) as u16, check_abort_ty);
                let check_abort_nonzero =
                    builder
                        .ins()
                        .icmp_imm_s(IntCC::NotEqual, check_abort_val, 0);
                let vm_ptr_off = std::mem::offset_of!(crate::vm::jit::JitContext, vm_ptr) as i32;
                let vm_ptr_val =
                    builder
                        .ins()
                        .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, vm_ptr_off);
                let pending_abort_off =
                    std::mem::offset_of!(crate::vm::engine::VirtualMachine, pending_abort) as i32;
                let pending_abort_val = builder.ins().load(
                    types::I8,
                    MemFlagsData::trusted(),
                    vm_ptr_val,
                    pending_abort_off,
                );
                let pending_abort_nonzero =
                    builder
                        .ins()
                        .icmp_imm_s(IntCC::NotEqual, pending_abort_val, 0);
                let should_poison = builder
                    .ins()
                    .band(check_abort_nonzero, pending_abort_nonzero);
                builder
                    .ins()
                    .brif(should_poison, slow_blk, &[], check_owner_blk, &[]);

                builder.switch_to_block(check_owner_blk);
                builder.seal_block(check_owner_blk);
                let owner =
                    builder
                        .ins()
                        .atomic_load(types::I64, MemFlagsData::trusted(), owner_ptr);
                let tid = builder
                    .ins()
                    .load(types::I64, MemFlagsData::trusted(), ctx_ptr, tid_off);
                let is_owner = builder.ins().icmp(IntCC::Equal, owner, tid);
                builder
                    .ins()
                    .brif(is_owner, try_cas_blk, &[], slow_blk, &[]);

                builder.switch_to_block(try_cas_blk);
                builder.seal_block(try_cas_blk);
                let zero_i64 = builder.ins().iconst(types::I64, 0);
                builder
                    .ins()
                    .atomic_store(MemFlagsData::trusted(), zero_i64, owner_ptr);
                let writer_bit = builder
                    .ins()
                    .iconst(types::I32, i64::from(0x8000_0000u32 as i32));
                let zero_i32 = builder.ins().iconst(types::I32, 0);
                let prev = builder.ins().atomic_cas(
                    MemFlagsData::trusted(),
                    state_ptr,
                    writer_bit,
                    zero_i32,
                );
                let ok = builder.ins().icmp(IntCC::Equal, prev, writer_bit);
                builder
                    .ins()
                    .brif(ok, done_blk, &[], restore_owner_blk, &[]);

                builder.switch_to_block(restore_owner_blk);
                builder.seal_block(restore_owner_blk);
                builder
                    .ins()
                    .atomic_store(MemFlagsData::trusted(), tid, owner_ptr);
                builder.ins().jump(slow_blk, &[]);

                builder.switch_to_block(slow_blk);
                builder.seal_block(slow_blk);
                emit_slow_call_dispatch(
                    builder,
                    rt_call_symbol_slow_ref,
                    ctx_ptr,
                    ptr_ty,
                    Some(binary_id),
                    sym_idx,
                    None,
                    arg_base,
                    arg_count,
                    call_dst,
                    is_dst_used,
                    false,
                    vars,
                    inst_ty,
                    opt_state.unwind_blk,
                );
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(done_blk);
                builder.seal_block(done_blk);
                opt_state.invalidate_heap();
                return true;
            }
            "native_read_unlock" if arg_count == 1 => {
                let try_cas_blk = builder.create_block();
                let slow_blk = builder.create_block();
                let done_blk = builder.create_block();

                let cur = builder
                    .ins()
                    .atomic_load(types::I32, MemFlagsData::trusted(), state_ptr);
                let waiter_mask = builder.ins().iconst(types::I32, 0x4000_0000);
                let has_waiter = builder.ins().band(cur, waiter_mask);
                let zero_i32 = builder.ins().iconst(types::I32, 0);
                let no_waiter = builder.ins().icmp(IntCC::Equal, has_waiter, zero_i32);
                let reader_mask = builder.ins().iconst(types::I32, 0x1FFF_FFFF);
                let readers = builder.ins().band(cur, reader_mask);
                let has_readers = builder
                    .ins()
                    .icmp(IntCC::SignedGreaterThan, readers, zero_i32);
                let fast_ok = builder.ins().band(no_waiter, has_readers);
                builder.ins().brif(fast_ok, try_cas_blk, &[], slow_blk, &[]);

                builder.switch_to_block(try_cas_blk);
                builder.seal_block(try_cas_blk);
                let next = builder.ins().iadd_imm_s(cur, -1);
                let prev = builder
                    .ins()
                    .atomic_cas(MemFlagsData::trusted(), state_ptr, cur, next);
                let ok = builder.ins().icmp(IntCC::Equal, prev, cur);
                builder.ins().brif(ok, done_blk, &[], slow_blk, &[]);

                builder.switch_to_block(slow_blk);
                builder.seal_block(slow_blk);
                emit_slow_call_dispatch(
                    builder,
                    rt_call_symbol_slow_ref,
                    ctx_ptr,
                    ptr_ty,
                    Some(binary_id),
                    sym_idx,
                    None,
                    arg_base,
                    arg_count,
                    call_dst,
                    is_dst_used,
                    false,
                    vars,
                    inst_ty,
                    opt_state.unwind_blk,
                );
                builder.ins().jump(done_blk, &[]);

                builder.switch_to_block(done_blk);
                builder.seal_block(done_blk);
                opt_state.invalidate_heap();
                return true;
            }
            _ => return false,
        }
    }

    false
}

fn merge_blk_add_param(builder: &mut FunctionBuilder<'_>, block: Block, ty: types::Type) {
    builder.append_block_param(block, ty);
}

fn emit_clear_freed_bit_always(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    payload_addr: ClifVal,
) {
    let freed_ptr_off = std::mem::offset_of!(crate::vm::jit::JitContext, freed_bits_ptr) as i32;
    let freed_ptr = builder
        .ins()
        .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, freed_ptr_off);
    let payload_ext = builder.ins().uextend(types::I64, payload_addr);
    let bit_idx = builder.ins().ushr_imm_u(payload_ext, 3);
    let word_idx = builder.ins().ushr_imm_u(bit_idx, 6);
    let word_byte_off = builder.ins().ishl_imm_u(word_idx, 3);
    let word_ptr = builder.ins().iadd(freed_ptr, word_byte_off);
    let bit_pos = builder.ins().band_imm_u(bit_idx, 63);
    let one = builder.ins().iconst(types::I64, 1);
    let bit_mask = builder.ins().ishl(one, bit_pos);

    let mt_ptr_off = std::mem::offset_of!(crate::vm::jit::JitContext, is_multithreaded_ptr) as i32;
    let mt_ptr = builder
        .ins()
        .load(ptr_ty, MemFlagsData::trusted(), ctx_ptr, mt_ptr_off);
    let mt_flag = builder
        .ins()
        .load(types::I8, MemFlagsData::trusted(), mt_ptr, 0);
    let is_mt = builder.ins().icmp_imm_s(IntCC::NotEqual, mt_flag, 0);

    let mt_blk = builder.create_block();
    let st_blk = builder.create_block();
    let clear_mt_blk = builder.create_block();
    let clear_st_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder.ins().brif(is_mt, mt_blk, &[], st_blk, &[]);

    // Single-threaded fast path: plain non-atomic load + store (no SeqCst / `lock and`).
    builder.switch_to_block(st_blk);
    builder.seal_block(st_blk);
    let cur_word_st = builder
        .ins()
        .load(types::I64, MemFlagsData::trusted(), word_ptr, 0);
    let is_set_st = builder.ins().band(cur_word_st, bit_mask);
    let need_clear_st = builder.ins().icmp_imm_s(IntCC::NotEqual, is_set_st, 0);
    builder
        .ins()
        .brif(need_clear_st, clear_st_blk, &[], done_blk, &[]);
    builder.switch_to_block(clear_st_blk);
    builder.seal_block(clear_st_blk);
    let inv_mask_st = builder.ins().bnot(bit_mask);
    let cleared_word = builder.ins().band(cur_word_st, inv_mask_st);
    builder
        .ins()
        .store(MemFlagsData::trusted(), cleared_word, word_ptr, 0);
    builder.ins().jump(done_blk, &[]);

    // Multithreaded path: atomic load + conditional atomic RMW.
    builder.switch_to_block(mt_blk);
    builder.seal_block(mt_blk);
    let cur_word_mt = builder
        .ins()
        .atomic_load(types::I64, MemFlagsData::trusted(), word_ptr);
    let is_set_mt = builder.ins().band(cur_word_mt, bit_mask);
    let need_clear_mt = builder.ins().icmp_imm_s(IntCC::NotEqual, is_set_mt, 0);
    builder
        .ins()
        .brif(need_clear_mt, clear_mt_blk, &[], done_blk, &[]);
    builder.switch_to_block(clear_mt_blk);
    builder.seal_block(clear_mt_blk);
    let inv_mask_mt = builder.ins().bnot(bit_mask);
    builder.ins().atomic_rmw(
        types::I64,
        MemFlagsData::trusted(),
        AtomicRmwOp::And,
        word_ptr,
        inv_mask_mt,
    );
    builder.ins().jump(done_blk, &[]);

    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
}

fn emit_clear_freed_bit(
    builder: &mut FunctionBuilder<'_>,
    ctx_ptr: ClifVal,
    ptr_ty: types::Type,
    payload_addr: ClifVal,
) {
    let fresh_off = std::mem::offset_of!(crate::vm::jit::JitContext, tlab_is_fresh) as i32;
    let is_fresh = builder
        .ins()
        .load(types::I8, MemFlagsData::trusted(), ctx_ptr, fresh_off);
    let needs_check = builder.ins().icmp_imm_s(IntCC::Equal, is_fresh, 0);
    let check_blk = builder.create_block();
    let done_blk = builder.create_block();
    builder
        .ins()
        .brif(needs_check, check_blk, &[], done_blk, &[]);
    builder.switch_to_block(check_blk);
    builder.seal_block(check_blk);
    emit_clear_freed_bit_always(builder, ctx_ptr, ptr_ty, payload_addr);
    builder.ins().jump(done_blk, &[]);
    builder.switch_to_block(done_blk);
    builder.seal_block(done_blk);
}

fn encode_ref_addr_to_tagged_i64(builder: &mut FunctionBuilder<'_>, addr_i32: ClifVal) -> ClifVal {
    let zero_i32 = builder.ins().iconst(types::I32, 0);
    let is_nonzero = builder.ins().icmp(IntCC::NotEqual, addr_i32, zero_i32);
    let addr_ext = builder.ins().uextend(types::I64, addr_i32);
    let tag_ref = builder
        .ins()
        .iconst(types::I64, crate::value::Value::TAG_REF as i64);
    let tagged_ref = builder.ins().bor(addr_ext, tag_ref);
    let tagged_null = builder
        .ins()
        .iconst(types::I64, crate::value::Value::TAG_NULL as i64);
    builder.ins().select(is_nonzero, tagged_ref, tagged_null)
}

#[cfg(test)]
mod tests {
    use super::{
        InferredFunctionTypes, function_can_reallocate_heap, parse_sync_symbol,
        signed_div_magic_i32,
    };

    #[test]
    fn test_parse_sync_symbol_requires_module_boundary() {
        assert_eq!(
            parse_sync_symbol("MyAtomic<int32>::native_load", "Atomic"),
            None
        );
        assert_eq!(
            parse_sync_symbol("FooMutex<int32>::native_write_lock", "Mutex"),
            None
        );
        assert_eq!(
            parse_sync_symbol("solix::sync::Atomic<int32>::native_load", "Atomic"),
            Some(("int32", "native_load"))
        );
        assert_eq!(
            parse_sync_symbol("Atomic<Box>::native_store", "Atomic"),
            Some(("Box", "native_store"))
        );
    }

    #[test]
    fn test_signed_div_magic_i32_exactness() {
        let divisors = [-20, -10, -3, 2, 3, 4, 5, 7, 10, 16, 20, 100];
        let samples = [
            i32::MIN,
            i32::MIN + 1,
            -1000,
            -100,
            -21,
            -20,
            -19,
            -3,
            -1,
            0,
            1,
            3,
            19,
            20,
            21,
            100,
            1000,
            i32::MAX - 1,
            i32::MAX,
        ];
        for divisor in divisors {
            let (magic, shift) = signed_div_magic_i32(divisor);
            for sample in samples {
                let prod = (i64::from(sample) * i64::from(magic)) >> 32;
                let mut quot = prod as i32;
                if divisor > 0 && magic < 0 {
                    quot = quot.wrapping_add(sample);
                } else if divisor < 0 && magic > 0 {
                    quot = quot.wrapping_sub(sample);
                }
                if shift > 0 {
                    quot >>= shift;
                }
                let sign_bit = ((quot as u32) >> 31) as i32;
                let trunc_quot = quot.wrapping_add(sign_bit);
                let rem = sample.wrapping_sub(trunc_quot.wrapping_mul(divisor));
                assert_eq!(rem, sample % divisor, "sample={sample}, divisor={divisor}");
            }
        }
    }

    #[test]
    fn test_function_can_reallocate_heap_includes_closure_and_callable_ops() {
        use solix_common::bytecode::{Instruction, OpCode};

        let empty_types = InferredFunctionTypes {
            used_masks: Vec::new(),
            inst_types: vec![Default::default()],
            func_sig: crate::vm::jit::JitFuncSig {
                param_types: Vec::new(),
                return_type: None,
                returns_bool: false,
            },
            reachable_inst: Vec::new(),
        };

        let pack_inst = [Instruction::format_call(OpCode::PackClosure, 0, 1, 0, 0)];
        assert!(function_can_reallocate_heap(&pack_inst, &empty_types));

        let call_inst = [Instruction::format_call(OpCode::CallCallable, 0, 1, 0, 0)];
        assert!(function_can_reallocate_heap(&call_inst, &empty_types));

        let pure_inst = [Instruction::format_b(OpCode::LoadI32, 0, 0, 7)];
        assert!(!function_can_reallocate_heap(&pure_inst, &empty_types));
    }
}
