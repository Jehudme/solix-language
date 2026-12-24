//! Comprehensive tests for [`BytecodeOptimizerPhase`].
//!
//! Validates:
//! 1. `LoadI32` + `AddI32` fusion into `AddI32Imm`.
//! 2. `LoadI32` + `SubI32` fusion into `SubI32Imm`.
//! 3. Integer comparisons + `JumpIfFalse` fusion into `JumpIf*I32`.
//! 4. Redundant `Mov` elimination.
//! 5. Loop-invariant constant hoisting.
//! 6. Exact exception handler PC ranges and execution correctness.

#![forbid(unsafe_code)]

use solix_common::bytecode::{Instruction, OpCode};
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::phases::optimizer::escape_analysis::{self, EscapeCategory};
use solix_runtime::{RuntimeContext, RuntimeOptions, Value, VirtualMachine};
use std::collections::HashSet;

/// Helper to compile source code and return the compilation context and VM execution result.
fn compile_and_execute(source_code: &str) -> (CompilationContext, Value) {
    let options = CompilationOptions::new()
        .with_source("test.slx", source_code)
        .with_inline_threshold(0); // Disable AST inliner to isolate bytecode optimization
    let mut context = CompilationContext::new(options);
    let compile_result = context.execute();
    assert!(
        compile_result.is_ok(),
        "Compilation failed: {compile_result:?}"
    );

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Emission artifacts must be present");
    let runtime_options = RuntimeOptions::new().with_binary(artifacts.program.clone());
    let runtime_context =
        RuntimeContext::new(runtime_options).expect("RuntimeContext creation failed");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let execution_result = virtual_machine.run().expect("VM execution failed");
    (context, execution_result)
}

#[test]
fn test_fuse_load_i32_and_add_i32_into_add_i32_imm() {
    let source_code = r#"
        int32 add_const(int32 base_val) {
            int32 sum_val = base_val + 42;
            return sum_val;
        }
        int32 main() {
            return add_const(100);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(142));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let target_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("add_const"))
        .expect("add_const function must exist");

    let has_add_imm = target_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::AddI32Imm as u8);
    assert!(
        has_add_imm,
        "Expected AddI32Imm superinstruction in add_const function bytecode"
    );
}

#[test]
fn test_fuse_load_i32_and_sub_i32_into_sub_i32_imm() {
    let source_code = r#"
        int32 sub_const(int32 base_val) {
            int32 diff_val = base_val - 25;
            return diff_val;
        }
        int32 main() {
            return sub_const(100);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(75));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let target_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("sub_const"))
        .expect("sub_const function must exist");

    let has_sub_imm = target_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::SubI32Imm as u8);
    assert!(
        has_sub_imm,
        "Expected SubI32Imm superinstruction in sub_const function bytecode"
    );
}

#[test]
fn test_fuse_comparison_and_jump_if_false_into_superinstruction() {
    let source_code = r#"
        int32 main() {
            int32 counter = 0;
            while (counter < 10) {
                counter = counter + 1;
            }
            return counter;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(10));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    let has_super_jump = main_func.instructions.iter().any(|inst| {
        let opcode = inst.raw_opcode();
        (opcode >= OpCode::JumpIfLtI32 as u8 && opcode <= OpCode::JumpIfNeqI32 as u8)
            || opcode == OpCode::ForLoopI32 as u8
            || opcode == OpCode::JumpIfI32Imm as u8
    });
    assert!(
        has_super_jump,
        "Expected fused JumpIf*I32 / ForLoopI32 / JumpIfI32Imm superinstruction in while loop"
    );
}

#[test]
fn test_eliminate_redundant_mov_instructions() {
    let source_code = r#"
        int32 calculate(int32 param_one, int32 param_two) {
            int32 local_result = param_one * param_two;
            return local_result;
        }
        int32 main() {
            return calculate(6, 7);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(42));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let calc_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("calculate"))
        .expect("calculate function must exist");

    // Without optimization, MulI32 would target a temp register followed by Mov local_result, temp
    // With Mov elimination, MulI32 targets local_result directly
    let mov_count = calc_func
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::Mov as u8)
        .count();
    assert_eq!(
        mov_count, 0,
        "Expected redundant Mov instructions to be eliminated"
    );
}

#[test]
fn test_loop_invariant_constant_hoisting() {
    let source_code = r#"
        int32 main() {
            int32 accumulator = 0;
            for (int32 iteration = 0; iteration < 100; iteration = iteration + 1) {
                int32 constant_factor = 7;
                accumulator = accumulator + (iteration * constant_factor);
            }
            return accumulator > 0 ? 0 : 1;
        }
    "#;
    let (_context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(0));
}

#[test]
fn test_exception_handler_table_accuracy_after_optimization() {
    let source_code = r#"
        class CustomError extends Exception {}

        int32 main() {
            int32 status_flag = 0;
            try {
                int32 computed_val = 10 + 20;
                if (computed_val == 30) {
                    throw new CustomError();
                }
                status_flag = 1;
            } catch (CustomError caught_err) {
                status_flag = 42;
            }
            return status_flag;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(42));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    assert!(
        !main_func.exception_handlers.is_empty(),
        "Exception handler entries must be preserved"
    );
    for handler in &main_func.exception_handlers {
        assert!(
            handler.try_start_pc < handler.try_end_pc,
            "try_start_pc must precede try_end_pc"
        );
        assert!(
            (handler.handler_pc as usize) < main_func.instructions.len(),
            "handler_pc must be within valid instruction range"
        );
    }
}

#[test]
fn test_positive_peephole_fuses_with_reused_scratch_register() {
    let source_code = r#"
        int32 sum_filtered(int32 limit) {
            int32 total = 0;
            for (int32 index = 0; index < limit; index = index + 1) {
                if (index < 50) {
                    total = total + 3;
                } else {
                    total = total + 7;
                }
            }
            return total;
        }
        int32 main() {
            return sum_filtered(100);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(50 * 3 + 50 * 7));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let sum_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("sum_filtered"))
        .expect("sum_filtered function must exist");

    let add_imm_or_loop_count = sum_func
        .instructions
        .iter()
        .filter(|inst| {
            let raw = inst.raw_opcode();
            raw == OpCode::AddI32Imm as u8 || raw == OpCode::ForLoopI32 as u8
        })
        .count();
    let super_jump_count = sum_func
        .instructions
        .iter()
        .filter(|inst| {
            let raw = inst.raw_opcode();
            (raw >= OpCode::JumpIfLtI32 as u8 && raw <= OpCode::JumpIfNeqI32 as u8)
                || raw == OpCode::ForLoopI32 as u8
                || raw == OpCode::JumpIfI32Imm as u8
        })
        .count();

    assert!(
        add_imm_or_loop_count >= 3,
        "Expected index + 1 (AddI32Imm/ForLoopI32), total + 3, and total + 7 to all fuse, found {add_imm_or_loop_count}"
    );
    assert!(
        super_jump_count >= 2,
        "Expected both loop and inner branch comparisons to fuse into JumpIf*I32 / ForLoopI32 / JumpIfI32Imm, found {super_jump_count}"
    );
}

#[test]
fn test_positive_loop_hoisting_moves_constant_loads_before_loop() {
    let source_code = r#"
        float64 accumulate_scaled(int32 iterations) {
            float64 acc = 0.0;
            for (int32 index = 0; index < iterations; index = index + 1) {
                acc = acc + 1.25;
            }
            return acc;
        }
        int32 main() {
            float64 result = accumulate_scaled(100);
            return result == 125.0 ? 0 : 1;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(0));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let loop_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("accumulate_scaled"))
        .expect("accumulate_scaled function must exist");

    let backedge =
        find_loop_backedge(&loop_func.instructions).expect("Expected backward jump forming a loop");

    let loop_body_loads = loop_func.instructions[backedge.0..=backedge.1]
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::LoadF64 as u8)
        .count();
    assert_eq!(
        loop_body_loads, 0,
        "Expected constant LoadF64 inside loop [{}..={}] to be hoisted before loop header",
        backedge.0, backedge.1
    );
}

#[test]
fn test_negative_live_constant_used_multiple_times_preserved_correctly() {
    let source_code = r#"
        int32 compute_multi(int32 start_val, bool flag_val) {
            int32 offset_val = 9;
            int32 updated = start_val + offset_val;
            if (flag_val) {
                updated = updated + offset_val;
            }
            return updated + offset_val;
        }
        int32 main() {
            int32 first_case = compute_multi(10, true);
            int32 second_case = compute_multi(10, false);
            return first_case * 100 + second_case;
        }
    "#;
    let (_context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(37 * 100 + 28));
}

#[test]
fn test_positive_non_virtual_concrete_method_devirtualizes_to_call_direct() {
    let source_code = r#"
        class BoxedCounter {
            private int32 count_val;
            public BoxedCounter(int32 start_val) {
                this.count_val = start_val;
            }
            public int32 add_offset(int32 delta_val) {
                return this.count_val + delta_val;
            }
        }
        int32 main() {
            BoxedCounter holder = new BoxedCounter(30);
            return holder.add_offset(12);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(42));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    let has_virtual = main_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::CallVirtual as u8);
    let direct_count = main_func
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::CallDirect as u8)
        .count();

    assert!(
        !has_virtual,
        "Non-virtual concrete method on guaranteed non-null local should not emit CallVirtual"
    );
    assert!(
        direct_count >= 1,
        "Expected CallDirect emission for non-virtual concrete method call"
    );
}

#[test]
fn test_negative_nullable_receiver_retains_call_virtual_and_traps() {
    let source_code = r#"
        class SafeBox {
            public int32 fixed_num() {
                return 99;
            }
        }
        int32 main() {
            SafeBox maybe_null = null;
            return maybe_null.fixed_num();
        }
    "#;
    let options = CompilationOptions::new()
        .with_source("test_null_receiver.slx", source_code)
        .with_inline_threshold(0);
    let mut context = CompilationContext::new(options);
    context.execute().expect("compilation must succeed");
    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");
    assert!(
        main_func.instructions.iter().any(|inst| matches!(
            inst.opcode(0),
            Ok(OpCode::CallVirtual | OpCode::CallVirtualDirect)
        )),
        "Nullable receiver must retain CallVirtual/CallVirtualDirect null-check semantics"
    );

    let runtime_context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(artifacts.program.clone()))
            .expect("RuntimeContext creation failed");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let runtime_err = virtual_machine
        .run()
        .expect_err("null receiver method call must trap cleanly");
    assert!(matches!(
        runtime_err,
        solix_runtime::RuntimeError::NullReferenceAccess
    ));
}

#[test]
fn test_positive_direct_assignment_eliminates_trailing_mov() {
    let source_code = r#"
        int32 accumulate(int32 limit) {
            int32 total = 0;
            for (int32 index = 0; index < limit; index = index + 1) {
                total = total + index;
            }
            return total;
        }
        int32 main() {
            return accumulate(10);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(45));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let acc_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("accumulate"))
        .expect("accumulate function must exist");

    let mov_count = acc_func
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::Mov as u8)
        .count();
    assert_eq!(
        mov_count, 0,
        "Expected zero Mov instructions in assignment/loop update path, found {:?}",
        acc_func.instructions
    );
}

#[test]
fn test_positive_loop_sra_eliminates_pod_alloc_and_pure_getter_call() {
    let source_code = r#"
        class Box<T> {
            public T value;
            public Box(T initial_val) {
                this.value = initial_val;
            }
            public T get_val() {
                return this.value;
            }
        }
        int32 main() {
            int32 total = 0;
            for (int32 index = 0; index < 100; index = index + 1) {
                Box<int32> first_box = new Box<int32>(index);
                Box<int32> second_box = new Box<int32>(index * 2 + 1);
                total = total + first_box.get_val() + second_box.get_val();
            }
            return total;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");
    let expected: i32 = (0..100).map(|idx| idx + (idx * 2 + 1)).sum();
    assert_eq!(
        execution_result,
        Value::I32(expected),
        "instructions: {:#?}",
        main_func.instructions
    );

    let alloc_count = main_func
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::AllocObject as u8)
        .count();
    let call_count = main_func
        .instructions
        .iter()
        .filter(|inst| {
            let raw = inst.raw_opcode();
            raw == OpCode::CallDirect as u8 || raw == OpCode::CallVirtual as u8
        })
        .count();

    assert_eq!(
        alloc_count, 0,
        "Loop-scoped SRA should eliminate all AllocObject instructions in main(), found {:?}",
        main_func.instructions
    );
    assert_eq!(
        call_count, 0,
        "Pure constructor and getter calls should be scalar-replaced in main(), found {:?}",
        main_func.instructions
    );
}

