//! Stackful fiber scheduler (`corosensei`) multiplexing Solix tasks onto a single OS thread.
//!
//! This is the only new module in `solix-runtime` permitted to use `unsafe` (strictly
//! scoped to `corosensei` trampoline execution and thread-local yielder lifetime guards).
//! Every other module involved in thread scheduling stays `#![forbid(unsafe_code)]`.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::exceptions::RuntimeError;
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use crate::vm::thread::{FiberWaiter, ThreadState, VmSyncWaitQueue, VmThreadHandle};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// Default stack size per fiber (2 MiB virtual, lazily faulted by the OS —
/// gives headroom for Cranelift ISLE lowering and deep C/OpenGL drivers like Raylib/NVIDIA
/// while small fibers only commit the few pages they actually touch).
pub const DEFAULT_FIBER_STACK_BYTES: usize = 2 * 1024 * 1024;

/// Maximum number of idle stacks retained in the per-scheduler reuse pool.
const MAX_POOLED_STACKS: usize = 64;

/// Number of safepoint polls before cooperatively yielding the active fiber.
pub const DEFAULT_FIBER_YIELD_POLLS: u32 = 1024;

/// Reason a running fiber voluntarily or cooperatively yielded back to its scheduler.
#[derive(Debug)]
pub enum FiberYieldReason {
    /// Cooperative preemption after exhausting the poll quantum.
    Preempt,
    /// Explicit `Thread::yield_now()` call.
    YieldNow,
    /// Sleep until the given monotonic deadline.
    Sleep { deadline: Instant },
    /// Waiting for another thread or fiber to terminate.
    WaitThread {
        target: Arc<VmThreadHandle>,
        deadline: Option<Instant>,
        wake_on_stop: bool,
    },
    /// Waiting on a `VmSyncWaitQueue` (`Mutex` contention or `ConditionVariable::wait`).
    WaitQueue {
        queue: Arc<VmSyncWaitQueue>,
        epoch: u64,
        already_counted: bool,
        deadline: Option<Instant>,
    },
    /// Waiting for an offloaded blocking native call on the lazy blocking worker pool.
    WaitBlocking {
        done_flag: Arc<AtomicBool>,
        suspendable: bool,
    },
    /// Host-side `RuntimeController::pause()` requested; scheduler parks until resumed/stopped.
    HostPaused,
    /// Fiber completed execution (or trapped with a runtime error).
    Finished(Result<Value, RuntimeError>),
}

/// Entry closure executed on a fiber's own stack with mutable access to the shared VM.
pub type FiberEntryFn = Box<dyn FnOnce(&mut VirtualMachine) -> Result<Value, RuntimeError>>;

/// Returns `true` when this target and feature set supports `corosensei` stackful fibers.
#[must_use]
pub const fn fibers_supported() -> bool {
    cfg!(all(
        feature = "fibers",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(target_family = "wasm")
    ))
}

#[cfg(all(
    feature = "fibers",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(target_family = "wasm")
))]
mod imp {
    use super::*;
    use crate::frame::CallFrame;
    use crate::vm::thread::ActiveThreadScopeGuard;
    use corosensei::stack::DefaultStack;
    use corosensei::{Coroutine, CoroutineResult, Yielder};
    use std::cell::Cell;
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
    use std::ffi::c_void;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::Ordering;
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::Duration;

    /// Maximum concurrent threads spawned by the lazy blocking worker pool.
    const MAX_BLOCKING_WORKERS: usize = 128;

    /// Idle timeout before an unused blocking worker thread exits cleanly.
    const BLOCKING_IDLE_TIMEOUT: Duration = Duration::from_secs(15);

    struct BlockingJob {
        job_id: u64,
        work: unsafe extern "C" fn(*mut c_void),
        user_data_addr: usize,
        done_flag: Arc<AtomicBool>,
        unparker: std::thread::Thread,
    }

    struct BlockingPoolState {
        pending_jobs: VecDeque<BlockingJob>,
        idle_workers: usize,
        live_workers: usize,
        next_job_id: u64,
    }

    struct BlockingPool {
        state: Mutex<BlockingPoolState>,
        available: Condvar,
    }

    impl BlockingPool {
        fn new() -> Self {
            Self {
                state: Mutex::new(BlockingPoolState {
                    pending_jobs: VecDeque::new(),
                    idle_workers: 0,
                    live_workers: 0,
                    next_job_id: 1,
                }),
                available: Condvar::new(),
            }
        }

