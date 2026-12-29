//! Host-side runtime execution controller (`pause`, `resume`, `stop`, `restart`,
//! and live `rate_limit` / `instruction_budget` modification).
//!
//! One [`RuntimeController`] governs one [`VirtualMachine`] execution tree (the
//! entry point plus every OS thread or fiber it spawns). Independent VMs created
//! from the same [`RuntimeContext`] each own their own isolated controller.

#![forbid(unsafe_code)]

use crate::context::RuntimeContext;
use crate::exceptions::RuntimeError;
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use crate::vm::thread::{BIT_HOST_PAUSE, BIT_STOP_ABORT, ThreadState, VmThreadHandle};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Lifecycle state reported by [`RuntimeController::state`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum RuntimeLifecycleState {
    /// VM has been created but execution has not started yet.
    Idle = 0,
    /// Execution is actively running.
    Running = 1,
    /// Pause has been requested; waiting for runnable threads/fibers to park.
    Pausing = 2,
    /// All runnable threads/fibers are parked at safepoints.
    Paused = 3,
    /// Stop has been requested; unwinding execution.
    Stopping = 4,
    /// Execution terminated cleanly.
    Stopped = 5,
    /// Execution exited with a [`RuntimeError`] (including `InstructionBudgetExceeded`).
    Faulted = 6,
}

impl RuntimeLifecycleState {
    /// Converts a raw `u8` ordinal into a [`RuntimeLifecycleState`].
    #[must_use]
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Idle,
            1 => Self::Running,
            2 => Self::Pausing,
            3 => Self::Paused,
            4 => Self::Stopping,
            5 => Self::Stopped,
            _ => Self::Faulted,
        }
    }

    /// Returns `true` when execution is finished (`Stopped` or `Faulted`).
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Stopped | Self::Faulted)
    }
}

/// Mailbox coordinating a host-initiated VM snapshot while execution is parked.
#[derive(Debug, Default)]
struct SnapshotMailbox {
    pending: bool,
    response: Option<Result<Vec<u8>, RuntimeError>>,
}

/// Internal lock-free + condvar coordination state shared across one execution tree.
#[derive(Debug)]
pub(crate) struct RuntimeControlState {
    enabled: bool,
    lifecycle: AtomicU8,
    pause_requested: AtomicBool,
    stop_requested: AtomicBool,
    snapshot_requested: AtomicBool,
    rate_limit_ops_per_sec: AtomicU64,
    rate_limit_generation: AtomicU64,
    budget_enabled: AtomicBool,
    budget_limit: AtomicU64,
    budget_remaining: Arc<AtomicU64>,
    budget_generation: AtomicU64,
    executed_instructions: AtomicU64,
    heap_used_bytes: AtomicU64,
    parked_threads: AtomicUsize,
    /// Number of in-flight suspendable blocking native calls that have not yet
    /// executed `on_pause` and parked for the current pause request.
    pending_suspendable_pauses: AtomicUsize,
    park_mutex: Mutex<()>,
    park_condvar: Condvar,
    snapshot_mutex: Mutex<SnapshotMailbox>,
    snapshot_condvar: Condvar,
    active_handles: Mutex<Vec<Arc<VmThreadHandle>>>,
}

impl RuntimeControlState {
    /// Creates a new [`RuntimeControlState`] initialized from resolved runtime configuration.
    #[must_use]
    pub(crate) fn new(
        enabled: bool,
        instruction_budget: Option<u64>,
        rate_limit_ops_per_sec: Option<u64>,
    ) -> Self {
        let initial_rate = rate_limit_ops_per_sec.unwrap_or(0);
        let (budget_enabled, budget_limit, budget_remaining) = match instruction_budget {
            Some(limit) => (true, limit, limit),
            None => (false, 0, 0),
        };
        Self {
            enabled,
            lifecycle: AtomicU8::new(RuntimeLifecycleState::Idle as u8),
            pause_requested: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            snapshot_requested: AtomicBool::new(false),
            rate_limit_ops_per_sec: AtomicU64::new(initial_rate),
            rate_limit_generation: AtomicU64::new(0),
            budget_enabled: AtomicBool::new(budget_enabled),
            budget_limit: AtomicU64::new(budget_limit),
            budget_remaining: Arc::new(AtomicU64::new(budget_remaining)),
            budget_generation: AtomicU64::new(0),
            executed_instructions: AtomicU64::new(0),
            heap_used_bytes: AtomicU64::new(0),
            parked_threads: AtomicUsize::new(0),
            pending_suspendable_pauses: AtomicUsize::new(0),
            park_mutex: Mutex::new(()),
            park_condvar: Condvar::new(),
            snapshot_mutex: Mutex::new(SnapshotMailbox::default()),
            snapshot_condvar: Condvar::new(),
            active_handles: Mutex::new(Vec::new()),
        }
    }