#[test]
fn test_negative_loop_sra_rejects_loop_carried_object_alias() {
    let source_code = r#"
        class Holder {
            public int32 val;
            public Holder(int32 initial_val) {
                this.val = initial_val;
            }
        }
        int32 main() {
            Holder saved = new Holder(5);
            int32 acc = 0;
            for (int32 index = 0; index < 4; index = index + 1) {
                acc = acc + saved.val;
                Holder fresh = new Holder(index + 10);
                saved = fresh;
            }
            return acc + saved.val;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(5 + 10 + 11 + 12 + 13));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    let has_alloc = main_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::AllocObject as u8);
    assert!(
        has_alloc,
        "Loop-carried object assigned to outer variable must preserve heap AllocObject"
    );
}

#[test]
fn test_positive_mul_i32_imm_and_mod_i32_imm_superinstructions() {
    let source_code = r#"
        int32 combine_math(int32 input_val) {
            int32 scaled = input_val * 3;
            int32 mod_seven = scaled % 7;
            int32 mod_eight = scaled % 8;
            return mod_seven + mod_eight;
        }
        int32 main() {
            return combine_math(11) * 100 + combine_math(16);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    // combine_math(11): 33 % 7 = 5, 33 % 8 = 1 -> 6
    // combine_math(16): 48 % 7 = 6, 48 % 8 = 0 -> 6
    assert_eq!(execution_result, Value::I32(606));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let helper_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("combine_math"))
        .expect("combine_math function must exist");

    let has_mul_imm = helper_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::MulI32Imm as u8);
    let mod_imm_count = helper_func
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::ModI32Imm as u8)
        .count();

    assert!(
        has_mul_imm,
        "Expected MulI32Imm fusion in combine_math: {:?}",
        helper_func.instructions
    );
    assert_eq!(
        mod_imm_count, 2,
        "Expected two ModI32Imm fusions in combine_math: {:?}",
        helper_func.instructions
    );
}

#[test]
fn test_negative_mod_by_zero_traps_without_unsafe_folding() {
    let source_code = r#"
        int32 main() {
            int32 numerator = 42;
            return numerator % 0;
        }
    "#;
    let options = CompilationOptions::new()
        .with_source("mod_zero.slx", source_code)
        .with_inline_threshold(0);
    let mut ctx = CompilationContext::new(options);
    let compile_res = ctx.execute();
    assert!(
        compile_res.is_ok(),
        "Compilation should succeed: {compile_res:?}"
    );
    let artifacts = ctx.emission_artifacts.expect("artifacts expected");
    let rt_ctx = RuntimeContext::new(RuntimeOptions::new().with_binary(artifacts.program))
        .expect("runtime context should build");
    let mut vm = VirtualMachine::new(rt_ctx);
    assert!(matches!(
        vm.run(),
        Err(solix_runtime::exceptions::RuntimeError::DivideByZero)
    ));
}

#[test]
fn test_positive_loop_hoist_with_frame_call_preserves_constants() {
    let source_code = r#"
        float64 bump_value(float64 value_in, float64 extra_in) {
            return value_in + extra_in;
        }
        float64 run_calls(int32 count, float64 step_val) {
            float64 acc = 0.0;
            for (int32 index = 0; index < count; index = index + 1) {
                float64 cur = bump_value(acc, step_val);
                acc = cur + 1.5;
            }
            return acc;
        }
        int32 main() {
            float64 total = run_calls(20, 0.5);
            return total == 40.0 ? 0 : 1;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(0));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let loop_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("run_calls"))
        .expect("run_calls function must exist");
    let backedge =
        find_loop_backedge(&loop_func.instructions).expect("Expected backward jump forming a loop");
    let loop_body_f64_loads = loop_func.instructions[backedge.0..=backedge.1]
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::LoadF64 as u8)
        .count();
    assert_eq!(
        loop_body_f64_loads, 0,
        "Expected LoadF64 inside loop with frame call to hoist cleanly outside [{}..={}]",
        backedge.0, backedge.1
    );
}

#[test]
fn test_positive_discarded_field_and_array_assignments_omit_trailing_mov() {
    let source_code = r#"
        class Cell {
            public int32 value;
            public Cell(int32 initial_val) {
                this.value = initial_val;
            }
        }
        int32 write_targets(Cell cell_obj, int32[] numbers, int32 index, int32 next_val) {
            cell_obj.value = next_val;
            numbers[index] = next_val + 1;
            return cell_obj.value + numbers[index];
        }
        int32 main() {
            Cell holder = new Cell(1);
            int32[] arr = [10, 20, 30];
            return write_targets(holder, arr, 1, 7);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(15));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let target_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("write_targets"))
        .expect("write_targets function must exist");
    let mov_count = target_fn
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::Mov as u8)
        .count();
    assert_eq!(
        mov_count, 0,
        "Discarded field/array assignments must emit zero trailing Mov instructions: {:?}",
        target_fn.instructions
    );
}

#[test]
fn test_positive_local_closure_inlining_and_leaf_ctor_arc_elision() {
    let options = CompilationOptions::new().with_source(
        "t08_inlining_and_arc.slx",
        r#"
            class PairNode {
                public int32 value;
                public PairNode next;
                public PairNode(int32 initial_val) {
                    this.value = initial_val;
                    this.next = null;
                }
            }
            int32 main() {
                int32 factor = 7;
                int32(*)(int32) scaler = (x) => x + factor;
                int32 sum = 0;
                for (int32 idx = 0; idx < 10; idx = idx + 1) {
                    PairNode node = new PairNode(idx);
                    sum = sum + scaler(node.value);
                }
                return sum;
            }
        "#,
    );
    let mut context = CompilationContext::new(options);
    let compile_res = context.execute();
    assert!(compile_res.is_ok(), "Compilation failed: {compile_res:?}");

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Emission artifacts must be present");
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    let has_call_callable = main_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::CallCallable as u8);
    assert!(
        !has_call_callable,
        "Local non-reassigned closure `scaler` should inline away CallCallable: {:?}",
        main_func.instructions
    );

    let ctor_call_count = main_func
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::CallDirect as u8)
        .count();
    assert_eq!(
        ctor_call_count, 0,
        "Leaf constructor PairNode should be inlined inside main(): {:?}",
        main_func.instructions
    );

    let runtime_context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(artifacts.program.clone()))
            .expect("RuntimeContext should build");
    let mut vm = VirtualMachine::new(runtime_context);
    let res = vm.run().expect("Execution should succeed");
    // sum_{idx=0..9} (idx + 7) = 45 + 70 = 115
    assert_eq!(res, Value::I32(115));
}

#[test]
fn test_negative_reassigned_closure_and_null_safe_check_not_miscompiled() {
    let options = CompilationOptions::new().with_source(
        "t08_negative_reassigned_lambda.slx",
        r#"
            int32 main() {
                int32 base = 10;
                int32(*)(int32) op = (v) => v + base;
                int32 first = op(5);
                op = (v) => v * base;
                int32 second = op(5);
                return first * 100 + second;
            }
        "#,
    );
    let mut context = CompilationContext::new(options);
    let compile_res = context.execute();
    assert!(compile_res.is_ok(), "Compilation failed: {compile_res:?}");

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Emission artifacts must be present");
    let runtime_context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(artifacts.program.clone()))
            .expect("RuntimeContext should build");
    let mut vm = VirtualMachine::new(runtime_context);
    let res = vm.run().expect("Execution should succeed");
    assert_eq!(res, Value::I32(1550));
}

#[test]
fn test_positive_owned_local_return_transfers_without_arc_leak() {
    let source_code = r#"
        class TreeCell {
            public int32 payload;
            public TreeCell left;
            public TreeCell right;
            public TreeCell(int32 val) {
                this.payload = val;
                this.left = null;
                this.right = null;
            }
        }
        TreeCell build_tree(int32 depth, int32 item) {
            TreeCell node = new TreeCell(item);
            if (depth > 0) {
                node.left = build_tree(depth - 1, item * 2);
                node.right = build_tree(depth - 1, item * 2 + 1);
            }
            return node;
        }
        int32 sum_tree(TreeCell node) {
            if (node == null) {
                return 0;
            }
            return node.payload + sum_tree(node.left) + sum_tree(node.right);
        }
        int32 main() {
            TreeCell root = build_tree(4, 1);
            int32 total = sum_tree(root);
            return total;
        }
    "#;
    let options = CompilationOptions::new().with_source("owned_return_arc.slx", source_code);
    let mut context = CompilationContext::new(options);
    let compile_res = context.execute();
    assert!(compile_res.is_ok(), "Compilation failed: {compile_res:?}");

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Emission artifacts must be present");
    let build_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("build_tree"))
        .expect("build_tree function must exist");
    let inc_count = build_fn
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::IncRef as u8)
        .count();
    assert_eq!(
        inc_count, 0,
        "Returning an owned local must transfer ownership without emitting IncRef: {:?}",
        build_fn.instructions
    );

    let runtime_context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(artifacts.program.clone()))
            .expect("RuntimeContext should build");
    let mut vm = VirtualMachine::new(runtime_context);
    let baseline_allocs = vm.heap.telemetry().total_allocations_count;
    let res = vm.run().expect("Execution should succeed");
    // Depth 4 complete binary tree labeled heap-style from 1..=31 has sum 31*32/2 = 496.
    assert_eq!(res, Value::I32(496));
    let heap_telemetry = vm.heap.telemetry();
    assert_eq!(heap_telemetry.total_allocations_count - baseline_allocs, 31);
    assert_eq!(
        heap_telemetry.total_deallocations_count,
        heap_telemetry.total_allocations_count - baseline_allocs,
        "Returned tree must deallocate all 31 nodes with zero ARC leaks"
    );
}

#[test]
fn test_negative_borrowed_parameter_return_retains_inc_ref() {
    let source_code = r#"
        class BoxedInt {
            public int32 value;
            public BoxedInt(int32 initial_val) {
                this.value = initial_val;
            }
        }
        BoxedInt forward_ref(BoxedInt input) {
            return input;
        }
        int32 main() {
            BoxedInt first = new BoxedInt(41);
            BoxedInt second = forward_ref(first);
            return first.value + second.value;
        }
    "#;
    let options = CompilationOptions::new().with_source("borrowed_param_return.slx", source_code);
    let mut context = CompilationContext::new(options);
    let compile_res = context.execute();
    assert!(compile_res.is_ok(), "Compilation failed: {compile_res:?}");

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Emission artifacts must be present");
    let forward_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("forward_ref"))
        .expect("forward_ref function must exist");
    assert!(
        forward_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::IncRef as u8),
        "Returning a borrowed parameter must retain IncRef: {:?}",
        forward_fn.instructions
    );

    let runtime_context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(artifacts.program.clone()))
            .expect("RuntimeContext should build");
    let mut vm = VirtualMachine::new(runtime_context);
    let baseline_allocs = vm.heap.telemetry().total_allocations_count;
    let res = vm.run().expect("Execution should succeed");
    assert_eq!(res, Value::I32(82));
    let heap_telemetry = vm.heap.telemetry();
    assert_eq!(
        heap_telemetry.total_deallocations_count,
        heap_telemetry.total_allocations_count - baseline_allocs,
        "Both aliases must release cleanly with zero leaks or double-free"
    );
}

