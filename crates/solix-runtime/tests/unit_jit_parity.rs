use solix_common::bytecode::{
    BinaryProgram, CompiledClass, CompiledFunction, ExceptionHandlerEntry, Instruction, OpCode,
};
use solix_common::types::{PrimitiveKind, Type};
use solix_runtime::context::RuntimeContext;
use solix_runtime::exceptions::RuntimeError;
use solix_runtime::options::{JitMode, RuntimeOptions};
use solix_runtime::value::Value;
use solix_runtime::vm::VirtualMachine;

fn run_with_jit_mode(binary: BinaryProgram, mode: JitMode) -> Result<Value, RuntimeError> {
    run_with_jit_mode_telemetry(binary, mode).map(|(val, _)| val)
}

fn run_with_jit_mode_telemetry(
    binary: BinaryProgram,
    mode: JitMode,
) -> Result<(Value, u64), RuntimeError> {
    run_with_jit_mode_full_telemetry(binary, mode)
        .map(|(value, _, unsupported)| (value, unsupported))
}

fn run_with_jit_mode_full_telemetry(
    binary: BinaryProgram,
    mode: JitMode,
) -> Result<(Value, u64, u64), RuntimeError> {
    let opts = RuntimeOptions::new()
        .with_binary(binary)
        .with_jit_mode(mode);
    let ctx = RuntimeContext::new(opts)?;
    let mut vm = VirtualMachine::new(ctx);
    let res = vm.run()?;
    let telemetry = vm.telemetry();
    vm.shutdown()?;
    vm.verify_clean_memory()?;
    Ok((
        res,
        telemetry.jit_compiled_functions,
        telemetry.jit_unsupported_functions,
    ))
}

#[test]
fn test_issue_445_jit_parity_i32_min_div_mod_bitwise_i64_and_f64_branch() {
    let mut binary = BinaryProgram::new();

    // Test i32::MIN / -1 == i32::MIN and i32::MIN % -1 == 0, plus 64-bit bitwise & F64 JumpIfTrue
    let mut func = CompiledFunction::new("main", 0, 0, 12);
    // r0 = i32::MIN, r1 = -1
    func.instructions.push(Instruction::format_b(
        OpCode::LoadI32,
        0,
        0,
        i32::MIN as u32,
    ));
    func.instructions.push(Instruction::format_b(
        OpCode::LoadI32,
        0,
        1,
        (-1_i32) as u32,
    ));
    func.instructions
        .push(Instruction::format_a(OpCode::DivI32, 0, 2, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::ModI32, 0, 3, 0, 1));
    // r4 = 0x0001_0000_0000_0001 (i64), r5 = 0x0001_0000_0000_0000
    func.constant_pool_mut_noop();
    // Use ConvIToF? No, LoadI64 supports 32-bit imm, let's shift 1_i64 << 32!
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI64, 0, 4, 1));
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 5, 32));
    func.instructions
        .push(Instruction::format_a(OpCode::Shl, 0, 6, 4, 5));
    // r7 = r6 | 1_i64
    func.instructions
        .push(Instruction::format_a(OpCode::Bor, 0, 7, 6, 4));
    // r8 = !r7 (I64 Not -> Bool(false)), JumpIfTrue r8 should NOT jump
    func.instructions
        .push(Instruction::format_a(OpCode::Not, 0, 8, 7, 0));
    func.instructions
        .push(Instruction::format_b(OpCode::JumpIfTrue, 0, 8, 7));
    // r9 = r6 >> 32 (I64 Shr -> I64(1))
    func.instructions
        .push(Instruction::format_a(OpCode::Shr, 0, 9, 6, 5));
    // F64 NaN JumpIfTrue should NOT jump
    binary
        .constant_pool
        .values
        .push(solix_common::ConstantPoolValue::Float64(f64::NAN.to_bits()));
    func.instructions
        .push(Instruction::format_b(OpCode::LoadF64, 0, 10, 0));
    func.instructions
        .push(Instruction::format_b(OpCode::JumpIfTrue, 0, 10, 4));
    // r2 (i32::MIN) + r3 (0) + 1 (r9 = 1) -> i32::MIN + 1
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 2, 2, 3));
    func.instructions
        .push(Instruction::format_a(OpCode::AddI64, 0, 9, 9, 2));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 9, 0, 0));
    // If JumpIfTrue wrongly took branch, return 999
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 11, 999));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 11, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let off_res = run_with_jit_mode(binary.clone(), JitMode::Off).expect("JitMode::Off");
    let eager_res = run_with_jit_mode(binary, JitMode::Eager).expect("JitMode::Eager");
    assert_eq!(off_res, Value::I64(i64::from(i32::MIN) + 1));
    assert_eq!(eager_res, off_res);
}

