//! Integration tests for Milestone 023 Pillar 3: Dual-Mode Linking and Static DCE Reachability.

#![deny(unsafe_op_in_unsafe_fn)]

use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
use solix_compilation::CompilationContext::{
    BuildProfile, CompilationContext, CompilationOptions, LinkMode,
};
use solix_compilation::CompilationPipeline;
use solix_runtime::context::RuntimeContext;
use solix_runtime::value::Value;
use solix_runtime::{RuntimeOptions, VirtualMachine};

#[test]
fn test_static_linking_relocates_external_function_and_rewrites_to_call_direct() {
    // 1. Build a dependency binary with a reachable function and an unreachable dead function
    let mut dependency_binary = BinaryProgram::new();
    dependency_binary.package_name = "math_lib".to_string();
    dependency_binary.set_target_kind(solix_common::TargetKind::Library);
    dependency_binary.set_has_export_ast(true);

    // Reachable function: math_lib::add(a, b) -> a + b
    let mut add_function = CompiledFunction::new("math_lib::add", 2, 0, 4);
    // arg0: r[0], arg1: r[1], result: r[0] = r[0] + r[1]; return r[0]
    add_function
        .instructions
        .push(Instruction::format_a(OpCode::AddI32, 0, 0, 0, 1));
    add_function
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    dependency_binary.functions.push(add_function);

    // Unreachable function: math_lib::dead_function()
    let mut dead_function = CompiledFunction::new("math_lib::dead_function", 0, 0, 2);
    dead_function
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 42));
    dead_function
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    dependency_binary.functions.push(dead_function);

    // 2. Build consumer code that calls math_lib::add
    let consumer_source = r#"
package app;

extern public int32 math_lib::add(int32 first, int32 second);

public int32 main() {
    return math_lib::add(15, 27);
}
"#;

    let mut compilation_options = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_link_mode(LinkMode::Static)
        .with_source("consumer.slx", consumer_source);
    compilation_options
        .dependency_binaries
        .push(dependency_binary);

    let mut context = CompilationContext::new(compilation_options);
    let mut pipeline = CompilationPipeline::standard();
    let compilation_result = pipeline.execute(&mut context);
    assert!(
        compilation_result.is_ok(),
        "Compilation failed: {:?}",
        compilation_result.err()
    );

    let artifacts = context.emit_context().expect("emit_context failed");

    let binary = &artifacts.program;

    // Verify unreachable function was pruned by Dead Code Elimination
    assert!(
        !binary
            .functions
            .iter()
            .any(|function| function.symbol.contains("dead_function")),
        "Dead function should have been eliminated by reachability DCE"
    );

    // Verify math_lib::add was merged into the binary
    assert!(
        binary
            .functions
            .iter()
            .any(|function| function.symbol.contains("math_lib::add")),
        "Reachable function math_lib::add must be statically linked into the binary"
    );

    // Verify main's call instruction was rewritten from CallExtern to CallDirect
    let main_function = binary
        .functions
        .iter()
        .find(|function| function.symbol == "main" || function.symbol.ends_with("::main"))
        .expect("main function must exist in binary");

    let has_call_direct = main_function
        .instructions
        .iter()
        .any(|instruction| instruction.raw_opcode() == OpCode::CallDirect as u8);

    assert!(
        has_call_direct,
        "Static linking must rewrite CallExtern to CallDirect"
    );

    let has_call_extern = main_function
        .instructions
        .iter()
        .any(|instruction| instruction.raw_opcode() == OpCode::CallExtern as u8);

    assert!(
        !has_call_extern,
        "Static binary must not retain CallExtern for resolved static dependency"
    );

    // Execute standalone without external dependency loaded into VM
    let runtime_options = RuntimeOptions::new().with_binary(binary.clone());
    let runtime_context = RuntimeContext::new(runtime_options)
        .expect("Failed to create runtime context for statically linked binary");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let execution_result = virtual_machine.run().expect("Execution failed");
    assert_eq!(
        execution_result,
        Value::I32(42),
        "Statically linked execution should return 15 + 27 = 42"
    );
}

#[test]
fn test_dynamic_linking_mode_retains_call_extern() {
    let consumer_source = r#"
package app;

extern public int32 external_service::compute(int32 input);

public int32 main() {
    return external_service::compute(10);
}
"#;

    let compilation_options = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_link_mode(LinkMode::Dynamic)
        .with_source("consumer_dyn.slx", consumer_source);

    let mut context = CompilationContext::new(compilation_options);
    let mut pipeline = CompilationPipeline::standard();
    let compilation_result = pipeline.execute(&mut context);
    assert!(
        compilation_result.is_ok(),
        "Compilation failed: {:?}",
        compilation_result.err()
    );

    let artifacts = context.emit_context().expect("emit_context failed");

    let binary = &artifacts.program;

    let main_function = binary
        .functions
        .iter()
        .find(|function| function.symbol == "main" || function.symbol.ends_with("::main"))
        .expect("main function must exist in binary");

    let has_call_extern = main_function
        .instructions
        .iter()
        .any(|instruction| instruction.raw_opcode() == OpCode::CallExtern as u8);

    assert!(
        has_call_extern,
        "Dynamic linking mode must preserve CallExtern for external symbols"
    );
}

#[test]
fn test_static_linking_relocates_call_symbol_with_high_constant_pool_index() {
    let mut dependency_binary = BinaryProgram::new();
    dependency_binary.package_name = "native_mod".to_string();
    dependency_binary.set_target_kind(solix_common::TargetKind::Library);
    dependency_binary.set_has_export_ast(true);

    // Pad dependency constant pool with unrelated constants so the symbol string sits at a
    // high index exceeding the consumer binary's constant pool length.
    for padding_idx in 0..256 {
        dependency_binary
            .constant_pool
            .add_string(format!("unused_constant_{padding_idx}"))
            .expect("add padding constant");
    }
    let sym_const_idx = dependency_binary
        .constant_pool
        .add_string("native_mod::bridge_add")
        .expect("add native symbol constant");
    assert!(sym_const_idx >= 256);

    let mut native_stub = CompiledFunction::new("native_mod::bridge_add", 0, 2, 3);
    native_stub.instructions.push(Instruction::format_call(
        OpCode::CallSymbol,
        2,
        sym_const_idx,
        0,
        2,
    ));
    native_stub
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 2, 0, 0));
    dependency_binary.functions.push(native_stub);

    let consumer_source = r#"
package app;

extern public int32 native_mod::bridge_add(int32 left, int32 right);

public int32 main() {
    return native_mod::bridge_add(19, 23);
}
"#;

    let mut compilation_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_link_mode(LinkMode::Static)
        .with_source("consumer_sym.slx", consumer_source);
    compilation_options
        .dependency_binaries
        .push(dependency_binary);

    let mut context = CompilationContext::new(compilation_options);
    let mut pipeline = CompilationPipeline::standard();
    pipeline
        .execute(&mut context)
        .expect("Static compilation with native CallSymbol dependency must succeed");

    let artifacts = context.emit_context().expect("emit_context failed");
    let binary = &artifacts.program;

    // Verify CallSymbol index was relocated within the merged binary's constant pool
    assert!(
        binary.constant_pool.len() < 256,
        "Consumer constant pool ({}) should be smaller than un-relocated index {sym_const_idx}",
        binary.constant_pool.len()
    );

    unsafe extern "C-unwind" fn mock_bridge_add(
        _vm_ctx: *mut std::ffi::c_void,
        args: *const solix_runtime::SolixCValue,
        argc: u32,
        _out_err: *mut solix_runtime::SolixCValue,
    ) -> solix_runtime::SolixCValue {
        let left = if argc > 0 && !args.is_null() {
            unsafe { (*args.add(0)).payload as i32 }
        } else {
            0
        };
        let right = if argc > 1 && !args.is_null() {
            unsafe { (*args.add(1)).payload as i32 }
        } else {
            0
        };
        solix_runtime::SolixCValue::i32_val(left + right)
    }

    let runtime_options = RuntimeOptions::new()
        .with_binary(binary.clone())
        .with_native_function("native_mod::bridge_add", mock_bridge_add);
    let runtime_context = RuntimeContext::new(runtime_options)
        .expect("Failed to initialize RuntimeContext with relocated CallSymbol");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let execution_result = virtual_machine
        .run()
        .expect("Executing statically linked native CallSymbol must succeed");
    assert_eq!(execution_result, Value::I32(42));
}