    /// Reconstructs a paused [`RuntimeControlState`] from snapshot metadata.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub(crate) fn restore_paused(
        enabled: bool,
        budget_enabled: bool,
        budget_limit: u64,
        budget_remaining: u64,
        rate_limit_ops_per_sec: u64,
        rate_limit_generation: u64,
        executed_instructions: u64,
        heap_used_bytes: u64,
    ) -> Self {
        Self {
            enabled,
            lifecycle: AtomicU8::new(RuntimeLifecycleState::Paused as u8),
            pause_requested: AtomicBool::new(true),
            stop_requested: AtomicBool::new(false),
            snapshot_requested: AtomicBool::new(false),
            rate_limit_ops_per_sec: AtomicU64::new(rate_limit_ops_per_sec),
            rate_limit_generation: AtomicU64::new(rate_limit_generation),
            budget_enabled: AtomicBool::new(budget_enabled),
            budget_limit: AtomicU64::new(budget_limit),
            budget_remaining: Arc::new(AtomicU64::new(budget_remaining)),
            budget_generation: AtomicU64::new(0),
            executed_instructions: AtomicU64::new(executed_instructions),
            heap_used_bytes: AtomicU64::new(heap_used_bytes),
            parked_threads: AtomicUsize::new(0),
            pending_suspendable_pauses: AtomicUsize::new(0),
            park_mutex: Mutex::new(()),
            park_condvar: Condvar::new(),
            snapshot_mutex: Mutex::new(SnapshotMailbox::default()),
            snapshot_condvar: Condvar::new(),
            active_handles: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn active_handle_count(&self) -> usize {
        self.active_handles.lock().map_or(0, |guard| guard.len())
    }

    pub(crate) fn executed_instructions_raw(&self) -> u64 {
        self.executed_instructions.load(Ordering::Relaxed)
    }

    pub(crate) fn heap_used_bytes_raw(&self) -> u64 {
        self.heap_used_bytes.load(Ordering::Relaxed)
    }

    pub(crate) fn fulfill_snapshot(&self, result: Result<Vec<u8>, RuntimeError>) {
        let mut mailbox = self
            .snapshot_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        mailbox.pending = false;
        mailbox.response = Some(result);
        self.snapshot_requested.store(false, Ordering::Release);
        self.snapshot_condvar.notify_all();
    }

    pub(crate) fn request_snapshot(&self, timeout: Duration) -> Result<Vec<u8>, RuntimeError> {
        let mut mailbox = self
            .snapshot_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        mailbox.pending = true;
        mailbox.response = None;
        self.snapshot_requested.store(true, Ordering::Release);
        // Wake the parked VM thread so it serializes itself while still paused.
        self.park_condvar.notify_all();

        let deadline = Instant::now().checked_add(timeout);
        loop {
            if let Some(result) = mailbox.response.take() {
                return result;
            }
            if self.stop_requested.load(Ordering::Acquire) || self.state().is_terminal() {
                mailbox.pending = false;
                self.snapshot_requested.store(false, Ordering::Release);
                return Err(RuntimeError::ThreadStateError {
                    reason: "VM stopped before snapshot could be captured".to_string(),
                });
            }
            let wait_step = if let Some(target_deadline) = deadline {
                let now = Instant::now();
                if now >= target_deadline {
                    mailbox.pending = false;
                    self.snapshot_requested.store(false, Ordering::Release);
                    return Err(RuntimeError::ThreadStateError {
                        reason: "Timed out waiting for paused VM thread to capture snapshot"
                            .to_string(),
                    });
                }
                (target_deadline - now).min(Duration::from_millis(50))
            } else {
                Duration::from_millis(50)
            };
            let (next_mailbox, _) = self
                .snapshot_condvar
                .wait_timeout(mailbox, wait_step)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            mailbox = next_mailbox;
        }
    }

    #[inline(always)]
    pub(crate) fn is_enabled(&self) -> bool {
        self.enabled
    }

    #[inline(always)]
    pub(crate) fn state(&self) -> RuntimeLifecycleState {
        RuntimeLifecycleState::from_u8(self.lifecycle.load(Ordering::Acquire))
    }

    pub(crate) fn set_state(&self, next: RuntimeLifecycleState) {
        self.lifecycle.store(next as u8, Ordering::Release);
        self.park_condvar.notify_all();
    }

    /// Atomically transitions `lifecycle` from `expected` to `next`.
    #[inline]
    pub(crate) fn transition_state(
        &self,
        expected: RuntimeLifecycleState,
        next: RuntimeLifecycleState,
    ) -> bool {
        let ok = self
            .lifecycle
            .compare_exchange(
                expected as u8,
                next as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok();
        if ok {
            self.park_condvar.notify_all();
        }
        ok
    }

    #[inline(always)]
    pub(crate) fn budget_generation(&self) -> u64 {
        self.budget_generation.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub(crate) fn pause_requested(&self) -> bool {
        self.pause_requested.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub(crate) fn stop_requested(&self) -> bool {
        self.stop_requested.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub(crate) fn rate_limit_ops_per_sec(&self) -> Option<u64> {
        let raw = self.rate_limit_ops_per_sec.load(Ordering::Relaxed);
        if raw > 0 { Some(raw) } else { None }
    }

    #[inline(always)]
    pub(crate) fn rate_limit_generation(&self) -> u64 {
        self.rate_limit_generation.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub(crate) fn budget_enabled(&self) -> bool {
        self.budget_enabled.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub(crate) fn budget_limit(&self) -> u64 {
        self.budget_limit.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub(crate) fn budget_remaining_arc(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.budget_remaining)
    }

    pub(crate) fn record_executed(&self, delta: u64) {
        if delta > 0 {
            self.executed_instructions
                .fetch_add(delta, Ordering::Relaxed);
        }
    }

    pub(crate) fn record_heap_used(&self, bytes: u64) {
        self.heap_used_bytes.store(bytes, Ordering::Relaxed);
    }

    pub(crate) fn register_handle(&self, handle: &Arc<VmThreadHandle>) {
        if let Ok(mut guard) = self.active_handles.lock()
            && !guard.iter().any(|existing| Arc::ptr_eq(existing, handle))
        {
            if self.pause_requested.load(Ordering::Acquire) {
                handle
                    .safepoint_flags
                    .fetch_or(BIT_HOST_PAUSE, Ordering::Release);
            }
            if self.stop_requested.load(Ordering::Acquire) {
                handle
                    .safepoint_flags
                    .fetch_or(BIT_STOP_ABORT, Ordering::Release);
            }
            guard.push(Arc::clone(handle));
        }
    }

    pub(crate) fn unregister_handle(&self, handle: &Arc<VmThreadHandle>) {
        if let Ok(mut guard) = self.active_handles.lock() {
            guard.retain(|existing| !Arc::ptr_eq(existing, handle));
        }
        self.park_condvar.notify_all();
    }

    pub(crate) fn begin_suspendable_call(&self) {
        self.pending_suspendable_pauses
            .fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn end_suspendable_call(&self) {
        self.pending_suspendable_pauses
            .fetch_sub(1, Ordering::AcqRel);
        self.park_condvar.notify_all();
    }

    #[inline(always)]
    pub(crate) fn has_pending_suspendable_pauses(&self) -> bool {
        self.pending_suspendable_pauses.load(Ordering::Acquire) > 0
    }

    pub(crate) fn all_runnable_parked(&self) -> bool {
        if self.pending_suspendable_pauses.load(Ordering::Acquire) > 0 {
            return false;
        }
        let Ok(guard) = self.active_handles.lock() else {
            return true;
        };
        if guard.is_empty() {
            return true;
        }
        guard.iter().all(|handle| {
            let thread_state = handle.get_state();
            thread_state != ThreadState::Running || handle.stw_parked.load(Ordering::Acquire)
        })
    }

    /// Parks the calling OS thread until `pause_requested` is cleared or `stop_requested` is set.
    #[allow(dead_code)]
    pub(crate) fn wait_if_host_paused(&self, handle: &VmThreadHandle) {
        if !self.pause_requested.load(Ordering::Acquire)
            || self.stop_requested.load(Ordering::Acquire)
        {
            return;
        }
        let mut guard = self
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        handle.stw_parked.store(true, Ordering::SeqCst);
        self.parked_threads.fetch_add(1, Ordering::AcqRel);
        if self.pause_requested.load(Ordering::Acquire)
            && self.all_runnable_parked()
            && self.state() == RuntimeLifecycleState::Pausing
        {
            let _ = self.transition_state(
                RuntimeLifecycleState::Pausing,
                RuntimeLifecycleState::Paused,
            );
        }
        self.park_condvar.notify_all();

        while self.pause_requested.load(Ordering::Acquire)
            && !self.stop_requested.load(Ordering::Acquire)
        {
            guard = self
                .park_condvar
                .wait(guard)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        self.parked_threads.fetch_sub(1, Ordering::AcqRel);
        handle.stw_parked.store(false, Ordering::SeqCst);
        drop(guard);
    }

    /// Parks the calling OS thread until `pause_requested` is cleared or `stop_requested` is set,
    /// servicing any host-initiated snapshot request while paused.
    pub(crate) fn wait_if_host_paused_with_vm(&self, handle: &VmThreadHandle, vm: &VirtualMachine) {
        if !self.pause_requested.load(Ordering::Acquire)
            || self.stop_requested.load(Ordering::Acquire)
        {
            return;
        }
        let mut guard = self
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        handle.stw_parked.store(true, Ordering::SeqCst);
        self.parked_threads.fetch_add(1, Ordering::AcqRel);
        if self.pause_requested.load(Ordering::Acquire)
            && self.all_runnable_parked()
            && self.state() == RuntimeLifecycleState::Pausing
        {
            let _ = self.transition_state(
                RuntimeLifecycleState::Pausing,
                RuntimeLifecycleState::Paused,
            );
        }
        self.park_condvar.notify_all();

        while self.pause_requested.load(Ordering::Acquire)
            && !self.stop_requested.load(Ordering::Acquire)
        {
            if self.snapshot_requested.load(Ordering::Acquire) {
                drop(guard);
                let snap = vm.capture_snapshot_with_control(self);
                self.fulfill_snapshot(snap);
                guard = self
                    .park_mutex
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                continue;
            }
            guard = self
                .park_condvar
                .wait(guard)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        self.parked_threads.fetch_sub(1, Ordering::AcqRel);
        handle.stw_parked.store(false, Ordering::SeqCst);
        drop(guard);
    }

    /// Parks the fiber scheduler loop while host pause is active, servicing snapshot requests
    /// when at most one fiber is active.
    pub(crate) fn wait_scheduler_if_host_paused_with_vm(
        &self,
        vm: &VirtualMachine,
        active_fiber_count: usize,
    ) {
        if !self.pause_requested.load(Ordering::Acquire)
            || self.stop_requested.load(Ordering::Acquire)
        {
            return;
        }
        let mut guard = self
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        vm.thread_handle.stw_parked.store(true, Ordering::SeqCst);
        self.parked_threads.fetch_add(1, Ordering::AcqRel);
        if self.pause_requested.load(Ordering::Acquire)
            && self.all_runnable_parked()
            && self.state() == RuntimeLifecycleState::Pausing
        {
            let _ = self.transition_state(
                RuntimeLifecycleState::Pausing,
                RuntimeLifecycleState::Paused,
            );
        }
        self.park_condvar.notify_all();

        while self.pause_requested.load(Ordering::Acquire)
            && !self.stop_requested.load(Ordering::Acquire)
        {
            if self.snapshot_requested.load(Ordering::Acquire) {
                drop(guard);
                let snap = if active_fiber_count > 1 {
                    Err(RuntimeError::ThreadStateError {
                        reason: "Cannot snapshot VM while multiple concurrent fibers are active"
                            .to_string(),
                    })
                } else {
                    vm.capture_snapshot_with_control(self)
                };
                self.fulfill_snapshot(snap);
                guard = self
                    .park_mutex
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                continue;
            }
            guard = self
                .park_condvar
                .wait(guard)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        self.parked_threads.fetch_sub(1, Ordering::AcqRel);
        vm.thread_handle.stw_parked.store(false, Ordering::SeqCst);
        drop(guard);
    }

    /// Parks the fiber scheduler loop while host pause is active.
    #[allow(dead_code)]
    pub(crate) fn wait_scheduler_if_host_paused(&self) {
        if !self.pause_requested.load(Ordering::Acquire)
            || self.stop_requested.load(Ordering::Acquire)
        {
            return;
        }
        let mut guard = self
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.all_runnable_parked() && self.state() == RuntimeLifecycleState::Pausing {
            let _ = self.transition_state(
                RuntimeLifecycleState::Pausing,
                RuntimeLifecycleState::Paused,
            );
        }
        self.park_condvar.notify_all();

        while self.pause_requested.load(Ordering::Acquire)
            && !self.stop_requested.load(Ordering::Acquire)
        {
            guard = self
                .park_condvar
                .wait(guard)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        drop(guard);
    }

    /// Interruptible sleep used by rate-limit pacing on OS threads so live rate changes,
    /// `pause()`, and `stop()` wake immediately instead of blocking for the whole slice.
    pub(crate) fn sleep_interruptible(&self, duration: Duration, observed_generation: u64) {
        if duration.is_zero() {
            return;
        }
        let deadline = Instant::now() + duration;
        let mut guard = self
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if self.pause_requested.load(Ordering::Acquire)
                || self.stop_requested.load(Ordering::Acquire)
                || self.rate_limit_generation.load(Ordering::Acquire) != observed_generation
            {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let remaining = deadline - now;
            let (next_guard, wait_result) = self
                .park_condvar
                .wait_timeout(guard, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard = next_guard;
            if wait_result.timed_out() {
                break;
            }
        }
    }

    /// Marks the active execution as started (`Running`).
    pub(crate) fn mark_running(&self) {
        let _ = self.transition_state(RuntimeLifecycleState::Idle, RuntimeLifecycleState::Running);
    }

    /// Marks the active execution as finished (`Stopped` or `Faulted`) and wakes waiters.
    pub(crate) fn mark_finished(&self, succeeded: bool) {
        self.pause_requested.store(false, Ordering::Release);
        let next = if succeeded || self.stop_requested.load(Ordering::Acquire) {
            RuntimeLifecycleState::Stopped
        } else {
            RuntimeLifecycleState::Faulted
        };
        self.set_state(next);
    }

    fn set_flag_on_all_handles(&self, flag: u32) {
        if let Ok(guard) = self.active_handles.lock() {
            for handle in guard.iter() {
                handle.safepoint_flags.fetch_or(flag, Ordering::Release);
            }
        }
    }

    fn clear_flag_on_all_handles(&self, flag: u32) {
        if let Ok(guard) = self.active_handles.lock() {
            for handle in guard.iter() {
                handle.safepoint_flags.fetch_and(!flag, Ordering::Release);
            }
        }
    }

    fn is_called_from_owned_thread(&self) -> bool {
        let Some(current) = crate::vm::thread::current_active_thread_handle() else {
            return false;
        };
        let Ok(guard) = self.active_handles.lock() else {
            return false;
        };
        guard.iter().any(|handle| Arc::ptr_eq(handle, &current))
    }
}

/// Cloneable, thread-safe host controller governing one [`VirtualMachine`] execution tree.
#[derive(Debug, Clone)]
pub struct RuntimeController {
    state: Arc<RuntimeControlState>,
}

impl RuntimeController {
    pub(crate) fn new(state: Arc<RuntimeControlState>) -> Self {
        Self { state }
    }

    /// Returns `true` when host control / metering is enabled on this execution.
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.state.is_enabled()
    }

    /// Returns the current lifecycle state of the execution.
    #[must_use]
    pub fn state(&self) -> RuntimeLifecycleState {
        self.state.state()
    }

    /// Requests all runnable threads/fibers to pause and blocks until they are parked.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ControlDisabled`] if control/metering is disabled, or
    /// [`RuntimeError::ThreadDeadlock`] if called from inside a thread owned by this VM.
    pub fn pause(&self) -> Result<(), RuntimeError> {
        let _ = self.pause_timeout(Duration::MAX)?;
        Ok(())
    }

    /// Requests all runnable threads/fibers to pause and waits up to `timeout`.
    /// Returns `Ok(true)` if paused (or already paused/terminal), `Ok(false)` on timeout.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ControlDisabled`] if control/metering is disabled, or
    /// [`RuntimeError::ThreadDeadlock`] if called from inside a thread owned by this VM.
    pub fn pause_timeout(&self, timeout: Duration) -> Result<bool, RuntimeError> {
        if !self.state.is_enabled() {
            return Err(RuntimeError::ControlDisabled { operation: "pause" });
        }
        if self.state.is_called_from_owned_thread() {
            return Err(RuntimeError::ThreadDeadlock {
                reason: "Cannot call RuntimeController::pause() from inside a guest thread"
                    .to_string(),
            });
        }
        let current = self.state.state();
        if current == RuntimeLifecycleState::Paused || current.is_terminal() {
            return Ok(true);
        }

        self.state.pause_requested.store(true, Ordering::Release);
        if self.state.stop_requested.load(Ordering::Acquire) {
            self.state.pause_requested.store(false, Ordering::Release);
            return Ok(false);
        }
        self.state.set_flag_on_all_handles(BIT_HOST_PAUSE);
        if self.state.stop_requested.load(Ordering::Acquire) {
            self.state.pause_requested.store(false, Ordering::Release);
            self.state.clear_flag_on_all_handles(BIT_HOST_PAUSE);
            return Ok(false);
        }
        let _ = self.state.transition_state(
            RuntimeLifecycleState::Running,
            RuntimeLifecycleState::Pausing,
        );
        let _ = self
            .state
            .transition_state(RuntimeLifecycleState::Idle, RuntimeLifecycleState::Pausing);
        self.state.park_condvar.notify_all();

        let deadline = Instant::now().checked_add(timeout);
        let mut guard = self
            .state
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            let now_state = self.state.state();
            if now_state == RuntimeLifecycleState::Paused || now_state.is_terminal() {
                return Ok(true);
            }
            if self.state.stop_requested.load(Ordering::Acquire)
                || now_state == RuntimeLifecycleState::Stopping
            {
                return Ok(false);
            }
            if !self.state.pause_requested.load(Ordering::Acquire) {
                return Ok(false);
            }
            if self.state.all_runnable_parked() {
                if !self.state.pause_requested.load(Ordering::Acquire) {
                    return Ok(false);
                }
                let _ = self.state.transition_state(
                    RuntimeLifecycleState::Pausing,
                    RuntimeLifecycleState::Paused,
                );
                let _ = self.state.transition_state(
                    RuntimeLifecycleState::Running,
                    RuntimeLifecycleState::Paused,
                );
                let _ = self
                    .state
                    .transition_state(RuntimeLifecycleState::Idle, RuntimeLifecycleState::Paused);
                let updated = self.state.state();
                return Ok(updated == RuntimeLifecycleState::Paused || updated.is_terminal());
            }
            if let Some(target_deadline) = deadline {
                let now = Instant::now();
                if now >= target_deadline {
                    return Ok(false);
                }
                let wait_step = (target_deadline - now).min(Duration::from_millis(5));
                let (next_guard, _) = self
                    .state
                    .park_condvar
                    .wait_timeout(guard, wait_step)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard = next_guard;
            } else {
                let (next_guard, _) = self
                    .state
                    .park_condvar
                    .wait_timeout(guard, Duration::from_millis(5))
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard = next_guard;
            }
        }
    }

    /// Resumes all paused threads/fibers. Idempotent when already running or stopped.
    pub fn resume(&self) {
        if !self.state.is_enabled() {
            return;
        }
        if self.state.stop_requested.load(Ordering::Acquire) {
            return;
        }
        self.state.pause_requested.store(false, Ordering::Release);
        self.state.clear_flag_on_all_handles(BIT_HOST_PAUSE);
        let _ = self.state.transition_state(
            RuntimeLifecycleState::Paused,
            RuntimeLifecycleState::Running,
        );
        let _ = self.state.transition_state(
            RuntimeLifecycleState::Pausing,
            RuntimeLifecycleState::Running,
        );
        self.state.park_condvar.notify_all();
    }

    /// Requests immediate uncatchable termination of the execution tree.
    /// Automatically wakes parked threads if currently paused.
    pub fn stop(&self) {
        self.state.stop_requested.store(true, Ordering::Release);
        self.state.pause_requested.store(false, Ordering::Release);
        self.state.set_flag_on_all_handles(BIT_STOP_ABORT);
        self.state.clear_flag_on_all_handles(BIT_HOST_PAUSE);
        let mut current = self.state.state();
        while !current.is_terminal() && current != RuntimeLifecycleState::Stopping {
            if self
                .state
                .transition_state(current, RuntimeLifecycleState::Stopping)
            {
                break;
            }
            current = self.state.state();
        }
        self.state.park_condvar.notify_all();
    }

    /// Requests stop and waits up to `timeout` for execution to reach a terminal state.
    /// Returns `Ok(true)` if stopped/faulted, `Ok(false)` on timeout.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadDeadlock`] if called from inside a guest thread.
    pub fn stop_and_wait(&self, timeout: Duration) -> Result<bool, RuntimeError> {
        if self.state.is_called_from_owned_thread() {
            return Err(RuntimeError::ThreadDeadlock {
                reason: "Cannot call RuntimeController::stop_and_wait() from inside a guest thread"
                    .to_string(),
            });
        }
        self.stop();
        let deadline = Instant::now().checked_add(timeout);
        let mut guard = self
            .state
            .park_mutex
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if self.state.state().is_terminal() {
                return Ok(true);
            }
            let wait_step = if let Some(target_deadline) = deadline {
                let now = Instant::now();
                if now >= target_deadline {
                    return Ok(false);
                }
                (target_deadline - now).min(Duration::from_millis(5))
            } else {
                Duration::from_millis(5)
            };
            let (next_guard, _) = self
                .state
                .park_condvar
                .wait_timeout(guard, wait_step)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard = next_guard;
        }
    }

    /// Modifies the speed/rate limiter on the fly (`None` or `Some(0)` = unlimited).
    /// Takes effect on the next slice refill and wakes sleeping pacers immediately.
    pub fn set_rate_limit(&self, ops_per_sec: Option<u64>) {
        let raw = ops_per_sec.unwrap_or(0);
        self.state
            .rate_limit_ops_per_sec
            .store(raw, Ordering::Relaxed);
        self.state
            .rate_limit_generation
            .fetch_add(1, Ordering::Release);
        self.state.park_condvar.notify_all();
    }

    /// Returns the currently configured live rate limit (`None` = unlimited).
    #[must_use]
    pub fn rate_limit(&self) -> Option<u64> {
        self.state.rate_limit_ops_per_sec()
    }

    /// Replaces the instruction budget on the fly (`None` = unlimited).
    pub fn set_instruction_budget(&self, limit: Option<u64>) {
        // Odd/even seqlock: bump to odd before mutating fields, then back to even after
        // so `refill_or_trap_budget` never observes a mismatched (old_gen, new_fields) pair.
        let mut gen_val = self.state.budget_generation.load(Ordering::Acquire);
        loop {
            if (gen_val & 1) == 1 {
                std::hint::spin_loop();
                gen_val = self.state.budget_generation.load(Ordering::Acquire);
                continue;
            }
            if self
                .state
                .budget_generation
                .compare_exchange(
                    gen_val,
                    gen_val.wrapping_add(1),
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
            {
                break;
            }
            gen_val = self.state.budget_generation.load(Ordering::Acquire);
        }
        match limit {
            Some(value) => {
                self.state.budget_limit.store(value, Ordering::Release);
                self.state.budget_remaining.store(value, Ordering::Release);
                self.state.budget_enabled.store(true, Ordering::Release);
            }
            None => {
                self.state.budget_enabled.store(false, Ordering::Release);
                self.state.budget_limit.store(0, Ordering::Release);
                self.state.budget_remaining.store(0, Ordering::Release);
            }
        }
        self.state
            .budget_generation
            .store(gen_val.wrapping_add(2), Ordering::Release);
        self.state.park_condvar.notify_all();
    }

    /// Adds extra instructions to the active shared budget pool.
    pub fn add_instruction_budget(&self, extra_ops: u64) {
        if extra_ops == 0 {
            return;
        }
        if self.state.budget_enabled.load(Ordering::Acquire) {
            let _ = self.state.budget_remaining.try_update(
                Ordering::AcqRel,
                Ordering::Acquire,
                |cur| Some(cur.saturating_add(extra_ops)),
            );
            let _ =
                self.state
                    .budget_limit
                    .try_update(Ordering::Relaxed, Ordering::Relaxed, |cur| {
                        Some(cur.saturating_add(extra_ops))
                    });
        }
    }

    /// Returns the remaining shared instruction budget if enabled.
    #[must_use]
    pub fn remaining_budget(&self) -> Option<u64> {
        if self.state.budget_enabled.load(Ordering::Acquire) {
            Some(self.state.budget_remaining.load(Ordering::Acquire))
        } else {
            None
        }
    }

    /// Returns the total instructions flushed across all threads/fibers in this execution.
    #[must_use]
    pub fn executed_instructions(&self) -> u64 {
        self.state.executed_instructions.load(Ordering::Relaxed)
    }

    /// Returns the most recently sampled live heap usage in bytes.
    #[must_use]
    pub fn heap_used_bytes(&self) -> u64 {
        self.state.heap_used_bytes.load(Ordering::Relaxed)
    }
}

/// Host wrapper owning a [`RuntimeContext`] and managing `start()`, `stop()`, `wait()`, and `restart()`.
///
/// Each `restart()` stops the running execution, drops the old [`VirtualMachine`] cleanly
/// (releasing all heap/ARC allocations), resets the controller state from the immutable
/// [`RuntimeContext`] options, and spawns a fresh [`VirtualMachine`].
pub struct ManagedRuntime {
    context: Arc<RuntimeContext>,
    controller: RuntimeController,
    worker: Option<JoinHandle<Result<Value, RuntimeError>>>,
    restored_vm: Option<VirtualMachine>,
    last_error: Option<RuntimeError>,
}

impl ManagedRuntime {
    /// Creates a new [`ManagedRuntime`] ready for [`Self::start`].
    #[must_use]
    pub fn new(context: Arc<RuntimeContext>) -> Self {
        let initial_rate = context.resolve_rate_limit();
        let initial_budget = context.options.instruction_budget;
        let enabled =
            context.options.controllable || initial_budget.is_some() || initial_rate.is_some();
        let state = Arc::new(RuntimeControlState::new(
            enabled,
            initial_budget,
            initial_rate,
        ));
        Self {
            context,
            controller: RuntimeController::new(state),
            worker: None,
            restored_vm: None,
            last_error: None,
        }
    }

    /// Restores a paused [`ManagedRuntime`] from snapshot bytes produced by [`Self::snapshot`].
    ///
    /// The returned runtime starts in [`RuntimeLifecycleState::Paused`] with its controller
    /// metrics restored. Re-register any required host native callbacks via
    /// [`Self::register_native_c`], then call [`Self::start`] and [`RuntimeController::resume`]
    /// (in either order) followed by [`Self::wait`] to continue execution from the exact
    /// paused instruction.
    ///
    /// # Errors
    /// Returns [`RuntimeError::BinaryLoadError`] if the snapshot is malformed, truncated,
    /// has an unsupported version, fails SHA-256 checksum verification, or contains invalid
    /// VM state.
    pub fn restore(snapshot_bytes: &[u8]) -> Result<Self, RuntimeError> {
        let (vm, context, control) = VirtualMachine::restore_from_snapshot(snapshot_bytes)?;
        Ok(Self {
            context,
            controller: RuntimeController::new(control),
            worker: None,
            restored_vm: Some(vm),
            last_error: None,
        })
    }

    /// Captures a versioned, SHA-256-checksummed snapshot of a **paused** [`ManagedRuntime`].
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if the runtime is not paused, multiple
    /// concurrent threads/fibers are active, or the snapshot request times out.
    pub fn snapshot(&mut self) -> Result<Vec<u8>, RuntimeError> {
        let state = self.controller.state();
        if let Some(ref vm) = self.restored_vm {
            if state != RuntimeLifecycleState::Paused {
                return Err(RuntimeError::ThreadStateError {
                    reason: format!(
                        "Cannot snapshot ManagedRuntime in state {state:?} (must be Paused)"
                    ),
                });
            }
            return vm.capture_snapshot_with_control(&self.controller.state);
        }
        if !self.is_running() || state != RuntimeLifecycleState::Paused {
            return Err(RuntimeError::ThreadStateError {
                reason: format!(
                    "Cannot snapshot ManagedRuntime in state {state:?} (must be running and Paused)"
                ),
            });
        }
        self.controller
            .state
            .request_snapshot(Duration::from_secs(5))
    }

    /// Returns a cloneable [`RuntimeController`] bound to the active (or next) run.
    #[must_use]
    pub fn controller(&self) -> RuntimeController {
        self.controller.clone()
    }

    /// Returns `true` if a managed execution thread is currently active.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }

    /// Returns the most recent runtime error, if the last run faulted.
    #[must_use]
    pub fn last_error(&self) -> Option<&RuntimeError> {
        self.last_error.as_ref()
    }

    /// Registers a host C-ABI native callback on the underlying [`RuntimeContext`].
    ///
    /// Must be called while the managed runtime is idle (not running).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if the runtime is running or its context
    /// is currently shared.
    pub fn register_native_c(
        &mut self,
        symbol: impl Into<String>,
        callback: crate::NativeCFunctionPtr,
    ) -> Result<(), RuntimeError> {
        if self.is_running() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot register native callbacks while ManagedRuntime is running"
                    .to_string(),
            });
        }
        if let Some(ref mut vm) = self.restored_vm {
            let mut reg = (*vm.native_registry).clone();
            reg.register_c(symbol, callback);
            vm.native_registry = Arc::new(reg);
            vm.extern_call_cache.clear();
            return Ok(());
        }
        let Some(ctx) = Arc::get_mut(&mut self.context) else {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot register native callbacks while RuntimeContext is shared"
                    .to_string(),
            });
        };
        ctx.native_registry.register_c(symbol, callback);
        Ok(())
    }

    /// Registers a suspendable host C-ABI native callback executed via
    /// [`crate::vm::fiber::run_blocking_suspendable`].
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if the runtime is running or its context
    /// is currently shared.
    pub fn register_native_suspendable_c(
        &mut self,
        symbol: impl Into<String>,
        spec: crate::native::ffi::SuspendableNativeSpec,
    ) -> Result<(), RuntimeError> {
        if self.is_running() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot register native callbacks while ManagedRuntime is running"
                    .to_string(),
            });
        }
        if let Some(ref mut vm) = self.restored_vm {
            let mut reg = (*vm.native_registry).clone();
            reg.register_suspendable_c(symbol, spec);
            vm.native_registry = Arc::new(reg);
            vm.extern_call_cache.clear();
            return Ok(());
        }
        let Some(ctx) = Arc::get_mut(&mut self.context) else {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot register native callbacks while RuntimeContext is shared"
                    .to_string(),
            });
        };
        ctx.native_registry.register_suspendable_c(symbol, spec);
        Ok(())
    }

    /// Stores a serialized native suspend/resume payload for `(thread_id, call_depth)` on a
    /// restored (idle) managed runtime prior to [`Self::start`].
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if no restored VM is attached.
    pub fn set_native_payload(
        &mut self,
        thread_id: u64,
        call_depth: u32,
        payload: Vec<u8>,
    ) -> Result<(), RuntimeError> {
        if self.is_running() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot set native payload while ManagedRuntime is running".to_string(),
            });
        }
        let Some(ref mut vm) = self.restored_vm else {
            return Err(RuntimeError::ThreadStateError {
                reason: "No restored VM attached to ManagedRuntime".to_string(),
            });
        };
        vm.set_native_payload(thread_id, call_depth, payload);
        Ok(())
    }

    /// Removes and returns a saved native suspend/resume payload for `(thread_id, call_depth)`
    /// from a restored (idle) managed runtime.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if the runtime is running or has no restored VM.
    pub fn take_native_payload(
        &mut self,
        thread_id: u64,
        call_depth: u32,
    ) -> Result<Option<Vec<u8>>, RuntimeError> {
        if self.is_running() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot take native payload while ManagedRuntime is running".to_string(),
            });
        }
        let Some(ref mut vm) = self.restored_vm else {
            return Err(RuntimeError::ThreadStateError {
                reason: "No restored VM attached to ManagedRuntime".to_string(),
            });
        };
        Ok(vm.take_native_payload(thread_id, call_depth))
    }

    /// Starts executing the program on a dedicated host thread governed by [`Self::controller`].
    ///
    /// If this runtime was created via [`Self::restore`], spawns the restored VM which stays
    /// parked until [`RuntimeController::resume`] is called (or continues immediately if
    /// `resume()` was already called prior to `start()`).
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if already running or
    /// [`RuntimeError::ThreadSpawnFailed`] if the host thread cannot be spawned.
    pub fn start(&mut self) -> Result<(), RuntimeError> {
        if self.is_running() {
            return Err(RuntimeError::ThreadStateError {
                reason: "ManagedRuntime is already running".to_string(),
            });
        }
        // Reap any previously finished handle.
        if let Some(prev) = self.worker.take() {
            match prev.join() {
                Ok(Ok(_)) => {}
                Ok(Err(err)) => self.last_error = Some(err),
                Err(_) => {}
            }
        }
        self.last_error = None;
        if let Some(mut restored_vm) = self.restored_vm.take() {
            let handle = std::thread::Builder::new()
                .name("solix-managed-runtime".to_string())
                .spawn(move || restored_vm.resume_from_snapshot())
                .map_err(|err| RuntimeError::ThreadSpawnFailed {
                    reason: format!("Failed to spawn restored ManagedRuntime host thread: {err}"),
                })?;
            self.worker = Some(handle);
            return Ok(());
        }
        let context = Arc::clone(&self.context);
        let control_state = Arc::clone(&self.controller.state);
        control_state.stop_requested.store(false, Ordering::Release);
        control_state
            .pause_requested
            .store(false, Ordering::Release);
        control_state.set_state(RuntimeLifecycleState::Idle);

        let handle = std::thread::Builder::new()
            .name("solix-managed-runtime".to_string())
            .spawn(move || {
                let mut vm = VirtualMachine::new_with_control(context, control_state);
                vm.run()
            })
            .map_err(|err| RuntimeError::ThreadSpawnFailed {
                reason: format!("Failed to spawn ManagedRuntime host thread: {err}"),
            })?;
        self.worker = Some(handle);
        Ok(())
    }

    /// Waits for the active run to finish and returns its result.
    ///
    /// # Errors
    /// Returns [`RuntimeError::ThreadStateError`] if no run is active, or the VM's error.
    pub fn wait(&mut self) -> Result<Value, RuntimeError> {
        let Some(handle) = self.worker.take() else {
            return Err(RuntimeError::ThreadStateError {
                reason: "ManagedRuntime has no active execution to wait on".to_string(),
            });
        };
        match handle.join() {
            Ok(result) => {
                if let Err(ref err) = result {
                    self.last_error = Some(err.clone());
                }
                result
            }
            Err(_) => {
                let err = RuntimeError::ThreadAborted {
                    thread_id: 0,
                    reason: "ManagedRuntime host thread panicked".to_string(),
                };
                self.last_error = Some(err.clone());
                Err(err)
            }
        }
    }

    /// Stops the active run and waits up to `timeout` for clean shutdown.
    ///
    /// # Errors
    /// Returns [`RuntimeError`] if called from inside a guest thread.
    pub fn stop(&mut self, timeout: Duration) -> Result<bool, RuntimeError> {
        if self.worker.is_none() {
            return Ok(true);
        }
        let stopped = self.controller.stop_and_wait(timeout)?;
        if stopped
            && let Some(handle) = self.worker.take()
            && let Ok(Err(err)) = handle.join()
        {
            self.last_error = Some(err);
        }
        Ok(stopped)
    }

    /// Cleanly stops any active run, resets controller state from `RuntimeContext` options,
    /// and starts a fresh [`VirtualMachine`].
    ///
    /// # Errors
    /// Returns [`RuntimeError`] if stopping times out or spawning the fresh run fails.
    pub fn restart(&mut self, timeout: Duration) -> Result<(), RuntimeError> {
        if !self.stop(timeout)? {
            return Err(RuntimeError::ThreadStateError {
                reason: "Timed out waiting for ManagedRuntime to stop before restart".to_string(),
            });
        }
        self.restored_vm = None;
        let initial_rate = self.context.resolve_rate_limit();
        let initial_budget = self.context.options.instruction_budget;
        let enabled =
            self.context.options.controllable || initial_budget.is_some() || initial_rate.is_some();
        let fresh_state = Arc::new(RuntimeControlState::new(
            enabled,
            initial_budget,
            initial_rate,
        ));
        self.controller = RuntimeController::new(fresh_state);
        self.start()
    }
}

impl Drop for ManagedRuntime {
    fn drop(&mut self) {
        if let Some(handle) = self.worker.take() {
            self.controller.stop();
            let _ = handle.join();
        }
    }
}
