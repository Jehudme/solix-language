//! Auto-registered VM native functions backing `solix.core.Thread`.

#![deny(unsafe_op_in_unsafe_fn)]

use crate::exceptions::RuntimeError;
use crate::memory::BlockTag;
use crate::native::registry::NativeRegistry;
use crate::register_c_builtin;
use crate::value::Value;
use crate::vm::engine::VirtualMachine;
use crate::vm::fast::alloc_array_trap;
use crate::vm::platform_thread::{
    apply_os_thread_affinity, apply_os_thread_name, apply_os_thread_priority,
    current_os_thread_cpu_time_ns, current_platform_thread_handle,
};
use crate::vm::thread::{
    ActiveThreadScopeGuard, BIT_INTERRUPT_DELIVERED, BIT_STOP_ABORT, BIT_STOP_INTERRUPT,
    ThreadPriority, ThreadState, UncaughtExceptionRecord, VmThreadHandle,
};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Registers all `solix.core.Thread` native methods into `registry`.
pub fn register_thread_builtins(registry: &mut NativeRegistry) {
    register_c_builtin!(registry, "Thread::native_create", native_create);
    register_c_builtin!(
        registry,
        "Thread::native_destructor_cleanup",
        native_destructor_cleanup
    );
    register_c_builtin!(registry, "Thread::native_start", native_start);
    register_c_builtin!(registry, "Thread::native_run", native_run);
    register_c_builtin!(registry, "Thread::native_join", native_join);
    register_c_builtin!(registry, "Thread::native_join_timeout", native_join_timeout);
    register_c_builtin!(registry, "Thread::native_detach", native_detach);
    register_c_builtin!(registry, "Thread::native_request_stop", native_request_stop);
    register_c_builtin!(
        registry,
        "Thread::native_request_stop_with_timeout",
        native_request_stop_with_timeout
    );
    register_c_builtin!(registry, "Thread::native_force_abort", native_force_abort);
    register_c_builtin!(registry, "Thread::native_stop", native_stop);
    register_c_builtin!(
        registry,
        "Thread::native_is_stop_requested",
        native_is_stop_requested
    );
    register_c_builtin!(registry, "Thread::native_is_aborting", native_is_aborting);
    register_c_builtin!(registry, "Thread::native_get_name", native_get_name);
    register_c_builtin!(registry, "Thread::native_set_name", native_set_name);
    register_c_builtin!(registry, "Thread::native_get_priority", native_get_priority);
    register_c_builtin!(registry, "Thread::native_set_priority", native_set_priority);
    register_c_builtin!(registry, "Thread::native_set_affinity", native_set_affinity);
    register_c_builtin!(
        registry,
        "Thread::native_get_cpu_time_ns",
        native_get_cpu_time_ns
    );
    register_c_builtin!(registry, "Thread::native_get_state", native_get_state);
    register_c_builtin!(registry, "Thread::native_is_alive", native_is_alive);
    register_c_builtin!(registry, "Thread::native_is_joinable", native_is_joinable);
    register_c_builtin!(registry, "Thread::native_is_daemon", native_is_daemon);
    register_c_builtin!(registry, "Thread::native_set_daemon", native_set_daemon);
    register_c_builtin!(
        registry,
        "Thread::native_set_stack_size",
        native_set_stack_size
    );
    register_c_builtin!(
        registry,
        "Thread::native_set_stop_timeout",
        native_set_stop_timeout
    );
    register_c_builtin!(
        registry,
        "Thread::native_get_stop_timeout",
        native_get_stop_timeout
    );
    register_c_builtin!(
        registry,
        "Thread::native_set_stop_budget",
        native_set_stop_budget
    );
    register_c_builtin!(
        registry,
        "Thread::native_get_stop_budget",
        native_get_stop_budget
    );
    register_c_builtin!(
        registry,
        "Thread::native_get_exception",
        native_get_exception
    );
    register_c_builtin!(
        registry,
        "Thread::native_set_uncaught_handler",
        native_set_uncaught_handler
    );
    register_c_builtin!(registry, "Thread::native_current_id", native_current_id);
    register_c_builtin!(registry, "Thread::native_exists", native_exists);
    register_c_builtin!(registry, "Thread::native_sleep_ms", native_sleep_ms);
    register_c_builtin!(registry, "Thread::native_sleep_ns", native_sleep_ns);
    register_c_builtin!(registry, "Thread::native_sleep_until", native_sleep_until);
    register_c_builtin!(registry, "Thread::native_yield_now", native_yield_now);
    register_c_builtin!(
        registry,
        "Thread::native_check_interrupted",
        native_check_interrupted
    );
    register_c_builtin!(
        registry,
        "Thread::native_is_current_stop_requested",
        native_is_current_stop_requested
    );
    register_c_builtin!(
        registry,
        "Thread::native_is_fiber_mode",
        native_is_fiber_mode
    );
    register_c_builtin!(
        registry,
        "Thread::native_is_entry_fiber_mode",
        native_is_entry_fiber_mode
    );
    register_c_builtin!(
        registry,
        "Thread::native_hardware_concurrency",
        native_hardware_concurrency
    );
    register_c_builtin!(registry, "Thread::native_active_count", native_active_count);
    register_c_builtin!(
        registry,
        "Thread::native_all_thread_ids",
        native_all_thread_ids
    );
    register_c_builtin!(registry, "Thread::native_stop_all", native_stop_all);
    register_c_builtin!(
        registry,
        "Thread::native_set_default_uncaught_handler",
        native_set_default_uncaught_handler
    );
    register_c_builtin!(
        registry,
        "Thread::native_set_default_stop_timeout",
        native_set_default_stop_timeout
    );
    register_c_builtin!(
        registry,
        "Thread::native_set_default_stop_budget",
        native_set_default_stop_budget
    );
}

fn read_i64_arg(args: &[Value], index: usize, fn_name: &str) -> Result<i64, RuntimeError> {
    match args.get(index) {
        Some(Value::I64(val)) => Ok(*val),
        Some(Value::I32(val)) => Ok(i64::from(*val)),
        _ => Err(RuntimeError::NativeFunctionError {
            name: fn_name.to_string(),
            reason: format!("expected int64 at argument index {index}"),
        }),
    }
}

fn read_i32_arg(args: &[Value], index: usize, fn_name: &str) -> Result<i32, RuntimeError> {
    match args.get(index) {
        Some(Value::I32(val)) => Ok(*val),
        Some(Value::I64(val)) => Ok(*val as i32),
        _ => Err(RuntimeError::NativeFunctionError {
            name: fn_name.to_string(),
            reason: format!("expected int32 at argument index {index}"),
        }),
    }
}

fn read_bool_arg(args: &[Value], index: usize) -> bool {
    args.get(index).is_some_and(Value::is_truthy)
}

fn read_string_arg(vm: &VirtualMachine, args: &[Value], index: usize) -> String {
    match args.get(index) {
        Some(Value::Ref(addr)) if *addr > 0 => vm.heap.read_string(*addr).unwrap_or_default(),
        _ => String::new(),
    }
}

