# Primitive Type: `uint32`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `uint32` primitive is Solix's unsigned 32-bit integer scalar, occupying `4` bytes across `0 ..= 4_294_967_295` (`0x0000_0000 ..= 0xFFFF_FFFF`) with contextual C-family alias `uint`. It is the standard type for 32-bit bitmasks, CRC32 digests, RGBA pixels, and IPv4 addresses, and serves as the default inferred type for standalone hexadecimal (`0x`) and binary (`0b`) literals within 32 bits. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules reside in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

## Type Syntax & Bounds

```ebnf
uint32_type ::= ( "uint32" | "uint" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`uint32` is a reserved keyword; `uint` is a contextual alias accepted in type positions. `sizeof(uint32)` evaluates to `4` (`int32`) and `default(uint32)` evaluates to `0`.

## Coercion, Widening & Arithmetic Semantics

- **Default Literal Typing & Coercion:** Standalone `0x`/`0b` literals up to `4_294_967_295` default to `uint32`; in a `uint32` context, any non-negative decimal, hex, or binary literal in `0 ..= 4_294_967_295` coerces implicitly. Negative literals or values `>= 4_294_967_296` fail with `E0203`.
- **Widening & Narrowing:** `uint8` and `uint16` widen implicitly into `uint32`, and `uint32` widens implicitly into `uint64`, `int64`, and `float64`. `uint32` does **not** widen implicitly to [`int32`](int32.md) (values above `2_147_483_647` overflow signed 32-bit range) or [`float32`](float32.md) (only 24 significand bits). `uint32` is rejected as `main()`'s return type (`E0243`).
- **Promotion & Unsigned Ops:** Binary arithmetic mixing `uint32` with `int32` or narrower integers promotes to `uint32`; mixing with `uint64`, `int64`, `float32`, or `float64` promotes to the wider type. Division, modulo, logical zero-fill `>>`, and relational comparisons execute strictly as unsigned 32-bit operations so bit-31 values such as `0x8000_0000` compare greater than `0x7FFF_FFFF`.

> [!WARNING]
> **Float-Conversion Caveat:** Direct conversion of a `uint32` value with bit 31 set (`>= 2_147_483_648`) to floating-point currently sign-extends the underlying 32-bit slot during integer-to-float conversion; widen to `uint64` or adjust explicitly before converting high-bit `uint32` values to `float64`.

> [!NOTE]
> **Compiler & Runtime Lowering:** Hex/binary literal inference and promotion are implemented in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Fast-path 4-byte field/array layout, unsigned 32-bit VM instructions, and runtime traps are specified in [Object Layout](../../runtime/memory/object_layout.md), [Runtime Value Model](../../runtime/execution/value_model.md), and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

```solix
package app.prim_uint32;

public class Main {
    public static uint32 extract_upper_half(uint32 bit_word) {
        return (bit_word & 0xFFFF_0000) >> 16;
    }

    public static int32 main() {
        const uint32 header_magic = 0x8000_00FF;
        uint32[] flags_list = new uint32[2];
        flags_list[0] = header_magic;
        flags_list[1] = Main::extract_upper_half(header_magic) + default(uint32);

        uint64 widened_magic = flags_list[0];
        bool is_high_bit_set = flags_list[0] > 0x7FFF_FFFF;
        if (is_high_bit_set && (widened_magic == 0x8000_00FF) && (sizeof(uint32) == 4)) {
            return 0;
        }
        return 1;
    }
}
```

```solix
// Anti-Pattern: overflow literal, implicit int32/float32 narrowing, and weak scalar
package app.prim_uint32_invalid;

public class BadMask {
    // private weak uint32 weak_mask = 0xFF;     // E0229: weak requires a reference type

    public static int32 main() {
        // uint32 overflow_mask = 4_294_967_296; // E0203: exceeds uint32 max
        // uint32 raw_bits = 0x8000_0001;
        // int32 signed_bits = raw_bits;         // E0203: uint32 does not widen to int32
        // float32 approx_bits = raw_bits;       // E0203: float32 has only 24 significand bits
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Numeric widening matrix and binary promotion priority.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(expr, uint32)` truncation and float conversions.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Unboxed 32-bit register representation details.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`).