#[test]
fn test_positive_borrowed_array_element_and_immortal_closure_arc_elision() {
    let source_code = r#"
        class ItemBase {
            public virtual int32 compute(int32 val) { return val; }
        }
        class ItemDouble extends ItemBase {
            public override int32 compute(int32 val) { return val * 2; }
        }
        int32 helper_add(int32 num) { return num + 3; }
        int32 helper_mul(int32 num) { return num * 3; }
        int32 main() {
            ItemBase[] items = new ItemBase[2];
            items[0] = new ItemBase();
            items[1] = new ItemDouble();
            int32 acc = 0;
            for (int32 idx = 0; idx < 10; idx = idx + 1) {
                ItemBase elem = items[idx % 2];
                int32(*)(int32) callback;
                if (idx % 2 == 0) {
                    callback = helper_add;
                } else {
                    callback = helper_mul;
                }
                acc = acc + elem.compute(callback(idx));
            }
            return acc;
        }
    "#;
    let options = CompilationOptions::new().with_source("arc_elision_diamond.slx", source_code);
    let mut context = CompilationContext::new(options);
    let compile_res = context.execute();
    assert!(compile_res.is_ok(), "Compilation failed: {compile_res:?}");

    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Emission artifacts must be present");
    let main_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");
    let backedge = find_loop_backedge(&main_fn.instructions).expect("Expected loop backedge");
    let loop_arc_ops = main_fn.instructions[backedge.0..=backedge.1]
        .iter()
        .filter(|inst| {
            let raw = inst.raw_opcode();
            raw == OpCode::IncRef as u8 || raw == OpCode::DecRef as u8
        })
        .count();
    assert_eq!(
        loop_arc_ops,
        0,
        "Expected zero IncRef/DecRef ops inside loop body for immutable local array & zero-cap closures (full: {:?}): {:?}",
        main_fn.instructions,
        &main_fn.instructions[backedge.0..=backedge.1]
    );

    let runtime_context =
        RuntimeContext::new(RuntimeOptions::new().with_binary(artifacts.program.clone()))
            .expect("RuntimeContext should build");
    let mut vm = VirtualMachine::new(runtime_context);
    let baseline_allocs = vm.heap.telemetry().total_allocations_count;
    let res = vm.run().expect("Execution should succeed");
    assert!(matches!(res, Value::I32(_)));
    let heap_telemetry = vm.heap.telemetry();
    assert_eq!(
        heap_telemetry.total_deallocations_count,
        heap_telemetry.total_allocations_count - baseline_allocs
    );
}

fn find_loop_backedge(
    instructions: &[solix_common::bytecode::Instruction],
) -> Option<(usize, usize)> {
    instructions.iter().enumerate().find_map(|(pc_idx, inst)| {
        let raw = inst.raw_opcode();
        let offset = if raw == OpCode::Jump as u8
            || raw == OpCode::JumpIfTrue as u8
            || raw == OpCode::JumpIfFalse as u8
        {
            inst.jump_offset()
        } else if (OpCode::JumpIfLtI32 as u8..=OpCode::JumpIfNeqI32 as u8).contains(&raw)
            || raw == OpCode::ForLoopI32 as u8
            || raw == OpCode::JumpIfI32Imm as u8
        {
            inst.src2() as i16 as i32
        } else {
            0
        };
        if offset < 0 {
            Some(((pc_idx as i32 + offset) as usize, pc_idx))
        } else {
            None
        }
    })
}

#[test]
fn test_positive_loop_rotation_eliminates_loop_backedge_jump() {
    let source_code = r#"
        int32 sum_to(int32 limit_val) {
            int32 acc = 0;
            for (int32 idx = 0; idx < limit_val; idx = idx + 1) {
                if (idx == 2) {
                    continue;
                }
                acc = acc + idx;
            }
            return acc;
        }
        int32 main() {
            return sum_to(6) * 100 + sum_to(0);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(1300));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let sum_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("sum_to"))
        .expect("sum_to function must exist");
    let has_backward_unconditional_jump = sum_fn
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::Jump as u8 && inst.jump_offset() < 0);
    assert!(
        !has_backward_unconditional_jump,
        "Expected rotated for-loop with bottom-tested JumpIfLtI32 and zero backward Jump: {:?}",
        sum_fn.instructions
    );
}

#[test]
fn test_positive_for_loop_i32_and_add_band_i32_fusion() {
    let source_code = r#"
        int32 main() {
            int32 total = 0;
            for (int32 idx = 0; idx < 100; idx = idx + 1) {
                total = (total + (idx ^ 3)) & 0x7FFFFFFF;
            }
            return total;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    let expected: i32 = (0..100).fold(0i32, |acc, idx| (acc.wrapping_add(idx ^ 3)) & 0x7FFF_FFFF);
    assert_eq!(execution_result, Value::I32(expected));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    assert!(
        main_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::ForLoopI32 as u8),
        "Expected ForLoopI32 superinstruction in main loop: {:?}",
        main_fn.instructions
    );
    assert!(
        main_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::AddBandI32 as u8),
        "Expected AddBandI32 superinstruction in main loop: {:?}",
        main_fn.instructions
    );
}

#[test]
fn test_positive_jump_if_i32_imm_fusion() {
    let source_code = r#"
        int32 fib(int32 num) {
            if (num <= 1) {
                return num;
            }
            return fib(num - 1) + fib(num - 2);
        }
        int32 main() {
            return fib(10);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(55));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let fib_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("fib"))
        .expect("fib function must exist");

    assert!(
        fib_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::JumpIfI32Imm as u8),
        "Expected JumpIfI32Imm superinstruction in fib: {:?}",
        fib_fn.instructions
    );
    assert_eq!(
        fib_fn.instructions.len(),
        10,
        "Expected hybrid loop in fib, got len={}, idx={:?}, code={:?}",
        fib_fn.instructions.len(),
        artifacts
            .program
            .functions
            .iter()
            .position(|f| f.symbol.contains("fib")),
        fib_fn.instructions
    );
}

#[test]
fn test_positive_local_cse_eliminates_duplicate_mul_f64_and_mul_i32() {
    let source_code = r#"
        float64 step_pair(float64 force_val, float64 scale_val) {
            float64 vx = 0.5;
            float64 vy = 1.5;
            vx = vx + force_val * scale_val;
            vy = vy + force_val * scale_val;
            return vx + vy;
        }
        int32 count_primes_guard(int32 prime_val, int32 limit_val) {
            int32 square_prod = 0;
            for (int32 cand = prime_val; cand * cand <= limit_val; cand = cand + 1) {
                square_prod = square_prod + cand * cand;
            }
            return square_prod;
        }
        int32 main() {
            float64 scaled = step_pair(4.0, 0.25);
            int32 guard_sum = count_primes_guard(2, 10);
            return (int32)(scaled * 10.0) + guard_sum;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    // step_pair(4.0, 0.25) = (0.5 + 1.0) + (1.5 + 1.0) = 4.0 -> 40; cand in 2..=3 -> 4 + 9 = 13 -> 53
    assert_eq!(execution_result, Value::I32(53));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let step_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("step_pair"))
        .expect("step_pair function must exist");
    let mul_f64_count = step_fn
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::MulF64 as u8)
        .count();
    assert_eq!(
        mul_f64_count, 1,
        "Local CSE must eliminate duplicate MulF64: {:?}",
        step_fn.instructions
    );

    let guard_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("count_primes_guard"))
        .expect("count_primes_guard function must exist");
    let mul_i32_count = guard_fn
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::MulI32 as u8)
        .count();
    assert_eq!(
        mul_i32_count, 2,
        "Expected only entry + rotated back-edge guard MulI32 (0 in-body duplicates) after CSE: {:?}",
        guard_fn.instructions
    );
}

#[test]
fn test_negative_cse_invalidates_registers_clobbered_by_call_window() {
    let source_code = r#"
        int32 clobber(int32 arg0, int32 arg1) {
            int32 scratch_a = arg0 * 3 + 7;
            int32 scratch_b = arg1 * 5 + 11;
            int32 scratch_c = scratch_a + scratch_b;
            return scratch_c + 1;
        }
        int32 compute(int32 alpha, int32 beta) {
            int32 prod_one = alpha * beta;
            int32 call_res = clobber(alpha + 1, beta + 2);
            int32 prod_two = alpha * beta;
            return prod_one + call_res + prod_two;
        }
        int32 main() {
            return compute(4, 5);
        }
    "#;
    let (_context, execution_result) = compile_and_execute(source_code);
    // alpha=4, beta=5 -> prod_one=20, clobber(5, 7) => a=22, b=46, c=68 => 69, prod_two=20 => 109
    assert_eq!(execution_result, Value::I32(109));
}

#[test]
fn test_positive_tail_call_direct_and_deep_tail_recursion() {
    let source_code = r#"
        int32 sum_tail(int32 remaining, int32 acc) {
            if (remaining <= 0) {
                return acc;
            }
            return sum_tail(remaining - 1, acc + 1);
        }

        int32 main() {
            return sum_tail(5000, 0);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    // Default max stack depth is 1024; 5000 tail calls succeed via frame-reusing TailCallDirect.
    assert_eq!(execution_result, Value::I32(5000));
    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Artifacts must exist");
    let sum_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("sum_tail"))
        .expect("sum_tail function must exist");
    assert!(
        sum_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::TailCallDirect as u8),
        "Expected TailCallDirect lowering in sum_tail: {:?}",
        sum_fn.instructions
    );
}

#[test]
fn test_positive_mul_add_f64_and_get_array_jump_if_false_fusion() {
    let source_code = r#"
        float64 norm_sq(float64 alpha, float64 beta) {
            float64 term_a = alpha * alpha;
            float64 term_b = beta * beta;
            return term_a + term_b + 0.5;
        }

        int32 count_flags(int32 limit) {
            bool[] flags = new bool[8];
            flags[0] = true;
            flags[2] = true;
            flags[5] = true;
            int32 total = 0;
            for (int32 idx = 0; idx < limit; idx = idx + 1) {
                if (flags[idx]) {
                    total = total + 10;
                }
            }
            return total;
        }

        int32 main() {
            float64 squared = norm_sq(3.0, 4.0);
            int32 flagged = count_flags(8);
            return (int32)squared + flagged;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    // 3*3 + 4*4 + 0.5 = 25.5 -> 25 + 30 = 55
    assert_eq!(execution_result, Value::I32(55));
    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Artifacts must exist");
    let norm_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("norm_sq"))
        .expect("norm_sq function must exist");
    assert!(
        norm_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::MulAddF64 as u8),
        "Expected MulAddF64 fusion in norm_sq: {:?}",
        norm_fn.instructions
    );
    let count_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("count_flags"))
        .expect("count_flags function must exist");
    assert!(
        count_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::GetArrayJumpIfFalse as u8),
        "Expected GetArrayJumpIfFalse fusion in count_flags: {:?}",
        count_fn.instructions
    );
}

#[test]
fn test_positive_array_fill_loop_flag_and_bounds_fallback() {
    let source_code = r#"
        int32 fill_sum(int32 limit) {
            bool[] flags = new bool[16];
            for (int32 idx = 1; idx < limit; idx = idx + 1) {
                flags[idx] = true;
            }
            for (int32 mult = 4; mult < limit; mult = mult + 2) {
                flags[mult] = false;
            }
            int32 acc = 0;
            for (int32 check_idx = 0; check_idx < limit; check_idx = check_idx + 1) {
                if (flags[check_idx]) {
                    acc = acc + 1;
                }
            }
            return acc;
        }

        int32 main() {
            // Indices 1..15 = 15 true minus evens 4,6,8,10,12,14 (6 false) = 9
            return fill_sum(16);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(9));
    let artifacts = context
        .emission_artifacts
        .as_ref()
        .expect("Artifacts must exist");
    let fill_fn = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("fill_sum"))
        .expect("fill_sum function must exist");
    assert!(
        fill_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::ForLoopI32 as u8
                && (inst.flags() & 0x20) != 0),
        "Expected FLAG_ARRAY_FILL_LOOP (0x20) on ForLoopI32: {:?}",
        fill_fn.instructions
    );

    // Out-of-bounds loop fallback must trap accurately rather than writing past array end.
    let oob_source = r#"
        int32 main() {
            bool[] flags = new bool[4];
            for (int32 idx = 0; idx < 6; idx = idx + 1) {
                flags[idx] = true;
            }
            return 0;
        }
    "#;
    let compile_opts = CompilationOptions::new().with_source("oob_fill.slx", oob_source);
    let mut comp = CompilationContext::new(compile_opts);
    comp.execute().expect("compilation must succeed");
    let program = comp.emission_artifacts.expect("artifacts").program;
    let rt = RuntimeContext::new(RuntimeOptions::new().with_binary(program))
        .expect("runtime context must build");
    let mut vm = VirtualMachine::new(rt);
    let err = vm
        .run()
        .expect_err("out-of-bounds array fill loop must trap cleanly");
    assert!(
        matches!(err, solix_runtime::RuntimeError::IndexOutOfBounds { .. }),
        "expected IndexOutOfBounds, got {err:?}"
    );
}