#[test]
fn test_static_linking_relocates_classes_vtables_overloads_constants_and_statics() {
    // 1. Compile rich dependency library with classes, virtual dispatch, constructor overloads,
    //    static globals (@init + GetStaticGlobal), float constants (LoadF64), closures, and dead code.
    let dep_source = r#"
package gfx_lib;

public class GfxConfig {
    public static int32 GLOBAL_SCALE = 3;
}

public class WidgetBase {
    public int32 width;

    public WidgetBase() {
        this.width = 5;
    }

    public virtual int32 compute(int32 input) {
        return this.width + input;
    }
}

public class FancyWidget extends WidgetBase {
    public int32 height;

    public FancyWidget() {
        this.width = 1;
        this.height = 1;
    }

    public FancyWidget(int32 init_width, int32 init_height) {
        this.width = init_width;
        this.height = init_height;
    }

    public override int32 compute(int32 input) {
        int32 area = this.width * this.height;
        int32 scaled_bias = FancyWidget::compute_bias(input);
        return area + scaled_bias + GfxConfig::GLOBAL_SCALE;
    }

    public static int32 compute_bias(int32 offset) {
        float64 factor = 2.5;
        int32 bonus = 0;
        if (factor > 2.0) {
            bonus = 6;
        }
        return offset + bonus;
    }
}

public int32 apply_with_lambda(int32 seed) {
    int32 captured_bias = 1;
    int32(*)(int32) doubler = [captured_bias](int32 value) => (value * 2) + captured_bias;
    return doubler(seed);
}

public int32 unreachable_dep_helper() {
    return 9999;
}
"#;

    let dep_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_inline_threshold(0)
        .with_package_metadata("gfx_lib", "1.0.0", "Rich test dependency")
        .with_source("gfx_lib.slx", dep_source);
    let mut dep_context = CompilationContext::new(dep_options);
    let mut dep_pipeline = CompilationPipeline::standard();
    dep_pipeline
        .execute(&mut dep_context)
        .expect("Dependency compilation must succeed");
    let dep_artifacts = dep_context
        .emit_context()
        .expect("Dependency emission must succeed");
    let dep_binary = dep_artifacts.program.clone();

    // 2. Compile consumer with its own classes (high vtable_id sparse distribution) and
    //    static linking against `gfx_lib`.
    let consumer_source = r#"
package app;
import gfx_lib.*;

public class LocalAlpha {
    public int32 tag;
    public LocalAlpha(int32 tag_val) {
        this.tag = tag_val;
    }
    public virtual int32 read_tag() {
        return this.tag;
    }
}

public class LocalBeta {
    public int32 code;
    public LocalBeta(int32 code_val) {
        this.code = code_val;
    }
    public virtual int32 read_code() {
        return this.code + 5;
    }
}

public int32 main() {
    LocalBeta local_beta = new LocalBeta(4);
    WidgetBase widget = new FancyWidget(6, 5);
    int32 virtual_res = widget.compute(2);
    int32 doubled = gfx_lib::apply_with_lambda(local_beta.read_code());
    return virtual_res + doubled;
}
"#;

    let mut consumer_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_link_mode(LinkMode::Static)
        .with_source("consumer_rich.slx", consumer_source);
    consumer_options.dependency_binaries.push(dep_binary);

    let mut consumer_context = CompilationContext::new(consumer_options);
    let mut consumer_pipeline = CompilationPipeline::standard();
    consumer_pipeline
        .execute(&mut consumer_context)
        .expect("Static consumer compilation must succeed");

    let consumer_artifacts = consumer_context
        .emit_context()
        .expect("Consumer emission must succeed");
    let binary = &consumer_artifacts.program;

    assert!(
        !binary
            .functions
            .iter()
            .any(|func| func.symbol.contains("unreachable_dep_helper")),
        "Dead dependency functions must be DCE-pruned"
    );
    assert!(
        binary.functions.iter().any(|func| {
            func.instructions
                .iter()
                .any(|inst| inst.raw_opcode() == OpCode::PackClosure as u8)
        }),
        "Static linking must preserve and remap PackClosure targets for reachable dependency lambdas"
    );
    assert!(
        binary.functions.iter().any(|func| {
            func.instructions
                .iter()
                .any(|inst| inst.raw_opcode() == OpCode::LoadF64 as u8)
        }),
        "Static linking must preserve and relocate LoadF64 constant pool references"
    );
    assert!(
        binary
            .functions
            .iter()
            .all(|func| !func.instructions.iter().any(|inst| {
                inst.raw_opcode() == OpCode::CallExtern as u8
                    || inst.raw_opcode() == OpCode::AllocObjectExtern as u8
            })),
        "All resolved external calls and allocations must be statically rewritten"
    );

    // 3. Execute completely standalone (no dependency binary attached to RuntimeOptions):
    //    local_beta.read_code() = 4 + 5 = 9
    //    doubled = 9 * 2 + 1 = 19
    //    widget = FancyWidget(6, 5) -> area = 30, compute_bias(2) = 2 + 6 = 8, GfxConfig::GLOBAL_SCALE = 3 -> virtual_res = 41
    //    total = 41 + 19 = 60
    let runtime_options = RuntimeOptions::new().with_binary(binary.clone());
    let runtime_context = RuntimeContext::new(runtime_options)
        .expect("Runtime initialization for rich static binary must succeed");
    let mut virtual_machine = VirtualMachine::new(runtime_context);
    let execution_result = virtual_machine.run().unwrap_or_else(|err| {
        let disasm = solix_compilation::phases::emitter::disassembler::disassemble_program(binary);
        panic!("Rich statically linked binary execution failed: {err:?}\nDISASM:\n{disasm}");
    });
    assert_eq!(execution_result, Value::I32(60));
}

