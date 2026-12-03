# Primitive Type: `int32`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `int32` primitive is Solix's canonical 32-bit signed two's complement integer scalar (`PrimitiveKind::Int32`), occupying `4` bytes (`32` bits) and spanning `-2_147_483_648` through `2_147_483_647` (`i32::MIN ..= i32::MAX`). Within Solix's numeric hierarchy, `int32` serves as the default workhorse integer: untyped decimal literals within 32-bit signed bounds infer `int32`, binary arithmetic on narrower signed or unsigned integers (`int8`, `int16`, `uint8`, `uint16`) promotes to `int32`, `sizeof(Type)` evaluates to `int32`, `enum` variants lower to 32-bit signed payloads when loaded, and `int32` is the sole non-`void` return type permitted on a standard `main()` entry point. Like every scalar primitive, `int32` is non-nullable, unboxed, and copied by value with zero ARC overhead.

In the compiler front-end, `int32` originates from the reserved keyword `TokenKind::PrimitiveInt32` or the contextual `int` alias resolved by [`resolve_type_annotation`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs). During Pass 3 semantic analysis in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), `int32` receives implicit lossless widening from [`int8`](int8.md), [`int16`](int16.md), [`uint8`](uint8.md), and [`uint16`](uint16.md), and widens implicitly to [`int64`](int64.md) and [`float64`](float64.md). Notably, `int32` does **not** widen implicitly to [`float32`](float32.md) because `float32` carries only `24` bits of significand precision and would round 32-bit integers above `16_777_216`.

> [!IMPORTANT]
> Application entry points validated in [`binder.rs`](../../../../crates/solix-compilation/src/phases/binder/binder.rs) permit **only** `int32` or `void` as the return type of `main()` (`E0243` `MainMethodSignatureInvalid` for any other type, including `int8`, `int16`, or `int64`).

During [Bytecode Emission](../../compilation/pipeline/emitter/bytecode_emitter.md) and VM execution, `int32` maps directly onto the VM's highest-throughput fast paths. Every `int32` register holds `Value::I32(i32)` directly (`TAG_I32` `0x7FFE_0000_0000_0000` in 64-bit NaN-boxed storage), `int32` literals emit inline `OpCode::LoadI32` without constant-pool indirection, `int32[]` arrays hit the `META_I32_4B` fast path in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), and Cranelift JIT compiles 32-bit integer instructions directly to native machine instructions. Arithmetic wraps on two's complement overflow (`wrapping_add`, `wrapping_sub`, `wrapping_mul`, `wrapping_neg`), whereas division or modulo by zero traps deterministically with `RuntimeErrorCode::DivideByZero` (`R0003`).

## Syntax and Lexical Grammar

`int32` appears in any `base_type` grammatical slot in [Static Type System](../types.md), supporting multidimensional arrays (`int32[]`, `int32[][]`), tuples (`(int32, string)` or `tuple<int32, bool>`), generic type parameters (`List<int32>`, `Map<string, int32>`), and function pointers (`int32(*)(int32, int32)`). The lexer unconditionally reserves `int32` in `KEYWORDS` (`crates/solix-common/src/tokens.rs`) as `TokenKind::PrimitiveInt32`, and `resolve_type_annotation` additionally accepts `int` as a contextual alias for `PrimitiveKind::Int32`. Malformed type annotations report `E0105` (`ExpectedTypeName`), missing cast target types report `E0110` (`ExpectedTypeInCast`), and `.` inside qualified type paths reports `E0157` (`DotNotAllowedInTypePath`).

