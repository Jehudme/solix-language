//! Unit tests for RuntimeErrorCode, entry point signature validation, CLI arguments, and native options.

#![forbid(unsafe_code)]

use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
use solix_runtime::{
    RuntimeContext, RuntimeError, RuntimeErrorCode, RuntimeOptions, Value, VirtualMachine,
};

#[test]
fn test_runtime_error_code_mapping_and_as_i32() {
    let cases: Vec<(RuntimeError, RuntimeErrorCode, i32)> = vec![
        (
            RuntimeError::OutOfMemory {
                requested: 10,
                available: 5,
            },
            RuntimeErrorCode::OutOfMemory,
            1,
        ),
        (
            RuntimeError::StackOverflow {
                current_depth: 100,
                max_depth: 50,
            },
            RuntimeErrorCode::StackOverflow,
            2,
        ),
        (
            RuntimeError::DivideByZero,
            RuntimeErrorCode::DivideByZero,
            3,
        ),
        (
            RuntimeError::IndexOutOfBounds {
                index: 5,
                length: 3,
            },
            RuntimeErrorCode::IndexOutOfBounds,
            4,
        ),
        (
            RuntimeError::NullReferenceAccess,
            RuntimeErrorCode::NullReferenceAccess,
            5,
        ),
        (
            RuntimeError::InvalidCast {
                from: "A".into(),
                to: "B".into(),
            },
            RuntimeErrorCode::InvalidCast,
            6,
        ),
        (
            RuntimeError::InvalidVTableAccess { vtable_id: 99 },
            RuntimeErrorCode::InvalidCast,
            6,
        ),
        (
            RuntimeError::FunctionNotFound {
                symbol_or_id: "foo".into(),
            },
            RuntimeErrorCode::FunctionNotFound,
            7,
        ),
        (
            RuntimeError::EntryPointNotFound {
                symbol: "main".into(),
            },
            RuntimeErrorCode::EntryPointNotFound,
            8,
        ),
        (
            RuntimeError::InvalidOpCode {
                pc: 0,
                opcode: 0xFF,
            },
            RuntimeErrorCode::InvalidOpCode,
            10,
        ),
        (
            RuntimeError::InvalidStaticOffset {
                offset: 50,
                total_static: 10,
            },
            RuntimeErrorCode::InvalidStaticOffset,
            12,
        ),
        (
            RuntimeError::UnresolvedStaticSymbol {
                symbol: "Mod::missing".into(),
            },
            RuntimeErrorCode::InvalidStaticOffset,
            12,
        ),
        (
            RuntimeError::BinaryLoadError {
                reason: "corrupted".into(),
            },
            RuntimeErrorCode::BinaryLoadError,
            13,
        ),
        (
            RuntimeError::UserException {
                message: "fail".into(),
            },
            RuntimeErrorCode::UserException,
            14,
        ),
        (
            RuntimeError::NativeFunctionError {
                name: "f".into(),
                reason: "err".into(),
            },
            RuntimeErrorCode::NativeFunctionError,
            15,
        ),
        (
            RuntimeError::SecurityViolation {
                action: "dlopen".into(),
            },
            RuntimeErrorCode::SecurityViolation,
            16,
        ),
        (
            RuntimeError::TypeMismatch {
                expected: "int".into(),
                found: "ref".into(),
            },
            RuntimeErrorCode::TypeMismatch,
            17,
        ),
        (
            RuntimeError::AssertionFailed {
                message: "false".into(),
            },
            RuntimeErrorCode::AssertionFailed,
            18,
        ),
        (
            RuntimeError::MemoryLeak {
                unallocated_count: 1,
                report: String::new(),
            },
            RuntimeErrorCode::MemoryLeak,
            19,
        ),
        (
            RuntimeError::InvalidEntryPointSignature {
                symbol: "main".into(),
                param_count: 3,
                reason: "invalid parameter count".into(),
            },
            RuntimeErrorCode::InvalidEntryPointSignature,
            20,
        ),
        (
            RuntimeError::SharedLibraryError {
                path: "libfoo.so".into(),
                reason: "not found".into(),
            },
            RuntimeErrorCode::SharedLibraryError,
            22,
        ),
        (
            RuntimeError::DependencyError {
                reason: "missing dep".into(),
            },
            RuntimeErrorCode::DependencyError,
            23,
        ),
        (
            RuntimeError::DuplicateSymbolDefinition {
                kind: "function".into(),
                symbol: "test".into(),
                first_module: "a".into(),
                second_module: "b".into(),
            },
            RuntimeErrorCode::DuplicateSymbolDefinition,
            24,
        ),
        (
            RuntimeError::NativeLibraryChecksumMismatch {
                path: "libfoo.so".into(),
                expected: "aaaa".into(),
                actual: "bbbb".into(),
            },
            RuntimeErrorCode::NativeLibraryChecksumMismatch,
            25,
        ),
        (
            RuntimeError::InvalidOperand {
                operation: "AllocArray",
                reason: "negative length".into(),
            },
            RuntimeErrorCode::InvalidOperand,
            26,
        ),
        (
            RuntimeError::ArrayStoreMismatch {
                assigned_class: 2,
                array_element_class: 1,
            },
            RuntimeErrorCode::ArrayStoreMismatch,
            27,
        ),
    ];

    assert_eq!(RuntimeErrorCode::Success.as_i32(), 0);
    assert_eq!(RuntimeErrorCode::Success.code_str(), "R0000");

    for (err, expected_code, expected_num) in cases {
        assert_eq!(err.error_code(), expected_code);
        assert_eq!(err.error_code().as_i32(), expected_num);
        assert_eq!(err.error_code().code_str(), format!("R{expected_num:04}"));
    }
}

