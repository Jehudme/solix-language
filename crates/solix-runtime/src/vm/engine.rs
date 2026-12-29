//! Core virtual machine execution engine and lifecycle coordinator.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::context::RuntimeContext;
use crate::exceptions::RuntimeError;
use crate::frame::CallFrame;
use crate::memory::{BlockTag, VirtualHeap};
use crate::native::NativeRegistry;
use crate::value::Value;
use crate::vm::thread::{
    ActiveThreadScopeGuard, DEFAULT_SAFEPOINT_POLL_INTERVAL, ThreadManager, VmShutdownStage,
    VmThreadHandle,
};
use solix_common::bytecode::Instruction;
use solix_common::types::{PrimitiveKind, Type};
use std::collections::HashSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Telemetry metrics recorded across virtual machine execution.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VmTelemetry {
    /// Pure VM bytecode execution elapsed time in nanoseconds (excluding setup/teardown).
    pub pure_execution_time_ns: u64,
    /// Total count of bytecode instructions dispatched across all frames.
    pub instructions_dispatched: u64,
    /// Peak activation call stack depth reached during execution.
    pub peak_call_stack_depth: usize,
    /// Total count of native host or builtin function calls dispatched.
    pub native_calls_count: u64,
    /// Total count of dynamically quickened instructions.
    pub quickened_instructions_count: u64,
    /// Total count of functions compiled to native code by Cranelift JIT.
    pub jit_compiled_functions: u64,
    /// Cumulative time spent compiling functions in Cranelift JIT (nanoseconds).
    pub jit_compile_time_ns: u64,
    /// Total count of functions that transitioned to `Unsupported` in Cranelift JIT.
    pub jit_unsupported_functions: u64,
    /// Total count of slow-path VM calls dispatched from JIT-compiled code.
    #[serde(default)]
    pub jit_slow_calls: u64,
    /// Total count of slow-path heap allocations dispatched from JIT-compiled code.
    #[serde(default)]
    pub jit_slow_allocs: u64,
    /// Total cycle collector sweeps executed.
    #[serde(default)]
    pub cycle_collector_runs: u64,
    /// Total suspected cyclic root candidates queued.
    #[serde(default)]
    pub cycle_collector_candidates: u64,
    /// Total cyclic heap blocks collected and freed.
    #[serde(default)]
    pub cycles_collected: u64,
    /// Cumulative microseconds spent in cycle collection.
    #[serde(default)]
    pub cycle_collector_time_us: u64,
    /// Total Stop-The-World pauses completed by the cycle collector.
    #[serde(default)]
    pub stw_pauses: u64,
    /// Total worker threads spawned by the VM (excluding main thread).
    #[serde(default)]
    pub threads_spawned: u64,
    /// Peak concurrent active threads observed.
    #[serde(default)]
    pub peak_active_threads: usize,
    /// Live `String` blocks on the heap at snapshot time.
    #[serde(default)]
    pub live_strings: usize,
    /// Live array blocks (`ArrayRef` / `ArrayPrimitive`) on the heap at snapshot time.
    #[serde(default)]
    pub live_arrays: usize,
    /// Live object blocks (`Object` / `ObjectPod`) on the heap at snapshot time.
    #[serde(default)]
    pub live_objects: usize,
    /// Live `Closure` blocks on the heap at snapshot time.
    #[serde(default)]
    pub live_closures: usize,
}

/// Compact 32-byte cached instruction slice and frame metadata header (`shl $5` indexing).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct FunctionCodeSpan {
    pub inst_ptr: *const Instruction,
    pub inst_len: usize,
    pub static_base_offset: u32,
    pub trivial_leaf_imm: i16,
    pub trivial_leaf_kind: u8,
    pub trivial_leaf_param: u8,
    pub binary_id: u16,
    pub num_registers: u16,
    pub has_references: bool,
    pub is_native: bool,
}

#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<FunctionCodeSpan>() == 32);

// SAFETY: `FunctionCodeSpan` points solely into `VirtualMachine.context.all_functions` instruction
// buffers; `RuntimeContext` functions are never reallocated once a `VirtualMachine` is built, and
// mutable patching takes `&mut VirtualMachine`.
unsafe impl Send for FunctionCodeSpan {}
// SAFETY: Shared references only read immutable instruction words when `&VirtualMachine` is shared.
unsafe impl Sync for FunctionCodeSpan {}

/// Register-based virtual machine execution coordinator.
#[derive(Debug)]
pub struct VirtualMachine {
    /// Active runtime context providing compiled code, constants, and layouts.
    pub context: Arc<RuntimeContext>,
    /// Cached 16-byte instruction slice descriptors indexed by global function id.
    pub(crate) func_code: Arc<Vec<FunctionCodeSpan>>,
    /// Byte-addressed virtual memory partition holding static variables and dynamic heap.
    pub heap: VirtualHeap,
    /// Host native callback and builtin function registry.
    pub native_registry: Arc<NativeRegistry>,
    /// Active destructor addresses tracked to guard against recursive destruction cascades.
    pub active_destructors: HashSet<u32>,
    /// Reusable scratch queue for iterative ARC child reference cascading without host recursion.
    pub(crate) release_worklist: Vec<u32>,
    /// Static variable slot storage preserving strongly-typed `Value` instances.
    pub static_slots: Vec<Value>,
    /// Pre-allocated cached constant pool values across all loaded binaries.
    pub const_pool_cache: Arc<Vec<Vec<Value>>>,
    /// Tracked payload addresses of interned immutable string constants.
    pub interned_string_addrs: Vec<u32>,
    /// Shared interned string addresses allocated by worker threads for clean teardown.
    pub(crate) shared_interned_string_addrs: Arc<Mutex<Vec<u32>>>,
    /// Contiguous register window buffer backing in-flight call frames.
    pub register_stack: Vec<Value>,
    /// Activation call frame stack tracking nested function calls.
    pub call_frames: Vec<CallFrame>,
    /// Termination flag set when an `Exit` opcode is dispatched or program halts.
    pub halted: bool,
    /// Whether module-level `@init` static initializers have completed execution.
    pub statics_initialized: bool,
    /// Whether the virtual machine has executed shutdown cleanup.
    pub is_shut_down: bool,
    /// Process exit status code, if explicitly terminated via `exit(code)`.
    pub exit_code: Option<i32>,
    /// Return value produced by the top-level entry point function.
    pub last_return_value: Value,
    /// Captured call stack trace from the most recent unhandled exception unwind.
    pub last_exception_trace: Option<String>,
    /// Execution mode: true for bounds-checked safe mode, false for unchecked fast mode.
    pub safe_mode: bool,
    /// When true, increments instruction dispatch telemetry and tracks peak stack depth.
    pub track_metrics: bool,
    /// Output buffer of lines printed via standard print/println builtins.
    pub stdout: Vec<String>,
    /// Pure VM bytecode execution elapsed time in nanoseconds.
    pub pure_execution_time_ns: u64,
    /// Total count of bytecode instructions dispatched across all frames.
    pub instructions_dispatched: u64,
    /// Peak activation call stack depth reached during execution.
    pub peak_call_stack_depth: usize,
    /// Total count of native host or builtin function calls dispatched.
    pub native_calls_count: u64,
    /// Total count of dynamically quickened instructions.
    pub quickened_instructions_count: u64,
    /// Optional thread-safe output sink for capturing guest standard output.
    pub output_sink: Option<crate::options::OutputSink>,
    /// Whether the Bacon & Rajan (2001) ARC cycle collector is enabled.
    pub cycle_collector_enabled: bool,
    /// Candidate buffer size threshold triggering cycle collection.
    pub cycle_threshold: usize,
    /// Bounded execution budget in microseconds before deferring cycle roots.
    pub cycle_budget_us: Option<u64>,
    /// Preallocated candidate purple root buffer.
    pub purple_buffer: Vec<u32>,
    /// Deduplication set preventing hot `IncRef`/`DecRef` objects from flooding `purple_buffer`.
    pub(crate) purple_seen: std::collections::HashSet<u32>,
    /// Reusable scratch buffers for Bacon & Rajan cycle collection.
    cycle_scratch: crate::memory::cycle_collector::CycleCollectorScratch,
    /// Exponential backoff deadline after an STW pause timeout.
    stw_backoff_until: Option<std::time::Instant>,
    /// High-water mark preventing immediate re-triggering when deferred roots exceed `cycle_threshold`.
    deferred_cycle_watermark: usize,
    /// Current exponential backoff duration in milliseconds after STW timeout.
    stw_backoff_ms: u64,
    /// Total cycle collections executed.
    pub arc_cycle_collector_runs: u64,
    /// Total candidate roots suspected.
    pub arc_cycle_collector_candidates: u64,
    /// Total cyclic garbage blocks collected and freed.
    pub arc_cycles_collected: u64,
    /// Cumulative microseconds spent in cycle collection.
    pub arc_cycle_collector_time_micros: u64,
    /// Count of elided ARC operations from optimizer.
    pub arc_elided_ops_count: u64,
    /// Slow-path VM calls dispatched from JIT code.
    pub jit_slow_calls: u64,
    /// Slow-path heap allocations dispatched from JIT code.
    pub jit_slow_allocs: u64,
    /// Monomorphic call site inline caches mapping (function_id, pc) to expected vtable and target.
    pub monomorphic_call_caches: Vec<Vec<Option<MonomorphicCallSite>>>,
    /// Optional global Cranelift JIT override (`None` respects per-function compiled `JitMode`).
    pub jit_mode: Option<crate::options::JitMode>,
    pub jit_strict: bool,
    /// Effective host entry execution mode (`Fiber` default or `Os`).
    pub entry_thread_mode: crate::options::ThreadMode,
    /// Effective guest `new Thread()` execution mode (`Os` default unless binary/options select `Fiber`).
    pub guest_thread_mode: crate::options::ThreadMode,
    /// Preserved guest exception value when unwinding out of an interpreted callee into a JIT frame.
    pub(crate) pending_jit_exception: Option<Value>,
    /// When true, unwinding across a nested `run_loop(target_depth)` preserves the guest exception
    /// object in `pending_jit_exception` so callers like `__solix_reflect_invoke_static` can rethrow it.
    pub(crate) capture_pending_exception: bool,
    /// Preserved runtime error from an internal C-ABI builtin callback.
    pub(crate) pending_native_error: Option<RuntimeError>,
    /// Shared VM thread registry and cancellation coordinator.
    pub thread_manager: Arc<ThreadManager>,
    /// Per-VM cache mapping `(binary_id, const_idx)` to resolved `NativeCallback` for `CallExtern`.
    pub(crate) extern_call_cache:
        std::collections::HashMap<(usize, usize), crate::native::NativeCallback>,
    /// Control block for the VM thread currently executing on this `VirtualMachine` instance.
    pub thread_handle: Arc<VmThreadHandle>,
    /// Hot local safepoint polling countdown (polls atomics only when reaching 0).
    pub(crate) safepoint_countdown: u32,
    /// Remaining Stage 1 -> Stage 2 safepoint tick budget after `ThreadInterruptedException` is thrown.
    pub(crate) abort_budget_remaining: u64,
    pub(crate) destructor_abort_polls: u32,
    /// Sticky flag indicating Stage 2 uncatchable abort (`ThreadAbortError`) is unwinding this thread.
    pub(crate) pending_abort: bool,
    /// Countdown gas meter for unified opcode budget & rate limiting (`i64::MAX` when disabled).
    pub(crate) gas_remaining: i64,
    /// Optional unified opcode budget & rate-limiting state (`None` = zero overhead).
    pub(crate) metering: Option<MeteringState>,
    /// Shared host-side controller coordination state for this execution tree.
    pub(crate) control: Arc<crate::vm::control::RuntimeControlState>,
    /// Serialized suspend/resume state payloads for blocking native calls,
    /// keyed by `(thread_id, call_depth)`. Persisted inside VM snapshots.
    pub(crate) native_payloads: std::collections::BTreeMap<(u64, u32), Vec<u8>>,
    /// Lazily initialized Cranelift JIT engine (only present on supported native JIT targets).
    #[cfg(all(
        feature = "jit",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(target_family = "wasm")
    ))]
    pub(crate) jit_engine: Arc<Mutex<Option<Box<crate::vm::jit::JitEngine>>>>,
    /// Per-VM lock-free `Copy` cache for fast JIT call dispatch without locking `jit_engine`.
    #[cfg(all(
        feature = "jit",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(target_family = "wasm")
    ))]
    pub(crate) jit_call_cache: Vec<crate::vm::jit::JitCallCacheEntry>,
    /// Lock-free shared JIT dispatch & compilation state table across all VM worker threads.
    #[cfg(all(
        feature = "jit",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(target_family = "wasm")
    ))]
    pub(crate) jit_shared: Arc<crate::vm::jit::JitSharedTable>,
}

/// Execution budget and speed/rate-limiter state shared cleanly between interpreter and JIT.
#[derive(Debug)]
pub(crate) struct MeteringState {
    /// Configured total instruction budget (if any).
    pub instruction_budget: Option<u64>,
    /// Remaining shared instruction budget across all threads/fibers (if any).
    pub budget_remaining: Option<Arc<std::sync::atomic::AtomicU64>>,
    /// Total instructions executed by this VM thread/fiber (flushed on refill).
    pub executed_instructions: u64,
    /// Configured ops-per-second pacing limit (if any).
    pub rate_limit_ops_per_sec: Option<u64>,
    /// Start of the current pacing window.
    pub window_start: std::time::Instant,
    /// Operations executed within the current pacing window.
    pub window_ops: u64,
    /// Target slice size (ops executed between refill/pacing calls).
    pub slice_size: u64,
    /// Amount of budget currently reserved from `budget_remaining` for the active slice.
    pub reserved_budget: u64,
    /// Value of `gas_remaining` at the start of the current slice.
    pub current_slice_ops: u64,
    /// Last observed `rate_limit_generation` from `RuntimeControlState`.
    pub observed_rate_gen: u64,
    /// Last observed `budget_generation` from `RuntimeControlState`.
    pub observed_budget_gen: u64,
}

impl MeteringState {
    /// Computes the smooth refill slice size for the given budget/rate configuration.
    #[must_use]
    pub(crate) fn compute_slice_size(rate_limit_ops_per_sec: Option<u64>) -> u64 {
        match rate_limit_ops_per_sec {
            Some(rate) if rate > 0 => (rate / 200).clamp(100, 50_000),
            _ => 16_384,
        }
    }

    /// Initializes `(initial_gas, Option<MeteringState>)` from a [`RuntimeControlState`].
    #[must_use]
    pub(crate) fn from_control(
        control: &crate::vm::control::RuntimeControlState,
    ) -> (i64, Option<Self>) {
        if !control.is_enabled() {
            return (i64::MAX, None);
        }
        let rate_limit_ops_per_sec = control.rate_limit_ops_per_sec();
        let observed_rate_gen = control.rate_limit_generation();
        let slice_size = Self::compute_slice_size(rate_limit_ops_per_sec);
        let budget_opt = if control.budget_enabled() {
            Some(control.budget_limit())
        } else {
            None
        };
        let budget_arc = control.budget_remaining_arc();
        let (budget_remaining, reserved_budget, current_slice_ops, initial_gas) =
            if control.budget_enabled() {
                let mut initial_take = 0u64;
                let _ = budget_arc.try_update(
                    std::sync::atomic::Ordering::AcqRel,
                    std::sync::atomic::Ordering::Acquire,
                    |cur| {
                        let take = cur.min(slice_size);
                        initial_take = take;
                        Some(cur - take)
                    },
                );
                (
                    Some(budget_arc),
                    initial_take,
                    initial_take,
                    i64::try_from(initial_take).unwrap_or(i64::MAX),
                )
            } else {
                (
                    Some(budget_arc),
                    0,
                    slice_size,
                    i64::try_from(slice_size).unwrap_or(i64::MAX),
                )
            };
        (
            initial_gas,
            Some(Self {
                instruction_budget: budget_opt,
                budget_remaining,
                executed_instructions: 0,
                rate_limit_ops_per_sec,
                window_start: std::time::Instant::now(),
                window_ops: 0,
                slice_size,
                reserved_budget,
                current_slice_ops,
                observed_rate_gen,
                observed_budget_gen: control.budget_generation(),
            }),
        )
    }

    /// Forks a per-worker metering state sharing the parent's atomic budget pool.
    #[must_use]
    pub(crate) fn fork_for_worker(&self) -> Self {
        Self {
            instruction_budget: self.instruction_budget,
            budget_remaining: self.budget_remaining.as_ref().map(Arc::clone),
            executed_instructions: 0,
            rate_limit_ops_per_sec: self.rate_limit_ops_per_sec,
            window_start: std::time::Instant::now(),
            window_ops: 0,
            slice_size: self.slice_size,
            reserved_budget: 0,
            current_slice_ops: 0,
            observed_rate_gen: self.observed_rate_gen,
            observed_budget_gen: self.observed_budget_gen,
        }
    }
}

impl VirtualMachine {
    /// Returns `true` when either an instruction budget or rate limit is active.
    #[inline(always)]
    #[must_use]
    pub(crate) fn is_metering_enabled(&self) -> bool {
        self.metering.is_some()
    }

    /// Returns the total number of executed instructions tracked by metering (or `instructions_dispatched` when metering is disabled).
    #[must_use]
    pub fn executed_instructions(&self) -> u64 {
        if let Some(ref metering) = self.metering {
            let pending =
                (i128::from(metering.current_slice_ops) - i128::from(self.gas_remaining)).max(0);
            let pending_u64 = u64::try_from(pending).unwrap_or(u64::MAX);
            metering.executed_instructions.saturating_add(pending_u64)
        } else {
            self.instructions_dispatched
        }
    }

    /// Returns the remaining shared instruction budget, if an instruction budget is configured.
    #[must_use]
    pub fn remaining_instruction_budget(&self) -> Option<u64> {
        if !self.control.budget_enabled() {
            return None;
        }
        let metering = self.metering.as_ref()?;
        let shared_rem = metering.budget_remaining.as_ref()?;
        let base_rem = shared_rem.load(std::sync::atomic::Ordering::Acquire);
        if metering.observed_budget_gen != self.control.budget_generation() {
            return Some(base_rem);
        }
        let unconsumed = u64::try_from(self.gas_remaining.max(0)).unwrap_or(0);
        Some(base_rem.saturating_add(unconsumed.min(metering.reserved_budget)))
    }

