# Primitive Type: `uint64`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `uint64` primitive is Solix's unsigned 64-bit integer type, covering the complete 64-bit non-negative range `0` through `18_446_744_073_709_551_615` (`0x0000_0000_0000_0000` through `0xFFFF_FFFF_FFFF_FFFF`, or `2^64 - 1`). It serves as Solix's highest-capacity unsigned integer scalar for 64-bit bitflags, opaque native FFI handles, cryptographic state words, nanosecond monotonic counters, and large byte offsets. Defined by `PrimitiveKind::UInt64` in [the Static Type System](../types.md), `uint64` is a non-nullable value type with strict value-copy semantics and zero heap allocation.

Through compilation, `uint64` spans the full 64-bit numeric literal pathway. During [lexical analysis](../../compilation/pipeline/lexer.md), `uint64` maps to the reserved keyword `TokenKind::PrimitiveUint64`, while decimal, hexadecimal (`0x`), and binary (`0b`) literals—optionally terminated by `L` or `l`—are scanned as `Number` tokens. The [parser](../../compilation/pipeline/parser.md) parses hex, binary, and decimals above `i64::MAX` directly into `LiteralValue::UInt(u64)`, emitting `E0150` (`IntegerLiteralOverflow`) only if the value exceeds `u64::MAX`. During Pass 3 of [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), any `LiteralValue::UInt` above `u32::MAX` defaults to `uint64` even without an explicit type annotation, while contextual literal coercion accepts both any `LiteralValue::UInt` and any non-negative `LiteralValue::Int` into a `uint64` target.

> [!IMPORTANT]
> Unlike `uint8`, `uint16`, and `uint32`, `uint64` has **no** implicit widening targets—not even `int64`, `float32`, or `float64`—because `uint64` exceeds `i64::MAX` (`2^63 - 1`) and exceeds the exact 53-bit integer significand range of IEEE 754 `float64`. Converting `uint64` to any signed integer or floating-point type requires an explicit `cast(expr, TargetType)`.

At runtime, `uint64` values reside unboxed in `Value::I64` register slots (`RegType::I64` in Cranelift JIT), occupy **8 bytes** in packed `ObjectLayout` fields and `uint64[]` arrays, incur zero `IncRef`/`DecRef` ARC overhead, and execute unsigned 64-bit division, remainder, logical right shift, and unsigned comparisons (`DivU64`, `ModU64`, `Lshr`, `LtU64`–`GteU64`) inside [Interpreter Dispatch](../../runtime/execution/interpreter.md).

## Syntax and Lexical Grammar

The keyword `uint64` is reserved unconditionally in `lookup_keyword` (`PrimitiveUint64`) and cannot be used as an identifier, while its C-family contextual alias `ulong` is lexed as an `Identifier` and mapped to `PrimitiveKind::UInt64` by [`resolve_type_annotation`](../../compilation/pipeline/binder/type_resolver.md). It acts as a `base_type` terminal in variable and field declarations, parameter and return signatures, array types (`uint64[]`), tuple types (`tuple<uint64, uint64>`), generic arguments (`Map<uint64, string>`), function pointers (`uint64(*)(uint64)`), and `cast`/`sizeof`/`default` expressions.