#[test]
fn test_issue_445_jit_parity_bool_return_mutual_recursion_and_negative_shift() {
    // Mutual recursion: is_even(n) <-> is_odd(n), returning bool to interpreted caller
    let mut binary = BinaryProgram::new();

    // func 0: main() -> calls is_even(6) and returns bool
    let mut main_fn = CompiledFunction::new("main", 0, 0, 2);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 6));
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 1, 1));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    // func 1: is_even(n: i32) -> bool
    let mut even_fn = CompiledFunction::new("is_even", 0, 1, 4);
    even_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 0));
    even_fn
        .instructions
        .push(Instruction::format_a(OpCode::EqI32, 0, 2, 0, 1));
    even_fn
        .instructions
        .push(Instruction::format_b(OpCode::JumpIfFalse, 0, 2, 3));
    even_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 3, 1));
    even_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0));
    even_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 1));
    even_fn
        .instructions
        .push(Instruction::format_a(OpCode::SubI32, 0, 2, 0, 1));
    even_fn
        .instructions
        .push(Instruction::format_call(OpCode::TailCallDirect, 0, 2, 2, 1));

    // func 2: is_odd(n: i32) -> bool
    let mut odd_fn = CompiledFunction::new("is_odd", 0, 1, 4);
    odd_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 0));
    odd_fn
        .instructions
        .push(Instruction::format_a(OpCode::EqI32, 0, 2, 0, 1));
    odd_fn
        .instructions
        .push(Instruction::format_b(OpCode::JumpIfFalse, 0, 2, 3));
    odd_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 3, 0));
    odd_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0));
    odd_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 1));
    odd_fn
        .instructions
        .push(Instruction::format_a(OpCode::SubI32, 0, 2, 0, 1));
    odd_fn
        .instructions
        .push(Instruction::format_call(OpCode::TailCallDirect, 0, 1, 2, 1));

    binary.functions.push(main_fn);
    binary.functions.push(even_fn);
    binary.functions.push(odd_fn);
    binary.entry_point_id = Some(0);

    let off_res = run_with_jit_mode(binary.clone(), JitMode::Off).expect("JitMode::Off");
    let eager_res = run_with_jit_mode(binary, JitMode::Eager).expect("JitMode::Eager");
    assert_eq!(off_res, Value::Bool(true));
    assert_eq!(eager_res, off_res);

    // Negative shift trap parity
    let mut shift_bin = BinaryProgram::new();
    let mut shift_fn = CompiledFunction::new("main", 0, 0, 3);
    shift_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 1));
    shift_fn.instructions.push(Instruction::format_b(
        OpCode::LoadI32,
        0,
        1,
        (-1_i32) as u32,
    ));
    shift_fn
        .instructions
        .push(Instruction::format_a(OpCode::Shl, 0, 2, 0, 1));
    shift_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));
    shift_bin.functions.push(shift_fn);
    shift_bin.entry_point_id = Some(0);

    let off_err = run_with_jit_mode(shift_bin.clone(), JitMode::Off).unwrap_err();
    let eager_err = run_with_jit_mode(shift_bin, JitMode::Eager).unwrap_err();
    assert_eq!(off_err.error_code(), eager_err.error_code());
}

