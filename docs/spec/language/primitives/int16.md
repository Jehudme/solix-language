# Primitive Type: `int16`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `int16` primitive is Solix's 16-bit signed two's complement integer scalar (`PrimitiveKind::Int16`), occupying `2` bytes of storage width and spanning the inclusive range `-32_768` to `32_767` (`i16::MIN ..= i16::MAX`). Designed for compact numeric data such as audio PCM samples, signed port offsets, small fixed-point coordinates, and dense `int16[]` buffers, `int16` preserves half-word memory density in heap objects and arrays while executing arithmetic at full register speed without heap boxing or ARC reference tracking. As a value primitive, `int16` copies by value across call boundaries, cannot hold `null`, and has no destructor.

During front-end compilation, `int16` maps from the reserved keyword `TokenKind::PrimitiveInt16` (or the contextual `short` alias recognized by [`resolve_type_annotation`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs)) into `Type::Primitive(PrimitiveKind::Int16)`. In Pass 3 semantic analysis ([Binder Type Checking](../../compilation/pipeline/binder/type_checking.md)), untyped integer literals remain `int32` or `int64` by default and coerce contextually to `int16` only when evaluated against an `int16` target within `-32_768 ..= 32_767`. Once typed as `int16`, values accept implicit lossless widening from both [`int8`](int8.md) and [`uint8`](uint8.md) (since `0 ..= 255` fits inside `int16`), and widen implicitly to [`int32`](int32.md), [`int64`](int64.md), [`float32`](float32.md), and [`float64`](float64.md).

> [!NOTE]
> Arithmetic operators (`+`, `-`, `*`, `/`, `%`) promote `int16` operands statically to `int32` (or wider if paired with `uint32`, `int64`, `uint64`, `float32`, or `float64`), whereas bitwise operators (`&`, `|`, `^`, `<<`, `>>`) preserve the left operand's `int16` type. Assigning an arithmetic sum of `int16` variables back to `int16` requires an explicit [`cast(expr, int16)`](../expressions/cast.md).

At lowering and runtime execution, `int16` executes unboxed inside 64-bit VM registers as sign-extended `Value::I32` values in the [Runtime Value Model](../../runtime/execution/value_model.md), incurring zero `IncRef` or `DecRef` overhead. In `VirtualHeap` storage, class fields tagged `field_type_tag == 3` occupy 2 little-endian bytes inside a minimum 4-byte field slot and sign-extend (`as i16 as i32`) when loaded via `GetField`, while `int16[]` arrays (`BlockTag::ArrayRef`) pack elements tightly at `2` bytes apiece. Explicit `cast(expr, int16)` instructions emit `OpCode::CastCheck` (`type_tag = 2`), truncating and sign-extending 32-bit or 64-bit integer values modulo `2^16`.

## Syntax and Lexical Grammar

An `int16` type annotation is valid in any `base_type` grammatical position defined in [Static Type System](../types.md), including array declarations (`int16[]`, `int16[][]`), structural tuples (`(int16, int16)` or `tuple<int16, string>`), generic type parameter arguments (`List<int16>`), and callable function pointer types (`int16(*)(int16, int32)`). The lexer reserves `int16` unconditionally in `KEYWORDS` (`crates/solix-common/src/tokens.rs`) as `TokenKind::PrimitiveInt16`, while `type_resolver.rs` additionally resolves the identifier `short` onto `PrimitiveKind::Int16`. Invalid type syntax in declarations or casts emits `E0105` (`ExpectedTypeName`), `E0110` (`ExpectedTypeInCast`), or `E0157` (`DotNotAllowedInTypePath`).

