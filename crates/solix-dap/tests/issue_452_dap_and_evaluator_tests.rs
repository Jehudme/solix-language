//! Regression tests for Issue #452: DAP evaluator, exception hooks, SetVariable,
//! Disassemble, breakpoint path matching, and Launch profile/args routing.

use solix_compilation::{BuildProfile, CompilationOptions, CompilationPipeline};
use solix_dap::controller::DapController;
use solix_dap::evaluator::{evaluate_expression_in_frame, interpolate_log_template};
use solix_dap::server::{setup_runtime_for_target, setup_runtime_for_target_with_profile};
use solix_dap::state::BreakpointEntry;
use solix_runtime::vm::debug::{DebugSignal, VmDebugHook};
use solix_runtime::{JitMode, RuntimeContext, RuntimeOptions, Value, VirtualMachine};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

fn compile_and_start_vm(source: &str) -> VirtualMachine {
    let options = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_package_metadata("dap452", "0.1.0", "")
        .with_source("main.slx", source);
    let mut ctx = solix_compilation::CompilationContext::CompilationContext::new(options);
    CompilationPipeline::standard()
        .execute(&mut ctx)
        .expect("compilation should succeed");
    let program = ctx.emission_artifacts.take().unwrap().program;
    let runtime_ctx = RuntimeContext::new(
        RuntimeOptions::new()
            .with_jit_mode(JitMode::Off)
            .with_binary(program),
    )
    .unwrap();
    let mut vm = VirtualMachine::try_new(runtime_ctx).unwrap();
    vm.initialize_statics().unwrap();
    let entry = vm.context.entry_point_function_id.unwrap();
    vm.push_frame(entry, 0, &[]).unwrap();
    vm
}

#[test]
fn test_452_evaluator_precedence_unary_indexing_strings_and_registers() {
    let vm = compile_and_start_vm("void main() {}\n");

    // 1. -5 - 3 == -8 (not -2)
    assert_eq!(
        evaluate_expression_in_frame("-5 - 3", &vm, 0).unwrap(),
        Value::I32(-8)
    );

    // 2. 10 * 2 / 3 == 6 (left-to-right associativity, not 10 * (2/3) == 0)
    assert_eq!(
        evaluate_expression_in_frame("10 * 2 / 3", &vm, 0).unwrap(),
        Value::I32(6)
    );

    // 3. Unary - on i32::MIN doesn't overflow/panic
    let min_expr = format!("-{}", i32::MIN);
    assert_eq!(
        evaluate_expression_in_frame(&min_expr, &vm, 0).unwrap(),
        Value::I32(i32::MIN.wrapping_neg())
    );

    // 4. Bool < Bool returns Err (not false)
    assert!(evaluate_expression_in_frame("true < false", &vm, 0).is_err());

    // 5. Logpoint interpolation renders clean primitives
    assert_eq!(
        interpolate_log_template("x={-5 - 3}, ok={true}", &vm, 0),
        "x=-8, ok=true"
    );
}