```ebnf
uint64_type      ::= "uint64" ;
type_annotation  ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type        ::= uint64_type | other_primitive_kw | qualified_ident [ "<" type_list ">" ] ;
uint64_literal   ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit      ::= "0" | NON_ZERO_DEC { DEC | "_" } [ "L" | "l" ] ;
hex_lit          ::= ( "0x" | "0X" ) HEX { HEX | "_" } [ "L" | "l" ] ;
binary_lit       ::= ( "0b" | "0B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

Literal tokenization follows [Lexical Grammar](../lexical.md). Decimal integers must not begin with `0` followed by digits or underscores (`E0016` `LeadingZeroIntegerLiteral`), hex and binary prefixes require at least one radix digit (`E0014` `MalformedHexLiteral` and `E0015` `MalformedBinaryLiteral`), and underscore separators cannot appear at boundaries or consecutively (`E0017` `MalformedNumericLiteral`). Note that the lexer accepts an optional `L`/`l` suffix on integer literals, and `parse_numeric_literal` strips `L`/`l` before parsing into `i64` or `u64`; any literal larger than `18_446_744_073_709_551_615` emits `E0150` (`IntegerLiteralOverflow`). Syntax violations in type annotations or casts emit `E0105` (`ExpectedTypeName`), `E0110` (`ExpectedTypeInCast`), `E0169` (`ExpectedCommaInCast`), or `E0157` (`DotNotAllowedInTypePath`).

## Contextual Rules, Modifiers, and Type Semantics

`uint64` is valid in local variables, `const` bindings, class instance and `static` fields, method/function parameters and return types, `switch` discriminants, `enum` conversions, array sizing/indexing expressions, and generic type arguments. It is disallowed in `instanceof` checks (`E0270` `InvalidTypeForInstanceOf`), cannot be initialized with `null`, cannot serve as an exception type in `throw` (`E0316`) or `catch` (`E0315`), and is rejected as the return type of `main` (`E0243` `MainMethodSignatureInvalid`).

Modifier rules enforce non-nullable value storage. On class fields, `uint64` accepts one visibility modifier (`public`, `protected`, `private`, or `internal`) and optional `static`, `const`, or `extern`; local `uint64` variables allow only `const` (`E0117` forbids visibility modifiers on locals). Marking a `uint64` field `weak` triggers `E0229` (`InvalidWeakModifier`) in Pass 2 because `weak` is exclusively for ARC-tracked heap objects. A `const uint64` declaration requires a compile-time constant expression initializer (`E0287` `InvalidExpressionInConstantContext`) and rejects reassignment (`E0210` `CannotAssignToConst`). Duplicate or invalid modifiers emit `E0172`, `E0173`, `E0273`–`E0275`, `E0174`, or `E0280`, and reading an uninitialized local `uint64` triggers `E0272` (`UninitializedVariableUsed`).

> [!IMPORTANT]
> Applying unary `-` to a typed `uint64` expression promotes the resulting expression type to `int64` in Pass 3 type checking, whereas binary arithmetic (`+`, `-`, `*`, `/`, `%`) mixing `uint64` with `uint8`/`uint16`/`uint32`/`int32` preserves `uint64`, and mixing `uint64` with `int64`, `float32`, or `float64` promotes to `int64`, `float32`, or `float64` respectively.

Contextual literal coercion (`is_literal_compatible_with_type`) accepts any `LiteralValue::UInt` (`0..=u64::MAX`) and any non-negative `LiteralValue::Int` (`>= 0`) into `uint64`. Negated literals (such as `-1`) cannot coerce to `uint64` and trigger `E0203` (`TypeMismatch`), `E0240` (`FieldInitializerTypeMismatch`), `E0239` (`ArgumentTypeMismatch`), `E0213` (`ReturnTypeMismatch`), or `E0286` (`ParameterDefaultValueMismatch`). Note also that in `evaluate_integer_constant` (used for `const` arithmetic folding), integer constant folding operates with checked `i64` arithmetic, whereas `LiteralValue::UInt` literals cast to `i64` for folding.

For typed expressions, `uint8`, `uint16`, and `uint32` widen implicitly into `uint64` via `Type::is_widening_convertible_to`. Conversely, `uint64` widens implicitly to nothing: converting `uint64` to `int64`, `uint32`, or `float64` (or converting `int64`/`float64` to `uint64`) requires explicit `cast(expr, TargetType)`. Binary operands evaluate strictly left to right, and `uint64` supports unary `+`, `-`, `~`, `++`, `--`, all bitwise and shift operators (`&`, `|`, `^`, `<<`, `>>`), relational comparisons, and array indexing/length contexts, while rejecting logical `!` (`E0203`) and non-boolean branch conditions (`E0249`).

## Ownership, Lowering, and Runtime Behavior

`uint64` is a non-reference value type (`is_reference_type() == false`, `is_gc_managed_reference_type() == false`). [ARC Insertion](../../compilation/pipeline/emitter/arc_insertion.md) emits zero `IncRef` or `DecRef` instructions for `uint64` values, and `ClassLayout` omits `uint64` field offsets from both `reference_field_offsets` and `weak_field_offsets`, avoiding any interaction with the cycle collector or destructors.

In [Object Layout](../../runtime/memory/object_layout.md), a `uint64` class field occupies **8 bytes** (`byte_size() == 8`, `field_type_tag == 8`) and uses the VM's fast-path 64-bit `GetField` (`raw_flags == 16`) and `SetField` (`field_tag == 8`) handlers to read and write unaligned little-endian `u64` words directly on `VirtualHeap`. In `uint64[]` arrays, each element occupies **8 bytes** (`elem_size = 8`, `elem_type_tag = 8`) and decodes via `decode_array_element_slow` (`Value::I64(raw_word as i64)`). In active VM registers and Cranelift JIT frames, `uint64` lives in `Value::I64` (`RegType::I64`). When serialized into a raw 64-bit NaN-boxed slot via `Value::to_raw_u64`, `Value::I64` values in `i32::MIN..=i32::MAX` pack under `TAG_I32`, while wider 64-bit patterns store the raw 64-bit word (decoded back via `from_raw_u64` whenever the upper bits do not collide with canonical NaN-box tags).

> [!WARNING]
> In [Interpreter Dispatch](../../runtime/execution/interpreter.md), `ConvIToF` (`cast(uint64_val, float64)`) currently reads its source register via `read_i64_fast`, performing a signed `i64 as f64` conversion rather than an unsigned `u64 as f64` conversion for values with bit 63 set (`>= 2^63`).

During bytecode lowering in [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), `uint64` constants emit `LoadConst` from the 64-bit constant pool (`add_i64`), `sizeof(uint64)` emits `LoadI32` with `8`, and `default(uint64)` emits `LoadI64` with `0`. Arithmetic, bitwise, and comparison operations lower to `AddI64`, `SubI64`, `MulI64`, unsigned `DivU64`, unsigned `ModU64`, `Band`, `Bor`, `Bxor`, `Bnot`, `Shl`, `Lshr` (64-bit logical right shift masked by `& 63`), `EqI64`, `NeqI64`, and unsigned relational opcodes `LtU64`, `LteU64`, `GtU64`, and `GteU64`. Explicit `cast(expr, uint64)` emits `CastCheck` with tag `8` (sign-extending `Value::I32` to `Value::I64` or preserving `Value::I64` bit patterns) or `ConvFToI` from floating-point registers. At runtime, dividing or taking modulo by `0` in `DivU64`/`ModU64` raises `R0003` (`DivideByZero`), and negative shift counts in `Shl`/`Lshr` raise `R0026` (`InvalidOperand`) per [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid example below demonstrates 64-bit hexadecimal literals exceeding `i64::MAX`, unsigned 64-bit comparisons (`>`), 64-bit logical right shifts (`>>`), lossless widening from `uint32` into `uint64`, `uint64[]` array storage, `sizeof(uint64)` / `default(uint64)`, and explicit `cast(..., int32)`.

```solix
package app.prim_uint64;

