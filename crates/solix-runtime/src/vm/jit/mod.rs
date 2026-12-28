//! Cranelift JIT compilation engine, ABI context, and runtime helpers.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod compiler;

use crate::memory::BlockTag;
use crate::options::JitMode;
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use crate::vm::fast::{VmTrap, alloc_array_trap, alloc_object_trap, inc_ref_inline};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module};
use solix_common::bytecode::OpCode;
use std::sync::atomic::Ordering;

/// Native register type inferred for a Solix virtual register inside JIT code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegType {
    I32,
    I64,
    F64,
    Ref,
    Boxed,
}

impl RegType {
    #[inline(always)]
    pub(crate) const fn to_code(self) -> u32 {
        match self {
            Self::I32 => 0,
            Self::I64 => 1,
            Self::F64 => 2,
            Self::Ref => 3,
            Self::Boxed => 4,
        }
    }

    #[inline(always)]
    pub(crate) const fn from_code(code: u32) -> Self {
        match code & 7 {
            0 => Self::I32,
            1 => Self::I64,
            2 => Self::F64,
            3 => Self::Ref,
            _ => Self::Boxed,
        }
    }
}

/// Function signature metadata for a JIT-compiled Solix function.
#[derive(Debug, Clone)]
pub(crate) struct JitFuncSig {
    pub param_types: Vec<Option<RegType>>,
    pub return_type: Option<RegType>,
    pub returns_bool: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JitCompileState {
    Pending,
    Compiled,
    Unsupported,
}

/// Maximum parameter count supported by the JIT calling convention.
pub(crate) const MAX_JIT_CALL_ARGS: usize = 21;

/// Background compilation request dispatched asynchronously by `Tiered` mode.
pub(crate) struct BgCompileRequest {
    pub context: std::sync::Arc<crate::context::RuntimeContext>,
    pub shared: std::sync::Arc<JitSharedTable>,
    pub engine: std::sync::Arc<std::sync::Mutex<Option<Box<JitEngine>>>>,
    pub func_id: u32,
    pub osr_pc: Option<usize>,
}

/// Lock-free shared JIT dispatch & compilation state table across all VM worker threads.
#[derive(Debug)]
pub(crate) struct JitSharedTable {
    pub ptrs: Box<[std::sync::atomic::AtomicUsize]>,
    pub states: Box<[std::sync::atomic::AtomicU8]>,
    pub call_counts: Box<[std::sync::atomic::AtomicU32]>,
    pub sigs: Box<[std::sync::OnceLock<JitFuncSig>]>,
    pub osr_ptrs: Box<[std::sync::atomic::AtomicUsize]>,
    pub osr_pcs: Box<[std::sync::atomic::AtomicU32]>,
    pub osr_ret_types: Box<[std::sync::atomic::AtomicU8]>,
    pub osr_reg_types: Box<[std::sync::OnceLock<Vec<u8>>]>,
    pub bg_sender:
        std::sync::OnceLock<std::sync::Mutex<std::sync::mpsc::SyncSender<BgCompileRequest>>>,
    pub budget_window_start_ns: std::sync::atomic::AtomicU64,
    pub budget_window_used_ns: std::sync::atomic::AtomicU64,
    pub epoch: std::time::Instant,
}

impl JitSharedTable {
    pub const STATE_PENDING: u8 = 0;
    pub const STATE_COMPILING: u8 = 1;
    pub const STATE_COMPILED: u8 = 2;
    pub const STATE_UNSUPPORTED: u8 = 3;

    /// Rolling frame window duration (16 ms) for Tiered synchronous compile budgeting.
    const BUDGET_WINDOW_NS: u64 = 16_000_000;
    /// Maximum synchronous Tiered compile time (2 ms) allowed per 16 ms rolling window.
    const BUDGET_LIMIT_NS: u64 = 2_000_000;

    pub fn new(fn_count: usize) -> Self {
        use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize};
        Self {
            ptrs: (0..fn_count).map(|_| AtomicUsize::new(0)).collect(),
            states: (0..fn_count)
                .map(|_| AtomicU8::new(Self::STATE_PENDING))
                .collect(),
            call_counts: (0..fn_count).map(|_| AtomicU32::new(0)).collect(),
            sigs: (0..fn_count).map(|_| std::sync::OnceLock::new()).collect(),
            osr_ptrs: (0..fn_count).map(|_| AtomicUsize::new(0)).collect(),
            osr_pcs: (0..fn_count).map(|_| AtomicU32::new(u32::MAX)).collect(),
            osr_ret_types: (0..fn_count).map(|_| AtomicU8::new(6)).collect(),
            osr_reg_types: (0..fn_count).map(|_| std::sync::OnceLock::new()).collect(),
            bg_sender: std::sync::OnceLock::new(),
            budget_window_start_ns: AtomicU64::new(0),
            budget_window_used_ns: AtomicU64::new(0),
            epoch: std::time::Instant::now(),
        }
    }

    /// Enqueues a non-blocking background JIT compilation request onto the shared worker thread.
    pub fn enqueue_bg_compile(&self, req: BgCompileRequest) -> bool {
        let sender_lock = self.bg_sender.get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel::<BgCompileRequest>(128);
            let _ = std::thread::Builder::new()
                .name("solix-jit-bg".to_string())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        let mut guard = job
                            .engine
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if guard.is_none() {
                            let Some(new_engine) = JitEngine::try_new_for_shared(
                                &job.context,
                                std::sync::Arc::clone(&job.shared),
                            ) else {
                                let idx = job.func_id as usize;
                                if let Some(osr_pc) = job.shared.osr_pcs.get(idx)
                                    && job.osr_pc.is_some()
                                {
                                    osr_pc.store(u32::MAX, Ordering::Release);
                                } else if let Some(state) = job.shared.states.get(idx) {
                                    state.store(JitSharedTable::STATE_PENDING, Ordering::Release);
                                }
                                continue;
                            };
                            *guard = Some(Box::new(new_engine));
                        }
                        if let Some(engine) = guard.as_mut() {
                            if let Some(target_pc) = job.osr_pc {
                                if compiler::ensure_osr_compiled_with_context(
                                    &job.context,
                                    crate::options::JitMode::Tiered,
                                    false,
                                    engine,
                                    job.func_id,
                                    target_pc,
                                )
                                .is_none()
                                {
                                    let idx = job.func_id as usize;
                                    if let Some(osr_ptr) = job.shared.osr_ptrs.get(idx)
                                        && osr_ptr.load(Ordering::Acquire) == 0
                                        && let Some(osr_pc) = job.shared.osr_pcs.get(idx)
                                    {
                                        osr_pc.store(u32::MAX, Ordering::Release);
                                    }
                                }
                            } else {
                                compiler::ensure_compiled_with_context(
                                    &job.context,
                                    crate::options::JitMode::Tiered,
                                    false,
                                    engine,
                                    job.func_id,
                                );
                            }
                        }
                    }
                });
            std::sync::Mutex::new(tx)
        });
        sender_lock
            .try_lock()
            .is_ok_and(|tx| tx.try_send(req).is_ok())
    }

    #[inline]
    pub fn budget_exhausted(&self) -> bool {
        use std::sync::atomic::Ordering;
        let now_ns = self.epoch.elapsed().as_nanos() as u64;
        let win_start = self.budget_window_start_ns.load(Ordering::Relaxed);
        if now_ns.saturating_sub(win_start) >= Self::BUDGET_WINDOW_NS {
            self.budget_window_start_ns.store(now_ns, Ordering::Relaxed);
            self.budget_window_used_ns.store(0, Ordering::Relaxed);
            return false;
        }
        self.budget_window_used_ns.load(Ordering::Relaxed) >= Self::BUDGET_LIMIT_NS
    }

    #[inline]
    pub fn record_compile_time(&self, elapsed_ns: u64) {
        use std::sync::atomic::Ordering;
        let now_ns = self.epoch.elapsed().as_nanos() as u64;
        let win_start = self.budget_window_start_ns.load(Ordering::Relaxed);
        if now_ns.saturating_sub(win_start) >= Self::BUDGET_WINDOW_NS {
            self.budget_window_start_ns.store(now_ns, Ordering::Relaxed);
            self.budget_window_used_ns
                .store(elapsed_ns, Ordering::Relaxed);
        } else {
            self.budget_window_used_ns
                .fetch_add(elapsed_ns, Ordering::Relaxed);
        }
    }
}

/// Per-VM, lock-free `Copy` cache entry for fast JIT call dispatch.
#[derive(Debug, Clone, Copy)]
pub(crate) struct JitCallCacheEntry {
    pub state: JitCompileState,
    pub ptr: *const u8,
    pub param_count: u16,
    pub param_types: [Option<RegType>; MAX_JIT_CALL_ARGS],
    pub return_type: Option<RegType>,
    pub returns_bool: bool,
    #[allow(dead_code)]
    pub has_loop: bool,
    pub metadata_initialized: bool,
    #[allow(dead_code)]
    pub call_count: u8,
}

impl Default for JitCallCacheEntry {
    fn default() -> Self {
        Self {
            state: JitCompileState::Pending,
            ptr: std::ptr::null(),
            param_count: 0,
            param_types: [None; MAX_JIT_CALL_ARGS],
            return_type: None,
            returns_bool: false,
            has_loop: false,
            metadata_initialized: false,
            call_count: 0,
        }
    }
}

impl JitCallCacheEntry {
    fn set_compiled(&mut self, ptr: *const u8, sig: &JitFuncSig) {
        let mut param_types = [None; MAX_JIT_CALL_ARGS];
        let count = sig.param_types.len().min(MAX_JIT_CALL_ARGS);
        param_types[..count].copy_from_slice(&sig.param_types[..count]);
        self.state = JitCompileState::Compiled;
        self.ptr = ptr;
        self.param_count = sig.param_types.len() as u16;
        self.param_types = param_types;
        self.return_type = sig.return_type;
        self.returns_bool = sig.returns_bool;
    }
}

fn function_has_loop(compiled_fn: &solix_common::bytecode::CompiledFunction) -> bool {
    compiled_fn
        .instructions
        .iter()
        .any(|inst| match OpCode::from_raw_u8(inst.raw_opcode()) {
            Some(OpCode::ForLoopI32) => true,
            Some(OpCode::Jump | OpCode::JumpIfTrue | OpCode::JumpIfFalse) => inst.jump_offset() < 0,
            Some(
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
                | OpCode::GetArrayJumpIfTrue,
            ) => (inst.src2() as i16) < 0,
            _ => false,
        })
}

pub(crate) struct JitFunctionSlot {
    pub ptr: *const u8,
    pub clif_id: Option<FuncId>,
    pub sig: Option<JitFuncSig>,
    pub call_count: u32,
    #[allow(dead_code)]
    pub has_loop: bool,
    pub state: JitCompileState,
}

// SAFETY: Compiled JIT code pointers live inside `JitEngine.module` and are owned by `VirtualMachine`.
unsafe impl Send for JitFunctionSlot {}
unsafe impl Sync for JitFunctionSlot {}

/// C-ABI execution context passed as the first pointer argument to every JIT function.
#[repr(C)]
pub struct JitContext {
    pub heap_ptr: *mut u8,
    pub freed_bits_ptr: *mut u64,
    pub heap_len: usize,
    pub vm_ptr: *mut VirtualMachine,
    pub safepoint_ptr: *const u32,
    pub static_size: usize,
    pub bump_cursor: usize,
    pub bump_limit: usize,
    pub jit_alloc_count: u64,
    pub jit_alloc_bytes: usize,
    pub has_trap: u8,
    pub cycle_collector_enabled: u8,
    pub tlab_is_fresh: u8,
    pub current_thread_id: u64,
    pub is_multithreaded_ptr: *const u8,
    pub c_vm_context_ptr: *mut std::ffi::c_void,
    pub call_depth: u32,
    pub max_call_depth: u32,
    /// Native stack-pointer floor for zero-store recursion guards (`sp <= stack_limit`).
    pub stack_limit: usize,
    /// Thread-local `VirtualHeap::quick_lists` array pointer for inline JIT small-object pops.
    pub quick_lists_ptr: *mut u32,
    /// Thread-local `VirtualHeap::quick_list_counts` array pointer paired with `quick_lists_ptr`.
    pub quick_list_counts_ptr: *mut u16,
    /// Countdown gas meter for unified opcode budget & rate limiting (`i64::MAX` when disabled).
    pub gas_remaining: i64,
    pub(crate) tlab_epoch: u64,
    pub(crate) pending_trap: Option<VmTrap>,
    pub(crate) _c_vm_handle: Option<Box<crate::native::ffi::SolixVmHandle>>,
    pub(crate) _c_vm_context: Option<Box<crate::native::SolixVmContext>>,
}

impl JitContext {
    #[inline(always)]
    fn from_vm(vm: &mut VirtualMachine) -> Self {
        let safepoint_ptr = vm.thread_handle.safepoint_flags.as_ptr();
        let is_multithreaded_ptr = vm.heap.multithreaded_flag_ptr();
        let max_depth = vm
            .context
            .options
            .max_call_stack_depth
            .min(u32::MAX as usize) as u32;
        let current_sp_probe = 0u8;
        let entry_sp = (&current_sp_probe as *const u8) as usize;
        // Budget 128 bytes per allowed frame (capped at 512 KB so default 2 MB worker stacks
        // always trap cleanly with `StackOverflow` before hitting the OS guard page).
        let stack_budget = (max_depth as usize).clamp(1, 4096).saturating_mul(128);
        let stack_limit = entry_sp.saturating_sub(stack_budget);
        let quick_lists_ptr = vm.heap.quick_lists.as_mut_ptr();
        let quick_list_counts_ptr = vm.heap.quick_list_counts.as_mut_ptr();
        let mut ctx = Self {
            heap_ptr: std::ptr::null_mut(),
            freed_bits_ptr: std::ptr::null_mut(),
            heap_len: 0,
            vm_ptr: vm as *mut VirtualMachine,
            safepoint_ptr,
            static_size: 0,
            bump_cursor: 0,
            bump_limit: 0,
            jit_alloc_count: 0,
            jit_alloc_bytes: 0,
            has_trap: 0,
            cycle_collector_enabled: u8::from(vm.cycle_collector_enabled),
            tlab_is_fresh: 0,
            current_thread_id: vm.thread_handle.thread_id,
            is_multithreaded_ptr,
            c_vm_context_ptr: std::ptr::null_mut(),
            call_depth: vm
                .context
                .options
                .max_call_stack_depth
                .saturating_sub(vm.call_frames.len())
                .min(u32::MAX as usize) as u32,
            max_call_depth: max_depth,
            stack_limit,
            quick_lists_ptr,
            quick_list_counts_ptr,
            gas_remaining: vm.gas_remaining,
            tlab_epoch: 0,
            pending_trap: None,
            _c_vm_handle: None,
            _c_vm_context: None,
        };
        ctx.refresh_heap(vm);
        ctx
    }

    #[inline(always)]
    fn sync_to_vm(&mut self, vm: &mut VirtualMachine) {
        vm.heap.commit_jit_bump(
            self.tlab_epoch,
            self.bump_cursor,
            self.jit_alloc_count,
            self.jit_alloc_bytes,
        );
        self.jit_alloc_count = 0;
        self.jit_alloc_bytes = 0;
        vm.gas_remaining = self.gas_remaining;
    }

    #[inline(always)]
    fn refresh_heap(&mut self, vm: &mut VirtualMachine) {
        self.refresh_heap_min(vm, 256);
    }

    #[inline(always)]
    fn refresh_heap_min(&mut self, vm: &mut VirtualMachine, min_bytes: usize) {
        self.heap_ptr = vm.heap.buffer.as_mut_ptr();
        self.freed_bits_ptr = vm.heap.buffer.freed_bits_ptr();
        self.heap_len = vm.heap.buffer.len();
        let static_size = vm.heap.static_size();
        self.static_size = static_size;
        let (tlab_cursor, tlab_limit) = vm.heap.ensure_tlab_for_jit_min(min_bytes);
        self.bump_cursor = tlab_cursor;
        self.bump_limit = tlab_limit;
        self.tlab_epoch = vm.heap.tlab_epoch();
        self.tlab_is_fresh = u8::from(vm.heap.tlab_is_fresh());
    }

    #[inline(never)]
    #[cold]
    fn set_trap(&mut self, trap: VmTrap) {
        self.has_trap = 1;
        self.pending_trap = Some(trap);
    }
}

/// Cached Cranelift `FuncId`s for `extern "C"` runtime helper symbols.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct JitRuntimeSymbols {
    pub rt_alloc_object: FuncId,
    pub rt_alloc_array: FuncId,
    pub rt_inc_ref: FuncId,
    pub rt_dec_ref: FuncId,
    pub rt_acquire_spin_lock_slow: FuncId,
    pub rt_get_static: FuncId,
    pub rt_get_static_slot: FuncId,
    pub rt_get_static_global: FuncId,
    pub rt_set_static: FuncId,
    pub rt_set_static_slot: FuncId,
    pub rt_set_static_global: FuncId,
    pub rt_load_const: FuncId,
    pub rt_call_slow: FuncId,
    pub rt_call_symbol_slow: FuncId,
    pub rt_call_virtual_slow: FuncId,
    pub rt_call_interface_slow: FuncId,
    pub rt_call_callable_slow: FuncId,
    pub rt_pack_closure: FuncId,
    pub rt_throw: FuncId,
    pub rt_resolve_jit_virtual_fn: FuncId,
    pub rt_resolve_jit_interface_fn: FuncId,
    pub rt_resolve_jit_direct_fn: FuncId,
    pub rt_prepare_cabi_call: FuncId,
    pub rt_set_field_ref: FuncId,
    pub rt_get_array_slow: FuncId,
    pub rt_set_array_slow: FuncId,
    pub rt_string_eq: FuncId,
    pub rt_trap_null: FuncId,
    pub rt_trap_div_zero: FuncId,
    pub rt_trap_oob: FuncId,
    pub rt_trap_neg_shift: FuncId,
    pub rt_trap_stack_overflow: FuncId,
    pub rt_trap_type_mismatch: FuncId,
    pub rt_drain_pending_native_error: FuncId,
    pub rt_values_equal: FuncId,
    pub rt_box_i64: FuncId,
    pub rt_get_tuple: FuncId,
    pub rt_tuple_instanceof: FuncId,
    pub rt_instanceof: FuncId,
    pub rt_unpack_captures: FuncId,
    pub rt_get_field_slow: FuncId,
    pub rt_set_field_slow: FuncId,
    pub rt_exit: FuncId,
    pub rt_alloc_tuple: FuncId,
    pub rt_cast_check: FuncId,
    pub rt_match_jit_exception_handler: FuncId,
    pub rt_safepoint_poll: FuncId,
    pub rt_budget_refill_or_trap: FuncId,
}

/// Self-contained Cranelift JIT module and per-function compilation state.
/// Number of inline polymorphic cache entries per virtual/interface call site.
pub(crate) const JIT_PIC_ENTRY_COUNT: usize = 4;
/// Sentinel marking an unclaimed `JitPicEntry` slot.
pub(crate) const JIT_PIC_EMPTY_VTABLE: u32 = u32::MAX;
/// Sentinel marking a `JitPicEntry` slot currently being published by one thread.
pub(crate) const JIT_PIC_WRITING_VTABLE: u32 = u32::MAX - 1;

/// Write-once cache entry mapping a receiver `vtable_id` to a finalized JIT target pointer.
#[repr(C)]
#[derive(Debug)]
pub(crate) struct JitPicEntry {
    pub vtable_id: std::sync::atomic::AtomicU32,
    pub _pad: u32,
    pub fn_ptr: std::sync::atomic::AtomicUsize,
}

impl JitPicEntry {
    const fn empty() -> Self {
        Self {
            vtable_id: std::sync::atomic::AtomicU32::new(JIT_PIC_EMPTY_VTABLE),
            _pad: 0,
            fn_ptr: std::sync::atomic::AtomicUsize::new(0),
        }
    }
}

/// Inline polymorphic cache slot owned by `JitEngine` for self-populating
/// `CallVirtual`, `CallInterface`, and auto-upgrading `CallDirect`/`CallExtern` sites.
#[repr(C)]
#[derive(Debug)]
pub(crate) struct JitPicSlot {
    pub entries: [JitPicEntry; JIT_PIC_ENTRY_COUNT],
}

impl JitPicSlot {
    pub fn new(_initial_vtable_id: u32) -> Self {
        Self {
            entries: [
                JitPicEntry::empty(),
                JitPicEntry::empty(),
                JitPicEntry::empty(),
                JitPicEntry::empty(),
            ],
        }
    }

    /// Publishes `(vtable_id, fn_ptr)` into the first free entry using write-once Release
    /// ordering so concurrent readers observing `vtable_id` with Acquire see an immutable
    /// `fn_ptr` without tearing or wrong-method dispatch.
    pub fn insert(&self, vtable_id: u32, fn_ptr: usize) {
        if fn_ptr == 0 || vtable_id >= JIT_PIC_WRITING_VTABLE {
            return;
        }
        for entry in &self.entries {
            let existing = entry.vtable_id.load(Ordering::Acquire);
            if existing == vtable_id {
                return;
            }
            if existing == JIT_PIC_EMPTY_VTABLE
                && entry
                    .vtable_id
                    .compare_exchange(
                        JIT_PIC_EMPTY_VTABLE,
                        JIT_PIC_WRITING_VTABLE,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    )
                    .is_ok()
            {
                entry.fn_ptr.store(fn_ptr, Ordering::Release);
                entry.vtable_id.store(vtable_id, Ordering::Release);
                return;
            }
        }
    }
}

pub(crate) struct JitEngine {
    pub module: JITModule,
    pub compiled_count: u64,
    pub compile_time_ns: u64,
    pub unsupported_count: u64,
    pub compiling_depth: usize,
    pub pending_finalization: Vec<usize>,
    pub slots: Vec<JitFunctionSlot>,
    #[allow(clippy::vec_box)]
    // Box guarantees stable heap address for embedded JIT pointers across Vec growth
    pub pic_slots: Vec<Box<JitPicSlot>>,
    pub unsupported_reasons: std::collections::HashMap<usize, String>,
    pub rt_symbols: JitRuntimeSymbols,
    pub shared: std::sync::Arc<JitSharedTable>,
    pub metering_enabled: bool,
}

impl std::fmt::Debug for JitEngine {
    fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt.debug_struct("JitEngine")
            .field("compiled_count", &self.compiled_count)
            .field("compile_time_ns", &self.compile_time_ns)
            .field("unsupported_count", &self.unsupported_count)
            .field("slots_len", &self.slots.len())
            .finish()
    }
}

impl JitEngine {
    /// Initializes a new Cranelift `JITModule` configured for the host CPU.
    pub fn try_new(vm: &VirtualMachine) -> Option<Self> {
        Self::try_new_for_shared(&vm.context, std::sync::Arc::clone(&vm.jit_shared))
    }

    /// Initializes a new Cranelift `JITModule` using a shared JIT table (usable from background workers).
    pub fn try_new_for_shared(
        context: &crate::context::RuntimeContext,
        shared: std::sync::Arc<JitSharedTable>,
    ) -> Option<Self> {
        let mut flag_builder = settings::builder();
        flag_builder.set("opt_level", "speed").ok()?;
        flag_builder.set("enable_alias_analysis", "true").ok()?;
        flag_builder.set("use_colocated_libcalls", "false").ok()?;
        flag_builder.set("is_pic", "false").ok()?;
        let isa_builder = cranelift_native::builder().ok()?;
        let isa = isa_builder
            .finish(settings::Flags::new(flag_builder))
            .ok()?;

        let mut builder = JITBuilder::with_isa(isa, cranelift_module::default_libcall_names());
        builder.symbol("solix_rt_alloc_object", rt_alloc_object as *const u8);
        builder.symbol("solix_rt_alloc_array", rt_alloc_array as *const u8);
        builder.symbol("solix_rt_inc_ref", rt_inc_ref as *const u8);
        builder.symbol("solix_rt_dec_ref", rt_dec_ref as *const u8);
        builder.symbol(
            "solix_rt_acquire_spin_lock_slow",
            rt_acquire_spin_lock_slow as *const u8,
        );
        builder.symbol("solix_rt_get_static", rt_get_static as *const u8);
        builder.symbol("solix_rt_get_static_slot", rt_get_static_slot as *const u8);
        builder.symbol(
            "solix_rt_get_static_global",
            rt_get_static_global as *const u8,
        );
        builder.symbol("solix_rt_set_static", rt_set_static as *const u8);
        builder.symbol("solix_rt_set_static_slot", rt_set_static_slot as *const u8);
        builder.symbol(
            "solix_rt_set_static_global",
            rt_set_static_global as *const u8,
        );
        builder.symbol("solix_rt_load_const", rt_load_const as *const u8);
        builder.symbol("solix_rt_call_slow", rt_call_slow as *const u8);
        builder.symbol(
            "solix_rt_call_symbol_slow",
            rt_call_symbol_slow as *const u8,
        );
        builder.symbol(
            "solix_rt_call_virtual_slow",
            rt_call_virtual_slow as *const u8,
        );
        builder.symbol(
            "solix_rt_call_interface_slow",
            rt_call_interface_slow as *const u8,
        );
        builder.symbol(
            "solix_rt_call_callable_slow",
            rt_call_callable_slow as *const u8,
        );
        builder.symbol("solix_rt_pack_closure", rt_pack_closure as *const u8);
        builder.symbol("solix_rt_throw", rt_throw as *const u8);
        builder.symbol(
            "solix_rt_resolve_jit_virtual_fn",
            rt_resolve_jit_virtual_fn as *const u8,
        );
        builder.symbol(
            "solix_rt_resolve_jit_interface_fn",
            rt_resolve_jit_interface_fn as *const u8,
        );
        builder.symbol(
            "solix_rt_resolve_jit_direct_fn",
            rt_resolve_jit_direct_fn as *const u8,
        );
        builder.symbol(
            "solix_rt_prepare_cabi_call",
            rt_prepare_cabi_call as *const u8,
        );
        builder.symbol("solix_rt_set_field_ref", rt_set_field_ref as *const u8);
        builder.symbol("solix_rt_get_array_slow", rt_get_array_slow as *const u8);
        builder.symbol("solix_rt_set_array_slow", rt_set_array_slow as *const u8);
        builder.symbol("solix_rt_string_eq", rt_string_eq as *const u8);
        builder.symbol("solix_rt_trap_null", rt_trap_null as *const u8);
        builder.symbol("solix_rt_trap_div_zero", rt_trap_div_zero as *const u8);
        builder.symbol("solix_rt_trap_oob", rt_trap_oob as *const u8);
        builder.symbol("solix_rt_trap_neg_shift", rt_trap_neg_shift as *const u8);
        builder.symbol(
            "solix_rt_trap_stack_overflow",
            rt_trap_stack_overflow as *const u8,
        );
        builder.symbol(
            "solix_rt_trap_type_mismatch",
            rt_trap_type_mismatch as *const u8,
        );
        builder.symbol(
            "solix_rt_drain_pending_native_error",
            rt_drain_pending_native_error as *const u8,
        );
        builder.symbol("solix_rt_values_equal", rt_values_equal as *const u8);
        builder.symbol("solix_rt_box_i64", rt_box_i64 as *const u8);
        builder.symbol("solix_rt_get_tuple", rt_get_tuple as *const u8);
        builder.symbol(
            "solix_rt_tuple_instanceof",
            rt_tuple_instanceof as *const u8,
        );
        builder.symbol("solix_rt_instanceof", rt_instanceof as *const u8);
        builder.symbol("solix_rt_unpack_captures", rt_unpack_captures as *const u8);
        builder.symbol("solix_rt_get_field_slow", rt_get_field_slow as *const u8);
        builder.symbol("solix_rt_set_field_slow", rt_set_field_slow as *const u8);
        builder.symbol("solix_rt_exit", rt_exit as *const u8);
        builder.symbol("solix_rt_alloc_tuple", rt_alloc_tuple as *const u8);
        builder.symbol("solix_rt_cast_check", rt_cast_check as *const u8);
        builder.symbol(
            "solix_rt_match_jit_exception_handler",
            rt_match_jit_exception_handler as *const u8,
        );
        builder.symbol("solix_rt_safepoint_poll", rt_safepoint_poll as *const u8);
        builder.symbol(
            "solix_rt_budget_refill_or_trap",
            rt_budget_refill_or_trap as *const u8,
        );

        let mut module = JITModule::new(builder);
        let rt_symbols = declare_runtime_symbols(&mut module).ok()?;

        let slots = context
            .all_functions
            .iter()
            .zip(context.function_meta.iter())
            .map(|(compiled_fn, meta)| {
                let is_native = meta.native_fn.is_some();
                let has_loop = !is_native && function_has_loop(compiled_fn);
                let state = if is_native {
                    JitCompileState::Unsupported
                } else {
                    JitCompileState::Pending
                };
                JitFunctionSlot {
                    ptr: std::ptr::null(),
                    clif_id: None,
                    sig: None,
                    call_count: 0,
                    has_loop,
                    state,
                }
            })
            .collect();

        Some(Self {
            module,
            compiled_count: 0,
            compile_time_ns: 0,
            unsupported_count: 0,
            compiling_depth: 0,
            pending_finalization: Vec::new(),
            slots,
            pic_slots: Vec::new(),
            unsupported_reasons: std::collections::HashMap::new(),
            rt_symbols,
            shared,
            metering_enabled: context.options.controllable
                || context.options.instruction_budget.is_some()
                || context.resolve_rate_limit().is_some_and(|rate| rate > 0),
        })
    }

    /// Allocates a stable heap-pinned PIC slot owned by `JitEngine` for the lifetime of the engine.
    pub fn alloc_pic_slot(&mut self, initial_vtable_id: u32) -> *const JitPicSlot {
        let slot = Box::new(JitPicSlot::new(initial_vtable_id));
        let raw_ptr: *const JitPicSlot = &*slot;
        self.pic_slots.push(slot);
        raw_ptr
    }

