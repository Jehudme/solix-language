//! BinaryExpression Conformance Tests (SPEC-0001 §14, TESTS.md Section 4.5).

#![forbid(unsafe_code)]

use solix_runtime::exceptions::RuntimeErrorCode;
use solix_runtime::value::model::Value;
use solix_tests::common::{assert_compile_error, assert_runtime_error, compile_and_run};

#[test]
fn test_case_3_1_short_circuit_logical_and() {
    let code = r#"
        int32 main() {
            bool result = false && (10 / 0 == 0);
            return result ? 1 : 0;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_2_short_circuit_logical_or() {
    let code = r#"
        class Main {
            static int32 side_effects = 0;
            static bool get_false() { Main::side_effects = Main::side_effects + 1; return false; }
            static bool get_true() { Main::side_effects = Main::side_effects + 1; return true; }

            public static int32 main() {
                bool res = Main::get_true() || Main::get_false();
                return (res && Main::side_effects == 1) ? 0 : 1;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_3_relational_comparisons() {
    let code = r#"
        int32 main() {
            int32 a = 10;
            int32 b = 20;
            if (a < b && a <= 10 && b > a && b >= 20) {
                return 0;
            }
            return 1;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_3_4_extreme_boundary_arithmetic_and_signed_limits() {
    let code = r#"
        int32 main() {
            int64 min64 = -9223372036854775808L;
            int64 divResult = min64 / -1;
            int64 modResult = min64 % -1;

            int64 max64 = 9223372036854775807L;
            int64 divMax = max64 / -1;

            int32 min32 = -2147483648;
            int32 div32 = min32 / 2;

            if (divResult == min64 && modResult == 0 &&
                divMax == -max64 && div32 == -1073741824) {
                return 0;
            }
            return 1;
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}

#[test]
fn test_case_4_1_division_by_zero_runtime_fault() {
    let code = r#"
        int32 main() {
            int32 x = 10 / 0;
            return x;
        }
    "#;
    assert_runtime_error(code, RuntimeErrorCode::DivideByZero);
}

#[test]
fn test_case_4_2_incompatible_arithmetic_types() {
    // E0203: Operator '+' incompatible types
    let code = r#"
        void test() {
            int32 x = 10 + true;
        }
    "#;
    assert_compile_error(code, "+");
}

#[test]
fn test_issue_463_float32_and_float64_arithmetic_compound_and_literals() {
    let code = r#"
        class Vec3 {
            public float32 x = 1.0;
            public float32 y = 2.0;
        }

        class Main {
            public static float32 scale_f32(float32 val) {
                return val * 0.5 + 1.0;
            }

            public static int32 main() {
                float32 a = 5.5;
                float32 b = 2.0;
                float32 sum = a + b;
                float32 diff = a - b;
                float32 prod = a * b;
                float32 quot = a / b;
                float32 rem = a % b;
                float32 pos_a = +a;
                float32 neg_a = -a;
                a += 1.5;
                a -= 0.5;
                a *= 2.0;
                a /= 2.0;
                a %= 4.0;
                a++;
                a--;

                float32 lit_expr = 0.5 * 2.0;
                float32 mixed = Main::scale_f32(4.0) + 2;

                Vec3 vec = new Vec3();
                float32 dt = 0.25;
                float32 speed = 8.0;
                vec.x += dt * speed;
                vec.y %= 1.5;

                float64[] arr = new float64[2];
                arr[0] = 10.5;
                arr[0] %= 4.0;
                arr[0] += 1.5;
                arr[1] = -arr[0];

                bool ok = sum == 7.5
                    && diff == 3.5
                    && prod == 11.0
                    && quot == 2.75
                    && rem == 1.5
                    && pos_a == 5.5
                    && neg_a == -5.5
                    && a == 2.5
                    && lit_expr == 1.0
                    && mixed == 5.0
                    && vec.x == 3.0
                    && vec.y == 0.5
                    && arr[0] == 4.0
                    && arr[1] == -4.0;
                return ok ? 0 : 1;
            }
        }
    "#;
    let (res, _) = compile_and_run(code);
    assert_eq!(res, Value::I32(0));
}
