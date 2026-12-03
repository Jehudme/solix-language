# Primitive Type: `int8`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `int8` primitive is Solix's smallest signed two's complement integer scalar (`PrimitiveKind::Int8`), occupying exactly `1` byte (`8` bits) of storage width and representing integers across the closed range `-128` through `127` (`i8::MIN ..= i8::MAX`). Solix provides `int8` alongside its wider signed siblings ([`int16`](int16.md), [`int32`](int32.md), and [`int64`](int64.md)) and its unsigned counterpart ([`uint8`](uint8.md)) so compact binary protocols, signed byte deltas, packed heap arrays (`int8[]`), and C-ABI FFI bindings can express exact 8-bit signed storage without wasting heap space or sacrificing static range verification on literals. Because `int8` is an immediate value primitive, it is non-nullable, carries no heap header or reference count, and passes across functions and registers strictly by value.

Across compilation, `int8` transitions from an unconditionally reserved keyword (`TokenKind::PrimitiveInt8`, alongside the contextual `byte` alias in [`type_resolver.rs`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs)) through Pass 3 semantic validation in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Untyped integer literals do not default to `int8`; instead, Pass 3 infers bare literals as `int32` (or `int64` / `uint32` / `uint64`) and contextually narrows them to `int8` only when assigned, passed, returned, or compared against an `int8` target and the constant value lies in `-128 ..= 127`. Once typed, `int8` values implicitly widen losslessly to `int16`, `int32`, `int64`, `float32`, and `float64`, while arithmetic expressions (`+`, `-`, `*`, `/`, `%`) promote `int8` operands to at least `int32` so intermediate sums do not silently overflow 8 bits.

> [!NOTE]
> Because `int8` arithmetic promotes statically to `int32`, storing the sum of two `int8` variables back into an `int8` variable requires an explicit [`cast(expr, int8)`](../expressions/cast.md) conversion; omitting the cast triggers `E0203` (`TypeMismatch`).

During bytecode emission and virtual machine execution, `int8` values require zero ARC `IncRef` or `DecRef` barriers and never appear in GC reference-tracking tables. Inside VM register windows, `int8` values execute as sign-extended immediate `Value::I32` payloads in the [Runtime Value Model](../../runtime/execution/value_model.md), whereas heap object fields (`field_type_tag == 1`) and packed `int8[]` arrays store a single byte per value and sign-extend (`as i8 as i32`) on read. Explicit narrowing casts emit `OpCode::CastCheck` (`type_tag = 1`), wrapping 32-bit or 64-bit integer values modulo `2^8` with sign extension.

## Syntax and Lexical Grammar

Syntactically, `int8` appears wherever the [Static Type System](../types.md) expects a `base_type`, and can be composed into multidimensional array types (`int8[]`, `int8[][]`), typed tuples (`(int8, bool)` or `tuple<int8, string>`), generic type arguments (`List<int8>`), and function pointer signatures (`int8(*)(int8, int8)`). The lexer registers `int8` in `KEYWORDS` (`crates/solix-common/src/tokens.rs`) as `TokenKind::PrimitiveInt8`, ensuring `int8` cannot be shadowed as an identifier. In addition, [`resolve_type_annotation`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) recognizes the contextual identifier `byte` as a synonym for `PrimitiveKind::Int8`, while [`parse_type_annotation`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) rejects invalid type tokens with `E0105` (`ExpectedTypeName`), missing cast targets with `E0110` (`ExpectedTypeInCast`), and `.` separators inside qualified paths with `E0157` (`DotNotAllowedInTypePath`).

