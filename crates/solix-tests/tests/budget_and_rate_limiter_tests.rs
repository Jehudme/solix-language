//! Integration tests for bytecode instruction budget (`--instruction-budget`) and
//! execution speed / rate limiting (`--rate-limit`) across both interpreter (`JitMode::Off`)
//! and Cranelift JIT (`JitMode::Eager`).

#![forbid(unsafe_code)]

use solix_common::bytecode::{BinaryProgram, JitMode};
use solix_compilation::CompilationContext::{BuildProfile, CompilationContext, CompilationOptions};
use solix_runtime::exceptions::{RuntimeError, RuntimeErrorCode};
use solix_runtime::{RuntimeContext, RuntimeOptions, Value, VirtualMachine};
use std::time::{Duration, Instant};

fn compile_source(source: &str, rate_limit: Option<u64>) -> BinaryProgram {
    let options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_rate_limit(rate_limit)
        .with_source("budget_test.slx", source.to_string());
    let mut ctx = CompilationContext::new(options);
    ctx.execute().expect("compile budget test source");
    ctx.emission_artifacts.expect("emission artifacts").program
}

#[test]
fn compilation_stamps_recommended_rate_limit_into_slxb() {
    let binary = compile_source("int32 main() { return 42; }", Some(123_456));
    assert_eq!(binary.version_minor, 7);
    assert_eq!(binary.recommended_rate_limit(), Some(123_456));

    let bytes = binary.try_to_bytes().expect("serialize slxb");
    let decoded = BinaryProgram::from_bytes(&bytes).expect("decode slxb");
    assert_eq!(decoded.recommended_rate_limit(), Some(123_456));

    let manifest_only =
        BinaryProgram::from_bytes_manifest_only(&bytes).expect("decode manifest only");
    assert_eq!(manifest_only.recommended_rate_limit(), Some(123_456));
}

#[test]
fn instruction_budget_traps_uncatchably_in_interpreter_and_jit() {
    let src = r#"
        int32 main() {
            int64 acc = 0;
            try {
                for (int32 i = 0; i < 100000; i = i + 1) {
                    acc = acc + i;
                }
            } catch (Exception err) {
                return -999;
            }
            return 0;
        }
    "#;
    let binary = compile_source(src, None);

    for jit_mode in [JitMode::Off, JitMode::Eager] {
        let options = RuntimeOptions::new()
            .with_binary(binary.clone())
            .with_jit_override(Some(jit_mode))
            .with_instruction_budget(500);
        let ctx = RuntimeContext::new(options).expect("build context");
        let mut vm = VirtualMachine::try_new(ctx).expect("create vm");
        let err = vm
            .run()
            .expect_err("expected InstructionBudgetExceeded trap");
        assert_eq!(
            err.error_code(),
            RuntimeErrorCode::InstructionBudgetExceeded
        );
        assert_eq!(err.error_code().code_str(), "R0035");
        assert!(
            matches!(
                err,
                RuntimeError::InstructionBudgetExceeded {
                    budget: 500,
                    executed
                } if executed >= 500
            ),
            "unexpected error for {jit_mode:?}: {err:?}"
        );
    }
}

#[test]
fn instruction_budget_sufficient_succeeds_and_reports_counts() {
    let src = r#"
        int32 main() {
            int32 acc = 0;
            for (int32 i = 0; i < 100; i = i + 1) {
                acc = acc + i;
            }
            return acc;
        }
    "#;
    let binary = compile_source(src, None);

    for jit_mode in [JitMode::Off, JitMode::Eager] {
        let budget = 100_000u64;
        let options = RuntimeOptions::new()
            .with_binary(binary.clone())
            .with_jit_override(Some(jit_mode))
            .with_instruction_budget(budget);
        let ctx = RuntimeContext::new(options).expect("build context");
        let mut vm = VirtualMachine::try_new(ctx).expect("create vm");
        let result = vm.run().expect("run within budget");
        assert_eq!(result, Value::I32(4950));
        let executed = vm.executed_instructions();
        let remaining = vm
            .remaining_instruction_budget()
            .expect("remaining budget should be tracked");
        assert!(executed > 0, "expected executed > 0 for {jit_mode:?}");
        assert!(
            executed < budget,
            "expected executed ({executed}) < budget ({budget}) for {jit_mode:?}"
        );
        assert_eq!(
            executed.saturating_add(remaining),
            budget,
            "executed + remaining should equal budget for {jit_mode:?}"
        );
    }
}

#[test]
fn rate_limit_measurably_paces_execution_in_interpreter_and_jit() {
    let src = r#"
        int32 main() {
            int32 acc = 0;
            for (int32 i = 0; i < 400; i = i + 1) {
                acc = acc + 1;
            }
            return acc;
        }
    "#;
    let binary = compile_source(src, None);

    // At 10,000 ops/sec, ~1,000+ ops takes >= 100ms (use a generous lower bound of 50ms).
    for jit_mode in [JitMode::Off, JitMode::Eager] {
        let options = RuntimeOptions::new()
            .with_binary(binary.clone())
            .with_jit_override(Some(jit_mode))
            .with_rate_limit(10_000);
        let ctx = RuntimeContext::new(options).expect("build context");
        let mut vm = VirtualMachine::try_new(ctx).expect("create vm");
        let start = Instant::now();
        let result = vm.run().expect("run paced loop");
        let elapsed = start.elapsed();
        assert_eq!(result, Value::I32(400));
        assert!(
            elapsed >= Duration::from_millis(50),
            "expected rate-limited loop in {jit_mode:?} to take >= 50ms, took {elapsed:?}"
        );
    }
}