fn get_thread_handle(
    vm: &VirtualMachine,
    handle_id: i64,
    fn_name: &str,
) -> Result<Arc<VmThreadHandle>, RuntimeError> {
    if handle_id <= 0 {
        return Err(RuntimeError::ThreadStateError {
            reason: format!("{fn_name}: invalid thread handle id {handle_id}"),
        });
    }
    vm.thread_manager
        .get_thread(handle_id as u64)
        .ok_or_else(|| RuntimeError::ThreadStateError {
            reason: format!("{fn_name}: thread {handle_id} does not exist"),
        })
}

fn retain_value_if_ref(vm: &mut VirtualMachine, value: Value) -> Result<(), RuntimeError> {
    if let Value::Ref(addr) = value
        && addr > 0
    {
        crate::memory::arc::inc_ref(&mut vm.heap, addr)?;
    }
    Ok(())
}

fn retain_values_if_refs(vm: &mut VirtualMachine, values: &[Value]) -> Result<(), RuntimeError> {
    let mut retained = Vec::new();
    for value in values {
        if let Value::Ref(addr) = value
            && *addr > 0
        {
            if let Err(error) = crate::memory::arc::inc_ref(&mut vm.heap, *addr) {
                return Err(match release_retained_values(vm, &retained).err() {
                    Some(cleanup_error) => RuntimeError::ThreadStateError {
                        reason: format!(
                            "Failed to retain thread entry value: {error}; \
                             failed to release prior retained values: {cleanup_error}"
                        ),
                    },
                    None => error,
                });
            }
            retained.push(*value);
        }
    }
    Ok(())
}