#[test]
fn test_issue_445_jit_parity_int8_array_tuple_and_try_catch_across_jit_frame() {
    // 1. int8[] negative sign extension & GetArrayJumpIfTrue
    let mut arr_bin = BinaryProgram::new();
    let mut arr_fn = CompiledFunction::new("main", 0, 0, 5);
    arr_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 1));
    // type_tag = 1 (int8), elem_size = 1
    arr_fn
        .instructions
        .push(Instruction::format_a(OpCode::AllocArray, 1, 1, 0, 1));
    arr_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 2, 0));
    arr_fn.instructions.push(Instruction::format_b(
        OpCode::LoadI32,
        0,
        3,
        (-5_i32) as u32,
    ));
    arr_fn
        .instructions
        .push(Instruction::format_a(OpCode::SetArray, 0, 1, 2, 3));
    arr_fn
        .instructions
        .push(Instruction::format_a(OpCode::GetArray, 0, 4, 1, 2));
    arr_fn
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0));
    arr_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 4, 0, 0));
    arr_bin.functions.push(arr_fn);
    arr_bin.entry_point_id = Some(0);

    let off_arr = run_with_jit_mode(arr_bin.clone(), JitMode::Off).expect("JitMode::Off");
    let eager_arr = run_with_jit_mode(arr_bin, JitMode::Eager).expect("JitMode::Eager");
    assert_eq!(off_arr, Value::I32(-5));
    assert_eq!(eager_arr, off_arr);

    // 2. try/catch catching exception thrown across a JIT frame
    let mut exc_bin = BinaryProgram::new();
    exc_bin
        .constant_pool
        .values
        .push(solix_common::ConstantPoolValue::String("boom".to_string()));
    exc_bin
        .classes
        .push(CompiledClass::new("TestFault", 1, None, 8));

    // func 0 (has try/catch -> interpreted): calls JIT func 1 -> calls interpreted func 2 (throws)
    let mut main_fn = CompiledFunction::new("main", 0, 0, 4);
    main_fn.reference_registers.push(2);
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 0, 0)); // PC 0 (in try)
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 10)); // PC 1
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)); // PC 2
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 2, 0, 0)); // PC 3 (catch handler)
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 42)); // PC 4
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)); // PC 5
    main_fn.exception_handlers.push(ExceptionHandlerEntry {
        try_start_pc: 0,
        try_end_pc: 2,
        handler_pc: 3,
        catch_reg: 2,
        catch_type_symbol: Some("TestFault".to_string()),
        try_ref_regs: vec![],
        finally_pc: None,
    });

    // func 1 (JIT-eligible): calls func 2
    let mut jit_mid = CompiledFunction::new("jit_mid", 0, 0, 2);
    jit_mid
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 2, 0, 0));
    jit_mid
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    // func 2 (has exception handler so stays interpreted, throws TestFault)
    let mut thrower = CompiledFunction::new("thrower", 0, 0, 2);
    thrower
        .instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 8));
    thrower
        .instructions
        .push(Instruction::format_a(OpCode::Throw, 0, 0, 0, 0));
    thrower.exception_handlers.push(ExceptionHandlerEntry {
        try_start_pc: 1,
        try_end_pc: 1,
        handler_pc: 1,
        catch_reg: 1,
        catch_type_symbol: None,
        try_ref_regs: vec![],
        finally_pc: None,
    });

    exc_bin.functions.push(main_fn);
    exc_bin.functions.push(jit_mid);
    exc_bin.functions.push(thrower);
    exc_bin.entry_point_id = Some(0);

    let off_exc = run_with_jit_mode(exc_bin.clone(), JitMode::Off).expect("JitMode::Off");
    let eager_exc = run_with_jit_mode(exc_bin, JitMode::Eager).expect("JitMode::Eager");
    assert_eq!(off_exc, Value::I32(42));
    assert_eq!(eager_exc, off_exc);
}

trait ConstantPoolMutNoop {
    fn constant_pool_mut_noop(&self) {}
}
impl ConstantPoolMutNoop for CompiledFunction {}

