//! Verification and integration tests for Solix DAP features.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use solix_common::bytecode::BinaryProgram;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_dap::controller::DapController;
use solix_dap::evaluator::{
    check_hit_condition, evaluate_expression_in_frame, interpolate_log_template,
};
use solix_dap::state::{
    BreakpointEntry, SteppingState, VariableReferenceManager, VariableScopeType,
};
use solix_runtime::native::builtins::{builtin_print, builtin_println};
use solix_runtime::value::Value;
use solix_runtime::vm::debug::DebugSignal;
use solix_runtime::{RuntimeContext, RuntimeOptions, VirtualMachine};

#[test]
fn test_variable_reference_manager_lifecycle() {
    let mut reference_manager = VariableReferenceManager::new();

    let first_ref = reference_manager.allocate_reference(VariableScopeType::FrameLocals(0));
    let second_ref = reference_manager.allocate_reference(VariableScopeType::GlobalStatics);
    let third_ref = reference_manager.allocate_reference(VariableScopeType::ObjectFields(42));

    assert_eq!(first_ref, 1000);
    assert_eq!(second_ref, 1001);
    assert_eq!(third_ref, 1002);

    assert_eq!(
        reference_manager.resolve_reference(first_ref),
        Some(&VariableScopeType::FrameLocals(0))
    );
    assert_eq!(
        reference_manager.resolve_reference(second_ref),
        Some(&VariableScopeType::GlobalStatics)
    );
    assert_eq!(
        reference_manager.resolve_reference(third_ref),
        Some(&VariableScopeType::ObjectFields(42))
    );

    reference_manager.reset_transient_references();
    assert_eq!(reference_manager.resolve_reference(first_ref), None);

    let reused_first_ref = reference_manager.allocate_reference(VariableScopeType::FrameLocals(1));
    assert_eq!(reused_first_ref, 1000);
}

#[test]
fn test_evaluator_literals_and_arithmetic() {
    let runtime_options = RuntimeOptions::new();
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    let virtual_machine = VirtualMachine::new(runtime_context);

    // Literal evaluations
    let bool_true_result =
        evaluate_expression_in_frame("true", &virtual_machine, 0).expect("Evaluate true");
    assert_eq!(bool_true_result, Value::Bool(true));

    let bool_false_result =
        evaluate_expression_in_frame("false", &virtual_machine, 0).expect("Evaluate false");
    assert_eq!(bool_false_result, Value::Bool(false));

    let int_result = evaluate_expression_in_frame("42", &virtual_machine, 0).expect("Evaluate 42");
    assert_eq!(int_result, Value::I32(42));

    // Binary arithmetic
    let addition_result =
        evaluate_expression_in_frame("10 + 20", &virtual_machine, 0).expect("Evaluate 10 + 20");
    assert_eq!(addition_result, Value::I32(30));

    let multiplication_result =
        evaluate_expression_in_frame("5 * 8", &virtual_machine, 0).expect("Evaluate 5 * 8");
    assert_eq!(multiplication_result, Value::I32(40));

    // Binary comparison
    let comparison_equal_result =
        evaluate_expression_in_frame("10 == 10", &virtual_machine, 0).expect("Evaluate 10 == 10");
    assert_eq!(comparison_equal_result, Value::Bool(true));

    let comparison_less_result =
        evaluate_expression_in_frame("10 < 5", &virtual_machine, 0).expect("Evaluate 10 < 5");
    assert_eq!(comparison_less_result, Value::Bool(false));
}

