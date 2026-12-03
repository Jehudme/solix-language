# Primitive Type: `int64`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `int64` primitive is Solix's widest signed two's complement integer scalar (`PrimitiveKind::Int64`), occupying `8` bytes (`64` bits) and spanning `-9_223_372_036_854_775_808` through `9_223_372_036_854_775_807` (`i64::MIN ..= i64::MAX`). Designed for nanosecond timestamps, file offsets, monotonic sequence counters, cryptographic bitmasks, and large integer arithmetic beyond 32-bit limits, `int64` stores full 64-bit signed integers directly in VM `Value::I64` registers without heap allocation or ARC reference counting. Like all value primitives in Solix, `int64` is non-nullable, passes by value across functions, and supports no `weak` reference modifier or destructor.

Across compilation, `int64` binds from the reserved keyword `TokenKind::PrimitiveInt64` or the contextual `long` alias recognized by [`resolve_type_annotation`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs). Decimal integer literals exceeding `i32::MIN ..= i32::MAX` automatically infer `int64` in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), while any smaller decimal literal or in-range hexadecimal/binary literal (`<= i64::MAX`) coerces contextually when bound to an `int64` target. In Solix's widening hierarchy (`Type::is_widening_convertible_to`), `int64` is a terminal signed target: [`int8`](int8.md), [`int16`](int16.md), [`int32`](int32.md), [`uint8`](uint8.md), [`uint16`](uint16.md), and [`uint32`](uint32.md) all widen implicitly into `int64`, whereas `int64` widens implicitly to **no** other type—not even [`float64`](float64.md).

> [!IMPORTANT]
> `int64` never widens implicitly to `float64` (nor `float32`) because 64-bit signed integers exceed the `53`-bit significand precision of IEEE-754 double-precision floats and would silently round values above `2^53`. Passing an `int64` to a `float64` slot requires an explicit [`cast(expr, float64)`](../expressions/cast.md) expression (`ConvIToF`).

During [Bytecode Emission](../../compilation/pipeline/emitter/bytecode_emitter.md) and VM execution, `int64` values bypass ARC barriers (`IncRef`/`DecRef`) entirely and execute on dedicated 64-bit opcodes (`AddI64`, `SubI64`, `MulI64`, `DivI64`, `ModI64`, `NegI64`, `AddI64Imm`, `EqI64`, `LtI64`..`GteI64`) alongside 64-bit bitwise and shift slow paths (`band_slow`, `shl_slow`, `shr_slow` masking shifts `& 63`). Constants exceeding `i32` bounds materialize via the constant pool (`OpCode::LoadConst`), `default(int64)` lowers to `OpCode::LoadI64 0`, `sizeof(int64)` folds to `LoadI32 8`, and class fields (`field_type_tag == 7`) and `int64[]` arrays store exact 8-byte little-endian words on `VirtualHeap`.

## Syntax and Lexical Grammar

Syntactically, `int64` occupies any `base_type` position in [Static Type System](../types.md), composing into arrays (`int64[]`, `int64[][]`), tuples (`(int64, string)` or `tuple<int64, int32>`), generic instantiations (`List<int64>`), and function pointer signatures (`int64(*)(int64, int64)`). The lexer unconditionally reserves `int64` in `KEYWORDS` (`crates/solix-common/src/tokens.rs`) as `TokenKind::PrimitiveInt64`, while `resolve_type_annotation` also maps the contextual identifier `long` onto `PrimitiveKind::Int64`. Syntax errors in type positions trigger `E0105` (`ExpectedTypeName`), missing cast target types trigger `E0110` (`ExpectedTypeInCast`), and `.` inside qualified type paths triggers `E0157` (`DotNotAllowedInTypePath`).

