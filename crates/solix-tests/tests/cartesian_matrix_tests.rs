//! Exhaustive Cartesian Type x Operator x 4-Way Execution Matrix (#521).
//!
//! Tests every primitive & reference type (`int8`, `uint8`, `int16`, `uint16`,
//! `int32`, `uint32`, `int64`, `uint64`, `float32`, `float64`, `bool`, `char`,
//! `string`, nullable/ref) across arithmetic, comparison, bitwise, unary,
//! compound-assignment, and cast operators in all 4 execution modes:
//! - `-O0` (`BuildProfile::Debug`) + Interpreter (`JitMode::Off`)
//! - `-O3` (`BuildProfile::Release`) + Interpreter (`JitMode::Off`)
//! - `-O0` (`BuildProfile::Debug`) + JIT Eager (`JitMode::Eager`, strict)
//! - `-O3` (`BuildProfile::Release`) + JIT Eager (`JitMode::Eager`, strict)

#![forbid(unsafe_code)]

use solix_compilation::CompilationContext::{BuildProfile, CompilationContext, CompilationOptions};
use solix_runtime::{JitMode, RuntimeContext, RuntimeOptions, Value, VirtualMachine};

fn compile_source(source: &str, profile: BuildProfile) -> solix_common::bytecode::BinaryProgram {
    let options = CompilationOptions::new()
        .with_profile(profile)
        .with_source("matrix.slx", source);
    let mut context = CompilationContext::new(options);
    let result = context.execute();
    assert!(
        result.is_ok(),
        "Compilation failed under {profile:?}:\n{source}\nDiagnostics: {result:?}"
    );
    context
        .emission_artifacts
        .expect("emission artifacts")
        .program
}

fn run_binary(
    program: solix_common::bytecode::BinaryProgram,
    jit_mode: JitMode,
) -> (Result<i32, String>, Vec<String>) {
    let mut opts = RuntimeOptions::new()
        .with_binary(program)
        .with_jit_mode(jit_mode);
    if jit_mode != JitMode::Off {
        opts = opts.with_jit_strict(true);
    }
    let runtime = RuntimeContext::new(opts).expect("RuntimeContext");
    let mut vm = VirtualMachine::new(runtime);
    let outcome = match vm.run() {
        Ok(Value::I32(code)) => Ok(code),
        Ok(other) => Err(format!("unexpected return value: {other:?}")),
        Err(err) => Err(err.to_string()),
    };
    (outcome, vm.stdout.clone())
}

fn assert_4way_equivalent(source: &str, expected_code: i32) {
    let dbg_prog = compile_source(source, BuildProfile::Debug);
    let rel_prog = compile_source(source, BuildProfile::Release);

    let (o0_interp_res, o0_interp_out) = run_binary(dbg_prog.clone(), JitMode::Off);
    let (o3_interp_res, o3_interp_out) = run_binary(rel_prog.clone(), JitMode::Off);
    let (o0_jit_res, o0_jit_out) = run_binary(dbg_prog, JitMode::Eager);
    let (o3_jit_res, o3_jit_out) = run_binary(rel_prog, JitMode::Eager);

    assert_eq!(
        o0_interp_res,
        Ok(expected_code),
        "-O0 interp failed on:\n{source}"
    );
    assert_eq!(o3_interp_res, o0_interp_res, "-O3 interp diverged");
    assert_eq!(o0_jit_res, o0_interp_res, "-O0 JIT eager diverged");
    assert_eq!(o3_jit_res, o0_interp_res, "-O3 JIT eager diverged");

    assert_eq!(o3_interp_out, o0_interp_out, "-O3 interp stdout diverged");
    assert_eq!(o0_jit_out, o0_interp_out, "-O0 JIT stdout diverged");
    assert_eq!(o3_jit_out, o0_interp_out, "-O3 JIT stdout diverged");
}

