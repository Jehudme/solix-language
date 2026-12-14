//! Real VM & RuntimeContext execution tests covering every active `R0000`–`R0027` trap
//! and `InvalidVTableAccess`.

#![forbid(unsafe_code)]

use solix_common::bytecode::{
    BinaryProgram, CompiledClass, CompiledFunction, ConstantPoolValue, Instruction, OpCode,
};
use solix_common::solver::{DependencyRequirement, PackageVersion};
use solix_runtime::{
    NativeCFunctionPtr, RuntimeContext, RuntimeError, RuntimeErrorCode, RuntimeOptions,
    SolixCValue, Value, VirtualMachine,
};
use std::ffi::c_void;
use std::io::Write;
use tempfile::NamedTempFile;

fn build_single_fn_vm(func: CompiledFunction, options: RuntimeOptions) -> VirtualMachine {
    let mut binary = BinaryProgram::new();
    binary.functions.push(func);
    binary.entry_point_id = Some(0);
    let context = RuntimeContext::new(options.with_binary(binary)).expect("valid context");
    VirtualMachine::new(context)
}

#[test]
fn test_trap_r0000_success() {
    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    let exit_code = vm.execute();
    assert_eq!(exit_code, RuntimeErrorCode::Success.as_i32());
    assert_eq!(RuntimeErrorCode::Success.code_str(), "R0000");
}

#[test]
fn test_trap_r0001_out_of_memory() {
    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 1024));
    func.instructions
        .push(Instruction::format_a(OpCode::AllocArray, 0, 1, 0, 8));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new().with_heap_size(128));
    let err = vm.run().expect_err("expected OutOfMemory");
    assert!(matches!(err, RuntimeError::OutOfMemory { .. }));
    assert_eq!(err.error_code().code_str(), "R0001");
}

#[test]
fn test_trap_r0002_stack_overflow() {
    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new().with_max_call_stack_depth(4));
    let err = vm.run().expect_err("expected StackOverflow");
    assert!(matches!(err, RuntimeError::StackOverflow { .. }));
    assert_eq!(err.error_code().code_str(), "R0002");
}

#[test]
fn test_trap_r0003_divide_by_zero() {
    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 10));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::DivI32, 0, 2, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    let err = vm.run().expect_err("expected DivideByZero");
    assert!(matches!(err, RuntimeError::DivideByZero));
    assert_eq!(err.error_code().code_str(), "R0003");
}

#[test]
fn test_trap_r0004_index_out_of_bounds() {
    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 2));
    func.instructions
        .push(Instruction::format_a(OpCode::AllocArray, 0, 1, 0, 4));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 2, 5));
    func.instructions
        .push(Instruction::format_a(OpCode::GetArray, 0, 3, 1, 2));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    let err = vm.run().expect_err("expected IndexOutOfBounds");
    assert!(matches!(err, RuntimeError::IndexOutOfBounds { .. }));
    assert_eq!(err.error_code().code_str(), "R0004");
}

#[test]
fn test_trap_r0005_null_reference_access() {
    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_a(OpCode::LoadNull, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ArrayLength, 0, 1, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    let err = vm.run().expect_err("expected NullReferenceAccess");
    assert!(matches!(err, RuntimeError::NullReferenceAccess));
    assert_eq!(err.error_code().code_str(), "R0005");
}

#[test]
fn test_trap_r0006_invalid_cast() {
    let mut binary = BinaryProgram::new();
    binary
        .classes
        .push(CompiledClass::new("ClassA", 0, None, 16));
    binary
        .classes
        .push(CompiledClass::new("ClassB", 1, None, 16));

    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16));
    func.instructions
        .push(Instruction::format_a(OpCode::CastCheck, 0, 1, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().expect_err("expected InvalidCast");
    assert!(matches!(err, RuntimeError::InvalidCast { .. }));
    assert_eq!(err.error_code().code_str(), "R0006");
}

#[test]
fn test_trap_invalid_vtable_access() {
    let mut binary = BinaryProgram::new();
    binary
        .classes
        .push(CompiledClass::new("ClassA", 0, None, 16));

    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let result = vm.run().expect("object allocation should succeed");
    let Value::Ref(obj_addr) = result else {
        panic!("expected object reference, got {result:?}");
    };
    vm.heap
        .write_u32(obj_addr, 9999)
        .expect("writing corrupt vtable_id should succeed");

    let err = vm
        .inspect_object_fields(obj_addr)
        .expect_err("expected InvalidVTableAccess");
    assert!(matches!(
        err,
        RuntimeError::InvalidVTableAccess { vtable_id: 9999 }
    ));
    assert_eq!(err.error_code().code_str(), "R0006");
}

#[test]
fn test_trap_r0007_function_not_found() {
    let mut binary = BinaryProgram::new();
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::String("Missing::fn".to_string()));

    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_call(OpCode::CallExtern, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().expect_err("expected FunctionNotFound");
    assert!(matches!(err, RuntimeError::FunctionNotFound { .. }));
    assert_eq!(err.error_code().code_str(), "R0007");
}

#[test]
fn test_trap_r0008_entry_point_not_found() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("helper", 0, 0, 1);
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = None;

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().expect_err("expected EntryPointNotFound");
    assert!(matches!(err, RuntimeError::EntryPointNotFound { .. }));
    assert_eq!(err.error_code().code_str(), "R0008");
}