```ebnf
int64_type        ::= ( "int64" | "long" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
signed_int64_lit  ::= [ "-" ] integer_literal ;
integer_literal   ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit       ::= ( "0" | NON_ZERO_DIGIT { DIGIT | "_" } ) [ "L" | "l" ] ;
hex_lit           ::= "0" ( "x" | "X" ) HEX_DIGIT { HEX_DIGIT | "_" } [ "L" | "l" ] ;
binary_lit        ::= "0" ( "b" | "B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

Numeric literal scanning in [`handle_number`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) and decoding in [`parse_numeric_literal`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) accept optional trailing `L` or `l` integer suffixes on decimal, hexadecimal (`0x`/`0X`), and binary (`0b`/`0B`) tokens, as well as visual `_` digit separators. Leading-zero multi-digit decimals fail with `E0016`, missing hex/binary digits fail with `E0014`/`E0015`, malformed underscores fail with `E0017`, and integers overflowing `u64` emit `E0150` (`IntegerLiteralOverflow`). In `parse_numeric_literal`, `L`/`l` suffixes are trimmed before parsing `i64` (or `u64` when an unsigned literal exceeds `i64::MAX`, such as `9223372036854775808` in `-9223372036854775808` or unsigned hex/binary constants); Pass 3 specifically recognizes `-9223372036854775808` via `Unary(OperatorMinus, LiteralValue::UInt(9223372036854775808))` so `i64::MIN` binds cleanly as `int64`.

## Contextual Rules, Modifiers, and Type Semantics

`int64` is valid in local [Variable Declarations](../statements/declarations/variable.md), class and interface [Field Declarations](../statements/declarations/field.md), callable parameters and return types, `alias` targets, generic type parameters, tuple/array element types, `sizeof(int64)`, `default(int64)`, `cast(expr, int64)`, array lengths (`new ElemType[size]`), array subscripts, `switch` discriminants and constant `case` labels, and `exit` expressions. Like `int8` and `int16`, `int64` cannot be used as the return type of `main()` (`E0243` `MainMethodSignatureInvalid`, which accepts only `void` or `int32`), cannot appear in `instanceof` (`E0270` `InvalidTypeForInstanceOf`), cannot hold `null` (`E0203` `TypeMismatch`), and requires initialization before local reads (`E0272` `UninitializedVariableUsed`).

Modifier compatibility follows [Orthogonal Modifier Composition](../../../architecture/language.md#orthogonal-modifier-composition). Local `int64` variables allow only `const` (requiring a compile-time constant expression per `E0287` and rejecting reassignments per `E0210`) and disallow visibility or storage modifiers (`E0117`). Class fields of type `int64` accept a single access modifier (`public`, `protected`, `private`, or `internal`, enforcing `E0172`/`E0173`), `static`, `const`, and `extern` (forbidding inline initializers via `E0154`), while forbidding `weak` (`E0229` `InvalidWeakModifier`). Callable declarations returning `int64` accept visibility modifiers, `static` (forbidden on free functions `E0174` and constructors/destructors `E0280`), `virtual`/`override`/`abstract`/`final`, `inline`, `extern`, and `native`.

In Pass 3 type checking, contextual literal coercion (`is_literal_compatible_with_type`) accepts all `LiteralValue::Int` values, `LiteralValue::UInt` values up to `9_223_372_036_854_775_807` (`i64::MAX`), and unary-negated literals down to `-9_223_372_036_854_775_808` (`i64::MIN`); unsigned hex/binary constants `>= 0x8000_0000_0000_0000` fail `int64` coercion (`E0203`, `E0239`, `E0240`, `E0213`) unless cast explicitly via `cast(..., int64)`. Among typed values, `int8`, `int16`, `int32`, `uint8`, `uint16`, `uint32`, and `enum` variants convert implicitly to `int64`, whereas `uint64`, `float32`, and `float64` require explicit `cast`. In left-to-right binary evaluation, `+`, `-`, `*`, `/`, and `%` promote smaller integer siblings to `int64` (yielding `float32` or `float64` only if paired with a floating-point sibling, which takes precedence in `pass3_type_checking.rs`), while bitwise `&`, `|`, `^`, `<<`, and `>>` require integer operands (`E0288`) and return `left_type`. Note that unary `-` on a `uint64` expression yields `int64`, and unary `-`, `~`, `++`, and `--` on `int64` preserve `int64` (with `++`/`--` enforcing mutable l-values via `E0107`, `E0210`/`E0253`).

> [!WARNING]
> Because `pass3_type_checking.rs` checks `OperatorBitwiseOr` / `OperatorShiftLeft` return types using `left_type`, shifting a narrow `int32` literal left (`1 << 40`) evaluates in 32-bit `Value::I32` unless the left operand is typed `int64` (for example `cast(1, int64) << 40` or `long_one << 40`).

## Ownership, Lowering, and Runtime Behavior

`PrimitiveKind::Int64` returns `false` from `Type::is_reference_type()` and `Type::is_gc_managed_reference_type()`, so [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) never emits `IncRef` or `DecRef` barriers for `int64` values and omits them from `ClassLayout` GC reference tables. Inside VM call frames, `int64` executes as unboxed `Value::I64(i64)` in the [Runtime Value Model](../../runtime/execution/value_model.md). When encoded into 64-bit NaN-boxed storage via `Value::to_raw_u64`, values inside `i32::MIN ..= i32::MAX` pack compactly with `TAG_I32` (`0x7FFE_0000_0000_0000`), while values outside 32-bit signed range store as raw 64-bit payloads distinct from `TAG_*` and IEEE-754 non-canonical NaN space. Constants emit `OpCode::LoadConst` from the constant pool (see [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md)), `default(int64)` emits `OpCode::LoadI64 0`, and `sizeof(int64)` folds to `LoadI32 8`.

In `VirtualHeap` memory, `int64` occupies `8` aligned bytes without truncation. [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) records `field_size = 8` and `field_type_tag = 7` in `ClassLayout`, writing and reading full little-endian `u64` words on `SetField` and `GetField`. Similarly, `int64[]` arrays (`BlockTag::ArrayRef`) allocate `8` bytes per element, and `GetArray` (`decode_array_element_slow` in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs)) returns `Value::I64(raw_word as i64)`.

At execution time in the [Fast Interpreter](../../runtime/execution/interpreter.md) and Cranelift JIT, 64-bit arithmetic (`AddI64`, `SubI64`, `MulI64`, `NegI64`, `AddI64Imm`) uses two's complement wrapping (`wrapping_add`, `wrapping_sub`, `wrapping_mul`, `wrapping_neg`), while `DivI64` and `ModI64` wrap `i64::MIN / -1` (`wrapping_div`/`wrapping_rem`) and trap with `RuntimeErrorCode::DivideByZero` (`R0003`) on division or modulo by `0`. Bitwise operations on `Value::I64` (`Band`, `Bor`, `Bxor`, `Bnot`, `Shl`, `Shr`) dispatch through 64-bit slow paths (`band_slow`..`shr_slow`), where `Shl` and `Shr` trap with `RuntimeErrorCode::InvalidOperand` (`R0026`) on negative shift counts and otherwise mask shift counts with `& 63` (`wrapping_shl` / arithmetic `wrapping_shr`). Explicit `cast(expr, int64)` emits `OpCode::CastCheck` (`type_tag = 4`), widening `Value::I32` via `as i64` or converting floats via `OpCode::ConvFToI`, and raising `RuntimeErrorCode::InvalidCast` (`R0006`) on non-numeric tags; see [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid example below demonstrates `int64` literals beyond 32-bit range, `i64::MIN` (`-9223372036854775808`), implicit widening from `int32` and `uint32` into `int64`, 64-bit bitwise shifts (`1 << 40`), `sizeof(int64)`, `default(int64)`, and explicit `cast(..., float64)` conversion.

```solix
package app.primitives_int64_demo;

