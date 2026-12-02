//! ExpressionStatement Conformance Tests (SPEC-0001 §12, TESTS.md Section 2.5).

#![forbid(unsafe_code)]

use solix_runtime::{RuntimeContext, RuntimeError, RuntimeOptions, Value, VirtualMachine};
use solix_tests::common::{assert_compile_error, compile_and_run, compile_source};

#[test]
fn test_case_3_1_method_calls_and_assignments() {
    let code = r#"
        int32 main() {
            int32 x = 0;
            x = 10;
            x++;
            return x;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(11));
}

#[test]
fn test_case_3_2_immediate_temporary_reclamation() {
    let code = r#"
        class Res {
            public int32 val;
            public Res(int32 v) { this.val = v; }
        }
        Res generate() { return new Res(42); }
        int32 main() {
            generate();
            return 0;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_3_chained_fluent_method_calls() {
    let code = r#"
        class Builder {
            public int32 val;
            public Builder add(int32 x) { this.val += x; return this; }
        }

        int32 main() {
            Builder b = new Builder();
            b.add(10).add(20).add(30);
            return b.val == 60 ? 0 : 1;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_4_1_missing_semicolon() {
    // Error: E0100 (ParsingError)
    let code = r#"
        void test() {
            int32 x = 0;
            x = 10
        }
    "#;
    assert_compile_error(code, ";");
}

#[test]
fn test_case_4_2_method_call_on_null_reference_runtime_fault() {
    // Runtime Error: NullReferenceAccess
    let code = r#"
        class Res {
            public int32 get_val() { return 10; }
        }
        int32 main() {
            Res r = null;
            return r.get_val();
        }
    "#;
    let program = compile_source(code);
    let options = RuntimeOptions::new().with_binary(program);
    let context = RuntimeContext::new(options).unwrap();
    let mut vm = VirtualMachine::new(context);
    let err = vm.run().unwrap_err();
    assert!(matches!(err, RuntimeError::NullReferenceAccess));
}

#[test]
fn test_case_4_3_incomplete_expression_statement() {
    // Error: E0100 (ParsingError)
    let code = r#"
        void test() {
            int32 x = ;
        }
    "#;
    assert_compile_error(code, "expression");
}

#[test]
fn test_case_4_4_expression_statement_directly_in_class_body() {
    // Error: E0100 (ParsingError)
    let code = r#"
        class BadClass {
            10 + 20;
        }
    "#;
    assert_compile_error(code, "class");
}

#[test]
fn test_case_3_4_issue_388_valid_side_effect_expression_statements() {
    let code = r#"
        class Tracker {
            public static int32 total = 0;
            public int32 value;
            public Tracker(int32 initial) { this.value = initial; }
            public static void step() { Tracker::total += 1; }
        }

        void increment_global() {
            Tracker::total += 2;
        }

        int32 main() {
            int32 counter = 0;
            counter = 10;
            counter++;
            ++counter;
            counter--;
            increment_global();
            Tracker::step();
            new Tracker(5);
            new int32[3];
            return counter + Tracker::total;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(14));
}

#[test]
fn test_case_4_5_issue_388_bare_local_function_identifier_rejected_e0324() {
    let code = r#"
        void init_audio() {}

        int32 main() {
            init_audio;
            return 0;
        }
    "#;
    assert_compile_error(code, "E0324");
    let diagnostics = solix_tests::common::compile_source_get_diagnostics(code);
    assert!(
        diagnostics
            .iter()
            .any(|diag| diag.to_string().contains("did you mean 'init_audio()'")),
        "expected function-call suggestion, got: {diagnostics:?}"
    );
}

#[test]
fn test_case_4_6_issue_388_bare_static_method_identifier_rejected_e0324() {
    let code = r#"
        class Audio {
            public static void init_device() {}
        }

        int32 main() {
            Audio::init_device;
            return 0;
        }
    "#;
    assert_compile_error(code, "E0324");
    let diagnostics = solix_tests::common::compile_source_get_diagnostics(code);
    assert!(
        diagnostics.iter().any(|diag| diag
            .to_string()
            .contains("did you mean 'Audio::init_device()'")),
        "expected method-call suggestion, got: {diagnostics:?}"
    );
}

#[test]
fn test_case_4_7_issue_388_bare_imported_external_function_rejected_in_debug_and_release() {
    use solix_compilation::BuildProfile;
    use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
    use solix_compilation::pipeline::CompilationPipeline;

    let audio_lib = r#"
        package audio;
        public void InitAudioDevice() {}
    "#;
    let consumer = r#"
        package game;
        import audio.*;

        public class Main {
            public static int32 main() {
                InitAudioDevice;
                return 0;
            }
        }
    "#;

    solix_tests::common::assert_compile_sources_error(
        &[("audio.slx", audio_lib), ("main.slx", consumer)],
        "E0324",
    );

    // Explicitly verify Release profile also rejects rather than DCE-silencing it
    let options = CompilationOptions::new()
        .with_profile(BuildProfile::Release)
        .with_source("audio.slx", audio_lib)
        .with_source("main.slx", consumer);
    let mut pipeline = CompilationPipeline::standard();
    let mut context = CompilationContext::new(options);
    let errs = pipeline
        .execute(&mut context)
        .expect_err("bare imported function must fail in release too");
    assert!(
        errs.iter()
            .any(|diag| diag.error_code() == "E0324"
                && diag.to_string().contains("InitAudioDevice()")),
        "expected E0324 in release profile, got: {errs:?}"
    );
}

#[test]
fn test_case_4_8_issue_388_non_side_effecting_expressions_rejected_e0324() {
    let bare_var = r#"
        int32 main() {
            int32 counter = 5;
            counter;
            return 0;
        }
    "#;
    assert_compile_error(bare_var, "E0324");

    let bare_literal = r#"
        int32 main() {
            42;
            return 0;
        }
    "#;
    assert_compile_error(bare_literal, "E0324");

    let bare_binary = r#"
        int32 main() {
            int32 x = 1;
            x + 1;
            return 0;
        }
    "#;
    assert_compile_error(bare_binary, "E0324");

    let bare_enum = r#"
        enum Color { Red, Green }
        int32 main() {
            Color::Red;
            return 0;
        }
    "#;
    assert_compile_error(bare_enum, "E0324");
}