public class Main {
    public static uint64 combine_words(uint32 high_word, uint32 low_word) {
        uint64 upper = high_word;
        uint64 lower = low_word;
        return (upper << 32) | lower;
    }

    public static int32 main() {
        const uint64 high_bit_mask = 0x8000_0000_0000_0000;
        uint64 combined = Main::combine_words(0x8000_0000, 0x0000_002A);
        uint64 zero_word = default(uint64);

        uint64[] handle_table = new uint64[2];
        handle_table[0] = high_bit_mask;
        handle_table[1] = combined + zero_word;

        bool greater_than_mask = handle_table[1] > handle_table[0];
        uint64 shifted_low = handle_table[1] & 0xFFFF_FFFF;
        int32 width_bytes = sizeof(uint64);

        if (greater_than_mask && (width_bytes == 8)) {
            return cast(shifted_low, int32) - 42;
        }
        return 1;
    }
}
```

In this valid program, `0x8000_0000_0000_0000` sets bit 63 and resolves directly to `uint64`. Because `handle_table[1] > handle_table[0]` lowers to `GtU64`, `0x8000_0000_0000_002A` compares strictly greater than `0x8000_0000_0000_0000` (`true`), and `cast(shifted_low, int32)` narrows the masked lower bits safely for `main`'s `int32` return contract.

```solix
// Anti-Pattern: implicit widening from uint64, negative literal, and overflow above u64::MAX
package app.prim_uint64_invalid;

public class BadHandle {
    // Triggers E0229 (InvalidWeakModifier): value primitives cannot be 'weak'.
    private weak uint64 weak_handle = 1;

    public static int32 main() {
        // Triggers E0203 (TypeMismatch): negative literals cannot coerce to uint64.
        uint64 negative_handle = -1;

        // Triggers E0203 (TypeMismatch): uint64 cannot implicitly widen to int64 or float64.
        uint64 large_handle = 0xFFFF_FFFF_FFFF_FFFF;
        int64 signed_copy = large_handle;
        float64 float_copy = large_handle;

        // Triggers E0150 (IntegerLiteralOverflow): exceeds 64-bit unsigned capacity.
        uint64 too_large = 18_446_744_073_709_551_616;

        return 0;
    }
}
```

Every construct in this anti-pattern fails compilation cleanly: `weak uint64` triggers `E0229` in Pass 2, `-1` and implicit assignments from `uint64` to `int64` or `float64` trigger `E0203` in Pass 3, and `18_446_744_073_709_551_616` triggers `E0150` in the parser because it overflows 64 bits.

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes `uint64` alongside all 16 built-in primitive types.
- [Static Type System](../types.md) — Defines `uint64` as the terminal unsigned widening target with zero implicit widening outputs.
- [Lexical Grammar](../lexical.md) — Specifies 64-bit hex, binary, and decimal literal syntax and `E0014`–`E0017` diagnostics.
- [Explicit Cast Expression](../expressions/cast.md) — Documents `cast(expr, TargetType)` required for converting `uint64` to `int64` or `float64`.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains `LiteralValue::UInt` typing above `u32::MAX` and `u64` compatibility bounds.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Explains `Value::I64` register storage and raw 64-bit slot encoding.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`) traps.

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `uint64` as the 8-byte unsigned scalar primitive.
- [Static Type System](../types.md) — References `uint64` as the widening target for `uint8`, `uint16`, and `uint32`.
- [Literal Expression](../expressions/literal.md) — Infers `uint64` for standalone unsigned literals exceeding `4_294_967_295`.
- [Binary Expressions](../expressions/binary.md) — Routes `uint64` operations to `DivU64`, `ModU64`, `Lshr`, and `LtU64`–`GteU64` opcodes.
