//! CastExpression Conformance Tests (SPEC-0001 §14, TESTS.md Section 4.6).

#![forbid(unsafe_code)]

use solix_compilation::BuildProfile;
use solix_compilation::CompilationContext::{CompilationContext, CompilationOptions};
use solix_compilation::pipeline::CompilationPipeline;
use solix_runtime::exceptions::RuntimeErrorCode;
use solix_runtime::value::model::Value;
use solix_tests::common::{assert_compile_error, assert_runtime_error, compile_and_run};

#[test]
fn test_case_3_1_valid_downcast() {
    let code = r#"
        class Animal {
            public virtual int32 speak() { return 1; }
        }
        class Dog extends Animal {
            public override int32 speak() { return 7; }
        }

        int32 main() {
            Animal a = new Dog();
            Dog d = (Dog)a;
            return d.speak();
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(7));
}

#[test]
fn test_case_3_2_numeric_widening_and_narrowing_conversions() {
    let code = r#"
        int32 main() {
            int32 small = 42;
            int64 big = (int64)small;
            int8 tiny = (int8)small;
            return (big == 42 && tiny == 42) ? 0 : 1;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_4_casting_null_literal_to_reference_type() {
    let code = r#"
        class Person {}

        int32 main() {
            Person p = (Person)null;
            return p == null ? 0 : 1;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_4_1_bad_downcast_runtime_fault() {
    let code = r#"
        class Animal {
            public virtual int32 speak() { return 1; }
        }
        class Dog extends Animal {
            public override int32 speak() { return 7; }
        }
        class Cat extends Animal {
            public override int32 speak() { return 3; }
        }

        int32 main() {
            Animal a = new Cat();
            Dog d = (Dog)a;
            return 0;
        }
    "#;
    assert_runtime_error(code, RuntimeErrorCode::InvalidCast);
}

#[test]
fn test_case_4_2_compile_time_rejection_of_unrelated_class_cast() {
    // E0207: Cannot cast between unrelated types 'Cat' and 'Dog'
    let code = r#"
        class Cat {}
        class Dog {}

        void test() {
            Cat c = new Cat();
            Dog d = (Dog)c;
        }
    "#;
    assert_compile_error(code, "unrelated");
}

#[test]
fn test_case_4_4_cast_expression_with_non_type_identifier() {
    let code = r#"
        void test(int32 x) {
            int32 y = (123)x;
        }
    "#;
    assert_compile_error(code, "E0193");
}

#[test]
fn test_issue_464_full_10x10_numeric_cast_and_widening_matrix() {
    let types = [
        ("int8", "i8"),
        ("int16", "i16"),
        ("int32", "i32"),
        ("int64", "i64"),
        ("uint8", "u8"),
        ("uint16", "u16"),
        ("uint32", "u32"),
        ("uint64", "u64"),
        ("float32", "f32"),
        ("float64", "f64"),
    ];

    let mut body = String::from(
        "
        int8 src_i8 = 7;
        int16 src_i16 = 7;
        int32 src_i32 = 7;
        int64 src_i64 = 7;
        uint8 src_u8 = 7;
        uint16 src_u16 = 7;
        uint32 src_u32 = 7;
        uint64 src_u64 = 7;
        float32 src_f32 = 7.0;
        float64 src_f64 = 7.0;
        ",
    );

    for (src_ty, src_tag) in &types {
        for (dst_ty, dst_tag) in &types {
            let var_name = format!("cast_{src_tag}_to_{dst_tag}");
            body.push_str(&format!(
                "        {dst_ty} {var_name} = ({dst_ty})src_{src_tag};\n"
            ));
            if dst_ty.starts_with("float") {
                body.push_str(&format!("        if ({var_name} != 7.0) return 1;\n"));
            } else {
                body.push_str(&format!("        if ({var_name} != 7) return 1;\n"));
            }
            let _ = src_ty;
        }
    }

    // Also verify automatic lossless widening without explicit casts + float->int runtime casts
    body.push_str(
        r#"
        int16 w_i8_i16 = src_i8;
        int32 w_i8_i32 = src_i8;
        int64 w_i8_i64 = src_i8;
        float32 w_i8_f32 = src_i8;
        float64 w_i8_f64 = src_i8;
        int32 w_i16_i32 = src_i16;
        int64 w_i16_i64 = src_i16;
        float32 w_i16_f32 = src_i16;
        float64 w_i16_f64 = src_i16;
        int64 w_i32_i64 = src_i32;
        float64 w_i32_f64 = src_i32;
        uint16 w_u8_u16 = src_u8;
        uint32 w_u8_u32 = src_u8;
        uint64 w_u8_u64 = src_u8;
        int16 w_u8_i16 = src_u8;
        int32 w_u8_i32 = src_u8;
        int64 w_u8_i64 = src_u8;
        float32 w_u8_f32 = src_u8;
        float64 w_u8_f64 = src_u8;
        uint32 w_u16_u32 = src_u16;
        uint64 w_u16_u64 = src_u16;
        int32 w_u16_i32 = src_u16;
        int64 w_u16_i64 = src_u16;
        float32 w_u16_f32 = src_u16;
        float64 w_u16_f64 = src_u16;
        uint64 w_u32_u64 = src_u32;
        int64 w_u32_i64 = src_u32;
        float64 w_u32_f64 = src_u32;
        float64 w_f32_f64 = src_f32;
        int64 sum_wide = w_i8_i16 + w_i8_i32 + w_i8_i64 + w_i16_i32 + w_i16_i64 + w_i32_i64
            + w_u8_u16 + w_u8_u32 + w_u8_u64 + w_u8_i16 + w_u8_i32 + w_u8_i64
            + w_u16_u32 + w_u16_u64 + w_u16_i32 + w_u16_i64 + w_u32_u64 + w_u32_i64;
        if (sum_wide != 126) return 2;
        if (w_i8_f32 + w_i8_f64 + w_i16_f32 + w_i16_f64 + w_i32_f64 + w_u8_f32 + w_u8_f64 + w_u16_f32 + w_u16_f64 + w_u32_f64 + w_f32_f64 != 77.0) return 3;

        uint32 u32_from_f64 = (uint32)16.0;
        int32 i32_from_f64 = (int32)16.7;
        if (u32_from_f64 != 16 || i32_from_f64 != 16) return 4;
        return 0;
        "#,
    );

    let program = format!("int32 main() {{\n{body}\n}}");
    let (res, _) = compile_and_run(&program);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_issue_464_lossy_narrowing_without_cast_warns_w0503() {
    let code = r#"
        void test(float64 big_val) {
            int32 narrowed = big_val;
        }
    "#;
    let options = CompilationOptions::new()
        .with_source("narrow.slx", code)
        .with_profile(BuildProfile::Debug);
    let mut context = CompilationContext::new(options);
    CompilationPipeline::for_profile(BuildProfile::Debug)
        .execute(&mut context)
        .expect("implicit narrowing should compile with W0503");
    assert!(
        context
            .warnings
            .iter()
            .any(|loc| loc.warning.error_code() == "W0503"),
        "expected W0503 warning, got {:?}",
        context.warnings
    );
}

#[test]
fn test_issue_466_invalid_primitive_and_object_casts_rejected_at_compile_time() {
    assert_compile_error("void test() { int32 x = (int32)\"hello\"; }", "E0269");
    assert_compile_error("void test() { string s = (string)42; }", "E0269");
    assert_compile_error("void test() { bool b = (bool)123; }", "E0269");
    assert_compile_error(
        "class Box {} void test(Box b) { int32 x = (int32)b; }",
        "E0269",
    );
    assert_compile_error("class Box {} void test() { Box b = (Box)42; }", "E0269");
}