    /// Marks `slots[idx]` as `JitCompileState::Unsupported`, incrementing `unsupported_count`
    /// only on the first transition to `Unsupported`.
    pub(crate) fn mark_unsupported(&mut self, idx: usize) {
        if let Some(slot) = self.slots.get_mut(idx)
            && slot.state != JitCompileState::Unsupported
        {
            slot.state = JitCompileState::Unsupported;
            slot.clif_id = None;
            slot.sig = None;
            self.unsupported_count += 1;
        }
        if let Some(state_atom) = self.shared.states.get(idx) {
            state_atom.store(
                JitSharedTable::STATE_UNSUPPORTED,
                std::sync::atomic::Ordering::Release,
            );
        }
    }

    /// Marks `slots[idx]` as `Unsupported` and records a human-readable reason for strict JIT diagnostics.
    pub(crate) fn mark_unsupported_with_reason(&mut self, idx: usize, reason: impl Into<String>) {
        self.mark_unsupported(idx);
        self.unsupported_reasons
            .entry(idx)
            .or_insert_with(|| reason.into());
    }

    /// Returns `(compiled_count, compile_time_ns, unsupported_count)`.
    #[must_use]
    pub(crate) fn metrics(&self) -> (u64, u64, u64) {
        (
            self.compiled_count,
            self.compile_time_ns,
            self.unsupported_count,
        )
    }

    /// Returns per-function JIT status entries: `(func_id, name, state, call_count, inst_count, unsupported_reason)`.
    #[allow(clippy::type_complexity)]
    #[must_use]
    pub(crate) fn report_entries(
        &self,
        context: &crate::context::RuntimeContext,
    ) -> Vec<(usize, String, &'static str, u32, usize, Option<String>)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(idx, slot)| {
                let func = context.all_functions.get(idx)?;
                let state = match slot.state {
                    JitCompileState::Compiled => "Compiled",
                    JitCompileState::Unsupported => "Unsupported",
                    JitCompileState::Pending => "Interpreted",
                };
                if slot.state == JitCompileState::Pending && slot.call_count == 0 {
                    return None;
                }
                let reason = self.unsupported_reasons.get(&idx).cloned();
                Some((
                    idx,
                    func.symbol.clone(),
                    state,
                    slot.call_count,
                    func.instructions.len(),
                    reason,
                ))
            })
            .collect()
    }
}

fn declare_runtime_symbols(module: &mut JITModule) -> Result<JitRuntimeSymbols, ()> {
    use cranelift_codegen::ir::{AbiParam, Signature, types};

    let call_conv = module.isa().default_call_conv();
    let ptr_ty = module.target_config().pointer_type();

    let mut declare =
        |name: &str, params: &[types::Type], ret: Option<types::Type>| -> Result<FuncId, ()> {
            let mut sig = Signature::new(call_conv);
            for &ty in params {
                sig.params.push(AbiParam::new(ty));
            }
            if let Some(ret_ty) = ret {
                sig.returns.push(AbiParam::new(ret_ty));
            }
            module
                .declare_function(name, Linkage::Import, &sig)
                .map_err(|_| ())
        };

    Ok(JitRuntimeSymbols {
        rt_alloc_object: declare(
            "solix_rt_alloc_object",
            &[ptr_ty, types::I32, types::I32, types::I8],
            Some(types::I32),
        )?,
        rt_alloc_array: declare(
            "solix_rt_alloc_array",
            &[ptr_ty, types::I32, types::I32, types::I32, types::I32],
            Some(types::I32),
        )?,
        rt_inc_ref: declare("solix_rt_inc_ref", &[ptr_ty, types::I32], None)?,
        rt_dec_ref: declare("solix_rt_dec_ref", &[ptr_ty, types::I32], None)?,
        rt_acquire_spin_lock_slow: declare("solix_rt_acquire_spin_lock_slow", &[ptr_ty], None)?,
        rt_get_static: declare(
            "solix_rt_get_static",
            &[ptr_ty, types::I32],
            Some(types::I64),
        )?,
        rt_get_static_slot: declare(
            "solix_rt_get_static_slot",
            &[ptr_ty, types::I32, types::I32],
            Some(types::I64),
        )?,
        rt_get_static_global: declare(
            "solix_rt_get_static_global",
            &[ptr_ty, types::I32, types::I32, types::I32],
            Some(types::I64),
        )?,
        rt_set_static: declare(
            "solix_rt_set_static",
            &[ptr_ty, types::I32, types::I64],
            None,
        )?,
        rt_set_static_slot: declare(
            "solix_rt_set_static_slot",
            &[ptr_ty, types::I32, types::I64, types::I32, types::I8],
            None,
        )?,
        rt_set_static_global: declare(
            "solix_rt_set_static_global",
            &[
                ptr_ty,
                types::I32,
                types::I32,
                types::I64,
                types::I32,
                types::I8,
            ],
            None,
        )?,
        rt_load_const: declare(
            "solix_rt_load_const",
            &[ptr_ty, types::I32, types::I32],
            Some(types::I64),
        )?,
        rt_call_slow: declare(
            "solix_rt_call_slow",
            &[
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I64,
                types::I32,
            ],
            Some(types::I8),
        )?,
        rt_call_symbol_slow: declare(
            "solix_rt_call_symbol_slow",
            &[
                ptr_ty,
                types::I32,
                types::I32,
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I64,
                types::I32,
            ],
            Some(types::I8),
        )?,
        rt_call_virtual_slow: declare(
            "solix_rt_call_virtual_slow",
            &[
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I64,
                types::I32,
            ],
            Some(types::I8),
        )?,
        rt_call_interface_slow: declare(
            "solix_rt_call_interface_slow",
            &[
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I64,
                types::I32,
            ],
            Some(types::I8),
        )?,
        rt_call_callable_slow: declare(
            "solix_rt_call_callable_slow",
            &[
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I32,
                ptr_ty,
                types::I64,
                types::I32,
            ],
            Some(types::I8),
        )?,
        rt_pack_closure: declare(
            "solix_rt_pack_closure",
            &[ptr_ty, types::I32, ptr_ty, types::I32, types::I64],
            Some(types::I32),
        )?,
        rt_throw: declare(
            "solix_rt_throw",
            &[ptr_ty, types::I64, types::I32, types::I8],
            None,
        )?,
        rt_resolve_jit_virtual_fn: declare(
            "solix_rt_resolve_jit_virtual_fn",
            &[
                ptr_ty,
                types::I32,
                types::I32,
                types::I32,
                types::I32,
                types::I32,
                ptr_ty,
            ],
            Some(ptr_ty),
        )?,
        rt_resolve_jit_interface_fn: declare(
            "solix_rt_resolve_jit_interface_fn",
            &[
                ptr_ty,
                types::I32,
                types::I32,
                types::I32,
                types::I32,
                types::I32,
                ptr_ty,
            ],
            Some(ptr_ty),
        )?,
        rt_resolve_jit_direct_fn: declare(
            "solix_rt_resolve_jit_direct_fn",
            &[ptr_ty, types::I32, types::I32, types::I32, types::I32],
            Some(ptr_ty),
        )?,
        rt_prepare_cabi_call: declare("solix_rt_prepare_cabi_call", &[ptr_ty], Some(ptr_ty))?,
        rt_set_field_ref: declare(
            "solix_rt_set_field_ref",
            &[ptr_ty, types::I32, types::I32, types::I32, types::I8],
            None,
        )?,
        rt_get_array_slow: declare(
            "solix_rt_get_array_slow",
            &[ptr_ty, types::I32, types::I64, types::I32],
            Some(types::I64),
        )?,
        rt_set_array_slow: declare(
            "solix_rt_set_array_slow",
            &[
                ptr_ty,
                types::I32,
                types::I64,
                types::I64,
                types::I32,
                types::I8,
            ],
            None,
        )?,
        rt_string_eq: declare(
            "solix_rt_string_eq",
            &[ptr_ty, types::I32, types::I32],
            Some(types::I8),
        )?,
        rt_trap_null: declare("solix_rt_trap_null", &[ptr_ty], None)?,
        rt_trap_div_zero: declare("solix_rt_trap_div_zero", &[ptr_ty], None)?,
        rt_trap_oob: declare("solix_rt_trap_oob", &[ptr_ty, types::I64, types::I64], None)?,
        rt_trap_neg_shift: declare("solix_rt_trap_neg_shift", &[ptr_ty], None)?,
        rt_trap_stack_overflow: declare("solix_rt_trap_stack_overflow", &[ptr_ty], None)?,
        rt_trap_type_mismatch: declare(
            "solix_rt_trap_type_mismatch",
            &[ptr_ty, types::I64, types::I32],
            None,
        )?,
        rt_drain_pending_native_error: declare(
            "solix_rt_drain_pending_native_error",
            &[ptr_ty, types::I64],
            None,
        )?,
        rt_values_equal: declare(
            "solix_rt_values_equal",
            &[types::I64, types::I64],
            Some(types::I32),
        )?,
        rt_box_i64: declare("solix_rt_box_i64", &[types::I64], Some(types::I64))?,
        rt_get_tuple: declare(
            "solix_rt_get_tuple",
            &[ptr_ty, types::I32, types::I32, types::I32],
            Some(types::I64),
        )?,
        rt_tuple_instanceof: declare(
            "solix_rt_tuple_instanceof",
            &[ptr_ty, types::I32, types::I32, types::I8],
            Some(types::I8),
        )?,
        rt_instanceof: declare(
            "solix_rt_instanceof",
            &[ptr_ty, types::I64, types::I32, types::I8, types::I32],
            Some(types::I8),
        )?,
        rt_unpack_captures: declare(
            "solix_rt_unpack_captures",
            &[ptr_ty, ptr_ty, types::I32, types::I64],
            Some(types::I8),
        )?,
        rt_get_field_slow: declare(
            "solix_rt_get_field_slow",
            &[ptr_ty, types::I32, types::I32, types::I8, types::I32],
            Some(types::I64),
        )?,
        rt_set_field_slow: declare(
            "solix_rt_set_field_slow",
            &[
                ptr_ty,
                types::I32,
                types::I32,
                types::I8,
                types::I64,
                types::I32,
            ],
            Some(types::I8),
        )?,
        rt_exit: declare("solix_rt_exit", &[ptr_ty, types::I32], None)?,
        rt_alloc_tuple: declare(
            "solix_rt_alloc_tuple",
            &[ptr_ty, types::I32],
            Some(types::I32),
        )?,
        rt_cast_check: declare(
            "solix_rt_cast_check",
            &[
                ptr_ty,
                types::I64,
                types::I32,
                types::I8,
                types::I32,
                types::I32,
            ],
            Some(types::I64),
        )?,
        rt_match_jit_exception_handler: declare(
            "solix_rt_match_jit_exception_handler",
            &[ptr_ty, types::I32, types::I32, ptr_ty],
            Some(types::I32),
        )?,
        rt_safepoint_poll: declare(
            "solix_rt_safepoint_poll",
            &[ptr_ty, types::I8],
            Some(types::I64),
        )?,
        rt_budget_refill_or_trap: declare(
            "solix_rt_budget_refill_or_trap",
            &[ptr_ty],
            Some(types::I64),
        )?,
    })
}

/// Converts a raw `Value` into a 64-bit JIT register payload according to `RegType`.
pub(crate) const JIT_FNPTR_BIT: u32 = 0x8000_0000;
pub(crate) const MAX_JIT_ADDRESS_SPACE: usize = JIT_FNPTR_BIT as usize;

#[inline(always)]
fn value_to_jit_bits(val: Value, reg_ty: RegType) -> Result<u64, VmTrap> {
    match reg_ty {
        RegType::I32 => match val {
            Value::I32(num) => Ok(num as u32 as u64),
            Value::Bool(flag) => Ok(u64::from(flag)),
            Value::I64(num) => Ok(num as i32 as u32 as u64),
            _ => Err(VmTrap::type_mismatch("int32", &val)),
        },
        RegType::I64 => match val {
            Value::I64(num) => Ok(num as u64),
            Value::I32(num) => Ok(i64::from(num) as u64),
            _ => Err(VmTrap::type_mismatch("int64", &val)),
        },
        RegType::F64 => match val {
            Value::F64(num) => Ok(num.to_bits()),
            Value::I32(num) => Ok(f64::from(num).to_bits()),
            Value::I64(num) => Ok((num as f64).to_bits()),
            _ => Err(VmTrap::type_mismatch("float64", &val)),
        },
        RegType::Ref => match val {
            Value::Ref(addr) => Ok(u64::from(addr)),
            Value::FnPtr(func_id) => Ok(u64::from(JIT_FNPTR_BIT | func_id)),
            Value::Null => Ok(0),
            _ => Err(VmTrap::type_mismatch("ref", &val)),
        },
        RegType::Boxed => Ok(val.to_raw_u64()),
    }
}

/// Converts a 64-bit JIT return payload back into a Solix `Value`.
#[inline(always)]
fn jit_bits_to_value(bits: u64, reg_ty: RegType) -> Value {
    match reg_ty {
        RegType::I32 => Value::I32(bits as i32),
        RegType::I64 => Value::I64(bits as i64),
        RegType::F64 => Value::F64(f64::from_bits(bits)),
        RegType::Ref => {
            let addr = bits as u32;
            if addr == 0 {
                Value::Null
            } else if (addr & JIT_FNPTR_BIT) != 0 {
                Value::FnPtr(addr & !JIT_FNPTR_BIT)
            } else {
                Value::Ref(addr)
            }
        }
        RegType::Boxed => Value::from_raw_u64(bits),
    }
}

/// Attempts to execute `func_id` via Cranelift JIT when `JitMode` and eligibility permit.
///
/// Returns `None` if the function is cold or unsupported by JIT (caller should run `fast.rs`).
#[inline(never)]
#[cold]
fn jit_strict_trap(vm: &VirtualMachine, func_id: u32, reason: &str) -> VmTrap {
    let symbol = vm
        .context
        .all_functions
        .get(func_id as usize)
        .map_or("<unknown>", |func_item| func_item.symbol.as_str());
    VmTrap::from_error(crate::exceptions::RuntimeError::NativeFunctionError {
        name: "JIT".to_string(),
        reason: format!("JIT strict mode failure for '{symbol}' (#{func_id}): {reason}"),
    })
}

#[inline]
fn tiered_call_threshold(
    compiled_fn: &solix_common::bytecode::CompiledFunction,
    has_loop: bool,
) -> u32 {
    let insts = compiled_fn.instructions.len();
    if has_loop {
        1
    } else {
        let mut slow_ops = 0usize;
        let mut native_or_extern_ops = 0usize;
        for inst in &compiled_fn.instructions {
            match OpCode::from_raw_u8(inst.raw_opcode()) {
                Some(OpCode::CallNativeDirect | OpCode::CallExtern | OpCode::CallSymbol) => {
                    native_or_extern_ops += 1;
                    slow_ops += 1;
                }
                Some(OpCode::PackClosure | OpCode::AllocTuple | OpCode::Instanceof) => {
                    slow_ops += 1;
                }
                _ => {}
            }
        }
        // Keep small loop-free native/FFI wrappers interpreted in Tiered mode to avoid
        // Cranelift compile latency and JIT->VM marshaling overhead on trivial wrappers.
        if insts <= 16 && native_or_extern_ops > 0 && native_or_extern_ops * 3 >= insts {
            return u32::MAX;
        }
        if slow_ops * 2 > insts {
            500
        } else if insts > 512 {
            200
        } else {
            50
        }
    }
}