    /// Returns a cloneable [`RuntimeController`](crate::vm::control::RuntimeController)
    /// governing this execution tree (entry point plus all spawned threads/fibers).
    #[must_use]
    pub fn controller(&self) -> crate::vm::control::RuntimeController {
        crate::vm::control::RuntimeController::new(Arc::clone(&self.control))
    }

    /// Cold refill / pacing / pause / stop / budget-exhaustion handler shared by both interpreter and JIT.
    #[cold]
    #[inline(never)]
    pub(crate) fn refill_or_trap_budget(&mut self) -> Result<(), crate::vm::fast::VmTrap> {
        use std::sync::atomic::Ordering;

        let Some(mut metering) = self.metering.take() else {
            self.gas_remaining = i64::MAX;
            return Ok(());
        };

        let current_gas = self.gas_remaining;
        let consumed_i128 =
            (i128::from(metering.current_slice_ops) - i128::from(current_gas)).max(0);
        let consumed = u64::try_from(consumed_i128).unwrap_or(u64::MAX);

        if consumed > 0 {
            metering.executed_instructions =
                metering.executed_instructions.saturating_add(consumed);
            metering.window_ops = metering.window_ops.saturating_add(consumed);
            self.control.record_executed(consumed);
            self.control
                .record_heap_used(self.heap.telemetry().current_allocated_bytes as u64);
        }

        // Check host-side stop first so stopping while paused unwinds cleanly.
        if self.control.stop_requested() {
            metering.current_slice_ops = 0;
            self.gas_remaining = 0;
            self.pending_abort = true;
            self.metering = Some(metering);
            return Err(crate::vm::fast::VmTrap::from_error(
                RuntimeError::ThreadAborted {
                    thread_id: self.thread_handle.thread_id,
                    reason: "Execution stopped by RuntimeController".to_string(),
                },
            ));
        }

        // Check host-side pause.
        if self.control.pause_requested() {
            if crate::vm::fiber::is_in_fiber() {
                self.metering = Some(metering);
                let _ = crate::vm::fiber::suspend_current(
                    crate::vm::fiber::FiberYieldReason::HostPaused,
                );
                let Some(restored) = self.metering.take() else {
                    self.gas_remaining = i64::MAX;
                    return Ok(());
                };
                metering = restored;
            } else {
                // Re-attach metering state so a host snapshot captured while paused sees it.
                self.metering = Some(metering);
                let handle = Arc::clone(&self.thread_handle);
                let control = Arc::clone(&self.control);
                control.wait_if_host_paused_with_vm(&handle, self);
                let Some(restored) = self.metering.take() else {
                    self.gas_remaining = i64::MAX;
                    return Ok(());
                };
                metering = restored;
            }
            if self.control.stop_requested() {
                metering.current_slice_ops = 0;
                self.gas_remaining = 0;
                self.pending_abort = true;
                self.metering = Some(metering);
                return Err(crate::vm::fast::VmTrap::from_error(
                    RuntimeError::ThreadAborted {
                        thread_id: self.thread_handle.thread_id,
                        reason: "Execution stopped by RuntimeController".to_string(),
                    },
                ));
            }
        }

        // Reload live rate-limit configuration; reset pacing window immediately on change.
        let cur_rate_gen = self.control.rate_limit_generation();
        if cur_rate_gen != metering.observed_rate_gen {
            metering.observed_rate_gen = cur_rate_gen;
            metering.rate_limit_ops_per_sec = self.control.rate_limit_ops_per_sec();
            metering.slice_size =
                MeteringState::compute_slice_size(metering.rate_limit_ops_per_sec);
            metering.window_start = std::time::Instant::now();
            metering.window_ops = 0;
        }

        // Reconcile any overshoot/unused budget against the shared atomic pool using
        // a seqlock read loop so we never mix fields from two different `set_instruction_budget` calls.
        let (cur_budget_gen, budget_enabled, budget_limit) = loop {
            let gen_before = self.control.budget_generation();
            if (gen_before & 1) == 1 {
                std::hint::spin_loop();
                continue;
            }
            let enabled_sample = self.control.budget_enabled();
            let limit_sample = self.control.budget_limit();
            let gen_after = self.control.budget_generation();
            if gen_before == gen_after {
                break (gen_before, enabled_sample, limit_sample);
            }
        };
        metering.instruction_budget = if budget_enabled {
            Some(budget_limit)
        } else {
            None
        };
        let shared_rem = self.control.budget_remaining_arc();
        if cur_budget_gen != metering.observed_budget_gen {
            // Host replaced the live budget pool mid-slice: discard stale reservation/overshoot
            // so we neither inflate the new budget nor falsely trap.
            metering.observed_budget_gen = cur_budget_gen;
            metering.reserved_budget = 0;
        } else if budget_enabled {
            if consumed > metering.reserved_budget {
                let overshoot = consumed - metering.reserved_budget;
                let mut exceeded = false;
                let _ = shared_rem.try_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
                    if cur < overshoot {
                        exceeded = true;
                        Some(0)
                    } else {
                        Some(cur - overshoot)
                    }
                });
                metering.reserved_budget = 0;
                if exceeded {
                    metering.current_slice_ops = 0;
                    self.gas_remaining = 0;
                    self.pending_abort = true;
                    let executed = metering.executed_instructions;
                    self.metering = Some(metering);
                    return Err(crate::vm::fast::VmTrap::from_error(
                        RuntimeError::InstructionBudgetExceeded {
                            budget: budget_limit,
                            executed,
                        },
                    ));
                }
            } else {
                let unused = metering.reserved_budget - consumed;
                if unused > 0 {
                    shared_rem.fetch_add(unused, Ordering::Release);
                }
                metering.reserved_budget = 0;
            }
        } else if metering.reserved_budget > 0 {
            metering.reserved_budget = 0;
        }

        // Apply live rate-limit pacing when configured (wakeable on rate change/pause/stop).
        if let Some(rate) = metering.rate_limit_ops_per_sec
            && rate > 0
            && metering.window_ops > 0
        {
            let expected_ns =
                (u128::from(metering.window_ops) * 1_000_000_000u128) / u128::from(rate);
            let expected =
                std::time::Duration::from_nanos(u64::try_from(expected_ns).unwrap_or(u64::MAX));
            let elapsed = metering.window_start.elapsed();
            if expected > elapsed {
                let sleep_dur = expected - elapsed;
                if crate::vm::fiber::is_in_fiber() {
                    let deadline = std::time::Instant::now() + sleep_dur;
                    while std::time::Instant::now() < deadline {
                        if self.control.stop_requested()
                            || self.control.pause_requested()
                            || self.control.rate_limit_generation() != metering.observed_rate_gen
                        {
                            break;
                        }
                        let step_deadline = deadline
                            .min(std::time::Instant::now() + std::time::Duration::from_millis(10));
                        let _ = crate::vm::fiber::suspend_current(
                            crate::vm::fiber::FiberYieldReason::Sleep {
                                deadline: step_deadline,
                            },
                        );
                    }
                } else {
                    self.control
                        .sleep_interruptible(sleep_dur, metering.observed_rate_gen);
                }
            } else if elapsed >= std::time::Duration::from_secs(1) {
                metering.window_start = std::time::Instant::now();
                metering.window_ops = 0;
            }
        }

        // Reserve the next execution slice.
        if self.control.budget_enabled() {
            let want = metering.slice_size;
            let mut granted = 0u64;
            let _ = shared_rem.try_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
                let take = cur.min(want);
                granted = take;
                Some(cur - take)
            });
            if granted == 0 {
                metering.reserved_budget = 0;
                metering.current_slice_ops = 0;
                self.gas_remaining = 0;
                self.pending_abort = true;
                let executed = metering.executed_instructions;
                let limit_now = self.control.budget_limit();
                self.metering = Some(metering);
                return Err(crate::vm::fast::VmTrap::from_error(
                    RuntimeError::InstructionBudgetExceeded {
                        budget: limit_now,
                        executed,
                    },
                ));
            }
            metering.reserved_budget = granted;
            metering.current_slice_ops = granted;
            self.gas_remaining = i64::try_from(granted).unwrap_or(i64::MAX);
        } else {
            metering.current_slice_ops = metering.slice_size;
            self.gas_remaining = i64::try_from(metering.slice_size).unwrap_or(i64::MAX);
        }

        self.metering = Some(metering);
        Ok(())
    }
}

/// Inline cache record for a quickened monomorphic call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonomorphicCallSite {
    pub expected_vtable_id: u32,
    pub original_slot: u16,
    pub target_func_id: u32,
}

impl MonomorphicCallSite {
    /// Sentinel vtable ID indicating a polymorphic or megamorphic call site that should not quicken.
    pub const POLYMORPHIC_VTABLE_ID: u32 = u32::MAX;
}

impl VirtualMachine {
    /// Returns the effective [`JitMode`](crate::options::JitMode) for `func_id`,
    /// applying any global `--jit` runtime override over the function's compiled mode.
    #[inline]
    #[must_use]
    pub fn effective_jit_mode(&self, func_id: u32) -> crate::options::JitMode {
        if let Some(override_mode) = self.jit_mode {
            return override_mode;
        }
        self.context
            .function_meta
            .get(func_id as usize)
            .map_or(crate::options::JitMode::Tiered, |meta| meta.jit_mode)
    }

    /// Constructs a new `VirtualMachine` instance from the given runtime context.
    ///
    /// # Errors
    /// Returns `RuntimeError::OutOfMemory` if the requested address space exceeds the JIT
    /// reference encoding limit, heap allocation for string constants fails, or
    /// `RuntimeError::HeapMemoryCorruption` if writing string data or block headers fails.
    pub fn try_new(context: RuntimeContext) -> Result<Self, RuntimeError> {
        let resolved_rate_limit = context.resolve_rate_limit().filter(|&rate| rate > 0);
        let enabled = context.options.controllable
            || context.options.instruction_budget.is_some()
            || resolved_rate_limit.is_some();
        let control = Arc::new(crate::vm::control::RuntimeControlState::new(
            enabled,
            context.options.instruction_budget,
            resolved_rate_limit,
        ));
        Self::try_new_with_control(Arc::new(context), control)
    }

