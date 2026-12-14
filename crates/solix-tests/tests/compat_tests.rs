//! Permanent backward-compatibility and forward-rejection test suite (v4.0.0+ freeze).

use solix_common::bytecode::{
    BinaryProgram, CompiledFunction, Instruction, OpCode, VERSION_MAJOR, VERSION_MINOR,
};
use solix_common::diagnostics::emission::EmissionError;
use solix_common::diagnostics::manifest::ManifestError;
use solix_common::project::{ProjectManifest, SUPPORTED_MANIFEST_VERSION};
use solix_common::types::{PrimitiveKind, Type};
use solix_compilation::CompilationContext::CompilationContext;
use solix_compilation::{CompilationOptions, CompilationPipeline};
use solix_ffi::SOLIX_FFI_ABI_VERSION;
use solix_runtime::{JitMode, RuntimeContext, RuntimeOptions, Value, VirtualMachine};

const GOLDEN_V1_0_SLXB: &[u8] = include_bytes!("compat/fixtures/golden_v1_0.slxb");
const GOLDEN_V1_1_SLXB: &[u8] = include_bytes!("compat/fixtures/golden_v1_1.slxb");
const GOLDEN_V1_2_SLXB: &[u8] = include_bytes!("compat/fixtures/golden_v1_2.slxb");

fn build_minimal_program(version_minor: u16, compiler_version: (u16, u16, u16)) -> BinaryProgram {
    let mut prog = BinaryProgram::new();
    prog.version_minor = version_minor;
    prog.compiler_version = compiler_version;
    prog.entry_point = Some("compat::main".to_string());
    prog.entry_point_symbol = Some("compat::main".to_string());
    prog.entry_point_id = Some(0);

    let mut main_fn = CompiledFunction::new("compat::main", 0, 0, 1);
    main_fn.return_type = Type::Primitive(PrimitiveKind::Int32);
    main_fn
        .instructions
        .push(Instruction::format_b(OpCode::LoadI32, 0, 0, 42));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::ReturnValue, 0, 0, 0, 0));
    prog.functions.push(main_fn);
    prog
}

fn execute_bytes(bytes: &[u8], jit_mode: JitMode) -> Value {
    let opts = RuntimeOptions::default()
        .with_binary_bytes(bytes)
        .expect("load compatible binary")
        .with_jit_mode(jit_mode);
    let ctx = RuntimeContext::new(opts).expect("create runtime context");
    let mut vm = VirtualMachine::new(ctx);
    vm.run().expect("execute compatible binary")
}

#[test]
fn test_positive_golden_slxb_v1_0_v1_1_v1_2_backward_compat_interp_and_jit() {
    for (label, bytes, expected_minor) in [
        ("v1.0", GOLDEN_V1_0_SLXB, 0u16),
        ("v1.1", GOLDEN_V1_1_SLXB, 1u16),
        ("v1.2", GOLDEN_V1_2_SLXB, 2u16),
    ] {
        let decoded = BinaryProgram::from_bytes(bytes).unwrap_or_else(|e| {
            panic!("failed to decode golden {label}: {e}");
        });
        assert_eq!(decoded.version_major, 1, "{label} major");
        assert_eq!(decoded.version_minor, expected_minor, "{label} minor");
        assert!(
            decoded.check_compiler_compatibility().is_ok(),
            "{label} must pass compiler compatibility check"
        );

        assert_eq!(
            execute_bytes(bytes, JitMode::Off),
            Value::I32(42),
            "{label} interpreter execution"
        );
        assert_eq!(
            execute_bytes(bytes, JitMode::Eager),
            Value::I32(42),
            "{label} eager JIT execution"
        );
    }
}

#[test]
fn test_negative_future_bytecode_version_rejected() {
    for (major, minor) in [(VERSION_MAJOR, VERSION_MINOR + 1), (VERSION_MAJOR + 1, 0)] {
        let mut bytes =
            build_minimal_program(VERSION_MINOR, BinaryProgram::current_compiler_version())
                .to_bytes();
        bytes[4..6].copy_from_slice(&major.to_le_bytes());
        bytes[6..8].copy_from_slice(&minor.to_le_bytes());

        let err =
            BinaryProgram::from_bytes(&bytes).expect_err("must reject future bytecode version");
        assert_eq!(err.error_code(), "E0306");
        assert!(matches!(err, EmissionError::UnsupportedVersion { .. }));

        let rt_err = RuntimeOptions::default()
            .with_binary_bytes(&bytes)
            .expect_err("runtime must reject future bytecode version");
        assert!(
            rt_err
                .to_string()
                .contains("Unsupported binary container version"),
            "unexpected error: {rt_err}"
        );
    }
}