#[test]
fn test_fuse_f64_arithmetic_superinstructions() {
    let source_code = r#"
        float64 compute() {
            float64 base_val = 10.5;
            float64 step_val = base_val + 2.5;
            float64 sub_val = step_val - 1.0;
            float64 mul_val = sub_val * 3.0;
            return mul_val;
        }

        int32 main() {
            float64 compute_val = compute();
            if (compute_val == 36.0) {
                return 36;
            }
            return 0;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(36));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let compute_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("compute"))
        .expect("compute function must exist");

    let has_add_f64_imm = compute_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::AddF64Imm as u8);
    let has_sub_f64_imm = compute_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::SubF64Imm as u8);
    let has_mul_f64_imm = compute_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::MulF64Imm as u8);

    assert!(
        has_add_f64_imm,
        "Expected AddF64Imm in compute function bytecode"
    );
    assert!(
        has_sub_f64_imm,
        "Expected SubF64Imm in compute function bytecode"
    );
    assert!(
        has_mul_f64_imm,
        "Expected MulF64Imm in compute function bytecode"
    );
}

#[test]
fn test_fuse_i64_arithmetic_superinstructions() {
    let source_code = r#"
        int64 compute() {
            int64 count_val = 1000;
            int64 stepped_val = count_val + 250;
            return stepped_val;
        }

        int32 main() {
            int64 result_val = compute();
            if (result_val == 1250) {
                return 1250;
            }
            return 0;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(1250));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let compute_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("compute"))
        .expect("compute function must exist");

    let has_add_i64_imm = compute_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::AddI64Imm as u8);
    assert!(
        has_add_i64_imm,
        "Expected AddI64Imm in compute function bytecode"
    );
}

#[test]
fn test_fuse_f64_and_i64_comparison_branches() {
    let source_code = r#"
        int32 main() {
            float64 left_float = 0.0;
            float64 right_float = 5.0;
            while (left_float < right_float) {
                left_float = left_float + 1.0;
            }

            int64 left_int = 100;
            int64 right_int = 200;
            int32 int_result = 0;
            if (left_int < right_int) {
                int_result = 20;
            }

            return (int32)left_float + int_result;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(25));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    let has_jump_if_lt_f64 = main_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::JumpIfLtF64 as u8);
    let has_jump_if_i64_branch = main_func.instructions.iter().any(|inst| {
        inst.raw_opcode() == OpCode::JumpIfLtI64 as u8
            || inst.raw_opcode() == OpCode::JumpIfLteI64 as u8
    });

    assert!(
        has_jump_if_lt_f64,
        "Expected JumpIfLtF64 in main function bytecode"
    );
    assert!(
        has_jump_if_i64_branch,
        "Expected JumpIfLtI64 or JumpIfLteI64 in main function bytecode"
    );
}

#[test]
fn test_fuse_get_array_jump_if_true() {
    let source_code = r#"
        int32 main() {
            bool[] flags = new bool[3];
            flags[1] = true;
            int32 count = 0;
            int32 index_val = 1;
            while (flags[index_val]) {
                count = count + 1;
                flags[index_val] = false;
            }
            return count;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(1));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let main_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("main"))
        .expect("main function must exist");

    let has_get_array_jump_true = main_func
        .instructions
        .iter()
        .any(|inst| inst.raw_opcode() == OpCode::GetArrayJumpIfTrue as u8);
    assert!(
        has_get_array_jump_true,
        "Expected GetArrayJumpIfTrue in main function bytecode"
    );
}

#[test]
fn test_specialize_primitive_field_access() {
    let source_code = r#"
        class Particle {
            int32 id;
            float64 mass;

            Particle(int32 particle_id, float64 particle_mass) {
                this.id = particle_id;
                this.mass = particle_mass;
            }

            int32 get_id() {
                return this.id;
            }

            float64 get_mass() {
                return this.mass;
            }
        }

        int32 main() {
            Particle particle = new Particle(42, 12.5);
            int32 retrieved_id = particle.get_id();
            float64 retrieved_mass = particle.get_mass();
            if (retrieved_mass > 10.0) {
                return retrieved_id;
            }
            return 0;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(42));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let has_specialized_field_opcode = artifacts.program.functions.iter().any(|func| {
        func.instructions.iter().any(|inst| {
            let raw = inst.raw_opcode();
            raw == OpCode::GetFieldI32 as u8
                || raw == OpCode::GetFieldF64 as u8
                || raw == OpCode::SetFieldI32 as u8
                || raw == OpCode::SetFieldF64 as u8
        })
    });

    assert!(
        has_specialized_field_opcode,
        "Expected specialized primitive field opcode in compiled program"
    );
}

#[test]
fn test_escape_analysis_instruction_read_write_coverage() {
    let mut candidate_registers = HashSet::new();
    candidate_registers.insert(5u16);
    candidate_registers.insert(6u16);

    // 1. Fused ALU Immediate Superinstructions: write dst, read src1
    let add_f64_inst = Instruction::format_a(OpCode::AddF64Imm, 0, 10, 5, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&add_f64_inst),
        Some(10)
    );
    assert!(escape_analysis::instruction_writes_reg(&add_f64_inst, 10));
    assert!(escape_analysis::instruction_reads_reg(&add_f64_inst, 5));
    assert!(!escape_analysis::instruction_reads_reg(&add_f64_inst, 10));

    let sub_f64_inst = Instruction::format_a(OpCode::SubF64Imm, 0, 11, 5, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&sub_f64_inst),
        Some(11)
    );
    assert!(escape_analysis::instruction_reads_reg(&sub_f64_inst, 5));

    let mul_f64_inst = Instruction::format_a(OpCode::MulF64Imm, 0, 12, 5, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&mul_f64_inst),
        Some(12)
    );
    assert!(escape_analysis::instruction_reads_reg(&mul_f64_inst, 5));

    let add_i64_inst = Instruction::format_a(OpCode::AddI64Imm, 0, 13, 6, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&add_i64_inst),
        Some(13)
    );
    assert!(escape_analysis::instruction_reads_reg(&add_i64_inst, 6));

    // 2. Fused Branch Superinstructions: read dst and src1
    let jump_lt_f64_inst = Instruction::format_a(OpCode::JumpIfLtF64, 0, 5, 6, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&jump_lt_f64_inst),
        None
    );
    assert!(escape_analysis::instruction_reads_reg(&jump_lt_f64_inst, 5));
    assert!(escape_analysis::instruction_reads_reg(&jump_lt_f64_inst, 6));

    let jump_lte_f64_inst = Instruction::format_a(OpCode::JumpIfLteF64, 0, 5, 7, 0);
    assert!(escape_analysis::instruction_reads_reg(
        &jump_lte_f64_inst,
        5
    ));
    assert!(escape_analysis::instruction_reads_reg(
        &jump_lte_f64_inst,
        7
    ));

    let jump_lt_i64_inst = Instruction::format_a(OpCode::JumpIfLtI64, 0, 6, 8, 0);
    assert!(escape_analysis::instruction_reads_reg(&jump_lt_i64_inst, 6));
    assert!(escape_analysis::instruction_reads_reg(&jump_lt_i64_inst, 8));

    let jump_lte_i64_inst = Instruction::format_a(OpCode::JumpIfLteI64, 0, 6, 8, 0);
    assert!(escape_analysis::instruction_reads_reg(
        &jump_lte_i64_inst,
        6
    ));
    assert!(escape_analysis::instruction_reads_reg(
        &jump_lte_i64_inst,
        8
    ));

    let array_jump_inst = Instruction::format_a(OpCode::GetArrayJumpIfTrue, 0, 5, 6, 0);
    assert!(escape_analysis::instruction_reads_reg(&array_jump_inst, 5));
    assert!(escape_analysis::instruction_reads_reg(&array_jump_inst, 6));

    // 3. Field Superinstructions:
    // GetFieldI32/F64: write dst, read src1 (object)
    let get_field_i32_inst = Instruction::format_a(OpCode::GetFieldI32, 0, 20, 5, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&get_field_i32_inst),
        Some(20)
    );
    assert!(escape_analysis::instruction_reads_reg(
        &get_field_i32_inst,
        5
    ));

    let get_field_f64_inst = Instruction::format_a(OpCode::GetFieldF64, 0, 21, 5, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&get_field_f64_inst),
        Some(21)
    );
    assert!(escape_analysis::instruction_reads_reg(
        &get_field_f64_inst,
        5
    ));

    // SetFieldI32/F64: read dst (val) and src1 (object)
    let set_field_i32_inst = Instruction::format_a(OpCode::SetFieldI32, 0, 6, 5, 0);
    assert_eq!(
        escape_analysis::instruction_write_dst(&set_field_i32_inst),
        None
    );
    assert!(escape_analysis::instruction_reads_reg(
        &set_field_i32_inst,
        6
    ));
    assert!(escape_analysis::instruction_reads_reg(
        &set_field_i32_inst,
        5
    ));

    let set_field_f64_inst = Instruction::format_a(OpCode::SetFieldF64, 0, 7, 5, 0);
    assert!(escape_analysis::instruction_reads_reg(
        &set_field_f64_inst,
        7
    ));
    assert!(escape_analysis::instruction_reads_reg(
        &set_field_f64_inst,
        5
    ));

    // 4. Quickened Virtual Call: CallVirtualDirect
    let call_direct_inst = Instruction::format_call(OpCode::CallVirtualDirect, 25, 42, 5, 2);
    assert_eq!(
        escape_analysis::instruction_write_dst(&call_direct_inst),
        Some(25)
    );
    assert!(escape_analysis::instruction_reads_reg(&call_direct_inst, 5));
    assert!(escape_analysis::instruction_reads_reg(&call_direct_inst, 6));
    assert!(!escape_analysis::instruction_reads_reg(
        &call_direct_inst,
        7
    ));

    // 5. Escape Category Classifications
    let escape_return = Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0);
    assert_eq!(
        escape_analysis::evaluate_instruction_escape(&escape_return, &candidate_registers),
        Some(EscapeCategory::GlobalEscape)
    );

    let escape_throw = Instruction::format_a(OpCode::Throw, 0, 6, 0, 0);
    assert_eq!(
        escape_analysis::evaluate_instruction_escape(&escape_throw, &candidate_registers),
        Some(EscapeCategory::GlobalEscape)
    );

    let escape_set_field = Instruction::format_a(OpCode::SetField, 0, 5, 9, 0);
    assert_eq!(
        escape_analysis::evaluate_instruction_escape(&escape_set_field, &candidate_registers),
        Some(EscapeCategory::GlobalEscape)
    );

    let escape_set_field_i32 = Instruction::format_a(OpCode::SetFieldI32, 0, 5, 9, 0);
    assert_eq!(
        escape_analysis::evaluate_instruction_escape(&escape_set_field_i32, &candidate_registers),
        Some(EscapeCategory::GlobalEscape)
    );

    let escape_set_array = Instruction::format_a(OpCode::SetArray, 0, 9, 10, 5);
    assert_eq!(
        escape_analysis::evaluate_instruction_escape(&escape_set_array, &candidate_registers),
        Some(EscapeCategory::GlobalEscape)
    );

    let escape_call_direct = Instruction::format_call(OpCode::CallVirtualDirect, 30, 100, 5, 1);
    assert_eq!(
        escape_analysis::evaluate_instruction_escape(&escape_call_direct, &candidate_registers),
        Some(EscapeCategory::GlobalEscape)
    );
}

#[test]
fn test_optimizer_relocation_exactness_with_dead_code_and_fused_superinstructions() {
    let source_code = r#"
        class SpecialError extends Exception {}

        class RelocationRunner {
            public static int32 run_test(int32 mode_selector, int32 input_value) {
                int32 computation_result = 0;
                try {
                    // Dead branch and calculation for dead-code elimination
                    int32 unused_calculation = input_value + 100;
                    if (false) {
                        int32 dead_result = 999;
                        computation_result = dead_result;
                    }
                    // Fusable superinstruction calculation: input_value + 1
                    int32 stepped_value = input_value + 1;
                    if (mode_selector == 1) {
                        throw new SpecialError();
                    }
                    computation_result = stepped_value * 2;
                } catch (SpecialError captured_error) {
                    computation_result = 42;
                }
                return computation_result;
            }
        }

        int32 main() {
            int32 normal_path_result = RelocationRunner::run_test(0, 10);
            int32 error_path_result = RelocationRunner::run_test(1, 10);

            if (normal_path_result == 22 && error_path_result == 42) {
                return 0;
            }
            return 1;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(0));

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let runner_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("run_test"))
        .expect("run_test function must exist");

    assert!(
        !runner_func.exception_handlers.is_empty(),
        "Exception handler table must not be empty after optimization"
    );

    for handler in &runner_func.exception_handlers {
        assert!(
            handler.try_start_pc < handler.try_end_pc,
            "try_start_pc ({}) must precede try_end_pc ({})",
            handler.try_start_pc,
            handler.try_end_pc
        );
        assert!(
            (handler.try_end_pc as usize) <= runner_func.instructions.len(),
            "try_end_pc must be within instruction stream length"
        );
        assert!(
            (handler.handler_pc as usize) < runner_func.instructions.len(),
            "handler_pc must point inside instruction stream"
        );
    }
}

