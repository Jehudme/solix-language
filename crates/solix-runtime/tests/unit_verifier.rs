//! Comprehensive unit tests for the Ahead-of-Time (AOT) Bytecode Verifier.

#![forbid(unsafe_code)]

use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
use solix_runtime::{RuntimeContext, RuntimeError, RuntimeOptions};

#[test]
fn test_verifier_valid_program_passes() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 4);

    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 42));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);
    assert!(context_result.is_ok());
}

#[test]
fn test_verifier_rejects_destination_register_out_of_bounds() {
    let mut binary = BinaryProgram::new();
    // Function only allocates 2 registers: r[0], r[1]
    let mut func = CompiledFunction::new("main", 0, 0, 2);

    // PC 0: tries to write to r[5] (exceeds num_registers = 2)
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 5, 42));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);

    match context_result {
        Err(RuntimeError::BinaryLoadError { reason }) => {
            assert!(reason.contains("register index 5 exceeds allocated register count 2"));
        }
        other => panic!("Expected BinaryLoadError for out-of-bounds register, got: {other:?}"),
    }
}

#[test]
fn test_verifier_rejects_source_register_out_of_bounds() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 3);

    // PC 0: r[0] = r[1] + r[9] (r[9] exceeds num_registers = 3)
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 1, 9));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);

    match context_result {
        Err(RuntimeError::BinaryLoadError { reason }) => {
            assert!(reason.contains("register index 9 exceeds allocated register count 3"));
        }
        other => panic!("Expected BinaryLoadError, got: {other:?}"),
    }
}

#[test]
fn test_verifier_rejects_backward_jump_before_instruction_zero() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 2);

    // PC 0: Jump backwards by -5 instructions (target = -5 < 0)
    func.instructions
        .push(Instruction::format_c(OpCode::Jump, 0, 0, -5));

    binary.functions.push(func);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);

    match context_result {
        Err(RuntimeError::BinaryLoadError { reason }) => {
            assert!(reason.contains("branch target -5 is out of bounds"));
        }
        other => panic!("Expected BinaryLoadError for negative branch target, got: {other:?}"),
    }
}

#[test]
fn test_verifier_rejects_forward_jump_past_end_of_function() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 2);

    // Function only has 2 instructions.
    // PC 0: Jump forward by +10 (target = 10 > 2)
    func.instructions
        .push(Instruction::format_c(OpCode::Jump, 0, 0, 10));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);

    match context_result {
        Err(RuntimeError::BinaryLoadError { reason }) => {
            assert!(reason.contains("branch target 10 is out of bounds"));
        }
        other => panic!("Expected BinaryLoadError for forward jump past end, got: {other:?}"),
    }
}

#[test]
fn test_verifier_rejects_superinstruction_jump_out_of_bounds() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 2);

    // PC 0: JumpIfLtI32 r[0], r[1], offset=+50 (target 50 > 2)
    func.instructions
        .push(Instruction::format_a(OpCode::JumpIfLtI32, 0, 0, 1, 50));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);

    match context_result {
        Err(RuntimeError::BinaryLoadError { reason }) => {
            assert!(reason.contains("branch target 50 is out of bounds"));
        }
        other => panic!("Expected BinaryLoadError, got: {other:?}"),
    }
}

#[test]
fn test_verifier_rejects_call_argument_window_overflow() {
    let mut binary = BinaryProgram::new();
    // Function has 4 registers (0..=3)
    let mut func = CompiledFunction::new("main", 0, 0, 4);

    // CallDirect: dst=0, target_id=0, arg_base=2, arg_count=4 -> window [2..6] exceeds 4!
    func.instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 0, 2, 4));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);

    match context_result {
        Err(RuntimeError::BinaryLoadError { reason }) => {
            assert!(
                reason.contains("call argument window [2..6] exceeds allocated register count 4")
            );
        }
        other => panic!("Expected BinaryLoadError for call argument window, got: {other:?}"),
    }
}

#[test]
fn test_verifier_rejects_static_slot_out_of_bounds() {
    let mut binary = BinaryProgram::new();
    binary.static_space_size = 2; // only slots 0 and 1
    let mut func = CompiledFunction::new("main", 0, 0, 2);

    // GetStaticDirect accessing slot 10 (exceeds total static space 2)
    func.instructions
        .push(Instruction::format_b(OpCode::GetStaticDirect, 0, 0, 10));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);

    let options = RuntimeOptions::new().with_binary(binary);
    let context_result = RuntimeContext::new(options);

    match context_result {
        Err(RuntimeError::BinaryLoadError { reason }) => {
            assert!(reason.contains("static slot 10 exceeds total static space 2"));
        }
        other => panic!("Expected BinaryLoadError for static slot out of bounds, got: {other:?}"),
    }
}

