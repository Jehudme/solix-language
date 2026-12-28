//! VM thread registry, lifecycle state machine, deadlock detection, and two-stage cancellation.

#![forbid(unsafe_code)]

use crate::exceptions::RuntimeError;
use crate::value::Value;
use crate::vm::engine::VmTelemetry;
use crate::vm::platform_thread::{PlatformThreadHandle, current_platform_thread_handle};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicI64, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering,
};
use std::sync::{Arc, Barrier, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Safepoint flag bit: Stage 1 cooperative interrupt (`ThreadInterruptedException`) requested.
pub const BIT_STOP_INTERRUPT: u32 = 1 << 0;
/// Safepoint flag bit: Stage 2 forced uncatchable abort (`ThreadAbortError`) requested.
pub const BIT_STOP_ABORT: u32 = 1 << 1;
/// Safepoint flag bit: Stop-The-World (STW) cycle-collector pause requested.
pub const BIT_STW_PAUSE: u32 = 1 << 2;
/// Safepoint flag bit: Stage 1 `ThreadInterruptedException` has already been thrown on this thread.
pub const BIT_INTERRUPT_DELIVERED: u32 = 1 << 3;
/// Safepoint flag bit: Cooperative fiber yield requested.
pub const BIT_COOPERATIVE_YIELD: u32 = 1 << 4;
/// Safepoint flag bit: Host-side `RuntimeController::pause()` requested.
pub const BIT_HOST_PAUSE: u32 = 1 << 5;

/// Default safepoint countdown interval between atomic safepoint polls (interpreter & JIT).
pub const DEFAULT_SAFEPOINT_POLL_INTERVAL: u32 = 256;

/// Lifecycle state of a Solix VM thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ThreadState {
    New = 0,
    Running = 1,
    Sleeping = 2,
    Waiting = 3,
    Stopping = 4,
    Aborting = 5,
    Terminated = 6,
}

impl ThreadState {
    /// Decodes a `u8` ordinal into a [`ThreadState`].
    #[must_use]
    pub const fn from_u8(raw_state: u8) -> Self {
        match raw_state {
            0 => Self::New,
            1 => Self::Running,
            2 => Self::Sleeping,
            3 => Self::Waiting,
            4 => Self::Stopping,
            5 => Self::Aborting,
            _ => Self::Terminated,
        }
    }
}

/// Cross-platform thread scheduling priority levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ThreadPriority {
    Idle = 0,
    Lowest = 1,
    BelowNormal = 2,
    Normal = 3,
    AboveNormal = 4,
    Highest = 5,
    TimeCritical = 6,
}

impl ThreadPriority {
    /// Decodes a `u8` or `i32` ordinal into a [`ThreadPriority`].
    #[must_use]
    pub const fn from_i32(raw_priority: i32) -> Self {
        match raw_priority {
            0 => Self::Idle,
            1 => Self::Lowest,
            2 => Self::BelowNormal,
            3 => Self::Normal,
            4 => Self::AboveNormal,
            5 => Self::Highest,
            6 => Self::TimeCritical,
            _ => Self::Normal,
        }
    }
}

/// Global process-wide VM shutdown stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VmShutdownStage {
    Running = 0,
    Stopping = 1,
    Aborting = 2,
}

/// Recorded uncaught guest exception or forced abort on a VM thread.
#[derive(Debug, Clone)]
pub struct UncaughtExceptionRecord {
    /// Guest heap reference (`Value::Ref(addr)`) if an exception object was allocated.
    pub exception_value: Value,
    /// Human-readable message + stack trace.
    pub formatted_message: String,
}

/// Waiter entry registered by a suspended fiber on a thread handle or sync wait queue.
#[derive(Debug, Clone)]
pub struct FiberWaiter {
    /// Identifier of the suspended fiber inside its owning scheduler.
    pub fiber_id: u64,
    /// OS thread handle of the scheduler running this fiber (supports cross-OS-thread wakeups).
    pub unparker: std::thread::Thread,
    /// Lock-free wake flag checked by the scheduler when draining waiters.
    pub wake_flag: Arc<AtomicBool>,
}

/// Lazily allocated side-table on `VmThreadHandle` keeping the hot control block compact.
#[derive(Default)]
pub struct ThreadExtraState {
    /// Captured return value or error when an entrypoint executes via `entry_thread_mode == Os`.
    pub entry_result: Mutex<Option<Result<Value, RuntimeError>>>,
    /// Suspended fibers waiting for this thread/fiber to terminate.
    pub fiber_waiters: Mutex<Vec<FiberWaiter>>,
    /// OS thread running the fiber scheduler that owns this fiber handle (if any).
    pub fiber_scheduler_unparker: Mutex<Option<std::thread::Thread>>,
}

/// Internal park/wakeup coordination state protected by `park_mutex`.
#[derive(Debug, Default)]
struct ParkState {
    finished: bool,
    wake_nonce: u64,
}

/// Cache-line padded per-thread control block shared between a thread and its callers.
#[repr(align(128))]
pub struct VmThreadHandle {
    pub thread_id: u64,
    pub state: AtomicU8,
    pub safepoint_flags: AtomicU32,
    /// Configured Stage 1 -> Stage 2 safepoint tick budget (`-1` = use VM default, `0` = disabled).
    pub stop_budget_ticks: AtomicI64,
    /// Configured Stage 1 -> Stage 2 wall-clock timeout in ms (`-1` = use VM default).
    pub stop_timeout_ms: AtomicI64,
    /// Monotonic deadline in nanoseconds since `ThreadManager::vm_epoch` (`0` = unset).
    pub abort_deadline_ns: AtomicU64,
    pub is_daemon: AtomicBool,
    pub detached: AtomicBool,
    pub handle_dropped: AtomicBool,
    pub in_native_call: AtomicU32,
    pub in_vm_callback: AtomicU32,
    pub stw_parked: AtomicBool,
    pub priority: AtomicU8,
    pub stack_size_bytes: AtomicUsize,
    pub waiting_on_thread_id: AtomicU64,
    pub cpu_time_ns: AtomicI64,
    pub name: RwLock<String>,
    start_config_lock: Mutex<()>,
    park_mutex: Mutex<ParkState>,
    park_condvar: Condvar,
    pub join_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    pub uncaught_exception: Mutex<Option<UncaughtExceptionRecord>>,
    pub uncaught_handler: Mutex<Option<Value>>,
    pub retained_entry_refs: Mutex<Vec<Value>>,
    pub os_thread_handle: Mutex<Option<PlatformThreadHandle>>,
    pub parent_inline_handle: Mutex<Option<Arc<VmThreadHandle>>>,
    pub active_sync_queue: Mutex<Option<Arc<VmSyncWaitQueue>>>,
    /// Lazily allocated entry result and fiber waiter list (1 pointer when unused).
    pub extra: std::sync::OnceLock<Box<ThreadExtraState>>,
}

impl std::fmt::Debug for VmThreadHandle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VmThreadHandle")
            .field("thread_id", &self.thread_id)
            .field("state", &self.get_state())
            .field("is_daemon", &self.is_daemon.load(Ordering::Relaxed))
            .finish()
    }
}

impl VmThreadHandle {
    fn new(thread_id: u64, name: String) -> Self {
        Self {
            thread_id,
            state: AtomicU8::new(ThreadState::New as u8),
            safepoint_flags: AtomicU32::new(0),
            stop_budget_ticks: AtomicI64::new(-1),
            stop_timeout_ms: AtomicI64::new(-1),
            abort_deadline_ns: AtomicU64::new(0),
            is_daemon: AtomicBool::new(false),
            detached: AtomicBool::new(false),
            handle_dropped: AtomicBool::new(false),
            in_native_call: AtomicU32::new(0),
            in_vm_callback: AtomicU32::new(0),
            stw_parked: AtomicBool::new(false),
            priority: AtomicU8::new(ThreadPriority::Normal as u8),
            stack_size_bytes: AtomicUsize::new(0),
            waiting_on_thread_id: AtomicU64::new(0),
            cpu_time_ns: AtomicI64::new(0),
            name: RwLock::new(name),
            start_config_lock: Mutex::new(()),
            park_mutex: Mutex::new(ParkState::default()),
            park_condvar: Condvar::new(),
            join_handle: Mutex::new(None),
            uncaught_exception: Mutex::new(None),
            uncaught_handler: Mutex::new(None),
            retained_entry_refs: Mutex::new(Vec::new()),
            os_thread_handle: Mutex::new(None),
            parent_inline_handle: Mutex::new(None),
            active_sync_queue: Mutex::new(None),
            extra: std::sync::OnceLock::new(),
        }
    }

    /// Publishes the OS join handle before allowing its worker to execute.
    pub(crate) fn publish_join_handle(
        &self,
        join_handle: std::thread::JoinHandle<()>,
        start_gate: &Barrier,
    ) {
        let mut published = self
            .join_handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.detached.load(Ordering::Acquire) {
            drop(join_handle);
        } else {
            *published = Some(join_handle);
        }
        start_gate.wait();
    }

    pub(crate) fn new_detached_placeholder() -> Self {
        Self::new(0, String::new())
    }

    pub(crate) fn extra_state(&self) -> &ThreadExtraState {
        self.extra
            .get_or_init(|| Box::new(ThreadExtraState::default()))
    }