#[test]
fn test_abrupt_termination_captures_error_code() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 4);

    // PC 0: r[0] = 10
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 10));
    // PC 1: r[1] = 0
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, 0));
    // PC 2: r[2] = r[0] / r[1] -> triggers DivideByZero!
    func.instructions
        .push(Instruction::format_a(OpCode::DivI32, 0, 2, 0, 1));
    // PC 3: Return
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(binary);
    let context = RuntimeContext::new(options).unwrap();
    let mut vm = VirtualMachine::new(context);

    let exit_status = vm.execute();
    assert_eq!(exit_status, RuntimeErrorCode::DivideByZero.as_i32());
    assert_eq!(vm.exit_code, Some(3));
    assert!(vm.halted);
}

#[test]
fn test_entry_point_void_returns_zero_automatically() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 2);

    // void main() ends with Return (producing Value::Null)
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(binary);
    let context = RuntimeContext::new(options).unwrap();
    let mut vm = VirtualMachine::new(context);

    let result = vm.run().expect("Execution succeeded");
    assert_eq!(result, Value::I32(0));
    assert_eq!(vm.execute(), 0);
    assert_eq!(vm.exit_code, Some(0));
}

#[test]
fn test_entry_point_rejects_invalid_signature_more_than_one_param() {
    let mut binary = BinaryProgram::new();
    // main with 2 parameters -> invalid!
    let mut func = CompiledFunction::new("main", 0, 2, 4);
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(binary);
    let context = RuntimeContext::new(options).unwrap();
    let mut vm = VirtualMachine::new(context);

    let res = vm.run();
    assert!(matches!(
        res,
        Err(RuntimeError::InvalidEntryPointSignature { param_count: 2, .. })
    ));
    assert_eq!(
        vm.exit_code,
        Some(RuntimeErrorCode::InvalidEntryPointSignature.as_i32())
    );
    assert_eq!(
        vm.execute(),
        RuntimeErrorCode::InvalidEntryPointSignature.as_i32()
    );
}