#[test]
fn test_verifier_rejects_get_static_out_of_bounds() {
    let mut binary_program = BinaryProgram::new();
    binary_program.static_space_size = 1;
    let mut compiled_function = CompiledFunction::new("main", 0, 0, 2);

    // GetStatic with imm32 = 5 exceeding total static space 1
    compiled_function
        .instructions
        .push(Instruction::format_b(OpCode::GetStatic, 0, 0, 5));
    compiled_function
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary_program.functions.push(compiled_function);

    let runtime_options = RuntimeOptions::new().with_binary(binary_program);
    let context_result = RuntimeContext::new(runtime_options);

    match context_result {
        Err(RuntimeError::BinaryLoadError {
            reason: error_reason,
        }) => {
            assert!(error_reason.contains("static slot 5 exceeds total static space 1"));
        }
        other_result => panic!("Expected BinaryLoadError for GetStatic, got: {other_result:?}"),
    }
}

#[test]
fn test_verifier_rejects_alloc_object_extern_pool_out_of_bounds() {
    let mut binary_program = BinaryProgram::new();
    // Constant pool has 0 elements
    let mut compiled_function = CompiledFunction::new("main", 0, 0, 2);

    // AllocObjectExtern with pool index 99 exceeding pool length 0
    compiled_function
        .instructions
        .push(Instruction::format_b(OpCode::AllocObjectExtern, 0, 0, 99));
    compiled_function
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary_program.functions.push(compiled_function);

    let runtime_options = RuntimeOptions::new().with_binary(binary_program);
    let context_result = RuntimeContext::new(runtime_options);

    match context_result {
        Err(RuntimeError::BinaryLoadError {
            reason: error_reason,
        }) => {
            assert!(
                error_reason
                    .contains("AllocObjectExtern constant pool index 99 exceeds pool length 0")
            );
        }
        other_result => {
            panic!("Expected BinaryLoadError for AllocObjectExtern, got: {other_result:?}")
        }
    }
}

#[test]
fn test_verifier_rejects_get_static_global_pool_out_of_bounds() {
    let mut binary_program = BinaryProgram::new();
    let mut compiled_function = CompiledFunction::new("main", 0, 0, 2);

    // GetStaticGlobal with pool index 50 exceeding pool length 0
    compiled_function
        .instructions
        .push(Instruction::format_b(OpCode::GetStaticGlobal, 0, 0, 50));
    compiled_function
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary_program.functions.push(compiled_function);

    let runtime_options = RuntimeOptions::new().with_binary(binary_program);
    let context_result = RuntimeContext::new(runtime_options);

    match context_result {
        Err(RuntimeError::BinaryLoadError {
            reason: error_reason,
        }) => {
            assert!(
                error_reason.contains("global static constant pool index 50 exceeds pool length 0")
            );
        }
        other_result => {
            panic!("Expected BinaryLoadError for GetStaticGlobal, got: {other_result:?}")
        }
    }
}

#[test]
fn test_verifier_accepts_valid_pack_closure() {
    let mut binary_program = BinaryProgram::new();
    let mut main_function = CompiledFunction::new("main", 0, 0, 4);
    let lambda_function = CompiledFunction::new("lambda_target", 1, 0, 2);

    // PackClosure: closure_dst=0, target_function=1 (valid < 2 functions), capture_base=1, count=1
    main_function
        .instructions
        .push(Instruction::format_call(OpCode::PackClosure, 0, 1, 1, 1));
    main_function
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary_program.functions.push(main_function);
    binary_program.functions.push(lambda_function);
    binary_program.entry_point_id = Some(0);

    let runtime_options = RuntimeOptions::new().with_binary(binary_program);
    let context_result = RuntimeContext::new(runtime_options);
    assert!(
        context_result.is_ok(),
        "Expected valid PackClosure to pass AOT verifier"
    );
}