#[test]
fn test_cartesian_signed_and_unsigned_integer_matrix_4way() {
    let int_types = [
        ("int8", "10", "3", true),
        ("uint8", "10", "3", false),
        ("int16", "100", "7", true),
        ("uint16", "100", "7", false),
        ("int32", "1000", "9", true),
        ("uint32", "1000", "9", false),
        ("int64", "10000", "11", true),
        ("uint64", "10000", "11", false),
    ];

    let mut body = String::new();
    for (idx, (ty, a_lit, b_lit, is_signed)) in int_types.iter().enumerate() {
        let code_base = (idx + 1) * 100;
        let unary_check = if *is_signed {
            format!(
                "        {ty} neg_{idx} = -a_{idx};\n        if ((int64)neg_{idx} >= 0) return {};\n",
                code_base + 99
            )
        } else {
            String::new()
        };
        body.push_str(&format!(
            r#"        {ty} a_{idx} = ({ty}){a_lit};
        {ty} b_{idx} = ({ty}){b_lit};
        {ty} add_{idx} = ({ty})(a_{idx} + b_{idx});
        {ty} sub_{idx} = ({ty})(a_{idx} - b_{idx});
        {ty} mul_{idx} = ({ty})(a_{idx} * b_{idx});
        {ty} div_{idx} = ({ty})(a_{idx} / b_{idx});
        {ty} mod_{idx} = ({ty})(a_{idx} % b_{idx});
        {ty} band_{idx} = ({ty})(a_{idx} & b_{idx});
        {ty} bor_{idx} = ({ty})(a_{idx} | b_{idx});
        {ty} bxor_{idx} = ({ty})(a_{idx} ^ b_{idx});
        {ty} shl_{idx} = ({ty})(a_{idx} << 1);
        {ty} shr_{idx} = ({ty})(a_{idx} >> 1);
        {ty} bitnot_{idx} = ({ty})(~b_{idx});
        {ty} comp_{idx} = a_{idx};
        comp_{idx} += b_{idx};
        comp_{idx} -= b_{idx};
        if (add_{idx} != ({ty})({a_lit} + {b_lit})) return {};
        if (sub_{idx} != ({ty})({a_lit} - {b_lit})) return {};
        if (mul_{idx} != ({ty})({a_lit} * {b_lit})) return {};
        if (div_{idx} != ({ty})({a_lit} / {b_lit})) return {};
        if (mod_{idx} != ({ty})({a_lit} % {b_lit})) return {};
        if (band_{idx} != ({ty})({a_lit} & {b_lit})) return {};
        if (bor_{idx} != ({ty})({a_lit} | {b_lit})) return {};
        if (bxor_{idx} != ({ty})({a_lit} ^ {b_lit})) return {};
        if (shl_{idx} != ({ty})({a_lit} << 1)) return {};
        if (shr_{idx} != ({ty})({a_lit} >> 1)) return {};
        if (comp_{idx} != a_{idx}) return {};
        if (!(a_{idx} > b_{idx} && a_{idx} >= b_{idx} && b_{idx} < a_{idx} && b_{idx} <= a_{idx} && a_{idx} != b_{idx})) return {};
        if (bitnot_{idx} == b_{idx}) return {};
{unary_check}"#,
            code_base + 1,
            code_base + 2,
            code_base + 3,
            code_base + 4,
            code_base + 5,
            code_base + 6,
            code_base + 7,
            code_base + 8,
            code_base + 9,
            code_base + 10,
            code_base + 11,
            code_base + 12,
            code_base + 13,
        ));
    }

    let source = format!(
        "public class Main {{\n    public static int32 main() {{\n{body}        return 0;\n    }}\n}}\n"
    );
    assert_4way_equivalent(&source, 0);
}

#[test]
fn test_cartesian_float_bool_char_string_nullable_and_casts_matrix_4way() {
    let source = r#"
public class Box {
    public int32 value;
    public Box(int32 v) {
        this.value = v;
    }
}

public class Main {
    public static bool flip(bool flag) {
        return !flag;
    }

    public static int32 main() {
        // float32 & float64 full operator matrix
        float32 f32a = 12.5f;
        float32 f32b = 2.5f;
        if (f32a + f32b != 15.0f) return 1;
        if (f32a - f32b != 10.0f) return 2;
        if (f32a * f32b != 31.25f) return 3;
        if (f32a / f32b != 5.0f) return 4;
        if (f32a % 4.0f != 0.5f) return 5;
        if (-f32b != -2.5f) return 6;
        f32a += f32b;
        f32a -= f32b;
        if (!(f32a > f32b && f32a >= f32b && f32b < f32a && f32b <= f32a && f32a != f32b)) return 7;

        float64 f64a = 15.5;
        float64 f64b = 2.5;
        if (f64a + f64b != 18.0) return 11;
        if (f64a - f64b != 13.0) return 12;
        if (f64a * f64b != 38.75) return 13;
        if (f64a / f64b != 6.2) return 14;
        if (f64a % 4.0 != 3.5) return 15;
        if (-f64b != -2.5) return 16;
        f64a += f64b;
        f64a -= f64b;
        if (!(f64a > f64b && f64a >= f64b && f64b < f64a && f64b <= f64a && f64a != f64b)) return 17;

        // Cross-type numeric casts
        int32 ci = (int32)f64a;
        float64 cf = (float64)ci;
        float32 cf32 = (float32)f64b;
        int64 ci64 = (int64)cf32;
        if (ci != 15 || cf != 15.0 || ci64 != 2) return 20;

        // bool matrix & --jit eager bool parameter/return marshaling (#498)
        bool bt = true;
        bool bf = false;
        if (!(bt && !bf && (bt || bf) && (bt != bf) && !(bt == bf))) return 30;
        if (Main::flip(bt) != false || Main::flip(bf) != true) return 31;

        // char matrix
        char ca = 'A';
        char cb = 'C';
        if (!(ca < cb && ca <= cb && cb > ca && cb >= ca && ca != cb && ca == 'A')) return 40;
        if ((int32)ca != 65) return 41;

        // string matrix
        string s1 = "solix";
        string s2 = "4";
        string s3 = s1 + s2;
        if (s3 != "solix4" || s1 == s2) return 50;

        // nullable / ref matrix
        Box b_null = null;
        Box b_live = new Box(99);
        if (b_null != null || b_live == null) return 60;
        if (b_live.value != 99) return 61;

        return 0;
    }
}
"#;
    assert_4way_equivalent(source, 0);
}

#[test]
fn test_negative_invalid_casts_and_operator_type_errors_rejected() {
    let invalid_programs = [
        // Cannot cast string to int32
        r#"public class Main { public static int32 main() { return (int32)"abc"; } }"#,
        // Cannot add bool + int32
        r#"public class Main { public static int32 main() { bool b = true; return b + 1; } }"#,
        // Cannot bitwise-and float64
        r#"public class Main { public static int32 main() { float64 x = 1.5; return (int32)(x & 1.0); } }"#,
    ];

    for bad_src in invalid_programs {
        let options = CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_source("bad_matrix.slx", bad_src);
        let mut context = CompilationContext::new(options);
        assert!(
            context.execute().is_err(),
            "Expected semantic type error for:\n{bad_src}"
        );
    }
}