#[test]
fn test_trap_r0010_invalid_opcode() {
    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_a(OpCode::Nop, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    vm.patch_instruction(0, 0, Instruction(0x0000_0000_0000_00FE));
    let err = vm.run().expect_err("expected InvalidOpCode");
    assert!(matches!(err, RuntimeError::InvalidOpCode { .. }));
    assert_eq!(err.error_code().code_str(), "R0010");
}

#[test]
fn test_trap_r0012_invalid_static_offset() {
    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let vm = build_single_fn_vm(func, RuntimeOptions::new());
    let err = vm.get_static(99).expect_err("expected InvalidStaticOffset");
    assert!(matches!(err, RuntimeError::InvalidStaticOffset { .. }));
    assert_eq!(err.error_code().code_str(), "R0012");
}

#[test]
fn test_trap_r0013_binary_load_error() {
    let err = RuntimeOptions::new()
        .with_binary_bytes(b"BAD!")
        .expect_err("expected BinaryLoadError");
    assert!(matches!(err, RuntimeError::BinaryLoadError { .. }));
    assert_eq!(err.error_code().code_str(), "R0013");
}

#[test]
fn test_trap_r0014_user_exception() {
    let mut binary = BinaryProgram::new();
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::String("unhandled boom".to_string()));

    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_c(OpCode::LoadConst, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Throw, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().expect_err("expected UserException");
    assert!(matches!(err, RuntimeError::UserException { .. }));
    assert_eq!(err.error_code().code_str(), "R0014");
}

fn failing_native_callback(
    _vm: &mut VirtualMachine,
    _args: &[Value],
) -> Result<Value, RuntimeError> {
    Err(RuntimeError::NativeFunctionError {
        name: "fail_fn".to_string(),
        reason: "simulated native failure".to_string(),
    })
}

#[test]
fn test_trap_r0015_native_function_error() {
    let mut binary = BinaryProgram::new();
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::String("fail_fn".to_string()));

    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_call(OpCode::CallSymbol, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let options = RuntimeOptions::new()
        .with_binary(binary)
        .with_native_function("fail_fn", failing_native_callback);
    let context = RuntimeContext::new(options).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().expect_err("expected NativeFunctionError");
    assert!(matches!(err, RuntimeError::NativeFunctionError { .. }));
    assert_eq!(err.error_code().code_str(), "R0015");
}

extern "C-unwind" fn dummy_c_abi_callback(
    _ctx: *mut c_void,
    _args: *const SolixCValue,
    _arg_count: u32,
    _out_error: *mut SolixCValue,
) -> SolixCValue {
    SolixCValue {
        tag: 0,
        flags: 0,
        payload: 0,
    }
}

#[test]
fn test_trap_r0016_security_violation_sandboxed() {
    // 1. Loading a native shared library in sandboxed mode is prohibited.
    let err = RuntimeContext::new(
        RuntimeOptions::new()
            .with_sandboxed(true)
            .with_native_library("/tmp/nonexistent_sandbox_test.so"),
    )
    .expect_err("expected SecurityViolation for native_library in sandboxed mode");
    assert!(matches!(err, RuntimeError::SecurityViolation { .. }));
    assert_eq!(err.error_code().code_str(), "R0016");

    // 2. Invoking a C-ABI native callback in sandboxed mode is prohibited.
    let mut binary = BinaryProgram::new();
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::String("c_ext_fn".to_string()));

    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_call(OpCode::CallSymbol, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(binary)
            .with_sandboxed(true),
    )
    .expect("valid sandboxed context");
    let mut vm = VirtualMachine::new(context);
    let c_ptr: NativeCFunctionPtr = dummy_c_abi_callback;
    std::sync::Arc::make_mut(&mut vm.native_registry).register_c("c_ext_fn", c_ptr);

    let err = vm
        .run()
        .expect_err("expected SecurityViolation for C-ABI call in sandboxed mode");
    assert!(matches!(err, RuntimeError::SecurityViolation { .. }));
    assert_eq!(err.error_code().code_str(), "R0016");
}