import solix.io.Console;

public class TimestampWindow {
    public const int64 min_timestamp = -9223372036854775808;
    public int64 start_ns;
    public int64 duration_ns;

    public TimestampWindow(int64 initial_ns, uint32 delta_ns) {
        this.start_ns = initial_ns;
        this.duration_ns = delta_ns;
    }

    public int64 shifted_flag(int64 shift_amount) {
        int64 base_bit = 1;
        return base_bit << shift_amount;
    }
}

public class Main {
    public static int32 main() {
        int64 epoch_ns = 1_700_000_000_000L;
        uint32 span_ns = 500_000;
        TimestampWindow window = new TimestampWindow(epoch_ns, span_ns);
        int64 bit_mask = window.shifted_flag(40);
        int64 empty_val = default(int64);
        float64 seconds = cast(window.start_ns + window.duration_ns + empty_val, float64) / 1_000_000_000.0;
        int32 width_bytes = sizeof(int64);

        Console::println("width=" + width_bytes + ", mask=" + bit_mask + ", sec=" + seconds);
        Console::println("min=" + TimestampWindow::min_timestamp);
        return 0;
    }
}
```

The anti-patterns below trigger compile-time errors: assigning `int64` implicitly to `float64` or `int32` fails with `E0203` (`TypeMismatch`), assigning an unsigned 64-bit hex literal `>= 0x8000_0000_0000_0000` to `int64` fails with `E0203`, returning `int64` from `main()` fails with `E0243` (`MainMethodSignatureInvalid`), and shifting by a negative count traps at runtime with `R0026` (`InvalidOperand`).

```solix
package app.primitives_int64_antipatterns;