#[test]
fn test_evaluator_float_and_mixed_arithmetic() {
    let runtime_options = RuntimeOptions::new();
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    let virtual_machine = VirtualMachine::new(runtime_context);

    // Floating-point arithmetic
    let float_add_result =
        evaluate_expression_in_frame("1.5 + 2.5", &virtual_machine, 0).expect("Evaluate 1.5 + 2.5");
    assert_eq!(float_add_result, Value::F64(4.0));

    let float_mul_result = evaluate_expression_in_frame("10.0 * 0.5", &virtual_machine, 0)
        .expect("Evaluate 10.0 * 0.5");
    assert_eq!(float_mul_result, Value::F64(5.0));

    // Mixed numeric arithmetic
    let mixed_long_int_result =
        evaluate_expression_in_frame("10L + 5", &virtual_machine, 0).expect("Evaluate 10L + 5");
    assert_eq!(mixed_long_int_result, Value::I64(15));

    let mixed_float_int_result =
        evaluate_expression_in_frame("1.5 * 2", &virtual_machine, 0).expect("Evaluate 1.5 * 2");
    assert_eq!(mixed_float_int_result, Value::F64(3.0));

    // Mixed comparisons
    let mixed_compare_less =
        evaluate_expression_in_frame("10 < 20L", &virtual_machine, 0).expect("Evaluate 10 < 20L");
    assert_eq!(mixed_compare_less, Value::Bool(true));

    let mixed_compare_greater =
        evaluate_expression_in_frame("15.5 > 10", &virtual_machine, 0).expect("Evaluate 15.5 > 10");
    assert_eq!(mixed_compare_greater, Value::Bool(true));
}

#[test]
fn test_evaluator_logical_operators_and_compound_conditions() {
    let runtime_options = RuntimeOptions::new();
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    let virtual_machine = VirtualMachine::new(runtime_context);

    // Direct logical conjunction (&&)
    let and_true_result = evaluate_expression_in_frame("true && true", &virtual_machine, 0)
        .expect("Evaluate true && true");
    assert_eq!(and_true_result, Value::Bool(true));

    let and_false_result = evaluate_expression_in_frame("true && false", &virtual_machine, 0)
        .expect("Evaluate true && false");
    assert_eq!(and_false_result, Value::Bool(false));

    // Direct logical disjunction (||)
    let or_true_result = evaluate_expression_in_frame("true || false", &virtual_machine, 0)
        .expect("Evaluate true || false");
    assert_eq!(or_true_result, Value::Bool(true));

    let or_false_result = evaluate_expression_in_frame("false || false", &virtual_machine, 0)
        .expect("Evaluate false || false");
    assert_eq!(or_false_result, Value::Bool(false));

    // Compound conditions (comparisons with logical operators)
    let compound_and_result =
        evaluate_expression_in_frame("10 > 5 && 20 < 30", &virtual_machine, 0)
            .expect("Evaluate 10 > 5 && 20 < 30");
    assert_eq!(compound_and_result, Value::Bool(true));

    let compound_or_result = evaluate_expression_in_frame("10 < 5 || 20 < 30", &virtual_machine, 0)
        .expect("Evaluate 10 < 5 || 20 < 30");
    assert_eq!(compound_or_result, Value::Bool(true));

    // Parenthesized expressions and precedence
    let parenthesized_arithmetic_result =
        evaluate_expression_in_frame("(10 + 20) * 2", &virtual_machine, 0)
            .expect("Evaluate (10 + 20) * 2");
    assert_eq!(parenthesized_arithmetic_result, Value::I32(60));

    let standard_precedence_result =
        evaluate_expression_in_frame("10 + 20 * 2", &virtual_machine, 0)
            .expect("Evaluate 10 + 20 * 2");
    assert_eq!(standard_precedence_result, Value::I32(50));

    let parenthesized_logical_result =
        evaluate_expression_in_frame("(10 > 5) && (20 < 30)", &virtual_machine, 0)
            .expect("Evaluate (10 > 5) && (20 < 30)");
    assert_eq!(parenthesized_logical_result, Value::Bool(true));

    let double_parentheses_result =
        evaluate_expression_in_frame("((42))", &virtual_machine, 0).expect("Evaluate ((42))");
    assert_eq!(double_parentheses_result, Value::I32(42));

    // Unary logical NOT operator (!)
    let unary_not_false_result =
        evaluate_expression_in_frame("!false", &virtual_machine, 0).expect("Evaluate !false");
    assert_eq!(unary_not_false_result, Value::Bool(true));

    let unary_not_true_result =
        evaluate_expression_in_frame("!true", &virtual_machine, 0).expect("Evaluate !true");
    assert_eq!(unary_not_true_result, Value::Bool(false));

    let unary_not_expression_result =
        evaluate_expression_in_frame("!(10 < 5)", &virtual_machine, 0).expect("Evaluate !(10 < 5)");
    assert_eq!(unary_not_expression_result, Value::Bool(true));

    // Negative tests: non-boolean operands to logical operators
    let invalid_and_result = evaluate_expression_in_frame("10 && 20", &virtual_machine, 0);
    assert!(invalid_and_result.is_err());
    assert!(
        invalid_and_result
            .unwrap_err()
            .contains("requires boolean operands")
    );

    let invalid_or_result = evaluate_expression_in_frame("false || 5", &virtual_machine, 0);
    assert!(invalid_or_result.is_err());
    assert!(
        invalid_or_result
            .unwrap_err()
            .contains("requires boolean operands")
    );
}