#[test]
fn test_jit_parity_f32_and_bool_fields() {
    // Class 1: { vtable: 0..8, f32_field: 8..12, bool_field: 16..17 }
    let mut binary = BinaryProgram::new();
    binary
        .classes
        .push(CompiledClass::new("F32BoolBox", 1, None, 24));

    let mut func = CompiledFunction::new("main", 0, 0, 8);
    func.reference_registers.push(0);
    // r0 = new F32BoolBox
    func.instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 24));
    // r1 = 123 (i32) -> f64(123.5 approx: 123 + 1/2? use LoadI32 + ConvIToF)
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 7));
    func.instructions
        .push(Instruction::format_a(OpCode::ConvIToF, 0, 2, 1, 0));
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 3, 2));
    func.instructions
        .push(Instruction::format_a(OpCode::ConvIToF, 0, 4, 3, 0));
    // r2 = 7.0 / 2.0 = 3.5 (exact in f32)
    func.instructions
        .push(Instruction::format_a(OpCode::DivF64, 0, 5, 2, 4));
    // SetField f32 (flags = 9 << 1 = 18) at offset 8: obj=r0, val=r5
    func.instructions
        .push(Instruction::format_a(OpCode::SetField, 18, 5, 0, 8));
    // r6 = true
    func.instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 6, 1));
    // SetField bool (flags = 11 << 1 = 22) at offset 16: obj=r0, val=r6
    func.instructions
        .push(Instruction::format_a(OpCode::SetField, 22, 6, 0, 16));
    // Read back both fields
    func.instructions
        .push(Instruction::format_a(OpCode::GetField, 18, 5, 0, 8));
    func.instructions
        .push(Instruction::format_a(OpCode::GetField, 22, 6, 0, 16));
    // If bool field is true, add 10.0 to f32 field
    func.instructions
        .push(Instruction::format_b(OpCode::JumpIfFalse, 0, 6, 3));
    func.instructions
        .push(Instruction::format_a(OpCode::ConvIToF, 0, 4, 3, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::AddF64, 0, 5, 5, 4));
    func.instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, unsupported) =
        run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::F64(5.5));
    assert_eq!(eager_val, off_val);
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_parity_cast_check_f32_and_u8() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 6);
    // r0 = 300 (i32)
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 300));
    // r1 = CastCheck u8 (tag=5) -> 300 & 0xFF = 44
    func.instructions
        .push(Instruction::format_a(OpCode::CastCheck, 5, 1, 0, 0));
    // r2 = 1000.0 (f64)
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 2, 1000));
    func.instructions
        .push(Instruction::format_a(OpCode::ConvIToF, 0, 3, 2, 0));
    // r4 = CastCheck u8 (tag=5) from f64 -> clamped to 255
    func.instructions
        .push(Instruction::format_a(OpCode::CastCheck, 5, 4, 3, 0));
    // r5 = CastCheck f32 (tag=9, unsigned=1) from i32(-1 -> 4294967295_u32 as f32 as f64)
    func.instructions.push(Instruction::format_b(
        OpCode::LoadI32,
        0,
        2,
        (-1_i32) as u32,
    ));
    func.instructions
        .push(Instruction::format_a(OpCode::CastCheck, 9, 5, 2, 1));
    // Combine: r1 + r4 + (r5 > 0.0 ? 1 : 0)
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 1, 4));
    func.instructions
        .push(Instruction::format_a(OpCode::ConvFToI, 0, 1, 5, 0));
    // Note: 4294967296.0_f64 saturates to i32::MAX, just check f32 rounding on 16777217 (not exact in f32!)
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 2, 16_777_217));
    func.instructions
        .push(Instruction::format_a(OpCode::CastCheck, 9, 5, 2, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::ConvFToI, 0, 1, 5, 0));
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, unsupported) =
        run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    // 44 + 255 + 16777216 = 16777515
    assert_eq!(off_val, Value::I32(16_777_515));
    assert_eq!(eager_val, off_val);
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_preserves_declared_int_return_after_boolean_register_reuse() {
    let mut binary = BinaryProgram::new();
    let mut func = CompiledFunction::new("main", 0, 0, 3);
    func.return_type = Type::Primitive(PrimitiveKind::Int32);
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 1));
    func.instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::EqI32, 0, 2, 0, 1));
    func.instructions
        .push(Instruction::format_a(OpCode::AddI32Imm, 0, 2, 0, 42));
    func.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));
    binary.functions.push(func);
    binary.entry_point_id = Some(0);

    let off_val = run_with_jit_mode(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, unsupported) =
        run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");

    assert_eq!(off_val, Value::I32(43));
    assert_eq!(eager_val, off_val);
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_infers_declared_parameter_type_before_cast() {
    let mut binary = BinaryProgram::new();

    let mut main_fn = CompiledFunction::new("main", 0, 0, 3);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 16_777_217));
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 1, 1, 0, 1));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

    let mut cast_fn = CompiledFunction::new("cast_f32", 0, 1, 2);
    cast_fn
        .parameter_types
        .push(Type::Primitive(PrimitiveKind::Int32));
    cast_fn
        .instructions
        .push(Instruction::format_a(OpCode::CastCheck, 9, 1, 0, 0));
    cast_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

    binary.functions.push(main_fn);
    binary.functions.push(cast_fn);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, compiled, unsupported) =
        run_with_jit_mode_full_telemetry(binary, JitMode::Eager).expect("Eager");

    assert_eq!(off_val, Value::F64(16_777_216.0));
    assert_eq!(eager_val, off_val);
    assert_eq!(compiled, 2);
    assert_eq!(unsupported, 0);
}

