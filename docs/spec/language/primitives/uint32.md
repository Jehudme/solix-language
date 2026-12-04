# Primitive Type: `uint32`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `uint32` primitive is Solix's unsigned 32-bit scalar integer type, representing exact non-negative integers from `0` to `4_294_967_295` (`0x0000_0000` through `0xFFFF_FFFF`). It is the standard Solix type for 32-bit bitmasks, CRC32 and hash digests, RGBA pixel packs, IPv4 addresses, and unsigned arithmetic counters where the full 32-bit positive range is needed without dedicating 64 bits of storage per element. Like all numeric value types (`PrimitiveKind::UInt32`) in [the Static Type System](../types.md), `uint32` is non-nullable, passes strictly by value, and requires explicit conversions when crossing signedness or narrowing boundaries.

Through the compiler frontend, `uint32` has a distinctive literal-inference role compared to narrower unsigned types. The [lexer](../../compilation/pipeline/lexer.md) emits `TokenKind::PrimitiveUint32` for the `uint32` keyword and scans decimal, hexadecimal (`0x`), and binary (`0b`) constants as `Number` tokens. The [parser](../../compilation/pipeline/parser.md) maps `0x` and `0b` literals (as well as decimals above `i64::MAX`) to `LiteralValue::UInt`. In Pass 3 of [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md), any standalone `LiteralValue::UInt` within `0..=u32::MAX` defaults directly to `uint32` even without a type annotation context, while contextual coercion (`coerce_literal_node_type`) also narrows decimal `LiteralValue::Int` literals in `0..=4_294_967_295` into `uint32`.

