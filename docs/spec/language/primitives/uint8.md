# Primitive Type: `uint8`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `uint8` primitive is Solix's unsigned 8-bit integer scalar, occupying `1` byte across `0 ..= 255` (`0x00 ..= 0xFF`) with contextual C-family alias `ubyte`. It is the canonical type for binary octets, pixel channels, network packet payloads, and dense byte buffers (`uint8[]`), offering 75% heap savings over `int32[]` while remaining non-nullable and ARC-free. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules reside in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

## Type Syntax & Bounds

```ebnf
uint8_type ::= ( "uint8" | "ubyte" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`uint8` is a reserved keyword; `ubyte` is a contextual alias accepted in type positions. `sizeof(uint8)` evaluates to `1` (`int32`) and `default(uint8)` evaluates to `0`.

## Coercion, Widening & Arithmetic Semantics

- **Contextual Literal Coercion:** Bare literals never default to `uint8`; in a `uint8` context, any non-negative decimal, hex, or binary literal in `0 ..= 255` coerces implicitly. Negative literals (`-1`) or constants `>= 256` fail with `E0203`, `E0239`, `E0240`, `E0213`, or `E0286`.
- **Widening & Narrowing:** `uint8` widens implicitly to `uint16`, `uint32`, `uint64`, `int16`, `int32`, `int64`, `float32`, and `float64`. It does **not** widen to [`int8`](int8.md) (`128..=255` exceed `127`), and no signed type widens into `uint8`. Explicit [`cast(expr, uint8)`](../expressions/cast.md) masks to the low 8 unsigned bits.
- **Promotion & Unsigned Ops:** Binary arithmetic (`+`, `-`, `*`, `/`, `%`) on two `uint8` operands promotes to `int32` (requiring `cast(..., uint8)` to store back into `uint8`). Division, modulo, `>>` (logical zero-fill right shift), and relational comparisons use unsigned semantics.

> [!TIP]
> Storing large byte buffers as `uint8[]` rather than `int32[]` reduces heap consumption by 75% (`1` byte per element versus `4` bytes) with zero ARC overhead.

> [!NOTE]
> **Compiler & Runtime Lowering:** Contextual range coercion and promotion are implemented in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Packed 1-byte heap fields/arrays, zero-extended 32-bit register execution, and unsigned VM/JIT instructions are specified in [Object Layout](../../runtime/memory/object_layout.md), [Runtime Value Model](../../runtime/execution/value_model.md), and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

```solix
package app.prim_uint8;

public class Main {
    public static uint8 blend_channel(uint8 base_channel, uint8 mask_bits) {
        return cast(base_channel & mask_bits, uint8);
    }

    public static int32 main() {
        const uint8 max_alpha = 255;
        uint8[] pixel_bytes = new uint8[4];
        pixel_bytes[0] = 0xC0;
        pixel_bytes[1] = 0b0011_1100;
        pixel_bytes[2] = Main::blend_channel(max_alpha, 0x0F);
        pixel_bytes[3] = default(uint8);

        int32 widened_sum = pixel_bytes[0] + pixel_bytes[2] + sizeof(uint8);
        return widened_sum - 208;
    }
}
```

```solix
// Anti-Pattern: weak scalar, null assignment, out-of-range literal, and uncast promoted sum
package app.prim_uint8_invalid;

public class BadByteHolder {
    // private weak uint8 invalid_weak_byte = 1; // E0229: weak requires a reference type

    public static int32 main() {
        // uint8 nullable_byte = null;           // E0203: value primitives cannot be null
        // uint8 overflow_byte = 256;            // E0203: exceeds uint8 max (255)
        // uint8 first_byte = 10;
        // uint8 second_byte = 20;
        // uint8 uncast_sum = first_byte + second_byte; // E0203: promotes to int32
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Numeric widening matrix and binary promotion priority.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(expr, uint8)` 8-bit masking rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Register execution and packed 1-byte storage details.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`).