#[test]
fn test_dynamic_and_static_linking_resolve_overloaded_external_constructors_and_methods() {
    let dep_source = r#"
package gfx;

public class Vec3 {
    public float32 x_val;
    public float32 y_val;
    public float32 z_val;

    public Vec3() {
        this.x_val = (float32)1.0;
        this.y_val = (float32)2.0;
        this.z_val = (float32)3.0;
    }

    public Vec3(float64 init_x, float64 init_y, float64 init_z) {
        this.x_val = (float32)init_x;
        this.y_val = (float32)init_y;
        this.z_val = (float32)init_z;
    }

    public Vec3(int32 init_x, int32 init_y, int32 init_z) {
        this.x_val = (float32)init_x;
        this.y_val = (float32)init_y;
        this.z_val = (float32)init_z;
    }
}

public class Cam {
    public Vec3 up;
    public float32 fovy;
    public int32 proj;

    public Cam() {
        this.up = new Vec3();
        this.fovy = (float32)0.0;
        this.proj = 7;
    }

    public Cam(Vec3 init_up, float32 init_fovy, int32 init_proj) {
        this.up = init_up;
        this.fovy = init_fovy;
        this.proj = init_proj;
    }

    public static int32 pick(int32 value) {
        return value + 10;
    }

    public static int32 pick(float64 value) {
        return (int32)value + 100;
    }
}
"#;

    let mut dep_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_source("gfx.slx", dep_source);
    dep_options.package_name = "gfx".to_string();
    let mut dep_context = CompilationContext::new(dep_options);
    CompilationPipeline::standard()
        .execute(&mut dep_context)
        .expect("Dep compilation must succeed");
    let dep_artifacts = dep_context
        .emit_context()
        .expect("Dep emission must succeed");
    let dep_binary = dep_artifacts.program.clone();

    let consumer_source = r#"
import gfx.*;

public class Main {
    public static int32 main() {
        Cam cam_default = new Cam();
        cam_default.up = new Vec3(1, 2, 3);
        cam_default.fovy = 45;
        Vec3 vec_f64 = new Vec3(4.0, 5.0, 6.0);
        int32 from_i32 = Cam::pick(5);
        int32 from_f64 = Cam::pick(5.0);
        return cam_default.proj + (int32)cam_default.up.y_val + (int32)vec_f64.z_val + from_i32 + from_f64;
    }
}
"#;

    // 1. Dynamic linking mode (CallExtern resolved at runtime)
    let mut dyn_options = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_link_mode(LinkMode::Dynamic)
        .with_source("main.slx", consumer_source);
    dyn_options.dependency_binaries.push(dep_binary.clone());
    let mut dyn_context = CompilationContext::new(dyn_options);
    CompilationPipeline::standard()
        .execute(&mut dyn_context)
        .expect("Dynamic consumer compilation must succeed");
    let dyn_artifacts = dyn_context
        .emit_context()
        .expect("Dynamic consumer emission must succeed");

    let dyn_runtime = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(dep_binary.clone())
            .with_binary(dyn_artifacts.program.clone()),
    )
    .expect("Dynamic runtime init must succeed");
    let mut dyn_vm = VirtualMachine::new(dyn_runtime);
    let dyn_result = dyn_vm.run().expect("Dynamic execution must succeed");
    // 7 + 2 + 6 + 15 + 105 = 135
    assert_eq!(dyn_result, Value::I32(135));

    // 2. Static linking mode (CallExtern resolved by static linker)
    let mut static_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_link_mode(LinkMode::Static)
        .with_source("main.slx", consumer_source);
    static_options.dependency_binaries.push(dep_binary);
    let mut static_context = CompilationContext::new(static_options);
    CompilationPipeline::standard()
        .execute(&mut static_context)
        .expect("Static consumer compilation must succeed");
    let static_artifacts = static_context
        .emit_context()
        .expect("Static consumer emission must succeed");

    let static_runtime =
        RuntimeContext::new(RuntimeOptions::new().with_binary(static_artifacts.program.clone()))
            .expect("Static runtime init must succeed");
    let mut static_vm = VirtualMachine::new(static_runtime);
    let static_result = static_vm.run().expect("Static execution must succeed");
    assert_eq!(static_result, Value::I32(135));
}

#[test]
fn test_static_linking_relocates_f64_imm_constant_pool_indices() {
    // Regression test for #327: AddF64Imm, SubF64Imm, MulF64Imm encode a u16 constant pool
    // index in src2(). StaticLinker must relocate these indices when importing dependency
    // functions whose constant pool is larger than the consumer binary's constant pool.
    let mut dependency_binary = BinaryProgram::new();
    dependency_binary.package_name = "f64_imm_lib".to_string();
    dependency_binary.set_target_kind(solix_common::TargetKind::Library);
    dependency_binary.set_has_export_ast(true);

    for padding_idx in 0..200 {
        dependency_binary
            .constant_pool
            .add_string(format!("padding_const_{padding_idx}"))
            .expect("add padding constant");
    }

    let add_const_idx = dependency_binary
        .constant_pool
        .add_f64(10.5)
        .expect("add f64 constant 10.5");
    let sub_const_idx = dependency_binary
        .constant_pool
        .add_f64(2.5)
        .expect("add f64 constant 2.5");
    let mul_const_idx = dependency_binary
        .constant_pool
        .add_f64(4.0)
        .expect("add f64 constant 4.0");

    // f64_imm_lib::calc(input: float64) -> ((input + 10.5) - 2.5) * 4.0
    let mut calc_function = CompiledFunction::new("f64_imm_lib::calc", 1, 0, 4);
    calc_function.instructions.push(Instruction::format_a(
        OpCode::AddF64Imm,
        0,
        1,
        0,
        add_const_idx,
    ));
    calc_function.instructions.push(Instruction::format_a(
        OpCode::SubF64Imm,
        0,
        2,
        1,
        sub_const_idx,
    ));
    calc_function.instructions.push(Instruction::format_a(
        OpCode::MulF64Imm,
        0,
        3,
        2,
        mul_const_idx,
    ));
    calc_function
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 3, 0, 0));
    dependency_binary.functions.push(calc_function);

    let consumer_source = r#"
package app;

extern public float64 f64_imm_lib::calc(float64 input_val);

public int32 main() {
    float64 computed = f64_imm_lib::calc(2.0);
    if (computed == 40.0) {
        return 40;
    }
    return 0;
}
"#;

    let mut static_options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_link_mode(LinkMode::Static)
        .with_source("consumer.slx", consumer_source);
    static_options.dependency_binaries.push(dependency_binary);

    let mut static_context = CompilationContext::new(static_options);
    CompilationPipeline::standard()
        .execute(&mut static_context)
        .expect("Static compilation must succeed");
    let static_artifacts = static_context
        .emit_context()
        .expect("Static emission must succeed");

    // Consumer constant pool is much smaller than 40+, so unrelocated src2() indices
    // would fail AOT verification in RuntimeContext::new.
    assert!(
        static_artifacts.program.constant_pool.values.len() < add_const_idx as usize,
        "Test requires consumer constant pool to be smaller than dependency's original index"
    );

    let static_runtime =
        RuntimeContext::new(RuntimeOptions::new().with_binary(static_artifacts.program.clone()))
            .expect("AOT verifier and runtime init must succeed after constant pool relocation");
    let mut static_vm = VirtualMachine::new(static_runtime);
    let static_result = static_vm.run().expect("Static execution must succeed");
    // ((2.0 + 10.5) - 2.5) * 4.0 = 40.0 -> 40
    assert_eq!(static_result, Value::I32(40));
}

#[test]
fn test_target_kind_guardrails_ast_dce_and_demand_driven_static_linker() {
    // 1. Negative: Executable without entrypoint fails with E0310
    let no_entry_src = r#"
public class Helper {
    public static int32 value() {
        return 11;
    }
}
"#;
    let mut exe_missing_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_target_kind(solix_common::TargetKind::Executable)
            .with_emit_export_metadata(false)
            .with_source("no_entry.slx", no_entry_src),
    );
    let exe_err = exe_missing_ctx
        .execute()
        .expect_err("Executable without entrypoint must fail");
    assert!(
        exe_err.iter().any(|diag| diag.error_code() == "E0310"),
        "Expected E0310 for missing entrypoint on executable, got: {exe_err:?}"
    );

    // 2. Negative: Library with strip_dead_code: true and no entrypoint also fails with E0310
    let mut lib_stripped_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_target_kind(solix_common::TargetKind::Library)
            .with_strip_dead_code(true)
            .with_source("lib_strip.slx", no_entry_src),
    );
    let strip_err = lib_stripped_ctx
        .execute()
        .expect_err("strip_dead_code without entrypoint must fail");
    assert!(
        strip_err.iter().any(|diag| diag.error_code() == "E0310"),
        "Expected E0310 when strip_dead_code is true without entrypoint, got: {strip_err:?}"
    );

    // 3. Positive: Library compiles cleanly without entrypoint; runnable library with entrypoint executes
    let mut lib_ok_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_target_kind(solix_common::TargetKind::Library)
            .with_strip_dead_code(false)
            .with_emit_export_metadata(true)
            .with_source("lib_ok.slx", no_entry_src),
    );
    lib_ok_ctx
        .execute()
        .expect("Library without entrypoint must compile cleanly");
    let lib_ok_prog = &lib_ok_ctx
        .emission_artifacts
        .as_ref()
        .expect("artifacts")
        .program;
    assert_eq!(lib_ok_prog.target_kind(), solix_common::TargetKind::Library);
    assert!(lib_ok_prog.has_export_ast());

    let runnable_lib_src = r#"