```ebnf
int16_type        ::= ( "int16" | "short" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
signed_int16_lit  ::= [ "-" ] integer_literal ;
integer_literal   ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit       ::= ( "0" | NON_ZERO_DIGIT { DIGIT | "_" } ) [ "L" | "l" ] ;
hex_lit           ::= "0" ( "x" | "X" ) HEX_DIGIT { HEX_DIGIT | "_" } [ "L" | "l" ] ;
binary_lit        ::= "0" ( "b" | "B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

Literal tokens supplied to `int16` expressions obey [`handle_number`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs) and [`parse_numeric_literal`](../../../../crates/solix-compilation/src/phases/parser/parser.rs). Decimal integers with multiple digits cannot start with `0` (`E0016`), `0x`/`0X` hex and `0b`/`0B` binary literals require at least one valid digit (`E0014`, `E0015`), and underscores used as visual separators (such as `32_767` or `0x7F_FF`) cannot appear at the start, at the end, or adjacent to another underscore (`E0017`). Unary `-` combines with an integer literal in the AST (`Expression::Unary`), allowing `-32768` to pass literal range checking cleanly in `pass3_type_checking.rs`, while any literal exceeding `u64` triggers `E0150` (`IntegerLiteralOverflow`).

## Contextual Rules, Modifiers, and Type Semantics

Every non-entry value slot permits `int16`: local [Variable Declarations](../statements/declarations/variable.md), class and interface [Field Declarations](../statements/declarations/field.md), callable parameters and return types, `alias` declarations, generic instantiations, `sizeof(int16)`, `default(int16)`, `cast(expr, int16)`, array lengths (`new ElemType[size]`), array subscripts, `switch` discriminants and constant `case` labels, and `exit` status codes. However, `int16` cannot serve as the return type of `main()` (`E0243` `MainMethodSignatureInvalid`, which permits only `void` or `int32`), cannot participate in `instanceof` checks (`E0270` `InvalidTypeForInstanceOf`), cannot receive `null` (`E0203` `TypeMismatch`), and cannot be read before definite initialization on a local path (`E0272` `UninitializedVariableUsed`).

Modifier permissions on `int16` declarations match scalar value rules. Local `int16` variables accept only `const` (requiring a compile-time constant expression per `E0287` and blocking reassignments via `E0210`) and reject visibility or dispatch qualifiers with `E0117` (`ModifierOnLocalVariable`). Class fields typed as `int16` accept a single access modifier (`public`, `protected`, `private`, or `internal`, rejecting duplicates or conflicts with `E0172`/`E0173`), `static`, `const`, and `extern` (disallowing initializers via `E0154`), while forbidding `weak` with `E0229` (`InvalidWeakModifier`) because `int16` holds no ARC reference. Methods returning `int16` support `public`/`protected`/`private`/`internal`, `static` (forbidden on free functions `E0174` and constructors/destructors `E0280`), `virtual`/`override`/`abstract`/`final`, `inline`, `extern`, and `native`.

Contextual coercion and widening rules govern mixed-width expressions precisely. In `is_literal_compatible_with_type`, decimal literals in `0 ..= 32767`, hex/binary `LiteralValue::UInt` literals in `0 ..= 32767`, and unary-negated literals representing `-32768 ..= 32767` coerce directly to `int16`; any literal outside those bounds—such as `32768` or `0x8000`—fails coercion with `E0203`, `E0239`, `E0240`, or `E0213`. Between typed variables, `int8` and `uint8` widen implicitly to `int16`, whereas `uint16`, `int32`, `uint32`, `int64`, `uint64`, `float32`, and `float64` do not; `int16` itself widens implicitly to `int32`, `int64`, `float32`, and `float64`, and `enum` variants assign implicitly to `int16`. All binary expressions evaluate left-to-right: arithmetic operators (`+`, `-`, `*`, `/`, `%`) promote `int16` to `int32` (unless a `uint32`, `uint64`, `int64`, `float32`, or `float64` operand promotes the result higher), while bitwise operators (`&`, `|`, `^`, `<<`, `>>`) require integer operands (`E0288`) and keep `left_type` (`int16`). Unary `-` and `~` preserve `int16`, and `++`/`--` require mutable l-values (`E0107`, `E0210`/`E0253`).

> [!IMPORTANT]
> Unsigned 16-bit values (`uint16`, ranging `0 ..= 65_535`) never widen implicitly to `int16` (`-32_768 ..= 32_767`) because values above `32_767` cannot be represented without sign reinterpretation; convert explicitly with `cast(unsigned_val, int16)` or widen both operands to `int32`.

## Ownership, Lowering, and Runtime Behavior

`PrimitiveKind::Int16` returns `false` from both `Type::is_reference_type()` and `Type::is_gc_managed_reference_type()`, so [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) generates zero `IncRef` or `DecRef` instructions for `int16` values and omits them from `ClassLayout::reference_field_offsets` and `weak_field_offsets`. Within register frames, [Bytecode Emission](../../compilation/pipeline/emitter/bytecode_emitter.md) lowers `int16` values into `Value::I32(i32)` (`TAG_I32` `0x7FFE_0000_0000_0000` in 64-bit NaN-boxed storage). Literals lower to `OpCode::LoadI32`, `sizeof(int16)` folds at compile time to `LoadI32 2`, and `default(int16)` emits `LoadI32 0`.

Heap storage preserves `2`-byte compactness. In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), an `int16` field records `field_size = 2` and `field_type_tag = 3` in `ClassLayout` with a 4-byte minimum slot stride (`field_size.max(4)`), writing the low `u16` bytes little-endian on `SetField` and sign-extending (`as i16 as i32`) back into `Value::I32` on `GetField`. Similarly, `int16[]` arrays (`BlockTag::ArrayRef`) pack elements at `2` bytes per index, and `GetArray` (`decode_array_element_slow` in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs)) loads little-endian half-words and sign-extends them into `Value::I32`.

At runtime in the [Fast Interpreter](../../runtime/execution/interpreter.md) and Cranelift JIT, arithmetic instructions (`AddI32`, `SubI32`, `MulI32`, `NegI32`) wrap modulo `2^32`, while `DivI32` and `ModI32` trap with `RuntimeErrorCode::DivideByZero` (`R0003`) if the divisor is `0`. Bitwise shifts (`Shl`, `Shr`) mask the shift count with `& 31` (`wrapping_shl`/`wrapping_shr` on `i32`, preserving sign on right shift) and trap with `RuntimeErrorCode::InvalidOperand` (`R0026`) on negative shift counts. Explicit `cast(expr, int16)` emits `OpCode::CastCheck` with `type_tag = 2`, truncating `Value::I32` or `Value::I64` payloads via `as i16 as i32` in two's complement or trapping with `RuntimeErrorCode::InvalidCast` (`R0006`) if the operand is not an integer; see [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid example below demonstrates `int16` literal bounds (`-32768 ..= 32767`), implicit widening from `uint8` into `int16`, bitwise flag composition that preserves `int16`, explicit `cast(..., int16)` narrowing after `int32`-promoted arithmetic, and packed `int16[]` array indexing.

```solix
package app.primitives_int16_demo;