#[test]
fn test_tiered_jit_compiles_hot_non_loop_function() {
    let mut binary = BinaryProgram::new();

    let mut main_fn = CompiledFunction::new("main", 0, 0, 1);
    main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
    for _ in 0..50 {
        main_fn
            .instructions
            .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 0, 0));
    }
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    let mut leaf_fn = CompiledFunction::new("leaf", 0, 0, 1);
    leaf_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
    leaf_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 42));
    leaf_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(main_fn);
    binary.functions.push(leaf_fn);
    binary.entry_point_id = Some(0);

    let (value, compiled, unsupported) =
        run_with_jit_mode_full_telemetry(binary, JitMode::Tiered).expect("Tiered");

    assert_eq!(value, Value::I32(42));
    assert_eq!(compiled, 1);
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_parity_get_static_direct() {
    let mut binary = BinaryProgram::new();
    binary.static_space_size = 1;

    // func 0 (interpreted because SetStaticDirect is not JIT-compiled): sets static[0] = 77, calls func 1
    let mut main_fn = CompiledFunction::new("main", 0, 0, 2);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 77));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::SetStaticDirect, 0, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    // func 1 (JIT-eligible): reads static[0] via GetStaticDirect and adds 23
    let mut reader_fn = CompiledFunction::new("reader", 0, 0, 2);
    reader_fn
        .instructions
        .push(Instruction::format_b(OpCode::GetStaticDirect, 0, 0, 0));
    reader_fn
        .instructions
        .push(Instruction::format_a(OpCode::AddI32Imm, 0, 0, 0, 23));
    reader_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(main_fn);
    binary.functions.push(reader_fn);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, unsupported) =
        run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::I32(100));
    assert_eq!(eager_val, off_val);
    // Both main_fn (SetStaticDirect) and reader_fn (GetStaticDirect) must compile.
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_parity_call_more_than_4_args() {
    let mut binary = BinaryProgram::new();

    // func 0 (JIT-compiled): calls func 1 with 6 i32 arguments
    let mut main_fn = CompiledFunction::new("main", 0, 0, 8);
    for i in 0..6u16 {
        main_fn.instructions.push(Instruction::format_b(
            OpCode::LoadI32,
            0,
            i,
            u32::from(i + 1),
        ));
    }
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 0, 6));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    // func 1 (6 params -> interpreted): sums all 6 args (1+2+3+4+5+6 = 21)
    let mut sum6 = CompiledFunction::new("sum6", 6, 0, 8);
    sum6.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    sum6.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 2));
    sum6.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 3));
    sum6.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 4));
    sum6.instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 5));
    sum6.instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(main_fn);
    binary.functions.push(sum6);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, unsupported) =
        run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::I32(21));
    assert_eq!(eager_val, off_val);
    // Both main_fn and sum6 (>4 params) must compile.
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_parity_throw_in_jit_function() {
    let mut binary = BinaryProgram::new();
    binary
        .classes
        .push(CompiledClass::new("TestErr", 1, None, 8));

    // func 0 (try/catch -> interpreted): calls JIT func 1 (which throws directly!)
    let mut main_fn = CompiledFunction::new("main", 0, 0, 4);
    main_fn.reference_registers.push(2);
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 0, 0)); // PC 0 (in try)
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 1)); // PC 1
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)); // PC 2
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 2, 0, 0)); // PC 3 (catch)
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 99)); // PC 4
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0)); // PC 5
    main_fn.exception_handlers.push(ExceptionHandlerEntry {
        try_start_pc: 0,
        try_end_pc: 2,
        handler_pc: 3,
        catch_reg: 2,
        catch_type_symbol: Some("TestErr".to_string()),
        try_ref_regs: vec![],
        finally_pc: None,
    });

    // func 1 (JIT-compiled!): allocates TestErr and throws it
    let mut jit_thrower = CompiledFunction::new("jit_thrower", 0, 0, 2);
    jit_thrower.reference_registers.push(0);
    jit_thrower
        .instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 8));
    jit_thrower
        .instructions
        .push(Instruction::format_a(OpCode::Throw, 0, 0, 0, 0));

    binary.functions.push(main_fn);
    binary.functions.push(jit_thrower);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, unsupported) =
        run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::I32(99));
    assert_eq!(eager_val, off_val);
    // main_fn is entrypoint (not counted in engine.unsupported_count), jit_thrower compiled cleanly
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_parity_pack_closure_and_call_callable() {
    let mut binary = BinaryProgram::new();

    // func 0 (JIT-compiled): packs closure (func 1) capturing r0=30, calls it with arg r1=12 -> 42
    let mut main_fn = CompiledFunction::new("main", 0, 0, 4);
    main_fn.reference_registers.push(2);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 30));
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::PackClosure, 2, 1, 0, 1));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 12));
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallCallable, 3, 2, 1, 1));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 2, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0));

    // func 1 (lambda: param r0=12, UnpackCaptures into r1=30, returns r0 + r1)
    let mut lambda_fn = CompiledFunction::new("lambda", 1, 0, 3);
    lambda_fn
        .instructions
        .push(Instruction::format_call(OpCode::UnpackCaptures, 0, 0, 1, 1));
    lambda_fn
        .instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    lambda_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(main_fn);
    binary.functions.push(lambda_fn);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, unsupported) =
        run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::I32(42));
    assert_eq!(eager_val, off_val);
    // main_fn compiles (with Boxed CallCallable dst_ty); lambda_fn runs via closure slow call.
    assert_eq!(unsupported, 0);
}