        fn execute_job(job: BlockingJob) {
            let work_fn = job.work;
            let data_addr = job.user_data_addr;
            let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
                work_fn(data_addr as *mut c_void);
            }));
            job.done_flag.store(true, Ordering::Release);
            job.unparker.unpark();
        }

        fn submit(self: &Arc<Self>, mut job: BlockingJob) -> Result<(), BlockingJob> {
            let worker_index;
            {
                let mut guard = self
                    .state
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                job.job_id = guard.next_job_id;
                guard.next_job_id = guard.next_job_id.wrapping_add(1).max(1);
                // Count already-queued pending jobs against idle workers so bursts spawn
                // enough threads even before woken workers re-acquire `self.state`.
                if guard.idle_workers <= guard.pending_jobs.len()
                    && guard.live_workers < MAX_BLOCKING_WORKERS
                {
                    guard.live_workers += 1;
                    worker_index = guard.live_workers;
                } else {
                    guard.pending_jobs.push_back(job);
                    self.available.notify_one();
                    return Ok(());
                }
            }
            let pool_ref = Arc::clone(self);
            let initial_job = Arc::new(Mutex::new(Some(job)));
            let worker_initial_job = Arc::clone(&initial_job);
            let spawn_result = std::thread::Builder::new()
                .name(format!("solix-blocking-{worker_index}"))
                .spawn(move || {
                    let first_job = worker_initial_job
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take();
                    if let Some(first_job) = first_job {
                        Self::execute_job(first_job);
                    }
                    pool_ref.worker_loop();
                });
            match spawn_result {
                Ok(_) => Ok(()),
                Err(_) => {
                    let mut guard = self
                        .state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    guard.live_workers = guard.live_workers.saturating_sub(1);
                    let failed_job = initial_job
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take();
                    if let Some(failed_job) = failed_job {
                        if guard.live_workers > 0 {
                            guard.pending_jobs.push_back(failed_job);
                            self.available.notify_one();
                            Ok(())
                        } else {
                            Err(failed_job)
                        }
                    } else {
                        Ok(())
                    }
                }
            }
        }

        fn worker_loop(&self) {
            loop {
                let maybe_job = {
                    let mut guard = self
                        .state
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let mut timed_out = false;
                    while guard.pending_jobs.is_empty() {
                        if timed_out {
                            guard.live_workers = guard.live_workers.saturating_sub(1);
                            return;
                        }
                        guard.idle_workers += 1;
                        let (next_guard, wait_result) = self
                            .available
                            .wait_timeout(guard, BLOCKING_IDLE_TIMEOUT)
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        guard = next_guard;
                        guard.idle_workers = guard.idle_workers.saturating_sub(1);
                        timed_out = wait_result.timed_out();
                    }
                    guard.pending_jobs.pop_front()
                };
                if let Some(job) = maybe_job {
                    Self::execute_job(job);
                }
            }
        }
    }

    fn global_blocking_pool() -> &'static Arc<BlockingPool> {
        static POOL: OnceLock<Arc<BlockingPool>> = OnceLock::new();
        POOL.get_or_init(|| Arc::new(BlockingPool::new()))
    }

    struct ActiveFiberFrame {
        yielder_ptr: *const Yielder<FiberResume, FiberYieldReason>,
        fiber_id: u64,
        handle_ptr: *const VmThreadHandle,
        poll_countdown: u32,
        yield_count: u64,
    }

    thread_local! {
        static ACTIVE_FIBER_CTX: Cell<*mut ActiveFiberFrame> = const { Cell::new(std::ptr::null_mut()) };
    }

    #[derive(Clone, Copy)]
    enum FiberResume {
        Start(*mut VirtualMachine),
        Continue,
    }

    /// Small per-fiber VM execution state swapped into the single shared `VirtualMachine`.
    struct FiberExecState {
        register_stack: Vec<Value>,
        call_frames: Vec<CallFrame>,
        active_destructors: HashSet<u32>,
        pending_jit_exception: Option<Value>,
        capture_pending_exception: bool,
        pending_native_error: Option<RuntimeError>,
        thread_handle: Arc<VmThreadHandle>,
        safepoint_countdown: u32,
        abort_budget_remaining: u64,
        destructor_abort_polls: u32,
        pending_abort: bool,
        last_return_value: Value,
    }

    impl FiberExecState {
        fn new(thread_handle: Arc<VmThreadHandle>) -> Self {
            Self {
                register_stack: Vec::with_capacity(64),
                call_frames: Vec::with_capacity(8),
                active_destructors: HashSet::new(),
                pending_jit_exception: None,
                capture_pending_exception: false,
                pending_native_error: None,
                thread_handle,
                safepoint_countdown: crate::vm::thread::DEFAULT_SAFEPOINT_POLL_INTERVAL,
                abort_budget_remaining: 0,
                destructor_abort_polls: 0,
                pending_abort: false,
                last_return_value: Value::Null,
            }
        }

        fn swap_with_vm(&mut self, vm: &mut VirtualMachine) {
            std::mem::swap(&mut self.register_stack, &mut vm.register_stack);
            std::mem::swap(&mut self.call_frames, &mut vm.call_frames);
            std::mem::swap(&mut self.active_destructors, &mut vm.active_destructors);
            std::mem::swap(
                &mut self.pending_jit_exception,
                &mut vm.pending_jit_exception,
            );
            std::mem::swap(
                &mut self.capture_pending_exception,
                &mut vm.capture_pending_exception,
            );
            std::mem::swap(&mut self.pending_native_error, &mut vm.pending_native_error);
            std::mem::swap(&mut self.thread_handle, &mut vm.thread_handle);
            std::mem::swap(&mut self.safepoint_countdown, &mut vm.safepoint_countdown);
            std::mem::swap(
                &mut self.abort_budget_remaining,
                &mut vm.abort_budget_remaining,
            );
            std::mem::swap(
                &mut self.destructor_abort_polls,
                &mut vm.destructor_abort_polls,
            );
            std::mem::swap(&mut self.pending_abort, &mut vm.pending_abort);
            std::mem::swap(&mut self.last_return_value, &mut vm.last_return_value);
        }
    }

    type FiberCoroutine = Coroutine<FiberResume, FiberYieldReason, FiberYieldReason, DefaultStack>;

    struct FiberTask {
        fiber_id: u64,
        handle: Arc<VmThreadHandle>,
        exec: FiberExecState,
        coroutine: Option<FiberCoroutine>,
        saved_active_ctx: *mut ActiveFiberFrame,
        started: bool,
        is_root: bool,
    }

    struct WaitThreadEntry {
        target: Arc<VmThreadHandle>,
        wake_flag: Arc<AtomicBool>,
        deadline: Option<Instant>,
        wake_on_stop: bool,
    }

    struct WaitQueueEntry {
        queue: Arc<VmSyncWaitQueue>,
        wake_flag: Arc<AtomicBool>,
        already_counted: bool,
        deadline: Option<Instant>,
    }

    /// Single-OS-thread cooperative/preemptive scheduler backed by `corosensei` fibers.
    pub struct FiberScheduler {
        tasks: HashMap<u64, FiberTask>,
        ready_queue: VecDeque<u64>,
        sleep_queue: BinaryHeap<Reverse<(Instant, u64)>>,
        waiting_threads: HashMap<u64, WaitThreadEntry>,
        waiting_queues: HashMap<u64, WaitQueueEntry>,
        waiting_blocking: HashMap<u64, (Arc<AtomicBool>, bool)>,
        scratch_woken: Vec<u64>,
        stack_pool: Vec<DefaultStack>,
        next_fiber_id: u64,
        scheduler_thread: std::thread::Thread,
    }

    impl std::fmt::Debug for FiberScheduler {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter
                .debug_struct("FiberScheduler")
                .field("active_tasks", &self.tasks.len())
                .field("ready_count", &self.ready_queue.len())
                .field("sleeping_count", &self.sleep_queue.len())
                .field("pooled_stacks", &self.stack_pool.len())
                .finish()
        }
    }

    impl Default for FiberScheduler {
        fn default() -> Self {
            Self::new()
        }
    }

    impl FiberScheduler {
        /// Creates an empty fiber scheduler pinned to the calling OS thread.
        #[must_use]
        pub fn new() -> Self {
            Self {
                tasks: HashMap::new(),
                ready_queue: VecDeque::new(),
                sleep_queue: BinaryHeap::new(),
                waiting_threads: HashMap::new(),
                waiting_queues: HashMap::new(),
                waiting_blocking: HashMap::new(),
                scratch_woken: Vec::new(),
                stack_pool: Vec::new(),
                next_fiber_id: 1,
                scheduler_thread: std::thread::current(),
            }
        }

        fn allocate_stack(&mut self, requested_bytes: usize) -> Result<DefaultStack, RuntimeError> {
            let stack_bytes = if requested_bytes > 0 {
                requested_bytes
            } else {
                DEFAULT_FIBER_STACK_BYTES
            };
            if stack_bytes == DEFAULT_FIBER_STACK_BYTES
                && let Some(reused) = self.stack_pool.pop()
            {
                return Ok(reused);
            }
            DefaultStack::new(stack_bytes).map_err(|io_err| RuntimeError::ThreadSpawnFailed {
                reason: format!("Failed to allocate fiber stack ({stack_bytes} bytes): {io_err}"),
            })
        }

        fn recycle_stack(&mut self, stack: DefaultStack) {
            if self.stack_pool.len() < MAX_POOLED_STACKS {
                self.stack_pool.push(stack);
            }
        }

        /// Enqueues a new fiber onto this scheduler's ready queue.
        pub fn spawn_fiber(
            &mut self,
            handle: Arc<VmThreadHandle>,
            entry_fn: FiberEntryFn,
            requested_stack_bytes: usize,
            is_root: bool,
        ) -> Result<u64, RuntimeError> {
            let fiber_id = self.next_fiber_id;
            self.next_fiber_id = self.next_fiber_id.wrapping_add(1).max(1);
            let stack = self.allocate_stack(requested_stack_bytes)?;
            let handle_for_body = Arc::clone(&handle);

            let coroutine = Coroutine::with_stack(stack, move |yielder, resume| {
                let FiberResume::Start(vm_ptr) = resume else {
                    return FiberYieldReason::Finished(Err(RuntimeError::ThreadStateError {
                        reason: "Fiber resumed without initial VM pointer".to_string(),
                    }));
                };
                let mut active_frame = ActiveFiberFrame {
                    yielder_ptr: std::ptr::from_ref(yielder),
                    fiber_id,
                    handle_ptr: Arc::as_ptr(&handle_for_body),
                    poll_countdown: DEFAULT_FIBER_YIELD_POLLS,
                    yield_count: 0,
                };
                // Scheduler saves/restores ACTIVE_FIBER_CTX and ACTIVE_VM_THREAD_STACK around
                // every `coroutine.resume(...)`, so we never chain TLS guards across yields.
                ACTIVE_FIBER_CTX.with(|cell| cell.set(std::ptr::from_mut(&mut active_frame)));
                // Only transition New -> Running so a stop/abort issued before first resume is preserved.
                let _ = handle_for_body.state.compare_exchange(
                    ThreadState::New as u8,
                    ThreadState::Running as u8,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                );

                // Safety: the scheduler guarantees exclusive access to `*vm_ptr` whenever this
                // fiber is actively executing, swapping `FiberExecState` out across every suspend.
                let vm_ref = unsafe { &mut *vm_ptr };
                let caught = catch_unwind(AssertUnwindSafe(|| entry_fn(vm_ref)));
                let outcome = match caught {
                    Ok(result) => result,
                    Err(panic_payload) => {
                        let message = panic_payload
                            .downcast_ref::<&str>()
                            .map(|msg| (*msg).to_string())
                            .or_else(|| panic_payload.downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "unknown host panic inside fiber".to_string());
                        Err(RuntimeError::ThreadStateError {
                            reason: format!("Uncaught panic inside fiber: {message}"),
                        })
                    }
                };
                FiberYieldReason::Finished(outcome)
            });

            handle.set_fiber_scheduler_unparker(self.scheduler_thread.clone());
            // Mark newly queued fibers parked so mixed-mode STW pauses don't wait 250ms for them.
            handle.stw_parked.store(true, Ordering::Release);
            let task = FiberTask {
                fiber_id,
                handle,
                exec: FiberExecState::new(Arc::new(VmThreadHandle::dummy_placeholder())),
                coroutine: Some(coroutine),
                saved_active_ctx: std::ptr::null_mut(),
                started: false,
                is_root,
            };
            self.tasks.insert(fiber_id, task);
            self.ready_queue.push_back(fiber_id);
            Ok(fiber_id)
        }

        fn cleanup_detached_handle(
            vm_ref: &mut VirtualMachine,
            handle: &crate::vm::thread::VmThreadHandle,
        ) {
            // Dekker ordering: caller must invoke `mark_thread_finished(handle)` before this.
            if handle.handle_dropped.load(Ordering::SeqCst) {
                if let Some(record) = handle
                    .uncaught_exception
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take()
                    && let Value::Ref(addr) = record.exception_value
                    && addr > 0
                {
                    let _ = vm_ref.release_reference(addr);
                }
                if let Some(Value::Ref(addr)) = handle
                    .uncaught_handler
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take()
                    && addr > 0
                {
                    let _ = vm_ref.release_reference(addr);
                }
                vm_ref.thread_manager.remove_thread(handle.thread_id);
            }
        }

        fn drain_expired_and_woken(&mut self) {
            if self.sleep_queue.is_empty()
                && self.waiting_threads.is_empty()
                && self.waiting_queues.is_empty()
                && self.waiting_blocking.is_empty()
            {
                return;
            }
            let now = if !self.sleep_queue.is_empty()
                || !self.waiting_threads.is_empty()
                || !self.waiting_queues.is_empty()
            {
                Some(Instant::now())
            } else {
                None
            };

            if let Some(current_time) = now {
                while let Some(&Reverse((deadline, fiber_id))) = self.sleep_queue.peek() {
                    if deadline > current_time {
                        break;
                    }
                    self.sleep_queue.pop();
                    if self.tasks.contains_key(&fiber_id) {
                        self.ready_queue.push_back(fiber_id);
                    }
                }
            }

            if !self.waiting_threads.is_empty() {
                let current_time = now.unwrap_or_else(Instant::now);
                self.scratch_woken.clear();
                for (fiber_id, entry) in &self.waiting_threads {
                    let expired = entry.deadline.is_some_and(|dl| current_time >= dl);
                    let flag_set = entry.wake_flag.load(Ordering::Acquire);
                    let finished = entry.target.get_state() == ThreadState::Terminated;
                    let stopped = entry.wake_on_stop
                        && self.tasks.get(fiber_id).is_some_and(|task| {
                            let flags = task.handle.safepoint_flags.load(Ordering::Acquire);
                            (flags & crate::vm::thread::BIT_STOP_ABORT) != 0
                                || ((flags & crate::vm::thread::BIT_STOP_INTERRUPT) != 0
                                    && (flags & crate::vm::thread::BIT_INTERRUPT_DELIVERED) == 0)
                        });
                    if expired || flag_set || finished || stopped {
                        self.scratch_woken.push(*fiber_id);
                    }
                }
                for index in 0..self.scratch_woken.len() {
                    let fiber_id = self.scratch_woken[index];
                    if let Some(entry) = self.waiting_threads.remove(&fiber_id) {
                        entry.target.unregister_fiber_waiter(fiber_id);
                    }
                    if self.tasks.contains_key(&fiber_id) {
                        self.ready_queue.push_back(fiber_id);
                    }
                }
            }

            if !self.waiting_queues.is_empty() {
                let current_time = now.unwrap_or_else(Instant::now);
                self.scratch_woken.clear();
                for (fiber_id, entry) in &self.waiting_queues {
                    let expired = entry.deadline.is_some_and(|dl| current_time >= dl);
                    let flag_set = entry.wake_flag.load(Ordering::Acquire);
                    let stopped = self.tasks.get(fiber_id).is_some_and(|task| {
                        let flags = task.handle.safepoint_flags.load(Ordering::Acquire);
                        (flags & crate::vm::thread::BIT_STOP_ABORT) != 0
                            || ((flags & crate::vm::thread::BIT_STOP_INTERRUPT) != 0
                                && (flags & crate::vm::thread::BIT_INTERRUPT_DELIVERED) == 0)
                    });
                    if expired || flag_set || stopped {
                        self.scratch_woken.push(*fiber_id);
                    }
                }
                for index in 0..self.scratch_woken.len() {
                    let fiber_id = self.scratch_woken[index];
                    if let Some(entry) = self.waiting_queues.remove(&fiber_id) {
                        if entry.already_counted {
                            entry.queue.unregister_fiber_waiter_only(fiber_id);
                        } else {
                            entry.queue.unregister_fiber_waiter(fiber_id);
                        }
                    }
                    if self.tasks.contains_key(&fiber_id) {
                        self.ready_queue.push_back(fiber_id);
                    }
                }
            }

            if !self.waiting_blocking.is_empty() {
                self.scratch_woken.clear();
                for (fiber_id, (done_flag, _)) in &self.waiting_blocking {
                    if done_flag.load(Ordering::Acquire) {
                        self.scratch_woken.push(*fiber_id);
                    }
                }
                for index in 0..self.scratch_woken.len() {
                    let fiber_id = self.scratch_woken[index];
                    self.waiting_blocking.remove(&fiber_id);
                    if self.tasks.contains_key(&fiber_id) {
                        self.ready_queue.push_back(fiber_id);
                    }
                }
            }
        }

        fn next_deadline(&self) -> Option<Instant> {
            let mut earliest = self.sleep_queue.peek().map(|Reverse((dl, _))| *dl);
            for entry in self.waiting_threads.values() {
                if let Some(dl) = entry.deadline {
                    earliest = Some(earliest.map_or(dl, |cur| cur.min(dl)));
                }
            }
            for entry in self.waiting_queues.values() {
                if let Some(dl) = entry.deadline {
                    earliest = Some(earliest.map_or(dl, |cur| cur.min(dl)));
                }
            }
            earliest
        }

        /// Runs the scheduler loop until the root fiber finishes (or all fibers finish).
        pub fn run_until_complete(
            &mut self,
            vm: &mut VirtualMachine,
            root_fiber_id: u64,
        ) -> Result<Value, RuntimeError> {
            let mut root_outcome: Option<Result<Value, RuntimeError>> = None;
            let vm_ptr = std::ptr::from_mut(vm);

            while !self.tasks.is_empty() {
                // Host-side controller pause/stop coordination at scheduler boundary.
                {
                    let vm_ctrl = unsafe { &*vm_ptr };
                    if vm_ctrl.control.stop_requested() {
                        for task in self.tasks.values() {
                            task.handle
                                .safepoint_flags
                                .fetch_or(crate::vm::thread::BIT_STOP_ABORT, Ordering::Release);
                        }
                        self.scratch_woken.clear();
                        for (&fiber_id, &(_, suspendable)) in &self.waiting_blocking {
                            if suspendable {
                                self.scratch_woken.push(fiber_id);
                            }
                        }
                        for index in 0..self.scratch_woken.len() {
                            let woken_id = self.scratch_woken[index];
                            self.waiting_blocking.remove(&woken_id);
                            if self.tasks.contains_key(&woken_id) {
                                self.ready_queue.push_front(woken_id);
                            }
                        }
                    } else if vm_ctrl.control.pause_requested() {
                        self.scratch_woken.clear();
                        for (&fiber_id, &(_, suspendable)) in &self.waiting_blocking {
                            if suspendable {
                                self.scratch_woken.push(fiber_id);
                            }
                        }
                        if !self.scratch_woken.is_empty() {
                            // Wake only fibers waiting on suspendable blocking workers so they
                            // invoke `on_pause` and persist `native_payloads` without livelocking
                            // non-suspendable `run_blocking` fibers.
                            for index in 0..self.scratch_woken.len() {
                                let woken_id = self.scratch_woken[index];
                                self.waiting_blocking.remove(&woken_id);
                                if self.tasks.contains_key(&woken_id) {
                                    self.ready_queue.push_front(woken_id);
                                }
                            }
                        } else if !(vm_ctrl.control.has_pending_suspendable_pauses()
                            && !self.ready_queue.is_empty())
                        {
                            vm_ctrl
                                .control
                                .wait_scheduler_if_host_paused_with_vm(vm_ctrl, self.tasks.len());
                            if vm_ctrl.control.stop_requested() {
                                for task in self.tasks.values() {
                                    task.handle.safepoint_flags.fetch_or(
                                        crate::vm::thread::BIT_STOP_ABORT,
                                        Ordering::Release,
                                    );
                                }
                                self.scratch_woken.clear();
                                for (&fiber_id, &(_, suspendable)) in &self.waiting_blocking {
                                    if suspendable {
                                        self.scratch_woken.push(fiber_id);
                                    }
                                }
                                for index in 0..self.scratch_woken.len() {
                                    let woken_id = self.scratch_woken[index];
                                    self.waiting_blocking.remove(&woken_id);
                                    if self.tasks.contains_key(&woken_id) {
                                        self.ready_queue.push_front(woken_id);
                                    }
                                }
                            }
                        }
                    }
                }
                self.drain_expired_and_woken();

                if let Some(fiber_id) = self.ready_queue.pop_front() {
                    let Some(mut task) = self.tasks.remove(&fiber_id) else {
                        continue;
                    };
                    let Some(mut coroutine) = task.coroutine.take() else {
                        continue;
                    };

                    // Only arm BIT_COOPERATIVE_YIELD when at least one other fiber exists;
                    // check first to avoid an atomic RMW on every yield when unchanged.
                    let should_arm = !self.tasks.is_empty();
                    let cur_flags = task.handle.safepoint_flags.load(Ordering::Relaxed);
                    let is_armed = (cur_flags & crate::vm::thread::BIT_COOPERATIVE_YIELD) != 0;
                    if should_arm != is_armed {
                        if should_arm {
                            task.handle.safepoint_flags.fetch_or(
                                crate::vm::thread::BIT_COOPERATIVE_YIELD,
                                Ordering::Release,
                            );
                        } else {
                            task.handle.safepoint_flags.fetch_and(
                                !crate::vm::thread::BIT_COOPERATIVE_YIELD,
                                Ordering::Release,
                            );
                        }
                    }

                    // Populate exec state's thread handle on first start.
                    if !task.started {
                        task.exec.thread_handle = Arc::clone(&task.handle);
                    }
                    // Swap task execution state into the shared VM.
                    // Safety: scheduler exclusively owns the VM between coroutine suspensions.
                    let vm_ref = unsafe { &mut *vm_ptr };
                    task.exec.swap_with_vm(vm_ref);
                    if vm_ref.heap.is_multithreaded() {
                        // Dekker SeqCst handshake against begin_stw_pause in mixed (Fiber, Os) mode.
                        loop {
                            task.handle.stw_parked.store(false, Ordering::SeqCst);
                            if (task.handle.safepoint_flags.load(Ordering::SeqCst)
                                & crate::vm::thread::BIT_STW_PAUSE)
                                == 0
                            {
                                break;
                            }
                            task.handle.stw_parked.store(true, Ordering::SeqCst);
                            vm_ref
                                .thread_manager
                                .wait_if_stw_paused_for(Some(&task.handle));
                        }
                    } else {
                        task.handle.stw_parked.store(false, Ordering::Release);
                    }

                    let resume_arg = if task.started {
                        FiberResume::Continue
                    } else {
                        task.started = true;
                        FiberResume::Start(vm_ptr)
                    };
                    let prev_scheduler_ctx =
                        ACTIVE_FIBER_CTX.with(|cell| cell.replace(task.saved_active_ctx));
                    let step_result = {
                        let _active_guard = ActiveThreadScopeGuard::push(Arc::clone(&task.handle));
                        coroutine.resume(resume_arg)
                    };
                    task.saved_active_ctx =
                        ACTIVE_FIBER_CTX.with(|cell| cell.replace(prev_scheduler_ctx));

                    // Swap task execution state back out immediately.
                    task.handle.stw_parked.store(true, Ordering::Release);
                    let vm_ref = unsafe { &mut *vm_ptr };
                    task.exec.swap_with_vm(vm_ref);

                    match step_result {
                        CoroutineResult::Yield(reason) => {
                            let id = task.fiber_id;
                            if let FiberYieldReason::Finished(result) = reason {
                                let handle = Arc::clone(&task.handle);
                                let stack = coroutine.into_stack();
                                self.recycle_stack(stack);
                                vm_ref.thread_manager.mark_thread_finished(&handle);
                                if task.is_root || id == root_fiber_id {
                                    root_outcome = Some(result);
                                }
                            } else {
                                task.coroutine = Some(coroutine);
                                match reason {
                                    FiberYieldReason::Preempt
                                    | FiberYieldReason::YieldNow
                                    | FiberYieldReason::HostPaused => {
                                        self.tasks.insert(id, task);
                                        self.ready_queue.push_back(id);
                                    }
                                    FiberYieldReason::Sleep { deadline } => {
                                        self.tasks.insert(id, task);
                                        self.sleep_queue.push(Reverse((deadline, id)));
                                    }
                                    FiberYieldReason::WaitThread {
                                        target,
                                        deadline,
                                        wake_on_stop,
                                    } => {
                                        if target.get_state() == ThreadState::Terminated {
                                            self.tasks.insert(id, task);
                                            self.ready_queue.push_back(id);
                                        } else {
                                            // Fresh wake_flag per wait prevents a delayed wake
                                            // from a previous timed-out wait causing spurious wakeup.
                                            let wake_flag = Arc::new(AtomicBool::new(false));
                                            let waiter = FiberWaiter {
                                                fiber_id: id,
                                                unparker: self.scheduler_thread.clone(),
                                                wake_flag: Arc::clone(&wake_flag),
                                            };
                                            target.register_fiber_waiter(waiter);
                                            self.tasks.insert(id, task);
                                            self.waiting_threads.insert(
                                                id,
                                                WaitThreadEntry {
                                                    target,
                                                    wake_flag,
                                                    deadline,
                                                    wake_on_stop,
                                                },
                                            );
                                        }
                                    }
                                    FiberYieldReason::WaitQueue {
                                        queue,
                                        epoch,
                                        already_counted,
                                        deadline,
                                    } => {
                                        // Non-consuming check here so `wait_on_queue_fiber_or_os`
                                        // remains the sole consumer of `single_wakeups`.
                                        if queue.has_pending_signal(epoch) {
                                            self.tasks.insert(id, task);
                                            self.ready_queue.push_back(id);
                                        } else {
                                            let wake_flag = Arc::new(AtomicBool::new(false));
                                            let waiter = FiberWaiter {
                                                fiber_id: id,
                                                unparker: self.scheduler_thread.clone(),
                                                wake_flag: Arc::clone(&wake_flag),
                                            };
                                            if already_counted {
                                                queue.register_fiber_waiter_only(waiter);
                                            } else {
                                                queue.register_fiber_waiter(waiter);
                                            }
                                            // Re-check after registration to close the missed-wakeup window.
                                            if queue.has_pending_signal(epoch) {
                                                if already_counted {
                                                    queue.unregister_fiber_waiter_only(id);
                                                } else {
                                                    queue.unregister_fiber_waiter(id);
                                                }
                                                self.tasks.insert(id, task);
                                                self.ready_queue.push_back(id);
                                            } else {
                                                self.tasks.insert(id, task);
                                                self.waiting_queues.insert(
                                                    id,
                                                    WaitQueueEntry {
                                                        queue,
                                                        wake_flag,
                                                        already_counted,
                                                        deadline,
                                                    },
                                                );
                                            }
                                        }
                                    }
                                    FiberYieldReason::WaitBlocking {
                                        done_flag,
                                        suspendable,
                                    } => {
                                        if done_flag.load(Ordering::Acquire) {
                                            self.tasks.insert(id, task);
                                            self.ready_queue.push_back(id);
                                        } else {
                                            self.tasks.insert(id, task);
                                            self.waiting_blocking
                                                .insert(id, (done_flag, suspendable));
                                        }
                                    }
                                    FiberYieldReason::Finished(_) => {}
                                }
                            }
                        }
                        CoroutineResult::Return(FiberYieldReason::Finished(result)) => {
                            let is_root = task.is_root || task.fiber_id == root_fiber_id;
                            let handle = Arc::clone(&task.handle);
                            let stack = coroutine.into_stack();
                            self.recycle_stack(stack);
                            vm_ref.thread_manager.mark_thread_finished(&handle);
                            Self::cleanup_detached_handle(vm_ref, &handle);
                            if is_root {
                                root_outcome = Some(result);
                            }
                        }
                        CoroutineResult::Return(_) => {
                            let handle = Arc::clone(&task.handle);
                            let stack = coroutine.into_stack();
                            self.recycle_stack(stack);
                            vm_ref.thread_manager.mark_thread_finished(&handle);
                            Self::cleanup_detached_handle(vm_ref, &handle);
                        }
                    }

                    // Drain any child fibers spawned via `request_spawn_fiber` while running.
                    if HAS_PENDING_SPAWNS.with(Cell::get) {
                        let spawned = drain_pending_spawns();
                        for (child_handle, child_fn, child_stack) in spawned {
                            if let Err(err) = self.spawn_fiber(
                                Arc::clone(&child_handle),
                                child_fn,
                                child_stack,
                                false,
                            ) {
                                let formatted = err.to_string();
                                *child_handle
                                    .uncaught_exception
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner()) =
                                    Some(crate::vm::thread::UncaughtExceptionRecord {
                                        exception_value: Value::Null,
                                        formatted_message: formatted,
                                    });
                                let vm_ref = unsafe { &mut *vm_ptr };
                                let retained = std::mem::take(
                                    &mut *child_handle
                                        .retained_entry_refs
                                        .lock()
                                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                                );
                                for value in retained {
                                    if let Value::Ref(addr) = value
                                        && addr > 0
                                    {
                                        let _ = vm_ref.release_reference(addr);
                                    }
                                }
                                vm_ref.thread_manager.mark_thread_finished(&child_handle);
                                Self::cleanup_detached_handle(vm_ref, &child_handle);
                            }
                        }
                    }

                    // Stop looping once the root fiber finishes (VM shutdown cleans up daemons).
                    if root_outcome.is_some() {
                        break;
                    }
                    continue;
                }

                // Nothing ready: sleep until next deadline or cross-OS-thread / blocking unpark.
                let vm_ref = unsafe { &*vm_ptr };
                if let Some(deadline) = self.next_deadline() {
                    let now = Instant::now();
                    if deadline > now {
                        std::thread::park_timeout(deadline - now);
                    }
                    continue;
                }
                if !self.waiting_blocking.is_empty() {
                    if vm_ref.control.is_enabled() {
                        std::thread::park_timeout(std::time::Duration::from_millis(5));
                    } else {
                        std::thread::park();
                    }
                    continue;
                }
                if vm_ref.heap.is_multithreaded()
                    && (!self.waiting_threads.is_empty() || !self.waiting_queues.is_empty())
                {
                    std::thread::park_timeout(std::time::Duration::from_millis(5));
                    continue;
                }

                // No ready tasks, no timers, no external OS threads -> deadlock!
                if !self.waiting_threads.is_empty() || !self.waiting_queues.is_empty() {
                    root_outcome = Some(Err(RuntimeError::ThreadDeadlock {
                        reason: "All fibers are blocked waiting with no runnable tasks or timers"
                            .to_string(),
                    }));
                    break;
                }
                break;
            }

            // Unregister any outstanding waiter registrations before reclaiming tasks.
            for (fiber_id, entry) in self.waiting_threads.drain() {
                entry.target.unregister_fiber_waiter(fiber_id);
            }
            for (fiber_id, entry) in self.waiting_queues.drain() {
                if entry.already_counted {
                    entry.queue.unregister_fiber_waiter_only(fiber_id);
                } else {
                    entry.queue.unregister_fiber_waiter(fiber_id);
                }
            }

            // Reclaim any remaining idle task handles cleanly.
            // Never force_reset or recycle stacks of fibers with in-flight BlockingPool jobs
            // whose worker could still touch stack-local raw `user_data`.
            let vm_ref = unsafe { &mut *vm_ptr };
            let remaining_tasks: Vec<FiberTask> =
                self.tasks.drain().map(|(_, task)| task).collect();
            for task in remaining_tasks {
                let blocking_in_flight = self
                    .waiting_blocking
                    .remove(&task.fiber_id)
                    .is_some_and(|(done_flag, _)| !done_flag.load(Ordering::Acquire));
                let retained = std::mem::take(
                    &mut *task
                        .handle
                        .retained_entry_refs
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()),
                );
                for value in retained {
                    if let Value::Ref(addr) = value
                        && addr > 0
                    {
                        let _ = vm_ref.release_reference(addr);
                    }
                }
                if blocking_in_flight {
                    // Leak the suspended coroutine intentionally rather than risking UAF
                    // from an in-flight raw blocking callback still running on a worker thread.
                    std::mem::forget(task.coroutine);
                } else if let Some(mut coro) = task.coroutine {
                    // Safety: scheduler is shutting down after root completion; force_reset drops
                    // any suspended frame without running dangling VM borrows.
                    unsafe {
                        coro.force_reset();
                    }
                    let stack = coro.into_stack();
                    self.recycle_stack(stack);
                }
                vm_ref.thread_manager.mark_thread_finished(&task.handle);
            }
            self.waiting_blocking.clear();

            root_outcome.unwrap_or(Ok(Value::Null))
        }
    }

    thread_local! {
        static HAS_PENDING_SPAWNS: Cell<bool> = const { Cell::new(false) };
        static PENDING_SPAWNS: std::cell::RefCell<Vec<(Arc<VmThreadHandle>, FiberEntryFn, usize)>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    fn drain_pending_spawns() -> Vec<(Arc<VmThreadHandle>, FiberEntryFn, usize)> {
        HAS_PENDING_SPAWNS.with(|flag| flag.set(false));
        PENDING_SPAWNS.with(|buf| std::mem::take(&mut *buf.borrow_mut()))
    }

    /// Returns `true` if the current call stack is actively executing inside a fiber.
    #[must_use]
    pub fn is_in_fiber() -> bool {
        !ACTIVE_FIBER_CTX.with(Cell::get).is_null()
    }

    /// Queues a child fiber to be spawned by the active `FiberScheduler` on the next yield.
    pub fn queue_child_fiber(
        handle: Arc<VmThreadHandle>,
        entry_fn: FiberEntryFn,
        stack_bytes: usize,
    ) -> Result<(), RuntimeError> {
        if !is_in_fiber() {
            return Err(RuntimeError::ThreadStateError {
                reason: "Cannot queue child fiber outside an active FiberScheduler".to_string(),
            });
        }
        PENDING_SPAWNS.with(|buf| {
            buf.borrow_mut().push((handle, entry_fn, stack_bytes));
        });
        HAS_PENDING_SPAWNS.with(|flag| flag.set(true));
        suspend_current(FiberYieldReason::YieldNow)?;
        Ok(())
    }

    /// Suspends the currently executing fiber and transfers control back to its scheduler.
    ///
    /// Returns `Err` if called outside a fiber.
    pub fn suspend_current(reason: FiberYieldReason) -> Result<(), RuntimeError> {
        let ctx_ptr = ACTIVE_FIBER_CTX.with(Cell::get);
        if ctx_ptr.is_null() {
            return Err(RuntimeError::ThreadStateError {
                reason: "suspend_current called outside an active fiber".to_string(),
            });
        }
        // Safety: `ctx_ptr` points to the live `ActiveFiberFrame` on this fiber's own stack.
        let ctx = unsafe { &mut *ctx_ptr };
        let yielder = unsafe { &*ctx.yielder_ptr };
        ctx.yield_count = ctx.yield_count.wrapping_add(1);
        let _ = yielder.suspend(reason);
        Ok(())
    }

    /// Cooperatively yields the active fiber when its safepoint poll quantum expires.
    pub fn maybe_preempt_on_safepoint() {
        let ctx_ptr = ACTIVE_FIBER_CTX.with(Cell::get);
        if ctx_ptr.is_null() {
            return;
        }
        let ctx = unsafe { &mut *ctx_ptr };
        let handle = unsafe { &*ctx.handle_ptr };
        if handle.in_vm_callback.load(Ordering::Acquire) != 0 {
            return;
        }
        if ctx.poll_countdown > 1 {
            ctx.poll_countdown -= 1;
            return;
        }
        ctx.poll_countdown = DEFAULT_FIBER_YIELD_POLLS;
        let _ = suspend_current(FiberYieldReason::Preempt);
    }

    /// Returns the active fiber ID, if executing inside a fiber.
    #[must_use]
    pub fn current_fiber_id() -> Option<u64> {
        let ctx_ptr = ACTIVE_FIBER_CTX.with(Cell::get);
        if ctx_ptr.is_null() {
            None
        } else {
            let ctx = unsafe { &*ctx_ptr };
            Some(ctx.fiber_id)
        }
    }

    /// Executes a blocking native function on the lazy worker pool when running inside a fiber,
    /// suspending the current fiber until completion. Runs inline with zero overhead outside fibers.
    ///
    /// # Safety
    /// The caller must ensure `work` does not access the VM heap (`SolixVmContext`) from the
    /// worker thread and that `user_data` remains valid until `work` finishes executing.
    pub unsafe fn run_blocking(
        work: unsafe extern "C" fn(*mut std::ffi::c_void),
        user_data: *mut std::ffi::c_void,
    ) {
        if !is_in_fiber() {
            unsafe { work(user_data) };
            return;
        }
        let done_flag = Arc::new(AtomicBool::new(false));
        let job = BlockingJob {
            job_id: 0,
            work,
            user_data_addr: user_data as usize,
            done_flag: Arc::clone(&done_flag),
            unparker: std::thread::current(),
        };
        if let Err(returned_job) = global_blocking_pool().submit(job) {
            // Fallback: if the OS refuses to spawn even a single worker thread, run inline.
            unsafe {
                (returned_job.work)(returned_job.user_data_addr as *mut std::ffi::c_void);
            }
            return;
        }
        let _ = suspend_current(FiberYieldReason::WaitBlocking {
            done_flag,
            suspendable: false,
        });
    }

    unsafe extern "C" fn closure_job_trampoline(user_data: *mut std::ffi::c_void) {
        let closure_ptr = user_data.cast::<Box<dyn FnOnce() + Send + 'static>>();
        let closure = unsafe { Box::from_raw(closure_ptr) };
        let _ = catch_unwind(AssertUnwindSafe(closure));
    }

    fn submit_blocking_closure(closure: Box<dyn FnOnce() + Send + 'static>) -> Arc<AtomicBool> {
        let done_flag = Arc::new(AtomicBool::new(false));
        let boxed = Box::new(closure);
        let raw_ptr = Box::into_raw(boxed) as usize;
        let job = BlockingJob {
            job_id: 0,
            work: closure_job_trampoline,
            user_data_addr: raw_ptr,
            done_flag: Arc::clone(&done_flag),
            unparker: std::thread::current(),
        };
        if let Err(returned_job) = global_blocking_pool().submit(job) {
            // Fallback: run inline inside `catch_unwind` if OS refuses to spawn a worker thread.
            let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
                (returned_job.work)(returned_job.user_data_addr as *mut std::ffi::c_void);
            }));
            done_flag.store(true, Ordering::Release);
        }
        done_flag
    }

    /// Executes a blocking native operation on the lazy blocking worker pool with cooperative
    /// `on_pause` / `on_resume` support and snapshot-persisted `native_payloads`.
    ///
    /// Works identically on both OS thread agents and stackful fiber agents:
    /// - If a saved payload already exists in `vm.native_payloads` for `(thread_id, call_depth)`
    ///   (for example after restoring from a VM snapshot), `on_resume(saved_payload)` is dispatched
    ///   immediately instead of `work`.
    /// - While waiting for the offloaded worker to complete, before yielding/parking, the agent
    ///   checks `control.pause_requested()`. When a pause or snapshot is requested, it invokes
    ///   `on_pause()` to safely park/cancel the worker, stores the returned bytes in
    ///   `vm.native_payloads[(thread_id, call_depth)]`, and parks cleanly so snapshots capture
    ///   the payload.
    /// - On resume (in-memory or restored from snapshot), the saved payload is removed and passed
    ///   to `on_resume(payload)` on the blocking pool until completion.
    ///
    /// Returns `None` if execution is stopped while paused or waiting.
    pub fn run_blocking_suspendable<T, WorkFn, OnPauseFn, OnResumeFn>(
        vm: &mut VirtualMachine,
        thread_id: u64,
        call_depth: u32,
        work: WorkFn,
        mut on_pause: OnPauseFn,
        on_resume: OnResumeFn,
    ) -> Option<T>
    where
        T: Send + 'static,
        WorkFn: FnOnce() -> T + Send + 'static,
        OnPauseFn: FnMut() -> Vec<u8>,
        OnResumeFn: FnMut(Vec<u8>) -> T + Send + 'static,
    {
        let resume_fn = Arc::new(Mutex::new(on_resume));
        let in_fiber = is_in_fiber();
        let control_ref = Arc::clone(&vm.control);
        struct SuspendableGuard {
            control: Arc<crate::vm::control::RuntimeControlState>,
            active: bool,
        }
        impl Drop for SuspendableGuard {
            fn drop(&mut self) {
                if self.active {
                    self.active = false;
                    self.control.end_suspendable_call();
                }
            }
        }
        control_ref.begin_suspendable_call();
        let mut guard = SuspendableGuard {
            control: Arc::clone(&control_ref),
            active: true,
        };

        // Allocate a fresh `result_slot` per dispatch so a late-finishing cancelled worker
        // from an earlier pause/resume cycle cannot overwrite the newer resume result.
        let mut result_slot: Arc<Mutex<Option<T>>> = Arc::new(Mutex::new(None));
        let mut done_flag =
            if let Some(saved_payload) = vm.take_native_payload(thread_id, call_depth) {
                let slot_clone = Arc::clone(&result_slot);
                let resume_clone = Arc::clone(&resume_fn);
                submit_blocking_closure(Box::new(move || {
                    let mut callback = resume_clone
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let value = callback(saved_payload);
                    *slot_clone
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(value);
                }))
            } else {
                let slot_clone = Arc::clone(&result_slot);
                submit_blocking_closure(Box::new(move || {
                    let value = work();
                    *slot_clone
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(value);
                }))
            };

        loop {
            if done_flag.load(Ordering::Acquire) {
                let _ = vm.take_native_payload(thread_id, call_depth);
                return result_slot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take();
            }

            if vm.control.stop_requested() {
                let _ = vm.take_native_payload(thread_id, call_depth);
                return None;
            }

            if vm.control.pause_requested() {
                // Re-check completion before invoking `on_pause` to avoid unnecessary suspend.
                if done_flag.load(Ordering::Acquire) {
                    let _ = vm.take_native_payload(thread_id, call_depth);
                    return result_slot
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take();
                }

                let payload = on_pause();
                vm.set_native_payload(thread_id, call_depth, payload);
                if guard.active {
                    guard.active = false;
                    guard.control.end_suspendable_call();
                }

                if in_fiber {
                    while vm.control.pause_requested() && !vm.control.stop_requested() {
                        let _ = suspend_current(FiberYieldReason::HostPaused);
                    }
                } else {
                    let control = Arc::clone(&vm.control);
                    let handle = Arc::clone(&vm.thread_handle);
                    control.wait_if_host_paused_with_vm(&handle, vm);
                }

                if vm.control.stop_requested() {
                    let _ = vm.take_native_payload(thread_id, call_depth);
                    return None;
                }

                guard.control.begin_suspendable_call();
                guard.active = true;
                let saved_payload = vm
                    .take_native_payload(thread_id, call_depth)
                    .unwrap_or_default();
                result_slot = Arc::new(Mutex::new(None));
                let slot_clone = Arc::clone(&result_slot);
                let resume_clone = Arc::clone(&resume_fn);
                done_flag = submit_blocking_closure(Box::new(move || {
                    let mut callback = resume_clone
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    let value = callback(saved_payload);
                    *slot_clone
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(value);
                }));
                continue;
            }

            if in_fiber {
                let _ = suspend_current(FiberYieldReason::WaitBlocking {
                    done_flag: Arc::clone(&done_flag),
                    suspendable: true,
                });
            } else {
                // Mark `stw_parked` strictly around the OS blocking sleep so STW GC never stalls.
                let track_stw = vm.heap.is_multithreaded();
                if track_stw {
                    vm.thread_handle.stw_parked.store(true, Ordering::SeqCst);
                }
                std::thread::park_timeout(Duration::from_millis(5));
                if track_stw {
                    loop {
                        vm.thread_handle.stw_parked.store(false, Ordering::SeqCst);
                        if (vm.thread_handle.safepoint_flags.load(Ordering::SeqCst)
                            & crate::vm::thread::BIT_STW_PAUSE)
                            == 0
                        {
                            break;
                        }
                        vm.thread_handle.stw_parked.store(true, Ordering::SeqCst);
                        vm.thread_manager
                            .wait_if_stw_paused_for(Some(&vm.thread_handle));
                    }
                }
            }
        }
    }

    /// Placeholder helper keeping `FiberExecState` initialization allocation-free of `Option`.
    impl VmThreadHandle {
        fn dummy_placeholder() -> Self {
            Self::new_detached_placeholder()
        }
    }
}