#[test]
fn test_hit_condition_parser() {
    // Direct threshold
    assert!(check_hit_condition(5, "5"));
    assert!(check_hit_condition(10, "5"));
    assert!(!check_hit_condition(4, "5"));

    // Greater than or equal
    assert!(check_hit_condition(10, ">= 10"));
    assert!(check_hit_condition(15, ">= 10"));
    assert!(!check_hit_condition(9, ">= 10"));

    // Less than or equal
    assert!(check_hit_condition(5, "<= 5"));
    assert!(check_hit_condition(3, "<= 5"));
    assert!(!check_hit_condition(6, "<= 5"));

    // Strictly less than
    assert!(check_hit_condition(4, "< 5"));
    assert!(!check_hit_condition(5, "< 5"));

    // Exact hit
    assert!(check_hit_condition(7, "== 7"));
    assert!(!check_hit_condition(8, "== 7"));

    // Modulo hits
    assert!(check_hit_condition(10, "% 5 == 0"));
    assert!(check_hit_condition(15, "% 5 == 0"));
    assert!(!check_hit_condition(12, "% 5 == 0"));
}

#[test]
fn test_evaluator_logical_operators_and_compound_expressions() {
    let runtime_options = RuntimeOptions::new();
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    let virtual_machine = VirtualMachine::new(runtime_context);

    // Logical AND
    let and_result =
        evaluate_expression_in_frame("true && false", &virtual_machine, 0).expect("evaluate AND");
    assert_eq!(and_result, Value::Bool(false));

    let and_true =
        evaluate_expression_in_frame("true && true", &virtual_machine, 0).expect("evaluate AND");
    assert_eq!(and_true, Value::Bool(true));

    // Logical OR
    let or_result =
        evaluate_expression_in_frame("false || true", &virtual_machine, 0).expect("evaluate OR");
    assert_eq!(or_result, Value::Bool(true));

    let or_false =
        evaluate_expression_in_frame("false || false", &virtual_machine, 0).expect("evaluate OR");
    assert_eq!(or_false, Value::Bool(false));

    // Compound comparison with AND / OR
    let compound_result = evaluate_expression_in_frame("10 > 5 && 2 < 4", &virtual_machine, 0)
        .expect("evaluate compound");
    assert_eq!(compound_result, Value::Bool(true));

    let compound_or = evaluate_expression_in_frame("10 < 5 || 20 == 20", &virtual_machine, 0)
        .expect("evaluate compound OR");
    assert_eq!(compound_or, Value::Bool(true));
}

#[test]
fn test_logpoint_interpolation() {
    let runtime_options = RuntimeOptions::new();
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    let virtual_machine = VirtualMachine::new(runtime_context);

    let template_text = "Iteration {10 + 20} reached with status {true}";
    let rendered_text = interpolate_log_template(template_text, &virtual_machine, 0);
    assert_eq!(
        rendered_text,
        "Iteration I32(30) reached with status Bool(true)"
    );
}

#[test]
fn test_controller_stepping_state_transitions() {
    let async_pause_flag = Arc::new(AtomicBool::new(false));
    let mut controller = DapController::new(async_pause_flag);

    assert_eq!(controller.stepping_state, SteppingState::None);

    controller.stepping_state = SteppingState::StepOver {
        start_call_depth: 2,
        start_file_path: "/src/main.slx".to_string(),
        start_line_number: 10,
    };

    match &controller.stepping_state {
        SteppingState::StepOver {
            start_call_depth,
            start_line_number,
            ..
        } => {
            assert_eq!(*start_call_depth, 2);
            assert_eq!(*start_line_number, 10);
        }
        _ => panic!("Expected StepOver state"),
    }
}