fn release_retained_values(vm: &mut VirtualMachine, values: &[Value]) -> Result<(), RuntimeError> {
    let mut first_error = None;
    for value in values {
        if let Value::Ref(addr) = value
            && *addr > 0
            && let Err(error) = vm.release_reference(*addr)
            && first_error.is_none()
        {
            first_error = Some(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn invoke_guest_callable(
    vm: &mut VirtualMachine,
    callable: Value,
    call_args: &[Value],
) -> Result<(), RuntimeError> {
    let target_depth = vm.call_frames.len();
    match callable {
        Value::FnPtr(func_id) => {
            vm.push_frame(func_id, 0, call_args)?;
            vm.run_loop(target_depth)?;
            Ok(())
        }
        Value::Ref(closure_addr) if closure_addr > 0 => {
            let header = vm.heap.read_header(closure_addr)?;
            if header.tag != BlockTag::Closure {
                return Err(RuntimeError::InvalidCast {
                    from: format!("{}", header.tag),
                    to: "closure".to_string(),
                });
            }
            let func_id = vm.heap.read_u32(closure_addr)?;
            vm.push_frame(func_id, 0, call_args)?;
            if let Some(frame) = vm.call_frames.last_mut() {
                frame.active_closure = NonZeroU32::new(closure_addr);
            }
            vm.run_loop(target_depth)?;
            Ok(())
        }
        _ => Err(RuntimeError::ThreadStateError {
            reason: "Thread entry point callable is null or invalid".to_string(),
        }),
    }
}

fn invoke_thread_entry(
    vm: &mut VirtualMachine,
    entry_no_args: Value,
    entry_with_args: Value,
    entry_args: Value,
) -> Result<(), RuntimeError> {
    if !entry_no_args.is_null() {
        invoke_guest_callable(vm, entry_no_args, &[])
    } else if !entry_with_args.is_null() {
        invoke_guest_callable(vm, entry_with_args, &[entry_args])
    } else {
        Err(RuntimeError::ThreadStateError {
            reason: "Thread has no entry function configured".to_string(),
        })
    }
}

fn allocate_runtime_exception_object(
    vm: &mut VirtualMachine,
    class_short_name: &str,
    message: &str,
) -> Value {
    let found = vm.context.all_classes.iter().find(|candidate| {
        candidate.symbol == class_short_name
            || candidate.symbol.ends_with(&format!("::{class_short_name}"))
            || candidate.symbol.ends_with(&format!(".{class_short_name}"))
    });
    let Some(class_meta) = found else {
        return Value::Null;
    };
    let Ok(obj_addr) = vm.heap.allocate(class_meta.instance_size, BlockTag::Object) else {
        return Value::Null;
    };
    let _ = vm.heap.write_u32(obj_addr, class_meta.vtable_id);
    if class_meta.instance_size >= 16
        && let Ok(str_addr) = vm.heap.allocate(message.len(), BlockTag::String)
    {
        if vm.heap.write_bytes(str_addr, message.as_bytes()).is_ok() {
            if vm.heap.is_multithreaded() {
                vm.shared_interned_string_addrs
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push(str_addr);
            } else {
                vm.interned_string_addrs.push(str_addr);
            }
            let _ = vm
                .heap
                .write_u64(obj_addr + 8, Value::Ref(str_addr).to_raw_u64());
        } else {
            let _ = vm.heap.force_deallocate(str_addr);
        }
    }
    Value::Ref(obj_addr)
}

fn handle_worker_failure(
    worker_vm: &mut VirtualMachine,
    handle: &Arc<VmThreadHandle>,
    uncaught_handler: Value,
    error: RuntimeError,
) {
    let formatted = worker_vm.format_runtime_error(&error);
    let exc_class_name = match &error {
        RuntimeError::ThreadInterrupted { .. } => "ThreadInterruptedException",
        RuntimeError::ThreadAborted { .. } => "ThreadAbortError",
        RuntimeError::ThreadStateError { .. }
        | RuntimeError::ThreadDeadlock { .. }
        | RuntimeError::ThreadSpawnFailed { .. } => "ThreadStateException",
        RuntimeError::LockPoisoned { .. } => "LockPoisonedException",
        RuntimeError::LockStateError { .. } => "LockStateException",
        RuntimeError::DivideByZero => "ArithmeticException",
        RuntimeError::NullReferenceAccess => "NullPointerException",
        RuntimeError::IndexOutOfBounds { .. } => "IndexOutOfBoundsException",
        RuntimeError::InvalidCast { .. } => "InvalidCastException",
        RuntimeError::ArrayStoreMismatch { .. } => "ArrayStoreException",
        RuntimeError::OutOfMemory { .. } => "OutOfMemoryException",
        RuntimeError::StackOverflow { .. } => "StackOverflowError",
        RuntimeError::AssertionFailed { .. } => "AssertionError",
        _ => "RuntimeException",
    };
    let exc_obj = allocate_runtime_exception_object(worker_vm, exc_class_name, &formatted);
    *handle
        .uncaught_exception
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(UncaughtExceptionRecord {
        exception_value: exc_obj,
        formatted_message: formatted.clone(),
    });

    if !matches!(
        error,
        RuntimeError::ThreadAborted { .. } | RuntimeError::ThreadInterrupted { .. }
    ) {
        let per_thread_handler = *handle
            .uncaught_handler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let active_handler = per_thread_handler.unwrap_or(uncaught_handler);
        if !active_handler.is_null() && !exc_obj.is_null() {
            let _ = invoke_guest_callable(worker_vm, active_handler, &[exc_obj]);
        } else {
            eprintln!(
                "Exception in thread \"{}\" (id={}): {formatted}",
                handle.get_name(),
                handle.thread_id
            );
        }
    }
}

pub(crate) fn check_current_safepoint_for_blocking(
    vm: &mut VirtualMachine,
    handle: &Arc<VmThreadHandle>,
    context_label: &str,
) -> Result<(), RuntimeError> {
    let flags = handle.safepoint_flags.load(Ordering::Acquire);
    if vm.pending_abort || (flags & BIT_STOP_ABORT) != 0 {
        vm.pending_abort = true;
        return Err(RuntimeError::ThreadAborted {
            thread_id: handle.thread_id,
            reason: format!("Thread aborted during {context_label}"),
        });
    }
    if (flags & BIT_STOP_INTERRUPT) != 0 {
        let prev = handle
            .safepoint_flags
            .fetch_or(BIT_INTERRUPT_DELIVERED, Ordering::AcqRel);
        if (prev & BIT_INTERRUPT_DELIVERED) == 0 {
            let (_, budget_ticks) = vm.thread_manager.effective_stop_limits(handle, -1, -1);
            vm.abort_budget_remaining = if budget_ticks == 0 {
                u64::MAX
            } else {
                budget_ticks
            };
            return Err(RuntimeError::ThreadInterrupted {
                thread_id: handle.thread_id,
                reason: format!("Thread interrupted during {context_label}"),
            });
        }
        let deadline_ns = handle.abort_deadline_ns.load(Ordering::Acquire);
        if deadline_ns > 0 && vm.thread_manager.now_ns() >= deadline_ns {
            vm.thread_manager.force_abort(handle);
            vm.pending_abort = true;
            return Err(RuntimeError::ThreadAborted {
                thread_id: handle.thread_id,
                reason: format!("Thread stop timeout expired during {context_label}"),
            });
        }
    }
    Ok(())
}

fn native_create(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let name = read_string_arg(vm, args, 0);
    let handle = vm.thread_manager.create_thread(name);
    Ok(Value::I64(handle.thread_id as i64))
}

fn native_destructor_cleanup(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_destructor_cleanup")?;
    let owns_lifecycle = read_bool_arg(args, 1);
    if !owns_lifecycle || handle_id <= 0 {
        return Ok(Value::Null);
    }
    let timeout_ms = read_i64_arg(args, 2, "Thread::native_destructor_cleanup").unwrap_or(-1);
    let budget_ticks = read_i64_arg(args, 3, "Thread::native_destructor_cleanup").unwrap_or(-1);
    let Some(target) = vm.thread_manager.get_thread(handle_id as u64) else {
        return Ok(Value::Null);
    };
    if target.thread_id == vm.thread_handle.thread_id {
        return Ok(Value::Null);
    }
    if target.is_joinable() && target.get_state() != ThreadState::New {
        if vm.pending_abort {
            vm.thread_manager.force_abort(&target);
        }
        vm.thread_manager.stop_and_wait(
            Some(&vm.thread_handle),
            &target,
            timeout_ms,
            budget_ticks,
        )?;
    }
    if matches!(
        target.get_state(),
        ThreadState::Terminated | ThreadState::New
    ) {
        if let Some(record) = target
            .uncaught_exception
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
            && let Value::Ref(addr) = record.exception_value
            && addr > 0
        {
            let _ = vm.release_reference(addr);
        }
        if let Some(Value::Ref(addr)) = target
            .uncaught_handler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
            && addr > 0
        {
            let _ = vm.release_reference(addr);
        }
        vm.thread_manager.remove_thread(target.thread_id);
    } else {
        // Detached running thread: publish `handle_dropped = true` first, then re-check
        // state with SeqCst ordering so neither `native_destructor_cleanup` nor
        // `finalize_worker_thread` can miss the handoff (Dekker-style pairing).
        target.handle_dropped.store(true, Ordering::SeqCst);
        if matches!(
            target.get_state(),
            ThreadState::Terminated | ThreadState::New
        ) {
            if let Some(record) = target
                .uncaught_exception
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
                && let Value::Ref(addr) = record.exception_value
                && addr > 0
            {
                let _ = vm.release_reference(addr);
            }
            if let Some(Value::Ref(addr)) = target
                .uncaught_handler
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
                && addr > 0
            {
                let _ = vm.release_reference(addr);
            }
            vm.thread_manager.remove_thread(target.thread_id);
        }
    }
    Ok(Value::Null)
}

fn native_start(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_start")?;
    let entry_no_args = args.get(1).copied().unwrap_or(Value::Null);
    let entry_with_args = args.get(2).copied().unwrap_or(Value::Null);
    let entry_args = args.get(3).copied().unwrap_or(Value::Null);
    let uncaught_handler = args.get(4).copied().unwrap_or(Value::Null);

    let handle = get_thread_handle(vm, handle_id, "Thread::native_start")?;

    // Retain entry closures, arguments, and handler across thread/fiber lifetime.
    let retained_values = [entry_no_args, entry_with_args, entry_args, uncaught_handler];
    retain_values_if_refs(vm, &retained_values)?;
    if let Err(error) = vm
        .thread_manager
        .mark_thread_starting_for(Some(&vm.thread_handle), &handle)
    {
        return Err(match release_retained_values(vm, &retained_values).err() {
            Some(cleanup_error) => RuntimeError::ThreadStateError {
                reason: format!(
                    "Failed to start thread: {error}; \
                     failed to release retained entry values: {cleanup_error}"
                ),
            },
            None => error,
        });
    }
    {
        let mut retained = handle
            .retained_entry_refs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        retained.extend(retained_values);
    }

    if vm.guest_thread_mode == crate::options::ThreadMode::Fiber && crate::vm::fiber::is_in_fiber()
    {
        let handle_for_fiber = Arc::clone(&handle);
        let stack_size = handle.stack_size_bytes.load(Ordering::Relaxed);
        let entry_closure: crate::vm::fiber::FiberEntryFn = Box::new(move |fiber_vm| {
            let exec_result = fiber_vm.catch_worker_panic(|inner_vm| {
                if let Err(error) =
                    invoke_thread_entry(inner_vm, entry_no_args, entry_with_args, entry_args)
                {
                    handle_worker_failure(inner_vm, &handle_for_fiber, uncaught_handler, error);
                }
                Ok(())
            });
            if let Err(error) = exec_result {
                let mut uncaught = handle_for_fiber
                    .uncaught_exception
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if uncaught.is_none() {
                    *uncaught = Some(UncaughtExceptionRecord {
                        exception_value: Value::Null,
                        formatted_message: fiber_vm.format_runtime_error(&error),
                    });
                }
            }
            let retained = std::mem::take(
                &mut *handle_for_fiber
                    .retained_entry_refs
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
            let _ = release_retained_values(fiber_vm, &retained);
            // Detached handle cleanup runs after `mark_thread_finished` inside FiberScheduler
            // to preserve Dekker ordering with `native_detach`.
            Ok(Value::Null)
        });
        if let Err(err) =
            crate::vm::fiber::queue_child_fiber(Arc::clone(&handle), entry_closure, stack_size)
        {
            let retained = std::mem::take(
                &mut *handle
                    .retained_entry_refs
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
            let _ = release_retained_values(vm, &retained);
            vm.thread_manager.mark_thread_finished(&handle);
            if handle.handle_dropped.load(Ordering::SeqCst) {
                if let Some(Value::Ref(addr)) = handle
                    .uncaught_handler
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .take()
                    && addr > 0
                {
                    let _ = vm.release_reference(addr);
                }
                vm.thread_manager.remove_thread(handle.thread_id);
            }
            return Err(err);
        }
        return Ok(Value::Null);
    }

    vm.enable_multithreading();

    let mut worker_vm = vm.clone_for_worker(Arc::clone(&handle));
    let handle_clone = Arc::clone(&handle);
    let mut builder = std::thread::Builder::new().name(handle.get_name());
    let stack_size = handle.stack_size_bytes.load(Ordering::Relaxed);
    if stack_size > 0 {
        builder = builder.stack_size(stack_size);
    }
    let start_gate = Arc::new(std::sync::Barrier::new(2));
    let worker_start_gate = Arc::clone(&start_gate);

    let join_handle = builder
        .spawn(move || {
            worker_start_gate.wait();
            let _active_guard = ActiveThreadScopeGuard::push(Arc::clone(&handle_clone));
            let platform_handle = current_platform_thread_handle();
            *handle_clone
                .os_thread_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(platform_handle);

            let configured_prio =
                ThreadPriority::from_i32(i32::from(handle_clone.priority.load(Ordering::Acquire)));
            if configured_prio != ThreadPriority::Normal {
                apply_os_thread_priority(Some(platform_handle), configured_prio);
            }

            let exec_result = worker_vm.catch_worker_panic(|worker_vm| {
                if let Err(error) =
                    invoke_thread_entry(worker_vm, entry_no_args, entry_with_args, entry_args)
                {
                    handle_worker_failure(worker_vm, &handle_clone, uncaught_handler, error);
                }
                Ok(())
            });
            if let Err(error) = exec_result {
                let mut uncaught = handle_clone
                    .uncaught_exception
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if uncaught.is_none() {
                    *uncaught = Some(UncaughtExceptionRecord {
                        exception_value: Value::Null,
                        formatted_message: worker_vm.format_runtime_error(&error),
                    });
                }
            }
            worker_vm.finalize_worker_thread();
        })
        .map_err(|io_err| {
            let retained = std::mem::take(
                &mut *handle
                    .retained_entry_refs
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            );
            let cleanup_error = release_retained_values(vm, &retained).err();
            vm.thread_manager.mark_thread_finished(&handle);
            vm.control.unregister_handle(&handle);
            let reason = if let Some(cleanup_error) = cleanup_error {
                format!(
                    "Failed to spawn OS thread: {io_err}; \
                     failed to release retained entry values: {cleanup_error}"
                )
            } else {
                format!("Failed to spawn OS thread: {io_err}")
            };
            RuntimeError::ThreadSpawnFailed { reason }
        })?;

    handle.publish_join_handle(join_handle, &start_gate);
    Ok(Value::Null)
}

fn native_run(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_run")?;
    let entry_no_args = args.get(1).copied().unwrap_or(Value::Null);
    let entry_with_args = args.get(2).copied().unwrap_or(Value::Null);
    let entry_args = args.get(3).copied().unwrap_or(Value::Null);
    let uncaught_handler = args.get(4).copied().unwrap_or(Value::Null);

    let handle = get_thread_handle(vm, handle_id, "Thread::native_run")?;
    vm.thread_manager
        .mark_thread_starting_for(Some(&vm.thread_handle), &handle)?;

    let parent_handle = Arc::clone(&vm.thread_handle);
    *handle
        .parent_inline_handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&parent_handle));
    *handle
        .os_thread_handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(current_platform_thread_handle());

    // Mark the parent handle Waiting while `vm.thread_handle` is swapped to the inline child,
    // so STW cycle collection does not wait 250ms for the temporarily inactive parent handle.
    parent_handle.enter_blocked_state(ThreadState::Waiting);
    let saved_handle = std::mem::replace(&mut vm.thread_handle, Arc::clone(&handle));
    let saved_budget = vm.abort_budget_remaining;
    let saved_pending_abort = vm.pending_abort;
    vm.abort_budget_remaining = 0;
    vm.pending_abort = false;

    struct InlineRunGuard {
        vm_ptr: *mut VirtualMachine,
        saved_handle: Option<Arc<crate::vm::thread::VmThreadHandle>>,
        child_handle: Arc<crate::vm::thread::VmThreadHandle>,
        saved_budget: u64,
        saved_pending_abort: bool,
        propagate_child_abort: bool,
    }
    impl Drop for InlineRunGuard {
        fn drop(&mut self) {
            if let Some(saved_handle) = self.saved_handle.take() {
                // Safety: `InlineRunGuard` is dropped synchronously within `native_run`
                // while exclusively borrowing `vm`.
                let vm = unsafe { &mut *self.vm_ptr };
                let child_pending_abort = vm.pending_abort;
                self.child_handle
                    .cpu_time_ns
                    .store(current_os_thread_cpu_time_ns(), Ordering::Release);
                vm.thread_handle = saved_handle;
                vm.thread_handle
                    .resume_from_blocked(&vm.thread_manager, ThreadState::Waiting);
                vm.abort_budget_remaining = self.saved_budget;
                vm.pending_abort =
                    self.saved_pending_abort || (self.propagate_child_abort && child_pending_abort);
                vm.thread_manager.mark_thread_finished(&self.child_handle);
            }
        }
    }

    let _active_guard = ActiveThreadScopeGuard::push(Arc::clone(&handle));
    let mut inline_guard = InlineRunGuard {
        vm_ptr: std::ptr::from_mut(vm),
        saved_handle: Some(saved_handle),
        child_handle: Arc::clone(&handle),
        saved_budget,
        saved_pending_abort,
        propagate_child_abort: true,
    };
    let exec_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Safety: `inline_guard` is not used until after this closure completes or unwinds.
        let vm_ref = unsafe { &mut *inline_guard.vm_ptr };
        invoke_thread_entry(vm_ref, entry_no_args, entry_with_args, entry_args)
    }));

    match exec_result {
        Ok(Ok(())) => {
            inline_guard.propagate_child_abort = false;
            drop(inline_guard);
            Ok(Value::Null)
        }
        Ok(Err(error)) => {
            let error_clone = error.clone();
            let vm_ptr = inline_guard.vm_ptr;
            let handle_for_fail = Arc::clone(&handle);
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let vm_ref = unsafe { &mut *vm_ptr };
                handle_worker_failure(vm_ref, &handle_for_fail, uncaught_handler, error_clone);
            }));
            drop(inline_guard);
            Err(error)
        }
        Err(panic_payload) => {
            drop(inline_guard);
            std::panic::resume_unwind(panic_payload);
        }
    }
}

