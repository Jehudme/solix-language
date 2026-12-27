# Primitive Type: `float64`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `float64` primitive is Solix's double-precision IEEE 754 floating-point type (`binary64`), occupying **8 bytes** (`64` bits: 1 sign bit, 11 exponent bits, 52 explicit / 53 effective significand bits) and spanning approximately `±1.7976931348623157e308`. It is Solix's default inferred type for unannotated floating-point literals (`1.0`, `3.14159`, `1e-9`) and the primary numeric representation for scientific computing, geometry, statistics, timing deltas, and standard library math operations. Defined by `PrimitiveKind::Float64` in [the Static Type System](../types.md), `float64` is a non-nullable value scalar copied by value with zero heap allocation or ARC management.

In the compiler pipeline, `float64` acts as the native target for floating-point literals and wide numeric promotions. During [lexical analysis](../../compilation/pipeline/lexer.md), the `float64` keyword produces `TokenKind::PrimitiveFloat64`, while fractional or scientific literals produce `TokenKind::Number`. The [parser](../../compilation/pipeline/parser.md) parses numeric literals containing `.`, `e`/`E`, or `f`/`F` via Rust `f64::from_str` into `LiteralValue::Float(f64)`. In Pass 3 of [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), every uncoerced `LiteralValue::Float` evaluates directly to `float64`, and `float64` sits at the top of Solix's widening lattice—accepting implicit widening from `int8`..`int32`, `uint8`..`uint32`, and `float32`, while deliberately excluding `int64` and `uint64` to protect their full 64-bit integer precision.

> [!IMPORTANT]
> When `Value::F64` is serialized into Solix's 64-bit NaN-boxed raw memory slots (`Value::to_raw_u64`), any non-canonical `NaN` bit pattern is normalized to `CANONICAL_NAN` (`0x7FF8_0000_0000_0000`) so quiet NaNs never collide with `TAG_NULL` (`0x7FFC_...`), `TAG_BOOL` (`0x7FFD_...`), `TAG_I32` (`0x7FFE_...`), `TAG_REF` (`0x7FFF_...`), or `TAG_FNPTR` (`0x7FFB_...`) in the [Runtime Value Model](../../runtime/execution/value_model.md).

At runtime, `float64` enjoys direct zero-conversion execution across both the VM fast path and Cranelift JIT (`RegType::F64`). Class fields of type `float64` use the fast-path `GetField` (`raw_flags == 20`) and `SetField` (`field_tag == 10`) handlers as well as quickened `GetFieldF64`/`SetFieldF64` superinstructions, `float64[]` arrays pack native 8-byte IEEE 754 doubles, and fused floating-point superinstructions (`MulAddF64`, `AddF64Imm`, `SubF64Imm`, `MulF64Imm`, `JumpIfLtF64`, `JumpIfLteF64`) accelerate hot numeric loops without ARC barriers.

## Syntax and Lexical Grammar

`float64` is an unconditionally reserved keyword (`TokenKind::PrimitiveFloat64`) matched in `lookup_keyword`, forbidding its use as an identifier. It serves as a `base_type` terminal in variable and field declarations, parameter and return types, arrays (`float64[]`), tuples (`tuple<float64, float64>`), generic type arguments (`List<float64>`), function pointer types (`float64(*)(float64)`), and `cast`/`sizeof`/`default` expressions.

```ebnf
float64_type     ::= "float64" ;
type_annotation  ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type        ::= float64_type | other_primitive_kw | qualified_ident [ "<" type_list ">" ] ;
float_literal    ::= dec_digits "." [ dec_digits ] [ exponent ] [ float_suffix ]
                   | dec_digits exponent [ float_suffix ] ;
dec_digits       ::= DEC { DEC | "_" } ;
exponent         ::= ( "e" | "E" ) [ "+" | "-" ] dec_digits ;
float_suffix     ::= "f" | "F" ;
```

Tokenization rules in [Lexical Grammar](../lexical.md) treat any `Number` token with a fractional dot (when followed by digits, `e`/`E`, or trailing `f`/`F`, avoiding `..` ellipsis/range ambiguity) or a standalone scientific exponent (`1e10`, `2_500e-3`) as a floating-point literal. Leading zeros followed by additional digits or underscores in the integer part (such as `00.5`) fail lexing with `E0016` (`LeadingZeroIntegerLiteral`), while misplaced underscores or empty exponents fail with `E0017` (`MalformedNumericLiteral`). Malformed type annotations or casts emit `E0105`, `E0110`, `E0169`, or `E0157` (`DotNotAllowedInTypePath`).

## Contextual Rules, Modifiers, and Type Semantics