#[test]
fn test_452_evaluator_complex_indexing_and_string_comparison_in_live_vm() {
    let src = "\
class Holder {
    public int32[] arr;
    public int32 idx;
    public Holder() {
        this.arr = new int32[3];
        this.arr[0] = 11;
        this.arr[1] = 22;
        this.arr[2] = 33;
        this.idx = 1;
    }
}
int32 main() {
    Holder h = new Holder();
    int32 r0 = 999;
    string name = \"Alice\";
    return h.arr[0] + h.idx + r0;
}
";
    let mut vm = compile_and_start_vm(src);
    let main_id = vm.context.entry_point_function_id.unwrap();
    let target_pc = vm.context.all_functions[main_id as usize]
        .source_map
        .iter()
        .find(|entry| entry.line == 16)
        .expect("Find return line")
        .instruction_pc;
    let mut controller = DapController::new(Arc::new(AtomicBool::new(false)));
    controller.line_breakpoints.push(BreakpointEntry {
        source_path: "main.slx".to_string(),
        requested_line: 16,
        verified_line: 16,
        instruction_pc: target_pc,
        function_id: Some(main_id),
        condition_expression: None,
        hit_condition_expression: None,
        log_message_template: None,
        current_hit_count: 0,
    });
    let sig = vm.run_debug(&mut controller).unwrap();
    assert_eq!(sig, DebugSignal::Pause);

    let frame_idx = vm.call_frames.len() - 1;
    let h_val = evaluate_expression_in_frame("h", &vm, frame_idx).unwrap();
    let fields_dbg = if let Value::Ref(addr) = h_val {
        format!("{:?}", vm.inspect_object_fields(addr))
    } else {
        format!("{h_val:?}")
    };
    assert_eq!(
        evaluate_expression_in_frame("h.arr[0]", &vm, frame_idx).unwrap_or_else(|e| panic!(
            "{e}; locals={:?}; h_fields={fields_dbg}",
            vm.inspect_frame_locals(frame_idx)
        )),
        Value::I32(11)
    );
    assert_eq!(
        evaluate_expression_in_frame("h.arr[h.idx + 1]", &vm, frame_idx).unwrap(),
        Value::I32(33)
    );
    assert_eq!(
        evaluate_expression_in_frame("r0", &vm, frame_idx).unwrap(),
        Value::I32(999),
        "User local 'r0' must not be shadowed by VM register r0"
    );
    assert_eq!(
        evaluate_expression_in_frame("name == \"Alice\"", &vm, frame_idx).unwrap(),
        Value::Bool(true)
    );
    assert_eq!(
        evaluate_expression_in_frame("name != \"Bob\"", &vm, frame_idx).unwrap(),
        Value::Bool(true)
    );
}

#[test]
fn test_452_uncaught_exception_hook_pauses_vm_cleanly() {
    let mut vm = compile_and_start_vm(
        "void main() {\n    int32 a = 1;\n    int32 b = 0;\n    int32 c = a / b;\n}\n",
    );
    let mut controller = DapController::new(Arc::new(AtomicBool::new(false)));
    controller.break_on_uncaught_exceptions = true;
    let signal = vm
        .run_debug(&mut controller)
        .expect("Exception hook should pause instead of returning Err");
    assert_eq!(signal, DebugSignal::Pause);
    assert_eq!(controller.last_pause_reason, "exception");
}

#[test]
fn test_452_controller_breakpoint_path_separator_boundary() {
    let mut vm = compile_and_start_vm("void main() {\n    int32 x = 1;\n}\n");
    let mut controller = DapController::new(Arc::new(AtomicBool::new(false)));
    controller.line_breakpoints.push(BreakpointEntry {
        source_path: "other_main.slx".to_string(),
        requested_line: 2,
        verified_line: 2,
        function_id: vm.context.entry_point_function_id,
        instruction_pc: 0,
        condition_expression: None,
        hit_condition_expression: None,
        log_message_template: None,
        current_hit_count: 0,
    });
    let sig = controller
        .before_instruction(&vm, vm.context.entry_point_function_id.unwrap(), 0)
        .unwrap();
    assert_eq!(
        sig,
        DebugSignal::Continue,
        "'other_main.slx' must NOT match 'main.slx'"
    );
    let _ = vm.run_fast_step();
}

#[test]
fn test_452_launch_custom_sources_and_test_mode() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let custom_src = root.join("custom_src");
    std::fs::create_dir_all(&custom_src).unwrap();
    std::fs::write(
        root.join("manifest.yaml"),
        "configuration:\n  name: daptest\n  version: 0.1.0\nprofiles:\n  release:\n    kind: executable\n    sources:\n      - custom_src/main.slx\n",
    )
    .unwrap();
    let helper = custom_src.join("helper.slx");
    let main_file = custom_src.join("main.slx");
    std::fs::write(&helper, "public int32 val() { return 7; }\n").unwrap();
    std::fs::write(
        &main_file,
        "public class Main { public static void main() { int32 x = val(); } }\n",
    )
    .unwrap();

    let outputs = Arc::new(Mutex::new(Vec::new()));
    let (opts, _tmp) = setup_runtime_for_target_with_profile(
        &main_file,
        outputs.clone(),
        false,
        Some("release"),
        false,
    )
    .expect("Expected custom_src sibling files to be discovered and compiled");
    assert!(!opts.binaries.is_empty());
    let _ = setup_runtime_for_target(&main_file, outputs, false).expect("Default profile works");
}