fn handle_join_interrupt(
    vm: &mut VirtualMachine,
    waiter: &Arc<crate::vm::thread::VmThreadHandle>,
    err: RuntimeError,
) -> RuntimeError {
    if matches!(err, RuntimeError::ThreadInterrupted { .. }) {
        waiter
            .safepoint_flags
            .fetch_or(BIT_INTERRUPT_DELIVERED, Ordering::AcqRel);
        let (_, budget_ticks) = vm.thread_manager.effective_stop_limits(waiter, -1, -1);
        vm.abort_budget_remaining = if budget_ticks == 0 {
            u64::MAX
        } else {
            budget_ticks
        };
    }
    err
}

fn native_join(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_join")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_join")?;
    if target.get_state() == ThreadState::New {
        return Ok(Value::Null);
    }
    let waiter = Arc::clone(&vm.thread_handle);
    if crate::vm::fiber::is_in_fiber() {
        if target.detached.load(Ordering::Acquire) {
            return Err(RuntimeError::ThreadStateError {
                reason: format!("Cannot join detached thread {}", target.thread_id),
            });
        }
        vm.thread_manager
            .begin_join_wait(waiter.thread_id, target.thread_id)?;
        struct FiberJoinGuard {
            tm: Arc<crate::vm::thread::ThreadManager>,
            waiter: Arc<crate::vm::thread::VmThreadHandle>,
        }
        impl Drop for FiberJoinGuard {
            fn drop(&mut self) {
                self.tm.end_join_wait(self.waiter.thread_id);
                self.waiter.waiting_on_thread_id.store(0, Ordering::Release);
                self.waiter
                    .resume_from_blocked(&self.tm, ThreadState::Waiting);
            }
        }
        let _join_guard = FiberJoinGuard {
            tm: Arc::clone(&vm.thread_manager),
            waiter: Arc::clone(&waiter),
        };
        waiter
            .waiting_on_thread_id
            .store(target.thread_id, Ordering::Release);
        waiter.enter_blocked_state(ThreadState::Waiting);
        while target.get_state() != ThreadState::Terminated {
            if let Err(err) = check_current_safepoint_for_blocking(vm, &waiter, "join") {
                return Err(handle_join_interrupt(vm, &waiter, err));
            }
            let flags = waiter.safepoint_flags.load(Ordering::Acquire);
            let wait_deadline = if (flags & BIT_STOP_INTERRUPT) != 0 {
                let deadline_ns = waiter.abort_deadline_ns.load(Ordering::Acquire);
                (deadline_ns > 0).then(|| {
                    let remaining_ns = deadline_ns.saturating_sub(vm.thread_manager.now_ns());
                    Instant::now() + Duration::from_nanos(remaining_ns)
                })
            } else {
                None
            };
            let _ =
                crate::vm::fiber::suspend_current(crate::vm::fiber::FiberYieldReason::WaitThread {
                    target: Arc::clone(&target),
                    deadline: wait_deadline,
                    wake_on_stop: true,
                });
        }
        drop(_join_guard);
        let maybe_os_join = {
            let mut join_handle = target
                .join_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if target.detached.load(Ordering::Acquire) {
                return Err(RuntimeError::ThreadStateError {
                    reason: format!("Cannot join detached thread {}", target.thread_id),
                });
            }
            join_handle.take()
        };
        if let Some(os_join) = maybe_os_join {
            let _ = os_join.join();
        }
        return Ok(Value::Null);
    }
    waiter.enter_blocked_state(ThreadState::Waiting);
    let join_res = vm.thread_manager.join_thread(Some(&waiter), &target, None);
    waiter.resume_from_blocked(&vm.thread_manager, ThreadState::Waiting);
    match join_res {
        Ok(_) => Ok(Value::Null),
        Err(err) => Err(handle_join_interrupt(vm, &waiter, err)),
    }
}