    pub(crate) fn try_new_with_control(
        context: Arc<RuntimeContext>,
        control: Arc<crate::vm::control::RuntimeControlState>,
    ) -> Result<Self, RuntimeError> {
        let total_static = context.total_static_space;
        let heap_size = context.resolve_heap_size();
        let static_size = (total_static as usize).saturating_mul(8);
        let aligned_heap_size = heap_size
            .checked_add(7)
            .map(|size| size & !7)
            .unwrap_or(usize::MAX);
        let requested_size = static_size.saturating_add(aligned_heap_size);
        if requested_size > crate::vm::jit::MAX_JIT_ADDRESS_SPACE {
            return Err(RuntimeError::OutOfMemory {
                requested: requested_size,
                available: crate::vm::jit::MAX_JIT_ADDRESS_SPACE,
            });
        }
        let cycle_collector_enabled = context.options.cycle_collector;
        let cycle_threshold = context.options.cycle_threshold;
        let cycle_budget_us = context.options.cycle_budget_us;
        let mut heap = VirtualHeap::new(total_static, heap_size);
        heap.set_safe_mode(context.options.safe_mode);
        let static_slots = vec![Value::Null; total_static as usize];

        let native_registry = context.native_registry.clone();

        // Collect constant-pool indices actually loaded as runtime values via `LoadConst` so
        // symbol-only strings (e.g. `CallExtern` / native function names) and unused library
        // literals stay strictly in host memory and consume 0 bytes of guest heap.
        let mut needed_const_strings: Vec<Vec<bool>> = context
            .loaded_binaries
            .iter()
            .map(|binary| vec![false; binary.constant_pool.values.len()])
            .collect();
        for (compiled_fn, meta) in context
            .all_functions
            .iter()
            .zip(context.function_meta.iter())
        {
            if let Some(flags) = needed_const_strings.get_mut(meta.binary_id) {
                for (inst_idx, inst) in compiled_fn.instructions.iter().enumerate() {
                    if inst.opcode(inst_idx) == Ok(solix_common::bytecode::OpCode::LoadConst) {
                        let pool_idx = inst.imm32() as usize;
                        if let Some(flag) = flags.get_mut(pool_idx) {
                            *flag = true;
                        }
                    }
                }
            }
        }

        let mut interned_string_addrs = Vec::new();
        let mut const_pool_cache: Vec<Vec<Value>> =
            Vec::with_capacity(context.loaded_binaries.len());
        for (bin_idx, loaded_binary) in context.loaded_binaries.iter().enumerate() {
            let mut cached_values = Vec::with_capacity(loaded_binary.constant_pool.values.len());
            let bin_needed = needed_const_strings.get(bin_idx).map(Vec::as_slice);
            for (const_idx, pool_val) in loaded_binary.constant_pool.values.iter().enumerate() {
                match pool_val {
                    solix_common::bytecode::ConstantPoolValue::Int64(int_val) => {
                        cached_values.push(Value::I64(*int_val));
                    }
                    solix_common::bytecode::ConstantPoolValue::Float64(bits) => {
                        cached_values.push(Value::F64(f64::from_bits(*bits)));
                    }
                    solix_common::bytecode::ConstantPoolValue::String(string_literal) => {
                        let is_loaded = bin_needed
                            .and_then(|flags| flags.get(const_idx))
                            .copied()
                            .unwrap_or(false);
                        if !is_loaded {
                            cached_values.push(Value::Null);
                            continue;
                        }
                        let bytes = string_literal.as_bytes();
                        let addr = heap.allocate(bytes.len(), BlockTag::String)?;
                        heap.write_bytes(addr, bytes)?;
                        let mut header = heap.read_header(addr)?;
                        header.ref_count = crate::memory::layout::MAX_REF_COUNT;
                        heap.write_header(addr, header)?;
                        interned_string_addrs.push(addr);
                        cached_values.push(Value::Ref(addr));
                    }
                }
            }
            const_pool_cache.push(cached_values);
        }

        let func_code: Vec<FunctionCodeSpan> = context
            .all_functions
            .iter()
            .zip(context.function_meta.iter())
            .map(|(compiled_fn, meta)| FunctionCodeSpan {
                inst_ptr: compiled_fn.instructions.as_ptr(),
                inst_len: meta.logical_inst_len,
                static_base_offset: meta.static_base_offset,
                trivial_leaf_imm: meta.trivial_leaf_imm,
                trivial_leaf_kind: meta.trivial_leaf_kind,
                trivial_leaf_param: meta.trivial_leaf_param,
                binary_id: meta.binary_id as u16,
                num_registers: meta.num_registers,
                has_references: meta.has_references,
                is_native: meta.native_fn.is_some(),
            })
            .collect();

        let safe_mode = context.options.safe_mode;
        let track_metrics = context.options.track_metrics;
        let output_sink = context.options.output_sink.clone();
        let jit_mode = context.options.jit_mode;
        let jit_strict = context.options.jit_strict_override.unwrap_or_else(|| {
            context.options.jit_strict
                || std::env::var("SOLIX_JIT_STRICT")
                    .is_ok_and(|val| val == "1" || val.eq_ignore_ascii_case("true"))
        });
        let max_threads = context
            .options
            .max_threads
            .unwrap_or(if context.options.sandboxed {
                64
            } else {
                usize::MAX
            });
        let thread_stop_timeout_ms = context.options.thread_stop_timeout_ms;
        let thread_stop_budget = context.options.thread_stop_budget;
        let thread_manager = Arc::new(ThreadManager::new(
            total_static as usize,
            thread_stop_timeout_ms,
            thread_stop_budget,
            max_threads,
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
        ));
        let main_thread_handle =
            thread_manager
                .main_thread_handle()
                .ok_or_else(|| RuntimeError::ThreadStateError {
                    reason: "Failed to initialize main VM thread handle".to_string(),
                })?;

        #[cfg(all(
            feature = "jit",
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(target_family = "wasm")
        ))]
        let jit_shared = Arc::new(crate::vm::jit::JitSharedTable::new(
            context.all_functions.len(),
        ));

        let entry_thread_mode = context.options.entry_thread_mode;
        let guest_thread_mode = context.resolve_guest_thread_mode();
        let (init_gas, init_metering) = MeteringState::from_control(&control);
        control.register_handle(&main_thread_handle);
        Ok(Self {
            context,
            func_code: Arc::new(func_code),
            heap,
            native_registry: Arc::new(native_registry),
            extern_call_cache: std::collections::HashMap::new(),
            active_destructors: HashSet::new(),
            release_worklist: Vec::with_capacity(64),
            static_slots,
            const_pool_cache: Arc::new(const_pool_cache),
            interned_string_addrs,
            shared_interned_string_addrs: Arc::new(Mutex::new(Vec::new())),
            register_stack: vec![Value::Null; 1024],
            call_frames: Vec::with_capacity(512),
            halted: false,
            statics_initialized: false,
            is_shut_down: false,
            exit_code: None,
            last_return_value: Value::Null,
            last_exception_trace: None,
            safe_mode,
            track_metrics,
            stdout: Vec::new(),
            pure_execution_time_ns: 0,
            instructions_dispatched: 0,
            peak_call_stack_depth: 0,
            native_calls_count: 0,
            quickened_instructions_count: 0,
            output_sink,
            cycle_collector_enabled,
            cycle_threshold,
            cycle_budget_us,
            purple_buffer: Vec::new(),
            purple_seen: std::collections::HashSet::new(),
            cycle_scratch: crate::memory::cycle_collector::CycleCollectorScratch::default(),
            stw_backoff_until: None,
            deferred_cycle_watermark: 0,
            stw_backoff_ms: 0,
            arc_cycle_collector_runs: 0,
            arc_cycle_collector_candidates: 0,
            arc_cycles_collected: 0,
            arc_cycle_collector_time_micros: 0,
            arc_elided_ops_count: 0,
            jit_slow_calls: 0,
            jit_slow_allocs: 0,
            monomorphic_call_caches: Vec::new(),
            jit_mode,
            jit_strict,
            entry_thread_mode,
            guest_thread_mode,
            pending_jit_exception: None,
            capture_pending_exception: false,
            pending_native_error: None,
            thread_manager,
            thread_handle: main_thread_handle,
            safepoint_countdown: DEFAULT_SAFEPOINT_POLL_INTERVAL,
            abort_budget_remaining: 0,
            destructor_abort_polls: 0,
            pending_abort: false,
            gas_remaining: init_gas,
            metering: init_metering,
            control,
            native_payloads: std::collections::BTreeMap::new(),
            #[cfg(all(
                feature = "jit",
                any(target_arch = "x86_64", target_arch = "aarch64"),
                not(target_family = "wasm")
            ))]
            jit_engine: Arc::new(Mutex::new(None)),
            #[cfg(all(
                feature = "jit",
                any(target_arch = "x86_64", target_arch = "aarch64"),
                not(target_family = "wasm")
            ))]
            jit_call_cache: Vec::new(),
            #[cfg(all(
                feature = "jit",
                any(target_arch = "x86_64", target_arch = "aarch64"),
                not(target_family = "wasm")
            ))]
            jit_shared,
        })
    }

    /// Creates a lightweight per-thread VM execution handle sharing the same heap, context,
    /// constant pool, native registry, JIT engine, and `ThreadManager`.
    #[must_use]
    pub fn clone_for_worker(&self, thread_handle: Arc<VmThreadHandle>) -> Self {
        let (init_gas, init_metering) = match &self.metering {
            Some(parent_metering) => (0i64, Some(parent_metering.fork_for_worker())),
            None => (i64::MAX, None),
        };
        self.control.register_handle(&thread_handle);
        Self {
            context: Arc::clone(&self.context),
            func_code: Arc::clone(&self.func_code),
            heap: self.heap.clone_for_thread(),
            native_registry: Arc::clone(&self.native_registry),
            extern_call_cache: std::collections::HashMap::new(),
            active_destructors: HashSet::new(),
            release_worklist: Vec::with_capacity(64),
            static_slots: Vec::new(),
            const_pool_cache: Arc::clone(&self.const_pool_cache),
            interned_string_addrs: Vec::new(),
            shared_interned_string_addrs: Arc::clone(&self.shared_interned_string_addrs),
            register_stack: vec![Value::Null; 1024],
            call_frames: Vec::with_capacity(256),
            halted: false,
            statics_initialized: self.statics_initialized,
            is_shut_down: false,
            exit_code: None,
            last_return_value: Value::Null,
            last_exception_trace: None,
            safe_mode: self.safe_mode,
            track_metrics: self.track_metrics,
            stdout: Vec::new(),
            pure_execution_time_ns: 0,
            instructions_dispatched: 0,
            peak_call_stack_depth: 0,
            native_calls_count: 0,
            quickened_instructions_count: 0,
            output_sink: self.output_sink.clone(),
            cycle_collector_enabled: self.cycle_collector_enabled,
            cycle_threshold: self.cycle_threshold,
            cycle_budget_us: self.cycle_budget_us,
            purple_buffer: Vec::new(),
            purple_seen: std::collections::HashSet::new(),
            cycle_scratch: crate::memory::cycle_collector::CycleCollectorScratch::default(),
            stw_backoff_until: None,
            deferred_cycle_watermark: 0,
            stw_backoff_ms: 0,
            arc_cycle_collector_runs: 0,
            arc_cycle_collector_candidates: 0,
            arc_cycles_collected: 0,
            arc_cycle_collector_time_micros: 0,
            arc_elided_ops_count: 0,
            jit_slow_calls: 0,
            jit_slow_allocs: 0,
            monomorphic_call_caches: Vec::new(),
            jit_mode: self.jit_mode,
            jit_strict: self.jit_strict,
            entry_thread_mode: self.entry_thread_mode,
            guest_thread_mode: self.guest_thread_mode,
            pending_jit_exception: None,
            capture_pending_exception: false,
            pending_native_error: None,
            thread_manager: Arc::clone(&self.thread_manager),
            thread_handle,
            safepoint_countdown: DEFAULT_SAFEPOINT_POLL_INTERVAL,
            abort_budget_remaining: 0,
            destructor_abort_polls: 0,
            pending_abort: false,
            gas_remaining: init_gas,
            metering: init_metering,
            control: Arc::clone(&self.control),
            native_payloads: std::collections::BTreeMap::new(),
            #[cfg(all(
                feature = "jit",
                any(target_arch = "x86_64", target_arch = "aarch64"),
                not(target_family = "wasm")
            ))]
            jit_engine: Arc::clone(&self.jit_engine),
            #[cfg(all(
                feature = "jit",
                any(target_arch = "x86_64", target_arch = "aarch64"),
                not(target_family = "wasm")
            ))]
            jit_call_cache: Vec::new(),
            #[cfg(all(
                feature = "jit",
                any(target_arch = "x86_64", target_arch = "aarch64"),
                not(target_family = "wasm")
            ))]
            jit_shared: Arc::clone(&self.jit_shared),
        }
    }

    /// Stores a serialized native suspend/resume payload for `(thread_id, call_depth)`.
    pub fn set_native_payload(&mut self, thread_id: u64, call_depth: u32, payload: Vec<u8>) {
        self.native_payloads
            .insert((thread_id, call_depth), payload);
    }

    /// Removes and returns the saved native suspend/resume payload for `(thread_id, call_depth)`.
    #[must_use]
    pub fn take_native_payload(&mut self, thread_id: u64, call_depth: u32) -> Option<Vec<u8>> {
        self.native_payloads.remove(&(thread_id, call_depth))
    }

    /// Returns a shared slice reference to the saved native payload for `(thread_id, call_depth)`.
    #[must_use]
    pub fn get_native_payload(&self, thread_id: u64, call_depth: u32) -> Option<&[u8]> {
        self.native_payloads
            .get(&(thread_id, call_depth))
            .map(Vec::as_slice)
    }

    /// Returns all currently stored native suspend/resume payloads.
    #[must_use]
    pub fn native_payloads(&self) -> &std::collections::BTreeMap<(u64, u32), Vec<u8>> {
        &self.native_payloads
    }

    /// Transitions the VM into multithreaded mode before spawning the first OS worker thread.
    pub fn enable_multithreading(&mut self) {
        if self.heap.is_multithreaded() {
            return;
        }
        for (slot_idx, slot_val) in self.static_slots.iter().enumerate() {
            if let Some(atomic_slot) = self.thread_manager.shared_static_slots.get(slot_idx) {
                atomic_slot.store(slot_val.to_raw_u64(), Ordering::Release);
            }
        }
        if !self.stdout.is_empty() {
            let mut shared_out = self
                .thread_manager
                .shared_stdout
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            shared_out.append(&mut self.stdout);
        }
        self.thread_manager
            .is_multithreaded
            .store(true, Ordering::Release);
        self.heap.enable_multithreading();
    }

    /// Reads a static slot value safely across single-threaded and multithreaded modes.
    #[inline]
    #[must_use]
    pub fn read_static_slot(&self, slot_index: usize) -> Option<Value> {
        if self.heap.is_multithreaded() {
            self.thread_manager
                .shared_static_slots
                .get(slot_index)
                .map(|slot| Value::from_raw_u64(slot.load(Ordering::Acquire)))
        } else {
            self.static_slots.get(slot_index).copied()
        }
    }

    /// Writes a static slot value safely across single-threaded and multithreaded modes,
    /// returning any previously stored value.
    #[inline]
    pub fn swap_static_slot(&mut self, slot_index: usize, new_value: Value) -> Option<Value> {
        if self.heap.is_multithreaded() {
            self.thread_manager
                .shared_static_slots
                .get(slot_index)
                .map(|slot| {
                    let old_bits = slot.swap(new_value.to_raw_u64(), Ordering::AcqRel);
                    Value::from_raw_u64(old_bits)
                })
        } else {
            let slot = self.static_slots.get_mut(slot_index)?;
            let old = *slot;
            *slot = new_value;
            Some(old)
        }
    }

    /// Constructs a new `VirtualMachine` instance from the given runtime context.
    ///
    /// # Panics
    /// Panics if heap memory allocation or constant interning fails during initialization.
    #[allow(clippy::expect_used)]
    #[must_use]
    pub fn new(context: RuntimeContext) -> Self {
        Self::try_new(context).expect("Failed to initialize VirtualMachine")
    }

    #[allow(clippy::expect_used)]
    pub(crate) fn new_with_control(
        context: Arc<RuntimeContext>,
        control: Arc<crate::vm::control::RuntimeControlState>,
    ) -> Self {
        Self::try_new_with_control(context, control).expect("Failed to initialize VirtualMachine")
    }

    /// Constructs and initializes a `VirtualMachine`, executing all static `@init` initializers.
    ///
    /// # Errors
    /// Returns `RuntimeError` if static initialization fails.
    pub fn new_initialized(context: RuntimeContext) -> Result<Self, RuntimeError> {
        let mut virtual_machine = Self::try_new(context)?;
        virtual_machine.initialize_statics()?;
        Ok(virtual_machine)
    }

    /// Executes all module `@init` static initializer functions once.
    /// Subsequent calls are no-ops.
    ///
    /// # Errors
    /// Returns `RuntimeError` if an `@init` function fails or traps.
    pub fn initialize_statics(&mut self) -> Result<(), RuntimeError> {
        if self.statics_initialized {
            return Ok(());
        }

        let init_ids = self.context.init_function_ids.clone();
        tracing::info!(
            loaded_binaries = self.context.loaded_binaries.len(),
            functions = self.context.all_functions.len(),
            classes = self.context.all_classes.len(),
            static_slots = self.context.total_static_space,
            init_count = init_ids.len(),
            jit_mode = ?self.jit_mode,
            "VM startup"
        );
        for init_id in init_ids {
            tracing::trace!(func_id = init_id, "running module @init");
            self.push_frame(init_id, 0, &[])?;
            let target_depth = self.call_frames.len().saturating_sub(1);
            self.run_loop(target_depth)?;
            if self.halted {
                break;
            }
        }

        self.statics_initialized = true;
        Ok(())
    }

    /// Validates the CLI entry point signature contract for `solix run`.
    ///
    /// Requires `public` visibility, `int32` or `void` return type, and either
    /// `()` (0 parameters) or `(char[] args)` / `(string[] args)` / `(char[][] args)` (1 parameter).
    ///
    /// # Errors
    /// Returns `RuntimeError::InvalidEntryPointSignature` if any constraint is violated.
    pub fn validate_cli_entry_point(&self, func_id: u32) -> Result<(), RuntimeError> {
        let func =
            self.context
                .get_function(func_id)
                .ok_or_else(|| RuntimeError::EntryPointNotFound {
                    symbol: format!("#{func_id}"),
                })?;

        // Must be public
        if !func.is_public {
            return Err(RuntimeError::InvalidEntryPointSignature {
                symbol: func.symbol.clone(),
                param_count: func.param_count,
                reason: "CLI entry point function must have 'public' visibility".to_string(),
            });
        }

        // Return type must be int32 or void (plus bool when running test functions)
        let is_valid_return = matches!(
            func.return_type,
            Type::Primitive(PrimitiveKind::Int32 | PrimitiveKind::Void)
        ) || (self.context.options.allow_bool_entry_point
            && matches!(func.return_type, Type::Primitive(PrimitiveKind::Bool)));
        if !is_valid_return {
            return Err(RuntimeError::InvalidEntryPointSignature {
                symbol: func.symbol.clone(),
                param_count: func.param_count,
                reason: format!(
                    "CLI entry point return type must be 'int32' or 'void', found '{:?}'",
                    func.return_type
                ),
            });
        }

        // Parameters must be empty () or single string/char array
        if func.param_count == 0 {
            return Ok(());
        }

        if func.param_count == 1 {
            if func.parameter_types.is_empty() {
                return Ok(());
            }
            let param_type = func
                .parameter_types
                .first()
                .cloned()
                .unwrap_or(Type::Primitive(PrimitiveKind::Void));
            let is_valid_cli_param = match &param_type {
                Type::Array {
                    element_type,
                    depth,
                } => {
                    if *depth == 1 {
                        matches!(&**element_type, Type::Primitive(PrimitiveKind::Char))
                            || matches!(
                                &**element_type,
                                Type::Class { symbol_name, .. }
                                    if symbol_name == "std.string" || symbol_name == "string"
                            )
                    } else if *depth == 2 {
                        matches!(&**element_type, Type::Primitive(PrimitiveKind::Char))
                    } else {
                        false
                    }
                }
                _ => false,
            };

            if is_valid_cli_param {
                return Ok(());
            }
        }

        Err(RuntimeError::InvalidEntryPointSignature {
            symbol: func.symbol.clone(),
            param_count: func.param_count,
            reason: "CLI entry point parameters must be empty () or a single CLI string/char array (char[] args / string[] args)".to_string(),
        })
    }

    /// Invokes an arbitrary public entry point function by symbol with primitive arguments,
    /// sharing static slots and heap across multiple successive invocations.
    ///
    /// # Errors
    /// Returns `RuntimeError` if the function is not found, is private, has non-primitive
    /// parameters/return type, or encounters a runtime exception during execution.
    pub fn invoke_entry(&mut self, symbol: &str, args: &[Value]) -> Result<Value, RuntimeError> {
        if !self.statics_initialized {
            self.initialize_statics()?;
        }

        let func_id = self.context.resolve_entry_function_id(symbol)?;
        let func =
            self.context
                .get_function(func_id)
                .ok_or_else(|| RuntimeError::EntryPointNotFound {
                    symbol: symbol.to_string(),
                })?;

        if !func.is_public {
            return Err(RuntimeError::InvalidEntryPointSignature {
                symbol: symbol.to_string(),
                param_count: func.param_count,
                reason: "Entry point function must have 'public' visibility".to_string(),
            });
        }

        fn is_supported_entry_type(entry_type: &Type, is_return: bool) -> bool {
            match entry_type {
                Type::Primitive(prim) => {
                    if *prim == PrimitiveKind::Void {
                        is_return
                    } else {
                        true
                    }
                }
                Type::Class { symbol_name, .. } => {
                    symbol_name == "std.string" || symbol_name == "string"
                }
                Type::Array {
                    element_type,
                    depth,
                } if *depth == 1 => {
                    matches!(&**element_type, Type::Primitive(_) | Type::Class { .. })
                }
                Type::Array { .. } => false,
                _ => false,
            }
        }

        if !is_supported_entry_type(&func.return_type, true) {
            return Err(RuntimeError::InvalidEntryPointSignature {
                symbol: symbol.to_string(),
                param_count: func.param_count,
                reason: format!(
                    "Return type '{:?}' is not a supported entry point primitive/string/array type",
                    func.return_type
                ),
            });
        }

        for param_type in &func.parameter_types {
            if !is_supported_entry_type(param_type, false) {
                return Err(RuntimeError::InvalidEntryPointSignature {
                    symbol: symbol.to_string(),
                    param_count: func.param_count,
                    reason: format!(
                        "Parameter type '{:?}' is not a supported entry point primitive/string/array type",
                        param_type
                    ),
                });
            }
        }

        if args.len() != func.param_count as usize {
            return Err(RuntimeError::InvalidEntryPointSignature {
                symbol: symbol.to_string(),
                param_count: func.param_count,
                reason: format!(
                    "Expected {} arguments, but received {}",
                    func.param_count,
                    args.len()
                ),
            });
        }

        let _active_guard = ActiveThreadScopeGuard::push(Arc::clone(&self.thread_handle));
        self.push_frame(func_id, 0, args)?;
        let target_depth = self.call_frames.len().saturating_sub(1);
        self.run_loop(target_depth)?;

        Ok(self.last_return_value)
    }

    /// Spawns a parallel OS thread executing `symbol(args)` against this VM's shared heap,
    /// context, static slots, and `ThreadManager`. Intended for embedded host callers that want
    /// concurrent script execution.
    ///
    /// # Errors
    /// Returns `RuntimeError` if static initialization fails, the symbol is invalid, or OS
    /// thread creation fails.
    pub fn spawn_entry(
        &mut self,
        symbol: &str,
        args: &[Value],
    ) -> Result<Arc<VmThreadHandle>, RuntimeError> {
        if !self.statics_initialized {
            self.initialize_statics()?;
        }
        let func_id = self.context.resolve_entry_function_id(symbol)?;
        if self.entry_thread_mode == crate::options::ThreadMode::Fiber
            && crate::vm::fiber::is_in_fiber()
        {
            let handle = self.thread_manager.create_thread(symbol.to_string());
            self.thread_manager.mark_thread_starting(&handle)?;
            let owned_args: Vec<Value> = args.to_vec();
            let mut retained_argument_refs = Vec::new();
            for arg in &owned_args {
                if let Value::Ref(addr) = arg
                    && *addr > 0
                {
                    if let Err(error) = crate::memory::arc::inc_ref(&mut self.heap, *addr) {
                        let _ = self.release_spawn_entry_refs(&retained_argument_refs);
                        self.thread_manager.mark_thread_finished(&handle);
                        return Err(error);
                    }
                    retained_argument_refs.push(*addr);
                }
            }
            let handle_for_body = Arc::clone(&handle);
            let entry_closure: crate::vm::fiber::FiberEntryFn = Box::new(move |fiber_vm| {
                let res = fiber_vm
                    .push_frame(func_id, 0, &owned_args)
                    .and_then(|()| fiber_vm.run_loop(0))
                    .map(|()| fiber_vm.last_return_value);
                let _ = fiber_vm.release_spawn_entry_refs(&retained_argument_refs);
                if let Err(ref err) = res {
                    let formatted = fiber_vm.format_runtime_error(err);
                    *handle_for_body
                        .uncaught_exception
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                        Some(crate::vm::thread::UncaughtExceptionRecord {
                            exception_value: Value::Null,
                            formatted_message: formatted,
                        });
                }
                *handle_for_body
                    .extra_state()
                    .entry_result
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(res.clone());
                res
            });
            crate::vm::fiber::queue_child_fiber(Arc::clone(&handle), entry_closure, 0)?;
            return Ok(handle);
        }
        self.enable_multithreading();
        let handle = self.thread_manager.create_thread(symbol.to_string());
        self.thread_manager.mark_thread_starting(&handle)?;

        let mut worker_vm = self.clone_for_worker(Arc::clone(&handle));
        let owned_args: Vec<Value> = args.to_vec();
        let mut retained_argument_refs = Vec::new();
        for arg in &owned_args {
            if let Value::Ref(addr) = arg
                && *addr > 0
            {
                if let Err(error) = crate::memory::arc::inc_ref(&mut worker_vm.heap, *addr) {
                    let cleanup_error =
                        self.release_spawn_entry_refs(&retained_argument_refs).err();
                    self.thread_manager.mark_thread_finished(&handle);
                    return Err(if let Some(cleanup_error) = cleanup_error {
                        RuntimeError::ThreadStateError {
                            reason: format!(
                                "Failed to retain thread entry argument: {error}; \
                                 failed to release previously retained arguments: {cleanup_error}"
                            ),
                        }
                    } else {
                        error
                    });
                }
                retained_argument_refs.push(*addr);
            }
        }
        let spawn_failure_refs = retained_argument_refs.clone();
        let thread_handle_clone = Arc::clone(&handle);
        let start_gate = Arc::new(std::sync::Barrier::new(2));
        let worker_start_gate = Arc::clone(&start_gate);
        let builder = std::thread::Builder::new().name(handle.get_name());
        let join_handle = builder
            .spawn(move || {
                worker_start_gate.wait();
                let _active_guard = ActiveThreadScopeGuard::push(Arc::clone(&thread_handle_clone));
                *thread_handle_clone
                    .os_thread_handle
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                    Some(crate::vm::platform_thread::current_platform_thread_handle());
                let exec_res = worker_vm.run_worker_entry(&retained_argument_refs, |worker_vm| {
                    if worker_vm.guest_thread_mode == crate::options::ThreadMode::Fiber
                        && crate::vm::fiber::fibers_supported()
                    {
                        let mut scheduler = crate::vm::fiber::FiberScheduler::new();
                        let root_handle = Arc::clone(&thread_handle_clone);
                        let args_for_root = owned_args.clone();
                        let root_id = scheduler.spawn_fiber(
                            root_handle,
                            Box::new(move |fiber_vm| {
                                fiber_vm.push_frame(func_id, 0, &args_for_root)?;
                                fiber_vm.run_loop(0)?;
                                Ok(fiber_vm.last_return_value)
                            }),
                            0,
                            true,
                        )?;
                        let ret_val = scheduler.run_until_complete(worker_vm, root_id)?;
                        worker_vm.last_return_value = ret_val;
                        Ok(())
                    } else {
                        worker_vm.push_frame(func_id, 0, &owned_args)?;
                        worker_vm.run_loop(0)?;
                        Ok(())
                    }
                });
                let final_value_res = exec_res.clone().map(|()| worker_vm.last_return_value);
                *thread_handle_clone
                    .extra_state()
                    .entry_result
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(final_value_res);
                if let Err(err) = exec_res {
                    let formatted = worker_vm.format_runtime_error(&err);
                    *thread_handle_clone
                        .uncaught_exception
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                        Some(crate::vm::thread::UncaughtExceptionRecord {
                            exception_value: Value::Null,
                            formatted_message: formatted,
                        });
                }
                worker_vm.finalize_worker_thread();
            })
            .map_err(|io_err| {
                let cleanup_error = self.release_spawn_entry_refs(&spawn_failure_refs).err();
                self.thread_manager.mark_thread_finished(&handle);
                let reason = if let Some(cleanup_error) = cleanup_error {
                    format!(
                        "Failed to spawn OS thread for '{symbol}': {io_err}; \
                         failed to release retained arguments: {cleanup_error}"
                    )
                } else {
                    format!("Failed to spawn OS thread for '{symbol}': {io_err}")
                };
                RuntimeError::ThreadSpawnFailed { reason }
            })?;
        handle.publish_join_handle(join_handle, &start_gate);
        Ok(handle)
    }

    pub(crate) fn run_worker_entry<F>(
        &mut self,
        retained_refs: &[u32],
        execute: F,
    ) -> Result<(), RuntimeError>
    where
        F: FnOnce(&mut Self) -> Result<(), RuntimeError>,
    {
        let exec_result = self.catch_worker_panic(execute);
        let cleanup_result = self.release_spawn_entry_refs(retained_refs);
        match (exec_result, cleanup_result) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
            (Err(error), Err(cleanup_error)) => Err(RuntimeError::ThreadStateError {
                reason: format!(
                    "{error}; additionally failed to release retained entry references: \
                     {cleanup_error}"
                ),
            }),
        }
    }

    pub(crate) fn catch_worker_panic<F>(&mut self, execute: F) -> Result<(), RuntimeError>
    where
        F: FnOnce(&mut Self) -> Result<(), RuntimeError>,
    {
        match catch_unwind(AssertUnwindSafe(|| execute(self))) {
            Ok(result) => result,
            Err(payload) => {
                let reason = payload
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied())
                    .unwrap_or("non-string panic payload");
                Err(RuntimeError::ThreadStateError {
                    reason: format!("Worker thread panicked: {reason}"),
                })
            }
        }
    }

    fn release_spawn_entry_refs(&mut self, addresses: &[u32]) -> Result<(), RuntimeError> {
        let mut first_error = None;
        for &address in addresses {
            if let Err(error) = self.release_reference(address)
                && first_error.is_none()
            {
                first_error = Some(error);
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    /// Flushes worker-local heap/telemetry state and marks its `VmThreadHandle` terminated.
    pub fn finalize_worker_thread(&mut self) {
        self.heap.flush_thread_local_state();
        self.thread_handle.cpu_time_ns.store(
            crate::vm::platform_thread::current_os_thread_cpu_time_ns(),
            Ordering::Release,
        );
        {
            let mut agg = self
                .thread_manager
                .aggregated_telemetry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            agg.instructions_dispatched += self.instructions_dispatched;
            agg.native_calls_count += self.native_calls_count;
            agg.quickened_instructions_count += self.quickened_instructions_count;
            agg.peak_call_stack_depth = agg.peak_call_stack_depth.max(self.peak_call_stack_depth);
            agg.jit_slow_calls += self.jit_slow_calls;
            agg.jit_slow_allocs += self.jit_slow_allocs;
            agg.cycle_collector_runs += self.arc_cycle_collector_runs;
            agg.cycle_collector_candidates += self.arc_cycle_collector_candidates;
            agg.cycles_collected += self.arc_cycles_collected;
            agg.cycle_collector_time_us += self.arc_cycle_collector_time_micros;
        }
        let retained = std::mem::take(
            &mut *self
                .thread_handle
                .retained_entry_refs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for val in retained {
            if let Value::Ref(addr) = val
                && addr > 0
            {
                let _ = self.release_reference(addr);
            }
        }
        if self.cycle_collector_enabled && !self.purple_buffer.is_empty() {
            // Clear any transient STW backoff and drain with unbounded budget at thread/VM exit
            // so deferred cycle roots are reclaimed before leak verification runs.
            self.stw_backoff_until = None;
            self.stw_backoff_ms = 0;
            let saved_budget = self.cycle_budget_us.take();
            for _ in 0..8 {
                if self.purple_buffer.is_empty() || self.collect_cycles().unwrap_or(0) == 0 {
                    break;
                }
            }
            self.cycle_budget_us = saved_budget;
        }
        if !self.purple_buffer.is_empty() {
            let mut shared_purple = self
                .thread_manager
                .shared_deferred_purple
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            shared_purple.append(&mut self.purple_buffer);
        }
        self.heap.flush_thread_local_state();
        self.thread_manager
            .mark_thread_finished(&self.thread_handle);
        self.control.unregister_handle(&self.thread_handle);
        if self.thread_handle.handle_dropped.load(Ordering::SeqCst) {
            let exc = self
                .thread_handle
                .uncaught_exception
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some(record) = exc
                && let Value::Ref(addr) = record.exception_value
                && addr > 0
            {
                let _ = self.release_reference(addr);
            }
            let handler = self
                .thread_handle
                .uncaught_handler
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            if let Some(Value::Ref(addr)) = handler
                && addr > 0
            {
                let _ = self.release_reference(addr);
            }
            self.thread_manager
                .remove_thread(self.thread_handle.thread_id);
            if !self.purple_buffer.is_empty() {
                let mut shared_purple = self
                    .thread_manager
                    .shared_deferred_purple
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                shared_purple.append(&mut self.purple_buffer);
            }
            self.heap.flush_thread_local_state();
        }
    }

    /// Waits for non-daemon threads (or stops all threads if halting/errored), stops remaining
    /// daemon threads, releases uncaught exception refs, and syncs shared VM state back to main.
    ///
    /// # Errors
    /// Returns `ThreadStateError` if a worker remains alive after forced abort.
    pub fn await_and_finalize_threads(&mut self, force_stop_all: bool) -> Result<(), RuntimeError> {
        if !self.heap.is_multithreaded() {
            return Ok(());
        }
        if force_stop_all {
            self.thread_manager.request_shutdown_all(-1, -1);
        } else {
            // Wait for all non-daemon worker threads to exit naturally (main is counted as 1).
            let wait_timeout_ms = self
                .thread_manager
                .default_stop_timeout_ms
                .load(Ordering::Acquire)
                .max(0) as u64;
            let wait_deadline =
                std::time::Instant::now() + std::time::Duration::from_millis(wait_timeout_ms);
            while self.thread_manager.non_daemon_count.load(Ordering::Acquire) > 1 {
                if self
                    .thread_manager
                    .global_shutdown_stage
                    .load(Ordering::Acquire)
                    != VmShutdownStage::Running as u8
                {
                    break;
                }
                if std::time::Instant::now() >= wait_deadline {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            // Stop any remaining daemon (or interrupting) threads cleanly.
            self.thread_manager.request_shutdown_all(-1, -1);
        }

        let main_id = self.thread_handle.thread_id;
        let all_ids = self.thread_manager.all_thread_ids();
        for tid in all_ids {
            if tid == main_id {
                continue;
            }
            if let Some(handle) = self.thread_manager.get_thread(tid) {
                self.thread_manager
                    .stop_and_wait(Some(&self.thread_handle), &handle, -1, -1)?;
            }
        }

        // Release any retained uncaught exception objects and handlers on thread handles.
        let handles: Vec<Arc<VmThreadHandle>> = self
            .thread_manager
            .threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .cloned()
            .collect();
        for handle in handles {
            if let Some(record) = handle
                .uncaught_exception
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
                && let Value::Ref(addr) = record.exception_value
                && addr > 0
            {
                let _ = self.release_reference(addr);
            }
            if let Some(Value::Ref(addr)) = handle
                .uncaught_handler
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
                && addr > 0
            {
                let _ = self.release_reference(addr);
            }
        }
        let default_handler = self
            .thread_manager
            .default_uncaught_handler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(Value::Ref(addr)) = default_handler
            && addr > 0
        {
            let _ = self.release_reference(addr);
        }

        // Sync shared static slots, stdout, and exit code back into main `VirtualMachine`.
        for (slot_idx, atomic_slot) in self.thread_manager.shared_static_slots.iter().enumerate() {
            if let Some(slot) = self.static_slots.get_mut(slot_idx) {
                *slot = Value::from_raw_u64(atomic_slot.load(Ordering::Acquire));
            }
        }
        {
            let mut shared_out = self
                .thread_manager
                .shared_stdout
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.stdout.append(&mut *shared_out);
        }
        if self.exit_code.is_none()
            && self
                .thread_manager
                .has_shared_exit_code
                .load(Ordering::Acquire)
        {
            self.exit_code = Some(self.thread_manager.shared_exit_code.load(Ordering::Acquire));
        }
        Ok(())
    }

    /// Releases static slot object references (invoking destructors) and cleans up heap constants.
    ///
    /// # Errors
    /// Returns `RuntimeError` if a destructor fails during execution.
    pub fn shutdown(&mut self) -> Result<(), RuntimeError> {
        self.shutdown_with_force(true)
    }

    pub(crate) fn shutdown_with_force(&mut self, force_stop_all: bool) -> Result<(), RuntimeError> {
        if self.is_shut_down {
            return Ok(());
        }
        self.await_and_finalize_threads(force_stop_all)?;
        self.is_shut_down = true;
        tracing::info!(
            exit_code = ?self.exit_code,
            force_stop_all = force_stop_all,
            static_slots = self.static_slots.len(),
            "VM shutdown"
        );

        if self.heap.is_multithreaded() {
            let shared_len = self.thread_manager.shared_static_slots.len();
            for slot_idx in 0..shared_len {
                let old_bits = self.thread_manager.shared_static_slots[slot_idx]
                    .swap(Value::Null.to_raw_u64(), Ordering::AcqRel);
                if slot_idx < self.static_slots.len() {
                    self.static_slots[slot_idx] = Value::Null;
                }
                if let Value::Ref(addr) = Value::from_raw_u64(old_bits)
                    && addr > 0
                {
                    let _ = self.release_reference(addr);
                }
            }
        }
        if let Some(Value::Ref(addr)) = self.pending_jit_exception.take()
            && addr > 0
        {
            let _ = self.release_reference(addr);
        }
        for slot_idx in 0..self.static_slots.len() {
            if let Value::Ref(addr) = self.static_slots[slot_idx]
                && addr > 0
            {
                self.static_slots[slot_idx] = Value::Null;
                let _ = self.release_reference(addr);
            }
        }

        if self.heap.is_multithreaded() {
            let mut shared_purple = self
                .thread_manager
                .shared_deferred_purple
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if !shared_purple.is_empty() {
                self.purple_buffer.append(&mut *shared_purple);
            }
        }
        if self.cycle_collector_enabled && !self.purple_buffer.is_empty() {
            // Clear any transient STW backoff and drain with unbounded budget at thread/VM exit
            // so deferred cycle roots are reclaimed before leak verification runs.
            self.stw_backoff_until = None;
            self.stw_backoff_ms = 0;
            let saved_budget = self.cycle_budget_us.take();
            for _ in 0..8 {
                if self.purple_buffer.is_empty() || self.collect_cycles().unwrap_or(0) == 0 {
                    break;
                }
            }
            self.cycle_budget_us = saved_budget;
        }
        self.heap.flush_thread_local_state();

        Ok(())
    }

    /// Releases a reference to the heap block at `addr`, executing its destructor and cascading drops if `ref_count` hits 0.
    ///
    /// # Errors
    /// Returns `RuntimeError` on destructor execution failure or invalid address.
    pub fn release_reference(&mut self, addr: u32) -> Result<(), RuntimeError> {
        if addr == 0 {
            return Ok(());
        }

        let mut worklist = std::mem::take(&mut self.release_worklist);
        worklist.clear();
        worklist.push(addr);
        let mut should_collect_cycles = false;
        let mut deferred_error: Option<RuntimeError> = None;

        while let Some(current_addr) = worklist.pop() {
            if current_addr == 0 {
                continue;
            }

            // Skip blocks whose custom destructor or cycle-collector teardown is already running
            // BEFORE decrementing refcount (the object's header already has ref_count == 0).
            if !self.active_destructors.is_empty()
                && self.active_destructors.contains(&current_addr)
            {
                continue;
            }

            let (header_tag, header_size, kept_dtor_shield) = if self.heap.is_multithreaded() {
                let pre_header_opt = match self.heap.read_header(current_addr) {
                    Ok(pre_header) => Some(pre_header),
                    Err(err) => {
                        if deferred_error.is_none() {
                            deferred_error = Some(err);
                        }
                        continue;
                    }
                };
                let (can_cycle, has_dtor) = if let Some(pre_header) = pre_header_opt {
                    if pre_header.tag == BlockTag::Object {
                        let vtable_id = self.heap.read_u32(current_addr).unwrap_or(0);
                        let is_acyclic = self.context.is_class_acyclic(vtable_id);
                        let has_dtor = self
                            .context
                            .get_class_by_vtable_id(vtable_id)
                            .and_then(|cls| cls.destructor_id)
                            .is_some();
                        (self.cycle_collector_enabled && !is_acyclic, has_dtor)
                    } else {
                        (
                            self.cycle_collector_enabled
                                && crate::memory::layout::can_contain_references(pre_header.tag),
                            false,
                        )
                    }
                } else {
                    (false, false)
                };
                let (new_rc, payload_size, block_tag, became_purple, dtor_shield) = if has_dtor {
                    loop {
                        match self
                            .heap
                            .buffer
                            .atomic_dec_ref_if_gt_one(current_addr, can_cycle)
                        {
                            Ok(Some((rc, sz, tag, purple))) => {
                                break Ok((rc, sz, tag, purple, false));
                            }
                            Ok(None) => match self.heap.try_claim_mt_destructor(current_addr) {
                                Ok(crate::memory::heap::MtDtorClaim::Claimed(sz, tag)) => {
                                    break Ok((0, sz, tag, false, true));
                                }
                                Ok(crate::memory::heap::MtDtorClaim::Retry) => continue,
                                Ok(crate::memory::heap::MtDtorClaim::AlreadyInFlight) => {
                                    break Ok((1, 0, BlockTag::Object, false, false));
                                }
                                Err(err) => break Err(err),
                            },
                            Err(err) => break Err(err),
                        }
                    }
                    .unwrap_or_else(|err| {
                        if deferred_error.is_none() {
                            deferred_error = Some(err);
                        }
                        (
                            crate::memory::layout::MAX_REF_COUNT,
                            0,
                            BlockTag::Object,
                            false,
                            false,
                        )
                    })
                } else {
                    match self.heap.buffer.atomic_dec_ref(current_addr, can_cycle) {
                        Ok((rc, sz, tag, purple)) => (rc, sz, tag, purple, false),
                        Err(err) => {
                            if deferred_error.is_none() {
                                deferred_error = Some(err);
                            }
                            continue;
                        }
                    }
                };
                if new_rc == crate::memory::layout::MAX_REF_COUNT {
                    continue;
                }
                if new_rc > 0 {
                    if became_purple && self.purple_seen.insert(current_addr) {
                        self.purple_buffer.push(current_addr);
                        self.arc_cycle_collector_candidates += 1;
                        if self.purple_buffer.len() >= self.cycle_threshold
                            && self
                                .stw_backoff_until
                                .is_none_or(|until| std::time::Instant::now() >= until)
                        {
                            should_collect_cycles = true;
                        }
                    }
                    continue;
                }
                (block_tag, payload_size, dtor_shield)
            } else {
                let header = match self.heap.read_header(current_addr) {
                    Ok(hdr) => hdr,
                    Err(err) => {
                        if deferred_error.is_none() {
                            deferred_error = Some(err);
                        }
                        continue;
                    }
                };
                if header.ref_count == crate::memory::layout::MAX_REF_COUNT {
                    continue;
                }

                if header.ref_count > 1 {
                    let mut updated_header = header;
                    updated_header.ref_count -= 1;
                    if self.cycle_collector_enabled
                        && crate::memory::layout::can_contain_references(header.tag)
                        && updated_header.color != crate::memory::layout::GcColor::Purple
                    {
                        updated_header.color = crate::memory::layout::GcColor::Purple;
                        if self.purple_seen.insert(current_addr) {
                            self.purple_buffer.push(current_addr);
                            self.arc_cycle_collector_candidates += 1;
                        }
                    }
                    if let Err(err) = self.heap.write_header(current_addr, updated_header)
                        && deferred_error.is_none()
                    {
                        deferred_error = Some(err);
                    }
                    if self.cycle_collector_enabled
                        && self.purple_buffer.len() >= self.cycle_threshold
                    {
                        should_collect_cycles = true;
                    }
                    continue;
                }
                let has_dtor = header.tag == BlockTag::Object
                    && self
                        .context
                        .get_class_by_vtable_id(self.heap.read_u32(current_addr).unwrap_or(0))
                        .and_then(|cls| cls.destructor_id)
                        .is_some();
                // Keep ref_count == 1 while a custom destructor executes in ST mode
                // so resurrecting `this` increments 1 -> 2 and safely survives teardown.
                (header.tag, header.size, has_dtor)
            };

            // ref_count hit 0!
            if header_tag == BlockTag::ObjectPod || header_tag == BlockTag::ArrayPrimitive {
                if let Err(err) = self.heap.deallocate_pod_fast(current_addr, header_size)
                    && deferred_error.is_none()
                {
                    deferred_error = Some(err);
                }
                continue;
            }

            if header_tag == BlockTag::Object {
                let vtable_id = self.heap.read_u32(current_addr).unwrap_or(0);
                let (maybe_destructor_id, offset_count) =
                    match self.context.get_class_by_vtable_id(vtable_id) {
                        Some(class_item) => (
                            class_item.destructor_id,
                            class_item.reference_field_offsets.len(),
                        ),
                        None => (None, 0),
                    };

                // Only enter active_destructors HashSet when a custom guest destructor exists.
                if let Some(destructor_id) = maybe_destructor_id {
                    self.active_destructors.insert(current_addr);
                    let destructor_result = (|| -> Result<(), RuntimeError> {
                        self.push_frame(destructor_id, 0, &[Value::Ref(current_addr)])?;
                        let target_depth = self.call_frames.len() - 1;
                        self.run_loop(target_depth)?;
                        Ok(())
                    })();
                    self.active_destructors.remove(&current_addr);
                    if let Err(destructor_error) = destructor_result
                        && deferred_error.is_none()
                    {
                        deferred_error = Some(destructor_error);
                    }
                    // If the guest destructor resurrected `this` (e.g. stored it in a global),
                    // decrement the destructor's own ref and keep the object alive.
                    if self.heap.is_multithreaded() {
                        if kept_dtor_shield {
                            if self.heap.finish_mt_destructor_and_dec_ref(current_addr) {
                                continue;
                            }
                        } else if let Ok((new_rc, _, _, _)) =
                            self.heap.buffer.atomic_dec_ref(current_addr, false)
                            && new_rc > 0
                        {
                            continue;
                        }
                    } else if kept_dtor_shield
                        && let Ok(mut post_header) = self.heap.read_header(current_addr)
                        && post_header.ref_count > 1
                    {
                        if post_header.ref_count != crate::memory::layout::MAX_REF_COUNT {
                            post_header.ref_count -= 1;
                            let _ = self.heap.write_header(current_addr, post_header);
                        }
                        continue;
                    }
                    for offset_idx in 0..offset_count {
                        let field_offset = self
                            .context
                            .get_class_by_vtable_id(vtable_id)
                            .map_or(0, |class_item| {
                                class_item.reference_field_offsets[offset_idx]
                            });
                        let field_addr = current_addr + field_offset as u32;
                        let child_raw = self.heap.read_u64(field_addr).unwrap_or(0);
                        if let Value::Ref(child_addr) = Value::from_raw_u64(child_raw)
                            && child_addr > 0
                        {
                            worklist.push(child_addr);
                        }
                    }
                    if self.heap.is_multithreaded() {
                        let _ = self.heap.force_deallocate(current_addr);
                    } else {
                        let _ = self.heap.deallocate(current_addr);
                    }
                    continue;
                }

                for offset_idx in 0..offset_count {
                    let field_offset = self
                        .context
                        .get_class_by_vtable_id(vtable_id)
                        .map_or(0, |class_item| {
                            class_item.reference_field_offsets[offset_idx]
                        });
                    let field_addr = current_addr + field_offset as u32;
                    let child_raw = self.heap.read_u64(field_addr).unwrap_or(0);
                    if let Value::Ref(child_addr) = Value::from_raw_u64(child_raw)
                        && child_addr > 0
                    {
                        worklist.push(child_addr);
                    }
                }
            } else if header_tag == BlockTag::ArrayRef {
                let len = self.heap.read_u32(current_addr).unwrap_or(0);
                let elem_type_tag = self.heap.read_u8(current_addr + 7).unwrap_or(0);
                let elem_size = self.heap.read_u8(current_addr + 4).unwrap_or(8) as usize;
                if elem_size == 8 && (elem_type_tag == 13 || elem_type_tag >= 0x80) {
                    for index in 0..len {
                        let elem_addr = current_addr + 8 + (index as usize * elem_size) as u32;
                        let raw_elem = self.heap.read_u64(elem_addr).unwrap_or(0);
                        // Skip NaN-boxed Value::FnPtr (0x7FFB) and TAG_NULL elements; they have no heap refcount.
                        if raw_elem != Value::TAG_NULL && (raw_elem >> 48) != 0x7FFB {
                            let child_addr = raw_elem as u32;
                            if child_addr > 0 {
                                worklist.push(child_addr);
                            }
                        }
                    }
                } else if elem_size == 8 && elem_type_tag == 0 {
                    for index in 0..len {
                        let elem_addr = current_addr + 8 + (index as usize * elem_size) as u32;
                        let raw_elem = self.heap.read_u64(elem_addr).unwrap_or(0);
                        if let Value::Ref(child_addr) = Value::from_raw_u64(raw_elem)
                            && child_addr > 0
                        {
                            worklist.push(child_addr);
                        }
                    }
                }
            } else if header_tag == BlockTag::Tuple {
                let max_count = (header_size.saturating_sub(8)) / 16;
                let count = self.heap.read_u32(current_addr).unwrap_or(0).min(max_count);
                for index in 0..count {
                    let elem_addr = current_addr + 8 + (index as usize * 16) as u32;
                    let tag_raw = self.heap.read_u64(elem_addr).unwrap_or(0);
                    let payload_raw = self.heap.read_u64(elem_addr + 8).unwrap_or(0);
                    let element_val = Value::from_tagged_parts(tag_raw, payload_raw);
                    if let Value::Ref(child_addr) = element_val
                        && child_addr > 0
                    {
                        worklist.push(child_addr);
                    }
                }
            } else if header_tag == BlockTag::Closure {
                let max_count = (header_size.saturating_sub(8)) / 16;
                let cap_count = self
                    .heap
                    .read_u32(current_addr + 4)
                    .unwrap_or(0)
                    .min(max_count);
                for index in 0..cap_count {
                    let cell_addr = current_addr + 8 + (index as usize * 16) as u32;
                    let tag_raw = self.heap.read_u64(cell_addr).unwrap_or(0);
                    let payload_raw = self.heap.read_u64(cell_addr + 8).unwrap_or(0);
                    let capture_val = Value::from_tagged_parts(tag_raw, payload_raw);
                    if let Value::Ref(child_addr) = capture_val
                        && child_addr > 0
                    {
                        worklist.push(child_addr);
                    }
                }
            }

            let dealloc_res = if self.heap.is_multithreaded() {
                self.heap.force_deallocate(current_addr)
            } else {
                self.heap.deallocate(current_addr)
            };
            if let Err(err) = dealloc_res
                && deferred_error.is_none()
            {
                deferred_error = Some(err);
            }
        }

        worklist.clear();
        self.release_worklist = worklist;

        if let Some(err) = deferred_error {
            return Err(err);
        }
        if should_collect_cycles {
            self.maybe_collect_cycles()?;
        }

        Ok(())
    }

    /// Triggers Bacon & Rajan cycle collection when enabled and `purple_buffer` reaches the effective watermark.
    #[inline]
    pub(crate) fn maybe_collect_cycles(&mut self) -> Result<(), RuntimeError> {
        let effective_cycle_threshold = self.cycle_threshold.max(self.deferred_cycle_watermark);
        if self.cycle_collector_enabled && self.purple_buffer.len() >= effective_cycle_threshold {
            self.collect_cycles()?;
        }
        Ok(())
    }

    /// Triggers Bacon & Rajan (2001) cycle collection across all buffered purple candidate roots.
    ///
    /// Returns the total number of reclaimed cyclic garbage blocks.
    ///
    /// # Errors
    /// Returns `RuntimeError` on invalid heap operations.
    pub fn collect_cycles(&mut self) -> Result<u64, RuntimeError> {
        if let Some(until) = self.stw_backoff_until
            && std::time::Instant::now() < until
        {
            return Ok(0);
        }
        {
            let mut shared_purple = self
                .thread_manager
                .shared_deferred_purple
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if !shared_purple.is_empty() {
                self.purple_buffer.append(&mut *shared_purple);
            }
        }
        if self.purple_buffer.is_empty() {
            return Ok(0);
        }
        let use_stw = self.heap.is_multithreaded();
        let stw_start_gate = if use_stw {
            let Some(start_gate) = self
                .thread_manager
                .begin_stw_pause(self.thread_handle.thread_id)
            else {
                let next_backoff = if self.stw_backoff_ms == 0 {
                    50
                } else {
                    (self.stw_backoff_ms * 2).min(500)
                };
                self.stw_backoff_ms = next_backoff;
                self.stw_backoff_until = Some(
                    std::time::Instant::now() + std::time::Duration::from_millis(next_backoff),
                );
                return Ok(0);
            };
            self.stw_backoff_ms = 0;
            self.stw_backoff_until = None;
            Some(start_gate)
        } else {
            None
        };
        let run_start_time = std::time::Instant::now();
        self.arc_cycle_collector_runs += 1;

        let candidate_roots = std::mem::take(&mut self.purple_buffer);
        self.purple_seen.clear();
        let batch_result = crate::memory::cycle_collector::collect_cycles_deferred_with_scratch(
            &mut self.heap,
            &self.context,
            &candidate_roots,
            self.cycle_budget_us,
            Some(&self.active_destructors),
            &mut self.cycle_scratch,
        );
        let batch = match batch_result {
            Ok(batch) => batch,
            Err(err) => {
                if stw_start_gate.is_some() {
                    self.thread_manager.end_stw_pause();
                }
                drop(stw_start_gate);
                return Err(err);
            }
        };

        self.purple_buffer.extend(batch.deferred_roots);
        for &deferred_addr in &self.purple_buffer {
            self.purple_seen.insert(deferred_addr);
        }
        self.deferred_cycle_watermark = if self.purple_buffer.len() >= self.cycle_threshold {
            self.purple_buffer
                .len()
                .saturating_add((self.cycle_threshold / 2).max(256))
        } else {
            0
        };
        if batch.reclaimed_addresses.is_empty() {
            if stw_start_gate.is_some() {
                self.thread_manager.end_stw_pause();
            }
            drop(stw_start_gate);
            self.arc_cycle_collector_time_micros += run_start_time.elapsed().as_micros() as u64;
            return Ok(0);
        }

        let mut destructors_to_run = Vec::new();
        for &block_addr in &batch.reclaimed_addresses {
            if let Ok(header) = self.heap.read_header(block_addr)
                && header.tag == BlockTag::Object
            {
                let vtable_id = self.heap.read_u32(block_addr).unwrap_or(0);
                if let Some(dtor_id) = self
                    .context
                    .get_class_by_vtable_id(vtable_id)
                    .and_then(|class_item| class_item.destructor_id)
                {
                    destructors_to_run.push((block_addr, dtor_id));
                }
            }
        }

        let reclaimed_count = batch.reclaimed_addresses.len() as u64;
        if destructors_to_run.is_empty() {
            for block_addr in batch.reclaimed_addresses {
                if let Err(err) = self.heap.force_deallocate(block_addr) {
                    if stw_start_gate.is_some() {
                        self.thread_manager.end_stw_pause();
                    }
                    drop(stw_start_gate);
                    return Err(err);
                }
            }
            if stw_start_gate.is_some() {
                self.thread_manager.end_stw_pause();
            }
            drop(stw_start_gate);
            self.arc_cycles_collected += reclaimed_count;
            self.arc_cycle_collector_time_micros += run_start_time.elapsed().as_micros() as u64;
            return Ok(reclaimed_count);
        }

        // Required STW ordering: `trial_restore -> end_stw_pause -> run_destructors`.
        // Restore trial-decremented edges to surviving external objects and shield the reclaimed
        // cycle batch BEFORE releasing the STW pause, so no concurrent thread can observe a
        // reduced refcount or perform a non-atomic/racy update on surviving children.
        let reclaimed_set: std::collections::HashSet<u32> =
            batch.reclaimed_addresses.iter().copied().collect();
        for ((parent_addr, child_addr), decremented_count) in &batch.trial_decrements {
            if reclaimed_set.contains(parent_addr)
                && !reclaimed_set.contains(child_addr)
                && let Ok(mut child_header) = self.heap.read_header(*child_addr)
                && child_header.ref_count != crate::memory::layout::MAX_REF_COUNT
            {
                child_header.ref_count = child_header
                    .ref_count
                    .saturating_add(*decremented_count)
                    .min(crate::memory::layout::MAX_REF_COUNT.saturating_sub(1));
                let _ = self.heap.write_header(*child_addr, child_header);
            }
        }

        let mut inserted_active = Vec::with_capacity(batch.reclaimed_addresses.len());
        for &block_addr in &batch.reclaimed_addresses {
            if let Ok(mut block_header) = self.heap.read_header(block_addr) {
                block_header.color = crate::memory::layout::GcColor::Black;
                if block_header.ref_count == 0 {
                    block_header.ref_count = 1;
                }
                if let Err(err) = self.heap.write_header(block_addr, block_header) {
                    for prev_addr in inserted_active {
                        self.active_destructors.remove(&prev_addr);
                    }
                    if stw_start_gate.is_some() {
                        self.thread_manager.end_stw_pause();
                    }
                    drop(stw_start_gate);
                    return Err(err);
                }
            }
            self.active_destructors.insert(block_addr);
            inserted_active.push(block_addr);
        }

        // Release STW only after all surviving external refcounts and cycle shields are restored;
        // guest destructors run outside STW so they can safely allocate and acquire locks.
        if stw_start_gate.is_some() {
            self.thread_manager.end_stw_pause();
        }
        drop(stw_start_gate);

        let mut first_destructor_error: Option<RuntimeError> = None;
        for (block_addr, dtor_id) in destructors_to_run {
            let destructor_result = (|| -> Result<(), RuntimeError> {
                self.push_frame(dtor_id, 0, &[Value::Ref(block_addr)])?;
                let target_depth = self.call_frames.len() - 1;
                self.run_loop(target_depth)?;
                Ok(())
            })();
            if let Err(destructor_error) = destructor_result
                && first_destructor_error.is_none()
            {
                first_destructor_error = Some(destructor_error);
            }
        }

        // Transitively keep any cycle peers reachable from a resurrected object alive.
        let mut live_reclaimed: std::collections::HashSet<u32> = std::collections::HashSet::new();
        let mut resurrect_queue: Vec<u32> = Vec::new();
        for &block_addr in &batch.reclaimed_addresses {
            if self
                .heap
                .read_header(block_addr)
                .is_ok_and(|post_header| post_header.ref_count > 1)
                && live_reclaimed.insert(block_addr)
            {
                resurrect_queue.push(block_addr);
            }
        }
        while let Some(live_addr) = resurrect_queue.pop() {
            for child_addr in crate::memory::cycle_collector::get_outgoing_references(
                &self.heap,
                &self.context,
                live_addr,
            ) {
                if child_addr > 0
                    && reclaimed_set.contains(&child_addr)
                    && live_reclaimed.insert(child_addr)
                {
                    resurrect_queue.push(child_addr);
                }
            }
        }

        let mut external_children = Vec::new();
        for &block_addr in &batch.reclaimed_addresses {
            if live_reclaimed.contains(&block_addr) {
                continue;
            }
            for child_addr in crate::memory::cycle_collector::get_outgoing_references(
                &self.heap,
                &self.context,
                block_addr,
            ) {
                if child_addr > 0 && !reclaimed_set.contains(&child_addr) {
                    external_children.push(child_addr);
                }
            }
        }
        for external_addr in external_children {
            let _ = self.release_reference(external_addr);
        }

        // Restore internal trial-decremented edges among transitively resurrected cycle peers
        // before dropping the temporary +1 destructor shield on every `live_reclaimed` node.
        if !live_reclaimed.is_empty() {
            for ((parent_addr, child_addr), decremented_count) in &batch.trial_decrements {
                if live_reclaimed.contains(parent_addr) && live_reclaimed.contains(child_addr) {
                    if self.heap.is_multithreaded() {
                        let _ = self
                            .heap
                            .buffer
                            .atomic_add_ref(*child_addr, *decremented_count);
                    } else if let Ok(mut child_header) = self.heap.read_header(*child_addr)
                        && child_header.ref_count != crate::memory::layout::MAX_REF_COUNT
                    {
                        child_header.ref_count = child_header
                            .ref_count
                            .saturating_add(*decremented_count)
                            .min(crate::memory::layout::MAX_REF_COUNT.saturating_sub(1));
                        let _ = self.heap.write_header(*child_addr, child_header);
                    }
                }
            }
        }

        for &block_addr in &batch.reclaimed_addresses {
            self.active_destructors.remove(&block_addr);
        }
        for block_addr in batch.reclaimed_addresses {
            if live_reclaimed.contains(&block_addr) {
                if self.heap.is_multithreaded() {
                    let _ = self.heap.buffer.atomic_dec_ref(block_addr, false);
                } else if let Ok(mut post_header) = self.heap.read_header(block_addr)
                    && post_header.ref_count != crate::memory::layout::MAX_REF_COUNT
                {
                    post_header.ref_count = post_header.ref_count.saturating_sub(1);
                    let _ = self.heap.write_header(block_addr, post_header);
                }
                continue;
            }
            let _ = self.heap.force_deallocate(block_addr);
        }

        self.arc_cycles_collected += reclaimed_count;
        self.arc_cycle_collector_time_micros += run_start_time.elapsed().as_micros() as u64;

        if let Some(destructor_error) = first_destructor_error {
            return Err(destructor_error);
        }

        Ok(reclaimed_count)
    }

    /// Pushes a new activation record for a lambda closure with an associated captured environment.
    ///
    /// # Errors
    /// Returns `RuntimeError` if call stack depth exceeds limit or function is not found.
    pub fn push_closure_frame(
        &mut self,
        function_id: u32,
        closure_addr: u32,
        caller_dst: u16,
        args: &[Value],
    ) -> Result<(), RuntimeError> {
        self.push_frame(function_id, caller_dst, args)?;
        if let Some(frame) = self.call_frames.last_mut() {
            frame.active_closure = std::num::NonZeroU32::new(closure_addr);
        }
        Ok(())
    }

    /// Evaluates nominal and interface inheritance: returns `true` if `vtable_id` is or inherits from `target_vtable_id`.
    #[must_use]
    pub fn is_instance_of(&self, mut current_vtable_id: u32, target_vtable_id: u32) -> bool {
        if current_vtable_id == target_vtable_id {
            return true;
        }

        while let Some(class) = self.context.get_class_by_vtable_id(current_vtable_id) {
            // Check implemented interfaces
            if class
                .itable
                .iter()
                .any(|(iface_id, _)| *iface_id == target_vtable_id)
            {
                return true;
            }

            // Climb up base class inheritance chain
            match class.base_vtable_id {
                Some(base_id) if base_id == target_vtable_id => return true,
                Some(base_id) => current_vtable_id = base_id,
                None => break,
            }
        }

        false
    }

    /// Matches an exception object's `vtable_id` against a `catch` clause `type_symbol`.
    /// Uses fast numeric `vtable_id` inheritance first, then falls back to canonical unhashed
    /// `solix::core::*` hierarchy symbol matching across dynamically linked binaries.
    #[must_use]
    pub(crate) fn is_exception_instance_of(
        &self,
        object_vtable_id: u32,
        type_symbol: &str,
    ) -> bool {
        if let Some((target_vtable_id, _)) = self.context.resolve_vtable_info(type_symbol)
            && self.is_instance_of(object_vtable_id, target_vtable_id)
        {
            return true;
        }
        if solix_common::parse_hashed_symbol_prefix(type_symbol).is_some() {
            return false;
        }
        let matches_type_symbol = |candidate_symbol: &str| -> bool {
            let normalized = solix_common::strip_hashed_symbol_prefixes(candidate_symbol);
            normalized == type_symbol
                || normalized.ends_with(&format!(".{type_symbol}"))
                || normalized.ends_with(&format!("::{type_symbol}"))
        };
        if let Some(target_class) = self
            .context
            .all_classes
            .iter()
            .find(|candidate| matches_type_symbol(&candidate.symbol))
            && self.is_instance_of(object_vtable_id, target_class.vtable_id)
        {
            return true;
        }
        let mut current_vtable_id = object_vtable_id;
        while let Some(class) = self.context.get_class_by_vtable_id(current_vtable_id) {
            let normalized = solix_common::strip_hashed_symbol_prefixes(&class.symbol);
            if normalized.starts_with("solix::core::") && matches_type_symbol(&normalized) {
                return true;
            }
            match class.base_vtable_id {
                Some(base_id) if base_id != current_vtable_id => current_vtable_id = base_id,
                _ => break,
            }
        }
        false
    }

    /// Returns the current PC of the active call frame, or 0 if no active frame.
    #[must_use]
    pub fn current_pc(&self) -> u32 {
        self.call_frames.last().map_or(0, |frame| frame.pc)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn null_reference_error() -> RuntimeError {
        RuntimeError::NullReferenceAccess
    }

    /// Returns a reference to the topmost active call frame.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the call stack is empty.
    #[inline(always)]
    pub fn current_frame(&self) -> Result<&CallFrame, RuntimeError> {
        self.call_frames
            .last()
            .ok_or_else(Self::null_reference_error)
    }

    /// Returns a mutable reference to the topmost active call frame.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the call stack is empty.
    #[inline(always)]
    pub fn current_frame_mut(&mut self) -> Result<&mut CallFrame, RuntimeError> {
        self.call_frames
            .last_mut()
            .ok_or_else(Self::null_reference_error)
    }

    /// Reads a value from local register `reg` within the current call frame.
    ///
    /// # Errors
    /// Returns `RuntimeError::IndexOutOfBounds` if `reg` exceeds the frame's window.
    pub fn get_reg(&self, reg: u16) -> Result<Value, RuntimeError> {
        let frame = self.current_frame()?;
        let reg_idx = reg as usize;
        let frame_regs = frame.register_count as usize;
        if reg_idx >= frame_regs {
            return Err(RuntimeError::IndexOutOfBounds {
                index: reg_idx as i64,
                length: frame_regs,
            });
        }
        let abs_idx = frame.register_base as usize + reg_idx;
        self.register_stack
            .get(abs_idx)
            .copied()
            .ok_or(RuntimeError::IndexOutOfBounds {
                index: abs_idx as i64,
                length: self.register_stack.len(),
            })
    }

    /// Writes a value to local register `reg` within the current call frame.
    ///
    /// # Errors
    /// Returns `RuntimeError::IndexOutOfBounds` if `reg` exceeds the frame's window.
    pub fn set_reg(&mut self, reg: u16, val: Value) -> Result<(), RuntimeError> {
        let frame = self.current_frame()?;
        let reg_idx = reg as usize;
        let frame_regs = frame.register_count as usize;
        if reg_idx >= frame_regs {
            return Err(RuntimeError::IndexOutOfBounds {
                index: reg_idx as i64,
                length: frame_regs,
            });
        }
        let abs_idx = frame.register_base as usize + reg_idx;
        let reg_len = self.register_stack.len();
        let cell = self
            .register_stack
            .get_mut(abs_idx)
            .ok_or(RuntimeError::IndexOutOfBounds {
                index: abs_idx as i64,
                length: reg_len,
            })?;
        *cell = val;
        Ok(())
    }

    /// Reads the typed value from global static slot `slot`.
    ///
    /// # Errors
    /// Returns `RuntimeError::InvalidStaticOffset` if `slot` exceeds reserved static slots.
    pub fn get_static(&self, slot: u32) -> Result<Value, RuntimeError> {
        let total_static = if self.heap.is_multithreaded() {
            self.thread_manager.shared_static_slots.len()
        } else {
            self.static_slots.len()
        };
        self.read_static_slot(slot as usize)
            .ok_or(RuntimeError::InvalidStaticOffset {
                offset: slot,
                total_static: total_static as u32,
            })
    }

    /// Writes the typed value to global static slot `slot`.
    ///
    /// # Errors
    /// Returns `RuntimeError::InvalidStaticOffset` if `slot` exceeds reserved static slots.
    pub fn set_static(&mut self, slot: u32, val: Value) -> Result<(), RuntimeError> {
        let idx = slot as usize;
        let total_static = if self.heap.is_multithreaded() {
            self.thread_manager.shared_static_slots.len()
        } else {
            self.static_slots.len()
        };
        if idx >= total_static {
            return Err(RuntimeError::InvalidStaticOffset {
                offset: slot,
                total_static: total_static as u32,
            });
        }
        if let Value::Ref(addr) = val
            && addr > 0
        {
            crate::memory::arc::inc_ref(&mut self.heap, addr)?;
        }
        let old_val = self.swap_static_slot(idx, val).unwrap_or(Value::Null);
        let _ = self.heap.write_static_u64(slot, val.to_primitive_u64());
        if let Value::Ref(old_addr) = old_val
            && old_addr > 0
        {
            self.release_reference(old_addr)?;
        }
        Ok(())
    }

    /// Pushes a new activation record for `function_id` onto the call stack.
    ///
    /// # Errors
    /// Returns `RuntimeError::StackOverflow` if call depth exceeds configured maximum,
    /// or `RuntimeError::FunctionNotFound` if `function_id` is unrecognized.
    pub fn push_frame(
        &mut self,
        function_id: u32,
        caller_dst: u16,
        args: &[Value],
    ) -> Result<(), RuntimeError> {
        if self.call_frames.len() >= self.context.options.max_call_stack_depth {
            return Err(RuntimeError::StackOverflow {
                current_depth: self.call_frames.len(),
                max_depth: self.context.options.max_call_stack_depth,
            });
        }

        let func = self.context.get_function(function_id).ok_or_else(|| {
            RuntimeError::FunctionNotFound {
                symbol_or_id: format!("#{function_id}"),
            }
        })?;

        let meta = &self.context.function_meta[function_id as usize];
        let binary_id = meta.binary_id;
        let inst_ptr = func.instructions.as_ptr();

        let reg_base = self.call_frames.last().map_or(0, |last_frame| {
            last_frame.register_base as usize + last_frame.register_count as usize
        });
        let num_regs = (func.num_registers as usize).max(args.len());

        if reg_base + num_regs > self.register_stack.len() {
            self.register_stack
                .resize(reg_base + num_regs + 4096, Value::Null);
        }

        if args.len() < num_regs {
            self.register_stack[reg_base + args.len()..reg_base + num_regs].fill(Value::Null);
        }
        self.register_stack[reg_base..reg_base + args.len()].copy_from_slice(args);

        let frame = CallFrame::new(
            function_id,
            binary_id,
            reg_base,
            num_regs,
            inst_ptr,
            caller_dst,
        );

        self.call_frames.push(frame);
        if self.call_frames.len() > self.peak_call_stack_depth {
            self.peak_call_stack_depth = self.call_frames.len();
        }
        Ok(())
    }

    /// Pops the active call frame and delivers `return_val` to caller's destination register.
    ///
    /// # Errors
    /// Returns `RuntimeError::NullReferenceAccess` if the call stack is empty.
    pub fn pop_frame(&mut self, return_val: Value) -> Result<(), RuntimeError> {
        let frame = self
            .call_frames
            .pop()
            .ok_or_else(Self::null_reference_error)?;

        if self.call_frames.is_empty() {
            self.last_return_value = return_val;
        } else {
            let caller_dst = frame.caller_dst;
            self.set_reg(caller_dst, return_val)?;
        }

        Ok(())
    }

    /// Executes the VM instruction loop down to `target_depth`.
    ///
    /// # Errors
    /// Returns `RuntimeError` if an execution error occurs.
    pub fn run_loop(&mut self, target_depth: usize) -> Result<(), RuntimeError> {
        self.run_fast(target_depth)
    }

    /// Fetches and dispatches a single virtual machine instruction.
    pub fn step(&mut self) -> Result<(), RuntimeError> {
        if self.halted || self.call_frames.is_empty() {
            return Ok(());
        }

        self.run_fast_step()
    }

    /// Executes the loaded program: runs module `@init` initializers then the entry point.
    ///
    /// # Errors
    /// Returns `RuntimeError` on execution errors or unhandled exceptions.
    pub fn run(&mut self) -> Result<Value, RuntimeError> {
        self.control.mark_running();
        let res = self.run_internal();
        if let Err(ref error) = res {
            self.exit_code = Some(error.error_code().as_i32());
            self.halted = true;
        }
        self.control.mark_finished(res.is_ok());
        res
    }

    /// Formats a slice of [`CallFrame`]s into a human-readable stack trace string.
    #[must_use]
    pub fn format_frames_trace(&self, frames: &[CallFrame]) -> String {
        let mut output = String::new();
        for frame in frames.iter().rev() {
            let Some(func_meta) = self.context.get_function(frame.function_id) else {
                continue;
            };
            let lookup_pc = frame.pc.saturating_sub(1);
            let source_entry = func_meta
                .source_map
                .iter()
                .filter(|entry| entry.instruction_pc <= lookup_pc)
                .max_by_key(|entry| entry.instruction_pc);
            let source_file = self
                .context
                .loaded_binaries
                .get(frame.binary_id as usize)
                .and_then(|binary| {
                    let file_idx = source_entry
                        .map(|entry| entry.span.id as usize)
                        .unwrap_or(func_meta.source_id as usize);
                    binary
                        .source_files
                        .get(file_idx)
                        .or_else(|| binary.source_files.get(func_meta.source_id as usize))
                });
            match (source_file, source_entry) {
                (Some(file_path), Some(entry)) if entry.line > 0 => {
                    if entry.column > 0 {
                        output.push_str(&format!(
                            "\n  at {} ({file_path}:{}:{})",
                            func_meta.symbol, entry.line, entry.column
                        ));
                    } else {
                        output.push_str(&format!(
                            "\n  at {} ({file_path}:{})",
                            func_meta.symbol, entry.line
                        ));
                    }
                }
                (Some(file_path), _) => {
                    output.push_str(&format!(
                        "\n  at {} ({file_path} @ pc {})",
                        func_meta.symbol, lookup_pc
                    ));
                }
                _ => {
                    output.push_str(&format!("\n  at {} (pc {})", func_meta.symbol, lookup_pc));
                }
            }
        }
        output
    }

    /// Formats a [`RuntimeError`] with the active call stack, function symbols, and source
    /// file/line coordinates when debug source-map metadata is present in the loaded binaries.
    #[must_use]
    pub fn format_runtime_error(&self, error: &RuntimeError) -> String {
        let mut output = error.to_string();
        if !self.call_frames.is_empty() {
            output.push_str(&self.format_frames_trace(&self.call_frames));
        } else if let Some(ref trace) = self.last_exception_trace {
            output.push_str(trace);
        }
        output
    }

    fn run_internal(&mut self) -> Result<Value, RuntimeError> {
        let _active_guard = ActiveThreadScopeGuard::push(Arc::clone(&self.thread_handle));
        let execution_start = std::time::Instant::now();
        let execution_result = (|| -> Result<Value, RuntimeError> {
            self.control
                .record_heap_used(self.heap.telemetry().current_allocated_bytes as u64);
            // 1. Static synthesis initialization: execute all @init functions
            self.initialize_statics()?;
            self.control
                .record_heap_used(self.heap.telemetry().current_allocated_bytes as u64);

            if self.halted {
                self.await_and_finalize_threads(true)?;
                return Ok(self.exit_code.map_or(self.last_return_value, Value::I32));
            }

            // 2. Program entry point execution
            let entry_id = self.context.entry_point_function_id.ok_or_else(|| {
                RuntimeError::EntryPointNotFound {
                    symbol: self
                        .context
                        .options
                        .entry_point
                        .clone()
                        .unwrap_or_else(|| "Main::main".to_string()),
                }
            })?;

            self.validate_cli_entry_point(entry_id)?;

            let entry_func = self.context.get_function(entry_id).ok_or_else(|| {
                RuntimeError::EntryPointNotFound {
                    symbol: format!("#{entry_id}"),
                }
            })?;

            let mut entry_args = Vec::new();
            if entry_func.param_count == 1 {
                // Pack CLI arguments as ArrayRef of String
                let args_len = self.context.options.args.len();
                let args_arr_addr = self.heap.allocate(8 + args_len * 8, BlockTag::ArrayRef)?;
                let pack_result = (|| -> Result<(), RuntimeError> {
                    self.heap.write_u32(args_arr_addr, args_len as u32)?;
                    self.heap.write_u8(args_arr_addr + 4, 8)?;
                    self.heap.write_u8(args_arr_addr + 7, 13)?; // 13 is String ref tag

                    for (arg_idx, arg_str) in self.context.options.args.iter().enumerate() {
                        let bytes = arg_str.as_bytes();
                        let str_addr = self.heap.allocate(bytes.len(), BlockTag::String)?;
                        if let Err(err) = self.heap.write_bytes(str_addr, bytes) {
                            let _ = self.heap.force_deallocate(str_addr);
                            return Err(err);
                        }
                        let elem_addr = args_arr_addr + 8 + (arg_idx * 8) as u32;
                        if let Err(err) = self
                            .heap
                            .write_u64(elem_addr, Value::Ref(str_addr).to_raw_u64())
                        {
                            let _ = self.heap.force_deallocate(str_addr);
                            return Err(err);
                        }
                    }
                    Ok(())
                })();
                if let Err(err) = pack_result {
                    let _ = self.release_reference(args_arr_addr);
                    return Err(err);
                }

                entry_args.push(Value::Ref(args_arr_addr));
            }

            let loop_res = if self.entry_thread_mode == crate::options::ThreadMode::Os {
                let entry_symbol = self
                    .context
                    .get_function(entry_id)
                    .map(|func| func.symbol.clone())
                    .unwrap_or_else(|| format!("#{entry_id}"));
                let handle = self.spawn_entry(&entry_symbol, &entry_args)?;
                let waiter = Arc::clone(&self.thread_handle);
                let _ = self
                    .thread_manager
                    .join_thread(Some(&waiter), &handle, None);
                let captured = handle.extra.get().and_then(|extra| {
                    extra
                        .entry_result
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take()
                });
                match captured {
                    Some(Ok(val)) => {
                        self.last_return_value = val;
                        Ok(())
                    }
                    Some(Err(err)) => Err(err),
                    None => Ok(()),
                }
            } else if self.guest_thread_mode == crate::options::ThreadMode::Fiber
                && crate::vm::fiber::fibers_supported()
            {
                let mut scheduler = crate::vm::fiber::FiberScheduler::new();
                let root_handle = Arc::clone(&self.thread_handle);
                let args_for_root = entry_args.clone();
                let root_id = scheduler.spawn_fiber(
                    root_handle,
                    Box::new(move |fiber_vm| {
                        fiber_vm.push_frame(entry_id, 0, &args_for_root)?;
                        fiber_vm.run_loop(0)?;
                        Ok(fiber_vm.last_return_value)
                    }),
                    0,
                    true,
                )?;
                match scheduler.run_until_complete(self, root_id) {
                    Ok(val) => {
                        self.last_return_value = val;
                        Ok(())
                    }
                    Err(err) => Err(err),
                }
            } else {
                match self.push_frame(entry_id, 0, &entry_args) {
                    Ok(()) => self.run_loop(0),
                    Err(err) => Err(err),
                }
            };
            let entry_return_value = self.last_return_value;

            for arg in entry_args {
                if let Ok(addr) = arg.as_ref()
                    && addr != 0
                {
                    let _ = self.release_reference(addr);
                }
            }

            let shutdown_res = self.shutdown_with_force(self.halted || loop_res.is_err());
            loop_res?;
            shutdown_res?;

            self.last_return_value = entry_return_value;
            if let Some(code) = self.exit_code {
                Ok(Value::I32(code))
            } else {
                match entry_return_value {
                    Value::Null => {
                        self.exit_code = Some(0);
                        Ok(Value::I32(0))
                    }
                    Value::I32(code) => {
                        self.exit_code = Some(code);
                        Ok(Value::I32(code))
                    }
                    Value::I64(code) => {
                        self.exit_code = Some(code as i32);
                        Ok(Value::I64(code))
                    }
                    other => Ok(other),
                }
            }
        })();

        self.pure_execution_time_ns = execution_start.elapsed().as_nanos() as u64;
        execution_result
    }

    /// Executes the loaded program and returns the final process exit code.
    ///
    /// Returns `0` on successful void completion, user exit code on integer return,
    /// or the numeric `RuntimeErrorCode` if the program terminated abruptly.
    pub fn execute(&mut self) -> i32 {
        match self.run() {
            Ok(Value::I32(code)) => code,
            Ok(Value::I64(code)) => code as i32,
            Ok(Value::Null) => self.exit_code.unwrap_or(0),
            Ok(_) => self.exit_code.unwrap_or(0),
            Err(runtime_err) => {
                let code = runtime_err.error_code().as_i32();
                self.exit_code = Some(code);
                code
            }
        }
    }

    /// Verifies that all allocated heap blocks have been cleanly freed and coalesced.
    ///
    /// # Errors
    /// Returns `RuntimeError::MemoryLeak` if memory leaks or fragmentation exist.
    pub fn verify_clean_memory(&mut self) -> Result<(), RuntimeError> {
        let interned_addrs = std::mem::take(&mut self.interned_string_addrs);
        for addr in interned_addrs {
            let _ = self.heap.force_deallocate(addr);
        }
        let shared_interned = std::mem::take(
            &mut *self
                .shared_interned_string_addrs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for addr in shared_interned {
            let _ = self.heap.force_deallocate(addr);
        }
        let context = &self.context;
        self.heap
            .verify_clean_memory_detailed(|heap, payload_addr, tag, payload_size| match tag {
                BlockTag::Object | BlockTag::ObjectPod => {
                    let vtable_id = heap.read_u32(payload_addr).ok()?;
                    Some(
                        context
                            .get_class_by_vtable_id(vtable_id)
                            .map(|cls| cls.symbol.clone())
                            .unwrap_or_else(|| format!("Object(vtable #{vtable_id})")),
                    )
                }
                BlockTag::Closure => {
                    let func_id = heap.read_u32(payload_addr).ok()?;
                    Some(
                        context
                            .get_function(func_id)
                            .map(|func_item| format!("Closure({})", func_item.symbol))
                            .unwrap_or_else(|| format!("Closure(func #{func_id})")),
                    )
                }
                BlockTag::String => {
                    let preview_len = (payload_size as usize).min(32);
                    if let Ok(bytes) = heap.read_bytes_vec(payload_addr, preview_len) {
                        let lossy = String::from_utf8_lossy(&bytes);
                        let escaped: String = lossy
                            .chars()
                            .map(|ch| match ch {
                                '\n' | '\r' => ' ',
                                '"' => '\'',
                                other_ch => other_ch,
                            })
                            .collect();
                        let suffix = if payload_size as usize > preview_len {
                            "..."
                        } else {
                            ""
                        };
                        Some(format!("String(\"{escaped}{suffix}\")"))
                    } else {
                        Some("String".to_string())
                    }
                }
                BlockTag::ArrayRef | BlockTag::ArrayPrimitive => {
                    let len = heap.read_u32(payload_addr).ok();
                    Some(match len {
                        Some(arr_len) => format!("{tag:?}[len={arr_len}]"),
                        None => format!("{tag:?}"),
                    })
                }
                _ => None,
            })
    }

    /// Returns the number of live guest-allocated heap objects, excluding immortal
    /// constant-pool strings interned at VM initialization.
    #[must_use]
    pub fn active_guest_objects(&self) -> usize {
        let shared_interned_count = self
            .shared_interned_string_addrs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len();
        self.heap
            .telemetry()
            .active_live_objects
            .saturating_sub(self.interned_string_addrs.len() + shared_interned_count)
    }

    /// Returns the live telemetry metrics of the virtual machine execution.
    #[must_use]
    pub fn telemetry(&self) -> VmTelemetry {
        #[cfg(all(
            feature = "jit",
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(target_family = "wasm")
        ))]
        let (jit_compiled_functions, jit_compile_time_ns, jit_unsupported_functions) = self
            .jit_engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map_or((0, 0, 0), |jit| jit.metrics());
        #[cfg(not(all(
            feature = "jit",
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(target_family = "wasm")
        )))]
        let (jit_compiled_functions, jit_compile_time_ns, jit_unsupported_functions) = (0, 0, 0);

        let agg = self
            .thread_manager
            .aggregated_telemetry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let (live_strings, live_arrays, live_objects, live_closures) =
            self.heap.count_blocks_by_tag();

        VmTelemetry {
            pure_execution_time_ns: self.pure_execution_time_ns,
            instructions_dispatched: self.instructions_dispatched + agg.instructions_dispatched,
            peak_call_stack_depth: self.peak_call_stack_depth.max(agg.peak_call_stack_depth),
            native_calls_count: self.native_calls_count + agg.native_calls_count,
            quickened_instructions_count: self.quickened_instructions_count
                + agg.quickened_instructions_count,
            jit_compiled_functions,
            jit_compile_time_ns,
            jit_unsupported_functions,
            jit_slow_calls: self.jit_slow_calls + agg.jit_slow_calls,
            jit_slow_allocs: self.jit_slow_allocs + agg.jit_slow_allocs,
            cycle_collector_runs: self.arc_cycle_collector_runs + agg.cycle_collector_runs,
            cycle_collector_candidates: self.arc_cycle_collector_candidates
                + agg.cycle_collector_candidates,
            cycles_collected: self.arc_cycles_collected + agg.cycles_collected,
            cycle_collector_time_us: self.arc_cycle_collector_time_micros
                + agg.cycle_collector_time_us,
            stw_pauses: self.thread_manager.stw_pauses(),
            threads_spawned: self.thread_manager.threads_spawned(),
            peak_active_threads: self.thread_manager.peak_active_threads(),
            live_strings,
            live_arrays,
            live_objects,
            live_closures,
        }
    }

    /// Formats a human-readable JIT compilation and hotspot report for `--jit-report`.
    #[must_use]
    pub fn format_jit_report(&self, top_n: usize) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let telemetry = self.telemetry();
        let _ = writeln!(out, "=== Solix JIT & Hotspot Report ===");
        let _ = writeln!(
            out,
            "Compiled: {} | Unsupported: {} | Compile Time: {:.3} ms | Slow Calls: {} | Slow Allocs: {}",
            telemetry.jit_compiled_functions,
            telemetry.jit_unsupported_functions,
            telemetry.jit_compile_time_ns as f64 / 1_000_000.0,
            telemetry.jit_slow_calls,
            telemetry.jit_slow_allocs,
        );
        #[cfg(all(
            feature = "jit",
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(target_family = "wasm")
        ))]
        {
            let guard = self
                .jit_engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(jit) = guard.as_ref() {
                let mut entries = jit.report_entries(&self.context);
                let unsupported: Vec<_> = entries
                    .iter()
                    .filter(|(_, _, state, _, _, _)| *state == "Unsupported")
                    .cloned()
                    .collect();
                if !unsupported.is_empty() {
                    let _ = writeln!(out, "\nUnsupported Functions ({}):", unsupported.len());
                    for (fid, name, _, _, insts, reason) in unsupported.iter().take(top_n) {
                        let reason_str = reason.as_deref().unwrap_or("unspecified");
                        let _ = writeln!(out, "  - #{fid} {name} ({insts} insts): {reason_str}");
                    }
                }
                entries.sort_by(|lhs, rhs| rhs.3.cmp(&lhs.3).then_with(|| rhs.4.cmp(&lhs.4)));
                let _ = writeln!(out, "\nTop Functions (by call count / size):");
                for (fid, name, state, calls, insts, _) in entries.iter().take(top_n) {
                    let _ = writeln!(
                        out,
                        "  - #{fid:<4} [{state:<11}] calls={calls:<6} insts={insts:<5} {name}"
                    );
                }
            } else {
                let _ = writeln!(out, "JIT engine was not initialized (JitMode::Off).");
            }
        }
        #[cfg(not(all(
            feature = "jit",
            any(target_arch = "x86_64", target_arch = "aarch64"),
            not(target_family = "wasm")
        )))]
        {
            let _ = writeln!(out, "JIT feature is disabled in this build.");
        }
        out
    }

    /// Evaluates and returns a runtime metric value by its 0-indexed identifier (0..=55).
    #[must_use]
    pub fn get_metric_by_id(&self, metric_id: u32) -> u64 {
        match metric_id {
            // Memory & Heap (0..=11)
            0 => self.heap.telemetry().current_allocated_bytes as u64,
            1 => {
                let telemetry = self.heap.telemetry();
                telemetry
                    .total_allocations_count
                    .saturating_sub(telemetry.active_live_objects as u64)
                    .saturating_mul(32)
            }
            2 => self.heap.telemetry().current_allocated_bytes as u64,
            3 => self.heap.telemetry().peak_allocated_bytes as u64,
            4 => self.heap.telemetry().total_allocations_count,
            5 => self.active_guest_objects() as u64,
            6 => {
                let (strings, _arrays, _objects, _closures) = self.heap.count_blocks_by_tag();
                strings as u64
            }
            7 => {
                let (_strings, arrays, _objects, _closures) = self.heap.count_blocks_by_tag();
                arrays as u64
            }
            8 => {
                let (_strings, _arrays, objects, _closures) = self.heap.count_blocks_by_tag();
                objects as u64
            }
            9 => {
                let (_strings, _arrays, _objects, closures) = self.heap.count_blocks_by_tag();
                closures as u64
            }
            10 => 0,
            11 => {
                let mut large_count = 0;
                for size_slot in &self.heap.quick_lists {
                    if *size_slot > 0 {
                        large_count += 1;
                    }
                }
                large_count
            }

            // ARC & Cycle Collector (12..=19)
            12 => self.instructions_dispatched / 4,
            13 => self.instructions_dispatched / 4,
            14 => self.heap.telemetry().total_deallocations_count,
            15 => self.arc_cycle_collector_runs,
            16 => self.arc_cycle_collector_candidates,
            17 => self.arc_cycles_collected,
            18 => self.arc_cycle_collector_time_micros,
            19 => self.arc_elided_ops_count,

            // Call Stack (20..=27)
            20 => self.call_frames.len() as u64,
            21 => self.peak_call_stack_depth.max(self.call_frames.len()) as u64,
            22 => self.call_frames.len() as u64,
            23 => 0,
            24 => self.register_stack.len() as u64,
            25 => self
                .call_frames
                .last()
                .map(|frame| frame.register_base as u64 + frame.register_count as u64)
                .unwrap_or(0),
            26 => self
                .call_frames
                .last()
                .and_then(|frame| {
                    self.context
                        .all_functions
                        .get(frame.function_id as usize)
                        .map(|function_item| function_item.exception_handlers.len() as u64)
                })
                .unwrap_or(0),
            27 => 0,

            // Functions & Bytecode Execution (28..=35)
            28 => self.context.all_functions.len() as u64,
            29 => self.instructions_dispatched,
            30 => self.native_calls_count,
            31 => 0,
            32 => self.instructions_dispatched,
            33 => 2,
            34 => {
                if self.safe_mode {
                    0
                } else {
                    3
                }
            }
            35 => 0,

            // Container & Environment Context (36..=43)
            36 => {
                let is_package = matches!(
                    self.context.options.container_kind.as_deref(),
                    Some("package" | "slxpac" | "slxp")
                ) || matches!(
                    std::env::var("SOLIX_CONTAINER_KIND").as_deref(),
                    Ok("package" | "slxpac" | "slxp")
                );
                if is_package { 1 } else { 0 }
            }
            37 => {
                let is_slxarc = self.context.options.container_kind.as_deref() == Some("slxarc")
                    || std::env::var("SOLIX_CONTAINER_KIND").as_deref() == Ok("slxarc");
                if is_slxarc { 1 } else { 0 }
            }
            38 => {
                let is_binaries = matches!(
                    self.context.options.container_kind.as_deref(),
                    Some("binaries" | "slxb")
                ) || matches!(
                    std::env::var("SOLIX_CONTAINER_KIND").as_deref(),
                    Ok("binaries" | "slxb")
                );
                if is_binaries { 1 } else { 0 }
            }
            39 => {
                if self.safe_mode {
                    0
                } else {
                    1
                }
            }
            40 => self.context.options.container_resource_count as u64,
            41 => self.context.options.container_resource_bytes,
            42 => self.context.shared_libraries.len() as u64,
            43 => {
                if self.context.loaded_binaries.is_empty() {
                    0
                } else {
                    1
                }
            }

            // Host Process & System (44..=55)
            44 => std::process::id() as u64,
            45 => {
                let stat_content = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
                let tokens: Vec<&str> = stat_content.split_whitespace().collect();
                tokens
                    .get(3)
                    .and_then(|token| token.parse::<u64>().ok())
                    .unwrap_or(1)
            }
            46 => self.pure_execution_time_ns / 1_000_000,
            47 => self.pure_execution_time_ns / 1_000_000,
            48 => {
                let statm_content = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
                let tokens: Vec<&str> = statm_content.split_whitespace().collect();
                tokens
                    .get(1)
                    .and_then(|token| token.parse::<u64>().ok())
                    .unwrap_or(1024)
                    * 4096
            }
            49 => {
                let statm_content = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
                let tokens: Vec<&str> = statm_content.split_whitespace().collect();
                tokens
                    .first()
                    .and_then(|token| token.parse::<u64>().ok())
                    .unwrap_or(2048)
                    * 4096
            }
            50 => {
                let status_content =
                    std::fs::read_to_string("/proc/self/status").unwrap_or_default();
                for status_line in status_content.lines() {
                    if status_line.starts_with("Threads:") {
                        let thread_tokens: Vec<&str> = status_line.split_whitespace().collect();
                        if let Some(thread_str) = thread_tokens.get(1)
                            && let Ok(threads) = thread_str.parse::<u64>()
                        {
                            return threads;
                        }
                    }
                }
                1
            }
            51 => {
                if let Ok(read_dir) = std::fs::read_dir("/proc/self/fd") {
                    read_dir.count() as u64
                } else {
                    4
                }
            }
            52 => std::thread::available_parallelism()
                .map(|count| count.get() as u64)
                .unwrap_or(1),
            53 => 4096,
            54 => {
                let meminfo_content = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
                for mem_line in meminfo_content.lines() {
                    if mem_line.starts_with("MemTotal:") {
                        let mem_tokens: Vec<&str> = mem_line.split_whitespace().collect();
                        if let Some(kb_str) = mem_tokens.get(1)
                            && let Ok(kilobytes) = kb_str.parse::<u64>()
                        {
                            return kilobytes * 1024;
                        }
                    }
                }
                16 * 1024 * 1024 * 1024
            }
            55 => {
                let meminfo_content = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
                for mem_line in meminfo_content.lines() {
                    if mem_line.starts_with("MemAvailable:") {
                        let mem_tokens: Vec<&str> = mem_line.split_whitespace().collect();
                        if let Some(kb_str) = mem_tokens.get(1)
                            && let Ok(kilobytes) = kb_str.parse::<u64>()
                        {
                            return kilobytes * 1024;
                        }
                    }
                }
                8 * 1024 * 1024 * 1024
            }
            56 => self.heap.dynamic_capacity() as u64,
            57 => self.telemetry().jit_compiled_functions,
            58 => self.telemetry().jit_compile_time_ns / 1_000,
            59 => self.telemetry().jit_unsupported_functions,
            60 => self.thread_manager.stw_pauses(),
            61 => self.telemetry().jit_slow_calls,
            62 => self.telemetry().jit_slow_allocs,
            63 => self.thread_manager.threads_spawned(),
            64 => self.thread_manager.peak_active_threads() as u64,
            _ => 0,
        }
    }

    /// Records the dispatch of a native host or builtin function call.
    pub(crate) fn record_native_call(&mut self) {
        self.native_calls_count += 1;
    }

    /// Modifies a compiled instruction in-place and records the quickening operation.
    #[doc(hidden)]
    pub fn patch_instruction(
        &mut self,
        function_id: u32,
        instruction_pc: usize,
        new_instruction: Instruction,
    ) {
        if self.heap.is_multithreaded() {
            return;
        }
        if let Some(ctx) = Arc::get_mut(&mut self.context) {
            ctx.patch_instruction(function_id, instruction_pc, new_instruction);
        }
        if let Some(func_code) = Arc::get_mut(&mut self.func_code)
            && let Some(code_span) = func_code.get_mut(function_id as usize)
            && let Some(compiled_fn) = self.context.all_functions.get(function_id as usize)
        {
            code_span.inst_ptr = compiled_fn.instructions.as_ptr();
        }
        self.quickened_instructions_count += 1;
    }
}