```ebnf
int8_type        ::= ( "int8" | "byte" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
signed_int8_lit  ::= [ "-" ] integer_literal ;
integer_literal  ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit      ::= ( "0" | NON_ZERO_DIGIT { DIGIT | "_" } ) [ "L" | "l" ] ;
hex_lit          ::= "0" ( "x" | "X" ) HEX_DIGIT { HEX_DIGIT | "_" } [ "L" | "l" ] ;
binary_lit       ::= "0" ( "b" | "B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

Numeric literals bound to `int8` follow the single-pass scanner rules in [`handle_number`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) and [`parse_numeric_literal`](../../../../crates/solix-compilation/src/phases/parser/parser.rs). Decimal literals greater than one digit cannot begin with a leading `0` (`E0016` `LeadingZeroIntegerLiteral`), hexadecimal (`0x`/`0X`) and binary (`0b`/`0B`) literals require at least one digit (`E0014`, `E0015`), and digit-grouping underscores `_` cannot lead, trail, or repeat consecutively (`E0017` `MalformedNumericLiteral`). Because `-` lexes as `TokenKind::OperatorMinus`, negative bounds such as `-128` parse as a unary negation wrapping an integer literal; `parse_numeric_literal` rejects magnitudes overflowing `u64` with `E0150` (`IntegerLiteralOverflow`), and Pass 3 subsequently checks the signed range `-128 ..= 127`.

## Contextual Rules, Modifiers, and Type Semantics

An `int8` annotation is legal in local [Variable Declarations](../statements/declarations/variable.md), class and interface [Field Declarations](../statements/declarations/field.md), [Method](../statements/declarations/method.md) and function parameters and return types, constructor and operator parameters, `alias` targets, generic type arguments, `sizeof(int8)`, `default(int8)`, and `cast(expr, int8)` targets. Conversely, `int8` is forbidden as the return type of the program entry point `main` (which accepts only `void` or `int32`, emitting `E0243` `MainMethodSignatureInvalid`), and `int8` cannot participate in runtime `instanceof` checks because both sides of `instanceof` reject primitive types with `E0270` (`InvalidTypeForInstanceOf`). Assigning `null` to an `int8` binding fails statically with `E0203` (`TypeMismatch`), as does leaving a tracked local `int8` variable uninitialized prior to reading it (`E0272` `UninitializedVariableUsed`).

Declaration modifiers interact with `int8` bindings strictly according to [Orthogonal Modifier Composition](../../../architecture/language.md#orthogonal-modifier-composition). Local `int8` variables permit only `const` (requiring a compile-time constant initializer per `E0287` and rejecting subsequent mutation via `E0210`) and reject visibility or storage modifiers with `E0117` (`ModifierOnLocalVariable`). Class fields of type `int8` accept at most one access modifier (`public`, `protected`, `private`, or `internal`, with duplicates/conflicts triggering `E0172`/`E0173`), `static` (allocating global static storage), `const` (enforcing read-only initialization), and `extern` (forbidding inline initializers via `E0154`), while rejecting `weak` with `E0229` (`InvalidWeakModifier`) because `int8` is not an ARC reference type. Methods returning `int8` compose freely with visibility, `static`, `final`, `virtual`, `override`, `abstract`, `inline`, `extern`, and `native`, while `enum` variants implicitly assign into `int8` targets (`Type::is_assignable_to`).

Type inference and conversion rules for `int8` are asymmetric between literals, widening, and binary expressions. In `is_literal_compatible_with_type` (`pass3_type_checking.rs`), positive decimal literals coerce to `int8` across `0 ..= 127`, hexadecimal and binary literals (`LiteralValue::UInt`) coerce across `0 ..= 127`, and unary-negated literals coerce across `-128 ..= 127` (including `-128`); out-of-range literals such as `int8 overflow_byte = 128;` or `int8 hex_too_high = 0x80;` fail coercion and trigger `E0203` (`TypeMismatch`), `E0239` (`ArgumentTypeMismatch`), `E0240` (`FieldInitializerTypeMismatch`), or `E0213` (`ReturnTypeMismatch`). Once held in a typed expression, `int8` widens implicitly via `Type::is_widening_convertible_to` to `int16`, `int32`, `int64`, `float32`, and `float64`, whereas no other primitive type—not even `uint8`—widens implicitly into `int8`. Binary and call operands evaluate strictly left-to-right: arithmetic operators (`+`, `-`, `*`, `/`, `%`) promote `int8` operands to `int32` (or `uint32`/`uint64`/`int64`/`float32`/`float64` if paired with a wider sibling), whereas bitwise operators (`&`, `|`, `^`, `<<`, `>>`) require integer operands (`E0288` on non-integers) and preserve `int8` as the expression's static type. Unary `-` and `~` preserve `int8`, and `++`/`--` require mutable l-values (`E0107`, `E0210`/`E0253`).

> [!WARNING]
> Hexadecimal and binary literals such as `0xFF` (`255`) parse as `LiteralValue::UInt(255)` and exceed the signed `int8` maximum (`127`). Initializing `int8 signed_byte = 0xFF;` therefore triggers `E0203`; write `-1` or `cast(0xFF, int8)` to obtain two's complement `-1`.

## Ownership, Lowering, and Runtime Behavior

Because `Type::is_reference_type()` and `Type::is_gc_managed_reference_type()` both return `false` for `PrimitiveKind::Int8`, the compiler's [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) pass never emits `IncRef` or `DecRef` instructions for `int8` registers, locals, parameters, or return values, and the cycle collector never visits them. On the stack and inside call frames, [Bytecode Emission](../../compilation/pipeline/emitter/bytecode_emitter.md) stores `int8` values in 64-bit register slots as `Value::I32(i32)` (`TAG_I32` `0x7FFE_0000_0000_0000` in 64-bit NaN-boxed storage). Constant `int8` literals lower to `OpCode::LoadI32`, `sizeof(int8)` folds at compile time to `LoadI32 1`, and `default(int8)` emits `LoadI32 0`.

On the `VirtualHeap`, storage compacts to `1` byte wherever container metadata tracks element widths. In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), an `int8` class field records `field_size = 1` and `field_type_tag = 1` within `ClassLayout` while advancing `current_field_offset` by `field_size.max(4)` (`4` bytes minimum slot alignment); `execute_set_field_slow` writes the low 8 bits (`as u8`) and `execute_get_field_slow` sign-extends the byte back to `Value::I32(raw as i8 as i32)`. In `int8[]` arrays (`BlockTag::ArrayRef`), elements pack contiguously at `1` byte per element, with `GetArray` dispatching to `decode_array_element_slow` to sign-extend each byte (`raw_word as i8 as i32`).

At execution time, arithmetic and bitwise instructions run at 32-bit register width in the [Fast Interpreter](../../runtime/execution/interpreter.md) and Cranelift JIT: `AddI32`, `SubI32`, `MulI32`, and `NegI32` wrap modulo `2^32`, while `Shl` and `Shr` mask shift counts with `& 31` (`wrapping_shl`/`wrapping_shr`) and trap with `RuntimeErrorCode::InvalidOperand` (`R0026`) if the shift amount is negative. Whenever user code performs `cast(expr, int8)`, the emitter emits `OpCode::CastCheck` with `type_tag = 1`, which truncates `Value::I32` or `Value::I64` payloads via `as i8 as i32`—wrapping out-of-range values into `-128 ..= 127` in two's complement—or traps with `RuntimeErrorCode::InvalidCast` (`R0006`) if a runtime value tag is non-numeric. Division (`/`) and modulo (`%`) emit `DivI32` and `ModI32`, trapping with `RuntimeErrorCode::DivideByZero` (`R0003`) on a zero divisor as specified in [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid example below illustrates idiomatic `int8` usage inside a complete Solix compilation unit: contextual coercion of negative and positive decimal literals (including the `-128` minimum bound), bitwise preservation of the `int8` type, explicit narrowing via `cast(..., int8)` after `int32`-promoted addition, `sizeof(int8)` and `default(int8)` intrinsics, and implicit widening to `int32` for `main()` return.

```solix
package app.primitives_int8_demo;