```ebnf
int32_type        ::= ( "int32" | "int" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
signed_int32_lit  ::= [ "-" ] integer_literal ;
integer_literal   ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit       ::= ( "0" | NON_ZERO_DIGIT { DIGIT | "_" } ) [ "L" | "l" ] ;
hex_lit           ::= "0" ( "x" | "X" ) HEX_DIGIT { HEX_DIGIT | "_" } [ "L" | "l" ] ;
binary_lit        ::= "0" ( "b" | "B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

Tokenization in [`handle_number`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) and decoding in [`parse_numeric_literal`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) accept decimal, hexadecimal (`0x`/`0X`), and binary (`0b`/`0B`) integer tokens with non-leading, non-trailing, non-consecutive `_` separators (`E0014`–`E0017`). Decimal tokens within `-2_147_483_648 ..= 2_147_483_647` evaluate directly as `Type::Primitive(PrimitiveKind::Int32)` in `pass3_type_checking.rs` (with `-2147483648` handled specifically by the unary `-` rule so `i32::MIN` needs no `int64` intermediate). Tokens outside `i32::MIN ..= i32::MAX` promote automatically to `int64` (or `uint32`/`uint64` for hex/binary literals), and tokens exceeding `u64` emit `E0150` (`IntegerLiteralOverflow`).

## Contextual Rules, Modifiers, and Type Semantics

`int32` is valid in every variable, parameter, field, alias, generic argument, tuple element, array element, `sizeof(int32)`, `default(int32)`, `cast(expr, int32)`, array length (`new Type[size]`), array/string subscript, `switch` discriminant/case constant, `exit(code)`, and callable return context—including `main()`. Like all value primitives, `int32` rejects `null` assignment (`E0203` `TypeMismatch`), rejects `instanceof` on either operand (`E0270` `InvalidTypeForInstanceOf`), and requires definite initialization before local reads (`E0272` `UninitializedVariableUsed`). Calling `sizeof` on any type always produces `int32`, and untyped `enum` variants assign implicitly to `int32`.

Modifier composition on `int32` bindings follows the four orthogonal axes of [Orthogonal Modifier Composition](../../../architecture/language.md#orthogonal-modifier-composition). Local `int32` variables allow only `const` (requiring a compile-time `is_constant_expression` initializer per `E0287` and forbidding mutation per `E0210`) and reject visibility/storage modifiers (`E0117`). Class fields typed `int32` allow at most one visibility modifier (`public`, `protected`, `private`, `internal`, enforcing `E0172`/`E0173`), `static`, `const`, and `extern` (rejecting initializers per `E0154`), while forbidding `weak` (`E0229` `InvalidWeakModifier`). Methods returning `int32` combine freely with visibility, `static` (forbidden on free functions `E0174` and constructors/destructors `E0280`), `virtual`/`override`/`abstract`/`final`, `inline`, `extern`, and `native`.

In Pass 3 type checking, `int32` sits at the center of integer promotion and literal coercion. Positive decimal and `0x`/`0b` literals up to `2_147_483_647` (`i32::MAX`) and unary-negated literals down to `-2_147_483_648` (`i32::MIN`) bind cleanly to `int32`, whereas hex/binary values in `0x8000_0000 ..= 0xFFFF_FFFF` infer `uint32` and require explicit `cast(..., int32)` rather than coercing silently (`E0203`, `E0239`, `E0240`, `E0213`). Typed `int8`, `int16`, `uint8`, and `uint16` expressions widen implicitly to `int32`, and `int32` widens implicitly to `int64` and `float64`; `uint32` does **not** widen implicitly to `int32`. In left-to-right binary evaluation, `+`, `-`, `*`, `/`, and `%` on `int32` yield `int32` unless paired with `uint32`, `uint64`, `int64`, `float32`, or `float64`, while bitwise `&`, `|`, `^`, `<<`, and `>>` require integer operands (`E0288`) and preserve `left_type`. Unary `-`, `+`, `~`, `++`, and `--` preserve `int32` (with `++`/`--` requiring mutable l-values via `E0107`, `E0210`/`E0253`).

> [!WARNING]
> Because hexadecimal literals such as `0x8000_0000` (`2_147_483_648`) infer `LiteralValue::UInt` and exceed `i32::MAX`, initializing `int32 high_bit = 0x8000_0000;` triggers `E0203` (`TypeMismatch`). Use `-2147483648` or `cast(0x8000_0000, int32)` instead.

## Ownership, Lowering, and Runtime Behavior

`PrimitiveKind::Int32` returns `false` from `Type::is_reference_type()` and `Type::is_gc_managed_reference_type()`, guaranteeing zero ARC `IncRef`/`DecRef` emissions in [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) and zero involvement with the cycle collector. Inside VM frames, every `int32` operand sits unboxed as `Value::I32(i32)` in the [Runtime Value Model](../../runtime/execution/value_model.md) (`TAG_I32` `0x7FFE_0000_0000_0000` when serialized to 64-bit NaN-boxed storage). Literals in `i32::MIN ..= i32::MAX` lower directly to `OpCode::LoadI32`, `sizeof(int32)` folds to `LoadI32 4`, and `default(int32)` emits `LoadI32 0`.

On `VirtualHeap`, `int32` achieves exact 4-byte density without padding overhead. `ClassLayout` in [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) records `field_size = 4` and `field_type_tag = 5`, reading and writing little-endian 32-bit words directly in `GetField` and `SetField`. For `int32[]` arrays (`BlockTag::ArrayRef`), [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) matches the dedicated `META_I32_4B` (`(3 << 24) | 4`) fast path in both `GetArray` and `SetArray`, reading and writing 4-byte elements with direct `(index_usize << 2)` address scaling.

Runtime instructions for `int32` include `AddI32`, `SubI32`, `MulI32`, `NegI32`, and immediate superinstructions `AddI32Imm` and `SubI32Imm`, all using two's complement wrapping arithmetic (`wrapping_add`, `wrapping_sub`, `wrapping_mul`, `wrapping_neg`). `DivI32` and `ModI32` check for a `0` divisor and trap with `RuntimeErrorCode::DivideByZero` (`R0003`) while wrapping `i32::MIN / -1` (`wrapping_div`/`wrapping_rem`) without host panics. Bitwise shifts (`Shl`, `Shr`) reject negative shift counts with `RuntimeErrorCode::InvalidOperand` (`R0026`), mask non-negative counts with `& 31`, and perform arithmetic right shift (`wrapping_shr`) for `>>`. Explicit `cast(expr, int32)` emits `OpCode::CastCheck` (`type_tag = 3`), narrowing `Value::I64` via `as i32` or converting floats via `OpCode::ConvFToI`, and raising `RuntimeErrorCode::InvalidCast` (`R0006`) on incompatible runtime tags; see [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid example below shows idiomatic `int32` arithmetic, array indexing (`META_I32_4B`), `i32::MIN` literal negation, `const` fields, `sizeof(int32)`, bitwise shifts, and `main()` exit status reporting.

```solix
package app.primitives_int32_demo;

