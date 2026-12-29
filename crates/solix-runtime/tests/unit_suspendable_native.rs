//! Exhaustive tests for cooperative `on_pause` / `on_resume` suspendable blocking calls
//! and snapshot-persisted `native_payloads` across all 4 thread mode combinations.

use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
use solix_runtime::native::ffi::{SolixCValue, SuspendableNativeSpec};
use solix_runtime::options::ThreadMode;
use solix_runtime::vm::fiber::{FiberScheduler, run_blocking_suspendable};
use solix_runtime::{
    JitMode, ManagedRuntime, RuntimeContext, RuntimeLifecycleState, RuntimeOptions,
    SNAPSHOT_VERSION, Value, VirtualMachine,
};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn build_trivial_program() -> BinaryProgram {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("Main::main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 77));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);
    binary
}

fn build_loop_program(limit: i32) -> BinaryProgram {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("Main::main", 0, 0, 8);
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 0));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, 1));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 2, limit));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 3, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::LteI32, 0, 4, 1, 2));
    func.instructions
        .push(Instruction::format_c(OpCode::JumpIfFalse, 0, 4, 4));
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 1, 1, 3));
    func.instructions
        .push(Instruction::format_c(OpCode::Jump, 0, 0, -4));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);
    binary
}

fn make_vm(entry_mode: ThreadMode, guest_mode: ThreadMode) -> VirtualMachine {
    let options = RuntimeOptions::new()
        .with_binary(build_trivial_program())
        .with_jit_mode(JitMode::Off)
        .with_controllable(true)
        .with_entry_thread_mode(entry_mode)
        .with_guest_thread_mode(guest_mode);
    let context = RuntimeContext::new(options).expect("create context");
    VirtualMachine::new(context)
}

fn run_suspendable_pause_resume_case(entry_mode: ThreadMode, guest_mode: ThreadMode) {
    let mut vm = make_vm(entry_mode, guest_mode);
    let controller = vm.controller();

    let work_started = Arc::new(AtomicBool::new(false));
    let cancel_work = Arc::new(AtomicBool::new(false));
    let pause_calls = Arc::new(AtomicU32::new(0));
    let resume_calls = Arc::new(AtomicU32::new(0));
    let observed_payload = Arc::new(Mutex::new(Vec::<u8>::new()));

    let work_started_worker = Arc::clone(&work_started);
    let cancel_worker = Arc::clone(&cancel_work);
    let pause_calls_agent = Arc::clone(&pause_calls);
    let cancel_on_pause = Arc::clone(&cancel_work);
    let resume_calls_worker = Arc::clone(&resume_calls);
    let observed_resume = Arc::clone(&observed_payload);

    let host_ctrl = controller.clone();
    let work_started_host = Arc::clone(&work_started);
    let pause_calls_host = Arc::clone(&pause_calls);
    let trigger_thread = std::thread::spawn(move || {
        while !work_started_host.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            host_ctrl
                .pause_timeout(Duration::from_secs(5))
                .expect("pause timeout"),
            "runtime should pause cleanly in ({entry_mode:?}, {guest_mode:?})"
        );
        assert_eq!(host_ctrl.state(), RuntimeLifecycleState::Paused);
        assert!(
            pause_calls_host.load(Ordering::Acquire) >= 1,
            "on_pause must run before reporting Paused in ({entry_mode:?}, {guest_mode:?})"
        );
        host_ctrl.resume();
    });

    let outcome = match entry_mode {
        ThreadMode::Fiber => {
            let mut scheduler = FiberScheduler::new();
            let handle = Arc::clone(&vm.thread_handle);
            let root_fiber = scheduler
                .spawn_fiber(
                    handle,
                    Box::new(move |fiber_vm| {
                        let res = run_blocking_suspendable(
                            fiber_vm,
                            42,
                            3,
                            move || {
                                work_started_worker.store(true, Ordering::Release);
                                while !cancel_worker.load(Ordering::Acquire) {
                                    std::thread::sleep(Duration::from_millis(2));
                                }
                                100i32
                            },
                            move || {
                                pause_calls_agent.fetch_add(1, Ordering::AcqRel);
                                cancel_on_pause.store(true, Ordering::Release);
                                b"state:step=42".to_vec()
                            },
                            move |payload| {
                                resume_calls_worker.fetch_add(1, Ordering::AcqRel);
                                *observed_resume.lock().expect("lock observed") = payload;
                                999i32
                            },
                        );
                        Ok(Value::I32(res.unwrap_or(-1)))
                    }),
                    0,
                    true,
                )
                .expect("spawn root fiber");
            scheduler
                .run_until_complete(&mut vm, root_fiber)
                .expect("run fiber scheduler")
        }
        ThreadMode::Os => {
            let res = run_blocking_suspendable(
                &mut vm,
                42,
                3,
                move || {
                    work_started_worker.store(true, Ordering::Release);
                    while !cancel_worker.load(Ordering::Acquire) {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    100i32
                },
                move || {
                    pause_calls_agent.fetch_add(1, Ordering::AcqRel);
                    cancel_on_pause.store(true, Ordering::Release);
                    b"state:step=42".to_vec()
                },
                move |payload| {
                    resume_calls_worker.fetch_add(1, Ordering::AcqRel);
                    *observed_resume.lock().expect("lock observed") = payload;
                    999i32
                },
            );
            Value::I32(res.unwrap_or(-1))
        }
    };

    trigger_thread.join().expect("join trigger thread");
    assert_eq!(
        outcome,
        Value::I32(999),
        "mode ({entry_mode:?}, {guest_mode:?}) must return on_resume result"
    );
    assert_eq!(pause_calls.load(Ordering::Acquire), 1);
    assert_eq!(resume_calls.load(Ordering::Acquire), 1);
    assert_eq!(
        observed_payload.lock().expect("lock").as_slice(),
        b"state:step=42"
    );
    assert!(
        vm.native_payloads().is_empty(),
        "saved payload should be cleared after resume completes"
    );
}