#[test]
fn test_exact_breakpoint_resolution_and_locals_inspection() {
    let source_path = PathBuf::from("tests/fixtures/dap_main.slx");
    let source_content = r#"package sample_workspace;

native void println(string msg);


/// Represents a 2D coordinate point with reference-counted heap allocation.
class Point {
    public int32 coordinate_x;
    public int32 coordinate_y;

    public Point(int32 initial_x, int32 initial_y) {
        this.coordinate_x = initial_x;
        this.coordinate_y = initial_y;
    }

    /// Returns the Manhattan distance from origin.
    public int32 distance_from_origin() {
        return this.coordinate_x + this.coordinate_y;
    }

    /// Deterministic destructor invoked upon scope exit.
    ~Point() {
        // Resource cleanup upon destruction
    }
}

/// Static mathematical utilities class.
class MathHelper {
    /// Computes the sum of two integers.
    public static int32 add(int32 operand_first, int32 operand_second) {
        return operand_first + operand_second;
    }
}

/// Unit test recognized by the Run Test CodeLens button.
void test_addition() {
    int32 computed_sum = MathHelper::add(15, 25);
    assert(computed_sum == 40, "Sum calculation mismatch");
}

/// Application entry point recognized by the Run Main CodeLens button.
void main() {
    Point origin_point = new Point(10, 20);
    int32 calculated_distance = origin_point.distance_from_origin();
    println("Calculated distance from origin: 30");

    int32 static_result = MathHelper::add(50, 50);
    println("Static addition result: 100");
}"#
    .to_string();

    let compilation_options = CompilationOptions::new()
        .with_profile(solix_compilation::BuildProfile::Debug)
        .with_package_metadata("sample_workspace", "0.1.0", "")
        .with_source(source_path.display().to_string(), source_content);

    let mut pipeline = CompilationPipeline::standard();
    let mut compilation_context = CompilationContext::new(compilation_options);
    pipeline
        .execute(&mut compilation_context)
        .expect("Compile main.slx");

    let artifacts = compilation_context
        .emission_artifacts
        .take()
        .expect("Emission artifacts");

    // Lossless serialization roundtrip through SLXB binary format
    let serialized_bytes = artifacts.program.to_bytes();
    let deserialized_program =
        BinaryProgram::from_bytes(&serialized_bytes).expect("Deserialize BinaryProgram");

    // Verify metadata survived binary serialization
    assert_eq!(deserialized_program.build_profile, "debug");
    assert!(!deserialized_program.classes.is_empty());

    let point_class = deserialized_program
        .classes
        .iter()
        .find(|candidate_class| {
            candidate_class.symbol == "Point" || candidate_class.symbol.ends_with("::Point")
        })
        .expect("Find Point class");
    assert_eq!(point_class.field_names.len(), 2);
    assert_eq!(point_class.field_names[0].1, "coordinate_x");
    assert_eq!(point_class.field_names[1].1, "coordinate_y");

    let target_instruction_pc = {
        let main_function = deserialized_program
            .functions
            .iter()
            .find(|candidate_func| {
                candidate_func.symbol == "main" || candidate_func.symbol.ends_with("::main")
            })
            .expect("Find main function");
        assert!(!main_function.source_map.is_empty());
        assert!(!main_function.local_variables.is_empty());
        main_function
            .source_map
            .iter()
            .find(|map_entry| map_entry.line == 47)
            .expect("Find line 47 in main function source map")
            .instruction_pc
    };

    // Configure runtime
    let runtime_options = RuntimeOptions::new()
        .with_heap_size(16 * 1024 * 1024)
        .with_native_function("println", builtin_println)
        .with_native_function("print", builtin_print)
        .with_binary(deserialized_program);

    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    let mut virtual_machine = VirtualMachine::new(runtime_context);

    // Prepare main entry frame
    let main_function_id = virtual_machine
        .context
        .entry_point_function_id
        .expect("Entry point function ID");
    let _ = virtual_machine.push_frame(main_function_id, 0, &[]);

    // Configure DAP controller with exact breakpoint on line 47 inside main()
    let async_pause_flag = Arc::new(AtomicBool::new(false));
    let mut controller = DapController::new(async_pause_flag);

    controller.line_breakpoints.push(BreakpointEntry {
        source_path: source_path.display().to_string(),
        requested_line: 47,
        verified_line: 47,
        instruction_pc: target_instruction_pc,
        function_id: Some(main_function_id),
        condition_expression: None,
        hit_condition_expression: None,
        log_message_template: None,
        current_hit_count: 0,
    });

    // Run until breakpoint
    let execution_signal = virtual_machine
        .run_debug(&mut controller)
        .expect("Run debug until breakpoint");

    assert_eq!(execution_signal, DebugSignal::Pause);
    assert_eq!(controller.last_pause_reason, "breakpoint");

    // Verify it paused inside main(), NOT in Point::distance_from_origin
    let active_frame = virtual_machine
        .call_frames
        .last()
        .expect("Active call frame");
    assert_eq!(active_frame.function_id, main_function_id);

    let (stopped_file, stopped_line) = DapController::resolve_source_location(
        &virtual_machine,
        active_frame.function_id,
        active_frame.pc,
    )
    .expect("Resolve source location");
    assert!(stopped_file.ends_with("main.slx"));
    assert_eq!(stopped_line, 47);

    // Inspect locals in frame 0: origin_point and calculated_distance must be visible
    let frame_locals = virtual_machine.inspect_frame_locals(0);
    assert!(!frame_locals.is_empty(), "Frame locals must not be empty");

    let origin_point_entry = frame_locals
        .iter()
        .find(|(var_name, _, _)| var_name == "origin_point")
        .expect("Locals must contain origin_point");
    let calculated_distance_entry = frame_locals
        .iter()
        .find(|(var_name, _, _)| var_name == "calculated_distance")
        .expect("Locals must contain calculated_distance");

    assert_eq!(calculated_distance_entry.2, Value::I32(30));

    // Inspect fields of origin_point: coordinate_x = 10, coordinate_y = 20
    if let Value::Ref(point_heap_address) = origin_point_entry.2 {
        assert!(point_heap_address > 0);
        let object_fields = virtual_machine
            .inspect_object_fields(point_heap_address)
            .expect("Inspect object fields");

        let coord_x_field = object_fields
            .iter()
            .find(|(field_name, _, _)| field_name == "coordinate_x")
            .expect("Find coordinate_x");
        let coord_y_field = object_fields
            .iter()
            .find(|(field_name, _, _)| field_name == "coordinate_y")
            .expect("Find coordinate_y");

        assert_eq!(coord_x_field.2, Value::I32(10));
        assert_eq!(coord_y_field.2, Value::I32(20));
    } else {
        panic!("origin_point is not a Value::Ref");
    }

    // Step over to line 48
    controller.stepping_state = SteppingState::StepOver {
        start_call_depth: virtual_machine.call_frames.len(),
        start_file_path: stopped_file,
        start_line_number: stopped_line,
    };

    let step_signal = virtual_machine
        .run_debug(&mut controller)
        .expect("Step over to line 48");
    assert_eq!(step_signal, DebugSignal::Pause);
    assert_eq!(controller.last_pause_reason, "step");

    let stepped_frame = virtual_machine
        .call_frames
        .last()
        .expect("Stepped call frame");
    let (_, stepped_line) = DapController::resolve_source_location(
        &virtual_machine,
        stepped_frame.function_id,
        stepped_frame.pc,
    )
    .expect("Resolve source location after step");
    assert_eq!(stepped_line, 48);

    // After step over, static_result should now be visible and equal to 100
    let updated_locals = virtual_machine.inspect_frame_locals(0);
    let static_result_entry = updated_locals
        .iter()
        .find(|(var_name, _, _)| var_name == "static_result")
        .expect("Locals must contain static_result after stepping line 47");
    assert_eq!(static_result_entry.2, Value::I32(100));
}