#[test]
fn test_verifier_rejects_pack_closure_target_function_out_of_bounds() {
    let mut binary_program = BinaryProgram::new();
    let mut main_function = CompiledFunction::new("main", 0, 0, 4);

    // PackClosure: closure_dst=0, target_function=99 (exceeds total function count 1)
    main_function
        .instructions
        .push(Instruction::format_call(OpCode::PackClosure, 0, 99, 1, 1));
    main_function
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary_program.functions.push(main_function);

    let runtime_options = RuntimeOptions::new().with_binary(binary_program);
    let context_result = RuntimeContext::new(runtime_options);

    match context_result {
        Err(RuntimeError::BinaryLoadError {
            reason: error_reason,
        }) => {
            assert!(
                error_reason
                    .contains("closure target function ID 99 exceeds total function count 1"),
                "Unexpected error message: {error_reason}"
            );
        }
        other_result => {
            panic!("Expected BinaryLoadError for out-of-bounds PackClosure, got: {other_result:?}");
        }
    }
}

#[test]
fn test_issue_466_verifier_rejects_load_f64_pool_out_of_bounds() {
    let mut binary_program = BinaryProgram::new();
    let mut main_function = CompiledFunction::new("main", 0, 0, 2);
    main_function
        .instructions
        .push(Instruction::format_b(OpCode::LoadF64, 0, 0, 5));
    main_function
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    binary_program.functions.push(main_function);

    let runtime_options = RuntimeOptions::new().with_binary(binary_program);
    let context_result = RuntimeContext::new(runtime_options);
    assert!(
        matches!(context_result, Err(RuntimeError::BinaryLoadError { .. })),
        "Expected BinaryLoadError for out-of-bounds LoadF64 pool index, got: {context_result:?}"
    );
}

#[test]
fn test_issue_444_verifier_rejects_load_f64_forloop_flags_window_overflow_and_call_virtual_direct()
{
    // 1. LoadF64 out-of-bounds constant pool index
    {
        let mut binary = BinaryProgram::new();
        let mut func = CompiledFunction::new("main", 0, 0, 2);
        func.instructions
            .push(Instruction::format_b(OpCode::LoadF64, 0, 0, 5));
        func.instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        binary.functions.push(func);
        let err = RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).unwrap_err();
        assert!(
            matches!(err, RuntimeError::BinaryLoadError { .. }),
            "Expected LoadF64 pool OOB rejection, got {err:?}"
        );
    }

    // 2. ForLoopI32 internal 0x10 / reserved low flags rejected (while 0x20 FLAG_ARRAY_FILL_LOOP is valid)
    for bad_flag in [0x10u8, 0x01u8, 0x1Fu8] {
        let mut binary = BinaryProgram::new();
        let mut func = CompiledFunction::new("main", 0, 0, 4);
        func.instructions
            .push(Instruction::format_a(OpCode::ForLoopI32, bad_flag, 0, 1, 0));
        func.instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        binary.functions.push(func);
        let err = RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).unwrap_err();
        assert!(
            matches!(err, RuntimeError::BinaryLoadError { .. }),
            "Expected ForLoopI32 flag 0x{bad_flag:02X} rejection, got {err:?}"
        );
    }
    for valid_flag in [0x20u8, 0x60u8, 0xA0u8] {
        let mut binary = BinaryProgram::new();
        let mut func = CompiledFunction::new("main", 0, 0, 4);
        func.instructions.push(Instruction::format_a(
            OpCode::ForLoopI32,
            valid_flag,
            0,
            1,
            0,
        ));
        func.instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        binary.functions.push(func);
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).unwrap_or_else(|err| {
            panic!("Expected ForLoopI32 flag 0x{valid_flag:02X} to be accepted, got {err:?}")
        });
    }

    // 3. CallDirect register-window u16::MAX overflow rejected
    {
        let mut binary = BinaryProgram::new();
        let mut func = CompiledFunction::new("main", 0, 0, 4);
        func.instructions.push(Instruction::format_call(
            OpCode::CallDirect,
            0,
            0,
            u16::MAX,
            2,
        ));
        func.instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        binary.functions.push(func);
        let err = RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).unwrap_err();
        assert!(
            matches!(err, RuntimeError::BinaryLoadError { .. }),
            "Expected u16::MAX register-window overflow rejection, got {err:?}"
        );
    }

    // 4. CallVirtualDirect out-of-bounds target function ID rejected
    {
        let mut binary = BinaryProgram::new();
        let mut func = CompiledFunction::new("main", 0, 0, 4);
        func.instructions.push(Instruction::format_call(
            OpCode::CallVirtualDirect,
            0,
            42,
            0,
            1,
        ));
        func.instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        binary.functions.push(func);
        let err = RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).unwrap_err();
        assert!(
            matches!(err, RuntimeError::BinaryLoadError { .. }),
            "Expected CallVirtualDirect OOB target rejection, got {err:?}"
        );
    }

    // 5. param_count > num_registers and reference_registers OOB rejected
    {
        let mut binary = BinaryProgram::new();
        let mut func = CompiledFunction::new("main", 0, 4, 2);
        func.instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        binary.functions.push(func);
        let err = RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).unwrap_err();
        assert!(matches!(err, RuntimeError::BinaryLoadError { .. }));
    }
    {
        let mut binary = BinaryProgram::new();
        let mut func = CompiledFunction::new("main", 0, 0, 2);
        func.reference_registers.push(9);
        func.instructions
            .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
        binary.functions.push(func);
        let err = RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).unwrap_err();
        assert!(matches!(err, RuntimeError::BinaryLoadError { .. }));
    }
}

