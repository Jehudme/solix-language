//! Verifies that external/native symbol strings and unused dependency constant-pool
//! strings are NOT eagerly interned onto the guest virtual heap, while `LoadConst`
//! string literals ARE interned and execute normally.

use solix_common::bytecode::{
    BinaryProgram, CompiledFunction, ConstantPoolValue, Instruction, OpCode,
};
use solix_runtime::native::ffi::SolixCValue;
use solix_runtime::{JitMode, RuntimeContext, RuntimeOptions, Value, VirtualMachine};
use std::ffi::c_void;

unsafe extern "C-unwind" fn host_return_42(
    _ctx: *mut c_void,
    _args: *const SolixCValue,
    _argc: u32,
    _out_err: *mut SolixCValue,
) -> SolixCValue {
    SolixCValue::i32_val(42)
}

#[test]
fn extern_symbol_strings_do_not_consume_guest_heap() {
    let mut binary = BinaryProgram::new();
    // Const 0: extern symbol name (only referenced by CallExtern)
    binary.constant_pool.values.push(ConstantPoolValue::String(
        "Host::very_long_external_function_symbol_name_that_should_never_enter_heap".to_string(),
    ));
    // Const 1: unused library string literal
    binary.constant_pool.values.push(ConstantPoolValue::String(
        "unused_dependency_symbol_padding_".repeat(64),
    ));

    let mut func = CompiledFunction::new("Main::main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_call(OpCode::CallExtern, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let mut context = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(binary)
            .with_jit_mode(JitMode::Off),
    )
    .expect("create context");
    context.native_registry.register_c(
        "Host::very_long_external_function_symbol_name_that_should_never_enter_heap",
        host_return_42,
    );

    let mut vm = VirtualMachine::new(context);
    assert!(
        vm.interned_string_addrs.is_empty(),
        "extern-only and unused const-pool strings must not be interned"
    );
    assert_eq!(
        vm.heap.telemetry().current_allocated_bytes,
        0,
        "guest heap must stay at 0 B when only extern symbols exist"
    );

    let result = vm.run().expect("run vm");
    assert_eq!(result, Value::I32(42));
}

#[test]
fn load_const_string_literal_is_still_interned_and_readable() {
    let mut binary = BinaryProgram::new();
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::String("hello world".to_string()));
    binary.constant_pool.values.push(ConstantPoolValue::String(
        "Host::unused_extern_symbol_1234567890".to_string(),
    ));

    let mut func = CompiledFunction::new("Main::main", 0, 0, 4);
    func.instructions
        .push(Instruction::format_b(OpCode::LoadConst, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let context = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(binary)
            .with_jit_mode(JitMode::Off),
    )
    .expect("create context");

    let mut vm = VirtualMachine::new(context);
    assert_eq!(
        vm.interned_string_addrs.len(),
        1,
        "only the LoadConst string literal should be interned"
    );
    let addr = vm.interned_string_addrs[0];
    let text = vm.heap.read_string(addr).expect("read interned string");
    assert_eq!(text, "hello world");

    let ret = vm.run().expect("run vm");
    assert_eq!(ret, Value::Ref(addr));
}
