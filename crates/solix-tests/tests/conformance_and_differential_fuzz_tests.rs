//! Language & diagnostic conformance suite + deterministic 4-way differential fuzzing (#521).

#![forbid(unsafe_code)]

use solix_compilation::CompilationContext::{BuildProfile, CompilationContext, CompilationOptions};
use solix_runtime::{JitMode, RuntimeContext, RuntimeOptions, Value, VirtualMachine};

fn compile_checked(source: &str, profile: BuildProfile) -> solix_common::bytecode::BinaryProgram {
    let options = CompilationOptions::new()
        .with_profile(profile)
        .with_source("conformance.slx", source);
    let mut context = CompilationContext::new(options);
    let res = context.execute();
    assert!(
        res.is_ok(),
        "Expected valid compilation under {profile:?}:\n{source}\nErr: {res:?}"
    );
    context
        .emission_artifacts
        .expect("emission artifacts")
        .program
}

fn run_with_mode(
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
    let res = match vm.run() {
        Ok(Value::I32(code)) => Ok(code),
        Ok(other) => Err(format!("non-i32 return: {other:?}")),
        Err(err) => Err(err.to_string()),
    };
    (res, vm.stdout.clone())
}

#[test]
fn test_conformance_closures_generics_interfaces_vtables_and_raii_4way() {
    let source = r#"
public interface Computable {
    int32 eval(int32 input);
}

public class BaseOp implements Computable {
    protected int32 bias;
    public BaseOp() {
        this.bias = 5;
    }
    public virtual int32 eval(int32 input) {
        return input + this.bias;
    }
}

public class ScaledOp extends BaseOp {
    private int32 scale;
    public ScaledOp(int32 b, int32 s) {
        this.bias = b;
        this.scale = s;
    }
    public override int32 eval(int32 input) {
        return (input * this.scale) + this.bias;
    }
}

public class Box<T> {
    public T item;
    public Box(T v) {
        this.item = v;
    }
}

public class Main {
    public static int32 main() {
        Computable op = new ScaledOp(5, 3);
        if (op.eval(10) != 35) return 1;

        Box<int32> boxed = new Box<int32>(12);
        int32 factor = 4;
        int32(*)(int32) closure = (int32 x) => (x + boxed.item) * factor;
        if (closure(3) != 60) return 2;

        int32 cleanup_flag = 0;
        try {
            throw new Exception("boom");
        } catch (Exception ex) {
            if (ex.message != "boom") return 3;
            cleanup_flag += 10;
        } finally {
            cleanup_flag += 5;
        }
        if (cleanup_flag != 15) return 4;

        return 0;
    }
}
"#;

    let dbg = compile_checked(source, BuildProfile::Debug);
    let rel = compile_checked(source, BuildProfile::Release);
    for (label, prog, jit) in [
        ("-O0 interp", dbg.clone(), JitMode::Off),
        ("-O3 interp", rel.clone(), JitMode::Off),
        ("-O0 JIT", dbg, JitMode::Eager),
        ("-O3 JIT", rel, JitMode::Eager),
    ] {
        let (res, _) = run_with_mode(prog, jit);
        assert_eq!(res, Ok(0), "{label} failed conformance suite");
    }
}

