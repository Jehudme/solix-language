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

/// Default stack size per fiber (256 KiB, lazily faulted by the OS).
pub const DEFAULT_FIBER_STACK_BYTES: usize = 256 * 1024;

/// Maximum number of idle stacks retained in the per-scheduler reuse pool.
const MAX_POOLED_STACKS: usize = 64;

/// Number of safepoint polls before cooperatively yielding the active fiber.
pub const DEFAULT_FIBER_YIELD_POLLS: u32 = 64;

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
    },
    /// Waiting on a `VmSyncWaitQueue` (`Mutex` contention or `ConditionVariable::wait`).
    WaitQueue {
        queue: Arc<VmSyncWaitQueue>,
        deadline: Option<Instant>,
    },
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
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::Ordering;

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

    struct ActiveFiberCtxGuard {
        prev: *mut ActiveFiberFrame,
    }

    impl ActiveFiberCtxGuard {
        fn push(frame_ptr: *mut ActiveFiberFrame) -> Self {
            let prev = ACTIVE_FIBER_CTX.with(|cell| cell.replace(frame_ptr));
            Self { prev }
        }
    }

    impl Drop for ActiveFiberCtxGuard {
        fn drop(&mut self) {
            ACTIVE_FIBER_CTX.with(|cell| cell.set(self.prev));
        }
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
        wake_flag: Arc<AtomicBool>,
        started: bool,
        is_root: bool,
    }

    struct WaitThreadEntry {
        target: Arc<VmThreadHandle>,
        deadline: Option<Instant>,
    }

    struct WaitQueueEntry {
        queue: Arc<VmSyncWaitQueue>,
        deadline: Option<Instant>,
    }

    /// Single-OS-thread cooperative/preemptive scheduler backed by `corosensei` fibers.
    pub struct FiberScheduler {
        tasks: HashMap<u64, FiberTask>,
        ready_queue: VecDeque<u64>,
        sleep_queue: BinaryHeap<Reverse<(Instant, u64)>>,
        waiting_threads: HashMap<u64, WaitThreadEntry>,
        waiting_queues: HashMap<u64, WaitQueueEntry>,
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
            let wake_flag = Arc::new(AtomicBool::new(false));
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
                let _ctx_guard = ActiveFiberCtxGuard::push(std::ptr::from_mut(&mut active_frame));
                let _active_guard = ActiveThreadScopeGuard::push(Arc::clone(&handle_for_body));
                handle_for_body
                    .state
                    .store(ThreadState::Running as u8, Ordering::Release);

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

            let task = FiberTask {
                fiber_id,
                handle,
                exec: FiberExecState::new(Arc::new(VmThreadHandle::dummy_placeholder())),
                coroutine: Some(coroutine),
                wake_flag,
                started: false,
                is_root,
            };
            self.tasks.insert(fiber_id, task);
            self.ready_queue.push_back(fiber_id);
            Ok(fiber_id)
        }

        fn drain_expired_and_woken(&mut self, now: Instant) {
            while let Some(&Reverse((deadline, fiber_id))) = self.sleep_queue.peek() {
                if deadline > now {
                    break;
                }
                self.sleep_queue.pop();
                if self.tasks.contains_key(&fiber_id) {
                    self.ready_queue.push_back(fiber_id);
                }
            }

            let woken_threads: Vec<u64> = self
                .waiting_threads
                .iter()
                .filter_map(|(fiber_id, entry)| {
                    let expired = entry.deadline.is_some_and(|dl| now >= dl);
                    let flag_set = self
                        .tasks
                        .get(fiber_id)
                        .is_some_and(|task| task.wake_flag.load(Ordering::Acquire));
                    let finished = entry.target.get_state() == ThreadState::Terminated;
                    if expired || flag_set || finished {
                        Some(*fiber_id)
                    } else {
                        None
                    }
                })
                .collect();
            for fiber_id in woken_threads {
                if let Some(entry) = self.waiting_threads.remove(&fiber_id) {
                    entry.target.unregister_fiber_waiter(fiber_id);
                }
                if let Some(task) = self.tasks.get(&fiber_id) {
                    task.wake_flag.store(false, Ordering::Release);
                    self.ready_queue.push_back(fiber_id);
                }
            }

            let woken_queues: Vec<u64> = self
                .waiting_queues
                .iter()
                .filter_map(|(fiber_id, entry)| {
                    let expired = entry.deadline.is_some_and(|dl| now >= dl);
                    let flag_set = self
                        .tasks
                        .get(fiber_id)
                        .is_some_and(|task| task.wake_flag.load(Ordering::Acquire));
                    if expired || flag_set {
                        Some(*fiber_id)
                    } else {
                        None
                    }
                })
                .collect();
            for fiber_id in woken_queues {
                if let Some(entry) = self.waiting_queues.remove(&fiber_id) {
                    entry.queue.unregister_fiber_waiter(fiber_id);
                }
                if let Some(task) = self.tasks.get(&fiber_id) {
                    task.wake_flag.store(false, Ordering::Release);
                    self.ready_queue.push_back(fiber_id);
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
                let now = Instant::now();
                self.drain_expired_and_woken(now);

                if let Some(fiber_id) = self.ready_queue.pop_front() {
                    let Some(mut task) = self.tasks.remove(&fiber_id) else {
                        continue;
                    };
                    let Some(mut coroutine) = task.coroutine.take() else {
                        continue;
                    };

                    // Only arm BIT_COOPERATIVE_YIELD when at least one other fiber exists;
                    // a lone fiber pays zero safepoint polling overhead.
                    if !self.tasks.is_empty() {
                        task.handle
                            .safepoint_flags
                            .fetch_or(crate::vm::thread::BIT_COOPERATIVE_YIELD, Ordering::Release);
                    } else {
                        task.handle.safepoint_flags.fetch_and(
                            !crate::vm::thread::BIT_COOPERATIVE_YIELD,
                            Ordering::Release,
                        );
                    }

                    // Populate exec state's thread handle on first start.
                    if !task.started {
                        task.exec.thread_handle = Arc::clone(&task.handle);
                    }
                    // Swap task execution state into the shared VM.
                    // Safety: scheduler exclusively owns the VM between coroutine suspensions.
                    let vm_ref = unsafe { &mut *vm_ptr };
                    task.exec.swap_with_vm(vm_ref);
                    task.handle.stw_parked.store(false, Ordering::Release);

                    let resume_arg = if task.started {
                        FiberResume::Continue
                    } else {
                        task.started = true;
                        FiberResume::Start(vm_ptr)
                    };
                    let step_result = coroutine.resume(resume_arg);

                    // Swap task execution state back out immediately.
                    task.handle.stw_parked.store(true, Ordering::Release);
                    let vm_ref = unsafe { &mut *vm_ptr };
                    task.exec.swap_with_vm(vm_ref);

                    match step_result {
                        CoroutineResult::Yield(reason) => {
                            let id = task.fiber_id;
                            let handle = Arc::clone(&task.handle);
                            let wake_flag = Arc::clone(&task.wake_flag);
                            if let FiberYieldReason::Finished(result) = reason {
                                let stack = coroutine.into_stack();
                                self.recycle_stack(stack);
                                vm_ref.thread_manager.mark_thread_finished(&handle);
                                if task.is_root || id == root_fiber_id {
                                    root_outcome = Some(result);
                                }
                            } else {
                                task.coroutine = Some(coroutine);
                                match reason {
                                    FiberYieldReason::Preempt | FiberYieldReason::YieldNow => {
                                        self.tasks.insert(id, task);
                                        self.ready_queue.push_back(id);
                                    }
                                    FiberYieldReason::Sleep { deadline } => {
                                        self.tasks.insert(id, task);
                                        self.sleep_queue.push(Reverse((deadline, id)));
                                    }
                                    FiberYieldReason::WaitThread { target, deadline } => {
                                        if target.get_state() == ThreadState::Terminated {
                                            self.tasks.insert(id, task);
                                            self.ready_queue.push_back(id);
                                        } else {
                                            let waiter = FiberWaiter {
                                                fiber_id: id,
                                                unparker: self.scheduler_thread.clone(),
                                                wake_flag,
                                            };
                                            target.register_fiber_waiter(waiter);
                                            self.tasks.insert(id, task);
                                            self.waiting_threads
                                                .insert(id, WaitThreadEntry { target, deadline });
                                        }
                                    }
                                    FiberYieldReason::WaitQueue { queue, deadline } => {
                                        let waiter = FiberWaiter {
                                            fiber_id: id,
                                            unparker: self.scheduler_thread.clone(),
                                            wake_flag,
                                        };
                                        queue.register_fiber_waiter(waiter);
                                        self.tasks.insert(id, task);
                                        self.waiting_queues
                                            .insert(id, WaitQueueEntry { queue, deadline });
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
                            if is_root {
                                root_outcome = Some(result);
                            }
                        }
                        CoroutineResult::Return(_) => {
                            let handle = Arc::clone(&task.handle);
                            let stack = coroutine.into_stack();
                            self.recycle_stack(stack);
                            vm_ref.thread_manager.mark_thread_finished(&handle);
                        }
                    }

                    // Drain any child fibers spawned via `request_spawn_fiber` while running.
                    let spawned = drain_pending_spawns();
                    for (child_handle, child_fn, child_stack) in spawned {
                        if let Err(err) =
                            self.spawn_fiber(child_handle, child_fn, child_stack, false)
                            && root_outcome.is_none()
                        {
                            root_outcome = Some(Err(err));
                        }
                    }

                    // Stop looping once the root fiber finishes (VM shutdown cleans up daemons).
                    if root_outcome.is_some() {
                        break;
                    }
                    continue;
                }

                // Nothing ready: sleep until next deadline or cross-OS-thread unpark.
                let vm_ref = unsafe { &*vm_ptr };
                if let Some(deadline) = self.next_deadline() {
                    let now = Instant::now();
                    if deadline > now {
                        std::thread::park_timeout(deadline - now);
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
                    return Err(RuntimeError::ThreadDeadlock {
                        reason: "All fibers are blocked waiting with no runnable tasks or timers"
                            .to_string(),
                    });
                }
                break;
            }

            // Reclaim any remaining idle task handles cleanly.
            let vm_ref = unsafe { &mut *vm_ptr };
            let remaining_tasks: Vec<FiberTask> =
                self.tasks.drain().map(|(_, task)| task).collect();
            for task in remaining_tasks {
                if let Some(mut coro) = task.coroutine {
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

            root_outcome.unwrap_or(Ok(Value::Null))
        }
    }

    thread_local! {
        static PENDING_SPAWNS: std::cell::RefCell<Vec<(Arc<VmThreadHandle>, FiberEntryFn, usize)>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    fn drain_pending_spawns() -> Vec<(Arc<VmThreadHandle>, FiberEntryFn, usize)> {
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
        if handle.in_vm_callback.load(Ordering::Acquire) {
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
    suspend_current,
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
}

#[cfg(not(all(
    feature = "fibers",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    not(target_family = "wasm")
)))]
pub use stub::{
    FiberScheduler, current_fiber_id, is_in_fiber, maybe_preempt_on_safepoint, queue_child_fiber,
    suspend_current,
};