    pub(crate) fn set_fiber_scheduler_unparker(&self, unparker: std::thread::Thread) {
        *self
            .extra_state()
            .fiber_scheduler_unparker
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(unparker);
    }

    pub(crate) fn wake_fiber_scheduler(&self) {
        let Some(extra) = self.extra.get() else {
            return;
        };
        if let Some(unparker) = extra
            .fiber_scheduler_unparker
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .cloned()
        {
            unparker.unpark();
        }
    }

    pub(crate) fn wake_all_fiber_waiters(&self) {
        let Some(extra) = self.extra.get() else {
            return;
        };
        let waiters: Vec<FiberWaiter> = {
            let mut guard = extra
                .fiber_waiters
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            std::mem::take(&mut *guard)
        };
        for waiter in waiters {
            waiter.wake_flag.store(true, Ordering::Release);
            waiter.unparker.unpark();
        }
    }

    pub(crate) fn register_fiber_waiter(&self, waiter: FiberWaiter) {
        if self.get_state() == ThreadState::Terminated {
            waiter.wake_flag.store(true, Ordering::Release);
            waiter.unparker.unpark();
            return;
        }
        let mut guard = self
            .extra_state()
            .fiber_waiters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.get_state() == ThreadState::Terminated {
            drop(guard);
            waiter.wake_flag.store(true, Ordering::Release);
            waiter.unparker.unpark();
            return;
        }
        guard.push(waiter);
    }

    pub(crate) fn unregister_fiber_waiter(&self, fiber_id: u64) {
        let Some(extra) = self.extra.get() else {
            return;
        };
        let mut guard = extra
            .fiber_waiters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.retain(|waiter| waiter.fiber_id != fiber_id);
    }

    pub(crate) fn detach(&self) {
        let mut join_handle = self
            .join_handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.detached.store(true, Ordering::Release);
        drop(join_handle.take());
    }

    pub(crate) fn set_daemon_before_start(&self, daemon: bool) -> Result<(), RuntimeError> {
        let _config_guard = self
            .start_config_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.get_state() != ThreadState::New {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot change daemon flag after thread has started".to_string(),
            });
        }
        self.is_daemon.store(daemon, Ordering::Release);
        Ok(())
    }

    pub(crate) fn set_stack_size_before_start(&self, stack_bytes: i64) -> Result<(), RuntimeError> {
        let _config_guard = self
            .start_config_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.get_state() != ThreadState::New {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot change stack size after thread has started".to_string(),
            });
        }
        let stack_size =
            usize::try_from(stack_bytes).map_err(|_| RuntimeError::ThreadStateError {
                reason: format!("Invalid stack size {stack_bytes} bytes"),
            })?;
        if !(4096..=256 * 1024 * 1024).contains(&stack_size) {
            return Err(RuntimeError::ThreadStateError {
                reason: format!(
                    "Invalid stack size {stack_bytes} bytes (must be between 4096 and 268435456)"
                ),
            });
        }
        self.stack_size_bytes.store(stack_size, Ordering::Release);
        Ok(())
    }

    /// Returns the current lifecycle [`ThreadState`].
    #[must_use]
    pub fn get_state(&self) -> ThreadState {
        ThreadState::from_u8(self.state.load(Ordering::SeqCst))
    }

    /// Transitions `self` into a blocked state (`Waiting` or `Sleeping`) using `SeqCst`
    /// ordering so STW `begin_stw_pause` cannot miss a concurrent unblock via StoreLoad reordering.
    pub fn enter_blocked_state(&self, blocked_state: ThreadState) {
        self.state.store(blocked_state as u8, Ordering::SeqCst);
    }

    /// Transitions `self` from `expected_blocked_state` back to `Running` using `SeqCst`
    /// ordering to prevent Dekker StoreLoad reordering with `begin_stw_pause`, and parks
    /// immediately if `BIT_STW_PAUSE` is active.
    pub fn resume_from_blocked(&self, tm: &ThreadManager, expected_blocked_state: ThreadState) {
        let _ = self.state.compare_exchange(
            expected_blocked_state as u8,
            ThreadState::Running as u8,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        if (self.safepoint_flags.load(Ordering::SeqCst) & BIT_STW_PAUSE) != 0 {
            tm.wait_if_stw_paused_for(Some(self));
        }
    }

    /// Returns `true` if the thread has started and not yet terminated.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        matches!(
            self.get_state(),
            ThreadState::Running
                | ThreadState::Sleeping
                | ThreadState::Waiting
                | ThreadState::Stopping
                | ThreadState::Aborting
        )
    }

    /// Returns `true` if the thread is not detached and has not yet been joined/terminated.
    #[must_use]
    pub fn is_joinable(&self) -> bool {
        !self.detached.load(Ordering::Acquire) && self.get_state() != ThreadState::Terminated
    }

    /// Reads the thread name.
    #[must_use]
    pub fn get_name(&self) -> String {
        self.name
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Updates the stored thread name.
    pub fn set_name(&self, new_name: String) {
        let mut guard = self
            .name
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = new_name;
    }

    /// Wakes any waiters parked on this handle (`join()`, `sleep()`, or STW).
    pub fn notify_park(&self) {
        {
            let mut guard = self
                .park_mutex
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.wake_nonce = guard.wake_nonce.wrapping_add(1);
            self.park_condvar.notify_all();
        }
        if let Some(queue) = self
            .active_sync_queue
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .cloned()
        {
            queue.condvar.notify_all();
        }
        self.wake_fiber_scheduler();
    }

    /// Parks the calling thread on this handle's condvar for up to `timeout`, waking immediately
    /// if `notify_park()` or `mark_terminated()` is invoked.
    pub fn wait_park_timeout(&self, timeout: Duration) {
        let guard = self
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = self.park_condvar.wait_timeout(guard, timeout);
    }

    /// Marks this handle as terminated and wakes all joiners.
    pub fn mark_terminated(&self) -> ThreadState {
        // Atomically transition to Terminated so concurrent callers cannot double-decrement
        // active_count / non_daemon_count.
        let prev = self
            .state
            .swap(ThreadState::Terminated as u8, Ordering::SeqCst);
        let mut guard = self
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.finished = true;
        guard.wake_nonce = guard.wake_nonce.wrapping_add(1);
        self.park_condvar.notify_all();
        ThreadState::from_u8(prev)
    }
}

thread_local! {
    static ACTIVE_VM_THREAD_STACK: RefCell<Vec<Arc<VmThreadHandle>>> = const { RefCell::new(Vec::new()) };
}

/// RAII scope guard pushing a `VmThreadHandle` onto the current OS thread's active stack.
pub struct ActiveThreadScopeGuard {
    _private: (),
}

impl ActiveThreadScopeGuard {
    /// Pushes `handle` as the active VM thread for the calling OS thread until dropped.
    #[must_use]
    pub fn push(handle: Arc<VmThreadHandle>) -> Self {
        ACTIVE_VM_THREAD_STACK.with(|stack| {
            stack.borrow_mut().push(handle);
        });
        Self { _private: () }
    }
}

impl Drop for ActiveThreadScopeGuard {
    fn drop(&mut self) {
        ACTIVE_VM_THREAD_STACK.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

/// Returns the active [`VmThreadHandle`] on the calling OS thread, if any.
#[must_use]
pub fn current_active_thread_handle() -> Option<Arc<VmThreadHandle>> {
    ACTIVE_VM_THREAD_STACK.with(|stack| stack.borrow().last().cloned())
}

/// Central coordinator for all Solix VM threads, shutdown escalation, and shared state.
#[derive(Debug, Default)]
struct SyncWaitQueueState {
    broadcast_epoch: u64,
    single_wakeups: u64,
    waiter_count: u64,
    fiber_waiters: Vec<FiberWaiter>,
}

/// Host synchronization wait queue used by guest `Mutex<T>` and `ConditionVariable`.
#[derive(Debug, Default)]
pub struct VmSyncWaitQueue {
    state: Mutex<SyncWaitQueueState>,
    condvar: Condvar,
    pub waiting_writers: AtomicU32,
}

impl VmSyncWaitQueue {
    /// Registers a suspended fiber waiter on this wait queue for immediate wakeup on notify.
    pub(crate) fn register_fiber_waiter(&self, waiter: FiberWaiter) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.waiter_count += 1;
        state.fiber_waiters.push(waiter);
    }

    /// Registers a fiber waiter without incrementing `waiter_count` (already tracked by caller).
    pub(crate) fn register_fiber_waiter_only(&self, waiter: FiberWaiter) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.fiber_waiters.push(waiter);
    }

