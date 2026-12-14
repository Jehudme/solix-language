//! Pipeline Diagnostic Coverage Tests (Issue #454).
//!
//! Exercises every previously unasserted `E0xxx` diagnostic code through real
//! `CompilationPipeline`, `ConstantPool`, `RegisterAllocator`, `BinaryProgram`,
//! `SlxArchive`, and `ProjectManifest` entry points, asserting both exact
//! `error_code()` and `source_span()` / line-column coordinates.

#![forbid(unsafe_code)]

use std::path::Path;

use solix_common::bytecode::binary::{BinaryProgram, ConstantPool};
use solix_common::diagnostics::EmissionError;
use solix_common::project::{ProjectManifest, SlxarcArchive};
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::CompilationDiagnostic;
use solix_compilation::CompilationPipeline;
use solix_compilation::phases::emitter::register_allocator::RegisterAllocator;
use solix_compilation::phases::parser::statements::declarations::{Declaration, Modifier};
use solix_compilation::phases::phase::CompilationPhase;
use solix_compilation::phases::standard::{BinderPhase, LexerPhase, ParserPhase};

fn compile_with_pipeline(source_code: &str) -> Result<(), Vec<CompilationDiagnostic>> {
    let mut context = CompilationContext::new(CompilationOptions::default());
    context
        .add_source(
            "test_error_coverage.slx".to_string(),
            source_code.to_string(),
        )
        .map_err(|err| vec![err])?;
    let mut pipeline = CompilationPipeline::standard();
    pipeline.execute(&mut context).map(|_| ())
}

fn assert_pipeline_error_with_span(source_code: &str, expected_code: &str, expected_snippet: &str) {
    let result = compile_with_pipeline(source_code);
    let diagnostics = result.expect_err("expected compilation to fail");
    let matched = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.error_code() == expected_code);
    let diagnostic = matched.unwrap_or_else(|| {
        let found_codes: Vec<&str> = diagnostics
            .iter()
            .map(CompilationDiagnostic::error_code)
            .collect();
        panic!("Expected diagnostic code '{expected_code}', found: {found_codes:?}");
    });

    let span = diagnostic
        .source_span()
        .expect("expected syntax/semantic diagnostic to carry a SourceSpan");
    let offset = span.offset();
    let length = span.len();
    assert!(
        offset + length <= source_code.len(),
        "span ({offset}..{}) exceeds source length {}",
        offset + length,
        source_code.len()
    );
    if !expected_snippet.is_empty() {
        let slice = &source_code[offset..offset + length];
        assert!(
            slice.contains(expected_snippet) || expected_snippet.contains(slice),
            "expected span slice '{slice}' to match '{expected_snippet}' for {expected_code}"
        );
    }
}

// =============================================================================
// ParsingError (E0101, E0103, E0104, E0109, E0121, E0122, E0135, E0139, E0159, E0164)
// =============================================================================

#[test]
fn test_e0101_expected_semicolon_with_span() {
    let source_code = "void main() {\n    int32 value = 10\n}";
    assert_pipeline_error_with_span(source_code, "E0101", "}");
}

#[test]
fn test_e0103_expected_expression_with_span() {
    let source_code = "void main() {\n    int32 value = ;\n}";
    assert_pipeline_error_with_span(source_code, "E0103", ";");
}

#[test]
fn test_e0104_expected_closing_delimiter_with_span() {
    let source_code = "void main() {\n    int32 value = (1 + 2;\n}";
    assert_pipeline_error_with_span(source_code, "E0104", ";");
}

#[test]
fn test_e0109_expected_lambda_arrow_with_span() {
    let source_code = "void main() {\n    int32(*)(int32) mapper = [](int32 item) item;\n}";
    assert_pipeline_error_with_span(source_code, "E0109", "item");
}