public int32 library_api(int32 input_val) {
    return input_val + 1;
}

public class Main {
    public static int32 main() {
        return library_api(41);
    }
}
"#;
    let mut runnable_lib_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_target_kind(solix_common::TargetKind::Library)
            .with_strip_dead_code(false)
            .with_emit_export_metadata(true)
            .with_source("runnable_lib.slx", runnable_lib_src),
    );
    runnable_lib_ctx
        .execute()
        .expect("Library with entrypoint must compile");
    let runnable_lib_prog = runnable_lib_ctx
        .emission_artifacts
        .expect("runnable lib artifacts")
        .program;
    assert_eq!(
        runnable_lib_prog.target_kind(),
        solix_common::TargetKind::Library
    );
    assert!(runnable_lib_prog.entry_point_id.is_some());
    let mut lib_vm = VirtualMachine::new(
        RuntimeContext::new(RuntimeOptions::new().with_binary(runnable_lib_prog))
            .expect("runtime init"),
    );
    assert_eq!(
        lib_vm.run().expect("runnable library executes"),
        Value::I32(42)
    );

    // 4. Positive: AST dead-code pruning strips unreachable functions, classes, and non-virtual methods
    let dce_src = r#"
public int32 live_helper(int32 number) {
    return number + 5;
}

public int32 dead_top_level_helper() {
    return 999;
}

public class DeadUnusedClass {
    public static int32 secret_method() {
        return 777;
    }
}

public class Main {
    public static int32 dead_method() {
        return 888;
    }

    public static int32 main() {
        return live_helper(10);
    }
}
"#;
    let mut dce_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_profile(BuildProfile::Release)
            .with_target_kind(solix_common::TargetKind::Executable)
            .with_strip_dead_code(true)
            .with_emit_export_metadata(true)
            .with_source("dce.slx", dce_src),
    );
    dce_ctx.execute().expect("AST DCE build must succeed");
    let dce_prog = &dce_ctx
        .emission_artifacts
        .as_ref()
        .expect("artifacts")
        .program;
    assert!(
        !dce_prog
            .functions
            .iter()
            .any(|func| func.symbol.contains("dead_top_level_helper")
                || func.symbol.contains("dead_method")
                || func.symbol.contains("secret_method")),
        "AST DCE must remove dead functions/methods, got: {:?}",
        dce_prog
            .functions
            .iter()
            .map(|func| &func.symbol)
            .collect::<Vec<_>>()
    );
    assert!(
        !dce_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.contains("DeadUnusedClass")),
        "AST DCE must remove unreferenced DeadUnusedClass"
    );
    assert!(
        !dce_prog
            .export_manifest
            .resolve_public_api_ast()
            .render_api_signature_summary()
            .contains("dead_top_level_helper"),
        "Pruned declarations must not appear in serialized PublicApiAst"
    );

    // 5. Positive: StaticLinker tree-shakes unused dependency classes while preserving FFI struct params + transitive field classes
    let dep_src = r#"
package ffi_sdk;

public class InnerVec2 {
    public float32 x_coord;
    public float32 y_coord;
    public InnerVec2(float32 init_x, float32 init_y) {
        this.x_coord = init_x;
        this.y_coord = init_y;
    }
}

public class UsedCamera {
    public InnerVec2 target;
    public int32 zoom;
    public UsedCamera(InnerVec2 init_target, int32 init_zoom) {
        this.target = init_target;
        this.zoom = init_zoom;
    }
}

public class UnusedBigResource {
    public int32 payload;
    public UnusedBigResource() {
        this.payload = 123;
    }
}

public int32 read_camera_zoom(UsedCamera camera) {
    return camera.zoom;
}
"#;
    let mut sdk_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("ffi_sdk", "1.0.0", "SDK")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_source("ffi_sdk.slx", dep_src),
    );
    sdk_ctx.execute().expect("SDK library compilation");
    let sdk_program = sdk_ctx.emission_artifacts.expect("sdk artifacts").program;

    let app_src = r#"
import ffi_sdk.*;

public class Main {
    public static int32 main() {
        UsedCamera cam = null;
        return 7;
    }
}
"#;
    // Call read_camera_zoom only indirectly through signature or direct call taking null UsedCamera:
    let app_calling_sdk_src = r#"
import ffi_sdk.*;

public class Main {
    public static int32 helper(UsedCamera cam) {
        if (cam == null) {
            return 9;
        }
        return read_camera_zoom(cam);
    }

    public static int32 main() {
        UsedCamera cam = null;
        return Main::helper(cam);
    }
}
"#;
    let _ = app_src;
    let mut static_app_opts = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_target_kind(solix_common::TargetKind::Executable)
        .with_strip_dead_code(true)
        .with_emit_export_metadata(false)
        .with_link_mode(LinkMode::Static)
        .with_source("app.slx", app_calling_sdk_src);
    static_app_opts.dependency_binaries.push(sdk_program);
    let mut static_app_ctx = CompilationContext::new(static_app_opts);
    static_app_ctx
        .execute()
        .expect("Static executable build must succeed");
    let linked_prog = static_app_ctx
        .emission_artifacts
        .expect("app artifacts")
        .program;
    assert!(
        linked_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("UsedCamera")),
        "StaticLinker must import UsedCamera"
    );
    assert!(
        linked_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("InnerVec2")),
        "StaticLinker must import transitive field class InnerVec2"
    );
    assert!(
        !linked_prog
            .classes
            .iter()
            .any(|cls| cls.symbol.ends_with("UnusedBigResource")),
        "StaticLinker must tree-shake UnusedBigResource, got classes: {:?}",
        linked_prog
            .classes
            .iter()
            .map(|cls| &cls.symbol)
            .collect::<Vec<_>>()
    );
}

fn compile_library_for_test(pkg_name: &str, source_code: &str) -> BinaryProgram {
    let mut ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_package_metadata(pkg_name, "1.0.0", "Cross-package collision library")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_source("lib.slx", source_code),
    );
    ctx.execute()
        .unwrap_or_else(|errs| panic!("Library '{pkg_name}' compilation failed: {errs:?}"));
    let raw_bytes = ctx
        .emission_artifacts
        .expect("artifacts")
        .program
        .to_bytes();
    BinaryProgram::from_bytes(&raw_bytes).expect("decode library SLXB")
}