#[test]
fn test_negative_future_compiler_version_rejected_by_runtime_and_compiler() {
    let future = (99u16, 0u16, 0u16);
    let mut future_lib = build_minimal_program(VERSION_MINOR, future);
    future_lib.package_name = "future_lib".to_string();
    future_lib.package_version = "1.0.0".to_string();
    future_lib.export_manifest.package_name = "future_lib".to_string();
    future_lib.export_manifest.package_version = "1.0.0".to_string();
    let future_bytes = future_lib.to_bytes();

    // 1. Direct check on BinaryProgram
    let decoded = BinaryProgram::from_bytes(&future_bytes).expect("header still parses");
    assert_eq!(decoded.compiler_version, future);
    let compat_err = decoded
        .check_compiler_compatibility()
        .expect_err("must reject higher compiler_version");
    assert_eq!(compat_err.error_code(), "E0335");
    assert!(matches!(
        compat_err,
        EmissionError::IncompatibleCompilerVersion { .. }
    ));

    // 2. Runtime rejection via with_binary_bytes and RuntimeContext::new
    let opts_err = RuntimeOptions::default()
        .with_binary_bytes(&future_bytes)
        .expect_err("with_binary_bytes must reject future compiler_version");
    assert!(
        opts_err.to_string().contains("v99.0.0"),
        "unexpected opts error: {opts_err}"
    );

    let ctx_err = RuntimeContext::new(RuntimeOptions::default().with_binaries([decoded.clone()]))
        .expect_err("RuntimeContext::new must reject preloaded future compiler_version");
    assert!(
        ctx_err.to_string().contains("v99.0.0"),
        "unexpected ctx error: {ctx_err}"
    );

    // 3. Compiler rejection when compiling against a future-compiler dependency
    let main_src = r#"
package app;
import future_lib;
public int32 main() {
    return 0;
}
"#;
    let mut compile_opts = CompilationOptions::default();
    compile_opts.dependency_binaries.push(decoded);
    let mut comp_ctx = CompilationContext::new(compile_opts);
    comp_ctx
        .add_source("main.slx", main_src)
        .expect("add main.slx");
    let mut pipeline = CompilationPipeline::standard();
    let diags = pipeline
        .execute(&mut comp_ctx)
        .expect_err("compiler must reject dependency from newer compiler");
    assert!(
        diags
            .iter()
            .any(|d| d.error_code() == "E0289" && d.to_string().contains("v99.0.0")),
        "expected E0289 mentioning v99.0.0, got: {diags:?}"
    );
}

#[test]
fn test_negative_incompatible_manifest_version_rejected() {
    assert_eq!(SUPPORTED_MANIFEST_VERSION, 1);

    let future_yaml = r#"
manifest_version: 99
configuration:
  name: compat_pkg
  version: "1.0.0"
profiles:
  release:
    entrypoint: Main::main
"#;
    let err =
        ProjectManifest::from_yaml_str(future_yaml).expect_err("reject future manifest_version");
    assert_eq!(err.error_code(), "E0406");
    assert!(matches!(
        err,
        EmissionError::Manifest(ref inner) if matches!(**inner, ManifestError::UnsupportedManifestVersion { found: 99, .. })
    ));

    let zero_yaml = future_yaml.replace("manifest_version: 99", "manifest_version: 0");
    let zero_err =
        ProjectManifest::from_yaml_str(&zero_yaml).expect_err("reject manifest_version 0");
    assert_eq!(zero_err.error_code(), "E0406");
}

#[test]
fn test_frozen_c_abi_versions() {
    assert_eq!(SOLIX_FFI_ABI_VERSION, 1);

    let embed_header = include_str!("../../../embed/c/include/solix_embed.h");
    assert!(
        embed_header.contains("#define SOLIX_EMBED_ABI_VERSION UINT32_C(1)"),
        "SOLIX_EMBED_ABI_VERSION must remain frozen at 1"
    );
}

#[test]
#[ignore = "generator helper for golden .slxb fixtures"]
fn generate_golden_fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat/fixtures");
    std::fs::create_dir_all(&dir).expect("create fixtures dir");
    std::fs::write(
        dir.join("golden_v1_0.slxb"),
        build_minimal_program(0, (0, 0, 0)).to_bytes(),
    )
    .expect("write v1.0");
    std::fs::write(
        dir.join("golden_v1_1.slxb"),
        build_minimal_program(1, (0, 0, 0)).to_bytes(),
    )
    .expect("write v1.1");
    std::fs::write(
        dir.join("golden_v1_2.slxb"),
        build_minimal_program(2, (3, 9, 0)).to_bytes(),
    )
    .expect("write v1.2");
}