#[cfg(all(
    feature = "fibers",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(target_family = "wasm")
))]
pub use imp::{
    FiberScheduler, current_fiber_id, is_in_fiber, maybe_preempt_on_safepoint, queue_child_fiber,
    run_blocking, run_blocking_suspendable, suspend_current,
};

#[cfg(not(all(
    feature = "fibers",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(target_family = "wasm")
)))]
mod stub {
    use super::*;

    /// Stub scheduler compiled on targets without `corosensei` fiber support.
    #[derive(Debug, Default)]
    pub struct FiberScheduler;

    impl FiberScheduler {
        /// Creates a stub scheduler.
        #[must_use]
        pub fn new() -> Self {
            Self
        }

        /// Always returns `ThreadStateError` on unsupported platforms.
        pub fn spawn_fiber(
            &mut self,
            _handle: Arc<VmThreadHandle>,
            _entry_fn: FiberEntryFn,
            _requested_stack_bytes: usize,
            _is_root: bool,
        ) -> Result<u64, RuntimeError> {
            Err(RuntimeError::ThreadStateError {
                reason: "Stackful fibers are not supported on this platform".to_string(),
            })
        }

        /// Always returns `ThreadStateError` on unsupported platforms.
        pub fn run_until_complete(
            &mut self,
            _vm: &mut VirtualMachine,
            _root_fiber_id: u64,
        ) -> Result<Value, RuntimeError> {
            Err(RuntimeError::ThreadStateError {
                reason: "Stackful fibers are not supported on this platform".to_string(),
            })
        }
    }