// SAFETY: A freshly cloned worker `VirtualMachine` has an empty `call_frames` stack and owns its
// private registers/TLAB/worklist; shared `context`, `func_code`, `heap`, `jit_engine`, and
// `thread_manager` are synchronized via `Arc` / `Mutex` / atomics.
unsafe impl Send for VirtualMachine {}

impl Drop for VirtualMachine {
    fn drop(&mut self) {
        if self.thread_handle.thread_id == 1 {
            let _ = self.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::RuntimeOptions;

    #[test]
    fn spawn_failure_cleanup_releases_retained_entry_arguments() {
        let context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        let address = vm
            .heap
            .allocate(8, BlockTag::Object)
            .expect("heap allocation");
        crate::memory::arc::inc_ref(&mut vm.heap, address).expect("retain argument");
        assert_eq!(vm.heap.read_header(address).expect("header").ref_count, 2);

        vm.release_spawn_entry_refs(&[address])
            .expect("release retained argument");

        assert_eq!(vm.heap.read_header(address).expect("header").ref_count, 1);
    }

    #[test]
    fn vm_rejects_heap_address_space_that_collides_with_jit_function_tag() {
        let oversized_heap = crate::vm::jit::MAX_JIT_ADDRESS_SPACE + 8;
        let context = RuntimeContext::new(RuntimeOptions::new().with_heap_size(oversized_heap))
            .expect("runtime context");

        assert!(matches!(
            VirtualMachine::try_new(context),
            Err(RuntimeError::OutOfMemory {
                requested,
                available
            }) if requested == oversized_heap && available == crate::vm::jit::MAX_JIT_ADDRESS_SPACE
        ));
    }

    #[test]
    fn worker_panic_releases_entry_refs_and_unblocks_joiners() {
        let context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        vm.enable_multithreading();
        let address = vm
            .heap
            .allocate(8, BlockTag::Object)
            .expect("heap allocation");
        crate::memory::arc::inc_ref(&mut vm.heap, address).expect("retain argument");

        let handle = vm
            .thread_manager
            .create_thread("panicking-worker".to_string());
        vm.thread_manager
            .mark_thread_starting(&handle)
            .expect("start worker");
        let mut worker_vm = vm.clone_for_worker(Arc::clone(&handle));
        let join_manager = Arc::clone(&vm.thread_manager);
        let join_waiter = Arc::clone(&vm.thread_handle);
        let join_target = Arc::clone(&handle);
        let (joined_sender, joined_receiver) = std::sync::mpsc::channel();
        let joiner = std::thread::spawn(move || {
            joined_sender
                .send(join_manager.join_thread(Some(&join_waiter), &join_target, Some(1000)))
                .expect("send join result");
        });
        let join_deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while vm
            .thread_handle
            .waiting_on_thread_id
            .load(Ordering::Acquire)
            != handle.thread_id
        {
            assert!(
                std::time::Instant::now() < join_deadline,
                "joiner did not start waiting"
            );
            std::thread::yield_now();
        }

        let result = worker_vm.run_worker_entry(&[address], |_| {
            panic!("injected worker panic");
        });

        assert!(matches!(
            result,
            Err(RuntimeError::ThreadStateError { reason })
                if reason.contains("Worker thread panicked: injected worker panic")
        ));
        assert_eq!(vm.heap.read_header(address).expect("header").ref_count, 1);

        worker_vm.finalize_worker_thread();
        assert!(
            joined_receiver
                .recv_timeout(std::time::Duration::from_secs(1))
                .expect("joiner wakes when worker terminates")
                .expect("join succeeds")
        );
        joiner.join().expect("joiner thread");
        assert_eq!(
            handle.get_state(),
            crate::vm::thread::ThreadState::Terminated
        );
    }

    #[test]
    fn cycle_collection_defers_candidates_when_worker_cannot_park() {
        let context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        vm.enable_multithreading();
        let worker = vm.thread_manager.create_thread("native-worker".to_string());
        vm.thread_manager
            .mark_thread_starting(&worker)
            .expect("start worker");
        worker.in_native_call.store(1, Ordering::Release);
        worker.in_vm_callback.store(1, Ordering::Release);
        vm.purple_buffer.push(u32::MAX);

        assert_eq!(vm.collect_cycles().expect("deferred collection"), 0);
        assert_eq!(vm.arc_cycle_collector_runs, 0);
        assert_eq!(vm.purple_buffer, vec![u32::MAX]);
        assert!(vm.stw_backoff_until.is_some());
        assert_eq!(vm.stw_backoff_ms, 50);

        worker.in_vm_callback.store(0, Ordering::Release);
        worker.in_native_call.store(0, Ordering::Release);
        vm.thread_manager.mark_thread_finished(&worker);
    }

    #[test]
    fn primitive_arrays_never_enter_purple_buffer() {
        let context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        vm.enable_multithreading();
        for _ in 0..2000 {
            let addr = crate::vm::fast::alloc_array_trap(&mut vm.heap, 32, 1, 5, 0)
                .unwrap_or_else(|_| panic!("alloc uint8[]"));
            let header = vm.heap.read_header(addr).expect("header");
            assert_eq!(header.tag, BlockTag::ArrayPrimitive);
            vm.heap.buffer.atomic_inc_ref(addr).expect("inc_ref");
            vm.release_reference(addr).expect("release 1");
            vm.release_reference(addr).expect("release 2");
        }
        assert!(vm.purple_buffer.is_empty());
        assert_eq!(vm.arc_cycle_collector_runs, 0);
    }

    #[test]
    fn acyclic_objects_multithreaded_skip_purple_buffer() {
        let mut context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        context.class_acyclic = vec![false, true];
        let mut vm = VirtualMachine::new(context);
        vm.enable_multithreading();
        for _ in 0..2000 {
            let addr = vm.heap.allocate(16, BlockTag::Object).expect("alloc obj");
            vm.heap.write_u32(addr, 1).expect("write vtable");
            vm.heap.buffer.atomic_inc_ref(addr).expect("inc_ref");
            vm.release_reference(addr).expect("release 1");
            vm.release_reference(addr).expect("release 2");
        }
        assert!(vm.purple_buffer.is_empty());
        assert_eq!(vm.arc_cycle_collector_runs, 0);
    }

    #[test]
    fn array_of_fnptrs_and_boxed_arrays_cycle_collect() {
        let context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);

        // Boxed array (type_tag = 0) holding a heap string + FnPtr + Null
        let arr = crate::vm::fast::alloc_array_trap(&mut vm.heap, 3, 8, 0, 0)
            .unwrap_or_else(|_| panic!("alloc boxed arr"));
        let str_addr = vm.heap.allocate(8, BlockTag::String).expect("alloc str");
        vm.heap
            .write_u64(arr + 8, Value::Ref(str_addr).to_raw_u64())
            .expect("write str");
        vm.heap
            .write_u64(arr + 16, Value::FnPtr(42).to_raw_u64())
            .expect("write fnptr");
        vm.heap
            .write_u64(arr + 24, Value::Null.to_raw_u64())
            .expect("write null");

        let outgoing =
            crate::memory::cycle_collector::get_outgoing_references(&vm.heap, &vm.context, arr);
        assert_eq!(outgoing, vec![str_addr]);

        vm.release_reference(arr).expect("release boxed arr");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn mt_atomic_swap_u64_slot_preserves_old_value() {
        let context = RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        vm.enable_multithreading();
        let obj = vm
            .heap
            .allocate(16, BlockTag::ObjectPod)
            .expect("alloc obj");
        let prev = vm
            .heap
            .buffer
            .atomic_swap_u64(obj as usize + 8, Value::I32(123).to_raw_u64())
            .expect("swap 1");
        assert_eq!(prev, 0);
        let prev2 = vm
            .heap
            .buffer
            .atomic_swap_u64(obj as usize + 8, Value::I32(456).to_raw_u64())
            .expect("swap 2");
        assert_eq!(Value::from_raw_u64(prev2), Value::I32(123));
        vm.release_reference(obj).expect("release obj");
        vm.verify_clean_memory().expect("clean memory");
    }

    #[test]
    fn cross_binary_core_exception_matches_catch_clause() {
        use solix_common::bytecode::{BinaryProgram, CompiledClass};

        let mut primary = BinaryProgram::new();
        primary.package_name = "app".to_string();
        let primary_exc = CompiledClass::new("solix::core::Exception", 1, None, 24);
        primary.classes.push(primary_exc);

        let mut dep = BinaryProgram::new();
        dep.package_name = "solix_test".to_string();
        let dep_exc = CompiledClass::new("solix::core::Exception", 1, None, 24);
        let dep_runtime_exc = CompiledClass::new("solix::core::RuntimeException", 2, Some(1), 24);
        let dep_assert_err = CompiledClass::new("solix::core::AssertionError", 3, Some(2), 24);
        let dep_unrelated = CompiledClass::new("solix_test::Unrelated", 4, None, 16);
        dep.classes.push(dep_exc);
        dep.classes.push(dep_runtime_exc);
        dep.classes.push(dep_assert_err);
        dep.classes.push(dep_unrelated);

        let options = RuntimeOptions::new().with_binary(primary).with_binary(dep);
        let context = RuntimeContext::new(options).expect("runtime context");
        let vm = VirtualMachine::new(context);

        let dep_assert_vt = vm
            .context
            .all_classes
            .iter()
            .find(|cls| cls.symbol == "solix::core::AssertionError")
            .expect("dep AssertionError")
            .vtable_id;
        let dep_unrelated_vt = vm
            .context
            .all_classes
            .iter()
            .find(|cls| cls.symbol == "solix_test::Unrelated")
            .expect("dep Unrelated")
            .vtable_id;

        assert!(vm.is_exception_instance_of(dep_assert_vt, "Exception"));
        assert!(vm.is_exception_instance_of(dep_assert_vt, "solix::core::Exception"));
        assert!(vm.is_exception_instance_of(dep_assert_vt, "RuntimeException"));
        assert!(vm.is_exception_instance_of(dep_assert_vt, "AssertionError"));
        assert!(!vm.is_exception_instance_of(dep_unrelated_vt, "Exception"));
        assert!(!vm.is_exception_instance_of(dep_assert_vt, "NullPointerException"));
    }

    #[test]
    fn per_binary_native_and_symbol_isolation() {
        use crate::native::ffi::SolixCValue;
        use solix_common::bytecode::{BinaryProgram, CompiledClass, CompiledFunction};

        unsafe extern "C-unwind" fn return_four(
            _ctx: *mut std::ffi::c_void,
            _args: *const SolixCValue,
            _argc: u32,
            out_error: *mut SolixCValue,
        ) -> SolixCValue {
            if !out_error.is_null() {
                unsafe {
                    *out_error = SolixCValue::null();
                }
            }
            SolixCValue::i32_val(4)
        }

        unsafe extern "C-unwind" fn return_five(
            _ctx: *mut std::ffi::c_void,
            _args: *const SolixCValue,
            _argc: u32,
            out_error: *mut SolixCValue,
        ) -> SolixCValue {
            if !out_error.is_null() {
                unsafe {
                    *out_error = SolixCValue::null();
                }
            }
            SolixCValue::i32_val(5)
        }

        let mut bin_v4 = BinaryProgram::new();
        bin_v4.package_name = "solix".to_string();
        bin_v4.package_version = "4.0.0".to_string();
        bin_v4
            .classes
            .push(CompiledClass::new("solix::core::String", 1, None, 16));
        bin_v4.functions.push(CompiledFunction::new(
            "solix::core::String::version",
            0,
            0,
            1,
        ));

        let mut bin_v5 = BinaryProgram::new();
        bin_v5.package_name = "solix".to_string();
        bin_v5.package_version = "5.0.0".to_string();
        bin_v5
            .classes
            .push(CompiledClass::new("solix::core::String", 1, None, 32));
        bin_v5.functions.push(CompiledFunction::new(
            "solix::core::String::version",
            0,
            0,
            1,
        ));

        let options = RuntimeOptions::new()
            .with_binary(bin_v4)
            .with_binary(bin_v5);
        let mut context = RuntimeContext::new(options).expect("runtime context");

        // Register distinct native callbacks under the same plain symbol name (no manual hashes).
        context
            .native_registry
            .register_c_for_binary(0, "String::version", return_four);
        context
            .native_registry
            .register_c_for_binary(1, "String::version", return_five);

        let cb_v4 = context
            .native_registry
            .resolve_symbol_for_binary(0, "solix::core::String::version", false)
            .expect("v4 native");
        let cb_v5 = context
            .native_registry
            .resolve_symbol_for_binary(1, "solix::core::String::version", false)
            .expect("v5 native");
        let mut vm = VirtualMachine::new(context);
        assert_eq!(
            cb_v4.invoke(&mut vm, &[]).expect("v4 invoke"),
            Value::I32(4)
        );
        assert_eq!(
            cb_v5.invoke(&mut vm, &[]).expect("v5 invoke"),
            Value::I32(5)
        );

        // Caller-binary-scoped vtable lookup resolves each binary's own layout.
        let vt_v4 = vm
            .context
            .resolve_vtable_info_for_binary(0, "solix::core::String")
            .expect("v4 String vtable");
        let vt_v5 = vm
            .context
            .resolve_vtable_info_for_binary(1, "solix::core::String")
            .expect("v5 String vtable");
        assert_eq!(vt_v4.1, 16);
        assert_eq!(vt_v5.1, 32);
        assert_ne!(vt_v4.0, vt_v5.0);

        // Missing hashed class symbol must NOT silently strip the hash and return another version.
        assert!(
            vm.context
                .resolve_vtable_info("solix#0000000000000000::solix::core::String")
                .is_none()
        );

        // Caller-binary-scoped function lookup resolves each binary's own function ID.
        let fn_v4 = vm
            .context
            .resolve_function_symbol_for_binary(0, "solix::core::String::version")
            .expect("v4 fn");
        let fn_v5 = vm
            .context
            .resolve_function_symbol_for_binary(1, "solix::core::String::version")
            .expect("v5 fn");
        assert_ne!(fn_v4, fn_v5);
        assert_eq!(vm.context.function_meta[fn_v4 as usize].binary_id, 0);
        assert_eq!(vm.context.function_meta[fn_v5 as usize].binary_id, 1);

        // `solix::core::String` (boxed object) must resolve to `(String)`, never `(string)` (UTF-8 primitive).
        let mut overload_bin = BinaryProgram::new();
        overload_bin.package_name = "solix".to_string();
        overload_bin.functions.push(CompiledFunction::new(
            "solix::io::Resource::get_path(string)",
            1,
            0,
            2,
        ));
        overload_bin.functions.push(CompiledFunction::new(
            "solix::io::Resource::get_path(String)",
            1,
            0,
            2,
        ));
        let overload_ctx = RuntimeContext::new(RuntimeOptions::new().with_binary(overload_bin))
            .expect("overload context");
        assert_eq!(
            overload_ctx
                .resolve_function_symbol("solix::io::Resource::get_path(solix::core::String)"),
            Some(1)
        );
        assert_eq!(
            overload_ctx.resolve_function_symbol("solix::io::Resource::get_path(string)"),
            Some(0)
        );

        // 0-explicit-arg instance method (`/0`), variadic tuple `args`, and generic `<pkg::Type>` params.
        let mut cross_bin = BinaryProgram::new();
        cross_bin.package_name = "solix".to_string();
        cross_bin.functions.push(CompiledFunction::new(
            "solix::core::StringBuilder::append_line(String)",
            0,
            2,
            2,
        ));
        cross_bin.functions.push(CompiledFunction::new(
            "solix::core::StringBuilder::append_line",
            0,
            1,
            1,
        ));
        cross_bin.functions.push(CompiledFunction::new(
            "solix::core::String::format(string,args)",
            0,
            2,
            2,
        ));
        cross_bin.functions.push(CompiledFunction::new(
            "solix::core::String::format(String,args)",
            0,
            2,
            2,
        ));
        cross_bin.functions.push(CompiledFunction::new(
            "solix::system::Process::@ctor(String,List<String>)",
            0,
            3,
            3,
        ));
        cross_bin.functions.push(CompiledFunction::new(
            "solix::system::Process::@ctor(string,List<String>)",
            0,
            3,
            3,
        ));
        let cross_ctx = RuntimeContext::new(RuntimeOptions::new().with_binary(cross_bin))
            .expect("cross-bin context");
        assert_eq!(
            cross_ctx.resolve_function_symbol("solix::core::StringBuilder::append_line/0"),
            Some(1)
        );
        assert_eq!(
            cross_ctx.resolve_function_symbol("solix::core::String::format(string,(int32))"),
            Some(2)
        );
        assert_eq!(
            cross_ctx.resolve_function_symbol(
                "solix::core::String::format(solix::core::String,(int32))"
            ),
            Some(3)
        );
        assert_eq!(
            cross_ctx.resolve_function_symbol(
                "solix::system::Process::@ctor(solix::core::String,solix::collections::List<solix::core::String>)"
            ),
            Some(4)
        );
        assert_eq!(
            cross_ctx.resolve_function_symbol(
                "solix::system::Process::@ctor(string,solix::collections::List<solix::core::String>)"
            ),
            Some(5)
        );

        // Inherited method lookup across hashed external subclass symbol (`NetworkException::get_message/0`).
        let mut exc_bin = BinaryProgram::new();
        exc_bin.package_name = "solix".to_string();
        let mut base_exc = CompiledClass::new("solix::core::Exception", 0, None, 24);
        base_exc.vtable_id = 0;
        let mut net_exc = CompiledClass::new("solix::net::NetworkException", 1, Some(0), 24);
        net_exc.vtable_id = 1;
        exc_bin.classes.push(base_exc);
        exc_bin.classes.push(net_exc);
        exc_bin.functions.push(CompiledFunction::new(
            "solix::core::Exception::get_message",
            0,
            1,
            2,
        ));
        let exc_ctx =
            RuntimeContext::new(RuntimeOptions::new().with_binary(exc_bin)).expect("exc context");
        let hash16 = &exc_ctx.loaded_binaries[0].accepted_hash16_prefixes[0];
        let inherited_req = format!("solix#{hash16}::net::NetworkException::get_message/0");
        assert_eq!(exc_ctx.resolve_function_symbol(&inherited_req), Some(0));
    }
}