import solix.io.Console;

public class Counter {
    public const int32 min_bound = -2147483648;
    public int32 total_value;

    public Counter(int32 initial_value) {
        this.total_value = initial_value;
    }

    public int32 advance(int32 step_amount) {
        this.total_value += step_amount;
        return this.total_value;
    }
}

public class Main {
    public static int32 main() {
        Counter metric = new Counter(default(int32));
        int32[] buckets = [10, 20, 30];
        int32 shifted_val = (buckets[1] << 2) >> 1;
        int32 updated = metric.advance(shifted_val + sizeof(int32));

        Console::println("updated=" + updated + ", min=" + Counter::min_bound);
        return 0;
    }
}
```

The anti-patterns below trigger compile-time diagnostics or runtime traps: assigning `null` or an `int64` expression to `int32` without `cast` fails Pass 3 checking with `E0203` (`TypeMismatch`), mixing `int32` with `int32 + float32` promotes to `float32` and fails `int32` assignment with `E0203`, using `instanceof` on `int32` triggers `E0270` (`InvalidTypeForInstanceOf`), and dividing by zero at runtime triggers `R0003` (`DivideByZero`).

```solix
package app.primitives_int32_antipatterns;

public class Main {
    public static int32 main() {
        // Anti-Pattern -> E0203 (TypeMismatch): int64 does not implicitly narrow to int32
        // int64 wide_total = 5_000_000_000;
        // int32 narrowed_total = wide_total;

        // Anti-Pattern -> E0270 (InvalidTypeForInstanceOf): instanceof forbids primitives
        // int32 sample_value = 42;
        // bool invalid_check = sample_value instanceof int32;

        // Anti-Pattern -> R0003 (DivideByZero) runtime trap if executed
        // int32 zero_divisor = 0;
        // int32 trapped_quotient = 100 / zero_divisor;
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes all `16` primitive types and contrasts scalar register storage with heap objects.
- [Static Type System](../types.md) — Defines widening, narrowing, and assignability rules for `int32`.
- [Literal Expressions](../expressions/literal.md) — Explains why decimal integer literals within 32-bit signed bounds default to `int32`.
- [Cast Expression](../expressions/cast.md) — Documents `cast(expr, int32)` conversions from `int64`, `uint32`, and floating-point values.
- [Binary Expressions](../expressions/binary.md) — Details `int32` arithmetic promotion and shift/bitwise semantics.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains contextual literal narrowing and entry-point return type rules (`E0243`).
- [Runtime Value Model](../../runtime/execution/value_model.md) — Specifies `Value::I32` register layout and NaN-boxed representation.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `int32` as the default 4-byte signed scalar integer.
- [Language Architecture](../../../architecture/language.md) — Highlights `int32` as the default literal integer type and valid `main()` return type.
- [Primitive `int8`](int8.md) — References `int32` as the arithmetic promotion and widening target for 8-bit integers.
- [Primitive `int16`](int16.md) — References `int32` as the arithmetic promotion and widening target for 16-bit integers.
- [Primitive `int64`](int64.md) — Links to `int32` as the primary signed widening source into 64-bit integers.