#[test]
fn test_issue_391_cross_package_identical_symbols_dynamic_and_static_linking() {
    let alpha_src = r#"
package lib_alpha;

public class Widget {
    public static int32 bias = 10;
    public int32 value;
    public Widget(int32 input) {
        this.value = input + Widget::bias;
    }
    public int32 compute() {
        return this.value * 2;
    }
}

public int32 compute_bonus(int32 seed) {
    return seed + 100;
}
"#;
    let beta_src = r#"
package lib_beta;

public class Widget {
    public static int32 bias = 1000;
    public int32 value;
    public Widget(int32 input) {
        this.value = input + Widget::bias;
    }
    public int32 compute() {
        return this.value * 3;
    }
}

public int32 compute_bonus(int32 seed) {
    return seed + 200;
}
"#;
    let alpha_prog = compile_library_for_test("lib_alpha", alpha_src);
    let beta_prog = compile_library_for_test("lib_beta", beta_src);

    let consumer_src = r#"
package app;

import lib_alpha.Widget as AlphaWidget;
import lib_beta.Widget as BetaWidget;
import lib_alpha.compute_bonus as alpha_bonus;
import lib_beta.compute_bonus as beta_bonus;

public class Main {
    public static int32 main() {
        AlphaWidget alpha_obj = new AlphaWidget(5);
        BetaWidget beta_obj = new BetaWidget(5);
        return alpha_obj.compute() + beta_obj.compute() + alpha_bonus(1) + beta_bonus(2);
    }
}
"#;
    // Expected: alpha: (5+10)*2 = 30; beta: (5+1000)*3 = 3015; bonuses: 101 + 202 = 303 => 3348
    let expected_sum = Value::I32(30 + 3015 + 101 + 202);

    // 1. Dynamic linking mode: both identically named packages cohabit via `<pkg>#<sha256_16>::...`.
    let mut solver = solix_common::solver::InMemoryModuleSolver::new();
    solver.add_package(solix_common::solver::SolvedPackage::new(
        "lib_alpha",
        solix_common::solver::PackageVersion::new(1, 0, 0),
        alpha_prog.clone(),
    ));
    solver.add_package(solix_common::solver::SolvedPackage::new(
        "lib_beta",
        solix_common::solver::PackageVersion::new(1, 0, 0),
        beta_prog.clone(),
    ));
    let solver_arc = std::sync::Arc::new(solver);

    let mut dyn_opts = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_package_metadata("app", "1.0.0", "Consumer")
        .with_link_mode(LinkMode::Dynamic)
        .with_dependency_spec(solix_common::solver::DependencyRequirement::new(
            "lib_alpha",
            solix_common::solver::PackageVersion::new(1, 0, 0),
        ))
        .with_dependency_spec(solix_common::solver::DependencyRequirement::new(
            "lib_beta",
            solix_common::solver::PackageVersion::new(1, 0, 0),
        ))
        .with_solver(solver_arc.clone())
        .with_source("main.slx", consumer_src);
    dyn_opts.dependency_binaries.push(alpha_prog.clone());
    dyn_opts.dependency_binaries.push(beta_prog.clone());

    let mut dyn_ctx = CompilationContext::new(dyn_opts);
    dyn_ctx.execute().expect("Dynamic consumer compilation");
    let dyn_bin = dyn_ctx.emission_artifacts.expect("dyn artifacts").program;

    let rt_ctx = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(alpha_prog.clone())
            .with_binary(beta_prog.clone())
            .with_binary(dyn_bin)
            .with_entry_point("app::Main::main"),
    )
    .expect("Dynamic runtime context must load identical Widget symbols from distinct packages");
    let mut dyn_vm = VirtualMachine::new(rt_ctx);
    assert_eq!(dyn_vm.run().expect("dynamic execution"), expected_sum);

    // 2. Static linking mode: StaticLinker merges both Widget classes into one binary cleanly.
    let mut static_opts = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_package_metadata("app", "1.0.0", "Consumer")
        .with_link_mode(LinkMode::Static)
        .with_dependency_spec(solix_common::solver::DependencyRequirement::new(
            "lib_alpha",
            solix_common::solver::PackageVersion::new(1, 0, 0),
        ))
        .with_dependency_spec(solix_common::solver::DependencyRequirement::new(
            "lib_beta",
            solix_common::solver::PackageVersion::new(1, 0, 0),
        ))
        .with_solver(solver_arc)
        .with_source("main.slx", consumer_src);
    static_opts.dependency_binaries.push(alpha_prog);
    static_opts.dependency_binaries.push(beta_prog);

    let mut static_ctx = CompilationContext::new(static_opts);
    static_ctx.execute().expect("Static consumer linking");
    let static_bin = static_ctx
        .emission_artifacts
        .expect("static artifacts")
        .program;

    let static_rt = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(static_bin)
            .with_entry_point("app::Main::main"),
    )
    .expect("Static runtime context");
    let mut static_vm = VirtualMachine::new(static_rt);
    assert_eq!(static_vm.run().expect("static execution"), expected_sum);
}

#[test]
fn test_issue_391_static_linker_checksum_tamper_rejection_and_no_verify_opt_out() {
    let trusted_src = r#"
package trust_lib;

public int32 verified_value() {
    return 100;
}
"#;
    let tampered_src = r#"
package trust_lib;

public int32 verified_value() {
    return 999;
}
"#;
    let trusted_prog = compile_library_for_test("trust_lib", trusted_src);
    let trusted_sha256 = trusted_prog.compute_sha256();
    let tampered_prog = compile_library_for_test("trust_lib", tampered_src);
    assert_ne!(trusted_sha256, tampered_prog.compute_sha256());

    let mut tampered_solver = solix_common::solver::InMemoryModuleSolver::new();
    tampered_solver.add_package(solix_common::solver::SolvedPackage::new(
        "trust_lib",
        solix_common::solver::PackageVersion::new(1, 0, 0),
        tampered_prog.clone(),
    ));
    let tampered_solver_arc = std::sync::Arc::new(tampered_solver);

    let app_src = r#"
package consumer_app;

import trust_lib.verified_value;

public class Main {
    public static int32 main() {
        return verified_value();
    }
}
"#;

    // 1. Negative: substituting tampered_prog when pinned SHA-256 expects trusted_prog fails with E0324.
    let strict_opts = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_package_metadata("consumer_app", "1.0.0", "Strict static consumer")
        .with_link_mode(LinkMode::Static)
        .with_verify_checksums(true)
        .with_dependency_spec(
            solix_common::solver::DependencyRequirement::new(
                "trust_lib",
                solix_common::solver::PackageVersion::new(1, 0, 0),
            )
            .with_sha256(trusted_sha256.clone()),
        )
        .with_solver(tampered_solver_arc.clone())
        .with_source("main.slx", app_src);

    let mut strict_ctx = CompilationContext::new(strict_opts);
    let strict_err = strict_ctx
        .execute()
        .expect_err("Dependency resolution must reject hash-mismatched dependency with E0324");
    assert!(
        strict_err.iter().any(|diag| diag.error_code() == "E0291"),
        "Expected E0291 DependencyChecksumMismatch, got: {strict_err:?}"
    );

    // 2. Negative (StaticLinker directly): linking consumer compiled for trusted_prog against tampered_prog fails cleanly.
    let mut trusted_solver = solix_common::solver::InMemoryModuleSolver::new();
    trusted_solver.add_package(solix_common::solver::SolvedPackage::new(
        "trust_lib",
        solix_common::solver::PackageVersion::new(1, 0, 0),
        trusted_prog,
    ));
    let mut dyn_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_package_metadata("consumer_app", "1.0.0", "Trusted consumer")
            .with_link_mode(LinkMode::Dynamic)
            .with_dependency_spec(
                solix_common::solver::DependencyRequirement::new(
                    "trust_lib",
                    solix_common::solver::PackageVersion::new(1, 0, 0),
                )
                .with_sha256(trusted_sha256.clone()),
            )
            .with_solver(std::sync::Arc::new(trusted_solver))
            .with_source("main.slx", app_src),
    );
    dyn_ctx.execute().expect("Dynamic trusted compile");
    let mut dyn_program = dyn_ctx.emission_artifacts.expect("dyn artifacts").program;
    let linker_err = solix_compilation::phases::emitter::reachability::apply_reachability_and_static_linking(
        &mut dyn_program,
        &[tampered_prog],
        true,
    )
    .expect_err("StaticLinker must reject dependency whose SHA-256 prefix does not match CallExtern hash");
    assert!(
        matches!(
            linker_err,
            solix_common::diagnostics::EmissionError::SymbolNotFound { .. }
        ),
        "Expected SymbolNotFound on hash mismatch, got: {linker_err:?}"
    );

    // 3. Positive: `--no-verify` (`with_verify_checksums(false)`) permits substituted dependency cleanly.
    let relaxed_opts = CompilationOptions::new()
        .with_profile(BuildProfile::Debug)
        .with_package_metadata("consumer_app", "1.0.0", "Relaxed static consumer")
        .with_link_mode(LinkMode::Static)
        .with_verify_checksums(false)
        .with_dependency_spec(
            solix_common::solver::DependencyRequirement::new(
                "trust_lib",
                solix_common::solver::PackageVersion::new(1, 0, 0),
            )
            .with_sha256(trusted_sha256),
        )
        .with_solver(tampered_solver_arc)
        .with_source("main.slx", app_src);

    let mut relaxed_ctx = CompilationContext::new(relaxed_opts);
    relaxed_ctx
        .execute()
        .expect("--no-verify must bypass hash enforcement in StaticLinker");
    let relaxed_bin = relaxed_ctx
        .emission_artifacts
        .expect("relaxed artifacts")
        .program;
    let rt_ctx = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(relaxed_bin)
            .with_entry_point("consumer_app::Main::main"),
    )
    .expect("construct RuntimeContext for --no-verify linked binary");
    let mut vm = VirtualMachine::new(rt_ctx);
    assert_eq!(vm.run().expect("run --no-verify binary"), Value::I32(999));
}