#[test]
fn test_escape_analysis_conditional_alias_overwrite_before_return() {
    let source_code = r#"
        public class Point {
            public int32 x;
            public int32 y;

            public Point(int32 x_val, int32 y_val) {
                this.x = x_val;
                this.y = y_val;
            }
        }

        Point choose_point(bool should_override) {
            Point first_point = new Point(10, 20);
            Point selected_point = first_point;
            if (should_override) {
                selected_point = new Point(30, 40);
            }
            return selected_point;
        }

        int32 main() {
            Point default_pt = choose_point(false);
            Point override_pt = choose_point(true);
            return (default_pt.x * 1000) + override_pt.y;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(
        execution_result,
        Value::I32(10_040),
        "Returning conditionally overwritten alias must preserve the un-overwritten branch allocation"
    );

    let artifacts = context.emission_artifacts.as_ref().unwrap();
    let choose_func = artifacts
        .program
        .functions
        .iter()
        .find(|func| func.symbol.contains("choose_point"))
        .expect("choose_point function must exist");
    let alloc_count = choose_func
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::AllocObject as u8)
        .count();
    assert_eq!(
        alloc_count, 2,
        "Both candidate allocations in choose_point must remain heap-allocated"
    );

    let escape_summaries =
        escape_analysis::EscapeFunctionSummaries::from_functions(&artifacts.program.functions);
    let categories = escape_analysis::classify_allocations(
        choose_func,
        &artifacts.program.classes,
        &escape_summaries,
    );
    assert!(
        categories
            .values()
            .all(|&(_reg, cat)| cat == EscapeCategory::GlobalEscape),
        "All allocations reachable via conditional alias merge before return must classify as GlobalEscape: {categories:?}"
    );
}

#[test]
fn test_escape_analysis_sra_conditional_alias_overwrite_before_field_read() {
    let source_code = r#"
        public class BoxedPair {
            public int32 x;
            public int32 y;

            public BoxedPair(int32 x_val, int32 y_val) {
                this.x = x_val;
                this.y = y_val;
            }
        }

        int32 read_selected(bool should_override) {
            BoxedPair first_pair = new BoxedPair(11, 22);
            BoxedPair second_pair = new BoxedPair(33, 44);
            BoxedPair selected_pair = first_pair;
            if (should_override) {
                selected_pair = second_pair;
            }
            return selected_pair.x + selected_pair.y;
        }

        int32 main() {
            int32 first_sum = read_selected(false);
            int32 second_sum = read_selected(true);
            return (first_sum * 100) + second_sum;
        }
    "#;
    let (_context, execution_result) = compile_and_execute(source_code);
    assert_eq!(
        execution_result,
        Value::I32(3_377),
        "SRA must not scalar-replace an allocation whose alias is conditionally overwritten before field reads"
    );

    // Also test synthetic CFG where linear forward scan would falsely assume alias safety
    let mut cfg_func = solix_common::bytecode::CompiledFunction::new("cfg_alias_join", 1, 0, 8);
    cfg_func.instructions = vec![
        Instruction::format_a(OpCode::AllocObject, 0, 1, 0, 16), // r1 = first (non-escaping)
        Instruction::format_a(OpCode::LoadI32, 0, 2, 10, 0),
        Instruction::format_a(OpCode::Mov, 0, 3, 1, 0), // r3 = r1 (selected = first)
        Instruction::format_c(OpCode::JumpIfFalse, 0, 0, 3), // if !param -> merge (pc 6)
        Instruction::format_a(OpCode::AllocObject, 0, 4, 0, 16), // r4 = second
        Instruction::format_a(OpCode::Mov, 0, 3, 4, 0), // r3 = r4 (linear overwrite!)
        Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0), // return r3 (join!)
    ];
    let class_desc = solix_common::bytecode::CompiledClass {
        symbol: "Box".to_string(),
        vtable_id: 0,
        base_vtable_id: None,
        instance_size: 16,
        reference_field_offsets: Vec::new(),
        weak_field_offsets: Vec::new(),
        vtable: Vec::new(),
        itable: Vec::new(),
        destructor_id: None,
        field_types: Vec::new(),
        field_names: Vec::new(),
        attr_flags: 0,
    };
    let cfg_summaries =
        escape_analysis::EscapeFunctionSummaries::from_functions(&[cfg_func.clone()]);
    let categories =
        escape_analysis::classify_allocations(&cfg_func, &[class_desc], &cfg_summaries);
    assert_eq!(
        categories.get(&0).map(|&(_reg, cat)| cat),
        Some(EscapeCategory::GlobalEscape),
        "First allocation must be marked GlobalEscape when conditional branch preserves alias across join"
    );
}

#[test]
fn test_relocate_jump_instruction_guards_range_and_optimizer_emits_error() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction};
    use solix_common::diagnostics::EmissionError;
    use solix_compilation::CompilationDiagnostic;
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::{
        BytecodeOptimizerPhase, relocate_jump_instruction,
    };
    use solix_compilation::phases::phase::CompilationPhase;

    // 1. Direct boundary checks for Format-A 16-bit signed relative branches
    let fmt_a_branch = Instruction::format_a(OpCode::JumpIfLtI32, 0, 0, 1, 1);
    assert!(relocate_jump_instruction(fmt_a_branch, 0, 32_767).is_ok());
    assert!(relocate_jump_instruction(fmt_a_branch, 32_768, 0).is_ok());
    assert!(matches!(
        relocate_jump_instruction(fmt_a_branch, 0, 32_768),
        Err(EmissionError::JumpOffsetOverflow { offset: 32_768 })
    ));
    assert!(matches!(
        relocate_jump_instruction(fmt_a_branch, 32_769, 0),
        Err(EmissionError::JumpOffsetOverflow { offset: -32_769 })
    ));

    // Format-C 32-bit branch accommodates > i16::MAX without error
    let fmt_c_branch = Instruction::format_c(OpCode::Jump, 0, 0, 1);
    let relocated_c = relocate_jump_instruction(fmt_c_branch, 0, 40_000)
        .expect("Format-C Jump must encode offsets beyond i16::MAX");
    assert_eq!(relocated_c.jump_offset(), 40_000);

    // 2. Full BytecodeOptimizerPhase returns clean EmissionError instead of silent wrapping
    let mut huge_func = CompiledFunction::new("huge_branch", 0, 0, 4);
    huge_func.instructions.reserve(32_776);
    let mut leaf_helper = CompiledFunction::new("leaf_add", 0, 1, 3);
    leaf_helper
        .instructions
        .push(Instruction::format_b_signed(OpCode::LoadI32, 0, 2, 7));
    leaf_helper
        .instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 1, 0, 2));
    leaf_helper
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0));

    // Caller has JumpIfLtI32 at PC 0 -> PC 32_767 (+32_767) and a CallDirect leaf_add inside [1..32_767];
    // inlining leaf_add expands the span past +32_767 so relocate_jump_instruction must error cleanly.
    huge_func
        .instructions
        .push(Instruction::format_a(OpCode::JumpIfLtI32, 0, 0, 1, 32_767));
    huge_func
        .instructions
        .push(Instruction::format_call(OpCode::CallDirect, 2, 1, 3, 1));
    huge_func.instructions.resize(
        32_768,
        Instruction::format_a(OpCode::SetFieldI32, 0, 0, 1, 8),
    );
    huge_func
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));

    let mut program = BinaryProgram::new();
    program.functions.push(huge_func);
    program.functions.push(leaf_helper);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(16));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });

    let opt_result = BytecodeOptimizerPhase::new().run(&mut context);
    assert!(
        matches!(
            opt_result.as_ref().map_err(Vec::as_slice),
            Err([CompilationDiagnostic::Emit(
                EmissionError::JumpOffsetOverflow { .. }
            )])
        ),
        "BytecodeOptimizerPhase must return EmissionError::JumpOffsetOverflow when inlining overflows Format-A branch: {opt_result:?}"
    );
}

#[test]
fn test_arc_elision_respects_call_virtual_direct_external_jumps_and_try_throws() {
    use solix_common::bytecode::CompiledFunction;
    use solix_compilation::phases::optimizer::escape_analysis::apply_arc_elision;

    // 1. CallVirtualDirect between IncRef and DecRef must NOT be elided.
    let mut func_call = CompiledFunction::new("arc_call_virtual_direct".to_string(), 0, 8, 0);
    func_call.instructions = vec![
        Instruction::format_a(OpCode::IncRef, 1, 0, 0, 0),
        Instruction::format_call(OpCode::CallVirtualDirect, 2, 0, 0, 1),
        Instruction::format_a(OpCode::DecRef, 1, 0, 0, 0),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];
    assert_eq!(apply_arc_elision(&mut func_call), 0);

    // 2. External jump landing directly on DecRef must NOT be elided.
    let mut func_jump = CompiledFunction::new("arc_external_jump_to_decref".to_string(), 0, 8, 0);
    func_jump.instructions = vec![
        Instruction::format_b(OpCode::JumpIfFalse, 0, 0, 2), // jumps to pc 3 (DecRef)
        Instruction::format_a(OpCode::IncRef, 1, 0, 0, 0),
        Instruction::format_a(OpCode::Nop, 0, 0, 0, 0),
        Instruction::format_a(OpCode::DecRef, 1, 0, 0, 0),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];
    assert_eq!(apply_arc_elision(&mut func_jump), 0);

    // 3. Throwing op (GetArray) inside a try region between IncRef and DecRef must NOT be elided.
    let mut func_try = CompiledFunction::new("arc_try_throwing_op".to_string(), 0, 8, 0);
    func_try.instructions = vec![
        Instruction::format_a(OpCode::IncRef, 1, 0, 0, 0),
        Instruction::format_a(OpCode::GetArray, 3, 2, 0, 0),
        Instruction::format_a(OpCode::DecRef, 1, 0, 0, 0),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];
    func_try
        .exception_handlers
        .push(solix_common::bytecode::ExceptionHandlerEntry {
            try_start_pc: 0,
            try_end_pc: 3,
            handler_pc: 3,
            finally_pc: None,
            catch_reg: 4,
            catch_type_symbol: None,
            try_ref_regs: vec![1],
        });
    assert_eq!(apply_arc_elision(&mut func_try), 0);
}

#[test]
fn test_elide_borrowed_local_arc_ops_respects_mov_escapes_and_unrelated_incref() {
    use solix_common::bytecode::CompiledFunction;
    use solix_compilation::phases::optimizer::bytecode_optimizer::elide_borrowed_local_arc_ops;

    // 1. `Mov r3, r1` escapes candidate `r1` so `IncRef r1` / `DecRef r1` must NOT be elided.
    let mut mov_escape_fn = CompiledFunction::new("mov_escape".to_string(), 0, 0, 5);
    mov_escape_fn.reference_registers = vec![0, 1, 3];
    mov_escape_fn.instructions = vec![
        Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16), // r0 = owner
        Instruction::format_a(OpCode::Mov, 0, 1, 0, 0),          // r1 = alias of r0
        Instruction::format_a(OpCode::IncRef, 0, 1, 0, 0),
        Instruction::format_a(OpCode::Mov, 0, 3, 1, 0), // r3 = r1 (escapes!)
        Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
        Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
        Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
    ];

    // 2. `IncRef r0` separated by `LoadI32` (or paired with `IncRef r1` after `Mov r1, r0`)
    // must NOT be Nop'd when eliding `r1`.
    let mut unrelated_incref_fn = CompiledFunction::new("unrelated_incref".to_string(), 0, 0, 4);
    unrelated_incref_fn.reference_registers = vec![0, 1];
    unrelated_incref_fn.instructions = vec![
        Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16), // r0 = owner
        Instruction::format_a(OpCode::IncRef, 0, 0, 0, 0),       // unrelated IncRef r0
        Instruction::format_b(OpCode::LoadI32, 0, 2, 1),         // intervening op
        Instruction::format_a(OpCode::Mov, 0, 1, 0, 0),          // r1 = r0
        Instruction::format_a(OpCode::IncRef, 0, 1, 0, 0),       // r1's own IncRef
        Instruction::format_a(OpCode::DecRef, 0, 1, 0, 0),
        Instruction::format_a(OpCode::DecRef, 0, 0, 0, 0),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];

    elide_borrowed_local_arc_ops(&mut mov_escape_fn);
    elide_borrowed_local_arc_ops(&mut unrelated_incref_fn);

    assert!(
        mov_escape_fn
            .instructions
            .iter()
            .any(|i| i.raw_opcode() == OpCode::IncRef as u8 && i.dst() == 1),
        "Mov r3, r1 must prevent eliding IncRef r1"
    );
    assert!(
        unrelated_incref_fn
            .instructions
            .iter()
            .any(|i| i.raw_opcode() == OpCode::IncRef as u8 && i.dst() == 0),
        "unrelated IncRef r0 must be preserved when r1 has its own IncRef or intervening op"
    );
}

