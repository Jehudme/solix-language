//! Unit and integration tests for VM snapshot / restore.

use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
use solix_runtime::{
    JitMode, ManagedRuntime, RuntimeContext, RuntimeError, RuntimeLifecycleState, RuntimeOptions,
    SNAPSHOT_HEADER_SIZE, SNAPSHOT_MAGIC, SNAPSHOT_VERSION, Value,
};
use std::sync::Arc;
use std::time::Duration;

fn build_loop_sum_program(limit: i32) -> BinaryProgram {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("Main::main", 0, 0, 8);
    // r0 = acc = 0
    // r1 = i = 1
    // r2 = limit
    // r3 = 1
    // r4 = cond (i <= limit)
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 0));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, 1));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 2, limit));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 3, 1));
    // pc 4: loop header: r4 = (r1 <= r2)
    func.instructions
        .push(Instruction::format_a(OpCode::LteI32, 0, 4, 1, 2));
    // pc 5: jump forward +4 to pc 9 if !r4
    func.instructions
        .push(Instruction::format_c(OpCode::JumpIfFalse, 0, 4, 4));
    // pc 6: r0 = r0 + r1
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    // pc 7: r1 = r1 + r3
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 1, 1, 3));
    // pc 8: jump back -4 to pc 4
    func.instructions
        .push(Instruction::format_c(OpCode::Jump, 0, 0, -4));
    // pc 9: return r0
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);
    binary
}

#[test]
fn test_snapshot_pause_mid_loop_restore_and_resume() {
    let limit = 10_000i32;
    let expected = limit * (limit + 1) / 2;

    let options = RuntimeOptions::new()
        .with_binary(build_loop_sum_program(limit))
        .with_jit_mode(JitMode::Off)
        .with_controllable(true)
        .with_rate_limit(50_000);
    let context = Arc::new(RuntimeContext::new(options).expect("create context"));
    let mut rt1 = ManagedRuntime::new(context);
    let ctrl1 = rt1.controller();

    // Negative: Idle runtime cannot be snapshotted.
    let idle_err = rt1.snapshot().expect_err("idle snapshot must fail");
    assert!(matches!(idle_err, RuntimeError::ThreadStateError { .. }));

    rt1.start().expect("start rt1");
    std::thread::sleep(Duration::from_millis(25));

    assert!(
        ctrl1
            .pause_timeout(Duration::from_secs(5))
            .expect("pause timeout"),
        "VM should pause"
    );
    assert_eq!(ctrl1.state(), RuntimeLifecycleState::Paused);

    let snapshot_bytes = rt1.snapshot().expect("capture snapshot");
    assert!(snapshot_bytes.len() > SNAPSHOT_HEADER_SIZE);
    assert_eq!(&snapshot_bytes[0..8], &SNAPSHOT_MAGIC);
    let ver = u32::from_le_bytes([
        snapshot_bytes[8],
        snapshot_bytes[9],
        snapshot_bytes[10],
        snapshot_bytes[11],
    ]);
    assert_eq!(ver, SNAPSHOT_VERSION);
    let snap_exec = ctrl1.executed_instructions();

    // Snapshot is repeatable while still paused.
    let snapshot_bytes_2 = rt1.snapshot().expect("second capture while paused");
    assert_eq!(snapshot_bytes, snapshot_bytes_2);

    // Tear down original runtime completely.
    assert!(rt1.stop(Duration::from_secs(5)).expect("stop rt1"));
    drop(ctrl1);
    drop(rt1);

    // Restore into a brand-new ManagedRuntime.
    let mut rt2 = ManagedRuntime::restore(&snapshot_bytes).expect("restore rt2");
    let ctrl2 = rt2.controller();
    assert_eq!(ctrl2.state(), RuntimeLifecycleState::Paused);
    assert_eq!(ctrl2.executed_instructions(), snap_exec);

    // Lift rate limit so continuation finishes immediately.
    ctrl2.set_rate_limit(None);
    rt2.start().expect("start restored rt2");
    ctrl2.resume();

    let result = rt2.wait().expect("wait rt2");
    assert_eq!(result, Value::I32(expected));
    assert!(ctrl2.executed_instructions() >= snap_exec);

    // Negative: finished runtime cannot be snapshotted.
    let stopped_err = rt2.snapshot().expect_err("stopped snapshot must fail");
    assert!(matches!(stopped_err, RuntimeError::ThreadStateError { .. }));
}

#[test]
fn test_snapshot_restore_rejects_malformed_and_corrupt_bytes() {
    let options = RuntimeOptions::new()
        .with_binary(build_loop_sum_program(1_000_000))
        .with_jit_mode(JitMode::Off)
        .with_controllable(true)
        .with_rate_limit(10_000);
    let context = Arc::new(RuntimeContext::new(options).expect("create context"));
    let mut rt = ManagedRuntime::new(context);
    let ctrl = rt.controller();
    rt.start().expect("start");
    std::thread::sleep(Duration::from_millis(10));
    assert!(ctrl.pause_timeout(Duration::from_secs(5)).expect("pause"));
    let valid = rt.snapshot().expect("snapshot");
    assert!(rt.stop(Duration::from_secs(5)).expect("stop"));

    // Empty / too small
    assert!(matches!(
        ManagedRuntime::restore(&[]),
        Err(RuntimeError::BinaryLoadError { .. })
    ));
    assert!(matches!(
        ManagedRuntime::restore(&valid[..16]),
        Err(RuntimeError::BinaryLoadError { .. })
    ));

    // Bad magic
    let mut bad_magic = valid.clone();
    bad_magic[0] ^= 0xFF;
    assert!(matches!(
        ManagedRuntime::restore(&bad_magic),
        Err(RuntimeError::BinaryLoadError { .. })
    ));

    // Wrong version
    let mut bad_ver = valid.clone();
    bad_ver[8..12].copy_from_slice(&999u32.to_le_bytes());
    assert!(matches!(
        ManagedRuntime::restore(&bad_ver),
        Err(RuntimeError::BinaryLoadError { .. })
    ));

    // Checksum mismatch (corrupt payload byte)
    let mut bad_sum = valid.clone();
    let last = bad_sum.len() - 1;
    bad_sum[last] ^= 0x01;
    let err = ManagedRuntime::restore(&bad_sum)
        .err()
        .expect("corrupt checksum must fail");
    assert!(err.to_string().contains("checksum"), "got: {err}");

    // Truncated payload
    assert!(matches!(
        ManagedRuntime::restore(&valid[..valid.len() - 4]),
        Err(RuntimeError::BinaryLoadError { .. })
    ));

    // Trailing bytes
    let mut trailing = valid.clone();
    trailing.push(0xAA);
    let err = ManagedRuntime::restore(&trailing)
        .err()
        .expect("trailing bytes must fail");
    assert!(err.to_string().contains("trailing"), "got: {err}");
}