#[test]
fn test_dap_evaluator_precedence_short_circuit_unary_and_chained_member() {
    use solix_dap::evaluator::evaluate_expression_in_frame;

    let sample_source = concat!(
        "class Inner { public int32 coord_x; public Inner(int32 val) { this.coord_x = val; } }\n",
        "class Outer { public Inner inner; public Outer(int32 val) { this.inner = new Inner(val); } }\n",
        "public class Main {\n",
        "    public static int32 main() {\n",
        "        Outer player = new Outer(42);\n",
        "        Outer empty_player = null;\n",
        "        bool is_ready = false;\n",
        "        int32 offset = 7;\n",
        "        return player.inner.coord_x + offset;\n",
        "    }\n",
        "}\n"
    );

    let compilation_options = CompilationOptions::new()
        .with_profile(solix_compilation::BuildProfile::Debug)
        .with_package_metadata("eval_test", "0.1.0", "")
        .with_source("main.slx".to_string(), sample_source.to_string());

    let mut pipeline = CompilationPipeline::standard();
    let mut compilation_context = CompilationContext::new(compilation_options);
    pipeline
        .execute(&mut compilation_context)
        .expect("Compile eval test");

    let program = compilation_context
        .emission_artifacts
        .take()
        .expect("Emission artifacts")
        .program;

    let main_function_id = program
        .functions
        .iter()
        .position(|func| func.symbol == "main" || func.symbol.ends_with("::main"))
        .expect("Find main function") as u32;
    let target_pc = program.functions[main_function_id as usize]
        .source_map
        .iter()
        .find(|entry| entry.line == 9)
        .expect("Find line 9")
        .instruction_pc;

    let runtime_options = RuntimeOptions::new()
        .with_heap_size(16 * 1024 * 1024)
        .with_binary(program);
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let _ = virtual_machine.push_frame(main_function_id, 0, &[]);

    let mut controller = DapController::new(Arc::new(AtomicBool::new(false)));
    controller.line_breakpoints.push(BreakpointEntry {
        source_path: "main.slx".to_string(),
        requested_line: 9,
        verified_line: 9,
        instruction_pc: target_pc,
        function_id: Some(main_function_id),
        condition_expression: None,
        hit_condition_expression: None,
        log_message_template: None,
        current_hit_count: 0,
    });

    let signal = virtual_machine
        .run_debug(&mut controller)
        .expect("Pause on breakpoint");
    assert_eq!(signal, DebugSignal::Pause);

    // 1. Chained `.` field access
    let chained = evaluate_expression_in_frame("player.inner.coord_x", &virtual_machine, 0)
        .expect("evaluate player.inner.coord_x");
    assert_eq!(chained, Value::I32(42));

    // 2. Short-circuit && with null guard
    let short_and = evaluate_expression_in_frame(
        "empty_player != null && empty_player.inner.coord_x > 0",
        &virtual_machine,
        0,
    )
    .expect("short-circuit && with null guard must not dereference null");
    assert_eq!(short_and, Value::Bool(false));

    // 3. Short-circuit || with null guard
    let short_or = evaluate_expression_in_frame(
        "empty_player == null || empty_player.inner.coord_x > 0",
        &virtual_machine,
        0,
    )
    .expect("short-circuit || must return true without evaluating right");
    assert_eq!(short_or, Value::Bool(true));

    // 4. Precedence: `!is_ready == true` => `(!false) == true` => `true`
    let neg_eq = evaluate_expression_in_frame("!is_ready == true", &virtual_machine, 0)
        .expect("evaluate !is_ready == true");
    assert_eq!(neg_eq, Value::Bool(true));

    // 5. Unary `-`
    let neg_offset =
        evaluate_expression_in_frame("-offset", &virtual_machine, 0).expect("evaluate -offset");
    assert_eq!(neg_offset, Value::I32(-7));
}