#[test]
fn test_leaf_ctor_param_mutation_and_binary_rec_arg1_zero_skipped() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    // 1. Leaf constructor that overwrites param r1 (`LoadI32 r1, 99`) must NOT be leaf-inlined.
    let mut ctor_fn = CompiledFunction::new("Pair::Pair".to_string(), 0, 2, 3);
    ctor_fn.instructions = vec![
        Instruction::format_b(OpCode::LoadI32, 0, 1, 99), // mutates param r1!
        Instruction::format_a(OpCode::SetFieldI32, 0, 1, 0, 8),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];
    let mut caller_fn = CompiledFunction::new("Main::caller".to_string(), 0, 0, 4);
    caller_fn.instructions = vec![
        Instruction::format_a(OpCode::AllocObject, 0, 0, 0, 16),
        Instruction::format_b(OpCode::LoadI32, 0, 1, 7),
        Instruction::format_call(OpCode::CallDirect, 2, 0, 0, 2),
        Instruction::format_a(OpCode::ReturnValue, 0, 1, 0, 0),
    ];

    // 2. Binary additive self-recursion where sub1 writes r0 (`arg1 == 0`) must NOT be transformed.
    let mut fib_bad = CompiledFunction::new("Main::fib_bad".to_string(), 0, 1, 5);
    fib_bad.instructions = vec![
        Instruction::format_a(OpCode::JumpIfI32Imm, 4, 0, 0, 2),
        Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
        Instruction::format_a(OpCode::SubI32Imm, 0, 0, 0, 1), // arg1 == 0 overwrites r0!
        Instruction::format_call(OpCode::CallDirect, 1, 2, 0, 1),
        Instruction::format_a(OpCode::SubI32Imm, 0, 2, 0, 2),
        Instruction::format_call(OpCode::CallDirect, 3, 2, 2, 1),
        Instruction::format_a(OpCode::AddI32, 0, 4, 1, 3),
        Instruction::format_a(OpCode::ReturnValue, 0, 4, 0, 0),
    ];

    let mut program = BinaryProgram::new();
    program.functions.push(ctor_fn);
    program.functions.push(caller_fn);
    program.functions.push(fib_bad);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(16));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut context)
        .expect("optimizer must succeed");

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    // The post-link bytecode inliner copies mutated parameters to fresh registers,
    // so if `"Pair::Pair"` is inlined it must never overwrite the caller's `r1` (7).
    assert!(
        !funcs[1].instructions.iter().any(|i| {
            i.raw_opcode() == OpCode::LoadI32 as u8 && i.dst() == 1 && i.imm32() == 99
        }),
        "inlining a callee that mutates param r1 must not clobber caller r1: {:?}",
        funcs[1].instructions
    );
    assert!(
        funcs[2]
            .instructions
            .iter()
            .any(|i| i.raw_opcode() == OpCode::CallDirect as u8),
        "binary recursion with arg1 == 0 must not be transformed into iterative loop"
    );
}

#[test]
fn test_escape_analysis_sra_loop_with_disjoint_exception_handler() {
    use solix_common::bytecode::{CompiledClass, CompiledFunction, ExceptionHandlerEntry};
    use solix_compilation::phases::optimizer::escape_analysis::{
        EscapeFunctionSummaries, apply_scalar_replacement,
    };

    let point_class = CompiledClass::new("Point".to_string(), 1, None, 16);

    // Func 0: Point::@ctor(this=r0, x=r1, y=r2)
    let mut ctor_fn = CompiledFunction::new("Point::@ctor".to_string(), 1, 3, 3);
    ctor_fn.reference_registers = vec![0];
    ctor_fn.instructions = vec![
        Instruction::format_a(OpCode::SetFieldI32, 0, 1, 0, 8),
        Instruction::format_a(OpCode::SetFieldI32, 0, 2, 0, 12),
        Instruction::format_a(OpCode::Return, 0, 0, 0, 0),
    ];

    // Func 1: loop allocating Point(i, 1) at PC 2..9, followed by a disjoint try/catch at PC 10..12.
    let mut loop_fn = CompiledFunction::new("Main::loop_alloc".to_string(), 0, 0, 8);
    loop_fn.reference_registers = vec![2];
    loop_fn.instructions = vec![
        Instruction::format_b(OpCode::LoadI32, 0, 0, 0), // 0: sum = 0
        Instruction::format_b(OpCode::LoadI32, 0, 1, 10), // 1: i = 10
        Instruction::format_a(OpCode::AllocObject, 0, 2, 1, 16), // 2: r2 = new Point
        Instruction::format_a(OpCode::Mov, 0, 3, 2, 0),  // 3: arg0 = r2
        Instruction::format_a(OpCode::Mov, 0, 4, 1, 0),  // 4: arg1 = i
        Instruction::format_b(OpCode::LoadI32, 0, 5, 1), // 5: arg2 = 1
        Instruction::format_call(OpCode::CallDirect, 6, 0, 3, 3), // 6: Point::@ctor
        Instruction::format_a(OpCode::GetFieldI32, 0, 7, 2, 12), // 7: r7 = p.y
        Instruction::format_a(OpCode::AddI32, 0, 0, 0, 7), // 8: sum += r7
        Instruction::format_a(OpCode::SubI32Imm, 0, 1, 1, 1), // 9: i -= 1
        Instruction::format_c(OpCode::JumpIfTrue, 0, 1, -8), // 10: loop back to PC 2
        // Disjoint try/catch region at PC 11..13
        Instruction::format_b(OpCode::LoadI32, 0, 7, 0), // 11
        Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0), // 12
    ];
    loop_fn.exception_handlers.push(ExceptionHandlerEntry {
        try_start_pc: 11,
        try_end_pc: 13,
        handler_pc: 12,
        finally_pc: None,
        catch_reg: 7,
        catch_type_symbol: None,
        try_ref_regs: Vec::new(),
    });

    let funcs = vec![ctor_fn, loop_fn];
    let summaries = EscapeFunctionSummaries::from_functions(&funcs);
    let mut target_fn = funcs[1].clone();
    let replaced = apply_scalar_replacement(&mut target_fn, &[point_class], &summaries);
    assert_eq!(
        replaced, 1,
        "disjoint exception handler outside loop must not block SRA"
    );
    assert!(
        !target_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::AllocObject as u8),
        "AllocObject inside loop must be scalar-replaced"
    );
}

#[test]
fn test_group1_type_aware_and_constant_cast_folding() {
    let source_code = r#"
        enum Color {
            Red = 1,
            Green = 2,
            Blue = 3
        }

        class Checker<T> {
            public bool is_null(T val) {
                return val == null;
            }
            public bool is_str(T val) {
                return val instanceof string;
            }
        }

        int32 enum_to_i32(Color color_val) {
            return (int32)color_val;
        }

        int32 while_true_fold(int32 limit) {
            int32 acc = 0;
            while (true) {
                acc = acc + 1;
                if (acc >= limit) {
                    return acc;
                }
            }
            return acc;
        }

        int32 main() {
            Checker<int32> checker = new Checker<int32>();
            if (checker.is_null(5)) {
                return -1;
            }
            if (checker.is_str(5)) {
                return -2;
            }
            int32 folded_sum = (100 + 42) - 25;
            return enum_to_i32(Color::Green) + while_true_fold(3) + folded_sum;
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(122));

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    let is_null_fn = funcs
        .iter()
        .find(|func| func.symbol.contains("Checker<int32>::is_null"))
        .expect("Checker<int32>::is_null must exist");
    assert!(
        !is_null_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::EqRef as u8),
        "monomorphized primitive T == null must not emit EqRef"
    );
    let is_str_fn = funcs
        .iter()
        .find(|func| func.symbol.contains("Checker<int32>::is_str"))
        .expect("Checker<int32>::is_str must exist");
    assert!(
        !is_str_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::Instanceof as u8),
        "monomorphized primitive T instanceof string must not emit Instanceof"
    );
    let enum_fn = funcs
        .iter()
        .find(|func| func.symbol.contains("enum_to_i32"))
        .expect("enum_to_i32 must exist");
    assert!(
        !enum_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::CastCheck as u8),
        "enum-to-int32 cast must not emit CastCheck"
    );
    let while_fn = funcs
        .iter()
        .find(|func| func.symbol.contains("while_true_fold"))
        .expect("while_true_fold must exist");
    assert!(
        !while_fn.instructions.iter().any(|inst| matches!(
            OpCode::from_raw_u8(inst.raw_opcode()),
            Some(OpCode::LoadBool)
        )),
        "while (true) condition must be constant-folded away"
    );
}

#[test]
fn test_group2_redundant_load_elimination_and_call_arg_coalescing() {
    let source_code = r#"
        public class VecLike {
            public float64 x;
            public float64 y;
            public VecLike(float64 x, float64 y) {
                this.x = x;
                this.y = y;
            }
        }

        float64 use_pair(float64 a, float64 b) {
            return a + b;
        }

        float64 sum_repeated_fields(VecLike vec) {
            float64 s1 = vec.x + vec.y;
            float64 s2 = vec.x + vec.y;
            return s1 + s2 + use_pair(vec.x, vec.y);
        }

        int32 main() {
            VecLike v = new VecLike(3.0, 4.0);
            return (int32)sum_repeated_fields(v);
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(21));

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    let target_fn = funcs
        .iter()
        .find(|func| func.symbol.contains("sum_repeated_fields"))
        .expect("sum_repeated_fields must exist");
    let field_loads = target_fn
        .instructions
        .iter()
        .filter(|inst| {
            matches!(
                OpCode::from_raw_u8(inst.raw_opcode()),
                Some(OpCode::GetField | OpCode::GetFieldF64)
            )
        })
        .count();
    assert!(
        field_loads <= 3,
        "RLE must eliminate duplicate reads of vec.x and vec.y (down from 6 loads; got {field_loads}): {:?}",
        target_fn.instructions
    );
}

#[test]
fn test_group3_readonly_static_hoisted_across_calls_and_fused() {
    let source_code = r#"
        class Cfg {
            public static int32 LIMIT = 10;
        }

        int32 work(int32 idx) {
            return idx * 2;
        }

        int32 sum_to_limit() {
            int32 acc = 0;
            for (int32 i = 0; i < Cfg::LIMIT; i = i + 1) {
                acc = acc + work(i);
            }
            return acc;
        }

        int32 main() {
            return sum_to_limit();
        }
    "#;
    let (context, execution_result) = compile_and_execute(source_code);
    assert_eq!(execution_result, Value::I32(90));

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    let sum_fn = funcs
        .iter()
        .find(|func| func.symbol.contains("sum_to_limit"))
        .expect("sum_to_limit must exist");
    assert!(
        sum_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::ForLoopI32 as u8),
        "readonly static loop bound must hoist and fuse into ForLoopI32: {:?}",
        sum_fn.instructions
    );
}