#[test]
fn test_issue_395_same_version_distinct_sha256_cohabitation_static_and_dynamic() {
    use solix_common::DependencyVisibility;
    use solix_common::solver::{
        DependencyRequirement, InMemoryModuleSolver, PackageVersion, SolvedPackage,
    };
    use std::sync::Arc;

    let compile_core_build = |value_literal: i32| {
        let source = format!(
            "package core_mod;\npublic class CoreVal {{\n    public static int32 value() {{ return {value_literal}; }}\n}}\n"
        );
        let mut ctx = CompilationContext::new(
            CompilationOptions::new()
                .with_package_metadata("core_mod", "1.0.0", "Core build")
                .with_target_kind(solix_common::TargetKind::Library)
                .with_emit_export_metadata(true)
                .with_source("core.slx", source),
        );
        ctx.execute().expect("compile core build");
        ctx.emission_artifacts.expect("core artifacts").program
    };

    // Two completely distinct builds with identical package name + version "1.0.0"
    let core_build_first = compile_core_build(11);
    let core_build_second = compile_core_build(29);
    let hash_first = core_build_first.compute_sha256();
    let hash_second = core_build_second.compute_sha256();
    assert_ne!(hash_first, hash_second);

    // Middleware depends PRIVATELY on core_mod@1.0.0 build_second (returns 29 + 100 = 129)
    let mut mid_solver = InMemoryModuleSolver::new();
    mid_solver.add_package(SolvedPackage::new(
        "core_mod",
        PackageVersion::new(1, 0, 0),
        core_build_second.clone(),
    ));
    let mid_src = r#"
package mid_service;
import core_mod.CoreVal;

public class Service {
    public static int32 compute() {
        return CoreVal.value() + 100;
    }
}
"#;
    let mut mid_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_package_metadata("mid_service", "1.0.0", "Middleware service")
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_dependency_spec(
                DependencyRequirement::new("core_mod", PackageVersion::new(1, 0, 0))
                    .with_sha256(hash_second.clone())
                    .with_visibility(DependencyVisibility::Private),
            )
            .with_solver(Arc::new(mid_solver))
            .with_source("service.slx", mid_src),
    );
    mid_ctx.execute().expect("compile mid_service");
    let mid_prog = mid_ctx.emission_artifacts.expect("mid artifacts").program;

    // Shared solver containing BOTH core_mod builds under identical version 1.0.0 + mid_service
    let mut combined_solver = InMemoryModuleSolver::new();
    combined_solver.add_package(SolvedPackage::new(
        "core_mod",
        PackageVersion::new(1, 0, 0),
        core_build_first,
    ));
    combined_solver.add_package(SolvedPackage::new(
        "core_mod",
        PackageVersion::new(1, 0, 0),
        core_build_second,
    ));
    combined_solver.add_package(SolvedPackage::new(
        "mid_service",
        PackageVersion::new(1, 0, 0),
        mid_prog,
    ));
    let solver_arc = Arc::new(combined_solver);

    // App directly uses core_mod@1.0.0 (hash_first -> 11) + mid_service (privately uses hash_second -> 129)
    let app_src = r#"
package host_app;
import core_mod.CoreVal;
import mid_service.Service;

public class Main {
    public static int32 main() {
        return CoreVal.value() + Service.compute();
    }
}
"#;

    // 1. Dynamic linking + RuntimeContext with strict verify_checksums = true
    let mut dyn_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_package_metadata("host_app", "1.0.0", "Dynamic host app")
            .with_link_mode(LinkMode::Dynamic)
            .with_dependency_spec(
                DependencyRequirement::new("core_mod", PackageVersion::new(1, 0, 0))
                    .with_sha256(hash_first.clone()),
            )
            .with_dependency_spec(DependencyRequirement::new(
                "mid_service",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(solver_arc.clone())
            .with_source("main.slx", app_src),
    );
    dyn_ctx.execute().expect("compile dynamic cohabitation app");
    let dyn_program = dyn_ctx.emission_artifacts.expect("dyn artifacts").program;

    let rt_dyn = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(dyn_program)
            .with_entry_point("host_app::Main::main")
            .with_verify_checksums(true)
            .with_solver(solver_arc.clone()),
    )
    .expect("construct RuntimeContext with concurrent same-version multi-hash dependencies");
    let mut dyn_vm = VirtualMachine::new(rt_dyn);
    assert_eq!(
        dyn_vm.run().expect("run dynamic cohabiting app"),
        Value::I32(140)
    );

    // 2. Static linking + strict verify_checksums = true
    let mut static_ctx = CompilationContext::new(
        CompilationOptions::new()
            .with_profile(BuildProfile::Release)
            .with_package_metadata("host_app", "1.0.0", "Static host app")
            .with_link_mode(LinkMode::Static)
            .with_verify_checksums(true)
            .with_dependency_spec(
                DependencyRequirement::new("core_mod", PackageVersion::new(1, 0, 0))
                    .with_sha256(hash_first),
            )
            .with_dependency_spec(DependencyRequirement::new(
                "mid_service",
                PackageVersion::new(1, 0, 0),
            ))
            .with_solver(solver_arc)
            .with_source("main.slx", app_src),
    );
    static_ctx
        .execute()
        .expect("compile static cohabitation app");
    let static_program = static_ctx
        .emission_artifacts
        .expect("static artifacts")
        .program;
    let rt_static = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(static_program)
            .with_entry_point("host_app::Main::main")
            .with_verify_checksums(true),
    )
    .expect("construct RuntimeContext for statically linked cohabitation app");
    let mut static_vm = VirtualMachine::new(rt_static);
    assert_eq!(
        static_vm.run().expect("run static cohabiting app"),
        Value::I32(140)
    );
}