#[test]
fn test_dap_loads_slxp_package_forces_jit_off_and_stops_at_breakpoint() {
    use solix_common::project::SlxpPackage;
    use solix_dap::server::setup_runtime_for_target;
    use solix_runtime::JitMode;
    use std::sync::Mutex;

    let temp_dir = tempfile::tempdir().expect("create temp dir");
    let staging_dir = temp_dir.path().join("stage");
    std::fs::create_dir_all(&staging_dir).expect("create staging dir");

    let source_path = temp_dir.path().join("main.slx");
    let source_code = concat!(
        "class Main {\n",
        "    public static int32 main() {\n",
        "        int32 total = 10;\n",
        "        total = total + 32;\n",
        "        return total;\n",
        "    }\n",
        "}\n"
    );
    std::fs::write(&source_path, source_code).expect("write source");

    let compilation_options = CompilationOptions::new()
        .with_profile(solix_compilation::BuildProfile::Debug)
        .with_package_metadata("dap_slxp_pkg", "0.1.0", "Main::main")
        .with_source("main.slx".to_string(), source_code.to_string());

    let mut pipeline = CompilationPipeline::standard();
    let mut compilation_context = CompilationContext::new(compilation_options);
    pipeline
        .execute(&mut compilation_context)
        .expect("compile package program");

    let program = compilation_context
        .emission_artifacts
        .take()
        .expect("emission artifacts")
        .program;
    std::fs::write(staging_dir.join("binaries.slxb"), program.to_bytes())
        .expect("write binaries.slxb");

    let manifest_yaml = concat!(
        "configuration:\n",
        "  name: dap_slxp_pkg\n",
        "  version: 0.1.0\n",
        "profiles:\n",
        "  debug:\n",
        "    entrypoint: Main::main\n",
        "  release:\n",
        "    entrypoint: Main::main\n",
    );
    std::fs::write(staging_dir.join("manifest.yaml"), manifest_yaml).expect("write manifest");

    let slxp_path = temp_dir.path().join("dap_slxp_pkg.slxp");
    SlxpPackage::pack_directory(&staging_dir, &slxp_path).expect("pack .slxp archive");

    let outputs = Arc::new(Mutex::new(Vec::new()));
    let (runtime_options, _temp_guard) =
        setup_runtime_for_target(&slxp_path, outputs, false).expect("load .slxp target");

    assert_eq!(
        runtime_options.jit_mode,
        Some(JitMode::Off),
        "DAP sessions must force JitMode::Off for deterministic breakpoints"
    );
    assert!(
        !runtime_options.binaries.is_empty(),
        "Loading .slxp must attach packaged binaries to RuntimeOptions"
    );

    let main_function_id = runtime_options.binaries[0]
        .functions
        .iter()
        .position(|func| func.symbol == "main" || func.symbol.ends_with("::main"))
        .expect("locate Main::main") as u32;
    let target_pc = runtime_options.binaries[0].functions[main_function_id as usize]
        .source_map
        .iter()
        .find(|entry| entry.line == 4)
        .expect("locate source_map entry on line 4")
        .instruction_pc;

    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let entry_id = virtual_machine
        .context
        .entry_point_function_id
        .expect("entry point must resolve from .slxp");
    let _ = virtual_machine.push_frame(entry_id, 0, &[]);

    let mut controller = DapController::new(Arc::new(AtomicBool::new(false)));
    controller.line_breakpoints.push(BreakpointEntry {
        source_path: "main.slx".to_string(),
        requested_line: 4,
        verified_line: 4,
        instruction_pc: target_pc,
        function_id: Some(entry_id),
        condition_expression: None,
        hit_condition_expression: None,
        log_message_template: None,
        current_hit_count: 0,
    });

    let signal = virtual_machine
        .run_debug(&mut controller)
        .expect("run_debug on .slxp");
    assert_eq!(signal, DebugSignal::Pause);
    assert_eq!(controller.last_pause_reason, "breakpoint");
}