    /// Unregisters a suspended fiber waiter (called after waking or timing out).
    pub(crate) fn unregister_fiber_waiter(&self, fiber_id: u64) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.waiter_count > 0 {
            state.waiter_count -= 1;
        }
        state
            .fiber_waiters
            .retain(|waiter| waiter.fiber_id != fiber_id);
    }

    /// Unregisters a fiber waiter without decrementing `waiter_count`.
    pub(crate) fn unregister_fiber_waiter_only(&self, fiber_id: u64) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state
            .fiber_waiters
            .retain(|waiter| waiter.fiber_id != fiber_id);
    }

    /// Returns the current broadcast epoch for missed-notification checks.
    #[must_use]
    pub fn current_broadcast_epoch(&self) -> u64 {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.broadcast_epoch
    }

    /// Non-consuming check for a pending single-wake credit or broadcast epoch advance.
    #[must_use]
    pub fn has_pending_signal(&self, seen_epoch: u64) -> bool {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.broadcast_epoch != seen_epoch || state.single_wakeups > 0
    }

    /// Attempts to consume a pending single-wake credit or detect a broadcast epoch advance.
    #[must_use]
    pub fn try_consume_signal(&self, seen_epoch: u64) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.broadcast_epoch != seen_epoch {
            return true;
        }
        if state.single_wakeups > 0 {
            state.single_wakeups -= 1;
            return true;
        }
        false
    }
}

pub(crate) struct VmSyncWaiterGuard {
    queue: Arc<VmSyncWaitQueue>,
}

impl Drop for VmSyncWaiterGuard {
    fn drop(&mut self) {
        let mut state = self
            .queue
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.waiter_count = state.waiter_count.saturating_sub(1);
        state.single_wakeups = state.single_wakeups.min(state.waiter_count);
    }
}

pub struct ThreadManager {
    pub vm_epoch: Instant,
    next_thread_id: AtomicU64,
    pub global_shutdown_stage: AtomicU8,
    pub is_multithreaded: Arc<AtomicBool>,
    pub default_stop_timeout_ms: AtomicI64,
    pub default_stop_budget_ticks: AtomicI64,
    pub max_threads: AtomicUsize,
    pub active_count: AtomicUsize,
    pub non_daemon_count: AtomicUsize,
    pub threads: RwLock<HashMap<u64, Arc<VmThreadHandle>>>,
    wait_graph_lock: Mutex<()>,
    pub default_uncaught_handler: Mutex<Option<Value>>,
    stw_start_gate: RwLock<()>,
    stw_lock: Mutex<bool>,
    stw_condvar: Condvar,
    pub stw_paused_count: AtomicUsize,
    pub stw_pause_count: AtomicU64,
    pub peak_active_threads: AtomicUsize,
    pub shared_static_slots: Arc<Vec<AtomicU64>>,
    pub shared_stdout_lock: Mutex<()>,
    pub shared_stdout: Mutex<Vec<String>>,
    pub shared_deferred_purple: Mutex<Vec<u32>>,
    pub shared_exit_code: AtomicI32,
    pub has_shared_exit_code: AtomicBool,
    pub aggregated_telemetry: Mutex<VmTelemetry>,
    next_wait_queue_id: AtomicU64,
    wait_queues: RwLock<HashMap<u64, Arc<VmSyncWaitQueue>>>,
}

impl std::fmt::Debug for ThreadManager {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ThreadManager")
            .field("active_count", &self.active_count.load(Ordering::Relaxed))
            .field(
                "global_shutdown_stage",
                &self.global_shutdown_stage.load(Ordering::Relaxed),
            )
            .finish()
    }
}

impl ThreadManager {
    /// Creates a new `ThreadManager` with main thread (ID `1`) registered.
    #[must_use]
    pub fn new(
        total_static_slots: usize,
        default_stop_timeout_ms: i64,
        default_stop_budget_ticks: i64,
        max_threads: usize,
        is_multithreaded: Arc<AtomicBool>,
    ) -> Self {
        let mut static_atomics = Vec::with_capacity(total_static_slots);
        let null_bits = Value::Null.to_raw_u64();
        for _slot in 0..total_static_slots {
            static_atomics.push(AtomicU64::new(null_bits));
        }

        let main_handle = Arc::new(VmThreadHandle::new(1, "main".to_string()));
        main_handle
            .state
            .store(ThreadState::Running as u8, Ordering::Release);
        *main_handle
            .os_thread_handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some(current_platform_thread_handle());

        let mut thread_map = HashMap::new();
        thread_map.insert(1, main_handle);

        Self {
            vm_epoch: Instant::now(),
            next_thread_id: AtomicU64::new(2),
            global_shutdown_stage: AtomicU8::new(VmShutdownStage::Running as u8),
            is_multithreaded,
            default_stop_timeout_ms: AtomicI64::new(default_stop_timeout_ms.max(0)),
            default_stop_budget_ticks: AtomicI64::new(default_stop_budget_ticks.max(0)),
            max_threads: AtomicUsize::new(max_threads),
            active_count: AtomicUsize::new(1),
            non_daemon_count: AtomicUsize::new(1),
            threads: RwLock::new(thread_map),
            wait_graph_lock: Mutex::new(()),
            default_uncaught_handler: Mutex::new(None),
            stw_start_gate: RwLock::new(()),
            stw_lock: Mutex::new(false),
            stw_condvar: Condvar::new(),
            stw_paused_count: AtomicUsize::new(0),
            stw_pause_count: AtomicU64::new(0),
            peak_active_threads: AtomicUsize::new(1),
            shared_static_slots: Arc::new(static_atomics),
            shared_stdout_lock: Mutex::new(()),
            shared_stdout: Mutex::new(Vec::new()),
            shared_deferred_purple: Mutex::new(Vec::new()),
            shared_exit_code: AtomicI32::new(0),
            has_shared_exit_code: AtomicBool::new(false),
            aggregated_telemetry: Mutex::new(VmTelemetry::default()),
            next_wait_queue_id: AtomicU64::new(1),
            wait_queues: RwLock::new(HashMap::new()),
        }
    }

    /// Total number of worker threads created by this VM (excluding main thread 1).
    #[must_use]
    pub fn threads_spawned(&self) -> u64 {
        self.next_thread_id
            .load(Ordering::Relaxed)
            .saturating_sub(2)
    }

    /// Peak concurrent active threads observed during this VM's lifetime.
    #[must_use]
    pub fn peak_active_threads(&self) -> usize {
        self.peak_active_threads.load(Ordering::Relaxed)
    }

    /// Total number of Stop-The-World pauses completed by the cycle collector.
    #[must_use]
    pub fn stw_pauses(&self) -> u64 {
        self.stw_pause_count.load(Ordering::Relaxed)
    }

    /// Allocates a new [`VmSyncWaitQueue`] and returns its non-zero handle ID.
    #[must_use]
    pub fn create_wait_queue(&self) -> u64 {
        let queue_id = self.next_wait_queue_id.fetch_add(1, Ordering::Relaxed);
        let queue = Arc::new(VmSyncWaitQueue::default());
        self.wait_queues
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(queue_id, queue);
        queue_id
    }