#[test]
fn test_jit_parity_tail_call_unknown_return_and_reused_ref_reg_bool_call() {
    // 1. Regression test for TailCallDirect followed by ReturnValue when callee return type is
    //    unknown (must stay unsupported rather than dropping the return value to void/null).
    // 2. Regression test for a CallDirect returning Bool into a register that is in
    //    `reference_registers` (because it is reused for AllocObject later) and consumed by JumpIfFalse.
    let mut binary = BinaryProgram::new();
    binary.classes.push(CompiledClass::new("Box", 1, None, 16));

    // func 0: returns Bool(true)
    let mut ret_true = CompiledFunction::new("ret_true", 0, 0, 1);
    ret_true
        .instructions
        .push(Instruction::format_b(OpCode::LoadBool, 0, 0, 1));
    ret_true
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    // func 1: returns new Box (Ref), uses TailCallDirect to func 2? No, func 1 is main:
    // r0 is in reference_registers, receives Bool from CallDirect(ret_true), JumpIfFalse r0,
    // then AllocObject r0, SetFieldI32 77, ReturnValue (calls func 2 via TailCallDirect).
    let mut main_fn = CompiledFunction::new("main", 0, 0, 3);
    main_fn.reference_registers.push(0);
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 0, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::JumpIfFalse, 0, 0, 4));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 16));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 77));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::SetFieldI32, 0, 1, 0, 8));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::TailCallDirect, 0, 2, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    // func 2: returns I32(42) via CallSymbol-like unknown or direct I32
    let mut ret_42 = CompiledFunction::new("ret_42", 0, 0, 1);
    ret_42
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 42));
    ret_42
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    binary.functions.push(ret_true);
    binary.functions.push(main_fn);
    binary.functions.push(ret_42);
    binary.entry_point_id = Some(1);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, _) = run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::I32(42));
    assert_eq!(eager_val, off_val);
}

#[test]
fn jit_float32_array_set_and_get_parity() {
    use solix_common::bytecode::{
        BinaryProgram, CompiledFunction, ConstantPoolValue, Instruction, OpCode,
    };

    let mut binary = BinaryProgram::new();
    let idx_val = binary.constant_pool.values.len();
    binary
        .constant_pool
        .values
        .push(ConstantPoolValue::from_f64(1.5));

    // Alloc float32[] (type_tag = 9, elem_size = 4), store 1.5 at [0], load back, DecRef, return
    let mut main_fn = CompiledFunction::new("main", 0, 0, 5);
    main_fn.reference_registers.push(0);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 1, 4));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::AllocArray, 9, 0, 1, 4));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 2, 0));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadF64, 0, 3, idx_val as u32));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::SetArray, 0, 0, 2, 3));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::GetArray, 0, 4, 0, 2));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 4, 0, 0));

    binary.functions.push(main_fn);
    binary.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, _) = run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::F64(1.5));
    assert_eq!(eager_val, off_val);
}