pub(crate) fn try_invoke_jit(
    vm: &mut VirtualMachine,
    func_id: u32,
    caller_dst: u16,
    caller_arg_start: usize,
    arg_count: usize,
) -> Option<Result<(), VmTrap>> {
    let func_jit_mode = vm.effective_jit_mode(func_id);
    if func_jit_mode == JitMode::Off {
        return None;
    }
    let idx = func_id as usize;
    let fn_count = vm.context.all_functions.len();
    if idx >= fn_count {
        return None;
    }
    if vm.jit_call_cache.len() < fn_count {
        vm.jit_call_cache
            .resize(fn_count, JitCallCacheEntry::default());
    }

    let mut entry = vm.jit_call_cache[idx];
    match entry.state {
        JitCompileState::Unsupported => {
            if vm.jit_strict
                && vm
                    .context
                    .function_meta
                    .get(idx)
                    .is_some_and(|meta| meta.native_fn.is_none())
            {
                let reason = vm
                    .jit_engine
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .as_ref()
                    .and_then(|eng| eng.unsupported_reasons.get(&idx).cloned())
                    .unwrap_or_else(|| "marked unsupported".to_string());
                return Some(Err(jit_strict_trap(vm, func_id, &reason)));
            }
            return None;
        }
        JitCompileState::Compiled => {
            if entry.ptr.is_null() {
                return None;
            }
        }
        JitCompileState::Pending => {
            use std::sync::atomic::Ordering;
            if let Some(shared_state) = vm.jit_shared.states.get(idx) {
                match shared_state.load(Ordering::Acquire) {
                    JitSharedTable::STATE_COMPILED => {
                        let ptr = vm.jit_shared.ptrs[idx].load(Ordering::Acquire) as *const u8;
                        if !ptr.is_null()
                            && let Some(sig) = vm.jit_shared.sigs[idx].get()
                        {
                            entry.set_compiled(ptr, sig);
                            vm.jit_call_cache[idx] = entry;
                        } else {
                            return None;
                        }
                    }
                    JitSharedTable::STATE_UNSUPPORTED => {
                        vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                        if vm.jit_strict
                            && vm
                                .context
                                .function_meta
                                .get(idx)
                                .is_some_and(|meta| meta.native_fn.is_none())
                        {
                            let reason = vm
                                .jit_engine
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .as_ref()
                                .and_then(|eng| eng.unsupported_reasons.get(&idx).cloned())
                                .unwrap_or_else(|| "marked unsupported".to_string());
                            return Some(Err(jit_strict_trap(vm, func_id, &reason)));
                        }
                        return None;
                    }
                    JitSharedTable::STATE_COMPILING
                        if !vm.jit_strict && func_jit_mode != JitMode::Eager =>
                    {
                        return None;
                    }
                    _ => {}
                }
            }
            if entry.state != JitCompileState::Compiled {
                if !entry.metadata_initialized {
                    let compiled_fn = vm.context.all_functions.get(idx)?;
                    let meta = vm.context.function_meta.get(idx)?;
                    if meta.native_fn.is_some() {
                        vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                        vm.jit_call_cache[idx].metadata_initialized = true;
                        if let Some(state_atom) = vm.jit_shared.states.get(idx) {
                            state_atom.store(JitSharedTable::STATE_UNSUPPORTED, Ordering::Release);
                        }
                        return None;
                    }
                    if compiled_fn.instructions.is_empty() {
                        vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                        vm.jit_call_cache[idx].metadata_initialized = true;
                        if let Some(state_atom) = vm.jit_shared.states.get(idx) {
                            state_atom.store(JitSharedTable::STATE_UNSUPPORTED, Ordering::Release);
                        }
                        if vm.jit_strict {
                            return Some(Err(jit_strict_trap(vm, func_id, "empty function body")));
                        }
                        return None;
                    }
                    entry.has_loop = function_has_loop(compiled_fn);
                    entry.metadata_initialized = true;
                    vm.jit_call_cache[idx].has_loop = entry.has_loop;
                    vm.jit_call_cache[idx].metadata_initialized = true;
                }

                let call_count = vm.jit_shared.call_counts.get(idx).map_or(1, |counter| {
                    counter.fetch_add(1, Ordering::Relaxed).saturating_add(1)
                });

                let trigger = match func_jit_mode {
                    JitMode::Off => false,
                    JitMode::Eager => true,
                    JitMode::Tiered => {
                        if vm.jit_strict {
                            entry.has_loop || call_count >= 50
                        } else {
                            let compiled_fn = vm.context.all_functions.get(idx)?;
                            call_count >= tiered_call_threshold(compiled_fn, entry.has_loop)
                        }
                    }
                };
                if !trigger {
                    return None;
                }
                let is_tiny_hot = vm
                    .context
                    .all_functions
                    .get(idx)
                    .is_some_and(|compiled_fn| compiled_fn.instructions.len() <= 64);
                if func_jit_mode == JitMode::Tiered
                    && !vm.jit_strict
                    && !is_tiny_hot
                    && vm.jit_shared.budget_exhausted()
                {
                    return None;
                }
                if func_jit_mode == JitMode::Tiered
                    && !vm.jit_strict
                    && let Some(shared_state) = vm.jit_shared.states.get(idx)
                {
                    if shared_state
                        .compare_exchange(
                            JitSharedTable::STATE_PENDING,
                            JitSharedTable::STATE_COMPILING,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_err()
                    {
                        return None;
                    }
                    // For medium/large non-entry functions in Tiered mode, compile asynchronously on
                    // the background JIT worker thread so the VM thread never stalls mid-execution.
                    // Tiny hot functions (<= 64 insts) compile synchronously so tight recursive/leaf
                    // helpers don't burn thousands of interpreted calls waiting on worker wakeup.
                    if let Some(entry_id) = vm
                        .context
                        .options
                        .binaries
                        .first()
                        .and_then(|bin| bin.entry_point_id)
                        && entry_id != func_id
                        && vm.context.all_functions.get(idx).is_some_and(|func| {
                            let len = func.instructions.len();
                            len > 64 && len <= 4096
                        })
                    {
                        let enqueued = vm.jit_shared.enqueue_bg_compile(BgCompileRequest {
                            context: std::sync::Arc::clone(&vm.context),
                            shared: std::sync::Arc::clone(&vm.jit_shared),
                            engine: std::sync::Arc::clone(&vm.jit_engine),
                            func_id,
                            osr_pc: None,
                        });
                        if !enqueued {
                            shared_state.store(JitSharedTable::STATE_PENDING, Ordering::Release);
                        }
                        return None;
                    }
                }

                let should_compile = {
                    let mut engine_guard = vm
                        .jit_engine
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    if engine_guard.is_none() {
                        let Some(engine) = JitEngine::try_new(vm) else {
                            vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                            if let Some(shared_state) = vm.jit_shared.states.get(idx) {
                                shared_state
                                    .store(JitSharedTable::STATE_UNSUPPORTED, Ordering::Release);
                            }
                            if vm.jit_strict {
                                return Some(Err(jit_strict_trap(
                                    vm,
                                    func_id,
                                    "JitEngine::try_new failed",
                                )));
                            }
                            return None;
                        };
                        *engine_guard = Some(Box::new(engine));
                    }
                    let engine = engine_guard.as_mut()?;
                    let Some(slot) = engine.slots.get_mut(idx) else {
                        vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                        if let Some(shared_state) = vm.jit_shared.states.get(idx) {
                            shared_state
                                .store(JitSharedTable::STATE_UNSUPPORTED, Ordering::Release);
                        }
                        if vm.jit_strict {
                            return Some(Err(jit_strict_trap(vm, func_id, "missing JIT slot")));
                        }
                        return None;
                    };
                    match slot.state {
                        JitCompileState::Unsupported => {
                            vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                            if vm.jit_strict {
                                let reason = engine
                                    .unsupported_reasons
                                    .get(&idx)
                                    .cloned()
                                    .unwrap_or_else(|| "marked unsupported".to_string());
                                return Some(Err(jit_strict_trap(vm, func_id, &reason)));
                            }
                            return None;
                        }
                        JitCompileState::Compiled => {
                            if let Some(sig) = slot.sig.as_ref()
                                && !slot.ptr.is_null()
                            {
                                entry.set_compiled(slot.ptr, sig);
                                vm.jit_call_cache[idx] = entry;
                                false
                            } else {
                                vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                                if vm.jit_strict {
                                    return Some(Err(jit_strict_trap(
                                        vm,
                                        func_id,
                                        "compiled slot missing pointer or signature",
                                    )));
                                }
                                return None;
                            }
                        }
                        JitCompileState::Pending => true,
                    }
                };

                if should_compile {
                    match compiler::ensure_compiled(vm, func_id) {
                        Some((ptr, sig)) => {
                            entry.set_compiled(ptr, &sig);
                            vm.jit_call_cache[idx] = entry;
                        }
                        None => {
                            vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                            if vm.jit_strict {
                                let reason = vm
                                    .jit_engine
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                                    .as_ref()
                                    .and_then(|eng| eng.unsupported_reasons.get(&idx).cloned())
                                    .unwrap_or_else(|| "compilation failed".to_string());
                                return Some(Err(jit_strict_trap(vm, func_id, &reason)));
                            }
                            return None;
                        }
                    }
                }
            }
        }
    }

    if entry.param_count as usize != arg_count || entry.ptr.is_null() {
        return None;
    }

    let param_slice: &[Option<RegType>] = &entry.param_types[..arg_count];
    if param_slice.len() != arg_count {
        return None;
    }

    let mut inline_args = [0u64; MAX_JIT_CALL_ARGS];
    let raw_args: &mut [u64] = &mut inline_args[..arg_count.max(4)];
    for (arg_idx, &reg_ty_opt) in param_slice.iter().enumerate() {
        let Some(reg_ty) = reg_ty_opt else {
            continue;
        };
        let val = vm.register_stack[caller_arg_start + arg_idx];
        match value_to_jit_bits(val, reg_ty) {
            Ok(bits) => raw_args[arg_idx] = bits,
            Err(_) => {
                vm.jit_call_cache[idx].state = JitCompileState::Unsupported;
                let reason = format!(
                    "runtime argument {} type mismatch (expected {:?}, got {:?})",
                    arg_idx, reg_ty, val
                );
                let mut engine_guard = vm
                    .jit_engine
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if let Some(engine) = engine_guard.as_mut() {
                    engine.mark_unsupported_with_reason(idx, reason.clone());
                }
                drop(engine_guard);
                if vm.jit_strict {
                    return Some(Err(jit_strict_trap(vm, func_id, &reason)));
                }
                return None;
            }
        }
    }

    let mut jit_ctx = JitContext::from_vm(vm);
    let ret_bits = if arg_count <= 4 {
        type JitFn4 = unsafe extern "C" fn(*mut JitContext, u64, u64, u64, u64) -> u64;
        // SAFETY: `entry.ptr` was finalized by `JITModule` with signature `(ptr, i64, i64, i64, i64) -> i64`.
        let jit_fn: JitFn4 = unsafe { std::mem::transmute(entry.ptr) };
        unsafe {
            jit_fn(
                &mut jit_ctx,
                raw_args[0],
                raw_args[1],
                raw_args[2],
                raw_args[3],
            )
        }
    } else {
        type JitFnMany = unsafe extern "C" fn(*mut JitContext, *const u64, u32) -> u64;
        // SAFETY: `entry.ptr` was finalized by `JITModule` with signature `(ptr, ptr, i32) -> i64`.
        let jit_fn: JitFnMany = unsafe { std::mem::transmute(entry.ptr) };
        unsafe { jit_fn(&mut jit_ctx, raw_args.as_ptr(), arg_count as u32) }
    };
    jit_ctx.sync_to_vm(vm);

    if vm.halted {
        return Some(Ok(()));
    }

    if jit_ctx.has_trap != 0 {
        let trap = jit_ctx
            .pending_trap
            .take()
            .unwrap_or_else(VmTrap::null_reference);
        return Some(Err(trap));
    }

    let ret_val = if entry.returns_bool {
        Value::Bool((ret_bits & 1) != 0)
    } else {
        match entry.return_type {
            Some(ret_ty) => jit_bits_to_value(ret_bits, ret_ty),
            None => Value::Null,
        }
    };

    if caller_dst != u16::MAX {
        if let Some(frame) = vm.call_frames.last() {
            let dst_idx = frame.register_base as usize + caller_dst as usize;
            if dst_idx < vm.register_stack.len() {
                vm.register_stack[dst_idx] = ret_val;
            }
        }
    } else {
        vm.last_return_value = ret_val;
    }
    Some(Ok(()))
}

/// Attempts to run the current top-of-stack entrypoint frame (`call_frames.len() == 1`) in JIT.
#[inline(never)]
pub(crate) fn try_run_entry_jit(
    vm: &mut VirtualMachine,
    target_depth: usize,
) -> Option<Result<(), VmTrap>> {
    if vm.call_frames.len() != target_depth + 1 {
        return None;
    }
    let frame = *vm.call_frames.last()?;
    let func_id = frame.function_id;
    if vm.effective_jit_mode(func_id) == JitMode::Off {
        return None;
    }
    let arg_count = vm.context.all_functions.get(func_id as usize)?.param_count as usize;
    let caller_arg_start = frame.register_base as usize;
    let res = try_invoke_jit(vm, func_id, u16::MAX, caller_arg_start, arg_count)?;
    if res.is_ok() {
        let _ = vm.call_frames.pop();
    } else if target_depth == 0
        && let Some(Value::Ref(addr)) = vm.pending_jit_exception.take()
        && addr > 0
    {
        let _ = vm.release_reference(addr);
    }
    Some(res)
}

/// Attempts On-Stack Replacement (OSR) at `target_pc` for the active frame, or schedules
/// background OSR compilation when running in `JitMode::Tiered`.
pub(crate) fn try_osr_enter_or_schedule(
    vm: &mut VirtualMachine,
    func_id: u32,
    target_pc: usize,
) -> Option<Result<Value, VmTrap>> {
    use std::sync::atomic::Ordering;

    if vm.effective_jit_mode(func_id) != JitMode::Tiered || vm.jit_strict {
        return None;
    }
    let idx = func_id as usize;
    let osr_ptr_atom = vm.jit_shared.osr_ptrs.get(idx)?;
    let osr_ptr = osr_ptr_atom.load(Ordering::Acquire) as *const u8;
    let compiled_pc = vm.jit_shared.osr_pcs.get(idx)?.load(Ordering::Acquire);
    if !osr_ptr.is_null() && compiled_pc == target_pc as u32 {
        let reg_types = vm.jit_shared.osr_reg_types.get(idx)?.get()?;
        let frame = *vm.call_frames.last()?;
        let reg_base = frame.register_base as usize;
        let num_regs = reg_types.len();
        if reg_base + num_regs > vm.register_stack.len() {
            return None;
        }
        let mut reg_words = vec![0u64; num_regs.max(1)];
        for (reg_idx, &ty_code) in reg_types.iter().enumerate() {
            if ty_code >= 5 {
                continue;
            }
            let reg_ty = RegType::from_code(u32::from(ty_code));
            let val = vm.register_stack[reg_base + reg_idx];
            let Ok(bits) = value_to_jit_bits(val, reg_ty) else {
                return None;
            };
            reg_words[reg_idx] = bits;
        }
        // Transfer reference ownership from the interpreter frame into JIT OSR execution.
        let skipped_regs: Vec<usize> = reg_types
            .iter()
            .enumerate()
            .filter_map(|(reg_idx, &ty_code)| (ty_code >= 5).then_some(reg_idx))
            .collect();
        for reg_idx in 0..num_regs {
            if skipped_regs.contains(&reg_idx)
                && let Value::Ref(addr) = vm.register_stack[reg_base + reg_idx]
                && addr > 0
            {
                let _ = vm.release_reference(addr);
            }
            vm.register_stack[reg_base + reg_idx] = Value::Null;
        }

        let mut jit_ctx = JitContext::from_vm(vm);
        type OsrEntryFn = unsafe extern "C" fn(*mut JitContext, *const u64) -> u64;
        // SAFETY: `osr_ptr` was finalized by `JITModule` with signature `(ptr, ptr) -> i64`.
        let osr_fn: OsrEntryFn = unsafe { std::mem::transmute(osr_ptr) };
        let ret_bits = unsafe { osr_fn(&mut jit_ctx, reg_words.as_ptr()) };
        jit_ctx.sync_to_vm(vm);

        if vm.halted {
            return Some(Ok(Value::Null));
        }
        if jit_ctx.has_trap != 0 {
            let trap = jit_ctx
                .pending_trap
                .take()
                .unwrap_or_else(VmTrap::null_reference);
            return Some(Err(trap));
        }
        let ret_code = vm.jit_shared.osr_ret_types[idx].load(Ordering::Acquire);
        let ret_val = if ret_code == 5 {
            Value::Bool((ret_bits & 1) != 0)
        } else if ret_code >= 6 {
            Value::Null
        } else {
            jit_bits_to_value(ret_bits, RegType::from_code(u32::from(ret_code)))
        };
        return Some(Ok(ret_val));
    }

    if compiled_pc == u32::MAX && !vm.jit_shared.budget_exhausted() {
        let compiled_fn = vm.context.all_functions.get(idx)?;
        if !compiled_fn.exception_handlers.is_empty() {
            return None;
        }
        if vm.jit_shared.osr_pcs[idx]
            .compare_exchange(
                u32::MAX,
                target_pc as u32,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
        {
            let enqueued = vm.jit_shared.enqueue_bg_compile(BgCompileRequest {
                context: std::sync::Arc::clone(&vm.context),
                shared: std::sync::Arc::clone(&vm.jit_shared),
                engine: std::sync::Arc::clone(&vm.jit_engine),
                func_id,
                osr_pc: Some(target_pc),
            });
            if !enqueued {
                vm.jit_shared.osr_pcs[idx].store(u32::MAX, Ordering::Release);
            }
        }
    }
    None
}

unsafe extern "C" fn rt_alloc_object(
    ctx_ptr: *mut JitContext,
    vtable_id: u32,
    size: u32,
    is_pod: u8,
) -> u32 {
    // SAFETY: `ctx_ptr` is a valid pointer to `JitContext` on the caller stack.
    let ctx = unsafe { &mut *ctx_ptr };
    // SAFETY: `ctx.vm_ptr` points to the active `VirtualMachine` for the duration of JIT execution.
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    vm.jit_slow_allocs += 1;
    let tag = if is_pod != 0 {
        BlockTag::ObjectPod
    } else {
        BlockTag::Object
    };
    match alloc_object_trap(&mut vm.heap, size as usize, tag, vtable_id) {
        Ok(addr) => {
            let aligned_payload = ((size as usize + 7) & !7).max(8);
            let required_block = 8 + aligned_payload;
            ctx.refresh_heap_min(vm, required_block);
            addr
        }
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_alloc_array(
    ctx_ptr: *mut JitContext,
    array_len: i32,
    elem_size: u32,
    type_tag: u32,
    vtable_id: u32,
) -> u32 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    vm.jit_slow_allocs += 1;
    if array_len < 0 {
        ctx.set_trap(VmTrap::index_out_of_bounds(i64::from(array_len), 0));
        return 0;
    }
    match alloc_array_trap(
        &mut vm.heap,
        array_len as usize,
        elem_size as usize,
        type_tag as u8,
        vtable_id as u16,
    ) {
        Ok(addr) => {
            ctx.refresh_heap(vm);
            addr
        }
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_acquire_spin_lock_slow(lock_ptr: *const std::sync::atomic::AtomicU32) {
    if lock_ptr.is_null() {
        return;
    }
    // SAFETY: `lock_ptr` points to an aligned 32-bit spin-lock field inside the shared VM heap buffer.
    let lock_atomic = unsafe { &*lock_ptr };
    let mut spin_count: u32 = 0;
    loop {
        if lock_atomic
            .compare_exchange_weak(
                0,
                1,
                std::sync::atomic::Ordering::Acquire,
                std::sync::atomic::Ordering::Relaxed,
            )
            .is_ok()
        {
            return;
        }
        spin_count = spin_count.wrapping_add(1);
        if spin_count < 64 {
            std::hint::spin_loop();
        } else {
            std::thread::yield_now();
        }
    }
}

unsafe extern "C" fn rt_inc_ref(ctx_ptr: *mut JitContext, addr: u32) {
    if addr == 0 {
        return;
    }
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    if let Err(trap) = inc_ref_inline(&mut vm.heap, addr, vm.cycle_collector_enabled) {
        ctx.set_trap(trap);
    }
}

unsafe extern "C" fn rt_dec_ref(ctx_ptr: *mut JitContext, addr: u32) {
    if addr == 0 {
        return;
    }
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    if vm.heap.is_multithreaded() {
        if ctx.has_trap == 0 {
            ctx.sync_to_vm(vm);
        }
        if let Err(trap) = vm.release_reference_cold(addr) {
            ctx.set_trap(trap);
        } else if ctx.has_trap == 0 {
            ctx.refresh_heap(vm);
        }
        return;
    }
    let addr_usize = addr as usize;
    if addr_usize < 8 || addr_usize > vm.heap.buffer.len() {
        ctx.set_trap(VmTrap::null_reference());
        return;
    }
    // SAFETY: `addr_usize >= 8 && addr_usize <= vm.heap.buffer.len()` checked above.
    let word_ptr = unsafe {
        vm.heap
            .buffer
            .as_mut_ptr()
            .add(addr_usize - 4)
            .cast::<u32>()
    };
    let tag_and_ref = unsafe { u32::from_le(std::ptr::read_unaligned(word_ptr)) };
    let ref_count = tag_and_ref & crate::memory::MAX_REF_COUNT;
    if ref_count > 1 && ref_count < crate::memory::MAX_REF_COUNT {
        let updated = (tag_and_ref & !crate::memory::MAX_REF_COUNT) | (ref_count - 1);
        unsafe {
            std::ptr::write_unaligned(word_ptr, updated.to_le());
        }
        if vm.cycle_collector_enabled
            && ((updated >> 26) & 3) != 3
            && crate::memory::layout::can_contain_references(BlockTag::from_nibble(
                ((updated >> 28) & 0x0F) as u8,
            ))
        {
            if ctx.has_trap == 0 {
                ctx.sync_to_vm(vm);
            }
            if let Err(trap) = vm.push_purple_candidate_cold(addr, updated) {
                ctx.set_trap(trap);
            } else if ctx.has_trap == 0 {
                ctx.refresh_heap(vm);
            }
        }
    } else if ref_count == 1 {
        if ctx.has_trap == 0 {
            ctx.sync_to_vm(vm);
        }
        if let Err(trap) = vm.release_reference_cold(addr) {
            ctx.set_trap(trap);
        } else if ctx.has_trap == 0 {
            ctx.refresh_heap(vm);
        }
    }
}

unsafe extern "C" fn rt_get_static(ctx_ptr: *mut JitContext, abs_offset: u32) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    match vm.heap.read_u64(abs_offset) {
        Ok(raw) => raw,
        Err(err) => {
            ctx.set_trap(VmTrap::from_error(err));
            0
        }
    }
}

unsafe extern "C" fn rt_set_static(ctx_ptr: *mut JitContext, abs_offset: u32, raw_val: u64) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    if let Err(err) = vm.heap.write_u64(abs_offset, raw_val) {
        ctx.set_trap(VmTrap::from_error(err));
    }
}

unsafe extern "C" fn rt_load_const(ctx_ptr: *mut JitContext, binary_id: u32, pool_idx: u32) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    match vm.const_pool_cache[binary_id as usize][pool_idx as usize] {
        Value::I32(num) => num as u32 as u64,
        Value::Bool(flag) => u64::from(flag),
        Value::I64(num) => num as u64,
        Value::F64(num) => num.to_bits(),
        Value::Ref(addr) => u64::from(addr),
        _ => 0,
    }
}

#[inline(always)]
fn decode_jit_arg(
    raw_word: u64,
    arg_idx: usize,
    arg_types_mask: u64,
    bool_args_mask: u32,
) -> Value {
    let reg_ty = if arg_idx < MAX_JIT_CALL_ARGS {
        RegType::from_code((arg_types_mask >> (arg_idx * 3)) as u32)
    } else {
        RegType::Boxed
    };
    if reg_ty == RegType::I32
        && arg_idx < MAX_JIT_CALL_ARGS
        && (bool_args_mask & (1u32 << arg_idx)) != 0
    {
        Value::Bool((raw_word & 1) != 0)
    } else {
        jit_bits_to_value(raw_word, reg_ty)
    }
}

#[inline(always)]
unsafe fn marshal_jit_args(
    vm: &mut VirtualMachine,
    args_ptr: *const u64,
    count: usize,
    arg_types_mask: u64,
    bool_args_mask: u32,
) -> usize {
    let arg_start = vm.register_stack.len();
    vm.register_stack
        .resize(arg_start + count.max(1), Value::Null);
    for arg_idx in 0..count {
        // SAFETY: `args_ptr` points to `count` `u64` raw JIT register words on caller stack.
        let raw_word = unsafe { *args_ptr.add(arg_idx) };
        vm.register_stack[arg_start + arg_idx] =
            decode_jit_arg(raw_word, arg_idx, arg_types_mask, bool_args_mask);
    }
    arg_start
}

#[inline(always)]
unsafe fn write_jit_return_value(
    ctx: &mut JitContext,
    vm: &mut VirtualMachine,
    ret_val: Value,
    out_ptr: *mut u64,
    ret_type_code: u32,
) -> Result<(), VmTrap> {
    let ret_type_code = ret_type_code & 0xF;
    let ret_raw = if ret_type_code < 5 {
        if matches!(ret_val, Value::Null) && ret_type_code != RegType::Boxed.to_code() {
            0
        } else {
            value_to_jit_bits(ret_val, RegType::from_code(ret_type_code))?
        }
    } else {
        0
    };
    if !out_ptr.is_null() {
        // SAFETY: `out_ptr` points to a valid `u64` slot on caller stack.
        unsafe {
            *out_ptr = ret_raw;
        }
    }
    ctx.refresh_heap(vm);
    Ok(())
}

unsafe fn finish_jit_slow_return(
    ctx: &mut JitContext,
    vm: &mut VirtualMachine,
    arg_start: usize,
    out_ptr: *mut u64,
    ret_type_code: u32,
) -> u8 {
    let ret_val = vm.last_return_value;
    vm.register_stack.truncate(arg_start);
    if let Err(trap) = unsafe { write_jit_return_value(ctx, vm, ret_val, out_ptr, ret_type_code) } {
        if let Value::Ref(addr) = ret_val
            && addr > 0
        {
            let _ = vm.release_reference(addr);
        }
        ctx.set_trap(trap);
        return 1;
    }
    if (ret_type_code & 0xF) >= 5
        && let Value::Ref(addr) = ret_val
        && addr > 0
    {
        let _ = vm.release_reference(addr);
    }
    0
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
unsafe fn invoke_native_callback_from_jit(
    ctx: &mut JitContext,
    vm: &mut VirtualMachine,
    native_callback: crate::native::NativeCallback,
    args_ptr: *const u64,
    count: usize,
    out_ptr: *mut u64,
    arg_types_mask: u64,
    ret_type_code: u32,
) -> u8 {
    vm.record_native_call();
    let bool_args_mask = ret_type_code >> 4;
    let invoke_res = if count <= 16 {
        let mut stack_args = [Value::Null; 16];
        for (arg_idx, slot) in stack_args.iter_mut().enumerate().take(count) {
            let raw_word = unsafe { *args_ptr.add(arg_idx) };
            *slot = decode_jit_arg(raw_word, arg_idx, arg_types_mask, bool_args_mask);
        }
        native_callback.invoke(vm, &stack_args[..count])
    } else {
        let mut heap_args = Vec::with_capacity(count);
        for arg_idx in 0..count {
            let raw_word = unsafe { *args_ptr.add(arg_idx) };
            heap_args.push(decode_jit_arg(
                raw_word,
                arg_idx,
                arg_types_mask,
                bool_args_mask,
            ));
        }
        native_callback.invoke(vm, &heap_args)
    };
    match invoke_res {
        Ok(ret_val) => {
            if vm.halted {
                if let Value::Ref(addr) = ret_val
                    && addr > 0
                {
                    let _ = vm.release_reference(addr);
                }
                ctx.refresh_heap(vm);
                ctx.has_trap = 1;
                ctx.pending_trap = None;
                return 1;
            }
            vm.last_return_value = ret_val;
            if let Err(trap) =
                unsafe { write_jit_return_value(ctx, vm, ret_val, out_ptr, ret_type_code) }
            {
                if let Value::Ref(addr) = ret_val
                    && addr > 0
                {
                    let _ = vm.release_reference(addr);
                }
                ctx.set_trap(trap);
                return 1;
            }
            if (ret_type_code & 0xF) >= 5
                && let Value::Ref(addr) = ret_val
                && addr > 0
            {
                let _ = vm.release_reference(addr);
            }
            0
        }
        Err(err) => {
            ctx.set_trap(VmTrap::from_error(err));
            1
        }
    }
}

unsafe fn dispatch_func_from_jit_slow(
    ctx: &mut JitContext,
    vm: &mut VirtualMachine,
    func_id: u32,
    arg_start: usize,
    count: usize,
    out_ptr: *mut u64,
    ret_type_code: u32,
) -> u8 {
    vm.jit_slow_calls += 1;
    if vm.effective_jit_mode(func_id) != JitMode::Off
        && count <= MAX_JIT_CALL_ARGS
        && let Some(jit_res) = try_invoke_jit(vm, func_id, u16::MAX, arg_start, count)
    {
        if let Err(trap) = jit_res {
            vm.register_stack.truncate(arg_start);
            ctx.set_trap(trap);
            return 1;
        }
        return unsafe { finish_jit_slow_return(ctx, vm, arg_start, out_ptr, ret_type_code) };
    }

    let base_depth = vm.call_frames.len();
    if let Err(trap) = vm.dispatch_call_slow(func_id, u16::MAX, arg_start, count) {
        vm.register_stack.truncate(arg_start);
        ctx.set_trap(trap);
        return 1;
    }
    if vm.call_frames.len() > base_depth
        && let Err(trap) = if vm.is_metering_enabled() {
            vm.run_fast_trap::<false, false, true>(base_depth)
        } else {
            vm.run_fast_trap::<false, false, false>(base_depth)
        }
    {
        vm.register_stack.truncate(arg_start);
        ctx.set_trap(trap);
        return 1;
    }
    if vm.halted {
        vm.register_stack.truncate(arg_start);
        ctx.has_trap = 1;
        ctx.pending_trap = None;
        return 1;
    }
    unsafe { finish_jit_slow_return(ctx, vm, arg_start, out_ptr, ret_type_code) }
}

unsafe extern "C" fn rt_call_slow(
    ctx_ptr: *mut JitContext,
    func_id: u32,
    args_ptr: *const u64,
    arg_count: u32,
    out_ptr: *mut u64,
    arg_types_mask: u64,
    ret_type_code: u32,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let count = arg_count as usize;
    let bool_args_mask = ret_type_code >> 4;
    let arg_start =
        unsafe { marshal_jit_args(vm, args_ptr, count, arg_types_mask, bool_args_mask) };
    unsafe {
        dispatch_func_from_jit_slow(ctx, vm, func_id, arg_start, count, out_ptr, ret_type_code)
    }
}

unsafe extern "C" fn rt_call_symbol_slow(
    ctx_ptr: *mut JitContext,
    binary_id: u32,
    sym_idx: u32,
    args_ptr: *const u64,
    arg_count: u32,
    out_ptr: *mut u64,
    arg_types_mask: u64,
    ret_type_code: u32,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let count = arg_count as usize;
    if let Some(&native_fn) = vm
        .extern_call_cache
        .get(&(binary_id as usize, sym_idx as usize))
    {
        return unsafe {
            invoke_native_callback_from_jit(
                ctx,
                vm,
                native_fn,
                args_ptr,
                count,
                out_ptr,
                arg_types_mask,
                ret_type_code,
            )
        };
    }
    let bool_args_mask = ret_type_code >> 4;
    let arg_start =
        unsafe { marshal_jit_args(vm, args_ptr, count, arg_types_mask, bool_args_mask) };
    match vm.jit_resolve_symbol_call(binary_id as usize, sym_idx as usize, arg_start, count) {
        Ok(Some(func_id)) => unsafe {
            dispatch_func_from_jit_slow(ctx, vm, func_id, arg_start, count, out_ptr, ret_type_code)
        },
        Ok(None) => {
            if vm.halted {
                // Propagate halt from native symbol calls (e.g. exit) immediately so JIT does not
                // continue executing subsequent instructions.
                vm.register_stack.truncate(arg_start);
                ctx.refresh_heap(vm);
                ctx.has_trap = 1;
                ctx.pending_trap = None;
                return 1;
            }
            unsafe { finish_jit_slow_return(ctx, vm, arg_start, out_ptr, ret_type_code) }
        }
        Err(trap) => {
            vm.register_stack.truncate(arg_start);
            ctx.set_trap(trap);
            1
        }
    }
}

unsafe extern "C" fn rt_call_virtual_slow(
    ctx_ptr: *mut JitContext,
    raw_target: u32,
    args_ptr: *const u64,
    arg_count: u32,
    out_ptr: *mut u64,
    arg_types_mask: u64,
    ret_type_code: u32,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let count = arg_count as usize;
    let bool_args_mask = ret_type_code >> 4;
    let arg_start =
        unsafe { marshal_jit_args(vm, args_ptr, count, arg_types_mask, bool_args_mask) };
    let obj_addr = match vm.register_stack.get(arg_start) {
        Some(Value::Ref(addr)) => *addr,
        _ => 0,
    };
    match vm.jit_resolve_virtual(obj_addr, raw_target as u16) {
        Ok(func_id) => unsafe {
            dispatch_func_from_jit_slow(ctx, vm, func_id, arg_start, count, out_ptr, ret_type_code)
        },
        Err(trap) => {
            vm.register_stack.truncate(arg_start);
            ctx.set_trap(trap);
            1
        }
    }
}

unsafe extern "C" fn rt_call_interface_slow(
    ctx_ptr: *mut JitContext,
    target: u32,
    args_ptr: *const u64,
    arg_count: u32,
    out_ptr: *mut u64,
    arg_types_mask: u64,
    ret_type_code: u32,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let count = arg_count as usize;
    let bool_args_mask = ret_type_code >> 4;
    let arg_start =
        unsafe { marshal_jit_args(vm, args_ptr, count, arg_types_mask, bool_args_mask) };
    let obj_addr = match vm.register_stack.get(arg_start) {
        Some(Value::Ref(addr)) => *addr,
        _ => 0,
    };
    match vm.jit_resolve_interface(obj_addr, target as u16) {
        Ok(func_id) => unsafe {
            dispatch_func_from_jit_slow(ctx, vm, func_id, arg_start, count, out_ptr, ret_type_code)
        },
        Err(trap) => {
            vm.register_stack.truncate(arg_start);
            ctx.set_trap(trap);
            1
        }
    }
}

#[inline(always)]
fn sig_matches_caller(
    sig: &JitFuncSig,
    arg_count: usize,
    expected_arg_mask: u32,
    expected_ret_code: u32,
) -> bool {
    if sig.param_types.len() != arg_count {
        return false;
    }
    for (arg_idx, &param_ty_opt) in sig.param_types.iter().enumerate() {
        if let Some(param_ty) = param_ty_opt {
            let caller_ty = RegType::from_code((expected_arg_mask >> (arg_idx * 3)) & 0x7);
            if caller_ty != param_ty {
                return false;
            }
        }
    }
    if expected_ret_code < 5 {
        let caller_ret = RegType::from_code(expected_ret_code);
        match sig.return_type {
            Some(callee_ret) if callee_ret != caller_ret => return false,
            None if caller_ret == RegType::Boxed => return false,
            _ => {}
        }
    } else if matches!(sig.return_type, Some(RegType::Ref | RegType::Boxed)) {
        // Force slow path so `finish_jit_slow_return` releases unused owned Ref/Boxed returns.
        return false;
    }
    true
}

#[inline(always)]
fn resolve_jit_target_ptr(
    vm: &mut VirtualMachine,
    func_id: u32,
    arg_count: usize,
    expected_arg_mask: u32,
    expected_ret_code: u32,
) -> *const u8 {
    use std::sync::atomic::Ordering;
    let idx = func_id as usize;
    if let Some(ptr_atom) = vm.jit_shared.ptrs.get(idx) {
        let ptr = ptr_atom.load(Ordering::Acquire) as *const u8;
        if !ptr.is_null() {
            let matches_sig = vm.jit_shared.sigs[idx].get().is_some_and(|sig| {
                sig_matches_caller(sig, arg_count, expected_arg_mask, expected_ret_code)
            });
            return if matches_sig { ptr } else { std::ptr::null() };
        }
        let state = vm.jit_shared.states[idx].load(Ordering::Acquire);
        if state == JitSharedTable::STATE_UNSUPPORTED
            || (state == JitSharedTable::STATE_COMPILING && !vm.jit_strict)
        {
            return std::ptr::null();
        }
    }

    let func_jit_mode = vm.effective_jit_mode(func_id);
    if func_jit_mode == JitMode::Off {
        return std::ptr::null();
    }
    let Some(compiled_fn) = vm.context.all_functions.get(idx) else {
        return std::ptr::null();
    };
    if vm
        .context
        .function_meta
        .get(idx)
        .is_some_and(|meta| meta.native_fn.is_some())
    {
        return std::ptr::null();
    }
    let call_count = vm.jit_shared.call_counts.get(idx).map_or(1, |counter| {
        counter.fetch_add(1, Ordering::Relaxed).saturating_add(1)
    });
    let has_loop = function_has_loop(compiled_fn);
    let should_compile = match func_jit_mode {
        JitMode::Off => false,
        JitMode::Eager => true,
        JitMode::Tiered => {
            if vm.jit_strict {
                has_loop || call_count >= 50
            } else {
                !vm.jit_shared.budget_exhausted()
                    && call_count >= tiered_call_threshold(compiled_fn, has_loop)
            }
        }
    };
    if should_compile
        && let Some((ptr, sig)) = compiler::ensure_compiled(vm, func_id)
        && sig_matches_caller(&sig, arg_count, expected_arg_mask, expected_ret_code)
    {
        return ptr;
    }
    std::ptr::null()
}

unsafe extern "C" fn rt_prepare_cabi_call(ctx_ptr: *mut JitContext) -> *mut std::ffi::c_void {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    if ctx.jit_alloc_count != 0 {
        ctx.sync_to_vm(vm);
    }
    if ctx.c_vm_context_ptr.is_null() {
        let (handle, mut c_ctx) = crate::native::ffi::build_vm_context_pair(ctx.vm_ptr);
        let raw_ctx_ptr: *mut std::ffi::c_void = (&raw mut *c_ctx).cast::<std::ffi::c_void>();
        ctx.c_vm_context_ptr = raw_ctx_ptr;
        ctx._c_vm_handle = Some(handle);
        ctx._c_vm_context = Some(c_ctx);
    }
    ctx.c_vm_context_ptr
}

unsafe extern "C" fn rt_resolve_jit_direct_fn(
    ctx_ptr: *mut JitContext,
    func_id: u32,
    arg_count: u32,
    expected_arg_mask: u32,
    expected_ret_code: u32,
) -> *const u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    resolve_jit_target_ptr(
        vm,
        func_id,
        arg_count as usize,
        expected_arg_mask,
        expected_ret_code,
    )
}

unsafe extern "C" fn rt_resolve_jit_virtual_fn(
    ctx_ptr: *mut JitContext,
    obj_addr: u32,
    raw_target: u32,
    arg_count: u32,
    expected_arg_mask: u32,
    expected_ret_code: u32,
    pic_slot_ptr: *const JitPicSlot,
) -> *const u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    match vm.jit_resolve_virtual(obj_addr, raw_target as u16) {
        Ok(func_id) => {
            let target_ptr = resolve_jit_target_ptr(
                vm,
                func_id,
                arg_count as usize,
                expected_arg_mask,
                expected_ret_code,
            );
            if !target_ptr.is_null()
                && !pic_slot_ptr.is_null()
                && let Ok(vtable_id) = vm.heap.read_u32(obj_addr)
            {
                // SAFETY: `pic_slot_ptr` points to a heap-boxed `JitPicSlot` owned by `JitEngine`
                // and kept alive for the lifetime of all compiled code referencing it.
                unsafe { (*pic_slot_ptr).insert(vtable_id, target_ptr as usize) };
            }
            target_ptr
        }
        Err(trap) => {
            ctx.set_trap(trap);
            std::ptr::null()
        }
    }
}

unsafe extern "C" fn rt_resolve_jit_interface_fn(
    ctx_ptr: *mut JitContext,
    obj_addr: u32,
    target: u32,
    arg_count: u32,
    expected_arg_mask: u32,
    expected_ret_code: u32,
    pic_slot_ptr: *const JitPicSlot,
) -> *const u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    match vm.jit_resolve_interface(obj_addr, target as u16) {
        Ok(func_id) => {
            let target_ptr = resolve_jit_target_ptr(
                vm,
                func_id,
                arg_count as usize,
                expected_arg_mask,
                expected_ret_code,
            );
            if !target_ptr.is_null()
                && !pic_slot_ptr.is_null()
                && let Ok(vtable_id) = vm.heap.read_u32(obj_addr)
            {
                // SAFETY: `pic_slot_ptr` points to a heap-boxed `JitPicSlot` owned by `JitEngine`
                // and kept alive for the lifetime of all compiled code referencing it.
                unsafe { (*pic_slot_ptr).insert(vtable_id, target_ptr as usize) };
            }
            target_ptr
        }
        Err(trap) => {
            ctx.set_trap(trap);
            std::ptr::null()
        }
    }
}

unsafe extern "C" fn rt_set_field_ref(
    ctx_ptr: *mut JitContext,
    obj_addr: u32,
    offset: u32,
    new_addr: u32,
    is_move: u8,
) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    if let Err(trap) = vm.jit_set_field_ref(obj_addr, offset as usize, new_addr, is_move != 0) {
        ctx.set_trap(trap);
    } else {
        ctx.refresh_heap(vm);
    }
}

unsafe extern "C" fn rt_get_array_slow(
    ctx_ptr: *mut JitContext,
    arr_addr: u32,
    index_i64: i64,
    expected_ty_code: u32,
) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    match vm.jit_get_array_slow(arr_addr, index_i64) {
        Ok(val) => {
            if matches!(val, Value::Null) {
                if expected_ty_code == RegType::Boxed.to_code() {
                    Value::TAG_NULL
                } else {
                    0
                }
            } else {
                match value_to_jit_bits(val, RegType::from_code(expected_ty_code)) {
                    Ok(bits) => bits,
                    Err(trap) => {
                        ctx.set_trap(trap);
                        0
                    }
                }
            }
        }
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_set_array_slow(
    ctx_ptr: *mut JitContext,
    arr_addr: u32,
    index_i64: i64,
    raw_val: u64,
    val_ty_code: u32,
    is_move: u8,
) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let reg_ty = RegType::from_code(val_ty_code & 0xFFFF);
    let val = if reg_ty == RegType::I32 && (val_ty_code >> 16) != 0 {
        Value::Bool(raw_val != 0)
    } else {
        jit_bits_to_value(raw_val, reg_ty)
    };
    if let Err(trap) = vm.jit_set_array_slow(arr_addr, index_i64, val, is_move != 0) {
        ctx.set_trap(trap);
    } else {
        ctx.refresh_heap(vm);
    }
}

unsafe extern "C" fn rt_string_eq(ctx_ptr: *mut JitContext, left_addr: u32, right_addr: u32) -> u8 {
    if left_addr == right_addr {
        return 1;
    }
    if left_addr == 0 || right_addr == 0 {
        return 0;
    }
    let ctx = unsafe { &*ctx_ptr };
    let vm = unsafe { &*ctx.vm_ptr };
    let Ok(left_str) = vm.heap.read_string(left_addr) else {
        return 0;
    };
    let Ok(right_str) = vm.heap.read_string(right_addr) else {
        return 0;
    };
    u8::from(left_str == right_str)
}

unsafe extern "C" fn rt_trap_null(ctx_ptr: *mut JitContext) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    ctx.set_trap(VmTrap::null_reference());
}

unsafe extern "C" fn rt_trap_div_zero(ctx_ptr: *mut JitContext) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    ctx.set_trap(VmTrap::divide_by_zero());
}