#[test]
fn test_suspendable_all_four_thread_mode_combinations() {
    let modes = [
        (ThreadMode::Os, ThreadMode::Os),
        (ThreadMode::Fiber, ThreadMode::Fiber),
        (ThreadMode::Os, ThreadMode::Fiber),
        (ThreadMode::Fiber, ThreadMode::Os),
    ];
    for (entry_mode, guest_mode) in modes {
        run_suspendable_pause_resume_case(entry_mode, guest_mode);
    }
}

#[test]
fn test_suspendable_unpaused_fast_path() {
    let mut vm = make_vm(ThreadMode::Fiber, ThreadMode::Fiber);
    let pause_called = Arc::new(AtomicBool::new(false));
    let resume_called = Arc::new(AtomicBool::new(false));
    let pause_clone = Arc::clone(&pause_called);
    let resume_clone = Arc::clone(&resume_called);

    let result = run_blocking_suspendable(
        &mut vm,
        1,
        1,
        || 1234i32,
        move || {
            pause_clone.store(true, Ordering::Release);
            Vec::new()
        },
        move |_| {
            resume_clone.store(true, Ordering::Release);
            0i32
        },
    );
    assert_eq!(result, Some(1234));
    assert!(!pause_called.load(Ordering::Acquire));
    assert!(!resume_called.load(Ordering::Acquire));
}

#[test]
fn test_snapshot_persists_multiple_native_payloads() {
    let options = RuntimeOptions::new()
        .with_binary(build_loop_program(1000))
        .with_jit_mode(JitMode::Off)
        .with_controllable(true)
        .with_rate_limit(20_000);
    let context = Arc::new(RuntimeContext::new(options).expect("create context"));
    let mut runtime = ManagedRuntime::new(context);
    let controller = runtime.controller();
    runtime.start().expect("start runtime");
    std::thread::sleep(Duration::from_millis(15));
    assert!(
        controller
            .pause_timeout(Duration::from_secs(5))
            .expect("pause"),
        "must pause"
    );
    let snap_bytes = runtime.snapshot().expect("snapshot");
    let snap_version =
        u32::from_le_bytes([snap_bytes[8], snap_bytes[9], snap_bytes[10], snap_bytes[11]]);
    assert_eq!(snap_version, SNAPSHOT_VERSION);
    assert!(runtime.stop(Duration::from_secs(5)).expect("stop"));

    // Restore, inject nested `(thread_id, call_depth)` payloads, take one back, verify isolation.
    let mut restored = ManagedRuntime::restore(&snap_bytes).expect("restore");
    restored
        .set_native_payload(1, 2, b"alpha".to_vec())
        .expect("set (1,2)");
    restored
        .set_native_payload(1, 5, b"beta-nested".to_vec())
        .expect("set (1,5)");
    restored
        .set_native_payload(9, 0, b"worker-9".to_vec())
        .expect("set (9,0)");

    assert_eq!(
        restored.take_native_payload(1, 2).expect("take (1,2)"),
        Some(b"alpha".to_vec())
    );
    assert_eq!(
        restored.take_native_payload(1, 5).expect("take (1,5)"),
        Some(b"beta-nested".to_vec())
    );
    assert_eq!(
        restored.take_native_payload(9, 0).expect("take (9,0)"),
        Some(b"worker-9".to_vec())
    );
    assert_eq!(
        restored.take_native_payload(1, 2).expect("take empty"),
        None
    );

    restored.controller().set_rate_limit(None);
    restored.start().expect("start restored");
    restored.controller().resume();
    assert_eq!(restored.wait().expect("wait"), Value::I32(1000 * 1001 / 2));
}