#[test]
fn test_issue_395_complex_4_level_4_copy_stateful_hierarchy_dynamic_and_static() {
    use solix_common::DependencyVisibility;
    use solix_common::solver::{
        DependencyRequirement, InMemoryModuleSolver, PackageVersion, SolvedPackage,
    };
    use std::sync::Arc;

    // Helper: compiles a stateful library copy of `core_state` with mutable static fields,
    // constructors, instance state, and virtual/override dispatch sharing identical symbol names.
    let compile_core_state = |ver_str: &str, init_hits: i32, base_bonus: i32| {
        let source = format!(
            r#"
package core_state;

public class CoreCounter {{
    public static int32 total_hits = {init_hits};
    public int32 step;

    public CoreCounter(int32 initial_step) {{
        this.step = initial_step;
    }}

    public virtual int32 compute(int32 delta) {{
        return this.step + delta + {base_bonus};
    }}
}}

public class DerivedCounter extends CoreCounter {{
    public DerivedCounter(int32 initial_step) : super(initial_step) {{}}

    public override int32 compute(int32 delta) {{
        CoreCounter::total_hits = CoreCounter::total_hits + 1;
        return this.step + delta + {base_bonus} + CoreCounter::total_hits;
    }}
}}
"#
        );
        let mut ctx = CompilationContext::new(
            CompilationOptions::new()
                .with_package_metadata("core_state", ver_str, "Stateful core counter")
                .with_target_kind(solix_common::TargetKind::Library)
                .with_emit_export_metadata(true)
                .with_source("core_state.slx", source),
        );
        ctx.execute().expect("compile core_state variant");
        ctx.emission_artifacts.expect("core artifacts").program
    };

    // 4 distinct builds across 3 versions (including 2 builds under identical 1.2.0)
    let core_v1 = compile_core_state("1.0.0", 10, 100);
    let core_v12_alpha = compile_core_state("1.2.0", 20, 200);
    let core_v12_beta = compile_core_state("1.2.0", 30, 300);
    let core_v2 = compile_core_state("2.0.0", 40, 400);

    let hash_v1 = core_v1.compute_sha256();
    let hash_v12_alpha = core_v12_alpha.compute_sha256();
    let hash_v12_beta = core_v12_beta.compute_sha256();
    let hash_v2 = core_v2.compute_sha256();
    assert_ne!(hash_v12_alpha, hash_v12_beta);

    let compile_lib = |pkg_name: &str,
                       source_code: &str,
                       deps: Vec<DependencyRequirement>,
                       binaries: &[BinaryProgram]| {
        let mut local_solver = InMemoryModuleSolver::new();
        for dep_bin in binaries {
            let ver = PackageVersion::parse(&dep_bin.package_version)
                .unwrap_or_else(|_| PackageVersion::new(1, 0, 0));
            local_solver.add_package(SolvedPackage::new(
                dep_bin.package_name.clone(),
                ver,
                dep_bin.clone(),
            ));
        }
        let mut opts = CompilationOptions::new()
            .with_package_metadata(pkg_name, "1.0.0", pkg_name)
            .with_target_kind(solix_common::TargetKind::Library)
            .with_emit_export_metadata(true)
            .with_solver(Arc::new(local_solver))
            .with_source(format!("{pkg_name}.slx"), source_code);
        for dep in deps {
            opts = opts.with_dependency_spec(dep);
        }
        let mut ctx = CompilationContext::new(opts);
        ctx.execute()
            .unwrap_or_else(|errs| panic!("failed to compile {pkg_name}: {errs:?}"));
        ctx.emission_artifacts.expect("lib artifacts").program
    };

    // Level 3: leaf_v1 privately wraps v1; leaf_v12b publicly wraps v1.2-beta; leaf_v2 publicly wraps v2
    let leaf_v1 = compile_lib(
        "leaf_v1",
        r#"
package leaf_v1;
import core_state.CoreCounter;
import core_state.DerivedCounter;

public class LeafOne {
    public static int32 eval_leaf() {
        CoreCounter poly_counter = new DerivedCounter(2);
        return poly_counter.compute(3);
    }
}
"#,
        vec![
            DependencyRequirement::new("core_state", PackageVersion::new(1, 0, 0))
                .with_sha256(hash_v1.clone())
                .with_visibility(DependencyVisibility::Private),
        ],
        std::slice::from_ref(&core_v1),
    );

    let leaf_v12b = compile_lib(
        "leaf_v12b",
        r#"
package leaf_v12b;
import core_state.CoreCounter;
import core_state.DerivedCounter;

public class LeafTwelveBeta {
    public static int32 eval_twelve_beta() {
        CoreCounter poly_counter = new DerivedCounter(4);
        return poly_counter.compute(5);
    }
}
"#,
        vec![
            DependencyRequirement::new("core_state", PackageVersion::new(1, 2, 0))
                .with_sha256(hash_v12_beta.clone())
                .with_visibility(DependencyVisibility::Public),
        ],
        std::slice::from_ref(&core_v12_beta),
    );

    let leaf_v2 = compile_lib(
        "leaf_v2",
        r#"
package leaf_v2;
import core_state.CoreCounter;
import core_state.DerivedCounter;

public class LeafTwo {
    public static int32 eval_two() {
        CoreCounter poly_counter = new DerivedCounter(6);
        return poly_counter.compute(7);
    }
}
"#,
        vec![
            DependencyRequirement::new("core_state", PackageVersion::new(2, 0, 0))
                .with_sha256(hash_v2.clone())
                .with_visibility(DependencyVisibility::Public),
        ],
        std::slice::from_ref(&core_v2),
    );

    let wrap_v12b = compile_lib(
        "wrap_v12b",
        r#"
package wrap_v12b;
import leaf_v12b.LeafTwelveBeta;

public class WrapTwelveBeta {
    public static int32 call_wrapped() {
        return LeafTwelveBeta.eval_twelve_beta();
    }
}
"#,
        vec![
            DependencyRequirement::new("leaf_v12b", PackageVersion::new(1, 0, 0))
                .with_sha256(leaf_v12b.compute_sha256())
                .with_visibility(DependencyVisibility::Private),
        ],
        &[leaf_v12b.clone(), core_v12_beta.clone()],
    );

    let wrap_v2 = compile_lib(
        "wrap_v2",
        r#"
package wrap_v2;
import leaf_v2.LeafTwo;

public class WrapTwo {
    public static int32 call_wrapped() {
        return LeafTwo.eval_two();
    }
}
"#,
        vec![
            DependencyRequirement::new("leaf_v2", PackageVersion::new(1, 0, 0))
                .with_sha256(leaf_v2.compute_sha256())
                .with_visibility(DependencyVisibility::Private),
        ],
        &[leaf_v2.clone(), core_v2.clone()],
    );

    // Level 2: bridge_alpha exposes leaf_v1 publicly AND hides core_state@1.2.0 alpha privately;
    //          bridge_beta combines wrap_v12b and wrap_v2 (whose private edges stopped leaf_v12b/leaf_v2 public exports).
    let bridge_alpha = compile_lib(
        "bridge_alpha",
        r#"
package bridge_alpha;
import core_state.CoreCounter;
import core_state.DerivedCounter;
import leaf_v1.LeafOne;

public class AlphaService {
    public static int32 eval_alpha() {
        CoreCounter poly_counter = new DerivedCounter(1);
        int32 alpha_val = poly_counter.compute(2);
        return alpha_val + LeafOne.eval_leaf();
    }
}
"#,
        vec![
            DependencyRequirement::new("leaf_v1", PackageVersion::new(1, 0, 0))
                .with_sha256(leaf_v1.compute_sha256())
                .with_visibility(DependencyVisibility::Public),
            DependencyRequirement::new("core_state", PackageVersion::new(1, 2, 0))
                .with_sha256(hash_v12_alpha.clone())
                .with_visibility(DependencyVisibility::Private),
        ],
        &[leaf_v1.clone(), core_v1.clone(), core_v12_alpha.clone()],
    );

    let bridge_beta = compile_lib(
        "bridge_beta",
        r#"
package bridge_beta;
import wrap_v12b.WrapTwelveBeta;
import wrap_v2.WrapTwo;

public class BetaService {
    public static int32 eval_beta() {
        return WrapTwelveBeta.call_wrapped() + WrapTwo.call_wrapped();
    }
}
"#,
        vec![
            DependencyRequirement::new("wrap_v12b", PackageVersion::new(1, 0, 0))
                .with_sha256(wrap_v12b.compute_sha256())
                .with_visibility(DependencyVisibility::Private),
            DependencyRequirement::new("wrap_v2", PackageVersion::new(1, 0, 0))
                .with_sha256(wrap_v2.compute_sha256())
                .with_visibility(DependencyVisibility::Private),
        ],
        &[
            wrap_v12b.clone(),
            wrap_v2.clone(),
            leaf_v12b.clone(),
            leaf_v2.clone(),
            core_v12_beta.clone(),
            core_v2.clone(),
        ],
    );

    // Combined solver holds ALL 11 binaries (including all 4 distinct SHA-256 copies of `core_state`)
    let mut combined_solver = InMemoryModuleSolver::new();
    for (name, ver, bin) in [
        ("core_state", PackageVersion::new(1, 0, 0), core_v1),
        ("core_state", PackageVersion::new(1, 2, 0), core_v12_alpha),
        ("core_state", PackageVersion::new(1, 2, 0), core_v12_beta),
        ("core_state", PackageVersion::new(2, 0, 0), core_v2),
        ("leaf_v1", PackageVersion::new(1, 0, 0), leaf_v1),
        ("leaf_v12b", PackageVersion::new(1, 0, 0), leaf_v12b),
        ("leaf_v2", PackageVersion::new(1, 0, 0), leaf_v2),
        ("wrap_v12b", PackageVersion::new(1, 0, 0), wrap_v12b),
        ("wrap_v2", PackageVersion::new(1, 0, 0), wrap_v2),
        (
            "bridge_alpha",
            PackageVersion::new(1, 0, 0),
            bridge_alpha.clone(),
        ),
        (
            "bridge_beta",
            PackageVersion::new(1, 0, 0),
            bridge_beta.clone(),
        ),
    ] {
        combined_solver.add_package(SolvedPackage::new(name, ver, bin));
    }
    let solver_arc = Arc::new(combined_solver);

    // Level 1: host_app directly imports core_state@1.0.0 (hash_v1), bridge_alpha (public -> exposes leaf_v1!),
    //          and bridge_beta (private -> isolates leaf_v12b, leaf_v2, core_v12_beta, core_v2).
    let app_src = r#"
package host_app;
import core_state.CoreCounter;
import core_state.DerivedCounter;
import bridge_alpha.AlphaService;
import bridge_beta.BetaService;
import leaf_v1.LeafOne;

public class Main {
    public static int32 main() {
        CoreCounter direct_v1 = new DerivedCounter(8);
        int32 part_direct = direct_v1.compute(9);
        int32 part_alpha = AlphaService.eval_alpha();
        int32 part_beta = BetaService.eval_beta();
        int32 part_reexported = LeafOne.eval_leaf();
        return part_direct + part_alpha + part_beta + part_reexported;
    }
}
"#;
    // Expected deterministic sum with independent static `total_hits` per SHA-256:
    // 1. part_direct (v1, first increment total_hits 10->11): 8 + 9 + 100 + 11 = 128
    // 2. part_alpha:
    //    - alpha_val (v12_alpha, total_hits 20->21): 1 + 2 + 200 + 21 = 224
    //    - LeafOne.eval_leaf (v1, total_hits 11->12): 2 + 3 + 100 + 12 = 117 -> part_alpha = 341
    // 3. part_beta:
    //    - LeafTwelveBeta (v12_beta, total_hits 30->31): 4 + 5 + 300 + 31 = 340
    //    - LeafTwo (v2, total_hits 40->41): 6 + 7 + 400 + 41 = 454 -> part_beta = 794
    // 4. part_reexported (v1, total_hits 12->13): 2 + 3 + 100 + 13 = 118
    // Total = 128 + 341 + 794 + 118 = 1381
    let expected_total = Value::I32(1381);

    let build_app_opts = |profile: BuildProfile, link_mode: LinkMode| {
        CompilationOptions::new()
            .with_profile(profile)
            .with_package_metadata("host_app", "1.0.0", "Complex 4-level host")
            .with_link_mode(link_mode)
            .with_verify_checksums(true)
            .with_dependency_spec(
                DependencyRequirement::new("core_state", PackageVersion::new(1, 0, 0))
                    .with_sha256(hash_v1.clone()),
            )
            .with_dependency_spec(
                DependencyRequirement::new("bridge_alpha", PackageVersion::new(1, 0, 0))
                    .with_sha256(bridge_alpha.compute_sha256())
                    .with_visibility(DependencyVisibility::Public),
            )
            .with_dependency_spec(
                DependencyRequirement::new("bridge_beta", PackageVersion::new(1, 0, 0))
                    .with_sha256(bridge_beta.compute_sha256())
                    .with_visibility(DependencyVisibility::Private),
            )
            .with_solver(solver_arc.clone())
            .with_source("main.slx", app_src)
    };

    // Check visible dictionary boundaries + Dynamic execution (verify_checksums = true)
    let mut dyn_ctx =
        CompilationContext::new(build_app_opts(BuildProfile::Debug, LinkMode::Dynamic));
    dyn_ctx
        .execute()
        .expect("dynamic compilation of 4-level 4-copy hierarchy must succeed");
    assert!(dyn_ctx.visible_packages.contains_key("leaf_v1"));
    assert!(!dyn_ctx.visible_packages.contains_key("leaf_v12b"));
    assert!(!dyn_ctx.visible_packages.contains_key("leaf_v2"));
    assert_eq!(dyn_ctx.visible_packages["core_state"].sha256, hash_v1);
    assert_eq!(
        dyn_ctx.options.dependency_binaries.len(),
        11,
        "all 11 distinct SHA-256 dependency binaries across all 5 levels must be mounted"
    );

    let dyn_program = dyn_ctx.emission_artifacts.expect("dyn artifacts").program;
    let rt_dyn = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(dyn_program)
            .with_entry_point("host_app::Main::main")
            .with_verify_checksums(true)
            .with_solver(solver_arc.clone()),
    )
    .expect("construct RuntimeContext for 4-level dynamic hierarchy");
    let mut dyn_vm = VirtualMachine::new(rt_dyn);
    assert_eq!(
        dyn_vm.run().expect("run 4-level dynamic hierarchy"),
        expected_total
    );

    // Check Static linking execution (verify_checksums = true)
    let mut static_ctx =
        CompilationContext::new(build_app_opts(BuildProfile::Release, LinkMode::Static));
    static_ctx
        .execute()
        .expect("static linking of 4-level 4-copy hierarchy must succeed");
    let static_program = static_ctx
        .emission_artifacts
        .expect("static artifacts")
        .program;
    let rt_static = RuntimeContext::new(
        RuntimeOptions::new()
            .with_binary(static_program)
            .with_entry_point("host_app::Main::main")
            .with_verify_checksums(true),
    )
    .expect("construct RuntimeContext for 4-level static hierarchy");
    let mut static_vm = VirtualMachine::new(rt_static);
    assert_eq!(
        static_vm.run().expect("run 4-level static hierarchy"),
        expected_total
    );
}