    /// Always returns `false` on unsupported platforms.
    #[must_use]
    pub const fn is_in_fiber() -> bool {
        false
    }

    /// Always returns `None` on unsupported platforms.
    #[must_use]
    pub const fn current_fiber_id() -> Option<u64> {
        None
    }

    /// Returns an error on unsupported platforms.
    pub fn queue_child_fiber(
        _handle: Arc<VmThreadHandle>,
        _entry_fn: FiberEntryFn,
        _stack_bytes: usize,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::ThreadStateError {
            reason: "Stackful fibers are not supported on this platform".to_string(),
        })
    }

    /// Returns an error on unsupported platforms.
    pub fn suspend_current(_reason: FiberYieldReason) -> Result<(), RuntimeError> {
        Err(RuntimeError::ThreadStateError {
            reason: "Stackful fibers are not supported on this platform".to_string(),
        })
    }

    /// No-op on unsupported platforms.
    pub fn maybe_preempt_on_safepoint() {}

    /// Runs `work` directly inline on targets without stackful fiber support.
    ///
    /// # Safety
    /// Caller must ensure `work` and `user_data` are valid to invoke.
    pub unsafe fn run_blocking(
        work: unsafe extern "C" fn(*mut std::ffi::c_void),
        user_data: *mut std::ffi::c_void,
    ) {
        unsafe { work(user_data) };
    }
    /// Runs `work` (or `on_resume` when a saved payload exists) with cooperative pause/resume
    /// on targets without stackful fiber support.
    pub fn run_blocking_suspendable<T, WorkFn, OnPauseFn, OnResumeFn>(
        vm: &mut VirtualMachine,
        thread_id: u64,
        call_depth: u32,
        work: WorkFn,
        mut on_pause: OnPauseFn,
        mut on_resume: OnResumeFn,
    ) -> Option<T>
    where
        T: Send + 'static,
        WorkFn: FnOnce() -> T + Send + 'static,
        OnPauseFn: FnMut() -> Vec<u8>,
        OnResumeFn: FnMut(Vec<u8>) -> T + Send + 'static,
    {
        if vm.control.stop_requested() {
            let _ = vm.take_native_payload(thread_id, call_depth);
            return None;
        }
        let mut paused_once = false;
        while vm.control.pause_requested() {
            paused_once = true;
            let payload = on_pause();
            vm.set_native_payload(thread_id, call_depth, payload);
            let control = Arc::clone(&vm.control);
            let handle = Arc::clone(&vm.thread_handle);
            control.wait_if_host_paused_with_vm(&handle, vm);
            if vm.control.stop_requested() {
                let _ = vm.take_native_payload(thread_id, call_depth);
                return None;
            }
        }
        if paused_once {
            let saved_payload = vm
                .take_native_payload(thread_id, call_depth)
                .unwrap_or_default();
            return Some(on_resume(saved_payload));
        }
        if let Some(saved_payload) = vm.take_native_payload(thread_id, call_depth) {
            return Some(on_resume(saved_payload));
        }
        Some(work())
    }
}

