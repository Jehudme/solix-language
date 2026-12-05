# Primitive Type: `uint64`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `uint64` primitive is Solix's widest unsigned integer scalar, occupying `8` bytes across `0 ..= 18_446_744_073_709_551_615` (`0 ..= 2^64 - 1`) with contextual C-family alias `ulong`. Used for 64-bit bitflags, opaque FFI handles, cryptographic state words, and monotonic counters, `uint64` is the default inferred type for standalone unsigned literals exceeding `4_294_967_295` and is a terminal unsigned widening target with zero ARC overhead. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules reside in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

> [!IMPORTANT]
> `uint64` has **no** implicit widening targets—not even [`int64`](int64.md) or [`float64`](float64.md)—because `uint64` exceeds both `2^63 - 1` and IEEE-754 `float64`'s `53`-bit significand precision. All conversions out of `uint64` require explicit [`cast(expr, TargetType)`](../expressions/cast.md).

## Type Syntax & Bounds

```ebnf
uint64_type ::= ( "uint64" | "ulong" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`uint64` is a reserved keyword; `ulong` is a contextual alias accepted in type positions. `sizeof(uint64)` evaluates to `8` (`int32`) and `default(uint64)` evaluates to `0` (`uint64`).

## Coercion, Widening & Arithmetic Semantics

- **Literal Inference & Coercion:** Standalone `0x`/`0b` literals above `4_294_967_295` (and decimals between `2^63` and `2^64 - 1`) default to `uint64`; literals above `2^64 - 1` emit `E0150` (`IntegerLiteralOverflow`). In a `uint64` context, any non-negative literal up to `2^64 - 1` coerces implicitly, whereas negative literals fail with `E0203`.
- **Widening & Unary/Binary Promotion:** `uint8`, `uint16`, and `uint32` widen implicitly into `uint64`; `uint64` widens to nothing. Applying unary `-` to a typed `uint64` expression yields `int64`. Binary arithmetic mixing `uint64` with `uint8`/`uint16`/`uint32`/`int32` yields `uint64`, whereas mixing with `int64`, `float32`, or `float64` promotes to `int64`, `float32`, or `float64` respectively. `uint64` is rejected as `main()`'s return type (`E0243`).
- **64-Bit Unsigned Operations:** Division, modulo, logical zero-fill `>>` (shift distance masked `& 63`), and relational comparisons execute as unsigned 64-bit operations.

> [!WARNING]
> **Float-Conversion Caveat:** Casting a `uint64` value with bit 63 set (`>= 2^63`) directly via `cast(uint64_val, float64)` currently performs a signed 64-bit integer-to-float conversion at runtime, producing a negative float rather than an unsigned magnitude.

> [!NOTE]
> **Compiler & Runtime Lowering:** 64-bit constant-pool emission and unsigned literal inference are detailed in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) and [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md). Packed 8-byte heap fields/arrays, unsigned 64-bit VM/JIT opcodes, and trap behavior are specified in [Object Layout](../../runtime/memory/object_layout.md), [Runtime Value Model](../../runtime/execution/value_model.md), and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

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
        uint64[] handle_table = new uint64[2];
        handle_table[0] = high_bit_mask;
        handle_table[1] = Main::combine_words(0x8000_0000, 0x0000_002A) + default(uint64);

        if ((handle_table[1] > handle_table[0]) && (sizeof(uint64) == 8)) {
            return cast(handle_table[1] & 0xFFFF_FFFF, int32) - 42;
        }
        return 1;
    }
}
```

```solix
// Anti-Pattern: weak scalar, negative literal, implicit widening from uint64, and overflow
package app.prim_uint64_invalid;

public class BadHandle {
    // private weak uint64 weak_handle = 1;                  // E0229: weak requires a reference type

    public static int32 main() {
        // uint64 negative_handle = -1;                      // E0203: negative literal in uint64
        // uint64 large_handle = 0xFFFF_FFFF_FFFF_FFFF;
        // int64 signed_copy = large_handle;                 // E0203: explicit cast required
        // float64 float_copy = large_handle;                // E0203: explicit cast required
        // uint64 too_large = 18_446_744_073_709_551_616;    // E0150: IntegerLiteralOverflow
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Terminal unsigned widening rules and IEEE-754 rationale.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(expr, TargetType)` conversions from `uint64`.
- [Runtime Value Model](../../runtime/execution/value_model.md) — 64-bit register value storage.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`).