#[test]
fn test_group4_bytecode_inliner_inlines_multi_return_and_leaf_virtual_direct() {
    let source_code = r#"
        public class BoxCounter {
            public int32 count;
            public BoxCounter(int32 count) {
                this.count = count;
            }
            public int32 size() {
                return this.count;
            }
        }

        int32 floor_like(float64 value) {
            int32 truncated = (int32)value;
            if (value < 0.0 && (float64)truncated != value) {
                return truncated - 1;
            }
            return truncated;
        }

        int32 compute(BoxCounter counter, float64 raw) {
            return counter.size() + floor_like(raw);
        }

        int32 main() {
            BoxCounter counter = new BoxCounter(10);
            return compute(counter, -2.3);
        }
    "#;
    let options = CompilationOptions::new()
        .with_source("test_group4.slx", source_code)
        .with_inline_threshold(16);
    let mut context = CompilationContext::new(options);
    context.execute().expect("compile test_group4");
    let runtime_ctx = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(context.emission_artifacts.as_ref().unwrap().program.clone()),
    )
    .expect("runtime ctx");
    let mut vm = VirtualMachine::new(runtime_ctx);
    let execution_result = vm.run().expect("execute test_group4");
    assert_eq!(execution_result, Value::I32(7));

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    let compute_fn = funcs
        .iter()
        .find(|func| func.symbol.contains("compute"))
        .expect("compute must exist");
    let remaining_calls = compute_fn
        .instructions
        .iter()
        .filter(|inst| {
            matches!(
                OpCode::from_raw_u8(inst.raw_opcode()),
                Some(OpCode::CallDirect | OpCode::CallVirtualDirect)
            )
        })
        .count();
    assert_eq!(
        remaining_calls, 0,
        "bytecode inliner must inline both leaf virtual size() and multi-return floor_like(): {:?}",
        compute_fn.instructions
    );
}

#[test]
fn test_group5_inlined_center_vec_is_scalar_replaced() {
    let source_code = r#"
        public class Vec3Pod {
            public float64 x;
            public float64 y;
            public float64 z;
            public Vec3Pod(float64 x, float64 y, float64 z) {
                this.x = x;
                this.y = y;
                this.z = z;
            }
        }

        public class BoxPod {
            public float64 px;
            public float64 py;
            public float64 pz;
            public BoxPod(float64 px, float64 py, float64 pz) {
                this.px = px;
                this.py = py;
                this.pz = pz;
            }
            public Vec3Pod center() {
                return new Vec3Pod(this.px + 8.0, this.py + 64.0, this.pz + 8.0);
            }
        }

        float64 dist_xz(BoxPod b) {
            Vec3Pod c = b.center();
            return c.x + c.z;
        }

        int32 main() {
            BoxPod b = new BoxPod(2.0, 0.0, 4.0);
            return (int32)dist_xz(b);
        }
    "#;
    let options = CompilationOptions::new()
        .with_source("test_group5.slx", source_code)
        .with_inline_threshold(16);
    let mut context = CompilationContext::new(options);
    context.execute().expect("compile test_group5");
    let program = &context.emission_artifacts.as_ref().unwrap().program;
    let runtime_ctx =
        RuntimeContext::new(RuntimeOptions::new().with_binary(program.clone())).expect("rt ctx");
    let mut vm = VirtualMachine::new(runtime_ctx);
    assert_eq!(vm.run().expect("run test_group5"), Value::I32(22));

    let dist_fn = program
        .functions
        .iter()
        .find(|func| func.symbol.contains("dist_xz"))
        .expect("dist_xz must exist");
    assert!(
        !dist_fn
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::AllocObject as u8),
        "inlined non-escaping Vec3Pod must be scalar-replaced by bytecode_sroa: {:?}",
        dist_fn.instructions
    );
}

#[test]
fn test_rle_survives_temp_register_reuse_and_invalidates_on_store_or_call() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    // 1. Positive: mirror Chunks::render:0018..0032 where r2 is clobbered between
    //    repeated GET_FIELD loads of r0.offset:40 with no intervening store or call.
    let mut reuse_fn = CompiledFunction::new("rle_reuse_ok".to_string(), 0, 1, 8);
    reuse_fn.instructions = vec![
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40), // load #1 -> should promote
        Instruction::format_a(OpCode::GetFieldF64, 0, 3, 2, 8),
        Instruction::format_a(OpCode::AddF64, 0, 2, 3, 3), // clobbers r2!
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40), // reload #2 -> eliminated
        Instruction::format_a(OpCode::GetFieldF64, 0, 4, 2, 12),
        Instruction::format_a(OpCode::AddF64, 0, 2, 4, 4), // clobbers r2!
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40), // reload #3 -> eliminated
        Instruction::format_a(OpCode::GetFieldF64, 0, 5, 2, 16),
        Instruction::format_a(OpCode::AddF64, 0, 6, 3, 4),
        Instruction::format_a(OpCode::AddF64, 0, 7, 6, 5),
        Instruction::format_a(OpCode::ReturnValue, 0, 7, 0, 0),
    ];

    // 2. Negative: aliasing SetField to offset:40 on another object (r1) between loads
    //    MUST invalidate offset 40 and prevent RLE reuse (no store-to-load forwarding).
    let mut store_inval_fn = CompiledFunction::new("rle_store_invalidates".to_string(), 0, 2, 8);
    store_inval_fn.instructions = vec![
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40),
        Instruction::format_a(OpCode::GetFieldF64, 0, 3, 2, 8),
        Instruction::format_a(OpCode::SetField, 0, 6, 1, 40), // aliasing write to offset 40!
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40),
        Instruction::format_a(OpCode::GetFieldF64, 0, 4, 2, 8),
        Instruction::format_a(OpCode::AddF64, 0, 5, 3, 4),
        Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
    ];

    // 3. Negative: CallDirect between loads MUST prevent RLE reuse.
    let mut callee_fn = CompiledFunction::new("noop_callee".to_string(), 0, 0, 1);
    callee_fn.instructions = vec![Instruction::format_a(OpCode::Return, 0, 0, 0, 0)];

    let mut call_inval_fn = CompiledFunction::new("rle_call_invalidates".to_string(), 0, 1, 8);
    call_inval_fn.instructions = vec![
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40),
        Instruction::format_a(OpCode::GetFieldF64, 0, 3, 2, 8),
        Instruction::format_call(OpCode::CallDirect, 6, 2, 0, 0), // invalidates field cache!
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40),
        Instruction::format_a(OpCode::GetFieldF64, 0, 4, 2, 8),
        Instruction::format_a(OpCode::AddF64, 0, 5, 3, 4),
        Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
    ];

    let mut program = BinaryProgram::new();
    program.functions.push(reuse_fn);
    program.functions.push(store_inval_fn);
    program.functions.push(callee_fn);
    program.functions.push(call_inval_fn);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(0));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut context)
        .expect("optimizer must succeed");

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    let count_get_40 = |func: &CompiledFunction| {
        func.instructions
            .iter()
            .filter(|inst| inst.raw_opcode() == OpCode::GetField as u8 && inst.src2() == 40)
            .count()
    };
    assert_eq!(
        count_get_40(&funcs[0]),
        1,
        "RLE must promote and eliminate clobbered reloads of offset 40: {:?}",
        funcs[0].instructions
    );
    assert_eq!(
        count_get_40(&funcs[1]),
        2,
        "RLE must invalidate offset 40 across SetField: {:?}",
        funcs[1].instructions
    );
    assert_eq!(
        count_get_40(&funcs[3]),
        2,
        "RLE must invalidate field cache across CallDirect: {:?}",
        funcs[3].instructions
    );
}

#[test]
fn test_dead_register_def_elimination_and_side_effect_safety() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    // 1. Positive: mirror Chunks::render:0018..0027 where center.y (r7) is dead,
    //    and its entire chain (GetFieldF64 on already-dereferenced r2/r1 + AddF64/MulF64)
    //    should be eliminated while live center.x (r6) stays intact.
    let mut dead_chain_fn = CompiledFunction::new("dead_chain".to_string(), 0, 2, 10);
    dead_chain_fn.instructions = vec![
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 40),
        Instruction::format_a(OpCode::GetFieldF64, 0, 3, 2, 8),
        Instruction::format_a(OpCode::GetFieldF64, 0, 4, 1, 8),
        Instruction::format_a(OpCode::AddF64, 0, 6, 3, 4), // live
        // Dead chain (r7 never read):
        Instruction::format_a(OpCode::GetFieldF64, 0, 5, 2, 12), // r2 proven non-null
        Instruction::format_a(OpCode::GetFieldF64, 0, 8, 1, 12), // r1 proven non-null
        Instruction::format_a(OpCode::MulF64, 0, 9, 8, 8),
        Instruction::format_a(OpCode::AddF64, 0, 7, 5, 9),
        Instruction::format_a(OpCode::ReturnValue, 0, 6, 0, 0),
    ];

    // 2. Negative: trapping DivI32 and side-effecting CallDirect must NOT be removed
    //    even when their destination registers are never read.
    let mut side_effect_callee = CompiledFunction::new("side_effect".to_string(), 0, 0, 1);
    side_effect_callee.instructions = vec![Instruction::format_a(OpCode::Return, 0, 0, 0, 0)];

    let mut keep_effects_fn = CompiledFunction::new("keep_effects".to_string(), 0, 2, 6);
    keep_effects_fn.instructions = vec![
        Instruction::format_a(OpCode::DivI32, 0, 3, 0, 1), // may trap on div-by-zero!
        Instruction::format_call(OpCode::CallDirect, 4, 1, 0, 0), // may have side effects!
        Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0),
    ];

    let mut program = BinaryProgram::new();
    program.functions.push(dead_chain_fn);
    program.functions.push(side_effect_callee);
    program.functions.push(keep_effects_fn);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(0));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut context)
        .expect("optimizer must succeed");

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    assert_eq!(
        funcs[0].instructions.len(),
        5,
        "dead center.y chain must be completely removed: {:?}",
        funcs[0].instructions
    );
    assert!(
        funcs[2]
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::DivI32 as u8),
        "trapping DivI32 must NOT be removed as a dead def: {:?}",
        funcs[2].instructions
    );
    assert!(
        funcs[2]
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::CallDirect as u8),
        "side-effecting CallDirect must NOT be removed as a dead def: {:?}",
        funcs[2].instructions
    );
}

#[test]
fn test_throw_safe_inlining_in_loop_and_try_catch_and_ref_guard() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction, ExceptionHandlerEntry};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    // 1. End-to-end: loop calling a bounds-checked getter (with cold throw) gets inlined,
    //    preserves IncRef on returned element, and catches out-of-bounds exceptions properly.
    let source_code = r#"
        public class BoxVal {
            public int32 v;
            public BoxVal(int32 v) { this.v = v; }
        }

        public class MiniList {
            private BoxVal[] items;
            private int32 len;
            public MiniList(BoxVal[] items, int32 len) {
                this.items = items;
                this.len = len;
            }
            public BoxVal get(int32 idx) {
                if (idx < 0 || idx >= this.len) {
                    throw new Exception("oob");
                }
                return this.items[idx];
            }
        }

        int32 sum_list(MiniList list, int32 n) {
            int32 acc = 0;
            for (int32 i = 0; i < n; i = i + 1) {
                BoxVal b = list.get(i);
                acc = acc + b.v;
            }
            return acc;
        }

        int32 catch_oob(MiniList list) {
            try {
                BoxVal b = list.get(99);
                return b.v;
            } catch (Exception e) {
                return -7;
            }
        }

        int32 main() {
            BoxVal[] arr = new BoxVal[3];
            arr[0] = new BoxVal(10);
            arr[1] = new BoxVal(20);
            arr[2] = new BoxVal(30);
            MiniList list = new MiniList(arr, 3);
            return sum_list(list, 3) + catch_oob(list);
        }
    "#;
    let options = CompilationOptions::new()
        .with_source("test_throw_inline.slx", source_code)
        .with_inline_threshold(16);
    let mut context = CompilationContext::new(options);
    context.execute().expect("compile test_throw_inline");
    let program = &context.emission_artifacts.as_ref().unwrap().program;
    let runtime_ctx =
        RuntimeContext::new(RuntimeOptions::new().with_binary(program.clone())).expect("rt ctx");
    let mut vm = VirtualMachine::new(runtime_ctx);
    assert_eq!(vm.run().expect("run test_throw_inline"), Value::I32(53));

    let sum_fn = program
        .functions
        .iter()
        .find(|func| func.symbol.contains("sum_list"))
        .expect("sum_list must exist");
    assert!(
        !sum_fn.instructions.iter().any(|inst| {
            inst.raw_opcode() == OpCode::CallDirect as u8
                || inst.raw_opcode() == OpCode::CallVirtualDirect as u8
        }),
        "Throw-containing MiniList::get must be inlined into sum_list loop: {:?}",
        sum_fn.instructions
    );

    // 2. Negative: Throw-containing callee with owned reference_registers must NOT be
    //    inlined into a caller try block so catch unwinding cannot leak callee locals.
    let mut ref_throw_callee = CompiledFunction::new("ref_throw_callee".to_string(), 0, 1, 3);
    ref_throw_callee.reference_registers = vec![1];
    ref_throw_callee.instructions = vec![
        Instruction::format_a(OpCode::AllocObject, 0, 1, 0, 16),
        Instruction::format_a(OpCode::Throw, 0, 1, 0, 0),
    ];

    let mut try_caller = CompiledFunction::new("try_caller".to_string(), 0, 1, 4);
    try_caller.instructions = vec![
        Instruction::format_call(OpCode::CallDirect, 2, 0, 0, 1), // inside try [0, 2)
        Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        Instruction::format_b_signed(OpCode::LoadI32, 0, 3, -1), // catch handler
        Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
    ];
    try_caller.exception_handlers.push(ExceptionHandlerEntry {
        try_start_pc: 0,
        try_end_pc: 2,
        handler_pc: 2,
        finally_pc: None,
        catch_type_symbol: None,
        catch_reg: 3,
        try_ref_regs: Vec::new(),
    });

    let mut syn_program = BinaryProgram::new();
    syn_program.functions.push(ref_throw_callee);
    syn_program.functions.push(try_caller);
    let mut syn_ctx = CompilationContext::new(CompilationOptions::new().with_inline_threshold(16));
    syn_ctx.emission_artifacts = Some(EmissionArtifacts {
        program: syn_program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut syn_ctx)
        .expect("optimizer must succeed");
    let syn_caller = &syn_ctx
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions[1];
    assert!(
        syn_caller
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::CallDirect as u8),
        "Throw-containing callee with owned reference_registers must NOT inline into caller try block: {:?}",
        syn_caller.instructions
    );
}