import solix.io.Console;

public class ByteDelta {
    public int8 minimum_delta;
    public const int8 bias = -128;

    public ByteDelta(int8 initial_delta) {
        this.minimum_delta = initial_delta;
    }

    public int8 shifted_mask(int8 mask_bits) {
        return (this.minimum_delta & mask_bits) | 0x0F;
    }
}

public class Main {
    public static int32 main() {
        ByteDelta tracker = new ByteDelta(default(int8));
        int8 step_one = 120;
        int8 step_two = 20;
        int8 wrapped_sum = cast(step_one + step_two, int8);
        int8 masked_value = tracker.shifted_mask(wrapped_sum);
        int32 byte_width = sizeof(int8);

        Console::println("width=" + byte_width + ", masked=" + masked_value);
        return cast(ByteDelta::bias, int32) + 128;
    }
}
```

The anti-patterns below demonstrate common compile-time diagnostics triggered by invalid `int8` usage. Assigning `null` or an out-of-range constant (`128` or `0xFF`) fails Pass 3 type checking with `E0203` (`TypeMismatch`), omitting `cast(..., int8)` on `step_one + step_two` fails with `E0203` because binary `+` promotes to `int32`, marking an `int8` field `weak` triggers `E0229` (`InvalidWeakModifier`), and declaring `int8` as `main()`'s return type triggers `E0243` (`MainMethodSignatureInvalid`).

```solix
package app.primitives_int8_antipatterns;