unsafe extern "C" fn rt_trap_oob(ctx_ptr: *mut JitContext, idx: i64, len: usize) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    ctx.set_trap(VmTrap::index_out_of_bounds(idx, len));
}

unsafe extern "C" fn rt_trap_neg_shift(ctx_ptr: *mut JitContext) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    ctx.set_trap(VmTrap::from_error(
        crate::exceptions::RuntimeError::InvalidOperand {
            operation: "shift",
            reason: "negative shift count is invalid".to_string(),
        },
    ));
}

unsafe extern "C" fn rt_trap_stack_overflow(ctx_ptr: *mut JitContext) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    ctx.set_trap(VmTrap::from_error(
        crate::exceptions::RuntimeError::StackOverflow {
            current_depth: ctx.max_call_depth as usize,
            max_depth: ctx.max_call_depth as usize,
        },
    ));
}

unsafe extern "C" fn rt_trap_type_mismatch(
    ctx_ptr: *mut JitContext,
    raw_bits: u64,
    expected_code: u32,
) {
    if ctx_ptr.is_null() {
        return;
    }
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let val = Value::from_raw_u64(raw_bits);
    let expected = match RegType::from_code(expected_code) {
        RegType::I32 => "int32",
        RegType::I64 => "int64",
        RegType::F64 => "float64",
        RegType::Ref => "ref",
        RegType::Boxed => "any",
    };
    ctx.set_trap(VmTrap::type_mismatch(expected, &val));
}

unsafe extern "C" fn rt_drain_pending_native_error(ctx_ptr: *mut JitContext, boxed_ret: u64) {
    if ctx_ptr.is_null() {
        return;
    }
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let pending_err = vm.pending_native_error.take();
    if pending_err.is_some() || ctx.has_trap != 0 {
        if let Value::Ref(addr) = Value::from_raw_u64(boxed_ret)
            && addr > 0
        {
            let _ = vm.release_reference(addr);
        }
        if let Some(err) = pending_err {
            ctx.sync_to_vm(vm);
            ctx.set_trap(VmTrap::from_error(err));
        }
    }
    // Always refresh TLAB / bump_cursor after a native call taking SolixVmContext,
    // since it may have allocated on the heap or triggered cycle collection.
    ctx.refresh_heap(vm);
}

unsafe extern "C" fn rt_values_equal(lhs_bits: u64, rhs_bits: u64) -> u32 {
    let lhs = Value::from_raw_u64(lhs_bits);
    let rhs = Value::from_raw_u64(rhs_bits);
    u32::from(lhs.is_equal_to(&rhs))
}

unsafe extern "C" fn rt_box_i64(val: i64) -> u64 {
    const I48_MIN: i64 = -(1_i64 << 47);
    const I48_MAX: i64 = (1_i64 << 47) - 1;
    if (I48_MIN..=I48_MAX).contains(&val) {
        Value::TAG_I64 | ((val as u64) & 0x0000_FFFF_FFFF_FFFF)
    } else {
        Value::I64(val).to_raw_u64()
    }
}

unsafe extern "C" fn rt_get_tuple(
    ctx_ptr: *mut JitContext,
    tuple_addr: u32,
    elem_idx: u32,
    expected_ty_code: u32,
) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let tuple_val = if tuple_addr == 0 {
        Value::Null
    } else {
        Value::Ref(tuple_addr)
    };
    match vm.execute_get_tuple(tuple_val, elem_idx as usize) {
        Ok(val) => {
            if matches!(val, Value::Null) && expected_ty_code != RegType::Boxed.to_code() {
                0
            } else {
                match value_to_jit_bits(val, RegType::from_code(expected_ty_code)) {
                    Ok(bits) => bits,
                    Err(trap) => {
                        ctx.set_trap(trap);
                        0
                    }
                }
            }
        }
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_tuple_instanceof(
    ctx_ptr: *mut JitContext,
    tuple_addr: u32,
    index_i32: i32,
    flags: u8,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let tuple_val = if tuple_addr == 0 {
        Value::Null
    } else {
        Value::Ref(tuple_addr)
    };
    match vm.execute_tuple_instanceof(tuple_val, Value::I32(index_i32), flags) {
        Ok(matched) => u8::from(matched),
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_instanceof(
    ctx_ptr: *mut JitContext,
    raw_val: u64,
    val_ty_code: u32,
    flags: u8,
    target_vtable_id: u32,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let obj_val = jit_bits_to_value(raw_val, RegType::from_code(val_ty_code));
    if flags == 13 {
        let is_str = if let Value::Ref(addr) = obj_val
            && addr > 0
        {
            vm.heap
                .read_header(addr)
                .is_ok_and(|header| header.tag == crate::memory::BlockTag::String)
        } else {
            false
        };
        return u8::from(is_str);
    }
    match vm.execute_instanceof(obj_val, target_vtable_id) {
        Ok(matched) => u8::from(matched),
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_unpack_captures(
    ctx_ptr: *mut JitContext,
    out_ptr: *mut u64,
    cap_count: u32,
    cap_types_mask: u64,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let Some(closure_addr) = vm
        .call_frames
        .last()
        .and_then(|frame| frame.active_closure)
        .map(std::num::NonZeroU32::get)
    else {
        ctx.set_trap(VmTrap::null_reference());
        return 1;
    };
    let Ok(header) = vm.heap.read_header(closure_addr) else {
        ctx.set_trap(VmTrap::null_reference());
        return 1;
    };
    if header.tag != crate::memory::BlockTag::Closure {
        ctx.set_trap(VmTrap::type_mismatch("closure", &Value::Ref(closure_addr)));
        return 1;
    }
    let max_caps = (header.size.saturating_sub(8)) as usize / 16;
    if cap_count as usize > max_caps {
        ctx.set_trap(VmTrap::index_out_of_bounds(cap_count as i64, max_caps));
        return 1;
    }
    for idx in 0..cap_count as usize {
        let cell_addr = closure_addr + 8 + (idx * 16) as u32;
        let tag_raw = vm.heap.read_u64(cell_addr).unwrap_or(0);
        let payload_raw = vm.heap.read_u64(cell_addr + 8).unwrap_or(0);
        let cap_val = Value::from_tagged_parts(tag_raw, payload_raw);
        let reg_ty = if idx < 21 {
            RegType::from_code((cap_types_mask >> (idx * 3)) as u32)
        } else {
            RegType::Boxed
        };
        let bits = match value_to_jit_bits(cap_val, reg_ty) {
            Ok(bits) => bits,
            Err(trap) => {
                ctx.set_trap(trap);
                return 1;
            }
        };
        // SAFETY: `out_ptr` points to a stack buffer of at least `cap_count` `u64` slots.
        unsafe { *out_ptr.add(idx) = bits };
    }
    0
}

unsafe extern "C" fn rt_get_field_slow(
    ctx_ptr: *mut JitContext,
    obj_addr: u32,
    offset: u32,
    raw_flags: u8,
    expected_ty_code: u32,
) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    match vm.execute_get_field_slow(obj_addr, offset as usize, raw_flags) {
        Ok(val) => {
            if matches!(val, Value::Null) && expected_ty_code != RegType::Boxed.to_code() {
                0
            } else {
                match value_to_jit_bits(val, RegType::from_code(expected_ty_code)) {
                    Ok(bits) => bits,
                    Err(trap) => {
                        ctx.set_trap(trap);
                        0
                    }
                }
            }
        }
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_set_field_slow(
    ctx_ptr: *mut JitContext,
    obj_addr: u32,
    offset: u32,
    raw_flags: u8,
    raw_val: u64,
    val_ty_code: u32,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let reg_ty = RegType::from_code(val_ty_code & 0xFFFF);
    let val = if reg_ty == RegType::I32 && (val_ty_code >> 16) != 0 {
        Value::Bool(raw_val != 0)
    } else {
        jit_bits_to_value(raw_val, reg_ty)
    };
    match vm.execute_set_field_slow(obj_addr, offset as usize, raw_flags, val, None) {
        Ok(_released_ref) => {
            ctx.refresh_heap(vm);
            0
        }
        Err(trap) => {
            ctx.set_trap(trap);
            1
        }
    }
}

unsafe extern "C" fn rt_exit(ctx_ptr: *mut JitContext, code: i32) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    vm.exit_code = Some(code);
    vm.halted = true;
    if vm.heap.is_multithreaded() {
        use std::sync::atomic::Ordering;
        if vm
            .thread_manager
            .has_shared_exit_code
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            vm.thread_manager
                .shared_exit_code
                .store(code, Ordering::Release);
        }
        vm.thread_manager.request_shutdown_all(-1, -1);
    }
}

unsafe extern "C" fn rt_alloc_tuple(ctx_ptr: *mut JitContext, tuple_count: u32) -> u32 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    match vm.execute_alloc_tuple(tuple_count as usize) {
        Ok(Value::Ref(addr)) => {
            ctx.refresh_heap(vm);
            addr
        }
        Ok(_) => 0,
        Err(trap) => {
            ctx.refresh_heap(vm);
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_cast_check(
    ctx_ptr: *mut JitContext,
    raw_val: u64,
    val_ty_code: u32,
    tag: u8,
    target_vtable_id: u32,
    expected_dst_ty_code: u32,
) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let reg_ty = RegType::from_code(val_ty_code & 0xFFFF);
    let val = if reg_ty == RegType::I32 && (val_ty_code >> 16) != 0 {
        Value::Bool(raw_val != 0)
    } else {
        jit_bits_to_value(raw_val, reg_ty)
    };
    match vm.execute_cast_check(val, tag, target_vtable_id) {
        Ok(converted) => {
            if matches!(converted, Value::Null) && expected_dst_ty_code != RegType::Boxed.to_code()
            {
                0
            } else {
                match value_to_jit_bits(converted, RegType::from_code(expected_dst_ty_code)) {
                    Ok(bits) => bits,
                    Err(trap) => {
                        ctx.set_trap(trap);
                        0
                    }
                }
            }
        }
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

unsafe extern "C" fn rt_match_jit_exception_handler(
    ctx_ptr: *mut JitContext,
    func_id: u32,
    active_pc: u32,
    out_exc_addr_ptr: *mut u32,
) -> i32 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    if ctx.has_trap == 0 {
        return -1;
    }
    let Some(trap) = ctx.pending_trap.take() else {
        return -1;
    };
    if trap.is_uncatchable_abort() {
        vm.pending_abort = true;
        ctx.pending_trap = Some(trap);
        return -1;
    }
    let mut is_uncatchable_abort = vm.pending_abort;
    let exc_val = if let Some(pending_exc) = vm.pending_jit_exception.take() {
        if !is_uncatchable_abort
            && let Value::Ref(object_address) = pending_exc
            && object_address > 0
            && let Ok(object_vtable_id) = vm.heap.read_u32(object_address)
            && let Some((abort_vtable_id, _)) = vm
                .context
                .resolve_vtable_info("solix::core::ThreadAbortError")
                .or_else(|| vm.context.resolve_vtable_info("ThreadAbortError"))
            && vm.is_instance_of(object_vtable_id, abort_vtable_id)
        {
            is_uncatchable_abort = true;
            vm.pending_abort = true;
        }
        pending_exc
    } else if let Some((class_name, message)) = vm.classify_catchable_trap(&trap)
        && let Some((exc_vtable_id, exc_instance_size)) = vm.resolve_exception_class(class_name)
    {
        match vm.allocate_exception_object(exc_vtable_id, exc_instance_size, &message) {
            Ok(addr) => Value::Ref(addr),
            Err(alloc_trap) => {
                ctx.pending_trap = Some(alloc_trap);
                return -1;
            }
        }
    } else {
        ctx.pending_trap = Some(trap);
        return -1;
    };

    if let Some(handler_idx) =
        vm.find_matching_exception_handler(func_id, active_pc, exc_val, is_uncatchable_abort)
    {
        let exc_addr = match exc_val {
            Value::Ref(addr) => addr,
            _ => 0,
        };
        if !out_exc_addr_ptr.is_null() {
            // SAFETY: `out_exc_addr_ptr` points to a valid 4-byte stack slot in JIT caller.
            unsafe { *out_exc_addr_ptr = exc_addr };
        }
        ctx.has_trap = 0;
        ctx.pending_trap = None;
        ctx.refresh_heap(vm);
        return handler_idx as i32;
    }

    if let Value::Ref(addr) = exc_val
        && addr > 0
    {
        vm.pending_jit_exception = Some(Value::Ref(addr));
    }
    ctx.pending_trap = Some(trap);
    -1
}

unsafe extern "C" fn rt_budget_refill_or_trap(ctx_ptr: *mut JitContext) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    match vm.refill_or_trap_budget() {
        Ok(()) => {
            ctx.gas_remaining = vm.gas_remaining;
            ctx.refresh_heap(vm);
            0
        }
        Err(trap) => {
            ctx.gas_remaining = vm.gas_remaining;
            ctx.set_trap(trap);
            1
        }
    }
}

unsafe extern "C" fn rt_safepoint_poll(ctx_ptr: *mut JitContext, is_entry: u8) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let mut flags = vm
        .thread_handle
        .safepoint_flags
        .load(std::sync::atomic::Ordering::Acquire);
    if is_entry != 0 {
        if (flags & crate::vm::thread::BIT_STW_PAUSE) != 0 {
            vm.thread_manager
                .wait_if_stw_paused_for(Some(&vm.thread_handle));
            flags = vm
                .thread_handle
                .safepoint_flags
                .load(std::sync::atomic::Ordering::Acquire);
        }
        if (flags & crate::vm::thread::BIT_COOPERATIVE_YIELD) != 0
            && vm.active_destructors.is_empty()
        {
            crate::vm::fiber::maybe_preempt_on_safepoint();
            flags = vm
                .thread_handle
                .safepoint_flags
                .load(std::sync::atomic::Ordering::Acquire);
        }
        let global_abort = vm
            .thread_manager
            .global_shutdown_stage
            .load(std::sync::atomic::Ordering::Acquire)
            == crate::vm::thread::VmShutdownStage::Aborting as u8;
        if !(vm.pending_abort
            || ((global_abort || (flags & crate::vm::thread::BIT_STOP_ABORT) != 0)
                && vm.active_destructors.is_empty()))
        {
            ctx.refresh_heap(vm);
            return 0;
        }
    }
    match vm.handle_safepoint_slow(0, 1) {
        Ok(()) => {
            ctx.refresh_heap(vm);
            0
        }
        Err(trap) => {
            ctx.set_trap(trap);
            1
        }
    }
}

unsafe extern "C" fn rt_get_static_slot(
    ctx_ptr: *mut JitContext,
    slot: u32,
    reg_type_code: u32,
) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let Some(val) = vm.read_static_slot(slot as usize) else {
        let total = if vm.heap.is_multithreaded() {
            vm.thread_manager.shared_static_slots.len()
        } else {
            vm.static_slots.len()
        };
        ctx.set_trap(VmTrap::invalid_static_offset(slot, total as u32));
        return 0;
    };
    if reg_type_code > RegType::Boxed.to_code()
        || (matches!(val, Value::Null) && reg_type_code != RegType::Boxed.to_code())
    {
        // Consistent with finish_jit_slow_return and rt_get_array_slow: uninitialized
        // static primitive/ref slots read as zero/null instead of trapping TypeMismatch.
        return 0;
    }
    match value_to_jit_bits(val, RegType::from_code(reg_type_code)) {
        Ok(bits) => bits,
        Err(trap) => {
            ctx.set_trap(trap);
            0
        }
    }
}

fn decode_jit_word_for_slot(raw_val: u64, reg_type_code: u32, is_bool: u8) -> Value {
    let reg_ty = RegType::from_code(reg_type_code);
    if reg_ty == RegType::I32 && is_bool != 0 {
        Value::Bool((raw_val & 1) != 0)
    } else {
        jit_bits_to_value(raw_val, reg_ty)
    }
}

unsafe extern "C" fn rt_set_static_slot(
    ctx_ptr: *mut JitContext,
    slot: u32,
    raw_val: u64,
    reg_type_code: u32,
    is_bool: u8,
) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let val = decode_jit_word_for_slot(raw_val, reg_type_code, is_bool);
    if let Err(err) = vm.set_static(slot, val) {
        ctx.set_trap(VmTrap::from_error(err));
    }
    ctx.refresh_heap(vm);
}

unsafe extern "C" fn rt_set_static_global(
    ctx_ptr: *mut JitContext,
    binary_id: u32,
    pool_idx: u32,
    raw_val: u64,
    reg_type_code: u32,
    is_bool: u8,
) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let resolved_slot = {
        let sym_str = match vm.resolve_constant_pool_symbol(binary_id as usize, pool_idx as usize) {
            Ok(sym) => sym,
            Err(trap) => {
                ctx.set_trap(trap);
                ctx.refresh_heap(vm);
                return;
            }
        };
        match vm.context.resolve_static_slot(sym_str) {
            Some(slot) => slot,
            None => {
                ctx.set_trap(VmTrap::unresolved_static_symbol(sym_str));
                ctx.refresh_heap(vm);
                return;
            }
        }
    };
    let val = decode_jit_word_for_slot(raw_val, reg_type_code, is_bool);
    if let Err(err) = vm.set_static(resolved_slot, val) {
        ctx.set_trap(VmTrap::from_error(err));
    }
    ctx.refresh_heap(vm);
}

unsafe extern "C" fn rt_get_static_global(
    ctx_ptr: *mut JitContext,
    binary_id: u32,
    pool_idx: u32,
    reg_type_code: u32,
) -> u64 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    let resolved_slot = {
        let sym_str = match vm.resolve_constant_pool_symbol(binary_id as usize, pool_idx as usize) {
            Ok(sym) => sym,
            Err(trap) => {
                ctx.set_trap(trap);
                return 0;
            }
        };
        match vm.context.resolve_static_slot(sym_str) {
            Some(slot) => slot,
            None => {
                ctx.set_trap(VmTrap::unresolved_static_symbol(sym_str));
                return 0;
            }
        }
    };
    unsafe { rt_get_static_slot(ctx_ptr, resolved_slot, reg_type_code) }
}

unsafe extern "C" fn rt_throw(
    ctx_ptr: *mut JitContext,
    raw_val: u64,
    reg_type_code: u32,
    is_borrowed: u8,
) {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    let reg_ty = RegType::from_code(reg_type_code);
    let mut exc_val = if reg_ty == RegType::Ref && raw_val == 0 {
        Value::Null
    } else {
        jit_bits_to_value(raw_val, reg_ty)
    };
    if exc_val.is_null() {
        if let Some(target_class) = vm.context.all_classes.iter().find(|candidate| {
            candidate.symbol == "NullReferenceException"
                || candidate.symbol.ends_with(".NullReferenceException")
                || candidate.symbol.ends_with("::NullReferenceException")
        }) {
            match alloc_object_trap(
                &mut vm.heap,
                target_class.instance_size,
                BlockTag::Object,
                target_class.vtable_id,
            ) {
                Ok(payload_addr) => exc_val = Value::Ref(payload_addr),
                Err(trap) => {
                    ctx.set_trap(trap);
                    return;
                }
            }
        } else {
            ctx.set_trap(VmTrap::null_reference());
            return;
        }
    } else if is_borrowed != 0
        && let Value::Ref(addr) = exc_val
        && addr > 0
        && let Err(err) = inc_ref_inline(&mut vm.heap, addr, vm.cycle_collector_enabled)
    {
        ctx.refresh_heap(vm);
        ctx.set_trap(err);
        return;
    }

    let mut is_uncatchable_abort = vm.pending_abort;
    if !is_uncatchable_abort
        && let Value::Ref(object_address) = exc_val
        && object_address > 0
        && let Ok(object_vtable_id) = vm.heap.read_u32(object_address)
        && let Some((abort_vtable_id, _)) = vm
            .context
            .resolve_vtable_info("solix::core::ThreadAbortError")
            .or_else(|| vm.context.resolve_vtable_info("ThreadAbortError"))
        && vm.is_instance_of(object_vtable_id, abort_vtable_id)
    {
        is_uncatchable_abort = true;
        vm.pending_abort = true;
    }

    if !vm.call_frames.is_empty() {
        vm.last_exception_trace = Some(vm.format_frames_trace(&vm.call_frames));
    }
    let message = vm.format_exception_message(exc_val);
    if let Some(Value::Ref(old_addr)) = vm.pending_jit_exception.replace(exc_val)
        && old_addr > 0
    {
        let _ = vm.release_reference(old_addr);
    }
    ctx.refresh_heap(vm);
    if is_uncatchable_abort {
        ctx.set_trap(VmTrap::thread_abort(vm.thread_handle.thread_id, message));
    } else {
        ctx.set_trap(VmTrap::from_error(
            crate::exceptions::RuntimeError::UserException { message },
        ));
    }
}

unsafe extern "C" fn rt_pack_closure(
    ctx_ptr: *mut JitContext,
    target_lambda_id: u32,
    caps_ptr: *const u64,
    cap_count: u32,
    cap_types_mask: u64,
) -> u32 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    if cap_count == 0 {
        return JIT_FNPTR_BIT | target_lambda_id;
    }
    let count = cap_count as usize;
    let payload_size = 8 + count * 16;
    let payload_addr = match vm.heap.allocate(payload_size, BlockTag::Closure) {
        Ok(addr) => addr,
        Err(err) => {
            ctx.refresh_heap(vm);
            ctx.set_trap(VmTrap::from_error(err));
            return 0;
        }
    };
    let mut retained_children: Vec<u32> = Vec::new();
    let rollback_closure = |vm: &mut VirtualMachine,
                            ctx: &mut JitContext,
                            payload_addr: u32,
                            retained: Vec<u32>,
                            err: crate::exceptions::RuntimeError|
     -> u32 {
        for child_addr in retained.into_iter().rev() {
            let _ = vm.release_reference(child_addr);
        }
        let _ = vm.heap.force_deallocate(payload_addr);
        ctx.refresh_heap(vm);
        ctx.set_trap(VmTrap::from_error(err));
        0
    };
    if let Err(err) = vm.heap.write_u32(payload_addr, target_lambda_id) {
        return rollback_closure(vm, ctx, payload_addr, retained_children, err);
    }
    if let Err(err) = vm.heap.write_u32(payload_addr + 4, cap_count) {
        return rollback_closure(vm, ctx, payload_addr, retained_children, err);
    }
    for index in 0..count {
        let cell_addr = payload_addr + 8 + (index * 16) as u32;
        // SAFETY: `caps_ptr` points to `count` `u64` raw JIT register words on caller stack.
        let raw_word = unsafe { *caps_ptr.add(index) };
        let reg_ty = if index < 16 {
            RegType::from_code((cap_types_mask >> (index * 3)) as u32)
        } else {
            RegType::Boxed
        };
        let is_bool = index < 16 && (cap_types_mask & (1u64 << (48 + index))) != 0;
        let cap_val = if reg_ty == RegType::Ref && raw_word == 0 {
            Value::Null
        } else if reg_ty == RegType::I32 && is_bool {
            Value::Bool(raw_word != 0)
        } else {
            jit_bits_to_value(raw_word, reg_ty)
        };
        let (tag_raw, payload_raw) = cap_val.to_tagged_parts();
        if let Err(err) = vm.heap.write_u64(cell_addr, tag_raw) {
            return rollback_closure(vm, ctx, payload_addr, retained_children, err);
        }
        if let Err(err) = vm.heap.write_u64(cell_addr + 8, payload_raw) {
            return rollback_closure(vm, ctx, payload_addr, retained_children, err);
        }
        if let Value::Ref(child_addr) = cap_val
            && child_addr > 0
        {
            if let Err(err) = crate::memory::arc::inc_ref(&mut vm.heap, child_addr) {
                return rollback_closure(vm, ctx, payload_addr, retained_children, err);
            }
            retained_children.push(child_addr);
        }
    }
    ctx.refresh_heap(vm);
    payload_addr
}