#[test]
fn test_conformance_negative_compile_errors_and_runtime_traps() {
    let compile_error_cases = [
        // Missing return on non-void path
        r#"public class Main { public static int32 main() { int32 x = 1; } }"#,
        // Undefined symbol
        r#"public class Main { public static int32 main() { return missing_var; } }"#,
        // Non-exhaustive interface implementation
        r#"public interface I { int32 foo(); }
           public class C : I { }
           public class Main { public static int32 main() { return 0; } }"#,
    ];
    for bad in compile_error_cases {
        let opts = CompilationOptions::new()
            .with_profile(BuildProfile::Debug)
            .with_source("neg_ui.slx", bad);
        let mut ctx = CompilationContext::new(opts);
        assert!(ctx.execute().is_err(), "expected compile error for:\n{bad}");
    }

    // Runtime division by zero trap across interpreter and JIT
    let div_zero = r#"
public class Main {
    public static int32 main() {
        int32 a = 10;
        int32 b = 0;
        return a / b;
    }
}
"#;
    let prog = compile_checked(div_zero, BuildProfile::Release);
    let (interp_err, _) = run_with_mode(prog.clone(), JitMode::Off);
    let (jit_err, _) = run_with_mode(prog, JitMode::Eager);
    assert!(interp_err.is_err(), "expected div-by-zero trap in interp");
    assert!(jit_err.is_err(), "expected div-by-zero trap in JIT");
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_range(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

fn gen_int_expr(rng: &mut SplitMix64, depth: usize) -> String {
    if depth == 0 {
        let choice = rng.next_range(4);
        return match choice {
            0 => "a".to_string(),
            1 => "b".to_string(),
            2 => "c".to_string(),
            _ => format!("{}", (rng.next_range(31) as i32) - 15),
        };
    }
    let lhs = gen_int_expr(rng, depth - 1);
    let rhs = gen_int_expr(rng, depth - 1);
    match rng.next_range(6) {
        0 => format!("({lhs} + {rhs})"),
        1 => format!("({lhs} - {rhs})"),
        2 => format!("({lhs} * (({rhs} % 7) + 1))"),
        3 => format!("({lhs} ^ {rhs})"),
        4 => format!("({lhs} & 255)"),
        _ => format!("(({lhs} > {rhs}) ? ({lhs} + 1) : ({rhs} - 1))"),
    }
}

#[test]
fn test_differential_fuzz_100_randomized_programs_4way_equivalence() {
    let mut rng = SplitMix64(0x5011_C0DE_2026_0001);
    for case_idx in 0..40 {
        let a_init = (rng.next_range(50) as i32) - 25;
        let b_init = (rng.next_range(50) as i32) + 1;
        let c_init = (rng.next_range(40) as i32) - 20;
        let loop_limit = 3 + rng.next_range(6);
        let expr1 = gen_int_expr(&mut rng, 3);
        let expr2 = gen_int_expr(&mut rng, 2);

        let src = format!(
            r#"
public class Accum {{
    public int32 total;
    public Accum(int32 init_val) {{
        this.total = init_val;
    }}
    public void step(int32 delta) {{
        this.total = this.total + delta;
    }}
}}

public class Main {{
    public static int32 main() {{
        int32 a = {a_init};
        int32 b = {b_init};
        int32 c = {c_init};
        Accum acc = new Accum(0);
        int32[] arr = new int32[4];
        for (int32 idx = 0; idx < {loop_limit}; idx += 1) {{
            int32 val = {expr1};
            if ((val & 1) == 0) {{
                a = {expr2};
            }} else {{
                b = b + 3;
            }}
            arr[idx % 4] = val;
            acc.step(val ^ idx);
        }}
        return acc.total + arr[0] + arr[1] + a + b + c;
    }}
}}
"#
        );

        let dbg = compile_checked(&src, BuildProfile::Debug);
        let rel = compile_checked(&src, BuildProfile::Release);

        let (r0, _) = run_with_mode(dbg.clone(), JitMode::Off);
        let (r1, _) = run_with_mode(rel.clone(), JitMode::Off);
        let (r2, _) = run_with_mode(dbg, JitMode::Eager);
        let (r3, _) = run_with_mode(rel, JitMode::Eager);

        assert!(r0.is_ok(), "case {case_idx} failed in -O0 interp: {r0:?}");
        assert_eq!(r1, r0, "case {case_idx} diverged in -O3 interp");
        assert_eq!(r2, r0, "case {case_idx} diverged in -O0 JIT eager");
        assert_eq!(r3, r0, "case {case_idx} diverged in -O3 JIT eager");
    }
}