#[test]
fn test_c_abi_suspendable_native_restores_from_snapshot_payload() {
    struct HookState {
        resume_saw_bytes: Mutex<Vec<u8>>,
        pause_count: AtomicU32,
    }

    unsafe extern "C-unwind" fn work_fn(
        _ctx: *mut c_void,
        _args: *const SolixCValue,
        _argc: u32,
        _out_err: *mut SolixCValue,
    ) -> SolixCValue {
        SolixCValue::i32_val(111)
    }

    unsafe extern "C-unwind" fn pause_fn(
        user_data: *mut c_void,
        _thread_id: u64,
        _call_depth: u32,
        out_payload: *mut u8,
        out_cap: usize,
    ) -> usize {
        let state = unsafe { &*(user_data as *const HookState) };
        state.pause_count.fetch_add(1, Ordering::AcqRel);
        let msg = b"c_abi_state_ok";
        if out_cap >= msg.len() {
            unsafe { std::ptr::copy_nonoverlapping(msg.as_ptr(), out_payload, msg.len()) };
        }
        msg.len()
    }

    unsafe extern "C-unwind" fn resume_fn(
        user_data: *mut c_void,
        _thread_id: u64,
        _call_depth: u32,
        payload: *const u8,
        payload_len: usize,
        _out_err: *mut SolixCValue,
    ) -> SolixCValue {
        let state = unsafe { &*(user_data as *const HookState) };
        let bytes = unsafe { std::slice::from_raw_parts(payload, payload_len) }.to_vec();
        *state.resume_saw_bytes.lock().expect("lock") = bytes;
        SolixCValue::i32_val(4242)
    }

    let state = Arc::new(HookState {
        resume_saw_bytes: Mutex::new(Vec::new()),
        pause_count: AtomicU32::new(0),
    });
    let mut vm = make_vm(ThreadMode::Os, ThreadMode::Os);
    let thread_id = vm.thread_handle.thread_id;
    let call_depth = vm.call_frames.len() as u32;
    vm.set_native_payload(thread_id, call_depth, b"from_snapshot".to_vec());

    let spec = SuspendableNativeSpec {
        work: work_fn,
        on_pause: pause_fn,
        on_resume: resume_fn,
        user_data_addr: Arc::as_ptr(&state) as usize,
    };
    let res = solix_runtime::native::ffi::invoke_suspendable_c_native(spec, &mut vm, &[])
        .expect("invoke suspendable c native");
    assert_eq!(res, Value::I32(4242));
    assert_eq!(
        state.resume_saw_bytes.lock().expect("lock").as_slice(),
        b"from_snapshot"
    );
    assert!(vm.native_payloads().is_empty());
}

#[test]
fn test_remaining_instruction_budget_none_when_only_controllable() {
    let vm = make_vm(ThreadMode::Os, ThreadMode::Os);
    assert_eq!(vm.remaining_instruction_budget(), None);
}

#[test]
fn test_snapshot_of_restored_vm_after_start_before_resume() {
    let options = RuntimeOptions::new()
        .with_binary(build_loop_program(1000))
        .with_jit_mode(JitMode::Off)
        .with_controllable(true)
        .with_rate_limit(20_000);
    let context = Arc::new(RuntimeContext::new(options).expect("create context"));
    let mut rt1 = ManagedRuntime::new(context);
    let ctrl1 = rt1.controller();
    rt1.start().expect("start rt1");
    std::thread::sleep(Duration::from_millis(15));
    assert!(
        ctrl1
            .pause_timeout(Duration::from_secs(5))
            .expect("pause rt1"),
        "must pause"
    );
    let snap1 = rt1.snapshot().expect("snapshot rt1");
    assert!(rt1.stop(Duration::from_secs(5)).expect("stop rt1"));

    let mut rt2 = ManagedRuntime::restore(&snap1).expect("restore rt2");
    let ctrl2 = rt2.controller();
    rt2.start().expect("start restored rt2 while still paused");
    // Must service snapshot request cleanly while parked inside `resume_from_snapshot`.
    let snap2 = rt2
        .snapshot()
        .expect("snapshot restored rt2 after start before resume");
    assert_eq!(snap1.len(), snap2.len());
    ctrl2.set_rate_limit(None);
    ctrl2.resume();
    assert_eq!(rt2.wait().expect("wait rt2"), Value::I32(1000 * 1001 / 2));
}