#[cfg(not(all(
    feature = "fibers",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(target_family = "wasm")
)))]
pub use stub::{
    FiberScheduler, current_fiber_id, is_in_fiber, maybe_preempt_on_safepoint, queue_child_fiber,
    run_blocking, run_blocking_suspendable, suspend_current,
};

#[cfg(all(
    test,
    feature = "fibers",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(target_family = "wasm")
))]
mod tests {
    use super::*;
    use crate::context::RuntimeContext;
    use crate::options::RuntimeOptions;
    use solix_common::bytecode::BinaryProgram;
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn make_empty_vm() -> VirtualMachine {
        let context = RuntimeContext::new(RuntimeOptions::new().with_binary(BinaryProgram::new()))
            .expect("empty runtime context");
        VirtualMachine::try_new(context).expect("empty vm")
    }

    #[test]
    fn run_blocking_outside_fiber_executes_inline() {
        struct Payload {
            caller_tid: std::thread::ThreadId,
            ran_tid: Option<std::thread::ThreadId>,
        }
        unsafe extern "C" fn work(raw: *mut c_void) {
            let payload = unsafe { &mut *raw.cast::<Payload>() };
            payload.ran_tid = Some(std::thread::current().id());
        }
        let mut payload = Payload {
            caller_tid: std::thread::current().id(),
            ran_tid: None,
        };
        unsafe { run_blocking(work, (&mut payload as *mut Payload).cast()) };
        assert_eq!(payload.ran_tid, Some(payload.caller_tid));
    }