#[test]
fn test_coalesce_call_arg_copies_backward_scan_and_safety() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    let mut callee = CompiledFunction::new("take_two".to_string(), 0, 2, 3);
    callee.instructions = vec![
        Instruction::format_a(OpCode::AddI32, 0, 2, 0, 1),
        Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
    ];

    // 1. Positive: non-adjacent LoadI32 r2, LoadI32 r3 coalesced into r5, r6 across intervening defs.
    let mut ok_caller = CompiledFunction::new("coalesce_multi".to_string(), 0, 0, 8);
    ok_caller.instructions = vec![
        Instruction::format_b(OpCode::LoadI32, 0, 2, 10),
        Instruction::format_b(OpCode::LoadI32, 0, 3, 20),
        Instruction::format_a(OpCode::Mov, 0, 5, 2, 0),
        Instruction::format_a(OpCode::Mov, 0, 6, 3, 0),
        Instruction::format_call(OpCode::CallDirect, 4, 0, 5, 2),
        Instruction::format_a(OpCode::ReturnValue, 0, 4, 0, 0),
    ];

    // 2. Negative: intervening read of r_arg (r5) prevents backward coalescing of r2 -> r5.
    let mut blocked_caller = CompiledFunction::new("coalesce_blocked".to_string(), 0, 1, 8);
    blocked_caller.instructions = vec![
        Instruction::format_b(OpCode::LoadI32, 0, 2, 10),
        Instruction::format_a(OpCode::AddI32, 0, 7, 5, 0), // reads r5 between def and mov!
        Instruction::format_a(OpCode::Mov, 0, 5, 2, 0),
        Instruction::format_a(OpCode::Mov, 0, 6, 7, 0),
        Instruction::format_call(OpCode::CallDirect, 4, 0, 5, 2),
        Instruction::format_a(OpCode::ReturnValue, 0, 4, 0, 0),
    ];

    let mut program = BinaryProgram::new();
    program.functions.push(callee);
    program.functions.push(ok_caller);
    program.functions.push(blocked_caller);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(0));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut context)
        .expect("optimizer must succeed");

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    assert!(
        !funcs[1]
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::Mov as u8),
        "both single-use LoadI32 defs must coalesce directly into call arg window: {:?}",
        funcs[1].instructions
    );
    assert!(
        funcs[2]
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::Mov as u8
                && inst.dst() == 5
                && inst.src1() == 2),
        "intervening read of r5 must prevent coalescing r2 into r5: {:?}",
        funcs[2].instructions
    );
}

#[test]
fn test_strip_unreachable_blocks_and_switch_skip() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    // 1. Positive: dead self-loop left behind after constant folding (mirroring
    //    HashMap::calculate_hash:0010..0021) is completely stripped and exit jump relocated.
    let mut dead_loop_fn = CompiledFunction::new("dead_loop_after_fold".to_string(), 0, 1, 6);
    dead_loop_fn.instructions = vec![
        Instruction::format_b(OpCode::LoadBool, 0, 1, 0), // always false
        Instruction::format_c(OpCode::JumpIfFalse, 0, 1, 5), // folds to Jump @0006
        // Dead self-loop [0002..0006):
        Instruction::format_a(OpCode::GetField, 0, 2, 0, 8),
        Instruction::format_a(OpCode::ArrayLength, 0, 3, 2, 0),
        Instruction::format_a(OpCode::JumpIfGteI32, 0, 4, 3, 2), // -> @0006
        Instruction::format_c(OpCode::Jump, 0, 0, -3),           // -> @0002 (backedge!)
        // Reachable exit @0006:
        Instruction::format_b(OpCode::LoadI32, 0, 5, 42),
        Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
    ];

    // 2. Negative: function containing OpCode::Switch MUST skip unreachable-block stripping.
    let mut switch_fn = CompiledFunction::new("switch_skip".to_string(), 0, 1, 4);
    switch_fn.instructions = vec![
        Instruction::format_c(OpCode::Switch, 0, 0, 0),
        Instruction::format_c(OpCode::Jump, 0, 0, 3), // jumps past dead block
        Instruction::format_b(OpCode::LoadI32, 0, 2, 99), // looks unreachable without switch table
        Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0),
        Instruction::format_b(OpCode::LoadI32, 0, 3, 1),
        Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
    ];

    let mut program = BinaryProgram::new();
    program.functions.push(dead_loop_fn);
    program.functions.push(switch_fn);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(0));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut context)
        .expect("optimizer must succeed");

    let funcs = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions;
    assert!(
        !funcs[0]
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::ArrayLength as u8),
        "unreachable dead self-loop must be stripped: {:?}",
        funcs[0].instructions
    );
    assert!(
        funcs[1]
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::LoadI32 as u8 && inst.imm32() == 99),
        "Switch-containing function must skip unreachable-block stripping: {:?}",
        funcs[1].instructions
    );
}

#[test]
fn test_identity_float_cast_check_folding() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    // 1. AddF64 -> CastCheck(tag:10, f64) is an identity and must fold out.
    // 2. AddF64 -> CastCheck(tag:9, f32) narrows and MUST be preserved.
    // 3. CastCheck(tag:9) -> CastCheck(tag:9) is idempotent and must fold out.
    let mut fn_cast = CompiledFunction::new("float_casts".to_string(), 0, 2, 8);
    fn_cast.instructions = vec![
        Instruction::format_a(OpCode::AddF64, 0, 2, 0, 1),
        Instruction::format_a(OpCode::CastCheck, 10, 3, 2, 0), // identity f64 -> folded!
        Instruction::format_a(OpCode::CastCheck, 9, 4, 3, 0),  // narrowing f32 -> kept!
        Instruction::format_a(OpCode::CastCheck, 9, 5, 4, 0),  // idempotent f32 -> folded!
        Instruction::format_a(OpCode::ReturnValue, 0, 5, 0, 0),
    ];

    let mut program = BinaryProgram::new();
    program.functions.push(fn_cast);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(0));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut context)
        .expect("optimizer must succeed");

    let cast_checks: Vec<u8> = context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions[0]
        .instructions
        .iter()
        .filter(|inst| inst.raw_opcode() == OpCode::CastCheck as u8)
        .map(|inst| inst.flags())
        .collect();
    assert_eq!(
        cast_checks,
        vec![9],
        "only the single narrowing CastCheck(tag:9) must remain"
    );
}

#[test]
fn test_sroa_does_not_scalarize_ternary_branch_allocation_across_merge() {
    let source_code = r#"
        class Vector3 {
            public float64 x;
            public float64 y;
            public float64 z;

            public Vector3(float64 x, float64 y, float64 z) {
                this.x = x;
                this.y = y;
                this.z = z;
            }
        }

        class World {
            private Vector3 spawnPos;

            public World(Vector3 s) {
                this.spawnPos = s;
            }

            public Vector3 getSpawnPosition() {
                return this.spawnPos;
            }
        }

        class GameState {
            private World world;

            public GameState(World w) {
                this.world = w;
            }

            public float64 initTempCamera() {
                Vector3 spawn = (this.world != null)
                    ? this.world.getSpawnPosition()
                    : new Vector3(0.0, 14.0, 0.0);
                Vector3 pos = new Vector3(spawn.x - 16.0, spawn.y + 18.0, spawn.z - 16.0);
                return pos.x + pos.y + pos.z;
            }
        }

        int32 main() {
            World w = new World(new Vector3(10.0, 20.0, 30.0));
            GameState withWorld = new GameState(w);
            GameState withoutWorld = new GameState(null);
            float64 a = withWorld.initTempCamera();
            float64 b = withoutWorld.initTempCamera();
            return (int32)(a * 10.0 + b);
        }
    "#;

    // Test both with AST/bytecode inlining disabled (escape_analysis path) and enabled.
    for inline_threshold in [0, 8] {
        let options = CompilationOptions::new()
            .with_source("test.slx", source_code)
            .with_inline_threshold(inline_threshold);
        let mut context = CompilationContext::new(options);
        context
            .execute()
            .expect("compilation must succeed for ternary SROA regression test");
        let artifacts = context
            .emission_artifacts
            .as_ref()
            .expect("emission artifacts must exist");
        let runtime_options = RuntimeOptions::new().with_binary(artifacts.program.clone());
        let runtime_context =
            RuntimeContext::new(runtime_options).expect("RuntimeContext creation failed");
        let mut vm = VirtualMachine::new(runtime_context);
        let result = vm.run().unwrap_or_else(|err| {
            panic!("VM execution failed with inline_threshold={inline_threshold}: {err:?}")
        });
        assert_eq!(
            result,
            Value::I32(460),
            "unexpected result with inline_threshold={inline_threshold}"
        );
    }
}

#[test]
fn test_bytecode_sroa_skips_non_dominating_allocation_after_load_null() {
    use solix_common::bytecode::{BinaryProgram, CompiledClass, CompiledFunction};
    use solix_compilation::phases::emitter::EmissionArtifacts;
    use solix_compilation::phases::optimizer::bytecode_optimizer::BytecodeOptimizerPhase;
    use solix_compilation::phases::phase::CompilationPhase;

    let mut cls = CompiledClass::new("Vec3".to_string(), 1, None, 32);
    cls.destructor_id = None;

    let mut func = CompiledFunction::new("branch_alloc".to_string(), 0, 1, 6);
    func.reference_registers = vec![1];
    func.instructions = vec![
        // r0 = bool condition, r1 = aggregate ref
        Instruction::format_b(OpCode::LoadNull, 0, 1, 0),
        Instruction::format_c(OpCode::JumpIfFalse, 0, 0, 4), // -> @0005
        Instruction::format_a(OpCode::AllocObject, 0, 1, 1, 32),
        Instruction::format_b(OpCode::LoadF64, 0, 2, 0),
        Instruction::format_a(OpCode::SetFieldF64, 0, 2, 1, 8),
        // Merge point @0005: NOT strictly dominated by AllocObject at @0002
        Instruction::format_a(OpCode::GetFieldF64, 0, 3, 1, 8),
        Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0),
    ];

    let mut program = BinaryProgram::new();
    program.classes.push(cls);
    program.functions.push(func);

    let mut context = CompilationContext::new(CompilationOptions::new().with_inline_threshold(0));
    context.emission_artifacts = Some(EmissionArtifacts {
        program,
        functions_by_source: Vec::new(),
    });
    BytecodeOptimizerPhase::new()
        .run(&mut context)
        .expect("optimizer must succeed");

    let optimized = &context
        .emission_artifacts
        .as_ref()
        .unwrap()
        .program
        .functions[0];
    assert!(
        optimized
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::AllocObject as u8),
        "non-dominating AllocObject must not be eliminated: {:?}",
        optimized.instructions
    );
    assert!(
        optimized
            .instructions
            .iter()
            .any(|inst| inst.raw_opcode() == OpCode::GetFieldF64 as u8),
        "post-merge GetFieldF64 must not be rewritten to uninitialized scalar reg: {:?}",
        optimized.instructions
    );
}