#[test]
fn test_dap_stops_at_breakpoint_on_non_debug_profile_when_source_map_present() {
    let source_code = concat!(
        "class Main {\n",
        "    public static int32 main() {\n",
        "        int32 acc = 1;\n",
        "        acc = acc + 99;\n",
        "        return acc;\n",
        "    }\n",
        "}\n"
    );

    let compilation_options = CompilationOptions::new()
        .with_profile(solix_compilation::BuildProfile::Release)
        .with_debug_symbols(true)
        .with_inline_threshold(0)
        .with_bytecode_optimization(false)
        .with_package_metadata("rel_debug_syms", "0.1.0", "Main::main")
        .with_source("main.slx".to_string(), source_code.to_string());

    let mut pipeline = CompilationPipeline::standard();
    let mut compilation_context = CompilationContext::new(compilation_options);
    pipeline
        .execute(&mut compilation_context)
        .expect("compile release program");

    let program = compilation_context
        .emission_artifacts
        .take()
        .expect("emission artifacts")
        .program;
    assert_eq!(program.build_profile, "release");

    let main_function_id = program
        .functions
        .iter()
        .position(|func| func.symbol == "main" || func.symbol.ends_with("::main"))
        .expect("locate Main::main") as u32;
    let target_pc = program.functions[main_function_id as usize]
        .source_map
        .iter()
        .find(|entry| entry.line == 4)
        .expect("source map present")
        .instruction_pc;

    let runtime_options = RuntimeOptions::new()
        .with_jit_mode(solix_runtime::JitMode::Off)
        .with_binary(program);
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    assert!(
        runtime_context
            .function_meta
            .get(main_function_id as usize)
            .is_some_and(|meta| meta.has_debug_symbols),
        "has_debug_symbols must honor non-empty source_map even when is_debug_profile is false"
    );

    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let _ = virtual_machine.push_frame(main_function_id, 0, &[]);

    let mut controller = DapController::new(Arc::new(AtomicBool::new(false)));
    controller.line_breakpoints.push(BreakpointEntry {
        source_path: "main.slx".to_string(),
        requested_line: 4,
        verified_line: 4,
        instruction_pc: target_pc,
        function_id: Some(main_function_id),
        condition_expression: None,
        hit_condition_expression: None,
        log_message_template: None,
        current_hit_count: 0,
    });

    let signal = virtual_machine
        .run_debug(&mut controller)
        .expect("run_debug stops on non-debug profile with source maps");
    assert_eq!(signal, DebugSignal::Pause);
    assert_eq!(controller.last_pause_reason, "breakpoint");
}

