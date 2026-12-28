//! Integration tests for `RuntimeController` and `ManagedRuntime` across Fiber and OS modes.

use solix_common::{JitMode, ThreadMode};
use solix_compilation::{BuildProfile, CompilationOptions, CompilationPipeline};
use solix_runtime::{
    ManagedRuntime, RuntimeContext, RuntimeError, RuntimeErrorCode, RuntimeLifecycleState,
    RuntimeOptions, Value, VirtualMachine,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn compile_source(name: &str, src: &str, jit_mode: JitMode) -> solix_common::BinaryProgram {
    let options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_jit_mode(jit_mode)
        .with_source(name, src);
    let mut ctx = solix_compilation::CompilationContext::CompilationContext::new(options);
    let mut pipeline = CompilationPipeline::standard();
    pipeline.execute(&mut ctx).expect("compile succeeds");
    ctx.emission_artifacts.expect("emission artifacts").program
}

#[test]
fn disabled_controller_returns_control_disabled_error() {
    let prog = compile_source(
        "ctrl_disabled.slx",
        "public int32 main() { return 7; }",
        JitMode::Eager,
    );
    let ctx = RuntimeContext::new(RuntimeOptions::new().with_binary(prog)).expect("ctx");
    let vm = VirtualMachine::new(ctx);
    let ctrl = vm.controller();
    assert!(!ctrl.is_enabled());
    let err = ctrl.pause().expect_err("pause must fail when disabled");
    assert_eq!(err.error_code(), RuntimeErrorCode::ControlDisabled);
    assert_eq!(err.error_code().code_str(), "R0036");
}

#[test]
fn fiber_mode_pause_resume_and_stop_while_paused() {
    let src = r#"
public int32 main() {
    int64 i = 0;
    while (true) {
        i = i + 1;
    }
    return 1;
}
"#;
    let prog = compile_source("ctrl_fiber.slx", src, JitMode::Eager);
    let ctx = Arc::new(
        RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(prog)
                .with_entry_thread_mode(ThreadMode::Fiber)
                .with_guest_thread_mode(ThreadMode::Fiber)
                .with_controllable(true),
        )
        .expect("ctx"),
    );
    let mut managed = ManagedRuntime::new(ctx);
    let ctrl = managed.controller();
    managed.start().expect("start");

    // Wait until execution has actually entered the Running state and executed instructions.
    let wait_start = Instant::now();
    while (ctrl.state() != RuntimeLifecycleState::Running || ctrl.executed_instructions() == 0)
        && wait_start.elapsed() < Duration::from_secs(2)
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(ctrl.state(), RuntimeLifecycleState::Running);

    let paused = ctrl
        .pause_timeout(Duration::from_secs(2))
        .expect("pause_timeout");
    assert!(paused, "fiber VM should pause cleanly");
    assert_eq!(ctrl.state(), RuntimeLifecycleState::Paused);

    let executed_at_pause = ctrl.executed_instructions();
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(
        ctrl.executed_instructions(),
        executed_at_pause,
        "paused VM must not advance"
    );

    // Resume briefly, verify progress, then pause and stop while paused.
    ctrl.resume();
    std::thread::sleep(Duration::from_millis(30));
    let paused_again = ctrl
        .pause_timeout(Duration::from_secs(2))
        .expect("pause again");
    assert!(paused_again);
    assert!(
        ctrl.executed_instructions() > executed_at_pause,
        "resumed VM must make progress"
    );

    let stopped = managed.stop(Duration::from_secs(2)).expect("stop");
    assert!(stopped, "stop while paused must unwind cleanly");
    assert_eq!(ctrl.state(), RuntimeLifecycleState::Stopped);
}

#[test]
fn os_mode_live_rate_limit_and_restart() {
    let src = r#"
public int32 main() {
    int64 i = 0;
    while (i < 50000) {
        i = i + 1;
    }
    return 42;
}
"#;
    let prog = compile_source("ctrl_os.slx", src, JitMode::Off);
    let ctx = Arc::new(
        RuntimeContext::new(
            RuntimeOptions::new()
                .with_binary(prog)
                .with_entry_thread_mode(ThreadMode::Os)
                .with_guest_thread_mode(ThreadMode::Os)
                .with_controllable(true)
                .with_rate_limit(100_000),
        )
        .expect("ctx"),
    );
    let mut managed = ManagedRuntime::new(ctx);
    let ctrl = managed.controller();
    assert_eq!(ctrl.rate_limit(), Some(100_000));

    let t0 = Instant::now();
    managed.start().expect("start");
    std::thread::sleep(Duration::from_millis(25));
    // Remove rate limit on the fly; run should finish promptly instead of taking ~2s+.
    ctrl.set_rate_limit(None);
    assert_eq!(ctrl.rate_limit(), None);
    let val = managed.wait().expect("wait");
    assert_eq!(val, Value::I32(42));
    assert!(
        t0.elapsed() < Duration::from_secs(2),
        "disabling rate limit live should let run finish quickly"
    );

    // Restart should run cleanly from fresh state with initial options restored.
    managed.restart(Duration::from_secs(2)).expect("restart");
    let ctrl2 = managed.controller();
    ctrl2.set_rate_limit(None);
    let val2 = managed.wait().expect("wait after restart");
    assert_eq!(val2, Value::I32(42));
}

#[test]
fn live_instruction_budget_top_up_and_exhaustion() {
    let src = r#"
public int32 main() {
    int64 i = 0;
    while (i < 2000) {
        i = i + 1;
    }
    return 99;
}
"#;
    let prog = compile_source("ctrl_budget.slx", src, JitMode::Eager);
    let ctx = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(prog)
            .with_instruction_budget(200),
    )
    .expect("ctx");
    let mut vm = VirtualMachine::new(ctx);
    let ctrl = vm.controller();
    assert!(ctrl.is_enabled());
    // Initial 200-op slice is already reserved into `vm.gas_remaining`;
    // `vm.remaining_instruction_budget()` includes both reserved + shared pool.
    assert_eq!(vm.remaining_instruction_budget(), Some(200));

    ctrl.add_instruction_budget(300);
    assert_eq!(vm.remaining_instruction_budget(), Some(500));

    let err = vm.run().expect_err("should exhaust 500 instruction budget");
    assert!(matches!(
        err,
        RuntimeError::InstructionBudgetExceeded { budget: 500, .. }
    ));
}