fn native_join_timeout(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_join_timeout")?;
    let timeout_ms = read_i64_arg(args, 1, "Thread::native_join_timeout")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_join_timeout")?;
    if target.get_state() == ThreadState::New {
        return Ok(Value::Bool(true));
    }
    let waiter = Arc::clone(&vm.thread_handle);
    if crate::vm::fiber::is_in_fiber() {
        if target.detached.load(Ordering::Acquire) {
            return Err(RuntimeError::ThreadStateError {
                reason: format!("Cannot join detached thread {}", target.thread_id),
            });
        }
        vm.thread_manager
            .begin_join_wait(waiter.thread_id, target.thread_id)?;
        struct FiberJoinGuard {
            tm: Arc<crate::vm::thread::ThreadManager>,
            waiter: Arc<crate::vm::thread::VmThreadHandle>,
        }
        impl Drop for FiberJoinGuard {
            fn drop(&mut self) {
                self.tm.end_join_wait(self.waiter.thread_id);
                self.waiter.waiting_on_thread_id.store(0, Ordering::Release);
                self.waiter
                    .resume_from_blocked(&self.tm, ThreadState::Waiting);
            }
        }
        let _join_guard = FiberJoinGuard {
            tm: Arc::clone(&vm.thread_manager),
            waiter: Arc::clone(&waiter),
        };
        let deadline = Instant::now().checked_add(Duration::from_millis(timeout_ms.max(0) as u64));
        waiter
            .waiting_on_thread_id
            .store(target.thread_id, Ordering::Release);
        waiter.enter_blocked_state(ThreadState::Waiting);
        while target.get_state() != ThreadState::Terminated {
            if let Some(limit) = deadline
                && Instant::now() >= limit
            {
                return Ok(Value::Bool(false));
            }
            if let Err(err) = check_current_safepoint_for_blocking(vm, &waiter, "join_timeout") {
                return Err(handle_join_interrupt(vm, &waiter, err));
            }
            let flags = waiter.safepoint_flags.load(Ordering::Acquire);
            let abort_deadline = if (flags & BIT_STOP_INTERRUPT) != 0 {
                let deadline_ns = waiter.abort_deadline_ns.load(Ordering::Acquire);
                (deadline_ns > 0).then(|| {
                    let remaining_ns = deadline_ns.saturating_sub(vm.thread_manager.now_ns());
                    Instant::now() + Duration::from_nanos(remaining_ns)
                })
            } else {
                None
            };
            let wait_deadline = match (deadline, abort_deadline) {
                (Some(lhs), Some(rhs)) => Some(lhs.min(rhs)),
                (lhs, rhs) => lhs.or(rhs),
            };
            let _ =
                crate::vm::fiber::suspend_current(crate::vm::fiber::FiberYieldReason::WaitThread {
                    target: Arc::clone(&target),
                    deadline: wait_deadline,
                    wake_on_stop: true,
                });
        }
        drop(_join_guard);
        let maybe_os_join = {
            let mut join_handle = target
                .join_handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if target.detached.load(Ordering::Acquire) {
                return Err(RuntimeError::ThreadStateError {
                    reason: format!("Cannot join detached thread {}", target.thread_id),
                });
            }
            join_handle.take()
        };
        if let Some(os_join) = maybe_os_join {
            let _ = os_join.join();
        }
        return Ok(Value::Bool(true));
    }
    waiter.enter_blocked_state(ThreadState::Waiting);
    let join_res = vm
        .thread_manager
        .join_thread(Some(&waiter), &target, Some(timeout_ms.max(0)));
    waiter.resume_from_blocked(&vm.thread_manager, ThreadState::Waiting);
    join_res
        .map(Value::Bool)
        .map_err(|err| handle_join_interrupt(vm, &waiter, err))
}