#[test]
fn test_trap_r0017_type_mismatch() {
    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 1, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    let err = vm.run().expect_err("expected TypeMismatch");
    assert!(matches!(err, RuntimeError::TypeMismatch { .. }));
    assert_eq!(err.error_code().code_str(), "R0017");
}

#[test]
fn test_trap_r0018_assertion_failed() {
    let mut binary = BinaryProgram::new();
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::String("assert".to_string()));
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::String("predicate failed".to_string()));

    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 0, 0));
    func.instructions
        .push(Instruction::format_c(OpCode::LoadConst, 0, 1, 1));
    func.instructions
        .push(Instruction::format_call(OpCode::CallSymbol, 2, 0, 0, 2));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().expect_err("expected AssertionFailed");
    assert!(matches!(err, RuntimeError::AssertionFailed { .. }));
    assert_eq!(err.error_code().code_str(), "R0018");
}

#[test]
fn test_trap_r0019_memory_leak() {
    let mut binary = BinaryProgram::new();
    binary.classes.push(CompiledClass::new("Node", 0, None, 16));

    let mut func = CompiledFunction::new("main", 0, 0, 2);
    func.instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let _ = vm.run().expect("run should succeed");
    let err = vm.verify_clean_memory().expect_err("expected MemoryLeak");
    assert!(matches!(err, RuntimeError::MemoryLeak { .. }));
    assert_eq!(err.error_code().code_str(), "R0019");
}

#[test]
fn test_trap_r0020_invalid_entry_point_signature() {
    let mut func = CompiledFunction::new("main", 0, 3, 4);
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    let err = vm.run().expect_err("expected InvalidEntryPointSignature");
    assert!(matches!(
        err,
        RuntimeError::InvalidEntryPointSignature { .. }
    ));
    assert_eq!(err.error_code().code_str(), "R0020");
}

#[test]
fn test_trap_r0022_shared_library_error() {
    let err = RuntimeContext::new(
        RuntimeOptions::new().with_native_library("/tmp/definitely_missing_solix_native_lib.so"),
    )
    .expect_err("expected SharedLibraryError");
    assert!(matches!(err, RuntimeError::SharedLibraryError { .. }));
    assert_eq!(err.error_code().code_str(), "R0022");
}

#[test]
fn test_trap_r0023_dependency_error() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 1);
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);
    binary
        .export_manifest
        .dependencies
        .push(DependencyRequirement {
            name: "missing.dep.pkg".to_string(),
            version: PackageVersion::new(1, 0, 0),
            profile: None,
            sha256: String::new(),
            visibility: solix_common::DependencyVisibility::Private,
            constraint_kind: solix_common::solver::VersionConstraintKind::Caret,
        });

    let err = RuntimeContext::new(RuntimeOptions::new().with_binary(binary))
        .expect_err("expected DependencyError");
    assert!(matches!(err, RuntimeError::DependencyError { .. }));
    assert_eq!(err.error_code().code_str(), "R0023");
}