`float64` is permitted in local variables, `const` bindings, class instance and `static` fields, method/function signatures, `switch` discriminants against floating-point `case` constants, and generic type parameters. It is prohibited in `instanceof` expressions (`E0270` `InvalidTypeForInstanceOf`), cannot hold `null`, cannot be used in `throw` (`E0316`) or `catch` (`E0315`), and cannot be the return type of `main` (`E0243` `MainMethodSignatureInvalid`). Like `float32`, `float64` is illegal as an array allocation length (`E0250` `ArrayLengthNotInteger`), illegal as an array index (`E0251` `IndexExpressionNotInteger`), and illegal with any bitwise or shift operator (`~`, `&`, `|`, `^`, `<<`, `>>`), emitting `E0288` (`BitwiseOperatorOnNonInteger`).

Modifier rules match Solix's value-primitive model. Class fields of type `float64` accept one visibility modifier (`public`, `protected`, `private`, or `internal`) and optional `static`, `const`, or `extern`; local `float64` variables allow only `const` (`E0117` rejects access modifiers on locals). Applying `weak` to a `float64` field fails Pass 2 hierarchy checks with `E0229` (`InvalidWeakModifier`) because `weak` applies exclusively to heap references. Declaring a `const float64` without a constant-expression initializer emits `E0287` (`InvalidExpressionInConstantContext`), and reassigning a `const float64` emits `E0210` (`CannotAssignToConst`). Duplicate or invalid modifiers emit `E0172`, `E0173`, `E0273`–`E0275`, `E0174`, or `E0280`, and reading an uninitialized local `float64` triggers `E0272` (`UninitializedVariableUsed`).

> [!IMPORTANT]
> Both `int64` and `uint64` are excluded from implicit widening to `float64` because an IEEE 754 double has only 53 bits of significand precision and cannot represent all 64-bit integer values without rounding; converting 64-bit integers to `float64` requires an explicit `cast(expr, float64)`.

Contextual literal coercion accepts any `LiteralValue::Float`, `LiteralValue::Int`, `LiteralValue::UInt`, or negated literal (`-Literal`) into `float64`. For typed expressions, `Type::is_widening_convertible_to` allows implicit lossless widening into `float64` from `int8`, `int16`, `int32`, `uint8`, `uint16`, `uint32`, and `float32`. Because `float64` is the widest floating-point scalar, it has no implicit widening targets; narrowing `float64` to `float32` or any integer type requires `cast(expr, TargetType)`. Binary operands evaluate left to right, and any arithmetic or relational binary expression mixing `float64` with another numeric primitive promotes the result to `float64` (emitting `ConvIToF` on integer operands). `float64` supports unary `+`, `-`, `++`, `--`, arithmetic `+`, `-`, `*`, `/`, and relational comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`), while rejecting logical `!` (`E0203`), boolean conditions (`E0249`), and floating-point `%` remainder.

## Ownership, Lowering, and Runtime Behavior

`float64` has `Type::is_reference_type() == false` and `is_gc_managed_reference_type() == false`, completely eliminating Automatic Reference Counting (`ARC`). No `IncRef` or `DecRef` instructions are emitted for `float64` values, `ClassLayout` omits `float64` field offsets from `reference_field_offsets` and `weak_field_offsets`, and the cycle collector never visits `float64` slots.

In [Object Layout](../../runtime/memory/object_layout.md), a `float64` class field occupies **8 bytes** (`byte_size() == 8`, `field_type_tag == 10`) and executes through the fast-path `GetField` (`raw_flags == 20`) and `SetField` (`field_tag == 10`) handlers using little-endian `f64::from_bits` and `to_bits()`. In `float64[]` arrays, elements store densely at **8 bytes per element** (`elem_size = 8`, `elem_type_tag = 10`) and decode via `decode_array_element` fast-path (`Value::F64(f64::from_bits(raw_word))`). In VM register windows, `float64` resides directly in `Value::F64(f64)`, and when packed into raw 64-bit NaN-boxed storage (`Value::to_raw_u64`), non-NaN doubles store their raw IEEE 754 64-bit representation unchanged while any `NaN` normalizes to `CANONICAL_NAN` (`0x7FF8_0000_0000_0000`).

> [!TIP]
> Because `float64` is the VM's native floating-point register representation (`Value::F64` and Cranelift JIT `RegType::F64`), `float64` field accesses (`GetFieldF64` / `SetFieldF64`), loop comparisons (`JumpIfLtF64` / `JumpIfLteF64`), and fused operations (`MulAddF64`, `AddF64Imm`–`MulF64Imm`) execute without precision conversions or slow-path field decoding.

In [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), `float64` literals emit `LoadF64` pointing to `ConstantPoolValue::Float64` entries in the [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md), `sizeof(float64)` emits `LoadI32` with `8`, and `default(float64)` emits `LoadConst` (`0.0`). Operations emit `AddF64`, `SubF64`, `MulF64`, `DivF64`, `NegF64`, `EqF64`, `NeqF64`, `LtF64`, `LteF64`, `GtF64`, and `GteF64`, with `ConvIToF` automatically bridging narrower integer operands and `ConvFToI` lowering explicit `cast(f64_val, IntType)`. During execution in [Interpreter Dispatch](../../runtime/execution/interpreter.md) and [Cranelift JIT](../../runtime/execution/jit/README.md), `DivF64` follows IEEE 754 division semantics (`left_val / right_val`)—returning `±Infinity` or `NaN` on `0.0` divisors instead of raising `R0003` (`DivideByZero`)—while IEEE `NaN` evaluates as falsy in `Value::is_truthy` and compares unequal (`false`) under `EqF64`, `LtF64`, `LteF64`, `GtF64`, and `GteF64`, and `true` under `NeqF64`.

## Verified Examples and Anti-Patterns

The valid example below demonstrates default `float64` literal inference, integer-to-`float64` widening (`int32`, `uint32`, and `float32`), scientific-notation constants, `float64[]` array storage, `sizeof(float64)` / `default(float64)`, and explicit `cast(..., int32)`.

```solix
package app.prim_float64;