fn native_detach(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_detach")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_detach")?;
    target.detach();
    Ok(Value::Null)
}

fn native_request_stop(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_request_stop")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_request_stop")?;
    vm.thread_manager.request_stop(&target, -1, -1);
    Ok(Value::Null)
}

fn native_request_stop_with_timeout(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_request_stop_with_timeout")?;
    let timeout_ms = read_i64_arg(args, 1, "Thread::native_request_stop_with_timeout")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_request_stop_with_timeout")?;
    vm.thread_manager
        .request_stop(&target, timeout_ms.max(0), -1);
    Ok(Value::Null)
}

fn native_force_abort(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_force_abort")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_force_abort")?;
    vm.thread_manager.force_abort(&target);
    Ok(Value::Null)
}

fn native_stop(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_stop")?;
    let timeout_ms = read_i64_arg(args, 1, "Thread::native_stop").unwrap_or(-1);
    let budget_ticks = read_i64_arg(args, 2, "Thread::native_stop").unwrap_or(-1);
    let target = get_thread_handle(vm, handle_id, "Thread::native_stop")?;
    let waiter = Arc::clone(&vm.thread_handle);
    vm.thread_manager
        .stop_and_wait(Some(&waiter), &target, timeout_ms, budget_ticks)?;
    Ok(Value::Null)
}

fn native_is_stop_requested(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_is_stop_requested")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_is_stop_requested")?;
    let flags = target.safepoint_flags.load(Ordering::Acquire);
    Ok(Value::Bool((flags & BIT_STOP_INTERRUPT) != 0))
}

fn native_is_aborting(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_is_aborting")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_is_aborting")?;
    let flags = target.safepoint_flags.load(Ordering::Acquire);
    Ok(Value::Bool((flags & BIT_STOP_ABORT) != 0))
}

fn native_get_name(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_get_name")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_get_name")?;
    let name = target.get_name();
    let bytes = name.as_bytes();
    let addr = vm.heap.allocate(bytes.len(), BlockTag::String)?;
    vm.heap.write_bytes(addr, bytes)?;
    Ok(Value::Ref(addr))
}

fn native_set_name(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_name")?;
    let new_name = read_string_arg(vm, args, 1);
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_name")?;
    target.set_name(new_name.clone());
    let os_handle = *target
        .os_thread_handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    apply_os_thread_name(os_handle, &new_name);
    Ok(Value::Null)
}

fn native_get_priority(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_get_priority")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_get_priority")?;
    Ok(Value::I32(i32::from(
        target.priority.load(Ordering::Acquire),
    )))
}

fn native_set_priority(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_priority")?;
    let priority_ord = read_i32_arg(args, 1, "Thread::native_set_priority")?;
    if vm.context.options.sandboxed && priority_ord > ThreadPriority::Normal as i32 {
        return Err(RuntimeError::SecurityViolation {
            action: "elevating thread priority".to_string(),
        });
    }
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_priority")?;
    let priority = ThreadPriority::from_i32(priority_ord);
    target.priority.store(priority as u8, Ordering::Release);
    let os_handle = *target
        .os_thread_handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if os_handle.is_some() {
        Ok(Value::Bool(apply_os_thread_priority(os_handle, priority)))
    } else {
        Ok(Value::Bool(true))
    }
}

fn native_set_affinity(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_affinity")?;
    if vm.context.options.sandboxed {
        return Err(RuntimeError::SecurityViolation {
            action: "setting thread CPU affinity".to_string(),
        });
    }
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_affinity")?;
    let Some(Value::Ref(arr_addr)) = args.get(1).copied() else {
        return Ok(Value::Bool(false));
    };
    if arr_addr == 0 {
        return Ok(Value::Bool(false));
    }
    let Ok(header) = vm.heap.read_header(arr_addr) else {
        return Ok(Value::Bool(false));
    };
    if !header.tag.is_array_header_layout() {
        return Ok(Value::Bool(false));
    }
    let arr_len = vm.heap.read_u32(arr_addr).unwrap_or(0) as usize;
    let elem_size = vm.heap.read_u8(arr_addr + 4).unwrap_or(4) as usize;
    let Some(total_bytes) = arr_len.checked_mul(elem_size) else {
        return Ok(Value::Bool(false));
    };
    if elem_size == 0
        || (arr_addr as usize)
            .checked_add(8)
            .and_then(|start| start.checked_add(total_bytes))
            .is_none_or(|end| end > vm.heap.buffer.len())
    {
        return Ok(Value::Bool(false));
    }
    let mut cores = Vec::with_capacity(arr_len);
    for idx in 0..arr_len {
        let elem_addr = arr_addr + 8 + (idx * elem_size) as u32;
        let core_id = if elem_size == 8 {
            vm.heap.read_u64(elem_addr).unwrap_or(0) as i32
        } else {
            vm.heap.read_u32(elem_addr).unwrap_or(0) as i32
        };
        cores.push(core_id);
    }
    let os_handle = *target
        .os_thread_handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(Value::Bool(apply_os_thread_affinity(os_handle, &cores)))
}

fn native_get_cpu_time_ns(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_get_cpu_time_ns")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_get_cpu_time_ns")?;
    if target.thread_id == vm.thread_handle.thread_id {
        let now_cpu = current_os_thread_cpu_time_ns();
        target.cpu_time_ns.store(now_cpu, Ordering::Release);
        return Ok(Value::I64(now_cpu));
    }
    Ok(Value::I64(target.cpu_time_ns.load(Ordering::Acquire)))
}

fn native_get_state(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_get_state")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_get_state")?;
    Ok(Value::I32(i32::from(target.state.load(Ordering::Acquire))))
}

fn native_is_alive(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_is_alive")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_is_alive")?;
    Ok(Value::Bool(target.is_alive()))
}

fn native_is_joinable(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_is_joinable")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_is_joinable")?;
    Ok(Value::Bool(target.is_joinable()))
}

fn native_is_daemon(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_is_daemon")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_is_daemon")?;
    Ok(Value::Bool(target.is_daemon.load(Ordering::Acquire)))
}

fn native_set_daemon(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_daemon")?;
    let daemon = read_bool_arg(args, 1);
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_daemon")?;
    target.set_daemon_before_start(daemon)?;
    Ok(Value::Null)
}