#[test]
fn test_trap_r0024_duplicate_symbol_definition() {
    let mut binary_one = BinaryProgram::new();
    binary_one.package_name = "mod_a".to_string();
    let mut func_one = CompiledFunction::new("dup_symbol", 0, 0, 1);
    func_one
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    binary_one.functions.push(func_one);

    let mut binary_two = BinaryProgram::new();
    binary_two.package_name = "mod_b".to_string();
    let mut func_two = CompiledFunction::new("dup_symbol", 0, 0, 1);
    func_two
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    binary_two.functions.push(func_two);

    let err = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(binary_one)
            .with_binary(binary_two),
    )
    .expect_err("expected DuplicateSymbolDefinition");
    assert!(matches!(
        err,
        RuntimeError::DuplicateSymbolDefinition { .. }
    ));
    assert_eq!(err.error_code().code_str(), "R0024");
}

#[test]
fn test_trap_r0025_native_library_checksum_mismatch() {
    let mut temp_lib = NamedTempFile::new().expect("create temp native lib file");
    temp_lib
        .write_all(b"not a real shared library")
        .expect("write temp file");
    let lib_path = temp_lib.path().to_path_buf();
    let lib_name = lib_path
        .file_name()
        .and_then(|name| name.to_str())
        .expect("file name")
        .to_string();

    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 1);
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);
    binary.native_library_checksums.insert(
        lib_name,
        "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
    );

    let err = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(binary)
            .with_native_library(lib_path),
    )
    .expect_err("expected NativeLibraryChecksumMismatch");
    assert!(matches!(
        err,
        RuntimeError::NativeLibraryChecksumMismatch { .. }
    ));
    assert_eq!(err.error_code().code_str(), "R0025");
}

#[test]
fn test_trap_r0026_invalid_operand() {
    let mut func = CompiledFunction::new("main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 1));
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 1, -1));
    func.instructions
        .push(Instruction::format_a(OpCode::Shl, 0, 2, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut vm = build_single_fn_vm(func, RuntimeOptions::new());
    let err = vm.run().expect_err("expected InvalidOperand");
    assert!(matches!(err, RuntimeError::InvalidOperand { .. }));
    assert_eq!(err.error_code().code_str(), "R0026");
}

#[test]
fn test_trap_r0027_array_store_mismatch() {
    let mut binary = BinaryProgram::new();
    binary
        .classes
        .push(CompiledClass::new("Placeholder", 0, None, 16));
    binary
        .classes
        .push(CompiledClass::new("BaseClass", 1, None, 16));
    binary
        .classes
        .push(CompiledClass::new("OtherClass", 2, None, 16));

    let mut func = CompiledFunction::new("main", 0, 0, 6);
    // r0 = 2 (array length)
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 0, 2));
    // r1 = AllocArray(len=r0, type_tag=0x80 (object ref), vtable_id=1)
    func.instructions
        .push(Instruction::format_a(OpCode::AllocArray, 0x80, 1, 0, 1));
    // r2 = AllocObject(vtable_id=2, size=16)
    func.instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 2, 2, 16));
    // r3 = 0 (index)
    func.instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 3, 0));
    // SetArray(dst=array r1, src1=index r3, src2=value r2) -> ArrayStoreMismatch!
    func.instructions
        .push(Instruction::format_a(OpCode::SetArray, 0, 1, 3, 2));
    func.instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(binary)).expect("valid context");
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().expect_err("expected ArrayStoreMismatch");
    assert!(matches!(err, RuntimeError::ArrayStoreMismatch { .. }));
    assert_eq!(err.error_code().code_str(), "R0027");
}

#[test]
fn test_r0028_through_r0032_thread_error_codes() {
    let interrupted = RuntimeError::ThreadInterrupted {
        thread_id: 1,
        reason: "stop requested".to_string(),
    };
    assert_eq!(interrupted.error_code().code_str(), "R0028");

    let aborted = RuntimeError::ThreadAborted {
        thread_id: 1,
        reason: "budget expired".to_string(),
    };
    assert_eq!(aborted.error_code().code_str(), "R0029");

    let state_err = RuntimeError::ThreadStateError {
        reason: "invalid state".to_string(),
    };
    assert_eq!(state_err.error_code().code_str(), "R0030");

    let spawn_err = RuntimeError::ThreadSpawnFailed {
        reason: "os error".to_string(),
    };
    assert_eq!(spawn_err.error_code().code_str(), "R0031");

    let deadlock_err = RuntimeError::ThreadDeadlock {
        reason: "cycle detected".to_string(),
    };
    assert_eq!(deadlock_err.error_code().code_str(), "R0032");
}