import solix.io.Console;

public class SampleBuffer {
    public int16[] samples;
    public const int16 min_sample = -32768;

    public SampleBuffer(int32 capacity) {
        this.samples = new int16[capacity];
    }

    public void write_biased(int32 index, int16 base_sample, uint8 offset_byte) {
        int16 widened_offset = offset_byte;
        int32 combined = base_sample + widened_offset;
        this.samples[index] = cast(combined, int16);
    }
}

public class Main {
    public static int32 main() {
        SampleBuffer audio = new SampleBuffer(4);
        audio.write_biased(0, default(int16), 200);
        int16 masked = audio.samples[0] & 0x00FF;
        int32 halfword_bytes = sizeof(int16);

        Console::println("size=" + halfword_bytes + ", masked=" + masked);
        return cast(SampleBuffer::min_sample, int32) + 32768;
    }
}
```

The anti-patterns below show failures caught at compile time: assigning `uint16` to `int16` without an explicit `cast` fails with `E0203` (`TypeMismatch`), supplying a literal outside `-32768 ..= 32767` (such as `32768` or `0x8000`) fails with `E0203`, using `int16` as a `weak` field triggers `E0229` (`InvalidWeakModifier`), and returning `int16` from `main()` triggers `E0243` (`MainMethodSignatureInvalid`).

```solix
package app.primitives_int16_antipatterns;

public class Main {
    // Anti-Pattern -> E0243 (MainMethodSignatureInvalid): main() cannot return int16
    // public static int16 main() { return 0; }

    public static int32 main() {
        // Anti-Pattern -> E0203 (TypeMismatch): 32768 exceeds int16 max (32767)
        // int16 too_large = 32768;

        // Anti-Pattern -> E0203 (TypeMismatch): uint16 does not implicitly convert to int16
        // uint16 raw_port = 8080;
        // int16 signed_port = raw_port;

        // Anti-Pattern -> E0288 (BitwiseOperatorOnNonInteger): bitwise ops reject floats
        // float32 ratio = 1.5;
        // int16 bad_bits = cast(10, int16) & ratio;
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes all `16` primitive types and summarizes scalar-versus-reference storage.
- [Static Type System](../types.md) — Defines `int16` within Solix's widening, narrowing, and assignability rules.
- [Literal Expressions](../expressions/literal.md) — Details numeric literal scanning (`0x`, `0b`, `_` separators) and `E0014`–`E0017` / `E0150` diagnostics.
- [Cast Expression](../expressions/cast.md) — Specifies `cast(expr, int16)` modulo-`2^16` truncation and sign extension.
- [Binary Expressions](../expressions/binary.md) — Explains `int32` arithmetic promotion and bitwise type preservation.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Covers contextual literal coercion (`E0203`) and entry-point rules (`E0243`).
- [Runtime Value Model](../../runtime/execution/value_model.md) — Details `Value::I32` register storage and tagged representation.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `int16` as the 2-byte signed integer primitive.
- [Language Architecture](../../../architecture/language.md) — Surveys `int16` as part of Solix's unboxed scalar family.
- [Primitive `int8`](int8.md) — Links to `int16` as an implicit lossless widening target.
- [Primitive `int32`](int32.md) — References `int16` as a smaller signed scalar widening into `int32`.
- [Primitive `uint16`](uint16.md) — Contrasts unsigned 16-bit range (`0 ..= 65_535`) with signed `int16`.