#[test]
fn test_issue_444_nan_boxing_heap_vtable_and_sandboxed_r0016() {
    use solix_common::bytecode::CompiledClass;
    use solix_runtime::memory::{BlockTag, VirtualHeap};
    use solix_runtime::objects::vtable::resolve_interface_method;
    use solix_runtime::value::Value;
    use solix_runtime::vm::VirtualMachine;

    // 1. Value::F64(0.0) round-trip & I64 cannot forge Ref & I32(-1) != I64(u32::MAX)
    let raw_zero = Value::F64(0.0).to_raw_u64();
    assert_ne!(raw_zero, 0);
    assert_eq!(Value::from_raw_u64(raw_zero), Value::F64(0.0));

    let forged_i64 = Value::I64((Value::TAG_REF | 0x1234) as i64).to_raw_u64();
    assert!(!matches!(Value::from_raw_u64(forged_i64), Value::Ref(_)));

    let big_i64 = Value::I64(1_000_000_000_000).to_raw_u64();
    assert_eq!(Value::from_raw_u64(big_i64), Value::I64(1_000_000_000_000));

    assert!(!Value::I32(-1).is_equal_to(&Value::I64(i64::from(u32::MAX))));

    // 2. VirtualHeap::allocate(usize::MAX) returns OutOfMemory cleanly
    let mut heap = VirtualHeap::new(0, 1024);
    assert!(matches!(
        heap.allocate(usize::MAX, BlockTag::Raw),
        Err(RuntimeError::OutOfMemory { .. })
    ));

    // 3. resolve_interface_method returns None when iface_id != 0 is absent
    let mut cls = CompiledClass::new("Foo", 1, None, 8);
    cls.vtable.push(99);
    assert_eq!(resolve_interface_method(&cls, 5, 0), None);
    assert_eq!(resolve_interface_method(&cls, 0, 0), Some(99));

    // 4. RuntimeOptions::sandboxed rejects restricted host native calls with R0016
    let mut binary = BinaryProgram::new();
    binary
        .constant_pool
        .values
        .push(solix_common::ConstantPoolValue::String(
            "std::fs::read_file".to_string(),
        ));
    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_call(OpCode::CallSymbol, 0, 0, 1, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    extern "C-unwind" fn restricted_noop(
        _vm_ctx: *mut std::ffi::c_void,
        _args: *const solix_runtime::SolixCValue,
        _argc: u32,
        _out_err: *mut solix_runtime::SolixCValue,
    ) -> solix_runtime::SolixCValue {
        solix_runtime::SolixCValue::null()
    }

    let opts = RuntimeOptions::new()
        .with_binary(binary)
        .with_native_function("std::fs::read_file", restricted_noop)
        .with_sandboxed(true);
    let ctx = RuntimeContext::new(opts).expect("RuntimeContext creation should succeed");
    let mut vm = VirtualMachine::new(ctx);
    let run_err = vm.run().unwrap_err();
    assert!(
        matches!(run_err, RuntimeError::SecurityViolation { .. }),
        "Expected SecurityViolation (R0016), got {run_err:?}"
    );
    assert_eq!(run_err.error_code().code_str(), "R0016");
}