public class Main {
    // Anti-Pattern -> E0243 (MainMethodSignatureInvalid): main() cannot return int64
    // public static int64 main() { return 0; }

    public static int32 main() {
        // Anti-Pattern -> E0203 (TypeMismatch): int64 cannot implicitly widen to float64
        // int64 exact_counter = 9_007_199_254_740_993;
        // float64 lossy_float = exact_counter;

        // Anti-Pattern -> E0203 (TypeMismatch): 0x8000_0000_0000_0000 exceeds i64::MAX
        // int64 unsigned_high_bit = 0x8000_0000_0000_0000;

        // Anti-Pattern -> R0026 (InvalidOperand) runtime trap if executed
        // int64 bad_shift = cast(1, int64) << -1;
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Summarizes all `16` built-in primitive types and compares register versus heap representations.
- [Static Type System](../types.md) — Defines widening rules into `int64` and explains why `int64` requires explicit casts to floating-point types.
- [Literal Expressions](../expressions/literal.md) — Documents large decimal promotion to `int64`, `L`/`l` suffixes, and `E0150` overflow detection.
- [Cast Expression](../expressions/cast.md) — Specifies `cast(expr, int64)` and explicit `cast(int64_expr, float64)` conversions.
- [Binary Expressions](../expressions/binary.md) — Details 64-bit arithmetic promotion and `& 63` masked bitwise shift semantics.
- [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) — Explains how 64-bit integer constants store in the `.slxb` constant pool for `LoadConst`.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Documents `Value::I64` register storage and NaN-boxed 64-bit encoding.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `int64` as the 8-byte signed scalar integer primitive.
- [Language Architecture](../../../architecture/language.md) — References `int64` when detailing lossless widening limits (`int64` to `float64`) and `-9223372036854775808` negation.
- [Primitive `int32`](int32.md) — Links to `int64` as the primary implicit signed widening target from 32-bit integers.
- [Primitive `uint64`](uint64.md) — Contrasts unsigned 64-bit range (`0 ..= 2^64 - 1`) with signed `int64`.
- [Primitive `float64`](float64.md) — Contrasts 53-bit IEEE-754 double significand precision with full 64-bit integer precision in `int64`.