#[test]
fn test_entry_point_receives_cli_arguments_array() {
    let mut binary = BinaryProgram::new();
    // main(char[][] args) -> param_count = 1
    // r[0] holds args array reference
    // r[1] = ArrayLength(r[0])
    // ReturnValue(r[1])
    let mut func = CompiledFunction::new("main", 0, 1, 4);
    func.instructions
        .push(Instruction::format_a(OpCode::ArrayLength, 0, 1, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(binary).with_args(vec![
        "foo".to_string(),
        "bar".to_string(),
        "baz".to_string(),
    ]);
    let context = RuntimeContext::new(options).unwrap();
    let mut vm = VirtualMachine::new(context);

    let result = vm.run().expect("Execution succeeded");
    assert_eq!(result, Value::I32(3));
    assert_eq!(vm.execute(), 3);
}

#[test]
fn test_runtime_options_native_function_registration_and_stdout() {
    let mut binary = BinaryProgram::new();
    let const_idx = binary.constant_pool.add_string("custom_ping").unwrap();

    let mut func = CompiledFunction::new("main", 0, 0, 4);

    // Call native "custom_ping"
    func.instructions.push(Instruction::format_call(
        OpCode::CallSymbol,
        1,
        const_idx,
        0,
        0,
    ));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    extern "C-unwind" fn custom_callback(
        _vm_ctx: *mut std::ffi::c_void,
        _args: *const solix_runtime::SolixCValue,
        _argc: u32,
        _out_err: *mut solix_runtime::SolixCValue,
    ) -> solix_runtime::SolixCValue {
        solix_runtime::SolixCValue::i32_val(777)
    }

    let options = RuntimeOptions::new()
        .with_binary(binary)
        .with_native_function("custom_ping", custom_callback);

    let context = RuntimeContext::new(options).unwrap();
    let mut vm = VirtualMachine::new(context);

    let result = vm.run().expect("Execution succeeded");
    assert_eq!(result, Value::I32(777));
}

#[test]
fn test_issue_392_missing_entrypoint_fails_with_entry_point_not_found_r0008() {
    use solix_runtime::exceptions::RuntimeErrorCode;

    let mut binary = BinaryProgram::new();
    let mut helper = CompiledFunction::new("helper", 0, 0, 1);
    helper
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    binary.functions.push(helper);
    // Explicitly no entry_point_id, no entry_point_symbol, and no Main::main / main

    let options = RuntimeOptions::new().with_binary(binary);
    let context = RuntimeContext::new(options).expect("RuntimeContext loads binary cleanly");
    assert!(
        context.entry_point_function_id.is_none(),
        "Binary without main or configured entrypoint must not infer arbitrary function as entrypoint"
    );

    let mut vm = VirtualMachine::new(context);
    let err = vm
        .run()
        .expect_err("Running binary with no entrypoint must fail with EntryPointNotFound");
    assert_eq!(err.error_code(), RuntimeErrorCode::EntryPointNotFound);
    assert_eq!(err.error_code().code_str(), "R0008");
    assert!(
        matches!(err, RuntimeError::EntryPointNotFound { ref symbol } if symbol == "Main::main"),
        "Expected EntryPointNotFound for Main::main, got: {err:?}"
    );
}

#[test]
fn test_issue_459_unresolved_get_static_global_reports_symbol_name() {
    use solix_runtime::exceptions::RuntimeErrorCode;

    let mut binary = BinaryProgram::new();
    let idx = u32::from(
        binary
            .constant_pool
            .add_string("missing::global::var")
            .expect("add string"),
    );
    let mut main_fn = CompiledFunction::new("Main::main", 0, 0, 2);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::GetStaticGlobal, 0, 0, idx));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    binary.functions.push(main_fn);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(binary);
    let context = RuntimeContext::new(options).expect("RuntimeContext loads binary");
    let mut vm = VirtualMachine::new(context);

    let err = vm
        .run()
        .expect_err("Unresolved GetStaticGlobal must fail cleanly");
    assert_eq!(err.error_code(), RuntimeErrorCode::InvalidStaticOffset);
    assert_eq!(err.error_code().code_str(), "R0012");
    let message = err.to_string();
    assert!(
        message.contains("missing::global::var"),
        "Expected unresolved symbol name in error message, got: {message}"
    );
    assert!(
        !message.contains("invalid static slot offset"),
        "Must not report constant-pool index as static slot offset: {message}"
    );
}

#[test]
fn test_issue_465_invalid_cast_displays_real_type_names_and_debug_location() {
    use solix_common::bytecode::SourceMapEntry;
    use solix_common::span::Span;
    use solix_runtime::exceptions::RuntimeErrorCode;

    let mut binary = BinaryProgram::new();
    binary.source_files.push("src/main.slx".to_string());
    let mut main_fn = CompiledFunction::new("Main::main", 0, 0, 2);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 0, 1));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::CastCheck, 3, 1, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));
    main_fn.source_map.push(SourceMapEntry {
        instruction_pc: 1,
        span: Span {
            id: 0,
            start: 0,
            end: 5,
        },
        line: 42,
        column: 17,
    });
    binary.functions.push(main_fn);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new().with_binary(binary);
    let context = RuntimeContext::new(options).expect("RuntimeContext loads binary");
    let mut vm = VirtualMachine::new(context);

    let err = vm.run().expect_err("Invalid CastCheck must trap");
    assert_eq!(err.error_code(), RuntimeErrorCode::InvalidCast);
    let formatted = vm.format_runtime_error(&err);
    assert!(
        formatted.contains("int32"),
        "Expected Solix type name 'int32' instead of 'type tag #3', got: {formatted}"
    );
    assert!(
        !formatted.contains("type tag #"),
        "Must not leak 'type tag #' in formatted error: {formatted}"
    );
    assert!(
        formatted.contains("Main::main") && formatted.contains("src/main.slx:42:17"),
        "Expected function name and file:line:column in formatted error, got: {formatted}"
    );
}