> [!NOTE]
> Inside the 64-bit register VM, `uint32` values travel in `Value::I32` immediate slots (carrying raw 32-bit two's-complement bit patterns) and execute via dedicated unsigned instructions—`DivU32`, `ModU32`, `Lshr`, `LtU32`, `LteU32`, `GtU32`, and `GteU32`—so values with bit 31 set (such as `0xFFFF_0000`) divide, shift, and compare strictly as unsigned integers.

At runtime, `uint32` values never allocate on the heap, never emit `IncRef`/`DecRef` ARC barriers, and never participate in cycle collection. Class fields of type `uint32` benefit from the VM's fast-path `GetField` and `SetField` paths (`field_tag == 6`), and `uint32[]` arrays pack densely at 4 bytes per element on the [Virtual Heap](../../runtime/memory/virtual_heap.md).

## Syntax and Lexical Grammar

`uint32` is a reserved keyword token (`PrimitiveUint32`) recognized by `lookup_keyword` during tokenization, barring its use as an identifier, while its C-family contextual alias `uint` is lexed as an `Identifier` and mapped to `PrimitiveKind::UInt32` by [`resolve_type_annotation`](../../compilation/pipeline/binder/type_resolver.md). It serves as a `base_type` terminal across variable declarations, field declarations, function and method signatures, generic arguments (`List<uint32>`), multidimensional arrays (`uint32[]`), tuples (`tuple<uint32, uint32>`), function pointers (`uint32(*)(uint32)`), and built-in `cast(expr, uint32)`, `sizeof(uint32)`, and `default(uint32)` forms.

```ebnf
uint32_type      ::= "uint32" ;
type_annotation  ::= base_type [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
base_type        ::= uint32_type | other_primitive_kw | qualified_ident [ "<" type_list ">" ] ;
uint32_literal   ::= decimal_lit | hex_lit | binary_lit ;
decimal_lit      ::= "0" | NON_ZERO_DEC { DEC | "_" } [ "L" | "l" ] ;
hex_lit          ::= ( "0x" | "0X" ) HEX { HEX | "_" } [ "L" | "l" ] ;
binary_lit       ::= ( "0b" | "0B" ) ( "0" | "1" ) { "0" | "1" | "_" } [ "L" | "l" ] ;
```

In [Lexical Grammar](../lexical.md), hex literals (`0xFFFF_0000`) and binary literals (`0b1010_0101`) strip internal underscores during parsing; invalid prefix digits fail lexing with `E0014` (`MalformedHexLiteral`) or `E0015` (`MalformedBinaryLiteral`), leading-zero decimal integers fail with `E0016` (`LeadingZeroIntegerLiteral`), and misplaced underscores fail with `E0017` (`MalformedNumericLiteral`). Literals overflowing 64-bit representation emit `E0150` (`IntegerLiteralOverflow`) during parsing, while malformed type positions or `cast` expressions trigger `E0105`, `E0110`, or `E0169`.

## Contextual Rules, Modifiers, and Type Semantics

`uint32` is valid in local variables, `const` bindings, class instance and `static` fields, method and free-function parameters and return types, `switch` discriminants, `enum` value assignments, array length/index expressions, and generic type parameters. It is prohibited as an `instanceof` operand (`E0270` `InvalidTypeForInstanceOf`), cannot hold `null`, and cannot appear as an exception type in `throw` (`E0316`) or `catch` (`E0315`). Note also that Solix's program entry point (`main`) requires `int32` or `void` return type, so declaring `main` with return type `uint32` triggers `E0243` (`MainMethodSignatureInvalid`).

Modifier permissions on `uint32` follow scalar value rules. Class fields permit one visibility modifier (`public`, `protected`, `private`, or `internal`) along with `static`, `const`, or `extern`; local variables permit only `const` (`E0117` rejects visibility modifiers on locals). Using `weak` on a `uint32` field fails Pass 2 validation with `E0229` (`InvalidWeakModifier`) because `weak` is restricted to ARC-managed reference types. Any `const uint32` declaration must be initialized with a compile-time constant expression (`E0287` `InvalidExpressionInConstantContext`) and cannot be reassigned (`E0210` `CannotAssignToConst`). Duplicate or conflicting modifiers emit `E0172`, `E0173`, `E0273`, `E0274`, `E0275`, `E0174`, or `E0280`, and reading an uninitialized local `uint32` emits `E0272` (`UninitializedVariableUsed`).

> [!IMPORTANT]
> Unlike `uint8` and `uint16` arithmetic which promotes to `int32`, binary arithmetic (`+`, `-`, `*`, `/`, `%`) between a `uint32` operand and an `int32` (or narrower integer) operand promotes to `uint32`, whereas mixing `uint32` with `uint64`, `int64`, `float32`, or `float64` promotes to the wider type.

Type compatibility and coercion rules for `uint32` preserve exact unsigned value range guarantees. Contextual literal coercion accepts any non-negative `LiteralValue::Int` or `LiteralValue::UInt` in `0..=4_294_967_295` (`u32::MAX`). Negative literals (`-1`) and literals `>= 4_294_967_296` fail compatibility and emit `E0203` (`TypeMismatch`), `E0240` (`FieldInitializerTypeMismatch`), `E0239` (`ArgumentTypeMismatch`), `E0213` (`ReturnTypeMismatch`), or `E0286` (`ParameterDefaultValueMismatch`).

For typed expressions, `Type::is_widening_convertible_to` permits `uint8` and `uint16` to widen implicitly into `uint32`, and permits `uint32` to widen implicitly into `uint64`, `int64`, and `float64`. Notice two critical boundaries verified in `crates/solix-common/src/types.rs`: first, `uint32` does **not** widen implicitly to `int32` because values `2_147_483_648..=4_294_967_295` exceed `i32::MAX`; second, `uint32` does **not** widen implicitly to `float32` because 32-bit IEEE 754 `float32` only has 24 bits of significand precision and loses low-order bits on large 32-bit integers. Converting `uint32` to `int32` or `float32` (or narrowing `uint64`/`int64`/`float64` into `uint32`) requires an explicit `cast(expr, TargetType)`. Binary operands evaluate strictly left to right, and `uint32` supports all unary numeric ops (`+`, `-`, `~`, `++`, `--`), bitwise/shift ops (`&`, `|`, `^`, `<<`, `>>`), relational comparisons, and array indexing/sizing, while rejecting logical `!` and boolean conditions (`E0203` / `E0249`).

## Ownership, Lowering, and Runtime Behavior

`uint32` carries zero Automatic Reference Counting (`ARC`) overhead because `Type::is_reference_type()` is `false`. The compiler inserts no `IncRef` or `DecRef` opcodes around `uint32` bindings, `ClassLayout` keeps `uint32` field offsets out of `reference_field_offsets` and `weak_field_offsets`, and the cycle collector never inspects `uint32` data.

In [Object Layout](../../runtime/memory/object_layout.md), a `uint32` instance field occupies **4 bytes** (`byte_size() == 4`, `field_type_tag == 6`), allowing direct fast-path `GetField` (`raw_flags == 12`) and `SetField` (`field_tag == 6`) 32-bit unaligned reads and writes on `VirtualHeap` without entering the slow-path handler. Similarly, `uint32[]` arrays allocate **4 bytes per element** (`elem_size = 4`, `elem_type_tag = 7`) and decode via `decode_array_element_slow` (`raw_word as u32 as i32`) into `Value::I32`. In register frames and 64-bit NaN-boxed storage, `uint32` resides in `Value::I32`, zero-extending its 32-bit payload (`*int_val as u32 as u64`) under `TAG_I32` in `to_raw_u64` and sign-preserved via `read_u32_fast` (`raw_integer as u32`) when consumed by unsigned VM opcodes.

> [!WARNING]
> Because `Value::I32` stores 32 bits in a Rust `i32` carrier, `uint32` values above `2_147_483_647` hold negative `i32` bit patterns in raw `Value::I32` and therefore rely on the emitter selecting `DivU32`, `ModU32`, `Lshr`, and `LtU32`–`GteU32` rather than signed `DivI32`/`Shr`/`LtI32`. Note also that `ConvIToF` reads via `read_i64_fast`, which sign-extends `Value::I32` before converting to `f64` if an upper-bit `uint32` is cast directly to `float64` without widening to `uint64` first.

During bytecode generation in [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), `uint32` literals within `0..=i32::MAX` emit `LoadI32`, while literals in `2_147_483_648..=4_294_967_295` emit `LoadConst` from the constant pool (`LiteralValue::UInt` branch for values exceeding `i32::MAX`). `sizeof(uint32)` emits `LoadI32` with `4`, and `default(uint32)` emits `LoadI32` with `0`. Arithmetic and bitwise expressions lower to `AddI32`, `SubI32`, `MulI32`, `DivU32`, `ModU32`, `Band`, `Bor`, `Bxor`, `Bnot`, `Shl`, `Lshr` (unsigned zero-fill right shift), `EqI32`, `NeqI32`, and `LtU32`–`GteU32`. Explicit `cast(expr, uint32)` emits `CastCheck` (`tag = 7`), truncating 64-bit integers (`primitive_number as i32`), or `ConvFToI` for float sources. In [Interpreter Dispatch](../../runtime/execution/interpreter.md) and Cranelift JIT execution, `/ 0` or `% 0` in `DivU32`/`ModU32` raises `R0003` (`DivideByZero`), and negative shift counts raise `R0026` (`InvalidOperand`) as documented in [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

The valid example below demonstrates `uint32` bitmasking with hexadecimal literals, unsigned logical right shift (`>>`), unsigned comparison (`>`), `sizeof(uint32)` / `default(uint32)`, lossless widening to `uint64`, and `uint32[]` array indexing.

```solix
package app.prim_uint32;

public class Main {
    public static uint32 extract_upper_half(uint32 bit_word) {
        uint32 masked = bit_word & 0xFFFF_0000;
        return masked >> 16;
    }

    public static int32 main() {
        const uint32 header_magic = 0x8000_00FF;
        uint32 shifted = Main::extract_upper_half(header_magic);
        uint32 fallback = default(uint32);

        uint32[] flags_list = new uint32[2];
        flags_list[0] = header_magic;
        flags_list[1] = shifted + fallback;

        uint64 widened_magic = flags_list[0];
        bool is_high_bit_set = flags_list[0] > 0x7FFF_FFFF;
        int32 width_bytes = sizeof(uint32);

        if (is_high_bit_set && (widened_magic == 0x8000_00FF) && (width_bytes == 4)) {
            return 0;
        }
        return 1;
    }
}
```

In this valid example, `0x8000_00FF` sets bit 31 and defaults natively to `uint32`. Because `flags_list[0] > 0x7FFF_FFFF` lowers to `GtU32`, `0x8000_00FF` compares strictly greater than `0x7FFF_FFFF` (`true`), and `masked >> 16` lowers to `Lshr`, zero-filling the upper 16 bits to produce `0x0000_8000`.

```solix
// Anti-Pattern: implicit int32/float32 conversions, overflow literal, and weak field
package app.prim_uint32_invalid;

public class BadMask {
    // Triggers E0229 (InvalidWeakModifier): value primitives cannot be 'weak'.
    private weak uint32 weak_mask = 0xFF;

    public static int32 main() {
        // Triggers E0203 (TypeMismatch): 4294967296 exceeds uint32 maximum (4294967295).
        uint32 overflow_mask = 4_294_967_296;

        // Triggers E0203 (TypeMismatch): uint32 cannot implicitly convert to int32 or float32.
        uint32 raw_bits = 0x8000_0001;
        int32 signed_bits = raw_bits;
        float32 approx_bits = raw_bits;

        return 0;
    }
}
```

Attempting to assign `4_294_967_296` to `uint32` fails contextual range checking (`E0203`), assigning `uint32` to `int32` or `float32` fails `is_widening_convertible_to` (`E0203`) because neither target preserves all `uint32` values losslessly, and `weak uint32` fails Pass 2 hierarchy validation (`E0229`).

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Lists all 16 built-in primitive types and summarizes `uint32` width and range.
- [Static Type System](../types.md) — Defines `uint32` widening boundaries (`uint32 -> uint64/int64/float64`) and explicit cast rules.
- [Lexical Grammar](../lexical.md) — Specifies `0x`/`0b` literals, underscore separators, and `E0014`–`E0017` lexical diagnostics.
- [Explicit Cast Expression](../expressions/cast.md) — Documents `cast(expr, uint32)` truncation and float-to-integer conversion.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Explains `LiteralValue::UInt` default typing and binary type promotion.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Explains `Value::I32` register storage and 32-bit unsigned bit-pattern handling.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — Documents `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`) traps.

### Used By / Referenced From
- [Primitives Index](README.md) — Indexes `uint32` in the unsigned integer family.
- [Static Type System](../types.md) — References `uint32` in widening chains from `uint8`/`uint16` and into `uint64`/`int64`/`float64`.
- [Literal Expression](../expressions/literal.md) — Uses `uint32` as the default inferred type for 32-bit hex and binary literals.
- [Binary Expressions](../expressions/binary.md) — Routes `uint32` operations to `DivU32`, `ModU32`, `Lshr`, and `LtU32`–`GteU32` opcodes.