    #[test]
    fn run_blocking_yields_fiber_while_other_fiber_progresses() {
        let mut vm = make_empty_vm();
        let mut scheduler = FiberScheduler::new();
        let progress = Arc::new(AtomicUsize::new(0));
        let blocker_done = Arc::new(AtomicBool::new(false));
        let progress_for_blocker = Arc::clone(&progress);
        let done_for_blocker = Arc::clone(&blocker_done);
        let progress_for_other = Arc::clone(&progress);
        let done_for_other = Arc::clone(&blocker_done);

        let root_handle = Arc::clone(&vm.thread_handle);
        let other_handle = Arc::new(VmThreadHandle::new_detached_placeholder());

        let blocker_id = scheduler
            .spawn_fiber(
                root_handle,
                Box::new(move |_fiber_vm| {
                    let slot = Arc::new(std::sync::Mutex::new(Some(Duration::from_millis(60))));
                    unsafe extern "C" fn sleep_work(raw: *mut c_void) {
                        let arc = unsafe {
                            Arc::from_raw(raw.cast::<std::sync::Mutex<Option<Duration>>>())
                        };
                        let dur = arc
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .take()
                            .unwrap_or(Duration::from_millis(10));
                        std::thread::sleep(dur);
                    }
                    let ptr = Arc::into_raw(slot).cast::<c_void>() as *mut c_void;
                    unsafe { run_blocking(sleep_work, ptr) };
                    done_for_blocker.store(true, Ordering::Release);
                    Ok(Value::I32(
                        progress_for_blocker.load(Ordering::Acquire) as i32
                    ))
                }),
                0,
                true,
            )
            .expect("spawn blocker fiber");

        scheduler
            .spawn_fiber(
                other_handle,
                Box::new(move |_fiber_vm| {
                    while !done_for_other.load(Ordering::Acquire) {
                        progress_for_other.fetch_add(1, Ordering::AcqRel);
                        let _ = suspend_current(FiberYieldReason::YieldNow);
                    }
                    Ok(Value::Null)
                }),
                0,
                false,
            )
            .expect("spawn active fiber");

        let outcome = scheduler
            .run_until_complete(&mut vm, blocker_id)
            .expect("scheduler completes");
        match outcome {
            Value::I32(ticks) => assert!(ticks > 0, "other fiber should progress while blocked"),
            other => panic!("unexpected result: {other:?}"),
        }
    }

