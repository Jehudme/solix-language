//! Unit tests validating HeapTelemetry and VmTelemetry recording.

#![forbid(unsafe_code)]

use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
use solix_runtime::context::RuntimeContext;
use solix_runtime::memory::{BlockTag, VirtualHeap};
use solix_runtime::options::{JitMode, RuntimeOptions};
use solix_runtime::value::Value;
use solix_runtime::vm::VirtualMachine;

#[test]
fn test_heap_telemetry_tracking() {
    let mut heap = VirtualHeap::new(1024, 65536);
    let initial_telemetry = heap.telemetry();
    assert_eq!(initial_telemetry.total_allocations_count, 0);
    assert_eq!(initial_telemetry.total_deallocations_count, 0);
    assert_eq!(initial_telemetry.current_allocated_bytes, 0);
    assert_eq!(initial_telemetry.peak_allocated_bytes, 0);
    assert_eq!(initial_telemetry.active_live_objects, 0);

    let address = heap
        .allocate(128, BlockTag::Object)
        .expect("allocation should succeed");
    let after_alloc_telemetry = heap.telemetry();
    assert_eq!(after_alloc_telemetry.total_allocations_count, 1);
    assert_eq!(after_alloc_telemetry.total_deallocations_count, 0);
    assert!(after_alloc_telemetry.current_allocated_bytes >= 128);
    assert_eq!(
        after_alloc_telemetry.peak_allocated_bytes,
        after_alloc_telemetry.current_allocated_bytes
    );
    assert_eq!(after_alloc_telemetry.active_live_objects, 1);

    heap.deallocate(address).expect("deallocate should succeed");
    let after_dealloc_telemetry = heap.telemetry();
    assert_eq!(after_dealloc_telemetry.total_allocations_count, 1);
    assert_eq!(after_dealloc_telemetry.total_deallocations_count, 1);
    assert_eq!(after_dealloc_telemetry.current_allocated_bytes, 0);
    assert!(after_dealloc_telemetry.peak_allocated_bytes >= 128);
    assert_eq!(after_dealloc_telemetry.active_live_objects, 0);
}

#[test]
fn test_vm_telemetry_instruction_and_stack_tracking() {
    let mut program = BinaryProgram::new();

    // Function helper(x) -> x + 5
    let mut helper_func = CompiledFunction::new("helper", 0, 1, 2);
    helper_func
        .instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, 5));
    helper_func
        .instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    helper_func
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    program.functions.push(helper_func);

    // Function main() -> calls helper(37)
    let mut main_func = CompiledFunction::new("main", 0, 0, 3);
    main_func
        .instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, 37));
    main_func
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 0, 1, 1));
    main_func
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    program.functions.push(main_func);
    program.entry_point_id = Some(1);

    let options = RuntimeOptions::new().with_binary(program);
    let context =
        RuntimeContext::new(options).expect("Runtime context construction should succeed");
    let mut machine = VirtualMachine::new(context);

    let result = machine.run().expect("VM run should succeed");
    assert_eq!(result, Value::I32(42));

    let telemetry = machine.telemetry();
    assert!(
        telemetry.instructions_dispatched >= 6,
        "instructions dispatched was {}",
        telemetry.instructions_dispatched
    );
    assert!(
        telemetry.peak_call_stack_depth >= 2,
        "peak call stack depth was {}",
        telemetry.peak_call_stack_depth
    );
    assert!(
        telemetry.pure_execution_time_ns > 0,
        "pure execution time was {}",
        telemetry.pure_execution_time_ns
    );
}

#[test]
fn test_vm_telemetry_native_call_tracking() {
    let mut program = BinaryProgram::new();

    // Call native builtin "clock"
    let mut main_func = CompiledFunction::new("main", 0, 0, 2);
    let sym_idx = program.constant_pool.add_string("clock").unwrap();
    main_func.instructions.push(Instruction::format_call(
        OpCode::CallSymbol,
        0,
        sym_idx,
        0,
        0,
    ));
    main_func
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    program.functions.push(main_func);
    program.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(program);
    let context =
        RuntimeContext::new(options).expect("Runtime context construction should succeed");
    let mut machine = VirtualMachine::new(context);

    let result = machine.run().expect("VM run should succeed");
    assert!(matches!(result, Value::I64(_)));

    let telemetry = machine.telemetry();
    assert_eq!(telemetry.native_calls_count, 1);
}

#[test]
fn test_vm_telemetry_quickened_instruction_tracking() {
    // Binary 1: Library with exported function "math::double"
    let mut lib_bin = BinaryProgram::new();
    let mut double_func = CompiledFunction::new("math::double", 0, 1, 2);
    double_func
        .instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 0));
    double_func
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    lib_bin.functions.push(double_func);

    // Binary 2: Consumer calling "math::double" via CallExtern
    let mut app_bin = BinaryProgram::new();
    let sym_idx = app_bin
        .constant_pool
        .add_string("math::double")
        .expect("Symbol add should succeed");
    let mut main_func = CompiledFunction::new("main", 0, 0, 3);
    main_func
        .instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, 21));
    main_func.instructions.push(Instruction::format_call(
        OpCode::CallExtern,
        0,
        sym_idx,
        1,
        1,
    ));
    main_func
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    app_bin.functions.push(main_func);
    app_bin.entry_point_id = Some(0);

    let options = RuntimeOptions::new()
        .with_binary(lib_bin)
        .with_binary(app_bin);
    let context =
        RuntimeContext::new(options).expect("Runtime context construction should succeed");
    let mut machine = VirtualMachine::new(context);

    let result = machine.run().expect("VM run should succeed");
    assert_eq!(result, Value::I32(42));

    let telemetry = machine.telemetry();
    assert!(
        telemetry.quickened_instructions_count >= 1,
        "quickened count was {}",
        telemetry.quickened_instructions_count
    );
}