#[test]
fn jit_set_field_ref_preserves_interpreter_caller_pc() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};

    let mut binary = BinaryProgram::new();

    // func 0 (JIT-compiled): takes `this` (r0), overwrites field@8 with null, returns.
    let mut clear_field = CompiledFunction::new("clear_field", 1, 0, 2);
    clear_field.reference_registers.push(0);
    clear_field
        .instructions
        .push(Instruction::format_a(OpCode::LoadNull, 0, 1, 0, 0));
    clear_field
        .instructions
        .push(Instruction::format_a(OpCode::SetField, 12 << 1, 1, 0, 8));
    clear_field
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    // func 1 (interpreter caller: uses Try/Catch or >4 params? No, use Try handler so it stays in interpreter):
    // Allocates parent (r0) and child (r1), stores child in parent@8, calls clear_field(parent),
    // then increments r2 (if caller pc were reset to 0, this would loop/re-allocate forever or return wrong value).
    let mut caller = CompiledFunction::new("main", 0, 0, 4);
    caller.reference_registers.push(0);
    caller.reference_registers.push(1);
    caller
        .exception_handlers
        .push(solix_common::bytecode::ExceptionHandlerEntry {
            try_start_pc: 0,
            try_end_pc: 0,
            catch_type_symbol: None,
            catch_reg: 3,
            handler_pc: 0,
            finally_pc: None,
            try_ref_regs: vec![],
        });
    caller
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 2, 10));
    caller
        .instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 16));
    caller
        .instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 1, 2, 8));
    caller
        .instructions
        .push(Instruction::format_a(OpCode::SetField, 12 << 1, 1, 0, 8));
    caller
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0));
    caller
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 3, 0, 0, 1));
    caller
        .instructions
        .push(Instruction::format_a(OpCode::AddI32Imm, 0, 2, 2, 5));
    caller
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
    caller
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));

    binary.functions.push(clear_field);
    binary.functions.push(caller);
    binary.entry_point_id = Some(1);

    let (off_val, _) = run_with_jit_mode_telemetry(binary.clone(), JitMode::Off).expect("Off");
    let (eager_val, _) = run_with_jit_mode_telemetry(binary, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::I32(15));
    assert_eq!(eager_val, off_val);
}

#[test]
fn jit_dec_ref_clears_dead_ref_before_unwind() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};

    let mut program = BinaryProgram::new();
    program
        .classes
        .push(CompiledClass::new("TestErr", 1, None, 8));

    let mut throw_after_dec = CompiledFunction::new("throw_after_dec", 0, 0, 2);
    throw_after_dec.reference_registers.push(0);
    throw_after_dec.reference_registers.push(1);
    throw_after_dec
        .instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 1, 1, 8));
    throw_after_dec
        .instructions
        .push(Instruction::format_a(OpCode::AllocObject, 0, 0, 1, 16));
    throw_after_dec
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0));
    throw_after_dec
        .instructions
        .push(Instruction::format_a(OpCode::Throw, 0, 1, 0, 0));
    throw_after_dec
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));

    let mut main_fn = CompiledFunction::new("main", 0, 0, 3);
    main_fn.reference_registers.push(2);
    main_fn
        .exception_handlers
        .push(solix_common::bytecode::ExceptionHandlerEntry {
            try_start_pc: 0,
            try_end_pc: 2,
            catch_type_symbol: Some("TestErr".to_string()),
            catch_reg: 2,
            handler_pc: 3,
            finally_pc: None,
            try_ref_regs: vec![],
        });
    main_fn
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 0, 1, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 1));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::DecRef, 0, 2, 0, 0));
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 99));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));

    program.functions.push(main_fn);
    program.functions.push(throw_after_dec);
    program.entry_point_id = Some(0);

    let (off_val, _) = run_with_jit_mode_telemetry(program.clone(), JitMode::Off).expect("Off");
    let (eager_val, _) = run_with_jit_mode_telemetry(program, JitMode::Eager).expect("Eager");
    assert_eq!(off_val, Value::I32(99));
    assert_eq!(eager_val, off_val);
}