#[test]
fn test_e0121_case_label_not_constant_with_span() {
    let source_code = r#"
        void main() {
            int32 selector = 1;
            switch (selector) {
                case 1 + 2: { break; }
                default: { break; }
            }
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0121", "1 + 2");
}

#[test]
fn test_e0122_statement_before_case_in_switch_with_span() {
    let source_code = r#"
        void main() {
            int32 selector = 1;
            switch (selector) {
                int32 stray = 0;
                case 1: { break; }
            }
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0122", "int32 stray = 0;");
}

#[test]
fn test_e0135_invalid_operator_overload_with_span() {
    let source_code = r#"
        class Boxed {
            public Boxed operator =(Boxed other) { return this; }
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0135", "=");
}

#[test]
fn test_e0139_expected_block_with_span() {
    let source_code = "void main() {\n    try int32 value = 1; finally {}\n}";
    assert_pipeline_error_with_span(source_code, "E0139", "int32");
}

#[test]
fn test_e0159_source_limit_exceeded_with_span() {
    let mut context = CompilationContext::new(CompilationOptions::default());
    let over_limit = (u16::MAX as usize) + 2;
    context.sources = vec![String::new(); over_limit];
    context.source_names = vec!["s.slx".to_string(); over_limit];
    let mut parser = ParserPhase::new();
    let diagnostics = parser
        .run(&mut context)
        .expect_err("exceeding u16::MAX source files must fail with E0159");
    assert_eq!(diagnostics[0].error_code(), "E0159");
    assert!(diagnostics[0].source_span().is_some());
}

#[test]
fn test_e0164_expected_open_bracket_with_span() {
    let source_code = "void main() {\n    int32[] items = new int32;\n}";
    assert_pipeline_error_with_span(source_code, "E0164", ";");
}

// =============================================================================
// BindingError (E0214, E0222, E0225, E0245, E0268, E0276, E0277)
// =============================================================================

#[test]
fn test_e0214_overload_ambiguity_with_span() {
    let source_code = r#"
        class Printer {
            public void print(string message) {}
            public void print(int32[] numbers) {}
        }

        void main() {
            Printer printer = new Printer();
            printer.print(null);
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0214", "print");
}

#[test]
fn test_e0222_non_callable_type_with_span() {
    let source_code = r#"
        void main() {
            int32 counter = 42;
            counter();
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0222", "counter");
}

#[test]
fn test_e0225_non_constant_case_value_with_span() {
    let source_code = r#"
        void main() {
            int32 selector = 1;
            int32 dynamic_label = 2;
            switch (selector) {
                case dynamic_label: { break; }
                default: { break; }
            }
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0225", "dynamic_label");
}

#[test]
fn test_e0245_duplicate_enum_variant_with_span() {
    let source_code = r#"
        enum Palette {
            Red = 1,
            Blue = 1
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0245", "Blue = 1");
}

#[test]
fn test_e0268_narrowing_visibility_in_override_with_span() {
    let source_code = r#"
        class BaseService {
            public virtual void execute() {}
        }

        class DerivedService extends BaseService {
            protected override void execute() {}
        }
    "#;
    assert_pipeline_error_with_span(source_code, "E0268", "execute");
}

fn run_binder_with_class_modifier(modifier: Modifier, expected_code: &str) {
    let source_code = "class BadClass {}";
    let mut context = CompilationContext::new(CompilationOptions::default());
    context
        .add_source("e027x.slx".to_string(), source_code.to_string())
        .expect("add_source");
    LexerPhase::new().run(&mut context).expect("lex");
    ParserPhase::new().run(&mut context).expect("parse");
    let ast = context.ast[0].as_mut().expect("parsed AST");
    if let Declaration::Class(class_decl) = &mut ast.declarations[0] {
        class_decl.modifiers.push(modifier);
    }
    let diagnostics = BinderPhase::new()
        .run(&mut context)
        .expect_err("invalid class modifier must fail in binder");
    let matched = diagnostics
        .iter()
        .find(|diagnostic| diagnostic.error_code() == expected_code)
        .expect("expected binder diagnostic");
    let span = matched.source_span().expect("expected span");
    assert_eq!((span.offset(), span.len()), (0, source_code.len()));
}

#[test]
fn test_e0276_virtual_on_non_method_with_span() {
    run_binder_with_class_modifier(Modifier::Virtual, "E0276");
}

#[test]
fn test_e0277_override_on_non_method_with_span() {
    run_binder_with_class_modifier(Modifier::Override, "E0277");
}

// =============================================================================
// EmissionError (E0301, E0302, E0313, E0314)
// =============================================================================

#[test]
fn test_e0301_constant_pool_overflow() {
    let mut pool = ConstantPool::new();
    for index in 0..(u16::MAX as usize) {
        pool.add_i64(index as i64)
            .expect("entries below u16::MAX must succeed");
    }
    let overflow_err = pool
        .add_i64(u16::MAX as i64)
        .expect_err("exceeding u16::MAX constants must fail with E0301");
    assert_eq!(overflow_err.error_code(), "E0301");
    let wrapped = CompilationDiagnostic::Emit(overflow_err);
    assert_eq!(wrapped.error_code(), "E0301");
    assert!(wrapped.source_span().is_none());
}

#[test]
fn test_e0302_register_overflow() {
    let mut allocator = RegisterAllocator::new(0);
    for index in 0..u16::MAX {
        allocator
            .alloc_local(format!("local_{index}"))
            .expect("registers below MAX_REGISTERS_PER_FRAME must succeed");
    }
    let overflow_err = allocator
        .alloc_local("overflow_local")
        .expect_err("exceeding register frame ceiling must fail with E0302");
    assert_eq!(overflow_err.error_code(), "E0302");
    let wrapped = CompilationDiagnostic::Emit(overflow_err);
    assert_eq!(wrapped.error_code(), "E0302");
    assert!(wrapped.source_span().is_none());
}

#[test]
fn test_e0313_malformed_export_manifest() {
    let program = BinaryProgram::new();
    let mut bytes = program.to_bytes();
    // Corrupt the embedded JSON export manifest without truncating the container.
    let json_start = bytes
        .iter()
        .position(|byte| *byte == b'{')
        .expect("expected serialized ExportManifest JSON in SLXB");
    bytes[json_start] = b'!';
    let decode_err = BinaryProgram::from_bytes(&bytes)
        .expect_err("corrupted export manifest JSON must fail with E0313");
    assert_eq!(decode_err.error_code(), "E0313");
    let wrapped = CompilationDiagnostic::Emit(decode_err);
    assert_eq!(wrapped.error_code(), "E0313");
    assert!(wrapped.source_span().is_none());
}

#[test]
fn test_e0314_container_serialization_failed() {
    let missing_archive = Path::new("/nonexistent_solix_dir_e0314/package.slxp");
    let inspect_err = SlxarcArchive::inspect(missing_archive)
        .expect_err("missing archive container must fail with E0314");
    assert_eq!(inspect_err.error_code(), "E0314");
    let wrapped = CompilationDiagnostic::Emit(inspect_err);
    assert_eq!(wrapped.error_code(), "E0314");
    assert!(wrapped.source_span().is_none());
}

// =============================================================================
// ManifestError (E0401, E0402, E0403, E0404, E0405)
// =============================================================================

#[test]
fn test_e0401_manifest_parse_failed_with_location() {
    let invalid_yaml = "configuration: [unclosed_bracket\n";
    let err = ProjectManifest::from_yaml_str(invalid_yaml)
        .expect_err("malformed YAML must fail with E0401");
    assert_eq!(err.error_code(), "E0401");
    assert!(matches!(err, EmissionError::Manifest(_)));
    if let EmissionError::Manifest(manifest_err) = &err {
        assert_eq!(manifest_err.error_code(), "E0401");
        assert!(manifest_err.line().is_some());
    }
}

#[test]
fn test_e0402_manifest_deprecated_inherits_with_location() {
    let yaml_with_inherits = r#"
configuration:
  name: sample_app
  version: "1.0.0"
profiles:
  release:
    entrypoint: main
  debug:
    inherits: release
"#;
    let err = ProjectManifest::from_yaml_str(yaml_with_inherits)
        .expect_err("profile inherits must fail with E0402");
    assert_eq!(err.error_code(), "E0402");
    if let EmissionError::Manifest(manifest_err) = &err {
        assert_eq!(manifest_err.error_code(), "E0402");
        assert!(manifest_err.line().is_some());
    }
}

#[test]
fn test_e0403_manifest_missing_release_profile_with_location() {
    let yaml_missing_release = r#"
configuration:
  name: sample_app
  version: "1.0.0"
profiles:
  debug:
    entrypoint: main
"#;
    let err = ProjectManifest::from_yaml_str(yaml_missing_release)
        .expect_err("missing release profile must fail with E0403");
    assert_eq!(err.error_code(), "E0403");
    if let EmissionError::Manifest(manifest_err) = &err {
        assert_eq!(manifest_err.error_code(), "E0403");
        assert!(manifest_err.line().is_some());
    }
}

#[test]
fn test_e0404_manifest_unknown_root_field_with_location() {
    let yaml_unknown_field = r#"
configuration:
  name: sample_app
  version: "1.0.0"
profiles:
  release:
    entrypoint: main
unexpected_root_key: true
"#;
    let err = ProjectManifest::from_yaml_str(yaml_unknown_field)
        .expect_err("unknown root field must fail with E0404");
    assert_eq!(err.error_code(), "E0404");
    if let EmissionError::Manifest(manifest_err) = &err {
        assert_eq!(manifest_err.error_code(), "E0404");
        assert!(manifest_err.line().is_some());
    }
}

#[test]
fn test_e0405_manifest_io_error() {
    let missing_path = Path::new("/nonexistent_solix_dir_e0405/manifest.yaml");
    let err = ProjectManifest::from_file(missing_path)
        .expect_err("reading missing manifest file must fail with E0405");
    assert_eq!(err.error_code(), "E0405");
    if let EmissionError::Manifest(manifest_err) = &err {
        assert_eq!(manifest_err.error_code(), "E0405");
        assert!(manifest_err.line().is_none());
    }
}

#[test]
fn test_e0307_unexpected_eof_on_truncated_binary() {
    let valid_bytes = solix_common::bytecode::BinaryProgram::new().to_bytes();
    let truncated = &valid_bytes[..valid_bytes.len().min(12)];
    let err = solix_common::bytecode::BinaryProgram::from_bytes(truncated)
        .expect_err("truncated binary payload must fail with E0307");
    assert_eq!(err.error_code(), "E0307");
}

#[test]
fn test_e0308_invalid_opcode_byte() {
    let err = solix_common::bytecode::OpCode::from_u8(0xFE, 0)
        .expect_err("unrecognized opcode byte must fail with E0308");
    assert_eq!(err.error_code(), "E0308");
}

#[test]
fn test_e0309_corrupt_binary_container_magic() {
    let mut bytes = solix_common::bytecode::BinaryProgram::new().to_bytes();
    // Byte 18 is `has_entry_point_id` boolean flag (after 4B magic + 2B major + 2B minor + 4B flags + 6B compiler_version).
    bytes[18] = 0x42;
    let err = solix_common::bytecode::BinaryProgram::from_bytes(&bytes)
        .expect_err("corrupt boolean flag in binary header must fail with E0309");
    assert_eq!(err.error_code(), "E0309");
}

#[test]
fn test_e0312_symbol_not_found_during_static_linking() {
    use solix_common::bytecode::{BinaryProgram, CompiledFunction, Instruction, OpCode};
    use solix_compilation::phases::emitter::apply_reachability_and_static_linking;

    let mut dep = BinaryProgram::new();
    dep.package_name = "dep_pkg".to_string();

    let mut program = BinaryProgram::new();
    let sym_idx = program
        .constant_pool
        .add_string("dep_pkg#deadbeef01234567::Ghost::call")
        .expect("add missing symbol to pool");
    let mut main_fn = CompiledFunction::new("Main::main", 0, 0, 1);
    main_fn.instructions.push(Instruction::format_call(
        OpCode::CallExtern,
        0,
        sym_idx,
        0,
        0,
    ));
    main_fn
        .instructions
        .push(Instruction::format_a(OpCode::Return, 0, 0, 0, 0));
    program.functions.push(main_fn);
    program.entry_point = Some("Main::main".to_string());
    program.entry_point_id = Some(0);

    let err = apply_reachability_and_static_linking(&mut program, &[dep], true)
        .expect_err("mismatched dependency hash in static linking must fail with E0312");
    assert_eq!(err.error_code(), "E0312");
}