#[test]
fn test_dap_rejects_unsupported_and_missing_target_extensions() {
    use solix_dap::server::setup_runtime_for_target;
    use std::sync::Mutex;

    let outputs = Arc::new(Mutex::new(Vec::new()));

    let txt_err =
        setup_runtime_for_target(std::path::Path::new("notes.txt"), outputs.clone(), false)
            .expect_err("unsupported .txt target must fail");
    assert!(
        txt_err.to_string().contains("Unsupported DAP debug target"),
        "unexpected error: {txt_err}"
    );

    let no_ext_err = setup_runtime_for_target(std::path::Path::new("manifest"), outputs, false)
        .expect_err("target without extension must fail");
    assert!(
        no_ext_err
            .to_string()
            .contains("Unsupported DAP debug target"),
        "unexpected error: {no_ext_err}"
    );
}

#[test]
fn test_issue_392_dap_target_without_entrypoint_reports_r0008() {
    use solix_runtime::{RuntimeError, RuntimeErrorCode};

    let helper_only_source = "void helper_only() {}\n";
    let compilation_options = CompilationOptions::new()
        .with_profile(solix_compilation::BuildProfile::Debug)
        .with_package_metadata("lib_no_entry", "0.1.0", "")
        .with_source("lib.slx".to_string(), helper_only_source.to_string());

    let mut pipeline = CompilationPipeline::standard();
    let mut compilation_context = CompilationContext::new(compilation_options);
    pipeline
        .execute(&mut compilation_context)
        .expect("library without main compiles");
    let program = compilation_context
        .emission_artifacts
        .take()
        .expect("emission artifacts")
        .program;

    let runtime_options = RuntimeOptions::new()
        .with_jit_mode(solix_runtime::JitMode::Off)
        .with_binary(program);
    let runtime_context = RuntimeContext::new(runtime_options).expect("RuntimeContext creation");
    assert!(runtime_context.entry_point_function_id.is_none());

    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let run_err = virtual_machine
        .run()
        .expect_err("DAP/VM execution without entrypoint must fail with R0008");
    assert_eq!(run_err.error_code(), RuntimeErrorCode::EntryPointNotFound);
    assert!(matches!(run_err, RuntimeError::EntryPointNotFound { .. }));
}