public class Main {
    public static float64 compute_kinetic_energy(float64 mass_kg, float32 speed_mps) {
        float64 speed_wide = speed_mps;
        return 0.5 * mass_kg * speed_wide * speed_wide;
    }

    public static int32 main() {
        const float64 pi_approx = 3.1415926535;
        float64 scale_exp = 1.5e2;
        float64 zero_energy = default(float64);

        float64[] measurements = new float64[3];
        measurements[0] = pi_approx;
        measurements[1] = Main::compute_kinetic_energy(2.0, 10.0f);
        measurements[2] = scale_exp + zero_energy;

        int32 width_bytes = sizeof(float64);
        if ((measurements[1] == 100.0) && (width_bytes == 8)) {
            return cast(measurements[1] - 100.0, int32);
        }
        return 1;
    }
}
```

In this valid program, `3.1415926535`, `1.5e2`, and `0.5` infer natively as `float64`, `speed_mps` (`float32`) widens implicitly into `float64`, `measurements` stores three 8-byte IEEE 754 doubles, and `cast(..., int32)` converts the resulting difference cleanly for `main`.

```solix,compile_fail
// Anti-Pattern: implicit int64/uint64 widening, float64-to-int32 narrowing, bitwise ops, and weak field
package app.prim_float64_invalid;

public class BadMetrics {
    // Triggers E0229 (InvalidWeakModifier): value primitives cannot be 'weak'.
    private weak float64 weak_metric = 1.0;

    public static int32 main() {
        // Triggers E0203 (TypeMismatch): int64 cannot implicitly widen to float64.
        int64 exact_nanos = 9_007_199_254_740_993;
        float64 approx_nanos = exact_nanos;

        // Triggers E0203 (TypeMismatch): float64 cannot implicitly narrow to int32 or float32.
        float64 ratio_val = 2.75;
        int32 whole_ratio = ratio_val;
        float32 single_ratio = ratio_val;

        // Triggers E0288 (BitwiseOperatorOnNonInteger): shifts and bitwise ops require integers.
        float64 shifted_float = ratio_val >> 1;

        // Triggers E0250 (ArrayLengthNotInteger): array allocation size must be an integer.
        float64[] invalid_arr = new float64[4.0];

        return 0;
    }
}
```

Every construct in the anti-pattern is caught statically: `weak float64` emits `E0229`, implicit `int64 -> float64`, `float64 -> int32`, and `float64 -> float32` conversions emit `E0203`, `>>` on `float64` emits `E0288`, and sizing an array with `4.0` emits `E0250`.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes `float64` as the default double-precision IEEE 754 scalar primitive.
- [Static Type System](../types.md) — Defines `float64` widening sources (`int8..32`, `uint8..32`, `float32`) and explicit cast rules for `int64`/`uint64`.
- [Lexical Grammar](../lexical.md) — Specifies decimal, fractional, and scientific-exponent literal syntax and `E0016`–`E0017` errors.
- [Explicit Cast Expression](../expressions/cast.md) — Documents `cast(expr, TargetType)` for narrowing `float64` to `float32` or integer types.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains `LiteralValue::Float` default typing, mixed promotion, `E0250`–`E0251`, and `E0288`.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Details `Value::F64` and `CANONICAL_NAN` (`0x7FF8_0000_0000_0000`) NaN-boxing encoding.
- [Cranelift JIT](../../runtime/execution/jit/README.md) — Describes native `RegType::F64` register lowering for `float64` hot loops.

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `float64` as the 8-byte double-precision floating-point primitive.
- [Static Type System](../types.md) — References `float64` as the terminal widening target for `float32` and 8/16/32-bit integers.
- [Literal Expression](../expressions/literal.md) — Uses `float64` as the default inferred type for unannotated floating-point literals.
- [Binary Expressions](../expressions/binary.md) — Routes `float64` operations to `AddF64`–`DivF64`, `EqF64`–`GteF64`, and `ConvIToF`.