unsafe extern "C" fn rt_call_callable_slow(
    ctx_ptr: *mut JitContext,
    callee_ref: u32,
    args_ptr: *const u64,
    arg_count: u32,
    out_ptr: *mut u64,
    arg_types_mask: u64,
    ret_type_code: u32,
) -> u8 {
    let ctx = unsafe { &mut *ctx_ptr };
    let vm = unsafe { &mut *ctx.vm_ptr };
    ctx.sync_to_vm(vm);
    if callee_ref == 0 {
        ctx.set_trap(VmTrap::null_reference());
        return 1;
    }
    let (global_func_id, cap_count) = if (callee_ref & JIT_FNPTR_BIT) != 0 {
        (callee_ref & !JIT_FNPTR_BIT, 0)
    } else {
        let Ok(header) = vm.heap.read_header(callee_ref) else {
            ctx.set_trap(VmTrap::null_reference());
            return 1;
        };
        if header.tag != crate::memory::BlockTag::Closure {
            ctx.set_trap(VmTrap::type_mismatch("closure", &Value::Ref(callee_ref)));
            return 1;
        }
        let max_caps = (header.size.saturating_sub(8)) / 16;
        let id = match vm.heap.read_u32(callee_ref) {
            Ok(id) => id,
            Err(err) => {
                ctx.set_trap(VmTrap::from_error(err));
                return 1;
            }
        };
        let caps = vm.heap.read_u32(callee_ref + 4).unwrap_or(0).min(max_caps);
        (id, caps)
    };
    let count = arg_count as usize;
    let bool_args_mask = ret_type_code >> 4;
    let arg_start =
        unsafe { marshal_jit_args(vm, args_ptr, count, arg_types_mask, bool_args_mask) };
    if cap_count == 0 {
        return unsafe {
            dispatch_func_from_jit_slow(
                ctx,
                vm,
                global_func_id,
                arg_start,
                count,
                out_ptr,
                ret_type_code,
            )
        };
    }
    let base_depth = vm.call_frames.len();
    if let Err(trap) = vm.dispatch_call_slow(global_func_id, u16::MAX, arg_start, count) {
        vm.register_stack.truncate(arg_start);
        ctx.set_trap(trap);
        return 1;
    }
    if vm.call_frames.len() > base_depth {
        if let Some(frame) = vm.call_frames.last_mut() {
            frame.active_closure = std::num::NonZeroU32::new(callee_ref);
        }
        if let Err(trap) = if vm.is_metering_enabled() {
            vm.run_fast_trap::<false, false, true>(base_depth)
        } else {
            vm.run_fast_trap::<false, false, false>(base_depth)
        } {
            vm.register_stack.truncate(arg_start);
            ctx.set_trap(trap);
            return 1;
        }
        if vm.halted {
            // Propagate halt from closure execution (e.g. OpCode::Exit) immediately.
            vm.register_stack.truncate(arg_start);
            ctx.refresh_heap(vm);
            ctx.has_trap = 1;
            ctx.pending_trap = None;
            return 1;
        }
    }
    unsafe { finish_jit_slow_return(ctx, vm, arg_start, out_ptr, ret_type_code) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::JitIntrinsic;
    use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction};
    use solix_common::types::{PrimitiveKind, Type};

    #[test]
    fn tiered_loop_detection_covers_all_backward_branch_encodings() {
        let short_branch_opcodes = [
            OpCode::JumpIfI32Imm,
            OpCode::JumpIfLtI32,
            OpCode::JumpIfLteI32,
            OpCode::JumpIfGtI32,
            OpCode::JumpIfGteI32,
            OpCode::JumpIfEqI32,
            OpCode::JumpIfNeqI32,
            OpCode::JumpIfLtI64,
            OpCode::JumpIfLteI64,
            OpCode::JumpIfLtF64,
            OpCode::JumpIfLteF64,
            OpCode::GetArrayJumpIfFalse,
            OpCode::GetArrayJumpIfTrue,
        ];
        for opcode in short_branch_opcodes {
            let mut function = solix_common::bytecode::CompiledFunction::new("loop", 0, 0, 4);
            function
                .instructions
                .push(Instruction::format_a(opcode, 0, 0, 1, (-1_i16) as u16));
            assert!(function_has_loop(&function), "{opcode:?}");
        }

        let mut forward_branch = solix_common::bytecode::CompiledFunction::new("forward", 0, 0, 4);
        forward_branch
            .instructions
            .push(Instruction::format_a(OpCode::JumpIfLtI64, 0, 0, 1, 1));
        assert!(!function_has_loop(&forward_branch));

        let mut long_branch = solix_common::bytecode::CompiledFunction::new("long", 0, 0, 4);
        long_branch
            .instructions
            .push(Instruction::format_b_signed(OpCode::Jump, 0, 0, -1));
        assert!(function_has_loop(&long_branch));
    }

    #[test]
    fn jit_ref_encoding_preserves_all_supported_heap_addresses() {
        let address = JIT_FNPTR_BIT - 1;
        let encoded = value_to_jit_bits(Value::Ref(address), RegType::Ref)
            .unwrap_or_else(|_| panic!("encode highest supported heap address"));
        assert_eq!(
            jit_bits_to_value(encoded, RegType::Ref),
            Value::Ref(address)
        );

        let function_pointer = Value::FnPtr(17);
        let encoded = value_to_jit_bits(function_pointer, RegType::Ref)
            .unwrap_or_else(|_| panic!("encode function pointer"));
        assert_eq!(jit_bits_to_value(encoded, RegType::Ref), function_pointer);
    }

    fn make_minimal_jit_vm(function: CompiledFunction) -> VirtualMachine {
        let mut program = BinaryProgram::new();
        program.functions.push(function);
        program.entry_point_id = Some(0);
        let options = crate::options::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_mode(crate::options::JitMode::Eager);
        let context = crate::context::RuntimeContext::new(options).expect("create runtime context");
        VirtualMachine::new(context)
    }

    #[test]
    fn rt_pack_closure_rolls_back_alloc_and_retains_on_capture_error() {
        let mut main_fn = CompiledFunction::new("main", 0, 0, 2);
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 0));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
        let mut vm = make_minimal_jit_vm(main_fn);

        let valid_obj = vm
            .heap
            .allocate(16, BlockTag::Object)
            .expect("allocate capture object");
        let invalid_addr: u32 = JIT_FNPTR_BIT - 16;
        let caps = [u64::from(valid_obj), u64::from(invalid_addr)];
        let mask = u64::from(RegType::Ref.to_code()) | (u64::from(RegType::Ref.to_code()) << 3);

        let mut ctx = JitContext::from_vm(&mut vm);
        let res = unsafe { rt_pack_closure(&mut ctx, 0, caps.as_ptr(), 2, mask) };
        assert_eq!(res, 0);
        assert_eq!(ctx.has_trap, 1);
        assert!(ctx.pending_trap.is_some());
        assert_eq!(
            vm.heap
                .read_header(valid_obj)
                .expect("valid object still alive with rc=1")
                .ref_count,
            1
        );
        vm.release_reference(valid_obj)
            .expect("release valid object");
        vm.verify_clean_memory()
            .expect("rollback must leave zero leaked closure or capture allocations");
    }

    #[test]
    fn rt_throw_propagates_borrowed_ref_retain_error() {
        let mut main_fn = CompiledFunction::new("main", 0, 0, 2);
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 0));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
        let mut vm = make_minimal_jit_vm(main_fn);

        let invalid_addr: u32 = JIT_FNPTR_BIT - 16;
        let mut ctx = JitContext::from_vm(&mut vm);
        unsafe {
            rt_throw(&mut ctx, u64::from(invalid_addr), RegType::Ref.to_code(), 1);
        }
        assert_eq!(ctx.has_trap, 1);
        let trap_err = ctx
            .pending_trap
            .take()
            .expect("expected trap")
            .into_runtime_error();
        assert!(
            matches!(
                trap_err,
                crate::exceptions::RuntimeError::NullReferenceAccess
            ),
            "unexpected trap: {trap_err:?}"
        );
        assert!(vm.pending_jit_exception.is_none());
    }

    #[test]
    fn jit_entry_safepoint_observes_abort_without_backedges() {
        let mut main_fn = CompiledFunction::new("main", 0, 0, 2);
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 42));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        let mut vm = make_minimal_jit_vm(main_fn);

        vm.thread_handle.safepoint_flags.fetch_or(
            crate::vm::thread::BIT_STOP_ABORT,
            std::sync::atomic::Ordering::Release,
        );

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0)
            .expect("function without loops or exceptions must still compile");
        let trap_err = res
            .expect_err("expected ThreadAborted trap")
            .into_runtime_error();
        assert!(
            matches!(
                trap_err,
                crate::exceptions::RuntimeError::ThreadAborted { .. }
            ),
            "expected ThreadAborted on entry safepoint, got: {trap_err:?}"
        );
    }

    unsafe extern "C-unwind" fn dummy_zero_cabi(
        _vm_ctx: *mut std::ffi::c_void,
        _args: *const crate::native::SolixCValue,
        _argc: u32,
        _out_err: *mut crate::native::SolixCValue,
    ) -> crate::native::SolixCValue {
        crate::native::SolixCValue::i32_val(0)
    }

    unsafe extern "C-unwind" fn dummy_seven_cabi(
        _vm_ctx: *mut std::ffi::c_void,
        _args: *const crate::native::SolixCValue,
        _argc: u32,
        _out_err: *mut crate::native::SolixCValue,
    ) -> crate::native::SolixCValue {
        crate::native::SolixCValue::i32_val(7)
    }

    unsafe extern "C-unwind" fn dummy_add_one_cabi(
        _vm_ctx: *mut std::ffi::c_void,
        args: *const crate::native::SolixCValue,
        argc: u32,
        _out_err: *mut crate::native::SolixCValue,
    ) -> crate::native::SolixCValue {
        let val = if argc > 0 && !args.is_null() {
            unsafe { (*args).payload as i32 }
        } else {
            0
        };
        crate::native::SolixCValue::i32_val(val + 1)
    }

    #[test]
    fn jit_non_ref_overwrite_clears_stale_ref_slot_before_decref() {
        let mut main_fn = CompiledFunction::new("main", 0, 1, 2);
        main_fn.reference_registers = vec![0];
        main_fn.parameter_types = vec![Type::Class {
            symbol_name: "Dummy".to_string(),
            type_arguments: Vec::new(),
        }];
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 42));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        let mut vm = make_minimal_jit_vm(main_fn);

        let obj = vm
            .heap
            .allocate(16, BlockTag::Object)
            .expect("allocate object");
        vm.register_stack.resize(4, Value::Null);
        vm.register_stack[1] = Value::Ref(obj);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 1, 1).expect("function must compile");
        if let Err(trap) = res {
            panic!(
                "execution must succeed without double-free or trap: {:?}",
                trap.into_runtime_error()
            );
        }
        assert_eq!(vm.last_return_value, Value::I32(42));
        assert_eq!(
            vm.heap
                .read_header(obj)
                .expect("object must remain live with ref_count == 1")
                .ref_count,
            1
        );

        vm.register_stack[1] = Value::Null;
        vm.release_reference(obj).expect("release object");
        vm.verify_clean_memory()
            .expect("clean memory after releasing object");
    }

    #[test]
    fn failed_recursive_precompile_still_finalizes_eligible_callees_without_null_ptr() {
        // func 0 (outer A): calls func 1 (B), then uses PackClosure with 17 captures so JIT rejects it cleanly.
        let mut fn_a = CompiledFunction::new("outer_unsupported", 0, 0, 20);
        fn_a.return_type = Type::Primitive(PrimitiveKind::Int32);
        fn_a.instructions
            .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 0, 0));
        fn_a.instructions
            .push(Instruction::format_call(OpCode::PackClosure, 0, 0, 0, 17));
        fn_a.instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

        // func 1 (callee B): has an untaken CallDirect edge back to A (mutual recursion), returns 77.
        let mut fn_b = CompiledFunction::new("callee_ok", 0, 0, 2);
        fn_b.return_type = Type::Primitive(PrimitiveKind::Int32);
        fn_b.instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 0));
        fn_b.instructions
            .push(Instruction::format_b(OpCode::JumpIfFalse, 0, 0, 2));
        fn_b.instructions
            .push(Instruction::format_call(OpCode::CallDirect, 0, 0, 0, 0));
        fn_b.instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 77));
        fn_b.instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

        let mut binary = BinaryProgram::new();
        binary.functions.push(fn_a);
        binary.functions.push(fn_b);
        let ctx = crate::RuntimeContext::new(
            crate::RuntimeOptions::new()
                .with_binary(binary)
                .with_jit_mode(crate::options::JitMode::Eager),
        )
        .expect("create runtime context");
        let mut vm = VirtualMachine::new(ctx);
        vm.jit_strict = false;

        // Compiling A must fail cleanly (returning None), while finalizing B.
        assert!(try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).is_none());

        // B must be compiled with a valid non-null pointer and return 77 without SIGSEGV.
        let res = try_invoke_jit(&mut vm, 1, u16::MAX, 0, 0)
            .expect("callee B must be finalized and executable");
        assert!(res.is_ok());
        assert_eq!(vm.last_return_value, Value::I32(77));
    }

    #[test]
    fn jit_get_array_jump_and_self_tail_call_backedges_observe_abort() {
        // Test 1: GetArrayJumpIfTrue backward loop observes BIT_STOP_ABORT even after entry.
        // Allocate a 1-element bool array [true], set index 0 = true, loop with GetArrayJumpIfTrue(-1),
        // wait: we set BIT_STOP_ABORT after 1st iteration? No, to test backedge vs entry poll,
        // we can test self-TailCallDirect and GetArrayJumpIfTrue where another thread sets BIT_STOP_ABORT,
        // OR set BIT_STOP_ABORT on entry? Setting on entry hits entry poll!
        // Instead, spawn a thread that sets BIT_STOP_ABORT after a short wait? Even better:
        // no wall-clock sleep needed if we run a 2-function test or spawn a thread that waits for
        // `started` atomic, sets `BIT_STOP_ABORT`, and joins? Wait: in a unit test we have `vm.thread_handle`.
        // Let's use an atomic/condvar or a tiny 2-iteration loop where iteration 0 triggers a native/call?
        // Actually, if `arr[0] = true` and a background thread sets `handle.safepoint_flags.fetch_or(BIT_STOP_ABORT)`
        // after `arr_read`? Let's just spawn a thread that sets `BIT_STOP_ABORT` once `vm` is running!
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        // Self-TailCallDirect infinite loop: param r0 (i32), base case r0 == 0 returns 0,
        // otherwise TailCallDirect(0, r0) forever.
        let mut tail_fn = CompiledFunction::new("tail_loop", 0, 1, 2);
        tail_fn.parameter_types = vec![Type::Primitive(PrimitiveKind::Int32)];
        tail_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        tail_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 0));
        tail_fn
            .instructions
            .push(Instruction::format_a(OpCode::EqI32, 0, 1, 0, 1));
        tail_fn
            .instructions
            .push(Instruction::format_b(OpCode::JumpIfFalse, 0, 1, 2));
        tail_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
        tail_fn
            .instructions
            .push(Instruction::format_call(OpCode::TailCallDirect, 0, 0, 0, 1));

        let mut vm = make_minimal_jit_vm(tail_fn);
        vm.register_stack.resize(4, Value::Null);
        // Base case r0 == 0 initializes the JIT engine and compiles tail_fn while safepoint_flags == 0.
        vm.register_stack[1] = Value::I32(0);
        let warmup = try_invoke_jit(&mut vm, 0, u16::MAX, 1, 1)
            .expect("self-tail-recursive function must compile");
        assert!(warmup.is_ok());
        vm.register_stack[1] = Value::I32(1);

        let handle = Arc::clone(&vm.thread_handle);
        let done = Arc::new(AtomicBool::new(false));
        let done_bg = Arc::clone(&done);
        let stopper = std::thread::spawn(move || {
            while !done_bg.load(Ordering::Acquire) {
                handle
                    .safepoint_flags
                    .fetch_or(crate::vm::thread::BIT_STOP_ABORT, Ordering::Release);
                std::thread::yield_now();
            }
        });

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 1, 1)
            .expect("self-tail-recursive function must compile");
        done.store(true, Ordering::Release);
        stopper.join().expect("stopper join");

        let trap_err = res
            .expect_err("self-TailCallDirect loop must observe abort")
            .into_runtime_error();
        assert!(
            matches!(
                trap_err,
                crate::exceptions::RuntimeError::ThreadAborted { .. }
            ),
            "expected ThreadAborted, got: {trap_err:?}"
        );

        // Test 2: GetArrayJumpIfTrue backward branch observes BIT_STOP_ABORT.
        let mut arr_fn = CompiledFunction::new("arr_loop", 0, 0, 3);
        arr_fn.reference_registers = vec![0];
        arr_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        arr_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 1));
        arr_fn
            .instructions
            .push(Instruction::format_a(OpCode::AllocArray, 11, 0, 1, 1));
        arr_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 0));
        arr_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadBool, 0, 2, 1));
        arr_fn
            .instructions
            .push(Instruction::format_a(OpCode::SetArray, 0, 0, 1, 2));
        arr_fn.instructions.push(Instruction::format_a(
            OpCode::GetArrayJumpIfTrue,
            0,
            0,
            1,
            0, // jump to PC 5 (self-loop on index 0)
        ));
        arr_fn
            .instructions
            .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
        arr_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

        let mut vm2 = make_minimal_jit_vm(arr_fn);
        {
            let mut guard = vm2
                .jit_engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.is_none() {
                *guard = JitEngine::try_new(&vm2).map(Box::new);
            }
        }
        assert!(compiler::ensure_compiled(&mut vm2, 0).is_some());

        let handle2 = Arc::clone(&vm2.thread_handle);
        let done2 = Arc::new(AtomicBool::new(false));
        let done2_bg = Arc::clone(&done2);
        let stopper2 = std::thread::spawn(move || {
            while !done2_bg.load(Ordering::Acquire) {
                handle2
                    .safepoint_flags
                    .fetch_or(crate::vm::thread::BIT_STOP_ABORT, Ordering::Release);
                std::thread::yield_now();
            }
        });

        let res2 = try_invoke_jit(&mut vm2, 0, u16::MAX, 0, 0)
            .expect("GetArrayJumpIfTrue loop must compile");
        done2.store(true, Ordering::Release);
        stopper2.join().expect("stopper2 join");

        let trap_err2 = res2
            .expect_err("GetArrayJumpIfTrue loop must observe abort")
            .into_runtime_error();
        assert!(
            matches!(
                trap_err2,
                crate::exceptions::RuntimeError::ThreadAborted { .. }
            ),
            "expected ThreadAborted, got: {trap_err2:?}"
        );
    }

    #[test]
    fn stale_tlab_epoch_does_not_clobber_newer_tlab_bump_cursor() {
        let mut main_fn = CompiledFunction::new("main", 0, 0, 2);
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 0));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
        let mut vm = make_minimal_jit_vm(main_fn);

        let mut ctx = JitContext::from_vm(&mut vm);
        let initial_epoch = vm.heap.tlab_epoch();
        assert_eq!(ctx.tlab_epoch, initial_epoch);

        // Simulate a nested call retiring the initial TLAB and acquiring a newer TLAB slab
        // at a lower or overlapping address range (e.g. cursor = 64 inside a new slab).
        vm.heap.bump_cursor = vm.heap.ensure_tlab_for_jit().1;
        let _ = vm.heap.allocate(32, BlockTag::Object).expect("alloc 1");
        let _ = vm.heap.allocate(32, BlockTag::Object).expect("alloc 2");
        let newer_epoch = vm.heap.tlab_epoch();
        let newer_cursor = vm.heap.bump_cursor;
        assert_ne!(newer_epoch, initial_epoch);

        // Stale outer JitContext attempts to commit a higher bump_cursor from the retired epoch.
        ctx.bump_cursor = newer_cursor + 1024;
        ctx.sync_to_vm(&mut vm);

        assert_eq!(
            vm.heap.bump_cursor, newer_cursor,
            "stale TLAB epoch must never clobber the active TLAB's bump_cursor"
        );
    }

    #[test]
    fn jit_trap_unwinds_owned_local_reference_registers() {
        let mut main_fn = CompiledFunction::new("main", 0, 0, 3);
        main_fn.reference_registers = vec![0];
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        // r0 = new Obj; r1 = 10; r2 = 0; r1 = r1 / r2 (traps DivideByZero)
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16));
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 10));
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 2, 0));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::DivI32, 0, 1, 1, 2));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

        let mut binary = BinaryProgram::new();
        binary
            .classes
            .push(solix_common::bytecode::CompiledClass::new(
                "Obj", 0, None, 16,
            ));
        binary.functions.push(main_fn);
        let ctx = crate::RuntimeContext::new(
            crate::RuntimeOptions::new()
                .with_binary(binary)
                .with_jit_mode(crate::options::JitMode::Eager),
        )
        .expect("create runtime context");
        let mut vm = VirtualMachine::new(ctx);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        let trap_err = res.expect_err("expected DivideByZero").into_runtime_error();
        assert!(
            matches!(trap_err, crate::exceptions::RuntimeError::DivideByZero),
            "expected DivideByZero, got: {trap_err:?}"
        );
        vm.verify_clean_memory()
            .expect("JIT unwind must release owned local reference_registers on trap");
    }

    #[test]
    fn jit_unhandled_sync_symbol_does_not_emit_bogus_ref_null_check_on_i64_arg() {
        // CallSymbol "WriteLock<int32>::native_wait" where arg0 (r0) is I64(0) queue_id,
        // NOT a Ref. Previously, try_emit_sync_call_symbol read (r0, Ref) -> Variable(0)
        // and emitted a null check before matching method_name.
        let mut main_fn = CompiledFunction::new("main", 0, 1, 3);
        main_fn.parameter_types = vec![Type::Primitive(PrimitiveKind::Int64)];
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadNull, 0, 1, 0));
        // CallSymbol dst=r2, sym=0 ("WriteLock<int32>::native_wait"), arg_base=0, arg_count=2
        main_fn
            .instructions
            .push(Instruction::format_call(OpCode::CallSymbol, 2, 0, 0, 2));
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 2, 1));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));

        let mut binary = BinaryProgram::new();
        binary
            .constant_pool
            .values
            .push(solix_common::bytecode::ConstantPoolValue::String(
                "WriteLock<int32>::native_wait".to_string(),
            ));
        binary.functions.push(main_fn);
        let mut ctx = crate::RuntimeContext::new(
            crate::RuntimeOptions::new()
                .with_binary(binary)
                .with_jit_mode(crate::options::JitMode::Eager),
        )
        .expect("create runtime context");
        // Register a mock unboxed native symbol for WriteLock<int32>::native_wait.
        unsafe extern "C" fn unboxed_noop_wait(
            _vm_ctx: *mut std::ffi::c_void,
            _this_ref: u32,
            _arg0: i64,
            _arg1: u32,
        ) -> i32 {
            0
        }
        ctx.native_registry.register_unboxed_c(
            "WriteLock<int32>::native_wait",
            unboxed_noop_wait as *const u8,
            crate::native::UnboxedNativeSignature::new(
                vec![
                    crate::native::UnboxedAbiType::I64,
                    crate::native::UnboxedAbiType::Ref,
                ],
                crate::native::UnboxedAbiType::I32,
            )
            .with_uniform_c_abi(false),
        );
        let mut vm = VirtualMachine::new(ctx);

        vm.register_stack.resize(4, Value::Null);
        vm.register_stack[1] = Value::I64(0);
        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 1, 1)
            .expect("function calling WriteLock::native_wait must compile cleanly");
        assert!(res.is_ok(), "must not trap NullReferenceAccess on i64 arg0");
        assert_eq!(vm.last_return_value, Value::I32(1));
    }

    #[test]
    fn jit_monomorphic_call_site_with_signature_mismatch_falls_back_safely() {
        // func 0: allocates Obj (vtable 0), calls CallVirtualDirect slot 0 with (r0, i32(5))
        // expecting i32 return, while MonomorphicCallSite points to func 1 which takes (Ref, F64)
        // and returns F64. Without signature validation on mono_clif, JIT would emit a direct
        // call passing raw I32(5) as F64 and reading F64 bits as I32.
        let mut main_fn = CompiledFunction::new("main", 0, 0, 4);
        main_fn.reference_registers = vec![0];
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16));
        main_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 5));
        main_fn.instructions.push(Instruction::format_call(
            OpCode::CallVirtualDirect,
            2,
            0,
            0,
            2,
        ));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::AddI32Imm, 0, 2, 2, 1));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));

        // func 1: (Ref, F64) -> F64 (incompatible with (Ref, I32) -> I32)
        let mut target_fn = CompiledFunction::new("Obj::foo", 0, 2, 2);
        target_fn.parameter_types = vec![
            Type::Class {
                symbol_name: "Obj".to_string(),
                type_arguments: Vec::new(),
            },
            Type::Primitive(PrimitiveKind::Float64),
        ];
        target_fn.return_type = Type::Primitive(PrimitiveKind::Float64);
        target_fn
            .instructions
            .push(Instruction::format_b(OpCode::LoadF64, 0, 1, 0));
        target_fn
            .instructions
            .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

        let mut cls = solix_common::bytecode::CompiledClass::new("Obj", 0, None, 16);
        cls.vtable.push(1);

        let mut binary = BinaryProgram::new();
        binary
            .constant_pool
            .values
            .push(solix_common::bytecode::ConstantPoolValue::Float64(
                42.5_f64.to_bits(),
            ));
        binary.classes.push(cls);
        binary.functions.push(main_fn);
        binary.functions.push(target_fn);

        let ctx = crate::RuntimeContext::new(
            crate::RuntimeOptions::new()
                .with_binary(binary)
                .with_jit_mode(crate::options::JitMode::Eager),
        )
        .expect("create runtime context");
        let mut vm = VirtualMachine::new(ctx);

        // Populate a monomorphic cache at func 0 PC 2 pointing to func 1 (with mismatched sig).
        if vm.monomorphic_call_caches.is_empty() {
            vm.monomorphic_call_caches.resize_with(2, Vec::new);
        }
        if vm.monomorphic_call_caches[0].len() <= 2 {
            vm.monomorphic_call_caches[0].resize(3, None);
        }
        vm.monomorphic_call_caches[0][2] = Some(crate::vm::engine::MonomorphicCallSite {
            expected_vtable_id: 0,
            original_slot: 0,
            target_func_id: 1,
        });

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        // Slow path detects TypeMismatch when converting I32(5) to F64 (or mismatches cleanly)
        // rather than silently reinterpreting F64 bit patterns as I32.
        assert!(
            res.is_err(),
            "expected TypeMismatch trap, got Ok with return value: {:?}",
            vm.last_return_value
        );
        vm.verify_clean_memory()
            .expect("clean memory after safe fallback");
    }

    #[test]
    fn jit_atomic_ref_store_propagates_inc_ref_trap_without_corrupting_slot() {
        // func 0: takes (r0: Atomic<Obj>, r1: invalid Ref), calls Atomic<Obj>::native_store(r0, r1).
        // Must trap on rt_inc_ref(r1) WITHOUT overwriting the existing ref in r0 or dec_ref'ing it.
        let mut main_fn = CompiledFunction::new("main", 0, 2, 3);
        main_fn.parameter_types = vec![
            Type::Class {
                symbol_name: "Atomic<Obj>".to_string(),
                type_arguments: Vec::new(),
            },
            Type::Class {
                symbol_name: "Obj".to_string(),
                type_arguments: Vec::new(),
            },
        ];
        main_fn.return_type = Type::Primitive(PrimitiveKind::Void);
        main_fn
            .instructions
            .push(Instruction::format_call(OpCode::CallSymbol, 2, 0, 0, 2));
        main_fn
            .instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

        let mut binary = BinaryProgram::new();
        binary
            .constant_pool
            .values
            .push(solix_common::bytecode::ConstantPoolValue::String(
                "Atomic<Obj>::native_store".to_string(),
            ));
        binary.functions.push(main_fn);

        let ctx = crate::RuntimeContext::new(
            crate::RuntimeOptions::new()
                .with_binary(binary)
                .with_jit_mode(crate::options::JitMode::Eager),
        )
        .expect("create runtime context");
        let mut vm = VirtualMachine::new(ctx);

        // Allocate Atomic<Obj> (24B payload: spinlock at +8, tagged ref at +16) holding `existing`.
        let existing = vm
            .heap
            .allocate(16, BlockTag::Object)
            .expect("alloc existing");
        let atomic_addr = vm
            .heap
            .allocate(24, BlockTag::Object)
            .expect("alloc atomic");
        vm.heap
            .write_u64(atomic_addr + 8, Value::Ref(existing).to_raw_u64())
            .expect("write initial atomic slot");

        let invalid_addr = JIT_FNPTR_BIT - 16;
        vm.register_stack.resize(4, Value::Null);
        vm.register_stack[1] = Value::Ref(atomic_addr);
        vm.register_stack[2] = Value::Ref(invalid_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 1, 2).expect("must compile");
        assert!(res.is_err(), "invalid desired_addr must trap in rt_inc_ref");
        assert_eq!(
            vm.heap
                .read_header(existing)
                .expect("existing ref must remain live with rc=1")
                .ref_count,
            1
        );

        vm.register_stack[1] = Value::Null;
        vm.register_stack[2] = Value::Null;
        vm.release_reference(existing).expect("release existing");
        vm.release_reference(atomic_addr).expect("release atomic");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_atomic_int64_bitwise_ops_preserve_upper_bits() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let sym_idx = program
            .constant_pool
            .add_string("solix::core::Atomic<int64>::native_load".to_string())
            .expect("sym");
        let mask_idx = program
            .constant_pool
            .add_i64(0x0000_000F_0000_0001_i64)
            .expect("mask");

        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 1, 6);
        main_fn.reference_registers = vec![0];
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int64);
        main_fn.instructions = vec![
            // r0 = Atomic<int64> object passed in via register_stack[0] (already allocated below)
            // r1 = Atomic<int64>::native_load(r0)
            Instruction::format_call(OpCode::CallSymbol, 1, sym_idx, 0, 1),
            // r2 = 0x0000_000F_0000_0001_i64
            Instruction::format_b(OpCode::LoadConst, 0, 2, mask_idx as u32),
            // r3 = r1 & r2
            Instruction::format_a(OpCode::Band, 0, 3, 1, 2),
            // r4 = r3 | r2
            Instruction::format_a(OpCode::Bor, 0, 4, 3, 2),
            // r5 = r4 ^ r1
            Instruction::format_a(OpCode::Bxor, 0, 5, 4, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
        ];
        program.functions.push(main_fn);
        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        let atomic_addr = vm
            .heap
            .allocate(24, BlockTag::Object)
            .expect("alloc atomic");
        let initial_val: i64 = 0x0000_00AA_0000_0003_i64;
        vm.heap
            .write_u64(atomic_addr + 16, initial_val as u64)
            .expect("write atomic value");

        vm.register_stack.resize(6, Value::Null);
        vm.register_stack[0] = Value::Ref(atomic_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("must compile");
        assert!(res.is_ok(), "must succeed");
        let r2 = 0x0000_000F_0000_0001_i64;
        let expected = ((initial_val & r2) | r2) ^ initial_val;
        assert_eq!(vm.last_return_value, Value::I64(expected));

        vm.register_stack[0] = Value::Null;
        vm.release_reference(atomic_addr).expect("release atomic");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_is_bool_reg_clears_on_int_overwrite_and_boxes_bool_captures() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 5);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadBool, 0, 0, 1),
            Instruction::format_b(OpCode::LoadI32, 0, 0, 42),
            Instruction::format_b(OpCode::LoadBool, 0, 1, 1),
            Instruction::format_call(OpCode::PackClosure, 2, 0, 0, 2),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        vm.register_stack.resize(5, Value::Null);
        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "must succeed");
        let closure_addr = match vm.last_return_value {
            Value::Ref(addr) => addr,
            other => panic!("expected closure ref, got {other:?}"),
        };
        let cap0_tag = vm.heap.read_u64(closure_addr + 8).expect("cap0 tag");
        let cap0_pay = vm.heap.read_u64(closure_addr + 16).expect("cap0 pay");
        let cap1_tag = vm.heap.read_u64(closure_addr + 24).expect("cap1 tag");
        let cap1_pay = vm.heap.read_u64(closure_addr + 32).expect("cap1 pay");
        assert_eq!(Value::from_tagged_parts(cap0_tag, cap0_pay), Value::I32(42));
        assert_eq!(
            Value::from_tagged_parts(cap1_tag, cap1_pay),
            Value::Bool(true)
        );

        vm.last_return_value = Value::Null;
        vm.release_reference(closure_addr).expect("release closure");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_set_field_move_clears_non_null_opt_state_for_subsequent_deref() {
        use crate::{RuntimeContext, RuntimeOptions};
        use solix_common::bytecode::instruction::FLAG_MOVE;

        let mut program = BinaryProgram::new();
        // Function takes (r0: obj, r1: child_ref).
        // 1. GetField r2 = r1[0] (marks r1 non-null in BlockOptState)
        // 2. SetField (FLAG_MOVE) r0[0] = r1 (moves r1 -> sets r1 to null)
        // 3. GetField r3 = r1[0] (must NOT elide null check; must trap NullReferenceAccess)
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 2, 4);
        main_fn.reference_registers = vec![0, 1];
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::GetField, 10 << 1, 2, 1, 0),
            Instruction::format_a(OpCode::SetField, (12 << 1) | FLAG_MOVE, 1, 0, 8),
            Instruction::format_a(OpCode::GetField, 10 << 1, 3, 1, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        let obj_addr = vm.heap.allocate(16, BlockTag::Object).expect("alloc obj");
        let child_addr = vm.heap.allocate(8, BlockTag::Object).expect("alloc child");
        vm.heap.write_u32(child_addr, 77).expect("write child i32");

        vm.register_stack.resize(4, Value::Null);
        vm.register_stack[0] = Value::Ref(obj_addr);
        vm.register_stack[1] = Value::Ref(child_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 2).expect("must compile");
        let err = res
            .expect_err("expected NullReferenceAccess trap")
            .into_runtime_error();
        assert!(
            matches!(err, crate::exceptions::RuntimeError::NullReferenceAccess),
            "expected NullReferenceAccess trap after FLAG_MOVE, got {err:?}"
        );

        vm.register_stack[0] = Value::Null;
        vm.register_stack[1] = Value::Null;
        vm.release_reference(child_addr).expect("release child");
        vm.release_reference(obj_addr).expect("release obj");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_get_array_fast_path_preserves_fnptr_elements() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        // Function 0: main(r0: ArrayRef) -> r0[0]()
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 1, 4);
        main_fn.reference_registers = vec![0, 2];
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 0),
            Instruction::format_a(OpCode::GetArray, 0, 2, 0, 1),
            Instruction::format_call(OpCode::CallCallable, 3, 2, 0, 0),
            Instruction::format_a(OpCode::AddI32, 0, 3, 3, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        // Function 1: target() -> 123
        let mut target_fn = CompiledFunction::new("Main::target".to_string(), 0, 0, 1);
        target_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int32);
        target_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 123),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);
        program.functions.push(target_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        // Allocate ArrayRef of length 1: [len=1, elem_sz@+4=8, elem_ty_tag@+7=13 (Ref/Any)]
        let arr_addr = vm.heap.allocate(16, BlockTag::ArrayRef).expect("alloc arr");
        vm.heap.write_u32(arr_addr, 1).expect("len");
        vm.heap
            .write_u32(arr_addr + 4, (13 << 24) | 8)
            .expect("meta");
        vm.heap
            .write_u64(arr_addr + 8, 0x7FFB_0000_0000_0000_u64 | 1)
            .expect("elem 0");

        vm.register_stack.resize(4, Value::Null);
        vm.register_stack[0] = Value::Ref(arr_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("must compile");
        assert!(res.is_ok(), "must succeed");
        assert_eq!(vm.last_return_value, Value::I32(123));

        vm.register_stack[0] = Value::Null;
        vm.release_reference(arr_addr).expect("release arr");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_atomic_bool_normalizes_non_binary_truthy_values() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let store_sym = program
            .constant_pool
            .add_string("solix::core::Atomic<bool>::native_store".to_string())
            .expect("store sym");
        let cas_sym = program
            .constant_pool
            .add_string("solix::core::Atomic<bool>::native_compare_exchange".to_string())
            .expect("cas sym");

        // r0 = Atomic<bool>, r1 = 256 (truthy, low byte == 0), r2 = 1 (true), r3 = 0 (false)
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 1, 5);
        main_fn.reference_registers = vec![0];
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 256),
            Instruction::format_call(OpCode::CallSymbol, 4, store_sym, 0, 2),
            Instruction::format_b(OpCode::LoadBool, 0, 1, 1),
            Instruction::format_b(OpCode::LoadBool, 0, 2, 0),
            Instruction::format_call(OpCode::CallSymbol, 4, cas_sym, 0, 3),
            Instruction::format_a(OpCode::ReturnValue, 0, 4, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        let atomic_addr = vm
            .heap
            .allocate(24, BlockTag::Object)
            .expect("alloc atomic");
        vm.heap.write_u8(atomic_addr + 16, 0).expect("init false");

        vm.register_stack.resize(5, Value::Null);
        vm.register_stack[0] = Value::Ref(atomic_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("must compile");
        assert!(res.is_ok(), "must succeed");
        assert_eq!(vm.last_return_value, Value::I32(1));
        assert_eq!(vm.heap.read_u8(atomic_addr + 16).expect("read atomic"), 0);

        vm.register_stack[0] = Value::Null;
        vm.release_reference(atomic_addr).expect("release atomic");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_mutex_owner_atomic_ops_compile_and_preserve_mutual_exclusion() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let lock_sym = program
            .constant_pool
            .add_string("solix::sync::Mutex<int32>::native_write_lock".to_string())
            .expect("lock sym");
        let unlock_sym = program
            .constant_pool
            .add_string("solix::sync::Mutex<int32>::native_write_unlock".to_string())
            .expect("unlock sym");

        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 1, 3);
        main_fn.reference_registers = vec![0];
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_call(OpCode::CallSymbol, 2, lock_sym, 0, 1),
            Instruction::format_b(OpCode::LoadBool, 0, 1, 0),
            Instruction::format_call(OpCode::CallSymbol, 2, unlock_sym, 0, 2),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        let mutex_addr = vm.heap.allocate(32, BlockTag::Object).expect("alloc mutex");
        vm.heap.write_u32(mutex_addr + 8, 0).expect("state = 0");
        vm.heap.write_u64(mutex_addr + 16, 0).expect("owner = 0");

        vm.register_stack.resize(3, Value::Null);
        vm.register_stack[0] = Value::Ref(mutex_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("must compile");
        assert!(res.is_ok(), "must succeed");
        assert_eq!(vm.last_return_value, Value::I32(1));
        assert_eq!(vm.heap.read_u32(mutex_addr + 8).expect("state"), 0);
        assert_eq!(vm.heap.read_u64(mutex_addr + 16).expect("owner"), 0);

        vm.register_stack[0] = Value::Null;
        vm.release_reference(mutex_addr).expect("release mutex");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_halted_in_closure_with_captures_unwinds_immediately() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        // Function 0: main() -> packs closure with 1 capture (r0=7), calls it, then would return 99
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 4);
        main_fn.reference_registers = vec![1];
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 7),
            Instruction::format_call(OpCode::PackClosure, 1, 1, 0, 1),
            Instruction::format_call(OpCode::CallCallable, 2, 1, 0, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 3, 99),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        // Function 1: lambda(capture r0) -> exit(0)
        let mut lambda_fn = CompiledFunction::new("Main::lambda".to_string(), 0, 0, 2);
        lambda_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 0),
            Instruction::format_a(OpCode::Exit, 0, 1, 0, 0),
        ];
        program.functions.push(main_fn);
        program.functions.push(lambda_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        vm.register_stack.resize(4, Value::Null);
        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "exit(0) must unwind cleanly without error");
        assert!(vm.halted, "vm.halted must remain true");
        assert_eq!(vm.exit_code, Some(0));
        assert_ne!(
            vm.last_return_value,
            Value::I32(99),
            "post-call instructions must not execute after exit(0)"
        );

        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_mov_does_not_adopt_stale_dst_type_over_i64_param() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let big_idx = program
            .constant_pool
            .add_i64(0x0000_0055_0000_0001_i64)
            .expect("big i64");
        // r0 = i64 param (only used after Mov into r1 which previously held I32)
        // 0: LoadI32 r1 = 0
        // 1: Mov r1 = r0 (must NOT adopt stale I32 from r1 on pass 0)
        // 2: LoadConst r2 = big_i64
        // 3: Band r3 = r1 & r2
        // 4: AddI64 r3 = r3 + r0 (establishes r0: I64 on pass 0)
        // 5: ReturnValue r3
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 1, 4);
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int64);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 0),
            Instruction::format_a(OpCode::Mov, 0, 1, 0, 0),
            Instruction::format_b(OpCode::LoadConst, 0, 2, big_idx as u32),
            Instruction::format_a(OpCode::Band, 0, 3, 1, 2),
            Instruction::format_a(OpCode::AddI64, 0, 3, 3, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        vm.register_stack.resize(4, Value::Null);
        vm.register_stack[0] = Value::I64(0x0000_0055_0000_0003_i64);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("must compile");
        assert!(res.is_ok(), "must succeed");
        assert_eq!(
            vm.last_return_value,
            Value::I64(0x0000_0055_0000_0001_i64 + 0x0000_0055_0000_0003_i64)
        );
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_mutex_read_lock_reader_mask_saturation_traps_without_poison_overflow() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let read_lock_sym = program
            .constant_pool
            .add_string("solix::sync::Mutex<int32>::native_read_lock".to_string())
            .expect("read_lock sym");

        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 1, 2);
        main_fn.reference_registers = vec![0];
        main_fn.instructions = vec![
            Instruction::format_call(OpCode::CallSymbol, 1, read_lock_sym, 0, 1),
            Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        let mutex_addr = vm.heap.allocate(32, BlockTag::Object).expect("alloc mutex");
        vm.heap
            .write_u32(mutex_addr + 8, 0x1FFF_FFFF)
            .expect("state = READER_MASK");
        vm.heap.write_u64(mutex_addr + 16, 0).expect("owner = 0");

        vm.register_stack.resize(2, Value::Null);
        vm.register_stack[0] = Value::Ref(mutex_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("must compile");
        let err = res
            .expect_err("reader overflow must trap")
            .into_runtime_error();
        assert!(
            matches!(err, crate::exceptions::RuntimeError::LockStateError { .. }),
            "expected LockStateError, got {err:?}"
        );
        assert_eq!(
            vm.heap.read_u32(mutex_addr + 8).expect("state"),
            0x1FFF_FFFF,
            "POISON_BIT must not be set by reader count overflow"
        );

        vm.register_stack[0] = Value::Null;
        vm.release_reference(mutex_addr).expect("release mutex");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_get_static_slot_maps_uninitialized_null_to_zero() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        program.static_space_size = 1;
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 2);
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::GetStatic, 0, 0, 0),
            Instruction::format_a(OpCode::AddI32, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        vm.register_stack.resize(2, Value::Null);
        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "uninitialized static slot must not trap");
        assert_eq!(vm.last_return_value, Value::I32(0));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_set_array_retains_new_ref_before_overwriting_slot() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        // Function 0: main(r0: ArrayRef, r1: invalid_ref) -> r0[0] = r1
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 2, 3);
        main_fn.reference_registers = vec![0, 1];
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            Instruction::format_a(OpCode::SetArray, 0, 0, 2, 1),
            Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        let existing = vm.heap.allocate(8, BlockTag::Object).expect("existing");
        let arr_addr = vm.heap.allocate(16, BlockTag::ArrayRef).expect("alloc arr");
        vm.heap.write_u32(arr_addr, 1).expect("len");
        vm.heap
            .write_u32(arr_addr + 4, (13 << 24) | 8)
            .expect("meta");
        vm.heap
            .write_u64(arr_addr + 8, u64::from(existing))
            .expect("elem 0");
        let invalid_addr = JIT_FNPTR_BIT - 16;

        vm.register_stack.resize(3, Value::Null);
        vm.register_stack[0] = Value::Ref(arr_addr);
        vm.register_stack[1] = Value::Ref(invalid_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 2).expect("must compile");
        assert!(res.is_err(), "invalid new_addr must trap in inc_ref_inline");
        assert_eq!(
            vm.heap.read_u64(arr_addr + 8).expect("elem 0"),
            u64::from(existing),
            "array slot must not be overwritten before inc_ref succeeds"
        );
        assert_eq!(
            vm.heap.read_header(existing).expect("header").ref_count,
            1,
            "existing element must remain live with rc=1"
        );

        vm.register_stack[0] = Value::Null;
        vm.register_stack[1] = Value::Null;
        vm.release_reference(arr_addr).expect("release arr");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_bool_array_fast_path_normalizes_stores_and_loads() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        // Function 0: main(r0: bool[]) -> r0[0] = 256; return r0[0] + r0[1]
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 1, 5);
        main_fn.reference_registers = vec![0];
        main_fn.return_type =
            solix_common::types::Type::Primitive(solix_common::types::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 256),
            Instruction::format_a(OpCode::SetArray, 0, 0, 1, 2),
            Instruction::format_a(OpCode::GetArray, 0, 3, 0, 1),
            Instruction::format_b(OpCode::LoadI32, 0, 1, 1),
            Instruction::format_a(OpCode::GetArray, 0, 4, 0, 1),
            Instruction::format_a(OpCode::AddI32, 0, 3, 3, 4),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        // Allocate bool[] of length 2: [len=2, elem_sz@+4=1, elem_ty_tag@+7=11 (Bool)]
        let arr_addr = vm.heap.allocate(16, BlockTag::ArrayRef).expect("alloc arr");
        vm.heap.write_u32(arr_addr, 2).expect("len");
        vm.heap
            .write_u32(arr_addr + 4, (11 << 24) | 1)
            .expect("meta");
        vm.heap.write_u8(arr_addr + 8, 0).expect("elem 0");
        vm.heap.write_u8(arr_addr + 9, 2).expect("elem 1 = non-0/1");

        vm.register_stack.resize(5, Value::Null);
        vm.register_stack[0] = Value::Ref(arr_addr);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("must compile");
        assert!(res.is_ok(), "must succeed");
        assert_eq!(vm.heap.read_u8(arr_addr + 8).expect("elem 0"), 1);
        assert_eq!(vm.last_return_value, Value::I32(2));

        vm.register_stack[0] = Value::Null;
        vm.release_reference(arr_addr).expect("release arr");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_alloc_object_and_array_zero_dirty_tlab() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let cls = solix_common::bytecode::CompiledClass::new("DummyObj", 0, None, 24);
        program.classes.push(cls);

        // Function 0: allocate 24B object in r0 and 4-element ref[] in r1, return r0
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 4);
        main_fn.reference_registers = vec![0, 1];
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 24),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 4),
            Instruction::format_a(OpCode::AllocArray, 0x80 | 13, 1, 2, 8),
            Instruction::format_b(OpCode::LoadNull, 0, 3, 0),
            Instruction::format_a(OpCode::SetField, 24, 3, 0, 8), // verify no stale ref in r0+8
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        // Dirty the active TLAB ahead of bump_cursor to ensure JIT fast-path zeroes payloads.
        let (cursor, limit) = vm.heap.ensure_tlab_for_jit();
        let abs_start = vm.heap.static_size() + cursor;
        let len = (limit - cursor).min(256);
        vm.heap
            .buffer
            .fill_at(abs_start, len, 0xAB)
            .expect("dirty tlab");

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "must succeed even on dirty TLAB");
        if let Value::Ref(obj_addr) = vm.last_return_value {
            assert_eq!(vm.heap.read_u64(obj_addr + 8).expect("field 8") as u32, 0);
            assert_eq!(vm.heap.read_u64(obj_addr + 16).expect("field 16"), 0);
            vm.release_reference(obj_addr).expect("release obj");
        } else {
            panic!("expected Ref return value, got {:?}", vm.last_return_value);
        }
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_syncs_tlab_bump_cursor_on_trap() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let cls = solix_common::bytecode::CompiledClass::new("DummyErr", 0, None, 16);
        program.classes.push(cls);

        // Function 0: allocate an object in JIT TLAB, then throw it.
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 2);
        main_fn.reference_registers = vec![0];
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16),
            Instruction::format_a(OpCode::Throw, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);
        let (before_cursor, _) = vm.heap.ensure_tlab_for_jit();

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_err(), "must trap with thrown object");
        let (after_cursor, _) = vm.heap.ensure_tlab_for_jit();
        assert!(
            after_cursor > before_cursor,
            "TLAB bump_cursor must be synced back on trap/throw ({before_cursor} -> {after_cursor})"
        );
        if let Some(Value::Ref(exc_addr)) = vm.pending_jit_exception.take() {
            vm.release_reference(exc_addr).expect("release exc");
        }
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_reused_tlab_stale_purple_does_not_corrupt_ref_field() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let mut holder_cls = solix_common::bytecode::CompiledClass::new("Holder", 0, None, 24);
        holder_cls.reference_field_offsets = vec![8];
        program.classes.push(holder_cls);

        // Function 0: allocate a Holder (24B) in JIT TLAB, allocate a child (16B), store child at +8.
        let mut alloc_fn = CompiledFunction::new("Main::alloc".to_string(), 0, 0, 2);
        alloc_fn.reference_registers = vec![0, 1];
        alloc_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 24),
            Instruction::format_a(OpCode::AllocObject, 0, 1, 0, 24),
            Instruction::format_a(OpCode::SetField, 24, 1, 0, 8),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(alloc_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_heap_size(256 * 1024)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);
        vm.heap.enable_multithreading();

        // Populate free_list with a >=32KB coalesced slab of 16B blocks (8B payload + 8B header)
        // so every 16-byte offset (including `obj_addr + 16`) was previously allocated and freed.
        let mut addrs = Vec::new();
        for _ in 0..2400 {
            addrs.push(
                vm.heap
                    .allocate(8, crate::memory::BlockTag::Object)
                    .expect("alloc"),
            );
        }
        for addr in addrs {
            vm.heap.deallocate(addr).expect("free");
        }
        vm.heap.flush_thread_local_state();

        // Ensure JIT TLAB picks up the reused slab, then JIT-allocate a Holder at `obj_addr`.
        let (start, _) = vm.heap.ensure_tlab_for_jit();
        assert!(start < 600 * 80);
        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "alloc must succeed");
        let obj_addr = match vm.last_return_value {
            Value::Ref(addr) => addr,
            other => panic!("expected Ref, got {other:?}"),
        };

        // Simulate a stale `purple_buffer` entry pointing at `obj_addr + 16` (interior offset
        // whose `- 4` word is the upper 32 bits `0x7FFF_0000` of the NaN-boxed Ref at `obj_addr + 8`).
        let stale_interior_addr = obj_addr + 16;
        vm.purple_buffer.push(stale_interior_addr);
        vm.collect_cycles().expect("collect_cycles");

        let field_word = vm.heap.read_u64(obj_addr + 8).expect("read ref field");
        assert_eq!(
            field_word >> 48,
            Value::TAG_REF >> 48,
            "stale purple entry must not corrupt Ref tag 0x7FFF into 0x73FF (got {field_word:#x})"
        );

        vm.release_reference(obj_addr).expect("release holder");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_strict_allows_supported_and_native_but_traps_on_unsupported_guest_fn() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        // Function 0: simple supported guest function returning 42.
        let mut ok_fn = CompiledFunction::new("Main::ok".to_string(), 0, 0, 1);
        ok_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        ok_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 42),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(ok_fn);

        // Function 1: guest function with >16 closure captures (rejected by JIT).
        let mut ex_fn = CompiledFunction::new("Main::unsupported".to_string(), 1, 0, 20);
        ex_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        ex_fn.instructions = vec![
            Instruction::format_call(OpCode::PackClosure, 0, 0, 0, 17),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(ex_fn);

        // Function 2: native function (always allowed in strict mode).
        let mut native_fn = CompiledFunction::new("Native::ping".to_string(), 2, 0, 1);
        native_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        program.functions.push(native_fn);

        let opts = RuntimeOptions::new()
            .with_binary(program.clone())
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::ping", dummy_seven_cabi);
        let ctx = RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);

        // Supported guest function passes under jit_strict.
        let ok_res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(ok_res.is_ok(), "supported fn must succeed");
        assert_eq!(vm.last_return_value, Value::I32(42));

        // Native function returns None (runs natively without strict failure).
        assert!(try_invoke_jit(&mut vm, 2, u16::MAX, 0, 0).is_none());

        // Unsupported non-native guest function traps immediately under jit_strict.
        let strict_res =
            try_invoke_jit(&mut vm, 1, u16::MAX, 0, 0).expect("strict mode must return Some(Err)");
        let Err(err) = strict_res else {
            panic!("strict mode must fail on unsupported guest function");
        };
        let msg = err.into_runtime_error().to_string();
        assert!(
            msg.contains("JIT strict mode failure") && msg.contains("Main::unsupported"),
            "unexpected strict error message: {msg}"
        );

        // Non-strict mode still falls back to None (interpreter).
        let non_strict_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program)
                .with_jit_override(Some(JitMode::Eager))
                .with_jit_strict(false),
        )
        .expect("context");
        let mut non_strict_vm = VirtualMachine::new(non_strict_ctx);
        non_strict_vm.jit_strict = false;
        assert!(try_invoke_jit(&mut non_strict_vm, 1, u16::MAX, 0, 0).is_none());
    }

    #[test]
    fn test_jit_extern_and_static_opcodes_lower_to_fast_paths_under_strict_mode() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        program.static_space_size = 1;
        program
            .classes
            .push(solix_common::bytecode::CompiledClass::new(
                "ExtObj", 0, None, 16,
            ));
        program
            .constant_pool
            .add_string("Main::callee")
            .expect("const"); // 0
        program.constant_pool.add_string("ExtObj").expect("const"); // 1

        // Function 0: sets static slot 0 to 99, reads it back via GetStatic, allocates ExtObj via
        // AllocObjectExtern, and calls Main::callee via CallExtern.
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 4);
        main_fn.reference_registers = vec![1];
        main_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 99),
            Instruction::format_b(OpCode::SetStatic, 0, 0, 0),
            Instruction::format_b(OpCode::GetStatic, 0, 2, 0),
            Instruction::format_a(OpCode::AddI32Imm, 0, 2, 2, 0),
            Instruction::format_b(OpCode::AllocObjectExtern, 0, 1, 1),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_call(OpCode::CallExtern, 3, 0, 2, 1),
            Instruction::format_a(OpCode::AddI32Imm, 0, 3, 3, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        program.functions.push(main_fn);

        // Function 1: Main::callee(x) -> x + 1
        let mut callee_fn = CompiledFunction::new("Main::callee".to_string(), 1, 1, 2);
        callee_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        callee_fn.instructions = vec![
            Instruction::format_a(OpCode::AddI32Imm, 0, 1, 0, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(callee_fn);

        let opts = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true);
        let ctx = RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        if let Err(err) = res {
            panic!(
                "strict mode execution must succeed: {}",
                err.into_runtime_error()
            );
        }
        assert_eq!(vm.last_return_value, Value::I32(100));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_monomorphized_param_and_jump_if_false_static_inference() {
        let mut program = BinaryProgram::new();
        program.static_space_size = 1;

        let mut fn_main = CompiledFunction::new("Box<int32>::get(int32)".to_string(), 0, 2, 3);
        fn_main.parameter_types = vec![solix_common::Type::Primitive(
            solix_common::PrimitiveKind::Int32,
        )];
        fn_main.reference_registers = vec![0, 1];
        fn_main.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        fn_main.instructions = vec![
            Instruction::format_b(OpCode::GetStaticDirect, 0, 2, 0),
            Instruction::format_b(OpCode::JumpIfFalse, 0, 2, 3),
            Instruction::format_a(OpCode::AddI32Imm, 0, 2, 1, 10),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
            Instruction::format_a(OpCode::AddI32Imm, 0, 2, 1, 20),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];
        program.functions.push(fn_main);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        vm.register_stack[0] = Value::Null;
        vm.register_stack[1] = Value::I32(5);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 2).expect("must compile");
        if let Err(err) = res {
            panic!(
                "strict mode execution must succeed: {}",
                err.into_runtime_error()
            );
        }
        assert_eq!(vm.last_return_value, Value::I32(25));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_five_parameters_compile_and_execute_strict() {
        let mut program = BinaryProgram::new();

        // Function 0: sum5(a, b, c, d, e) -> a + b + c + d + e
        let mut sum5 = CompiledFunction::new("Main::sum5".to_string(), 0, 5, 6);
        sum5.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        sum5.instructions = vec![
            Instruction::format_a(OpCode::AddI32, 0, 5, 0, 1),
            Instruction::format_a(OpCode::AddI32, 0, 5, 5, 2),
            Instruction::format_a(OpCode::AddI32, 0, 5, 5, 3),
            Instruction::format_a(OpCode::AddI32, 0, 5, 5, 4),
            Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
        ];
        program.functions.push(sum5);

        // Function 1: caller() -> sum5(10, 20, 30, 40, 50)
        let mut caller = CompiledFunction::new("Main::caller".to_string(), 1, 0, 6);
        caller.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        caller.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 10),
            Instruction::format_b(OpCode::LoadI32, 0, 1, 20),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 30),
            Instruction::format_b(OpCode::LoadI32, 0, 3, 40),
            Instruction::format_b(OpCode::LoadI32, 0, 4, 50),
            Instruction::format_call(OpCode::CallDirect, 5, 0, 0, 5),
            Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
        ];
        program.functions.push(caller);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);

        let res = try_invoke_jit(&mut vm, 1, u16::MAX, 0, 0).expect("must compile");
        if let Err(err) = res {
            panic!(
                "strict mode execution must succeed: {}",
                err.into_runtime_error()
            );
        }
        assert_eq!(vm.last_return_value, Value::I32(150));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_boxed_register_handles_conflicting_i32_and_ref_uses() {
        let mut program = BinaryProgram::new();

        // Simulates monomorphized `calculate_hash(K key)` where `r1` is passed `I32(7)`
        // at runtime yet inspected with `EqRef(r1, null)` before `AddI32Imm`.
        let mut fn_box = CompiledFunction::new("Box<int32>::hash".to_string(), 0, 2, 4);
        fn_box.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        fn_box.instructions = vec![
            Instruction::format_a(OpCode::LoadNull, 0, 3, 0, 0),
            Instruction::format_a(OpCode::EqRef, 0, 2, 1, 3),
            Instruction::format_b(OpCode::JumpIfFalse, 0, 2, 3),
            Instruction::format_b(OpCode::LoadI32, 0, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
            Instruction::format_a(OpCode::AddI32Imm, 0, 2, 1, 100),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];
        program.functions.push(fn_box);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        vm.register_stack[0] = Value::Null;
        vm.register_stack[1] = Value::I32(7);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 2).expect("must compile");
        if let Err(err) = res {
            panic!(
                "strict mode execution must succeed: {}",
                err.into_runtime_error()
            );
        }
        assert_eq!(vm.last_return_value, Value::I32(107));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_phase5_try_catch_and_switch_strict() {
        let mut program = BinaryProgram::new();
        program
            .classes
            .push(solix_common::bytecode::CompiledClass::new(
                "Exception",
                0,
                None,
                16,
            ));

        // Function 0: allocates Exception, throws inside try [1..3), catches in r1 at pc 3,
        // dec_refs r1, switches to pc 6, returns 77.
        let mut fn_try = CompiledFunction::new("Main::try_catch".to_string(), 0, 0, 3);
        fn_try.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        fn_try.reference_registers = vec![0, 1];
        fn_try
            .exception_handlers
            .push(solix_common::bytecode::ExceptionHandlerEntry {
                try_start_pc: 0,
                try_end_pc: 3,
                catch_type_symbol: None,
                catch_reg: 1,
                handler_pc: 3,
                finally_pc: None,
                try_ref_regs: Vec::new(),
            });
        fn_try.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16), // pc 0
            Instruction::format_a(OpCode::Throw, 0, 0, 0, 0),        // pc 1 (moves r0)
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),         // pc 2 (unreachable)
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),       // pc 3 (handler_pc)
            Instruction::format_b(OpCode::Switch, 0, 0, 2),          // pc 4 -> pc 6
            Instruction::format_b(OpCode::LoadI32, 0, 2, 1),         // pc 5 (skipped)
            Instruction::format_b(OpCode::LoadI32, 0, 2, 77),        // pc 6
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),  // pc 7
        ];
        program.functions.push(fn_try);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        if let Err(err) = res {
            panic!(
                "strict mode execution must succeed: {}",
                err.into_runtime_error()
            );
        }
        assert_eq!(vm.last_return_value, Value::I32(77));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_instance_this_mov_before_i32_overwrite_and_nineteen_arg_call_strict() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();

        // Function 0: instance method (param_count=2, parameter_types=[Int32]) where r0 (`this`)
        // is moved to r3, passed to CallDirect, and r3 is later overwritten with an I32.
        let mut entry = CompiledFunction::new("Chunks::markDirty".to_string(), 0, 2, 24);
        entry.parameter_types = vec![Type::Primitive(PrimitiveKind::Int32)];
        entry.return_type = Type::Primitive(PrimitiveKind::Int32);
        let mut insts = vec![
            Instruction::format_a(OpCode::Mov, 0, 3, 0, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 4, 1),
        ];
        for r in 5u16..22u16 {
            insts.push(Instruction::format_b(OpCode::LoadI32, 0, r, u32::from(r)));
        }
        insts.push(Instruction::format_call(OpCode::CallDirect, 2, 1, 3, 19));
        insts.push(Instruction::format_b(OpCode::LoadI32, 0, 3, 7));
        insts.push(Instruction::format_a(OpCode::AddI32, 0, 2, 2, 3));
        insts.push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));
        entry.instructions = insts;
        program.functions.push(entry);

        // Function 1: 19-parameter helper returning 99.
        let mut helper = CompiledFunction::new("Chunks::emit19".to_string(), 1, 19, 20);
        helper.return_type = Type::Primitive(PrimitiveKind::Int32);
        helper.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 19, 99),
            Instruction::format_a(OpCode::ReturnValue, 0, 19, 0, 0),
        ];
        program.functions.push(helper);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);

        let obj_addr = vm.heap.allocate(16, BlockTag::Object).expect("alloc obj");
        vm.register_stack.resize(2, Value::Null);
        vm.register_stack[0] = Value::Ref(obj_addr);
        vm.register_stack[1] = Value::I32(1);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 2).expect("must compile");
        if let Err(err) = res {
            panic!(
                "strict mode execution must succeed: {}",
                err.into_runtime_error()
            );
        }
        assert_eq!(vm.last_return_value, Value::I32(106));

        vm.register_stack.clear();
        vm.release_reference(obj_addr).expect("release obj");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_decref_clears_slot_despite_dead_decref_after_return_value() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        let mut func = CompiledFunction::new("Main::dead_decref_unwind".to_string(), 0, 0, 4);
        func.reference_registers = vec![0, 2];
        func.return_type = Type::Primitive(PrimitiveKind::Int32);
        func.instructions = vec![
            Instruction::format_c(OpCode::AllocObject, 0, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_b(OpCode::LoadNull, 0, 2, 0),
            Instruction::format_a(OpCode::GetFieldI32, 0, 3, 2, 8),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
            // Dead DecRef after ReturnValue must not keep r0 alive across unwind_blk.
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
        ];
        program.functions.push(func);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        let err = res.expect_err("null field access must trap");
        let msg = err.into_runtime_error().to_string();
        assert!(
            !msg.contains("zero-refcount"),
            "unwind must not double-decref r0: {msg}"
        );
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_shared_table_lock_free_dispatch_across_workers() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 1);
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 7),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);

        let opts = crate::RuntimeOptions::new().with_binary(program);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        vm.jit_mode = Some(JitMode::Eager);
        assert!(
            try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0)
                .expect("jit ok")
                .is_ok()
        );
        assert_eq!(vm.last_return_value, Value::I32(7));

        // Second worker with empty local jit_call_cache must dispatch via lock-free jit_shared
        // even while jit_engine mutex is held.
        let worker_handle = vm.thread_manager.create_thread("jit-worker".to_string());
        let mut worker_vm = vm.clone_for_worker(worker_handle);
        let _held_lock = vm.jit_engine.lock().expect("lock jit_engine");
        assert!(
            try_invoke_jit(&mut worker_vm, 0, u16::MAX, 0, 0)
                .expect("worker jit ok")
                .is_ok()
        );
        assert_eq!(worker_vm.last_return_value, Value::I32(7));
    }

    #[test]
    fn test_tiered_disqualification_bypassed_by_jit_strict() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut big_fn = CompiledFunction::new("Main::big_fn".to_string(), 0, 0, 300);
        big_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        big_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 99),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];

        let mut prog1 = BinaryProgram::new();
        prog1.functions.push(big_fn.clone());
        let mut tiered_vm = VirtualMachine::new(
            crate::RuntimeContext::new(crate::RuntimeOptions::new().with_binary(prog1))
                .expect("ctx"),
        );
        tiered_vm.jit_mode = Some(JitMode::Tiered);
        tiered_vm.jit_strict = false;
        for _ in 0..60 {
            let _ = try_invoke_jit(&mut tiered_vm, 0, u16::MAX, 0, 0);
        }
        assert_eq!(
            tiered_vm.jit_shared.states[0].load(std::sync::atomic::Ordering::Acquire),
            JitSharedTable::STATE_UNSUPPORTED
        );

        let mut prog2 = BinaryProgram::new();
        prog2.functions.push(big_fn);
        let mut strict_vm = VirtualMachine::new(
            crate::RuntimeContext::new(crate::RuntimeOptions::new().with_binary(prog2))
                .expect("ctx"),
        );
        strict_vm.jit_mode = Some(JitMode::Tiered);
        strict_vm.jit_strict = true;
        for _ in 0..55 {
            let _ = try_invoke_jit(&mut strict_vm, 0, u16::MAX, 0, 0);
        }
        assert_eq!(
            strict_vm.jit_shared.states[0].load(std::sync::atomic::Ordering::Acquire),
            JitSharedTable::STATE_COMPILED
        );
    }

    #[test]
    fn test_jit_mt_inline_incref_decref_pod_and_immortal() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        let mut func = CompiledFunction::new("Main::mt_arc".to_string(), 1, 1, 1);
        func.reference_registers = vec![0];
        func.return_type = Type::Primitive(PrimitiveKind::Int32);
        func.instructions = vec![
            Instruction::format_a(OpCode::IncRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 0, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(func);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        vm.enable_multithreading();

        let pod_addr = vm
            .heap
            .allocate(16, BlockTag::ObjectPod)
            .expect("alloc pod");
        vm.heap.buffer.atomic_inc_ref(pod_addr).expect("rc=2");
        vm.register_stack.resize(1, Value::Null);
        vm.register_stack[0] = Value::Ref(pod_addr);

        assert!(
            try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1)
                .expect("jit ok")
                .is_ok()
        );
        assert_eq!(vm.heap.read_header(pod_addr).expect("hdr").ref_count, 2);

        vm.release_reference(pod_addr).expect("rel 1");
        vm.release_reference(pod_addr).expect("rel 2");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_f64_nan_canonicalization_and_bounds_guard() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        // ArrayLength on a forged JIT_FNPTR_BIT ref must trap cleanly instead of reading OOB.
        let mut func = CompiledFunction::new("Main::oob_len".to_string(), 1, 1, 2);
        func.reference_registers = vec![0];
        func.return_type = Type::Primitive(PrimitiveKind::Int32);
        func.instructions = vec![
            Instruction::format_a(OpCode::ArrayLength, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(func);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        vm.register_stack.resize(1, Value::Null);
        vm.register_stack[0] = Value::FnPtr(42);
        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).expect("jit compiled");
        assert!(res.is_err(), "forged FnPtr passed to ArrayLength must trap");
    }

    #[test]
    fn test_tiered_small_native_wrapper_stays_interpreted() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        let native_idx = program
            .constant_pool
            .add_string("host_add_one")
            .expect("const pool");

        let mut wrapper_fn = CompiledFunction::new("Main::native_wrapper".to_string(), 1, 1, 2);
        wrapper_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        wrapper_fn.instructions = vec![
            Instruction::format_call(OpCode::CallExtern, 1, native_idx, 0, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(wrapper_fn);

        let mut tiered_vm = VirtualMachine::new(
            crate::RuntimeContext::new(
                crate::RuntimeOptions::new()
                    .with_binary(program.clone())
                    .with_jit_override(Some(JitMode::Tiered))
                    .with_native_function("host_add_one", dummy_add_one_cabi),
            )
            .expect("context"),
        );
        tiered_vm.register_stack.resize(1, Value::I32(10));
        for _ in 0..600 {
            assert!(try_invoke_jit(&mut tiered_vm, 0, u16::MAX, 0, 1).is_none());
        }
        assert_eq!(
            tiered_vm.jit_shared.states[0].load(std::sync::atomic::Ordering::Acquire),
            JitSharedTable::STATE_PENDING,
            "small loop-free native wrapper should stay interpreted in Tiered mode"
        );
    }

    #[test]
    fn test_jit_call_native_fast_bypasses_jit_slow_calls() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        let mut native_stub = CompiledFunction::new("Host::add_one".to_string(), 0, 1, 1);
        native_stub.return_type = Type::Primitive(PrimitiveKind::Int32);
        native_stub.instructions = vec![Instruction::format_a(OpCode::Return, 0, 0, 0, 0)];
        program.functions.push(native_stub);

        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 3);
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 41),
            Instruction::format_call(OpCode::CallNativeDirect, 0, 0, 1, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(1);

        unsafe extern "C" fn unboxed_add_one_i32(val: i32) -> i32 {
            val + 1
        }
        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Host::add_one", dummy_add_one_cabi);
        let mut ctx = crate::RuntimeContext::new(opts).expect("context");
        ctx.register_intrinsic("Math::round", JitIntrinsic::RoundF64);
        ctx.register_intrinsic("Math::copy_sign", JitIntrinsic::CopySignF64);
        ctx.register_intrinsic("Math::clamp", JitIntrinsic::Clamp);
        ctx.register_intrinsic("Math::sign", JitIntrinsic::Sign);
        ctx.native_registry.register_unboxed_c(
            "Host::add_one",
            unboxed_add_one_i32 as *const u8,
            crate::native::UnboxedNativeSignature::new(
                vec![crate::native::UnboxedAbiType::I32],
                crate::native::UnboxedAbiType::I32,
            ),
        );
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("run"), Value::I32(42));
        let telemetry = vm.telemetry();
        assert_eq!(telemetry.jit_slow_calls, 0);
    }

    #[test]
    fn test_purple_buffer_deduplicates_repeated_inc_dec_cycles() {
        use solix_common::bytecode::{
            BinaryProgram, CompiledClass, CompiledFunction, Instruction, OpCode,
        };

        let mut program = BinaryProgram::new();
        let mut node_class = CompiledClass::new("CycleNode".to_string(), 1, None, 8);
        node_class.reference_field_offsets = vec![0];
        program.classes.push(node_class);

        // Allocate CycleNode, keep one root in r1 (rc=1 -> 2), then IncRef/DecRef r1 2,000 times
        // in JIT Eager mode. Deduplication must ensure `purple_buffer` receives it at most once.
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 4);
        main_fn.reference_registers = vec![0, 1];
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 8),
            Instruction::format_a(OpCode::Mov, 0, 1, 0, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 2000),
            Instruction::format_b(OpCode::LoadI32, 0, 3, 1),
            // pc 4: loop head
            Instruction::format_a(OpCode::IncRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::SubI32, 0, 2, 2, 3),
            Instruction::format_c(OpCode::JumpIfTrue, 0, 2, -3),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(0);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_cycle_collector(true);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("run"), Value::I32(0));
        let telemetry = vm.telemetry();
        assert!(
            telemetry.cycle_collector_runs <= 1,
            "expected at most 1 teardown cycle collector run, got {}",
            telemetry.cycle_collector_runs
        );
        assert!(
            telemetry.cycle_collector_candidates <= 1,
            "expected <= 1 deduplicated purple candidate, got {}",
            telemetry.cycle_collector_candidates
        );
    }

    #[test]
    fn test_phase1_intrinsic_table_and_inline_ir_opcodes() {
        use crate::context::JitIntrinsic;

        let mut program = BinaryProgram::new();
        let idx_alpha = program
            .constant_pool
            .add_string("alpha")
            .expect("add_string") as u32;
        let idx_beta = program
            .constant_pool
            .add_string("beta")
            .expect("add_string") as u32;
        let idx_abs = program
            .constant_pool
            .add_string("Math::abs")
            .expect("add_string") as u32;

        // fn 0: lambda returning 42
        let mut lambda_fn = CompiledFunction::new("Main::lambda0".to_string(), 0, 0, 1);
        lambda_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        lambda_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 42),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(lambda_fn);

        // fn 1: exercises inline PackClosure(cap=0), AllocTuple + GetTuple, Instanceof(flags=13 & vt),
        // EqString(short), NeqString(short), and JitIntrinsic Math::abs(-17)
        let mut entry_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 10);
        entry_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        entry_fn.instructions = vec![
            // r0 = PackClosure(fn 0, cap=0) -> JIT_FNPTR_BIT | 0
            Instruction::format_call(OpCode::PackClosure, 0, 0, 0, 0),
            // r1 = AllocTuple(count=2)
            Instruction::format_b(OpCode::AllocTuple, 0, 1, 2),
            // r2 = "alpha", r3 = "alpha" (distinct alloc check), r4 = "beta"
            Instruction::format_b(OpCode::LoadConst, 0, 2, idx_alpha),
            Instruction::format_b(OpCode::LoadConst, 0, 3, idx_alpha),
            Instruction::format_b(OpCode::LoadConst, 0, 4, idx_beta),
            // r5 = EqString(r2, r3) == 1
            Instruction::format_a(OpCode::EqString, 0, 5, 2, 3),
            // r6 = NeqString(r2, r4) == 1
            Instruction::format_a(OpCode::NeqString, 0, 6, 2, 4),
            // r7 = Instanceof(r2, flags=13) == 1 (string check)
            Instruction::format_a(OpCode::Instanceof, 13, 7, 2, 0),
            // r8 = -17; r9 = CallSymbol("Math::abs", r8) == 17 via JitIntrinsic
            Instruction::format_b(OpCode::LoadI32, 0, 8, (-17i32) as u32),
            Instruction::format_call(OpCode::CallSymbol, 9, idx_abs as u16, 8, 1),
            // sum = r5 + r6 + r7 + r9 == 20
            Instruction::format_a(OpCode::AddI32, 0, 5, 5, 6),
            Instruction::format_a(OpCode::AddI32, 0, 5, 5, 7),
            Instruction::format_a(OpCode::AddI32, 0, 5, 5, 9),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
        ];
        program.functions.push(entry_fn);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let mut ctx = crate::RuntimeContext::new(opts).expect("context");
        assert_eq!(ctx.lookup_symbol_intrinsic("Math::abs"), None);
        ctx.register_intrinsic("Math::abs", JitIntrinsic::Abs);
        assert_eq!(
            ctx.lookup_symbol_intrinsic("Math::abs"),
            Some(JitIntrinsic::Abs)
        );
        ctx.register_intrinsic("Custom::abs", JitIntrinsic::Abs);
        assert_eq!(
            ctx.lookup_symbol_intrinsic("Custom::abs"),
            Some(JitIntrinsic::Abs)
        );

        let mut vm = VirtualMachine::new(ctx);
        let res = try_invoke_jit(&mut vm, 1, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "strict JIT execution must succeed");
        assert_eq!(vm.last_return_value, Value::I32(20));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_phase2_virtual_and_interface_pic_hits_jit_without_slow_calls() {
        let mut program = BinaryProgram::new();

        // Class 0: BaseWorker with virtual step(this, x) -> x + 1
        let mut base_cls =
            solix_common::bytecode::CompiledClass::new("BaseWorker".to_string(), 0, None, 8);
        base_cls.vtable = vec![0];
        program.classes.push(base_cls);

        let mut base_step = CompiledFunction::new("BaseWorker::step".to_string(), 0, 2, 2);
        base_step.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        base_step.instructions = vec![
            Instruction::format_a(OpCode::AddI32Imm, 0, 1, 1, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(base_step);

        // Class 1: SubWorker extends BaseWorker, overrides slot 0 -> fn 1 (x + 2), implements iface 1 slot 0 -> fn 1
        let mut sub_cls =
            solix_common::bytecode::CompiledClass::new("SubWorker".to_string(), 1, Some(0), 8);
        sub_cls.vtable = vec![1];
        sub_cls.itable.push((1, vec![1]));
        program.classes.push(sub_cls);

        let mut sub_step = CompiledFunction::new("SubWorker::step".to_string(), 0, 2, 2);
        sub_step.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        sub_step.instructions = vec![
            Instruction::format_a(OpCode::AddI32Imm, 0, 1, 1, 2),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(sub_step);

        // fn 2: Main::main -> allocates SubWorker (class 1), calls CallVirtual(slot 0) 10x and CallInterface(iface 1, slot 0) 10x
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 5);
        main_fn.reference_registers = vec![0];
        main_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 8),
            Instruction::format_b(OpCode::LoadI32, 0, 1, 0), // acc = 0
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0), // i = 0
            // loop header pc=3: if i >= 10 jump to 8
            Instruction::format_b(OpCode::LoadI32, 0, 3, 10),
            Instruction::format_a(OpCode::LtI32, 0, 4, 2, 3),
            Instruction::format_b(OpCode::JumpIfFalse, 0, 4, 5), // -> pc 10
            // r1 = CallVirtual(slot 0, args=[r0, r1])
            Instruction::format_call(OpCode::CallVirtual, 1, 0, 0, 2),
            // r1 = CallInterface(iface 1 slot 0 = (1<<8)|0, args=[r0, r1])
            Instruction::format_call(OpCode::CallInterface, 1, 256, 0, 2),
            Instruction::format_a(OpCode::AddI32Imm, 0, 2, 2, 1),
            Instruction::format_b(OpCode::Jump, 0, 0, (-6i32) as u32), // -> pc 3
            // pc=10: DecRef r0, return r1
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(main_fn);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        let res = try_invoke_jit(&mut vm, 2, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "strict JIT execution must succeed");
        assert_eq!(vm.last_return_value, Value::I32(40));
        let slow_calls = vm.telemetry().jit_slow_calls;
        let ptr1 = vm.jit_shared.ptrs[1].load(std::sync::atomic::Ordering::Relaxed);
        let state1 = vm.jit_shared.states[1].load(std::sync::atomic::Ordering::Relaxed);
        let sig1 = vm.jit_shared.sigs[1].get().cloned();
        let resolved_direct = resolve_jit_target_ptr(&mut vm, 1, 2, 3u32, 0);
        assert!(
            slow_calls <= 2,
            "expected PIC to hit JIT directly with <=2 slow calls, got {slow_calls} (ptr1={ptr1:#x}, state1={state1}, sig1={sig1:?}, resolved_direct={resolved_direct:?})"
        );
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_phase3_direct_cabi_and_unboxed_native_calls_bypass_slow_path() {
        use crate::native::{SolixCValue, UnboxedAbiType, UnboxedNativeSignature};
        use std::ffi::c_void;

        unsafe extern "C-unwind" fn cabi_add_i32(
            _ctx: *mut c_void,
            args: *const SolixCValue,
            arg_count: u32,
            _out_error: *mut SolixCValue,
        ) -> SolixCValue {
            if arg_count < 2 || args.is_null() {
                return SolixCValue::i32_val(0);
            }
            let lhs = unsafe { (*args.add(0)).payload as i32 };
            let rhs = unsafe { (*args.add(1)).payload as i32 };
            SolixCValue::i32_val(lhs + rhs)
        }

        unsafe extern "C" fn unboxed_mul_i32(lhs: i32, rhs: i32) -> i32 {
            lhs * rhs
        }

        let mut program = BinaryProgram::new();
        let idx_cabi = program
            .constant_pool
            .add_string("TestNative::cabi_add")
            .expect("add_string");
        let idx_unboxed = program
            .constant_pool
            .add_string("TestNative::unboxed_mul")
            .expect("add_string");

        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 4);
        main_fn.return_type = solix_common::Type::Primitive(solix_common::PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 6),
            Instruction::format_b(OpCode::LoadI32, 0, 1, 7),
            Instruction::format_call(OpCode::CallSymbol, 2, idx_cabi, 0, 2),
            Instruction::format_call(OpCode::CallSymbol, 3, idx_unboxed, 0, 2),
            Instruction::format_a(OpCode::AddI32, 0, 2, 2, 3),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];
        program.functions.push(main_fn);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let mut ctx = crate::RuntimeContext::new(opts).expect("context");
        unsafe extern "C" fn unboxed_add_i32(lhs: i32, rhs: i32) -> i32 {
            lhs + rhs
        }
        ctx.native_registry
            .register_c("TestNative::cabi_add", cabi_add_i32);
        ctx.native_registry.register_unboxed_c(
            "TestNative::cabi_add",
            unboxed_add_i32 as *const u8,
            UnboxedNativeSignature::new(
                vec![UnboxedAbiType::I32, UnboxedAbiType::I32],
                UnboxedAbiType::I32,
            ),
        );
        ctx.native_registry
            .register_c("TestNative::unboxed_mul", cabi_add_i32);
        ctx.native_registry.register_unboxed_c(
            "TestNative::unboxed_mul",
            unboxed_mul_i32 as *const u8,
            UnboxedNativeSignature::new(
                vec![UnboxedAbiType::I32, UnboxedAbiType::I32],
                UnboxedAbiType::I32,
            ),
        );
        let mut vm = VirtualMachine::new(ctx);
        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        if let Err(err) = res {
            panic!("strict JIT execution failed: {}", err.into_runtime_error());
        }
        // 6 + 7 = 13 (cabi_add), 6 * 7 = 42 (unboxed_mul) -> 55
        assert_eq!(vm.last_return_value, Value::I32(55));
        assert_eq!(
            vm.telemetry().jit_slow_calls,
            0,
            "direct C-ABI and unboxed native calls must incur 0 slow calls"
        );
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_tiered_void_call_with_aliased_dst_preserves_ref_register() {
        use solix_common::bytecode::{
            BinaryProgram, CompiledClass, CompiledFunction, Instruction, OpCode,
        };
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        program
            .classes
            .push(CompiledClass::new("BoxedVal".to_string(), 1, None, 16));

        // Func 0: void BoxedVal::init(self) — loop-free so Tiered mode keeps it interpreted.
        let mut init_fn = CompiledFunction::new("BoxedVal::init".to_string(), 1, 1, 2);
        init_fn.return_type = Type::Primitive(PrimitiveKind::Void);
        init_fn.reference_registers = vec![0];
        init_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 77),
            Instruction::format_a(OpCode::SetFieldI32, 0, 1, 0, 8),
            Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
        ];
        program.functions.push(init_fn);

        // Func 1: Main::main() — includes a backward jump so Tiered mode JIT-compiles it.
        // Calls BoxedVal::init(r0) with void return (call_dst = 2 unused) while r0 is live as a Ref.
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 3);
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn.reference_registers = vec![0];
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 16),
            Instruction::format_call(OpCode::CallDirect, 2, 0, 0, 1),
            Instruction::format_a(OpCode::GetFieldI32, 0, 1, 0, 8),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            Instruction::format_c(OpCode::JumpIfTrue, 0, 2, -1),
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(1);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Tiered));
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("tiered run must succeed"), Value::I32(77));
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_phase4_acyclic_single_thread_decref_bypasses_slow_call() {
        use solix_common::bytecode::{
            BinaryProgram, CompiledClass, CompiledFunction, Instruction, OpCode,
        };

        let mut program = BinaryProgram::new();
        // POD class (no ref fields, no destructor -> BlockTag::ObjectPod -> acyclic).
        program
            .classes
            .push(CompiledClass::new("PodPoint".to_string(), 1, None, 16));

        // Allocate PodPoint, keep one root in r1 (rc=1 -> 2), then IncRef/DecRef r1 2,000 times
        // in JIT Eager strict mode with cycle collector enabled. Acyclic DecRef must stay inline.
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 4);
        main_fn.reference_registers = vec![0, 1];
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 16),
            Instruction::format_a(OpCode::Mov, 0, 1, 0, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 2000),
            Instruction::format_b(OpCode::LoadI32, 0, 3, 1),
            Instruction::format_a(OpCode::IncRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::SubI32, 0, 2, 2, 3),
            Instruction::format_c(OpCode::JumpIfTrue, 0, 2, -3),
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(0);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("run"), Value::I32(0));
        assert_eq!(
            vm.telemetry().jit_slow_calls,
            0,
            "acyclic single-thread DecRef with rc>=2 must not fall back to rt_dec_ref"
        );
        assert!(
            vm.purple_buffer.is_empty(),
            "acyclic PodPoint must never enter purple_buffer"
        );
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_phase5_array_memset_and_block_bounds_cache() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        // Allocates int32[16] (via call_memset), verifies zero-init, writes arr[idx] = 42
        // and immediately reads arr[idx] via the same-block bounds cache, plus checks OOB trap safety.
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 5);
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn.reference_registers = vec![0];
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 16), // r1 = 16
            Instruction::format_a(OpCode::AllocArray, 0, 0, 1, 4), // r0 = new int32[16]
            Instruction::format_b(OpCode::LoadI32, 0, 2, 7),  // r2 = idx 7
            Instruction::format_a(OpCode::GetArray, 0, 3, 0, 2), // r3 = arr[7] (must be 0 from memset)
            Instruction::format_b(OpCode::LoadI32, 0, 4, 42),    // r4 = 42
            Instruction::format_a(OpCode::SetArray, 0, 0, 2, 4), // arr[7] = 42 (populates bounds cache)
            Instruction::format_a(OpCode::GetArray, 0, 4, 0, 2), // r4 = arr[7] (hits bounds cache)
            Instruction::format_a(OpCode::AddI32, 0, 3, 3, 4),   // r3 = 0 + 42
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(0);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("run"), Value::I32(42));
        assert_eq!(vm.telemetry().jit_slow_calls, 0);
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_phase6_background_jit_and_osr_mid_loop_entry() {
        use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
        use solix_common::types::{PrimitiveKind, Type};

        let mut program = BinaryProgram::new();
        // Func 0: sums 1..=5000 in a loop. In Tiered mode, poll_safepoint_tick triggers
        // background OSR compilation and mid-loop native transfer without stalling.
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 3);
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 0), // 0: sum = 0
            Instruction::format_b(OpCode::LoadI32, 0, 1, 5000), // 1: count = 5000
            // pc 2: loop header (OSR target)
            Instruction::format_a(OpCode::AddI32Imm, 0, 0, 0, 1), // 2: sum += 1
            Instruction::format_a(OpCode::SubI32Imm, 0, 1, 1, 1), // 3: count -= 1
            Instruction::format_c(OpCode::JumpIfTrue, 0, 1, -2),  // 4: backedge to pc 2
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0), // 5
        ];
        program.functions.push(main_fn);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Tiered));
        let ctx = crate::RuntimeContext::new(opts).expect("context");
        let mut vm = VirtualMachine::new(ctx);

        // Compile OSR entry directly at loop header pc=2 and enter mid-loop from a simulated frame.
        {
            let mut guard = vm
                .jit_engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.is_none() {
                *guard = JitEngine::try_new(&vm).map(Box::new);
            }
            let engine = guard.as_mut().expect("jit engine");
            let osr_ptr = compiler::ensure_osr_compiled_with_context(
                &vm.context,
                JitMode::Tiered,
                false,
                engine,
                0,
                2,
            );
            assert!(osr_ptr.is_some(), "OSR entry at pc=2 must compile");
        }

        let reg_base = vm.register_stack.len() as u32;
        vm.register_stack
            .extend_from_slice(&[Value::I32(123), Value::I32(5000), Value::Null]);
        vm.call_frames.push(crate::frame::CallFrame {
            function_id: 0,
            binary_id: 0,
            pc: 2,
            register_base: reg_base,
            register_count: 3,
            caller_dst: u16::MAX,
            active_closure: None,
            inst_ptr: std::ptr::null(),
        });

        let osr_res = match try_osr_enter_or_schedule(&mut vm, 0, 2) {
            Some(Ok(val)) => val,
            Some(Err(trap)) => panic!("OSR execution failed: {}", trap.into_runtime_error()),
            None => panic!("OSR entry did not execute"),
        };
        assert_eq!(osr_res, Value::I32(5123));
        vm.call_frames.clear();
        vm.register_stack.truncate(reg_base as usize);
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_extended_math_intrinsics_and_unboxed_ref_tail_call() {
        use crate::native::{UnboxedAbiType, UnboxedNativeSignature};
        use solix_common::bytecode::{
            BinaryProgram, CompiledClass, CompiledFunction, Instruction, OpCode,
        };
        use solix_common::types::{PrimitiveKind, Type};

        extern "C" fn unboxed_identity_ref(_vm_ctx: *mut std::ffi::c_void, obj_ref: u32) -> u32 {
            obj_ref
        }

        let mut program = BinaryProgram::new();
        program
            .classes
            .push(CompiledClass::new("BoxObj".to_string(), 1, None, 16));

        let idx_f_neg = u32::from(program.constant_pool.add_f64(-3.7).expect("add_f64"));
        let idx_f_pos = u32::from(program.constant_pool.add_f64(2.0).expect("add_f64"));
        let idx_f_lo = u32::from(program.constant_pool.add_f64(0.0).expect("add_f64"));
        let idx_f_hi = u32::from(program.constant_pool.add_f64(10.0).expect("add_f64"));

        // Func 0: Math::round(float64)
        let mut fn_round = CompiledFunction::new("Math::round".to_string(), 0, 1, 1);
        fn_round.return_type = Type::Primitive(PrimitiveKind::Float64);
        fn_round.instructions = vec![Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)];
        program.functions.push(fn_round);

        // Func 1: Math::copy_sign(float64, float64)
        let mut fn_copysign = CompiledFunction::new("Math::copy_sign".to_string(), 0, 2, 2);
        fn_copysign.return_type = Type::Primitive(PrimitiveKind::Float64);
        fn_copysign.instructions = vec![Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)];
        program.functions.push(fn_copysign);

        // Func 2: Math::clamp(float64, float64, float64)
        let mut fn_clamp = CompiledFunction::new("Math::clamp".to_string(), 0, 3, 3);
        fn_clamp.return_type = Type::Primitive(PrimitiveKind::Float64);
        fn_clamp.instructions = vec![Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)];
        program.functions.push(fn_clamp);

        // Func 3: Math::sign(int32)
        let mut fn_sign = CompiledFunction::new("Math::sign".to_string(), 0, 1, 1);
        fn_sign.return_type = Type::Primitive(PrimitiveKind::Int32);
        fn_sign.instructions = vec![Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)];
        program.functions.push(fn_sign);

        // Func 4: Native::id_ref(Ref) -> Ref (with SolixVmContext*)
        let mut fn_native_ref = CompiledFunction::new("Native::id_ref".to_string(), 0, 1, 1);
        fn_native_ref.return_type = Type::Class {
            symbol_name: "BoxObj".to_string(),
            type_arguments: Vec::new(),
        };
        fn_native_ref.reference_registers = vec![0];
        fn_native_ref.instructions = vec![Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)];
        program.functions.push(fn_native_ref);

        // Func 5: Wrapper::tail_id_ref(Ref) -> Ref using TailCallDirect to Native::id_ref
        let mut fn_tail_wrap = CompiledFunction::new("Wrapper::tail_id_ref".to_string(), 0, 1, 2);
        fn_tail_wrap.return_type = Type::Class {
            symbol_name: "BoxObj".to_string(),
            type_arguments: Vec::new(),
        };
        fn_tail_wrap.reference_registers = vec![0, 1];
        fn_tail_wrap.instructions = vec![
            Instruction::format_call(OpCode::TailCallDirect, 1, 4, 0, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(fn_tail_wrap);

        // Func 6: Main::main() -> int32
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 10);
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn.reference_registers = vec![8, 9];
        main_fn.instructions = vec![
            // round(-3.7) == -4.0
            Instruction::format_b(OpCode::LoadConst, 0, 0, idx_f_neg),
            Instruction::format_call(OpCode::CallDirect, 1, 0, 0, 1),
            // copy_sign(2.0, -3.7) == -2.0
            Instruction::format_b(OpCode::LoadConst, 0, 2, idx_f_pos),
            Instruction::format_b(OpCode::LoadConst, 0, 3, idx_f_neg),
            Instruction::format_call(OpCode::CallDirect, 4, 1, 2, 2),
            // clamp(-3.7, 0.0, 10.0) == 0.0
            Instruction::format_b(OpCode::LoadConst, 0, 5, idx_f_lo),
            Instruction::format_b(OpCode::LoadConst, 0, 6, idx_f_hi),
            Instruction::format_call(OpCode::CallDirect, 7, 2, 4, 3), // clamp(-2.0, 0.0, 10.0) == 0.0
            // sum: round + copysign + clamp = -4.0 + -2.0 + 0.0 = -6.0 -> i32(-6)
            Instruction::format_a(OpCode::AddF64, 0, 1, 1, 4),
            Instruction::format_a(OpCode::AddF64, 0, 1, 1, 7),
            Instruction::format_a(OpCode::CastCheck, 3, 0, 1, 0),
            // sign(-6) == -1
            Instruction::format_call(OpCode::CallDirect, 2, 3, 0, 1),
            Instruction::format_a(OpCode::AddI32, 0, 0, 0, 2), // -7
            // Allocate BoxObj and round-trip through TailCallDirect unboxed Ref+VmCtx native
            Instruction::format_a(OpCode::AllocObject, 0, 8, 1, 16),
            Instruction::format_call(OpCode::CallDirect, 9, 5, 8, 1),
            Instruction::format_a(OpCode::DecRef, 0, 9, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(6);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let mut ctx = crate::RuntimeContext::new(opts).expect("context");
        ctx.register_intrinsic("Math::round", JitIntrinsic::RoundF64);
        ctx.register_intrinsic("Math::copy_sign", JitIntrinsic::CopySignF64);
        ctx.register_intrinsic("Math::clamp", JitIntrinsic::Clamp);
        ctx.register_intrinsic("Math::sign", JitIntrinsic::Sign);
        ctx.native_registry.register_unboxed_c(
            "Native::id_ref",
            unboxed_identity_ref as *const u8,
            UnboxedNativeSignature::new(vec![UnboxedAbiType::Ref], UnboxedAbiType::Ref)
                .with_vm_ctx(),
        );
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("run"), Value::I32(-7));
        assert_eq!(vm.telemetry().jit_slow_calls, 0);
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_uniform_c_abi_ten_args_and_boxed_unboxing_bypass_slow_calls() {
        use crate::native::{UnboxedAbiType, UnboxedNativeSignature};
        use solix_common::bytecode::{
            BinaryProgram, CompiledClass, CompiledFunction, Instruction, OpCode,
        };
        use solix_common::types::{PrimitiveKind, Type};

        extern "C" fn uniform_static_sum10(
            vm_ctx: *mut std::ffi::c_void,
            this_ref: u32,
            a0: i32,
            a1: i32,
            a2: i32,
            a3: i32,
            a4: i32,
            a5: i32,
            a6: i32,
            a7: i32,
            a8: i32,
            a9: i32,
        ) -> i32 {
            assert!(!vm_ctx.is_null(), "vm_ctx must be passed");
            assert_eq!(this_ref, 0, "static uniform C ABI must pass this_ref = 0");
            a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9
        }

        extern "C" fn uniform_instance_add(
            vm_ctx: *mut std::ffi::c_void,
            this_ref: u32,
            delta: i32,
        ) -> i32 {
            assert!(!vm_ctx.is_null(), "vm_ctx must be passed");
            assert_ne!(
                this_ref, 0,
                "instance uniform C ABI must pass non-null this_ref"
            );
            delta + 100
        }

        let mut program = BinaryProgram::new();
        program
            .classes
            .push(CompiledClass::new("Widget".to_string(), 1, None, 16));

        // Func 0: Native::sum10 (10 i32 args, static uniform C ABI)
        let mut fn_sum10 = CompiledFunction::new("Native::sum10".to_string(), 0, 10, 10);
        fn_sum10.return_type = Type::Primitive(PrimitiveKind::Int32);
        fn_sum10.instructions = vec![Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)];
        program.functions.push(fn_sum10);

        // Func 1: Widget::add(self, delta) (instance uniform C ABI)
        let mut fn_widget_add = CompiledFunction::new("Widget::add".to_string(), 1, 2, 2);
        fn_widget_add.return_type = Type::Primitive(PrimitiveKind::Int32);
        fn_widget_add.reference_registers = vec![0];
        fn_widget_add.instructions = vec![Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0)];
        program.functions.push(fn_widget_add);

        // Func 2: Main::main()
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 13);
        main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        main_fn.reference_registers = vec![10];
        let mut insts = Vec::new();
        for idx in 0..10u16 {
            insts.push(Instruction::format_b(
                OpCode::LoadI32,
                0,
                idx,
                u32::from(idx + 1),
            ));
        }
        insts.push(Instruction::format_call(OpCode::CallDirect, 11, 0, 0, 10)); // sum(1..=10) = 55
        insts.push(Instruction::format_a(OpCode::AllocObject, 0, 10, 1, 16));
        insts.push(Instruction::format_b(OpCode::LoadI32, 0, 11, 5)); // delta = 5 (wait: save 55 in r12)
        // Store 55 in r12 before overwriting r11
        let save_idx = insts.len() - 1;
        insts.insert(save_idx, Instruction::format_a(OpCode::Mov, 0, 12, 11, 0));
        insts.push(Instruction::format_call(OpCode::CallDirect, 11, 1, 10, 2)); // 5 + 100 = 105
        insts.push(Instruction::format_a(OpCode::AddI32, 0, 12, 12, 11)); // 55 + 105 = 160
        insts.push(Instruction::format_a(OpCode::DecRef, 0, 10, 0, 0));
        insts.push(Instruction::format_a(OpCode::ReturnValue, 0, 12, 0, 0));
        main_fn.instructions = insts;
        program.functions.push(main_fn);
        program.entry_point_id = Some(2);

        let opts = crate::RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_jit_strict(true)
            .with_native_function("Native::sum10", dummy_zero_cabi)
            .with_native_function("Widget::add", dummy_zero_cabi);
        let mut ctx = crate::RuntimeContext::new(opts).expect("context");
        ctx.register_intrinsic("Math::round", JitIntrinsic::RoundF64);
        ctx.register_intrinsic("Math::copy_sign", JitIntrinsic::CopySignF64);
        ctx.register_intrinsic("Math::clamp", JitIntrinsic::Clamp);
        ctx.register_intrinsic("Math::sign", JitIntrinsic::Sign);
        ctx.native_registry.register_unboxed_c(
            "Native::sum10",
            uniform_static_sum10 as *const u8,
            UnboxedNativeSignature::new(vec![UnboxedAbiType::I32; 10], UnboxedAbiType::I32)
                .with_uniform_c_abi(false),
        );
        ctx.native_registry.register_unboxed_c(
            "Widget::add",
            uniform_instance_add as *const u8,
            UnboxedNativeSignature::new(vec![UnboxedAbiType::I32], UnboxedAbiType::I32)
                .with_uniform_c_abi(true),
        );
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("run"), Value::I32(160));
        assert_eq!(vm.telemetry().jit_slow_calls, 0);
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_alloc_tuple_clears_freed_bit_on_reused_tlab() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 1);
        main_fn.reference_registers = vec![0];
        main_fn.instructions = vec![
            Instruction::format_a(OpCode::AllocTuple, 0, 0, 2, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(main_fn);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager));
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        let (cursor, _limit) = vm.heap.ensure_tlab_for_jit();
        vm.heap.mark_tlab_reused_for_test();
        let expected_payload = (vm.heap.static_size() + cursor + 8) as u32;
        vm.heap.buffer.mark_freed(expected_payload);
        assert!(vm.heap.buffer.is_freed(expected_payload));

        let res = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 0).expect("must compile");
        assert!(res.is_ok(), "AllocTuple must succeed on reused TLAB");
        if let Value::Ref(tuple_addr) = vm.last_return_value {
            assert_eq!(tuple_addr, expected_payload);
            assert!(
                !vm.heap.buffer.is_freed(tuple_addr),
                "JIT AllocTuple fast path must clear freed_bits for allocated payload"
            );
            vm.release_reference(tuple_addr).expect("release tuple");
        } else {
            panic!("expected Ref tuple, got {:?}", vm.last_return_value);
        }
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_set_array_slow_releases_moved_ref_on_errors() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        program
            .classes
            .push(solix_common::bytecode::CompiledClass::new(
                "BaseObj", 0, None, 16,
            ));
        program
            .classes
            .push(solix_common::bytecode::CompiledClass::new(
                "OtherObj", 1, None, 16,
            ));
        let options = RuntimeOptions::new().with_binary(program);
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);

        // Allocate typed BaseObj[] array (vtable 0, covariant check flag 0x80).
        let Ok(arr_addr) = alloc_array_trap(&mut vm.heap, 2, 8, 0x80, 0) else {
            panic!("base array allocation failed");
        };

        // Allocate OtherObj[] array (vtable 1, covariant check flag 0x80).
        let Ok(arr2_addr) = alloc_array_trap(&mut vm.heap, 2, 8, 0x80 | 1, 1) else {
            panic!("other array allocation failed");
        };

        let moved_mismatch = vm
            .heap
            .allocate(16, BlockTag::Object)
            .expect("obj mismatch");
        vm.heap
            .write_u32(moved_mismatch, 0)
            .expect("set base vtable");
        let err_mismatch = vm.jit_set_array_slow(arr2_addr, 0, Value::Ref(moved_mismatch), true);
        assert!(err_mismatch.is_err(), "expected ArrayStoreMismatch");

        let moved_oob = vm.heap.allocate(16, BlockTag::Object).expect("obj oob");
        vm.heap.write_u32(moved_oob, 1).expect("set other vtable");
        let err_oob = vm.jit_set_array_slow(arr2_addr, 5, Value::Ref(moved_oob), true);
        assert!(err_oob.is_err(), "expected IndexOutOfBounds");

        let moved_prim = vm.heap.allocate(16, BlockTag::Object).expect("obj prim");
        let Ok(prim_arr) = alloc_array_trap(&mut vm.heap, 2, 4, 5, 0) else {
            panic!("primitive array allocation failed");
        };
        let err_prim = vm.jit_set_array_slow(prim_arr, 0, Value::Ref(moved_prim), true);
        assert!(err_prim.is_err(), "expected TypeMismatch");

        vm.release_reference(arr_addr).expect("free arr");
        vm.release_reference(arr2_addr).expect("free arr2");
        vm.release_reference(prim_arr).expect("free prim_arr");
        vm.verify_clean_memory()
            .expect("moved objects must not leak on jit_set_array_slow errors");
    }

    #[test]
    fn test_jit_set_array_slow_multithreaded_swap_no_double_free() {
        use crate::{RuntimeContext, RuntimeOptions};
        use std::sync::{Arc, Barrier};

        let mut program = BinaryProgram::new();
        program
            .classes
            .push(solix_common::bytecode::CompiledClass::new(
                "SharedItem",
                0,
                None,
                16,
            ));
        let context = RuntimeContext::new(RuntimeOptions::new().with_binary(program)).expect("ctx");
        let mut main_vm = VirtualMachine::new(context);
        main_vm.enable_multithreading();

        let Ok(ref_arr) = alloc_array_trap(&mut main_vm.heap, 1, 8, 13, 0) else {
            panic!("ref array allocation failed");
        };
        let Ok(boxed_arr) = alloc_array_trap(&mut main_vm.heap, 1, 8, 0, 0) else {
            panic!("boxed array allocation failed");
        };

        let barrier = Arc::new(Barrier::new(4));
        let mut handles = Vec::new();
        for worker_index in 0..4 {
            let worker_handle = main_vm
                .thread_manager
                .create_thread(format!("arr-swap-worker-{worker_index}"));
            let mut worker_vm = main_vm.clone_for_worker(worker_handle);
            let shared_barrier = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                shared_barrier.wait();
                for _iter in 0..500 {
                    let ref_item = worker_vm
                        .heap
                        .allocate(16, BlockTag::ObjectPod)
                        .expect("ref item");
                    assert!(
                        worker_vm
                            .jit_set_array_slow(ref_arr, 0, Value::Ref(ref_item), true)
                            .is_ok()
                    );

                    let boxed_item = worker_vm
                        .heap
                        .allocate(16, BlockTag::ObjectPod)
                        .expect("boxed item");
                    assert!(
                        worker_vm
                            .jit_set_array_slow(boxed_arr, 0, Value::Ref(boxed_item), true)
                            .is_ok()
                    );
                }
                worker_vm.heap.flush_thread_local_state();
            }));
        }
        for handle in handles {
            handle.join().expect("worker join");
        }
        main_vm.release_reference(ref_arr).expect("release ref_arr");
        main_vm
            .release_reference(boxed_arr)
            .expect("release boxed_arr");
        main_vm.heap.flush_thread_local_state();
        main_vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_pic_slot_write_once_four_entries_thread_safe() {
        use std::sync::{Arc, Barrier};

        let pic_slot = Arc::new(JitPicSlot::new(u32::MAX));
        let barrier = Arc::new(Barrier::new(4));
        let mut handles = Vec::new();
        for worker_index in 0..4u32 {
            let shared_slot = Arc::clone(&pic_slot);
            let shared_barrier = Arc::clone(&barrier);
            handles.push(std::thread::spawn(move || {
                shared_barrier.wait();
                for round in 0..200u32 {
                    let vtable_id = (worker_index + round) % 4;
                    let expected_fn = 0x1000usize + (vtable_id as usize) * 0x100;
                    shared_slot.insert(vtable_id, expected_fn);
                    for entry in &shared_slot.entries {
                        let observed_vt = entry.vtable_id.load(Ordering::Acquire);
                        if observed_vt < JIT_PIC_WRITING_VTABLE {
                            let observed_fn = entry.fn_ptr.load(Ordering::Acquire);
                            assert_eq!(observed_fn, 0x1000usize + (observed_vt as usize) * 0x100);
                        }
                    }
                }
            }));
        }
        for handle in handles {
            handle.join().expect("worker join");
        }
        // Megamorphic 5th vtable must not overwrite any published entry.
        pic_slot.insert(99, 0xDEAD_BEEF);
        for entry in &pic_slot.entries {
            let observed_vt = entry.vtable_id.load(Ordering::Acquire);
            assert!(observed_vt < 4);
            assert_eq!(
                entry.fn_ptr.load(Ordering::Acquire),
                0x1000usize + (observed_vt as usize) * 0x100
            );
        }
    }

    #[test]
    fn test_jit_direct_recursion_traps_stack_overflow() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let mut recurse_fn = CompiledFunction::new("Main::recurse".to_string(), 0, 1, 2);
        recurse_fn.parameter_types = vec![Type::Primitive(PrimitiveKind::Int32)];
        recurse_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
        recurse_fn.instructions = vec![
            Instruction::format_call(OpCode::CallDirect, 0, 0, 0, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        ];
        program.functions.push(recurse_fn);
        program.entry_point_id = Some(0);

        let options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_override(Some(JitMode::Eager))
            .with_max_call_stack_depth(16);
        let context = RuntimeContext::new(options).expect("context");
        let mut vm = VirtualMachine::new(context);
        vm.register_stack[0] = Value::I32(0);

        let result = try_invoke_jit(&mut vm, 0, u16::MAX, 0, 1).unwrap_or_else(|| {
            let reason = vm.jit_engine.lock().ok().and_then(|guard| {
                guard
                    .as_ref()
                    .and_then(|eng| eng.unsupported_reasons.get(&0).cloned())
            });
            let state = vm.jit_call_cache.first().map(|entry| entry.state);
            let eng_some = vm
                .jit_engine
                .lock()
                .ok()
                .is_some_and(|guard| guard.is_some());
            panic!("must compile, state={state:?}, eng_some={eng_some}, reason={reason:?}");
        });
        let err = result
            .expect_err("infinite direct JIT recursion must trap")
            .into_runtime_error();
        assert!(
            matches!(err, crate::exceptions::RuntimeError::StackOverflow { .. }),
            "expected StackOverflow, got {err:?}"
        );
    }

    #[test]
    fn test_interpreter_tail_call_and_compare_jump_backedges_observe_abort() {
        use crate::{RuntimeContext, RuntimeOptions};

        // Test 1: infinite TailCallDirect loop stops promptly on BIT_STOP_ABORT.
        let mut tail_program = BinaryProgram::new();
        let mut tail_fn = CompiledFunction::new("Main::tail_loop".to_string(), 0, 0, 1);
        tail_fn.instructions = vec![Instruction::format_call(OpCode::TailCallDirect, 0, 0, 0, 0)];
        tail_program.functions.push(tail_fn);
        tail_program.entry_point_id = Some(0);
        let tail_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(tail_program)
                .with_jit_override(Some(JitMode::Off)),
        )
        .expect("tail ctx");
        let mut tail_vm = VirtualMachine::new(tail_ctx);
        tail_vm
            .thread_handle
            .safepoint_flags
            .fetch_or(crate::vm::thread::BIT_STOP_ABORT, Ordering::Release);
        let tail_err = tail_vm.run().expect_err("tail loop must abort");
        assert!(
            matches!(
                tail_err,
                crate::exceptions::RuntimeError::ThreadAborted { .. }
            ),
            "expected ThreadAborted, got {tail_err:?}"
        );

        // Test 2: infinite JumpIfLtI32 backward branch stops promptly on BIT_STOP_ABORT.
        let mut cmp_program = BinaryProgram::new();
        let mut cmp_fn = CompiledFunction::new("Main::cmp_loop".to_string(), 0, 0, 2);
        cmp_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 1, 1),
            Instruction::format_a(OpCode::JumpIfLtI32, 0, 0, 1, 0),
            Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
        ];
        cmp_program.functions.push(cmp_fn);
        cmp_program.entry_point_id = Some(0);
        let cmp_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(cmp_program)
                .with_jit_override(Some(JitMode::Off)),
        )
        .expect("cmp ctx");
        let mut cmp_vm = VirtualMachine::new(cmp_ctx);
        cmp_vm
            .thread_handle
            .safepoint_flags
            .fetch_or(crate::vm::thread::BIT_STOP_ABORT, Ordering::Release);
        let cmp_err = cmp_vm.run().expect_err("cmp loop must abort");
        assert!(
            matches!(
                cmp_err,
                crate::exceptions::RuntimeError::ThreadAborted { .. }
            ),
            "expected ThreadAborted, got {cmp_err:?}"
        );
    }

    #[test]
    fn test_strided_array_fill_loop_bool_i32_f64() {
        use crate::{RuntimeContext, RuntimeOptions};

        let mut program = BinaryProgram::new();
        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 6);
        // r0 = array len 6, r1 = array, r2 = idx, r3 = bound, r4 = step 2, r5 = fill val
        main_fn.reference_registers = vec![1];
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 6),
            Instruction::format_a(OpCode::AllocArray, 11, 1, 0, 1),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 3, 6),
            Instruction::format_b(OpCode::LoadI32, 0, 4, 2),
            Instruction::format_b(OpCode::LoadBool, 0, 5, 1),
            // pc 6: SetArray r1[r2] = r5; pc 7: ForLoopI32 r2, bound=r3, step=r4 (flags 0x80|0x20|4), offset=-1
            Instruction::format_a(OpCode::SetArray, 0, 1, 2, 5),
            Instruction::format_a(OpCode::ForLoopI32, 0xA4, 2, 3, (-1i16) as u16),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(0);
        let ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program)
                .with_jit_override(Some(JitMode::Off)),
        )
        .expect("ctx");
        let mut vm = VirtualMachine::new(ctx);
        let ret = vm.run().expect("run");
        let Value::Ref(arr_addr) = ret else {
            panic!("expected bool[] ref, got {ret:?}");
        };
        let expected = [1u8, 0, 1, 0, 1, 0];
        for (index, &want) in expected.iter().enumerate() {
            let got = vm.heap.read_u8(arr_addr + 8 + index as u32).expect("read");
            assert_eq!(got, want, "mismatch at index {index}");
        }
        vm.release_reference(arr_addr).expect("free array");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn test_jit_loop_array_header_hoisting_bool_i32_and_traps() {
        use crate::{RuntimeContext, RuntimeOptions};

        // Function: writes & reads bool[] across a loop using SetArray, GetArrayJumpIfFalse, and GetArray.
        // r0 = len (8), r1 = arr, r2 = idx, r3 = sum, r4 = val/tmp
        let mut program = BinaryProgram::new();
        let mut main_fn = CompiledFunction::new("Main::hoist_bool".to_string(), 0, 0, 5);
        main_fn.reference_registers = vec![1];
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 8),
            Instruction::format_a(OpCode::AllocArray, 11, 1, 0, 1),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            Instruction::format_b(OpCode::LoadBool, 0, 4, 1),
            // pc 4: SetArray r1[r2] = true; pc 5: ForLoopI32 r2 < r0 -> pc 4
            Instruction::format_a(OpCode::SetArray, 0, 1, 2, 4),
            Instruction::format_a(OpCode::ForLoopI32, 0, 2, 0, (-1i16) as u16),
            // Reset r2 = 0, r3 = 0
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 3, 0),
            // pc 8: GetArrayJumpIfFalse r1[r2] -> pc 10 (+2); pc 9: r3 += 1; pc 10: ForLoopI32 r2 < r0 -> pc 8
            Instruction::format_a(OpCode::GetArrayJumpIfFalse, 0, 1, 2, 2),
            Instruction::format_a(OpCode::AddI32Imm, 0, 3, 3, 1),
            Instruction::format_a(OpCode::ForLoopI32, 0, 2, 0, (-2i16) as u16),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(0);
        let ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program)
                .with_jit_override(Some(JitMode::Eager)),
        )
        .expect("ctx");
        let mut vm = VirtualMachine::new(ctx);
        assert_eq!(vm.run().expect("hoisted bool loop"), Value::I32(8));
        vm.verify_clean_memory().expect("clean memory");

        // Null array passed into a hoisted loop that executes 0 iterations must not trap.
        let mut null_zero_program = BinaryProgram::new();
        let mut null_fn = CompiledFunction::new("Main::hoist_null_zero".to_string(), 0, 0, 4);
        null_fn.reference_registers = vec![0];
        null_fn.instructions = vec![
            Instruction::format_a(OpCode::LoadNull, 0, 0, 0, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 1, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            // pc 3: JumpIfGteI32 r1 >= r2 -> pc 6; pc 4: GetArray r3 = r0[r1]; pc 5: Jump -> pc 3
            Instruction::format_a(OpCode::JumpIfGteI32, 0, 1, 2, 3),
            Instruction::format_a(OpCode::GetArray, 0, 3, 0, 1),
            Instruction::format_c(OpCode::Jump, 0, 0, -2),
            Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
        ];
        null_zero_program.functions.push(null_fn);
        null_zero_program.entry_point_id = Some(0);
        let null_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(null_zero_program)
                .with_jit_override(Some(JitMode::Eager)),
        )
        .expect("null ctx");
        let mut null_vm = VirtualMachine::new(null_ctx);
        assert_eq!(null_vm.run().expect("0-iter null loop"), Value::I32(0));

        // OOB access inside a hoisted int32[] loop must still trap IndexOutOfBounds with exact length.
        let mut oob_program = BinaryProgram::new();
        let mut oob_fn = CompiledFunction::new("Main::hoist_oob".to_string(), 0, 0, 4);
        oob_fn.reference_registers = vec![1];
        oob_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 3),
            Instruction::format_a(OpCode::AllocArray, 6, 1, 0, 4),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            // pc 3: GetArray r3 = r1[r2]; pc 4: r2 += 1; pc 5: JumpIfLteI32 r2 <= r0 -> pc 3
            Instruction::format_a(OpCode::GetArray, 0, 3, 1, 2),
            Instruction::format_a(OpCode::AddI32Imm, 0, 2, 2, 1),
            Instruction::format_a(OpCode::JumpIfLteI32, 0, 2, 0, (-2i16) as u16),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        oob_program.functions.push(oob_fn);
        oob_program.entry_point_id = Some(0);
        let oob_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(oob_program)
                .with_jit_override(Some(JitMode::Eager)),
        )
        .expect("oob ctx");
        let mut oob_vm = VirtualMachine::new(oob_ctx);
        let oob_err = oob_vm.run().expect_err("expected OOB trap");
        assert!(
            matches!(
                oob_err,
                crate::exceptions::RuntimeError::IndexOutOfBounds {
                    index: 3,
                    length: 3
                }
            ),
            "expected IndexOutOfBounds(3, 3), got {oob_err:?}"
        );
    }

    #[test]
    fn jit_conv_f_to_i_defaults_to_i64_with_i64_shift_and_mask() {
        use crate::{RuntimeContext, RuntimeOptions};
        // Mirrors EntityBytes::writeFixed32: ConvFToI -> Shr(i64) -> Band(i64) -> CastCheck(i8).
        let mut program = BinaryProgram::new();
        let c_f64 = u32::from(
            program
                .constant_pool
                .add_f64(0x0123_4567_89AB_0000_i64 as f64)
                .expect("add_f64"),
        );
        let c_shift = u32::from(program.constant_pool.add_i64(48).expect("add_i64"));
        let c_mask = u32::from(program.constant_pool.add_i64(255).expect("add_i64"));

        let mut main_fn = CompiledFunction::new("Main::conv_shift_mask".to_string(), 0, 0, 8);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadF64, 0, 0, c_f64),
            Instruction::format_a(OpCode::ConvFToI, 0, 1, 0, 0),
            Instruction::format_b(OpCode::LoadConst, 0, 2, c_shift),
            Instruction::format_a(OpCode::Shr, 0, 3, 1, 2),
            Instruction::format_b(OpCode::LoadConst, 0, 2, c_mask),
            Instruction::format_a(OpCode::Band, 0, 4, 3, 2),
            Instruction::format_a(OpCode::CastCheck, 1, 5, 4, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(0);

        let interp_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program.clone())
                .with_jit_override(Some(JitMode::Off)),
        )
        .expect("interp ctx");
        let mut interp_vm = VirtualMachine::new(interp_ctx);
        let interp_res = interp_vm.run().expect("interp run");

        let jit_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program)
                .with_jit_override(Some(JitMode::Eager)),
        )
        .expect("jit ctx");
        let mut jit_vm = VirtualMachine::new(jit_ctx);
        let jit_res = jit_vm.run().expect("jit run");
        assert_eq!(jit_res, interp_res);
    }

    #[test]
    fn jit_mixed_i32_i64_bitwise_ops_match_interpreter() {
        use crate::{RuntimeContext, RuntimeOptions};
        let mut program = BinaryProgram::new();
        let c_mask = u32::from(program.constant_pool.add_i64(0xFF).expect("add_i64"));
        let c_hi = u32::from(program.constant_pool.add_i64(1_i64 << 40).expect("add_i64"));

        let mut main_fn = CompiledFunction::new("Main::mixed_bitwise".to_string(), 0, 0, 8);
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 0, 0x1234),
            Instruction::format_b(OpCode::LoadConst, 0, 1, c_mask),
            // (i32 & i64) -> i64
            Instruction::format_a(OpCode::Band, 0, 2, 0, 1),
            // (i64 | i32) -> i64
            Instruction::format_b(OpCode::LoadConst, 0, 3, c_hi),
            Instruction::format_a(OpCode::Bor, 0, 4, 3, 2),
            // (i32 ^ i64) -> i64
            Instruction::format_a(OpCode::Bxor, 0, 5, 0, 4),
            Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
        ];
        program.functions.push(main_fn);
        program.entry_point_id = Some(0);

        let interp_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program.clone())
                .with_jit_override(Some(JitMode::Off)),
        )
        .expect("interp ctx");
        let mut interp_vm = VirtualMachine::new(interp_ctx);
        let interp_res = interp_vm.run().expect("interp run");

        let jit_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program)
                .with_jit_override(Some(JitMode::Eager)),
        )
        .expect("jit ctx");
        let mut jit_vm = VirtualMachine::new(jit_ctx);
        let jit_res = jit_vm.run().expect("jit run");
        assert_eq!(jit_res, interp_res);
    }

    #[test]
    fn jit_polymorphic_eq_i32_and_neq_i32_handle_boxed_refs() {
        use crate::{RuntimeContext, RuntimeOptions};
        // Mirrors Collections::are_equal<String>: EqI32/NeqI32 followed by EqRef on the same regs.
        let mut program = BinaryProgram::new();
        let mut helper_fn = CompiledFunction::new("Main::poly_eq".to_string(), 2, 0, 6);
        helper_fn.instructions = vec![
            Instruction::format_a(OpCode::EqI32, 0, 2, 0, 1),
            Instruction::format_c(OpCode::JumpIfFalse, 0, 2, 3),
            Instruction::format_b(OpCode::LoadBool, 0, 2, 1),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
            Instruction::format_a(OpCode::NeqI32, 0, 4, 0, 1),
            Instruction::format_a(OpCode::LoadNull, 0, 3, 0, 0),
            Instruction::format_a(OpCode::EqRef, 0, 2, 0, 3),
            Instruction::format_a(OpCode::DecRef, 0, 3, 0, 0),
            Instruction::format_a(OpCode::LoadNull, 0, 3, 0, 0),
            Instruction::format_a(OpCode::EqRef, 0, 5, 1, 3),
            Instruction::format_a(OpCode::DecRef, 0, 3, 0, 0),
            Instruction::format_c(OpCode::JumpIfTrue, 0, 2, 3),
            Instruction::format_c(OpCode::JumpIfTrue, 0, 5, 2),
            Instruction::format_a(OpCode::ReturnValue, 0, 4, 0, 0),
            Instruction::format_b(OpCode::LoadBool, 0, 2, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];

        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 8);
        main_fn.reference_registers = vec![0, 1];
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 2, 1),
            Instruction::format_a(OpCode::AllocArray, 6, 0, 2, 4),
            Instruction::format_a(OpCode::AllocArray, 6, 1, 2, 4),
            // Same ref -> helper returns true
            Instruction::format_a(OpCode::Mov, 0, 3, 0, 0),
            Instruction::format_a(OpCode::Mov, 0, 4, 0, 0),
            Instruction::format_call(OpCode::CallDirect, 5, 0, 3, 2),
            Instruction::format_c(OpCode::JumpIfFalse, 0, 5, 6),
            // Distinct refs -> helper returns true (NeqI32 == true)
            Instruction::format_a(OpCode::Mov, 0, 3, 0, 0),
            Instruction::format_a(OpCode::Mov, 0, 4, 1, 0),
            Instruction::format_call(OpCode::CallDirect, 6, 0, 3, 2),
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 6, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
            Instruction::format_b(OpCode::LoadBool, 0, 6, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 6, 0, 0),
        ];
        program.functions.push(helper_fn);
        program.functions.push(main_fn);
        program.entry_point_id = Some(1);

        let jit_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program)
                .with_jit_override(Some(JitMode::Eager)),
        )
        .expect("jit ctx");
        let mut jit_vm = VirtualMachine::new(jit_ctx);
        assert_eq!(jit_vm.run().expect("jit poly eq"), Value::Bool(true));
        jit_vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn jit_get_array_followed_by_inc_ref_does_not_force_ref_type() {
        use crate::{RuntimeContext, RuntimeOptions};
        // Mirrors List::get(int32): GET_ARRAY r3 -> INC_REF r3 -> RETURN_VALUE r3 returning int32.
        let mut program = BinaryProgram::new();
        let mut getter_fn = CompiledFunction::new("Main::generic_get".to_string(), 1, 0, 4);
        getter_fn.reference_registers = vec![0];
        getter_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 0),
            Instruction::format_a(OpCode::GetArray, 0, 2, 0, 1),
            Instruction::format_a(OpCode::IncRef, 0, 2, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        ];

        let mut main_fn = CompiledFunction::new("Main::main".to_string(), 0, 0, 4);
        main_fn.reference_registers = vec![0];
        main_fn.instructions = vec![
            Instruction::format_b(OpCode::LoadI32, 0, 1, 1),
            Instruction::format_a(OpCode::AllocArray, 6, 0, 1, 4),
            Instruction::format_b(OpCode::LoadI32, 0, 2, 0),
            Instruction::format_b(OpCode::LoadI32, 0, 3, 42),
            Instruction::format_a(OpCode::SetArray, 0, 0, 2, 3),
            Instruction::format_call(OpCode::CallDirect, 3, 0, 0, 1),
            Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
            Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
        ];
        program.functions.push(getter_fn);
        program.functions.push(main_fn);
        program.entry_point_id = Some(1);

        let jit_ctx = RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(program)
                .with_jit_override(Some(JitMode::Eager)),
        )
        .expect("jit ctx");
        let mut jit_vm = VirtualMachine::new(jit_ctx);
        assert_eq!(jit_vm.run().expect("jit generic get"), Value::I32(42));
        // `getter_fn` must NOT have inferred `RegType::Ref` from `INC_REF r2`.
        assert_eq!(
            jit_vm.jit_call_cache[0].return_type,
            Some(RegType::Boxed),
            "generic GET_ARRAY + INC_REF + RETURN_VALUE must infer Boxed return type"
        );
        jit_vm.verify_clean_memory().expect("clean memory");
    }
}