fn native_set_stack_size(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_stack_size")?;
    let stack_bytes = read_i64_arg(args, 1, "Thread::native_set_stack_size")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_stack_size")?;
    target.set_stack_size_before_start(stack_bytes)?;
    Ok(Value::Null)
}

fn native_set_stop_timeout(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_stop_timeout")?;
    let timeout_ms = read_i64_arg(args, 1, "Thread::native_set_stop_timeout")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_stop_timeout")?;
    target.stop_timeout_ms.store(timeout_ms, Ordering::Release);
    Ok(Value::Null)
}

fn native_get_stop_timeout(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_get_stop_timeout")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_get_stop_timeout")?;
    let (timeout_ms, _) = vm.thread_manager.effective_stop_limits(&target, -1, -1);
    Ok(Value::I64(timeout_ms as i64))
}

fn native_set_stop_budget(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_stop_budget")?;
    let budget_ticks = read_i64_arg(args, 1, "Thread::native_set_stop_budget")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_stop_budget")?;
    target
        .stop_budget_ticks
        .store(budget_ticks, Ordering::Release);
    Ok(Value::Null)
}

fn native_get_stop_budget(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_get_stop_budget")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_get_stop_budget")?;
    let (_, budget_ticks) = vm.thread_manager.effective_stop_limits(&target, -1, -1);
    Ok(Value::I64(budget_ticks as i64))
}

fn native_get_exception(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_get_exception")?;
    let target = get_thread_handle(vm, handle_id, "Thread::native_get_exception")?;
    let guard = target
        .uncaught_exception
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(record) = guard.as_ref() {
        if let Value::Ref(addr) = record.exception_value
            && addr > 0
        {
            crate::memory::arc::inc_ref(&mut vm.heap, addr)?;
        }
        Ok(record.exception_value)
    } else {
        Ok(Value::Null)
    }
}

fn native_set_uncaught_handler(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_set_uncaught_handler")?;
    let handler = args.get(1).copied().unwrap_or(Value::Null);
    let target = get_thread_handle(vm, handle_id, "Thread::native_set_uncaught_handler")?;
    retain_value_if_ref(vm, handler)?;
    let prev = target
        .uncaught_handler
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .replace(handler);
    if let Some(Value::Ref(old_addr)) = prev
        && old_addr > 0
    {
        let _ = vm.release_reference(old_addr);
    }
    Ok(Value::Null)
}

fn native_current_id(vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
    Ok(Value::I64(vm.thread_handle.thread_id as i64))
}

fn native_exists(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let handle_id = read_i64_arg(args, 0, "Thread::native_exists")?;
    if handle_id <= 0 {
        return Ok(Value::Bool(false));
    }
    Ok(Value::Bool(
        vm.thread_manager.get_thread(handle_id as u64).is_some(),
    ))
}

fn sleep_duration_interruptible(
    vm: &mut VirtualMachine,
    total_duration: Duration,
) -> Result<Value, RuntimeError> {
    let handle = Arc::clone(&vm.thread_handle);
    check_current_safepoint_for_blocking(vm, &handle, "sleep")?;
    if total_duration.is_zero() {
        if crate::vm::fiber::is_in_fiber() {
            let _ = crate::vm::fiber::suspend_current(crate::vm::fiber::FiberYieldReason::YieldNow);
        } else {
            std::thread::yield_now();
        }
        return Ok(Value::Null);
    }
    let _ = handle.state.compare_exchange(
        ThreadState::Running as u8,
        ThreadState::Sleeping as u8,
        Ordering::SeqCst,
        Ordering::SeqCst,
    );
    let start = Instant::now();
    loop {
        if let Err(err) = check_current_safepoint_for_blocking(vm, &handle, "sleep") {
            handle.resume_from_blocked(&vm.thread_manager, ThreadState::Sleeping);
            return Err(err);
        }
        let elapsed = start.elapsed();
        if elapsed >= total_duration {
            break;
        }
        let slice = (total_duration - elapsed).min(Duration::from_millis(50));
        if crate::vm::fiber::is_in_fiber() {
            let _ = crate::vm::fiber::suspend_current(crate::vm::fiber::FiberYieldReason::Sleep {
                deadline: Instant::now() + slice,
            });
        } else {
            handle.wait_park_timeout(slice);
        }
    }
    handle.resume_from_blocked(&vm.thread_manager, ThreadState::Sleeping);
    Ok(Value::Null)
}

fn native_sleep_ms(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let millis = read_i64_arg(args, 0, "Thread::native_sleep_ms")?;
    sleep_duration_interruptible(vm, Duration::from_millis(millis.max(0) as u64))
}

fn native_sleep_ns(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let nanos = read_i64_arg(args, 0, "Thread::native_sleep_ns")?;
    sleep_duration_interruptible(vm, Duration::from_nanos(nanos.max(0) as u64))
}

fn native_sleep_until(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let target_epoch_ms = read_i64_arg(args, 0, "Thread::native_sleep_until")?;
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| dur.as_millis() as i64);
    let remaining_ms = target_epoch_ms.saturating_sub(now_ms).max(0) as u64;
    sleep_duration_interruptible(vm, Duration::from_millis(remaining_ms))
}

fn native_yield_now(vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
    let handle = Arc::clone(&vm.thread_handle);
    check_current_safepoint_for_blocking(vm, &handle, "yield_now")?;
    if crate::vm::fiber::is_in_fiber() {
        let _ = crate::vm::fiber::suspend_current(crate::vm::fiber::FiberYieldReason::YieldNow);
    } else {
        std::thread::yield_now();
    }
    check_current_safepoint_for_blocking(vm, &handle, "yield_now")?;
    Ok(Value::Null)
}

fn native_check_interrupted(
    vm: &mut VirtualMachine,
    _args: &[Value],
) -> Result<Value, RuntimeError> {
    let handle = Arc::clone(&vm.thread_handle);
    check_current_safepoint_for_blocking(vm, &handle, "check_interrupted")?;
    Ok(Value::Null)
}

fn native_is_current_stop_requested(
    vm: &mut VirtualMachine,
    _args: &[Value],
) -> Result<Value, RuntimeError> {
    let flags = vm.thread_handle.safepoint_flags.load(Ordering::Acquire);
    Ok(Value::Bool((flags & BIT_STOP_INTERRUPT) != 0))
}

fn native_is_fiber_mode(vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
    Ok(Value::Bool(
        vm.guest_thread_mode == crate::options::ThreadMode::Fiber,
    ))
}

fn native_is_entry_fiber_mode(
    vm: &mut VirtualMachine,
    _args: &[Value],
) -> Result<Value, RuntimeError> {
    Ok(Value::Bool(
        vm.entry_thread_mode == crate::options::ThreadMode::Fiber,
    ))
}

fn native_hardware_concurrency(
    _vm: &mut VirtualMachine,
    _args: &[Value],
) -> Result<Value, RuntimeError> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    Ok(Value::I32(cores as i32))
}