    #[test]
    fn run_blocking_survives_worker_panic_and_wakes_fiber() {
        let mut vm = make_empty_vm();
        let mut scheduler = FiberScheduler::new();
        let root_handle = Arc::clone(&vm.thread_handle);
        let root_id = scheduler
            .spawn_fiber(
                root_handle,
                Box::new(|_fiber_vm| {
                    // Matches SolixVmContext::run_blocking's trampoline: Rust panics are caught
                    // inside the `extern "C"` boundary so the worker always wakes the fiber.
                    unsafe extern "C" fn caught_panic_work(_raw: *mut c_void) {
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            panic!("intentional worker panic");
                        }));
                    }
                    unsafe { run_blocking(caught_panic_work, std::ptr::null_mut()) };
                    Ok(Value::I32(99))
                }),
                0,
                true,
            )
            .expect("spawn panic fiber");

        let outcome = scheduler
            .run_until_complete(&mut vm, root_id)
            .expect("scheduler wakes after worker panic");
        assert_eq!(outcome, Value::I32(99));
    }

    #[test]
    fn run_blocking_pool_handles_more_than_eight_concurrent_calls() {
        let mut vm = make_empty_vm();
        let mut scheduler = FiberScheduler::new();
        let barrier = Arc::new(std::sync::Barrier::new(12));
        let completed = Arc::new(AtomicUsize::new(0));
        let root_handle = Arc::clone(&vm.thread_handle);

        for _ in 0..11 {
            let barrier_clone = Arc::clone(&barrier);
            let completed_clone = Arc::clone(&completed);
            scheduler
                .spawn_fiber(
                    Arc::new(VmThreadHandle::new_detached_placeholder()),
                    Box::new(move |_fiber_vm| {
                        unsafe extern "C" fn wait_barrier(raw: *mut c_void) {
                            let b = unsafe { Arc::from_raw(raw.cast::<std::sync::Barrier>()) };
                            b.wait();
                        }
                        let ptr = Arc::into_raw(barrier_clone).cast::<c_void>() as *mut c_void;
                        unsafe { run_blocking(wait_barrier, ptr) };
                        completed_clone.fetch_add(1, Ordering::AcqRel);
                        Ok(Value::Null)
                    }),
                    0,
                    false,
                )
                .expect("spawn concurrent fiber");
        }

        let completed_root = Arc::clone(&completed);
        let root_id = scheduler
            .spawn_fiber(
                root_handle,
                Box::new(move |_fiber_vm| {
                    unsafe extern "C" fn wait_barrier(raw: *mut c_void) {
                        let b = unsafe { Arc::from_raw(raw.cast::<std::sync::Barrier>()) };
                        b.wait();
                    }
                    let ptr = Arc::into_raw(barrier).cast::<c_void>() as *mut c_void;
                    unsafe { run_blocking(wait_barrier, ptr) };
                    completed_root.fetch_add(1, Ordering::AcqRel);
                    while completed_root.load(Ordering::Acquire) < 12 {
                        let _ = suspend_current(FiberYieldReason::YieldNow);
                    }
                    Ok(Value::I32(completed_root.load(Ordering::Acquire) as i32))
                }),
                0,
                true,
            )
            .expect("spawn root barrier fiber");

        let outcome = scheduler
            .run_until_complete(&mut vm, root_id)
            .expect("all 12 concurrent blocking calls complete without starvation");
        assert_eq!(outcome, Value::I32(12));
    }
}