    /// Looks up a [`VmSyncWaitQueue`] by `queue_id`.
    #[must_use]
    pub fn get_wait_queue(&self, queue_id: u64) -> Option<Arc<VmSyncWaitQueue>> {
        if queue_id == 0 {
            return None;
        }
        self.wait_queues
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&queue_id)
            .cloned()
    }

    /// Registers a waiter before it releases the associated guest mutex.
    pub(crate) fn register_waiter(&self, queue: Arc<VmSyncWaitQueue>) -> VmSyncWaiterGuard {
        let mut state = queue
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.waiter_count = state.waiter_count.saturating_add(1);
        drop(state);
        VmSyncWaiterGuard { queue }
    }

    /// Destroys a [`VmSyncWaitQueue`] when its owning `Mutex` or `ConditionVariable` is freed.
    pub fn destroy_wait_queue(&self, queue_id: u64) {
        if queue_id == 0 {
            return;
        }
        let removed = self
            .wait_queues
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&queue_id);
        if let Some(queue) = removed {
            let mut state = queue
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.broadcast_epoch = state.broadcast_epoch.wrapping_add(1);
            // Clear pending single_wakeups so broadcast supersedes prior single-wake credits.
            state.single_wakeups = 0;
            let woken_fibers: Vec<FiberWaiter> = std::mem::take(&mut state.fiber_waiters);
            drop(state);
            for waiter in woken_fibers {
                waiter.wake_flag.store(true, Ordering::Release);
                waiter.unparker.unpark();
            }
            queue.condvar.notify_all();
        }
    }

    /// Returns the current broadcast epoch of `queue_id` (used to prevent lost wakeups).
    #[must_use]
    pub fn current_broadcast_epoch(&self, queue: &VmSyncWaitQueue) -> u64 {
        queue
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .broadcast_epoch
    }

    /// Wakes one thread parked on `queue_id`.
    pub fn notify_one_wait_queue(&self, queue_id: u64) {
        if let Some(queue) = self.get_wait_queue(queue_id) {
            let mut state = queue
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.single_wakeups < state.waiter_count {
                state.single_wakeups += 1;
            }
            let woken_fiber = if !state.fiber_waiters.is_empty() {
                Some(state.fiber_waiters.remove(0))
            } else {
                None
            };
            drop(state);
            if let Some(waiter) = woken_fiber {
                waiter.wake_flag.store(true, Ordering::Release);
                waiter.unparker.unpark();
            }
            queue.condvar.notify_one();
        }
    }

    /// Wakes all threads parked on `queue_id`.
    pub fn notify_all_wait_queue(&self, queue_id: u64) {
        if let Some(queue) = self.get_wait_queue(queue_id) {
            let mut state = queue
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.broadcast_epoch = state.broadcast_epoch.wrapping_add(1);
            // Clear pending single_wakeups so broadcast supersedes prior single-wake credits.
            state.single_wakeups = 0;
            let woken_fibers: Vec<FiberWaiter> = std::mem::take(&mut state.fiber_waiters);
            drop(state);
            for waiter in woken_fibers {
                waiter.wake_flag.store(true, Ordering::Release);
                waiter.unparker.unpark();
            }
            queue.condvar.notify_all();
        }
    }

    /// Parks for at most `slice_duration` on `queue`, returning `true` if a signal was consumed.
    #[must_use]
    pub fn wait_on_queue_slice(
        &self,
        queue: &VmSyncWaitQueue,
        start_broadcast_epoch: u64,
        slice_duration: std::time::Duration,
    ) -> bool {
        let mut state = queue
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.broadcast_epoch != start_broadcast_epoch {
            return true;
        }
        if state.single_wakeups > 0 {
            state.single_wakeups -= 1;
            return true;
        }
        let (next_state, _wait_result) = queue
            .condvar
            .wait_timeout(state, slice_duration)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state = next_state;
        if state.broadcast_epoch != start_broadcast_epoch {
            return true;
        }
        if state.single_wakeups > 0 {
            state.single_wakeups -= 1;
            return true;
        }
        false
    }

    /// Returns the main thread handle (ID `1`).
    #[must_use]
    pub fn main_thread_handle(&self) -> Option<Arc<VmThreadHandle>> {
        self.get_thread(1)
    }

    /// Looks up a registered thread handle by ID.
    #[must_use]
    pub fn get_thread(&self, thread_id: u64) -> Option<Arc<VmThreadHandle>> {
        self.threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&thread_id)
            .cloned()
    }

    /// Removes a non-main thread handle from the registry.
    pub fn remove_thread(&self, thread_id: u64) -> Option<Arc<VmThreadHandle>> {
        if thread_id == 1 {
            return None;
        }
        self.threads
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&thread_id)
    }

    /// Allocates and registers a new thread handle in `ThreadState::New`.
    pub fn create_thread(&self, name: String) -> Arc<VmThreadHandle> {
        let thread_id = self.next_thread_id.fetch_add(1, Ordering::Relaxed);
        let resolved_name = if name.is_empty() {
            format!("Thread-{thread_id}")
        } else {
            name
        };
        let handle = Arc::new(VmThreadHandle::new(thread_id, resolved_name));
        self.threads
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(thread_id, Arc::clone(&handle));
        handle
    }

    /// Atomically reserves a slot and transitions a handle from `New` to `Running`.
    ///
    /// # Errors
    /// Returns `ThreadStateError` if already started or `ThreadSpawnFailed` if the active limit
    /// is reached.
    pub fn mark_thread_starting(&self, handle: &VmThreadHandle) -> Result<(), RuntimeError> {
        self.mark_thread_starting_for(None, handle)
    }

    /// Atomically reserves a slot and transitions `handle` from `New` to `Running`, parking
    /// `caller` if an STW cycle collection holds `stw_start_gate` so the collector never stalls
    /// waiting for the caller to reach a safepoint.
    pub fn mark_thread_starting_for(
        &self,
        caller: Option<&VmThreadHandle>,
        handle: &VmThreadHandle,
    ) -> Result<(), RuntimeError> {
        let _start_gate = loop {
            if let Ok(gate) = self.stw_start_gate.try_read() {
                if let Some(caller_handle) = caller {
                    caller_handle.stw_parked.store(false, Ordering::SeqCst);
                }
                break gate;
            }
            if let Some(caller_handle) = caller {
                if (caller_handle.safepoint_flags.load(Ordering::SeqCst) & BIT_STW_PAUSE) != 0 {
                    self.wait_if_stw_paused_for(Some(caller_handle));
                    continue;
                }
                if !caller_handle.stw_parked.swap(true, Ordering::SeqCst) {
                    self.stw_condvar.notify_all();
                }
            }
            std::thread::yield_now();
        };
        let _config_guard = handle
            .start_config_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if handle.get_state() != ThreadState::New {
            return Err(RuntimeError::ThreadStateError {
                reason: format!(
                    "Thread {} ('{}') has already been started or terminated",
                    handle.thread_id,
                    handle.get_name()
                ),
            });
        }
        let limit = self.max_threads.load(Ordering::Relaxed);
        match self
            .active_count
            .try_update(Ordering::AcqRel, Ordering::Acquire, |current_active| {
                (current_active < limit).then_some(current_active + 1)
            }) {
            Ok(prev_active) => {
                self.peak_active_threads
                    .fetch_max(prev_active + 1, Ordering::Relaxed);
            }
            Err(_) => {
                return Err(RuntimeError::ThreadSpawnFailed {
                    reason: format!(
                        "Active thread limit ({limit}) reached; cannot start thread '{}'",
                        handle.get_name()
                    ),
                });
            }
        }
        if handle
            .state
            .compare_exchange(
                ThreadState::New as u8,
                ThreadState::Running as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            self.active_count.fetch_sub(1, Ordering::AcqRel);
            return Err(RuntimeError::ThreadStateError {
                reason: format!(
                    "Thread {} ('{}') has already been started or terminated",
                    handle.thread_id,
                    handle.get_name()
                ),
            });
        }
        if !handle.is_daemon.load(Ordering::Acquire) {
            self.non_daemon_count.fetch_add(1, Ordering::AcqRel);
        }
        Ok(())
    }

    /// Marks a thread as terminated and decrements active/non-daemon counts.
    pub fn mark_thread_finished(&self, handle: &VmThreadHandle) {
        let prev_state = handle.mark_terminated();
        if prev_state != ThreadState::New && prev_state != ThreadState::Terminated {
            self.active_count.fetch_sub(1, Ordering::AcqRel);
            if !handle.is_daemon.load(Ordering::Acquire) {
                self.non_daemon_count.fetch_sub(1, Ordering::AcqRel);
            }
        }
        self.stw_condvar.notify_all();
        handle.wake_all_fiber_waiters();
    }

    /// Returns monotonic nanoseconds elapsed since `vm_epoch`.
    #[must_use]
    pub fn now_ns(&self) -> u64 {
        self.vm_epoch.elapsed().as_nanos() as u64
    }

    /// Resolves effective `(timeout_ms, budget_ticks)` for `handle`.
    #[must_use]
    pub fn effective_stop_limits(
        &self,
        handle: &VmThreadHandle,
        override_timeout_ms: i64,
        override_budget_ticks: i64,
    ) -> (u64, u64) {
        let timeout_ms = if override_timeout_ms >= 0 {
            override_timeout_ms
        } else {
            let per_thread = handle.stop_timeout_ms.load(Ordering::Relaxed);
            if per_thread >= 0 {
                per_thread
            } else {
                self.default_stop_timeout_ms.load(Ordering::Relaxed)
            }
        };
        let budget_ticks = if override_budget_ticks >= 0 {
            override_budget_ticks
        } else {
            let per_thread = handle.stop_budget_ticks.load(Ordering::Relaxed);
            if per_thread >= 0 {
                per_thread
            } else {
                self.default_stop_budget_ticks.load(Ordering::Relaxed)
            }
        };
        (timeout_ms.max(0) as u64, budget_ticks.max(0) as u64)
    }

    /// Requests Stage 1 cooperative interruption on `target`.
    pub fn request_stop(&self, target: &VmThreadHandle, timeout_ms: i64, budget_ticks: i64) {
        let (eff_timeout_ms, eff_budget_ticks) =
            self.effective_stop_limits(target, timeout_ms, budget_ticks);
        if eff_budget_ticks > 0 {
            target
                .stop_budget_ticks
                .store(eff_budget_ticks as i64, Ordering::Release);
        }
        if eff_timeout_ms > 0 {
            let deadline_ns = self
                .now_ns()
                .saturating_add(eff_timeout_ms.saturating_mul(1_000_000));
            target
                .abort_deadline_ns
                .store(deadline_ns, Ordering::Release);
        }
        target
            .safepoint_flags
            .fetch_or(BIT_STOP_INTERRUPT, Ordering::Release);
        let _ = target.state.compare_exchange(
            ThreadState::Running as u8,
            ThreadState::Stopping as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        target.notify_park();
    }

    /// Escalates `target` immediately to Stage 2 uncatchable `ThreadAbortError`.
    pub fn force_abort(&self, target: &VmThreadHandle) {
        target
            .safepoint_flags
            .fetch_or(BIT_STOP_INTERRUPT | BIT_STOP_ABORT, Ordering::Release);
        let _ =
            target
                .state
                .try_update(Ordering::AcqRel, Ordering::Acquire, |raw_state| {
                    match ThreadState::from_u8(raw_state) {
                        ThreadState::New | ThreadState::Terminated => None,
                        _ => Some(ThreadState::Aborting as u8),
                    }
                });
        target.notify_park();
    }

    /// Broadcasts Stage 1 stop to all active threads (used by `stop_all()`, `exit()`, and OS signals).
    pub fn request_shutdown_all(&self, timeout_ms: i64, budget_ticks: i64) {
        self.global_shutdown_stage
            .store(VmShutdownStage::Stopping as u8, Ordering::Release);
        let handles: Vec<Arc<VmThreadHandle>> = self
            .threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .cloned()
            .collect();
        for handle in handles {
            if handle.is_alive() {
                self.request_stop(&handle, timeout_ms, budget_ticks);
            }
        }
    }

    /// Escalates all active threads to Stage 2 uncatchable abort.
    pub fn escalate_abort_all(&self) {
        self.global_shutdown_stage
            .store(VmShutdownStage::Aborting as u8, Ordering::Release);
        let handles: Vec<Arc<VmThreadHandle>> = self
            .threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .cloned()
            .collect();
        for handle in handles {
            if handle.is_alive() {
                self.force_abort(&handle);
            }
        }
    }

    /// Checks whether `waiter_id` joining `target_id` would create a self-join or circular deadlock.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadDeadlock`] if a cycle is detected.
    pub fn begin_join_wait(&self, waiter_id: u64, target_id: u64) -> Result<(), RuntimeError> {
        if waiter_id == target_id {
            return Err(RuntimeError::ThreadDeadlock {
                reason: format!("Thread {waiter_id} attempted to join itself"),
            });
        }
        let _graph_guard = self
            .wait_graph_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let threads_guard = self
            .threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut cursor = target_id;
        let mut visited_count = 0usize;
        let max_hops = threads_guard.len() + 1;
        while cursor != 0 && visited_count < max_hops {
            if cursor == waiter_id {
                return Err(RuntimeError::ThreadDeadlock {
                    reason: format!(
                        "Circular join deadlock detected between thread {waiter_id} and thread {target_id}"
                    ),
                });
            }
            cursor = threads_guard.get(&cursor).map_or(0, |handle| {
                handle.waiting_on_thread_id.load(Ordering::Acquire)
            });
            visited_count += 1;
        }
        if let Some(waiter) = threads_guard.get(&waiter_id) {
            waiter
                .waiting_on_thread_id
                .store(target_id, Ordering::Release);
        }
        Ok(())
    }

    /// Clears the active join wait-edge for `waiter_id`.
    pub fn end_join_wait(&self, waiter_id: u64) {
        if let Some(waiter) = self.get_thread(waiter_id) {
            waiter.waiting_on_thread_id.store(0, Ordering::Release);
        }
    }

    /// Interruptibly waits on `target` termination up to `timeout_ms` (`None` = wait until done).
    ///
    /// Returns `Ok(true)` if `target` terminated, `Ok(false)` if `timeout_ms` elapsed, or
    /// `Err` if the `waiter` itself was interrupted/aborted or a deadlock was detected.
    pub fn join_thread(
        &self,
        waiter: Option<&Arc<VmThreadHandle>>,
        target: &Arc<VmThreadHandle>,
        timeout_ms: Option<i64>,
    ) -> Result<bool, RuntimeError> {
        if target.detached.load(Ordering::Acquire) {
            return Err(RuntimeError::ThreadStateError {
                reason: format!("Cannot join detached thread {}", target.thread_id),
            });
        }
        if let Some(waiter_handle) = waiter
            && let Err(mut err) = self.begin_join_wait(waiter_handle.thread_id, target.thread_id)
        {
            if waiter_handle.thread_id != target.thread_id
                && matches!(err, RuntimeError::ThreadDeadlock { .. })
            {
                let mut cleared = false;
                for _ in 0..5 {
                    std::thread::sleep(Duration::from_millis(10));
                    match self.begin_join_wait(waiter_handle.thread_id, target.thread_id) {
                        Ok(()) => {
                            cleared = true;
                            break;
                        }
                        Err(next_err) => {
                            err = next_err;
                            if !matches!(err, RuntimeError::ThreadDeadlock { .. }) {
                                return Err(err);
                            }
                        }
                    }
                }
                if !cleared {
                    return Err(err);
                }
            } else {
                return Err(err);
            }
        }

        let start = Instant::now();
        let max_wait = timeout_ms.map(|ms| Duration::from_millis(ms.max(0) as u64));

        let wait_result = loop {
            if target.get_state() == ThreadState::Terminated {
                break Ok(true);
            }
            if let Some(waiter_handle) = waiter {
                let flags = waiter_handle.safepoint_flags.load(Ordering::Acquire);
                if (flags & BIT_STOP_ABORT) != 0 {
                    break Err(RuntimeError::ThreadAborted {
                        thread_id: waiter_handle.thread_id,
                        reason: "Thread aborted while waiting in join()".to_string(),
                    });
                }
                if (flags & BIT_STOP_INTERRUPT) != 0 && (flags & BIT_INTERRUPT_DELIVERED) == 0 {
                    break Err(RuntimeError::ThreadInterrupted {
                        thread_id: waiter_handle.thread_id,
                        reason: "Thread interrupted while waiting in join()".to_string(),
                    });
                }
                let deadline_ns = waiter_handle.abort_deadline_ns.load(Ordering::Acquire);
                if (flags & BIT_STOP_INTERRUPT) != 0
                    && deadline_ns > 0
                    && self.now_ns() >= deadline_ns
                {
                    self.force_abort(waiter_handle);
                    break Err(RuntimeError::ThreadAborted {
                        thread_id: waiter_handle.thread_id,
                        reason: "Thread stop timeout expired while waiting in join()".to_string(),
                    });
                }
            }

            let step_timeout = match max_wait {
                Some(total) => {
                    let elapsed = start.elapsed();
                    if elapsed >= total {
                        break Ok(false);
                    }
                    (total - elapsed).min(Duration::from_millis(25))
                }
                None => Duration::from_millis(25),
            };

            let guard = target
                .park_mutex
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.finished || target.get_state() == ThreadState::Terminated {
                break Ok(true);
            }
            let _ = target.park_condvar.wait_timeout(guard, step_timeout);
        };

        if let Some(waiter_handle) = waiter {
            self.end_join_wait(waiter_handle.thread_id);
        }

        if matches!(wait_result, Ok(true)) {
            let mut join_handle = target
                .join_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if target.detached.load(Ordering::Acquire) {
                return Err(RuntimeError::ThreadStateError {
                    reason: format!("Cannot join detached thread {}", target.thread_id),
                });
            }
            let maybe_os_join = join_handle.take();
            drop(join_handle);
            if let Some(os_join) = maybe_os_join {
                let _ = os_join.join();
            }
        }
        wait_result
    }

    /// Stops `target` using Stage 1 cooperative interrupt, escalates to Stage 2
    /// after the configured timeout, and waits one additional bounded interval.
    ///
    /// # Errors
    /// Returns `ThreadStateError` if `target` remains alive after Stage 2.
    pub fn stop_and_wait(
        &self,
        waiter: Option<&Arc<VmThreadHandle>>,
        target: &Arc<VmThreadHandle>,
        timeout_ms: i64,
        budget_ticks: i64,
    ) -> Result<(), RuntimeError> {
        let cur_state = target.get_state();
        if cur_state == ThreadState::Terminated || cur_state == ThreadState::New {
            return Ok(());
        }
        if let Some(waiter_handle) = waiter
            && waiter_handle.thread_id == target.thread_id
        {
            self.request_stop(target, timeout_ms, budget_ticks);
            return Ok(());
        }
        struct StopWaitBlockedGuard<'a> {
            tm: &'a ThreadManager,
            waiter: Option<&'a Arc<VmThreadHandle>>,
        }
        impl Drop for StopWaitBlockedGuard<'_> {
            fn drop(&mut self) {
                if let Some(waiter_handle) = self.waiter {
                    waiter_handle.resume_from_blocked(self.tm, ThreadState::Waiting);
                }
            }
        }
        if let Some(waiter_handle) = waiter {
            waiter_handle.enter_blocked_state(ThreadState::Waiting);
        }
        let _blocked_guard = StopWaitBlockedGuard { tm: self, waiter };
        self.request_stop(target, timeout_ms, budget_ticks);
        let (eff_timeout_ms, _) = self.effective_stop_limits(target, timeout_ms, budget_ticks);
        // Wait without letting waiter's own non-abort interrupt skip cleaning up child thread.
        let in_fiber = crate::vm::fiber::is_in_fiber();
        let deadline = Instant::now().checked_add(Duration::from_millis(eff_timeout_ms));
        loop {
            if target.get_state() == ThreadState::Terminated {
                break;
            }
            let now = Instant::now();
            if let Some(limit) = deadline
                && now >= limit
            {
                self.force_abort(target);
                break;
            }
            if in_fiber {
                let _ = crate::vm::fiber::suspend_current(
                    crate::vm::fiber::FiberYieldReason::WaitThread {
                        target: Arc::clone(target),
                        deadline,
                        wake_on_stop: false,
                    },
                );
                continue;
            }
            let slice = deadline.map_or(Duration::from_millis(10), |limit| {
                (limit - now).min(Duration::from_millis(10))
            });
            let guard = target
                .park_mutex
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.finished || target.get_state() == ThreadState::Terminated {
                break;
            }
            let _ = target.park_condvar.wait_timeout(guard, slice);
        }
        let abort_deadline =
            Instant::now().checked_add(Duration::from_millis(eff_timeout_ms.max(1000)));
        while target.get_state() != ThreadState::Terminated {
            if let Some(limit) = abort_deadline
                && Instant::now() >= limit
            {
                return Err(RuntimeError::ThreadStateError {
                    reason: format!(
                        "Thread {} did not terminate after forced abort",
                        target.thread_id
                    ),
                });
            }
            if in_fiber {
                let _ = crate::vm::fiber::suspend_current(
                    crate::vm::fiber::FiberYieldReason::WaitThread {
                        target: Arc::clone(target),
                        deadline: abort_deadline,
                        wake_on_stop: false,
                    },
                );
                continue;
            }
            let guard = target
                .park_mutex
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.finished || target.get_state() == ThreadState::Terminated {
                break;
            }
            let remaining = abort_deadline.map_or(Duration::from_millis(10), |limit| {
                limit.saturating_duration_since(Instant::now())
            });
            let _ = target
                .park_condvar
                .wait_timeout(guard, remaining.min(Duration::from_millis(10)));
        }
        let maybe_os_join = target
            .join_handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        if let Some(os_join) = maybe_os_join {
            let _ = os_join.join();
        }
        Ok(())
    }

    /// Parks the calling thread on a Stop-The-World (STW) barrier until cycle collection finishes.
    pub fn wait_if_stw_paused(&self) {
        self.wait_if_stw_paused_for(None);
    }

    /// Parks `handle` on a Stop-The-World (STW) barrier until cycle collection finishes.
    pub fn wait_if_stw_paused_for(&self, handle: Option<&VmThreadHandle>) {
        let mut guard = self
            .stw_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *guard {
            if let Some(thread_handle) = handle {
                thread_handle.stw_parked.store(true, Ordering::Release);
            }
            self.stw_paused_count.fetch_add(1, Ordering::AcqRel);
            self.stw_condvar.notify_all();
            while *guard {
                guard = self
                    .stw_condvar
                    .wait(guard)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            if let Some(thread_handle) = handle {
                thread_handle.stw_parked.store(false, Ordering::Release);
            }
            self.stw_paused_count.fetch_sub(1, Ordering::AcqRel);
        }
    }

    /// Acquires a Stop-The-World pause across all other active VM threads for cycle collection.
    pub fn begin_stw_pause(
        &self,
        collector_thread_id: u64,
    ) -> Option<std::sync::RwLockWriteGuard<'_, ()>> {
        let caller_handle = self.get_thread(collector_thread_id);
        // Use try_write + park-and-retry so concurrent STW callers never block on
        // `stw_start_gate` in `Running` state and stall the active STW initiator for 250ms.
        let start_gate = loop {
            if let Ok(gate) = self.stw_start_gate.try_write() {
                if let Some(ref handle) = caller_handle {
                    handle.stw_parked.store(false, Ordering::SeqCst);
                }
                break gate;
            }
            if let Some(ref handle) = caller_handle {
                if (handle.safepoint_flags.load(Ordering::SeqCst) & BIT_STW_PAUSE) != 0 {
                    self.wait_if_stw_paused_for(Some(handle));
                    continue;
                }
                if !handle.stw_parked.swap(true, Ordering::SeqCst) {
                    self.stw_condvar.notify_all();
                }
            }
            std::thread::yield_now();
        };
        {
            let mut stw_guard = self
                .stw_lock
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            while *stw_guard {
                self.stw_paused_count.fetch_add(1, Ordering::AcqRel);
                self.stw_condvar.notify_all();
                while *stw_guard {
                    stw_guard = self
                        .stw_condvar
                        .wait(stw_guard)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                self.stw_paused_count.fetch_sub(1, Ordering::AcqRel);
            }
            *stw_guard = true;
        }
        let handles: Vec<Arc<VmThreadHandle>> = self
            .threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .cloned()
            .collect();
        for handle in &handles {
            if handle.thread_id != collector_thread_id && handle.is_alive() {
                handle
                    .safepoint_flags
                    .fetch_or(BIT_STW_PAUSE, Ordering::SeqCst);
            }
        }
        let any_unparked = || {
            handles.iter().any(|handle| {
                let state = ThreadState::from_u8(handle.state.load(Ordering::SeqCst));
                let parked_in_pure_extern = handle.in_native_call.load(Ordering::SeqCst) != 0
                    && handle.in_vm_callback.load(Ordering::SeqCst) == 0;
                handle.thread_id != collector_thread_id
                    && matches!(
                        state,
                        ThreadState::Running | ThreadState::Stopping | ThreadState::Aborting
                    )
                    && !handle.stw_parked.load(Ordering::SeqCst)
                    && !parked_in_pure_extern
            })
        };
        if any_unparked() {
            let deadline = Instant::now() + Duration::from_millis(250);
            let mut guard = self
                .stw_lock
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            while any_unparked() && Instant::now() < deadline {
                let (next_guard, _) = self
                    .stw_condvar
                    .wait_timeout(guard, Duration::from_millis(1))
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard = next_guard;
            }
        }
        if any_unparked() {
            self.end_stw_pause();
            return None;
        }
        self.stw_pause_count.fetch_add(1, Ordering::Relaxed);
        Some(start_gate)
    }

    /// Releases an active Stop-The-World pause and resumes all parked threads.
    pub fn end_stw_pause(&self) {
        let handles: Vec<Arc<VmThreadHandle>> = self
            .threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .cloned()
            .collect();
        for handle in handles {
            handle
                .safepoint_flags
                .fetch_and(!BIT_STW_PAUSE, Ordering::Release);
        }
        let mut stw_guard = self
            .stw_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *stw_guard = false;
        self.stw_condvar.notify_all();
    }

    /// Appends a line or fragment to the shared VM stdout buffer.
    pub fn record_stdout(&self, text: String, append_to_last: bool) {
        let mut guard = self
            .shared_stdout
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if append_to_last {
            if let Some(last) = guard.last_mut() {
                last.push_str(&text);
            } else {
                guard.push(text);
            }
        } else {
            guard.push(text);
        }
    }

    /// Returns a snapshot of all registered thread IDs.
    #[must_use]
    pub fn all_thread_ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = self
            .threads
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .filter(|handle| handle.get_state() != ThreadState::Terminated)
            .map(|handle| handle.thread_id)
            .collect();
        ids.sort_unstable();
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_positive_thread_manager_lifecycle_and_acyclic_join() {
        let is_mt = Arc::new(AtomicBool::new(false));
        let manager = ThreadManager::new(4, 5000, 10_000, 64, is_mt);
        let thread_a = manager.create_thread("worker-a".to_string());
        let thread_b = manager.create_thread("worker-b".to_string());
        assert_eq!(thread_a.thread_id, 2);
        assert_eq!(thread_b.thread_id, 3);
        manager.mark_thread_starting(&thread_a).expect("start A");
        manager.mark_thread_starting(&thread_b).expect("start B");
        assert_eq!(manager.active_count.load(Ordering::Relaxed), 3);

        manager
            .begin_join_wait(thread_a.thread_id, thread_b.thread_id)
            .expect("acyclic A -> B join must succeed");
        manager.end_join_wait(thread_a.thread_id);
        manager.mark_thread_finished(&thread_b);
        manager.mark_thread_finished(&thread_a);
        assert_eq!(manager.active_count.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_negative_concurrent_thread_starts_respect_active_limit() {
        const WORKERS: usize = 32;
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            2,
            Arc::new(AtomicBool::new(false)),
        ));
        let start_gate = Arc::new(Barrier::new(WORKERS + 1));
        let finish_gate = Arc::new(Barrier::new(WORKERS + 1));
        let (result_sender, result_receiver) = std::sync::mpsc::channel();
        let mut workers = Vec::with_capacity(WORKERS);

        for index in 0..WORKERS {
            let handle = manager.create_thread(format!("worker-{index}"));
            let worker_manager = Arc::clone(&manager);
            let worker_start_gate = Arc::clone(&start_gate);
            let worker_finish_gate = Arc::clone(&finish_gate);
            let worker_result_sender = result_sender.clone();
            workers.push(std::thread::spawn(move || {
                worker_start_gate.wait();
                let started = worker_manager.mark_thread_starting(&handle).is_ok();
                worker_result_sender
                    .send(started)
                    .expect("send admission result");
                worker_finish_gate.wait();
                if started {
                    worker_manager.mark_thread_finished(&handle);
                }
            }));
        }
        drop(result_sender);

        start_gate.wait();
        let successful_starts = result_receiver
            .iter()
            .take(WORKERS)
            .filter(|started| *started)
            .count();
        assert_eq!(successful_starts, 1);
        assert_eq!(manager.active_count.load(Ordering::Acquire), 2);
        finish_gate.wait();

        for worker in workers {
            worker.join().expect("join admission worker");
        }
        assert_eq!(manager.active_count.load(Ordering::Acquire), 1);
    }

    #[test]
    fn test_thread_configuration_is_frozen_atomically_at_start() {
        let manager = ThreadManager::new(0, 5000, 10_000, 8, Arc::new(AtomicBool::new(false)));
        let handle = manager.create_thread("configured-worker".to_string());
        handle
            .set_daemon_before_start(true)
            .expect("configure daemon status before start");
        handle
            .set_stack_size_before_start(64 * 1024)
            .expect("configure stack size before start");

        manager
            .mark_thread_starting(&handle)
            .expect("start configured worker");
        assert_eq!(manager.non_daemon_count.load(Ordering::Acquire), 1);
        assert!(handle.is_daemon.load(Ordering::Acquire));
        assert_eq!(handle.stack_size_bytes.load(Ordering::Acquire), 64 * 1024);
        assert!(handle.set_daemon_before_start(false).is_err());
        assert!(handle.set_stack_size_before_start(128 * 1024).is_err());

        manager.mark_thread_finished(&handle);
        assert_eq!(manager.non_daemon_count.load(Ordering::Acquire), 1);
    }

    #[test]
    fn test_force_abort_never_resurrects_terminated_threads() {
        const ITERATIONS: usize = 2000;
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            ITERATIONS + 1,
            Arc::new(AtomicBool::new(false)),
        ));
        let current_handle = Arc::new(Mutex::new(None::<Arc<VmThreadHandle>>));
        let start_gate = Arc::new(Barrier::new(3));
        let finish_gate = Arc::new(Barrier::new(3));

        let abort_manager = Arc::clone(&manager);
        let abort_handle = Arc::clone(&current_handle);
        let abort_start_gate = Arc::clone(&start_gate);
        let abort_finish_gate = Arc::clone(&finish_gate);
        let aborter = std::thread::spawn(move || {
            for _ in 0..ITERATIONS {
                abort_start_gate.wait();
                let handle = Arc::clone(
                    abort_handle
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_ref()
                        .expect("current worker"),
                );
                abort_manager.force_abort(&handle);
                abort_finish_gate.wait();
            }
        });

        let finish_manager = Arc::clone(&manager);
        let finish_handle = Arc::clone(&current_handle);
        let finish_start_gate = Arc::clone(&start_gate);
        let finish_finish_gate = Arc::clone(&finish_gate);
        let finisher = std::thread::spawn(move || {
            for _ in 0..ITERATIONS {
                finish_start_gate.wait();
                let handle = Arc::clone(
                    finish_handle
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .as_ref()
                        .expect("current worker"),
                );
                finish_manager.mark_thread_finished(&handle);
                finish_finish_gate.wait();
            }
        });

        for index in 0..ITERATIONS {
            let handle = manager.create_thread(format!("worker-{index}"));
            manager.mark_thread_starting(&handle).expect("start worker");
            *current_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&handle));
            start_gate.wait();
            finish_gate.wait();
            assert_eq!(handle.get_state(), ThreadState::Terminated);
        }

        aborter.join().expect("join aborter");
        finisher.join().expect("join finisher");
    }

    #[test]
    fn test_detach_drops_join_handle_and_registry_can_release_handle() {
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            8,
            Arc::new(AtomicBool::new(false)),
        ));
        let handle = manager.create_thread("detached-worker".to_string());
        manager.mark_thread_starting(&handle).expect("start worker");
        let start_gate = Arc::new(Barrier::new(2));
        let worker_start_gate = Arc::clone(&start_gate);
        let worker_manager = Arc::clone(&manager);
        let worker_handle = Arc::clone(&handle);
        let (finished_sender, finished_receiver) = std::sync::mpsc::channel();
        let join_handle = std::thread::spawn(move || {
            worker_start_gate.wait();
            worker_manager.mark_thread_finished(&worker_handle);
            finished_sender.send(()).expect("signal worker completion");
        });

        handle.detach();
        handle.publish_join_handle(join_handle, &start_gate);
        finished_receiver
            .recv_timeout(Duration::from_secs(1))
            .expect("detached worker finishes");
        assert!(
            handle
                .join_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_none()
        );
        assert!(manager.get_thread(handle.thread_id).is_some());

        manager.remove_thread(handle.thread_id);
        assert!(manager.get_thread(handle.thread_id).is_none());
    }

    #[test]
    fn test_detach_drops_already_published_join_handle() {
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            8,
            Arc::new(AtomicBool::new(false)),
        ));
        let handle = manager.create_thread("late-detached-worker".to_string());
        manager.mark_thread_starting(&handle).expect("start worker");
        let start_gate = Arc::new(Barrier::new(2));
        let worker_start_gate = Arc::clone(&start_gate);
        let worker_manager = Arc::clone(&manager);
        let worker_handle = Arc::clone(&handle);
        let (entered_sender, entered_receiver) = std::sync::mpsc::channel();
        let (release_sender, release_receiver) = std::sync::mpsc::channel();
        let join_handle = std::thread::spawn(move || {
            worker_start_gate.wait();
            entered_sender.send(()).expect("signal worker start");
            release_receiver.recv().expect("wait for release");
            worker_manager.mark_thread_finished(&worker_handle);
        });

        handle.publish_join_handle(join_handle, &start_gate);
        entered_receiver
            .recv_timeout(Duration::from_secs(1))
            .expect("worker starts");
        handle.detach();
        assert!(
            handle
                .join_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_none()
        );

        release_sender.send(()).expect("release worker");
        let deadline = Instant::now() + Duration::from_secs(1);
        while handle.get_state() != ThreadState::Terminated {
            assert!(Instant::now() < deadline, "detached worker did not finish");
            std::thread::yield_now();
        }
    }

    #[test]
    fn test_notify_one_without_waiters_does_not_signal_future_waiter() {
        let manager = ThreadManager::new(0, 5000, 10_000, 8, Arc::new(AtomicBool::new(false)));
        let queue_id = manager.create_wait_queue();
        let queue = manager.get_wait_queue(queue_id).expect("wait queue");

        manager.notify_one_wait_queue(queue_id);
        let _registration = manager.register_waiter(Arc::clone(&queue));
        let epoch = manager.current_broadcast_epoch(&queue);

        assert!(!manager.wait_on_queue_slice(&queue, epoch, Duration::from_millis(1)));
    }

    #[test]
    fn test_notify_one_wakes_a_registered_waiter_without_stale_credit() {
        let manager = ThreadManager::new(0, 5000, 10_000, 8, Arc::new(AtomicBool::new(false)));
        let queue_id = manager.create_wait_queue();
        let queue = manager.get_wait_queue(queue_id).expect("wait queue");
        let registration = manager.register_waiter(Arc::clone(&queue));
        let epoch = manager.current_broadcast_epoch(&queue);

        manager.notify_one_wait_queue(queue_id);
        assert!(manager.wait_on_queue_slice(&queue, epoch, Duration::ZERO));
        drop(registration);

        let _next_registration = manager.register_waiter(Arc::clone(&queue));
        let next_epoch = manager.current_broadcast_epoch(&queue);
        assert!(!manager.wait_on_queue_slice(&queue, next_epoch, Duration::from_millis(1)));
    }

    #[test]
    fn test_positive_join_handle_is_published_before_worker_can_finish() {
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            64,
            Arc::new(AtomicBool::new(false)),
        ));
        let handle = manager.create_thread("worker".to_string());
        manager.mark_thread_starting(&handle).expect("start worker");
        let start_gate = Arc::new(Barrier::new(2));
        let worker_start_gate = Arc::clone(&start_gate);
        let worker_manager = Arc::clone(&manager);
        let worker_handle = Arc::clone(&handle);
        let join_handle = std::thread::spawn(move || {
            worker_start_gate.wait();
            worker_manager.mark_thread_finished(&worker_handle);
        });

        handle.publish_join_handle(join_handle, &start_gate);

        assert!(
            manager
                .join_thread(None, &handle, None)
                .expect("join worker")
        );
        assert!(
            handle
                .join_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .is_none()
        );
    }

    #[test]
    fn test_negative_stw_pause_is_abandoned_when_worker_cannot_park() {
        let manager = ThreadManager::new(0, 5000, 10_000, 64, Arc::new(AtomicBool::new(true)));
        let worker = manager.create_thread("native-worker".to_string());
        manager.mark_thread_starting(&worker).expect("start worker");
        worker.in_native_call.store(1, Ordering::Release);
        worker.in_vm_callback.store(1, Ordering::Release);

        assert!(manager.begin_stw_pause(1).is_none());
        assert_eq!(
            worker.safepoint_flags.load(Ordering::Acquire) & BIT_STW_PAUSE,
            0
        );
        assert_eq!(worker.get_state(), ThreadState::Running);
        worker.in_vm_callback.store(0, Ordering::Release);
        worker.in_native_call.store(0, Ordering::Release);
        manager.mark_thread_finished(&worker);
    }

    #[test]
    fn test_stw_does_not_stall_on_pure_extern_call() {
        let manager = ThreadManager::new(0, 5000, 10_000, 64, Arc::new(AtomicBool::new(true)));
        let worker = manager.create_thread("pure-extern-worker".to_string());
        manager.mark_thread_starting(&worker).expect("start worker");
        worker.in_native_call.store(1, Ordering::Release);

        let start = Instant::now();
        let gate = manager.begin_stw_pause(1);
        assert!(
            gate.is_some(),
            "pure extern without in_vm_callback must be treated as parked"
        );
        assert!(start.elapsed() < Duration::from_millis(50));
        drop(gate);
        manager.end_stw_pause();
        worker.in_native_call.store(0, Ordering::Release);
        manager.mark_thread_finished(&worker);
    }

    #[test]
    fn test_stop_and_wait_parks_for_stw() {
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            64,
            Arc::new(AtomicBool::new(true)),
        ));
        let waiter = manager.get_thread(1).expect("main thread");
        let child = manager.create_thread("child".to_string());
        manager.mark_thread_starting(&child).expect("start child");

        let child_mgr = Arc::clone(&manager);
        let child_h = Arc::clone(&child);
        let child_thread = std::thread::spawn(move || {
            while (child_h.safepoint_flags.load(Ordering::Acquire) & BIT_STOP_INTERRUPT) == 0 {
                std::thread::yield_now();
            }
            let stw = child_mgr.begin_stw_pause(child_h.thread_id);
            assert!(stw.is_some(), "waiter in stop_and_wait must not block STW");
            drop(stw);
            child_mgr.end_stw_pause();
            child_mgr.mark_thread_finished(&child_h);
        });

        manager
            .stop_and_wait(Some(&waiter), &child, 2000, -1)
            .expect("stop_and_wait");
        child_thread.join().expect("join child");
        manager.mark_thread_finished(&waiter);
    }

    #[test]
    fn test_positive_stw_gate_blocks_new_thread_admission() {
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            64,
            Arc::new(AtomicBool::new(true)),
        ));
        let start_gate = manager
            .begin_stw_pause(1)
            .expect("main thread is the only active thread");
        let worker = manager.create_thread("deferred-worker".to_string());
        let worker_manager = Arc::clone(&manager);
        let worker_handle = Arc::clone(&worker);
        let (attempting_sender, attempting_receiver) = std::sync::mpsc::channel();
        let (started_sender, started_receiver) = std::sync::mpsc::channel();
        let worker_task = std::thread::spawn(move || {
            attempting_sender.send(()).expect("signal start attempt");
            let start_result = worker_manager.mark_thread_starting(&worker_handle);
            started_sender
                .send(start_result.is_ok())
                .expect("signal start result");
            if start_result.is_ok() {
                worker_manager.mark_thread_finished(&worker_handle);
            }
        });

        attempting_receiver
            .recv()
            .expect("worker reaches start attempt");
        assert_eq!(worker.get_state(), ThreadState::New);
        assert_eq!(manager.active_count.load(Ordering::Acquire), 1);

        manager.end_stw_pause();
        drop(start_gate);
        assert!(started_receiver.recv().expect("worker start result"));
        worker_task.join().expect("worker task completes");
        assert_eq!(manager.active_count.load(Ordering::Acquire), 1);
    }

    #[test]
    fn test_negative_stop_and_wait_returns_when_worker_ignores_abort() {
        let manager = Arc::new(ThreadManager::new(
            0,
            10,
            0,
            64,
            Arc::new(AtomicBool::new(false)),
        ));
        let worker = manager.create_thread("unresponsive-worker".to_string());
        manager.mark_thread_starting(&worker).expect("start worker");
        let start_gate = Arc::new(Barrier::new(2));
        let worker_start_gate = Arc::clone(&start_gate);
        let worker_manager = Arc::clone(&manager);
        let worker_handle = Arc::clone(&worker);
        let (entered_sender, entered_receiver) = std::sync::mpsc::channel();
        let (release_sender, release_receiver) = std::sync::mpsc::channel();
        let join_handle = std::thread::spawn(move || {
            worker_start_gate.wait();
            entered_sender.send(()).expect("signal worker entry");
            release_receiver.recv().expect("wait for test release");
            worker_manager.mark_thread_finished(&worker_handle);
        });
        worker.publish_join_handle(join_handle, &start_gate);
        entered_receiver
            .recv()
            .expect("worker enters uninterruptible wait");

        let stop_result = manager.stop_and_wait(None, &worker, 10, 0);
        assert!(matches!(
            stop_result,
            Err(RuntimeError::ThreadStateError { .. })
        ));
        assert_eq!(worker.get_state(), ThreadState::Aborting);

        release_sender.send(()).expect("release worker");
        assert!(
            manager
                .join_thread(None, &worker, Some(1000))
                .expect("join worker")
        );
    }

    #[test]
    fn test_negative_self_join_and_circular_deadlock_rejected() {
        let is_mt = Arc::new(AtomicBool::new(false));
        let manager = ThreadManager::new(0, 5000, 10_000, 64, is_mt);
        let thread_a = manager.create_thread("worker-a".to_string());
        let thread_b = manager.create_thread("worker-b".to_string());
        let thread_c = manager.create_thread("worker-c".to_string());

        let self_res = manager.begin_join_wait(thread_a.thread_id, thread_a.thread_id);
        assert!(matches!(self_res, Err(RuntimeError::ThreadDeadlock { .. })));

        manager
            .begin_join_wait(thread_a.thread_id, thread_b.thread_id)
            .expect("A -> B ok");
        manager
            .begin_join_wait(thread_b.thread_id, thread_c.thread_id)
            .expect("B -> C ok");
        let cycle_res = manager.begin_join_wait(thread_c.thread_id, thread_a.thread_id);
        assert!(matches!(
            cycle_res,
            Err(RuntimeError::ThreadDeadlock { .. })
        ));
    }

    #[test]
    fn test_concurrent_stw_and_thread_start_complete_without_250ms_stall() {
        let manager = Arc::new(ThreadManager::new(
            0,
            5000,
            10_000,
            64,
            Arc::new(AtomicBool::new(true)),
        ));
        let mut workers = Vec::new();
        let mut handles = Vec::new();
        for idx in 0..4 {
            let h = manager.create_thread(format!("stw-contender-{idx}"));
            manager.mark_thread_starting(&h).expect("start contender");
            handles.push(h);
        }
        let barrier = Arc::new(Barrier::new(4));
        for handle in handles {
            let mgr = Arc::clone(&manager);
            let bar = Arc::clone(&barrier);
            workers.push(std::thread::spawn(move || {
                bar.wait();
                for iter in 0..8 {
                    let start = Instant::now();
                    let gate = mgr.begin_stw_pause(handle.thread_id);
                    assert!(
                        gate.is_some(),
                        "STW should succeed without 250ms timeout on iter {iter}"
                    );
                    assert!(
                        start.elapsed() < Duration::from_millis(200),
                        "STW stalled for {:?}",
                        start.elapsed()
                    );
                    mgr.end_stw_pause();
                    drop(gate);
                    mgr.wait_if_stw_paused_for(Some(&handle));

                    let child = mgr.create_thread(format!("child-{}-{iter}", handle.thread_id));
                    mgr.mark_thread_starting_for(Some(&handle), &child)
                        .expect("start child");
                    mgr.mark_thread_finished(&child);
                    mgr.remove_thread(child.thread_id);
                    mgr.wait_if_stw_paused_for(Some(&handle));
                }
                mgr.mark_thread_finished(&handle);
            }));
        }
        if let Some(main_h) = manager.main_thread_handle() {
            main_h.enter_blocked_state(ThreadState::Waiting);
        }
        for w in workers {
            w.join().expect("worker join");
        }
    }

    #[test]
    fn test_notify_all_clears_single_wakeups_credit() {
        let manager = ThreadManager::new(0, 5000, 10_000, 8, Arc::new(AtomicBool::new(false)));
        let queue_id = manager.create_wait_queue();
        let queue = manager.get_wait_queue(queue_id).expect("queue");
        {
            let mut state = queue.state.lock().unwrap();
            state.single_wakeups = 2;
        }
        manager.notify_all_wait_queue(queue_id);
        {
            let state = queue.state.lock().unwrap();
            assert_eq!(state.single_wakeups, 0);
        }
        let _registration = manager.register_waiter(Arc::clone(&queue));
        let epoch = manager.current_broadcast_epoch(&queue);
        let signaled = manager.wait_on_queue_slice(&queue, epoch, Duration::from_millis(5));
        assert!(!signaled, "wait after notify_all must time out");
    }

    #[test]
    fn test_mark_thread_finished_is_idempotent() {
        let manager = ThreadManager::new(0, 5000, 10_000, 8, Arc::new(AtomicBool::new(false)));
        let handle = manager.create_thread("dup-finish".to_string());
        manager
            .mark_thread_starting_for(None, &handle)
            .expect("start");
        assert_eq!(manager.active_count.load(Ordering::Acquire), 2);
        assert_eq!(manager.non_daemon_count.load(Ordering::Acquire), 2);

        manager.mark_thread_finished(&handle);
        manager.mark_thread_finished(&handle);
        assert_eq!(manager.active_count.load(Ordering::Acquire), 1);
        assert_eq!(manager.non_daemon_count.load(Ordering::Acquire), 1);
    }

    #[test]
    fn test_has_pending_signal_does_not_consume_single_wakeup() {
        let manager = ThreadManager::new(0, 5000, 10_000, 8, Arc::new(AtomicBool::new(false)));
        let queue_id = manager.create_wait_queue();
        let queue = manager.get_wait_queue(queue_id).expect("queue");
        let _registration = manager.register_waiter(Arc::clone(&queue));
        let epoch = manager.current_broadcast_epoch(&queue);
        assert!(!queue.has_pending_signal(epoch));
        manager.notify_one_wait_queue(queue_id);
        assert!(queue.has_pending_signal(epoch));
        assert!(queue.has_pending_signal(epoch));
        assert!(queue.try_consume_signal(epoch));
        assert!(!queue.has_pending_signal(epoch));
        assert!(!queue.try_consume_signal(epoch));
    }
}