fn native_active_count(vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
    Ok(Value::I32(
        vm.thread_manager.active_count.load(Ordering::Acquire) as i32,
    ))
}

fn native_all_thread_ids(vm: &mut VirtualMachine, _args: &[Value]) -> Result<Value, RuntimeError> {
    let ids = vm.thread_manager.all_thread_ids();
    let arr_addr =
        alloc_array_trap(&mut vm.heap, ids.len(), 8, 7, 0).map_err(|trap| trap.into_inner())?;
    for (index, tid) in ids.iter().enumerate() {
        let elem_addr = arr_addr + 8 + (index * 8) as u32;
        vm.heap.write_u64(elem_addr, *tid)?;
    }
    Ok(Value::Ref(arr_addr))
}

fn native_stop_all(vm: &mut VirtualMachine, args: &[Value]) -> Result<Value, RuntimeError> {
    let timeout_ms = read_i64_arg(args, 0, "Thread::native_stop_all").unwrap_or(-1);
    let current_id = vm.thread_handle.thread_id;
    let ids = vm.thread_manager.all_thread_ids();
    for tid in &ids {
        if *tid != current_id
            && let Some(target) = vm.thread_manager.get_thread(*tid)
        {
            vm.thread_manager.request_stop(&target, timeout_ms, -1);
        }
    }
    let waiter = Arc::clone(&vm.thread_handle);
    for tid in ids {
        if tid != current_id
            && let Some(target) = vm.thread_manager.get_thread(tid)
        {
            vm.thread_manager
                .stop_and_wait(Some(&waiter), &target, timeout_ms, -1)?;
        }
    }
    Ok(Value::Null)
}

fn native_set_default_uncaught_handler(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let handler = args.first().copied().unwrap_or(Value::Null);
    retain_value_if_ref(vm, handler)?;
    let prev = vm
        .thread_manager
        .default_uncaught_handler
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .replace(handler);
    if let Some(Value::Ref(old_addr)) = prev
        && old_addr > 0
    {
        let _ = vm.release_reference(old_addr);
    }
    Ok(Value::Null)
}

fn native_set_default_stop_timeout(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let timeout_ms = read_i64_arg(args, 0, "Thread::native_set_default_stop_timeout")?;
    vm.thread_manager
        .default_stop_timeout_ms
        .store(timeout_ms.max(0), Ordering::Release);
    Ok(Value::Null)
}

fn native_set_default_stop_budget(
    vm: &mut VirtualMachine,
    args: &[Value],
) -> Result<Value, RuntimeError> {
    let budget_ticks = read_i64_arg(args, 0, "Thread::native_set_default_stop_budget")?;
    vm.thread_manager
        .default_stop_budget_ticks
        .store(budget_ticks.max(0), Ordering::Release);
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::RuntimeOptions;

    #[test]
    fn owning_thread_destructor_releases_registry_handle() {
        let context =
            crate::context::RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        let handle = vm.thread_manager.create_thread("owned-thread".to_string());
        let args = [
            Value::I64(handle.thread_id as i64),
            Value::Bool(true),
            Value::I64(-1),
            Value::I64(-1),
        ];

        native_destructor_cleanup(&mut vm, &args).expect("destructor cleanup");

        assert!(vm.thread_manager.get_thread(handle.thread_id).is_none());
    }

    #[test]
    fn nonowning_thread_destructor_keeps_registry_handle() {
        let context =
            crate::context::RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        let handle = vm
            .thread_manager
            .create_thread("aliased-thread".to_string());
        let args = [
            Value::I64(handle.thread_id as i64),
            Value::Bool(false),
            Value::I64(-1),
            Value::I64(-1),
        ];

        native_destructor_cleanup(&mut vm, &args).expect("destructor cleanup");

        assert!(vm.thread_manager.get_thread(handle.thread_id).is_some());
    }

    #[test]
    fn detached_running_thread_destructor_keeps_registry_until_exit() {
        let context =
            crate::context::RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        let handle = vm
            .thread_manager
            .create_thread("detached-running".to_string());
        vm.thread_manager
            .mark_thread_starting(&handle)
            .expect("start state");
        handle.detached.store(true, Ordering::Release);

        let args = [
            Value::I64(handle.thread_id as i64),
            Value::Bool(true),
            Value::I64(-1),
            Value::I64(-1),
        ];
        native_destructor_cleanup(&mut vm, &args).expect("destructor cleanup");

        assert!(handle.handle_dropped.load(Ordering::Acquire));
        assert!(vm.thread_manager.get_thread(handle.thread_id).is_some());
    }

    #[test]
    fn failed_entry_retain_rolls_back_before_thread_start() {
        let context =
            crate::context::RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        let retained_addr = vm
            .heap
            .allocate(8, BlockTag::Object)
            .expect("heap allocation");
        let handle = vm.thread_manager.create_thread("invalid-entry".to_string());
        let invalid_addr = u32::MAX - 7;

        assert!(
            native_start(
                &mut vm,
                &[
                    Value::I64(handle.thread_id as i64),
                    Value::Ref(retained_addr),
                    Value::Ref(invalid_addr),
                    Value::Null,
                    Value::Null,
                ],
            )
            .is_err()
        );

        assert_eq!(handle.get_state(), ThreadState::New);
        assert_eq!(vm.thread_manager.active_count.load(Ordering::Acquire), 1);
        assert_eq!(
            vm.heap
                .read_header(retained_addr)
                .expect("retained header")
                .ref_count,
            1
        );
    }

    #[test]
    fn failed_exception_retain_is_reported() {
        let context =
            crate::context::RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        let handle = vm
            .thread_manager
            .create_thread("exception-owner".to_string());
        *handle
            .uncaught_exception
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(UncaughtExceptionRecord {
            exception_value: Value::Ref(u32::MAX - 7),
            formatted_message: "invalid test reference".to_string(),
        });

        assert!(native_get_exception(&mut vm, &[Value::I64(handle.thread_id as i64)]).is_err());
    }

    #[test]
    fn failed_handler_retains_do_not_replace_existing_handlers() {
        let context =
            crate::context::RuntimeContext::new(RuntimeOptions::new()).expect("runtime context");
        let mut vm = VirtualMachine::new(context);
        let handle = vm.thread_manager.create_thread("handler-owner".to_string());
        *handle
            .uncaught_handler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Value::I64(7));

        assert!(
            native_set_uncaught_handler(
                &mut vm,
                &[
                    Value::I64(handle.thread_id as i64),
                    Value::Ref(u32::MAX - 7),
                ],
            )
            .is_err()
        );
        assert_eq!(
            *handle
                .uncaught_handler
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            Some(Value::I64(7))
        );

        *vm.thread_manager
            .default_uncaught_handler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Value::I64(9));
        assert!(native_set_default_uncaught_handler(&mut vm, &[Value::Ref(u32::MAX - 7)]).is_err());
        assert_eq!(
            *vm.thread_manager
                .default_uncaught_handler
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            Some(Value::I64(9))
        );
    }
}