#[test]
fn test_dynamic_string_concatenation_does_not_leak_interned_strings() {
    let mut program = BinaryProgram::new();

    let first_string_index = program
        .constant_pool
        .add_string("Hello, ")
        .expect("Constant pool add string should succeed");
    let second_string_index = program
        .constant_pool
        .add_string("World!")
        .expect("Constant pool add string should succeed");
    let concat_symbol_index = program
        .constant_pool
        .add_string("__builtin_str_concat")
        .expect("Constant pool add string should succeed");

    let mut main_function = CompiledFunction::new("main", 0, 0, 3);
    main_function.instructions.push(Instruction::format_c(
        OpCode::LoadConst,
        0,
        first_string_index,
        0,
    ));
    main_function.instructions.push(Instruction::format_c(
        OpCode::LoadConst,
        0,
        second_string_index,
        1,
    ));
    main_function.instructions.push(Instruction::format_call(
        OpCode::CallSymbol,
        2,
        concat_symbol_index,
        0,
        2,
    ));
    main_function
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 2, 0));
    program.functions.push(main_function);
    program.entry_point_id = Some(0);

    let runtime_options = RuntimeOptions::new().with_binary(program);
    let runtime_context =
        RuntimeContext::new(runtime_options).expect("Runtime context construction should succeed");
    let mut virtual_machine = VirtualMachine::new(runtime_context);

    // Initial interned strings in VM should only reflect the 3 strings from constant pool
    assert_eq!(virtual_machine.interned_string_addrs.len(), 3);

    let execution_result = virtual_machine.run().expect("VM run should succeed");
    assert!(matches!(execution_result, Value::Ref(_)));

    // Dynamic string concatenation must NOT push to interned_string_addrs
    assert_eq!(
        virtual_machine.interned_string_addrs.len(),
        3,
        "Dynamic string concatenation should not leak into interned_string_addrs"
    );
}

#[test]
fn test_vm_telemetry_jit_unsupported_functions_counted_once() {
    let mut program = BinaryProgram::new();
    let str_idx = program
        .constant_pool
        .add_string("polymorphic")
        .expect("Constant pool add string should succeed");

    // Helper 0: function with exception handler (unsupported until Phase 5),
    // while interpreter always takes the `r1 == true` branch and returns I32(21).
    let mut unsupported_helper = CompiledFunction::new("unsupported_helper", 0, 0, 2);
    unsupported_helper
        .exception_handlers
        .push(solix_common::bytecode::ExceptionHandlerEntry {
            try_start_pc: 0,
            try_end_pc: 1,
            catch_type_symbol: None,
            catch_reg: 0,
            handler_pc: 1,
            finally_pc: None,
            try_ref_regs: Vec::new(),
        });
    unsupported_helper
        .instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 1, 1));
    unsupported_helper
        .instructions
        .push(Instruction::format_b(OpCode::JumpIfTrue, 0, 1, 3));
    unsupported_helper
        .instructions
        .push(Instruction::format_c(OpCode::LoadConst, 0, str_idx, 0));
    unsupported_helper
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    unsupported_helper
        .instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 21));
    unsupported_helper
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    program.functions.push(unsupported_helper);

    // Main 1: calls unsupported_helper twice and sums the results -> 42
    let mut main_fn = CompiledFunction::new("main", 0, 0, 2);
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 0, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 1, 0, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    program.functions.push(main_fn);
    program.entry_point_id = Some(1);

    // With JitMode::Off, jit_engine is never initialized and telemetry reports 0.
    let off_options = RuntimeOptions::new()
        .with_binary(program.clone())
        .with_jit_mode(JitMode::Off);
    let off_ctx = RuntimeContext::new(off_options).expect("Runtime context should succeed");
    let mut off_vm = VirtualMachine::new(off_ctx);
    assert_eq!(off_vm.run().expect("Off VM run should succeed"), Value::I32(42));
    let off_telemetry = off_vm.telemetry();
    assert_eq!(off_telemetry.jit_compiled_functions, 0);
    assert_eq!(off_telemetry.jit_unsupported_functions, 0);

    #[cfg(all(
        feature = "jit",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        not(target_family = "wasm")
    ))]
    {
        let eager_options = RuntimeOptions::new()
            .with_binary(program)
            .with_jit_mode(JitMode::Eager);
        let eager_ctx =
            RuntimeContext::new(eager_options).expect("Runtime context should succeed");
        let mut eager_vm = VirtualMachine::new(eager_ctx);
        assert_eq!(
            eager_vm.run().expect("Eager VM run should succeed"),
            Value::I32(42)
        );
        let eager_telemetry = eager_vm.telemetry();
        assert_eq!(
            eager_telemetry.jit_unsupported_functions, 1,
            "unsupported_helper must be counted exactly once despite 2 calls"
        );
        assert!(
            eager_telemetry.jit_compiled_functions >= 1,
            "main should have been compiled"
        );
    }
}