public class BrokenByteHolder {
    // Anti-Pattern -> E0229 (InvalidWeakModifier): scalar primitives cannot be weak
    // public weak int8 bad_weak_byte;

    // Anti-Pattern -> E0240 (FieldInitializerTypeMismatch): 128 exceeds int8 max (127)
    // public int8 out_of_range_field = 128;
}

public class Main {
    // Anti-Pattern -> E0243 (MainMethodSignatureInvalid): main() must return void or int32
    // public static int8 main() { return 0; }

    public static int32 main() {
        // Anti-Pattern -> E0203 (TypeMismatch): value primitives cannot hold null
        // int8 nullable_byte = null;

        // Anti-Pattern -> E0203 (TypeMismatch): binary '+' promotes int8 + int8 to int32
        // int8 left_byte = 10;
        // int8 right_byte = 20;
        // int8 uncast_sum = left_byte + right_byte;
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Summarizes all `16` built-in primitive types and compares scalar versus reference representations.
- [Static Type System](../types.md) — Specifies type annotation syntax, widening chains, and assignability rules.
- [Literal Expressions](../expressions/literal.md) — Defines decimal, hexadecimal, and binary integer literal tokenization and range checks.
- [Cast Expression](../expressions/cast.md) — Documents `cast(expr, int8)` explicit narrowing and two's complement truncation semantics.
- [Binary Expressions](../expressions/binary.md) — Details `int32` promotion for arithmetic operators and type preservation for bitwise operators.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Covers contextual literal coercion (`E0203`, `E0240`) and modifier validation (`E0229`, `E0243`).
- [Runtime Value Model](../../runtime/execution/value_model.md) — Explains immediate `Value::I32` register storage and 64-bit NaN-boxed encoding.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).

### Used By / Referenced From
- [Primitives Index](README.md) — Lists `int8` as the 1-byte signed scalar entry in the built-in primitives catalog.
- [Language Architecture](../../../architecture/language.md) — References `int8` as the narrowest signed scalar in the language value model.
- [Static Type System](../types.md) — Links to `int8` for concrete 8-bit signed bounds and storage rules.
- [Primitive `int16`](int16.md) — References `int8` as an implicit lossless widening source into 16-bit signed integers.
- [Primitive `uint8`](uint8.md) — Contrasts unsigned byte range (`0 ..= 255`) with signed `int8` (`-128 ..= 127`).
