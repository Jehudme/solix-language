use solix_common::bytecode::{
    BinaryProgram, CompiledClass, CompiledFunction, ExceptionHandlerEntry, Instruction, OpCode,
};
use solix_runtime::context::RuntimeContext;
use solix_runtime::exceptions::RuntimeError;
use solix_runtime::options::{JitMode, RuntimeOptions};
use solix_runtime::value::Value;
use solix_runtime::vm::VirtualMachine;

fn run_with_jit_mode(binary: BinaryProgram, mode: JitMode) -> Result<Value, RuntimeError> {
    let opts = RuntimeOptions::new()
        .with_binary(binary)
        .with_jit_mode(mode);
    let ctx = RuntimeContext::new(opts)?;
    let mut vm = VirtualMachine::new(ctx);
    let res = vm.run()?;
    vm.shutdown()?;
    vm.verify_clean_memory()?;
    Ok(res)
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
