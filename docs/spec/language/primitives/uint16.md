# Primitive Type: `uint16`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `uint16` primitive is Solix's unsigned 16-bit integer scalar, occupying `2` bytes across `0 ..= 65_535` (`0x0000 ..= 0xFFFF`) with contextual C-family alias `ushort`. Built for TCP/UDP port numbers, framing headers, UTF-16 code units, and packed `uint16[]` buffers, `uint16` is non-nullable, copies by value, and incurs zero ARC overhead. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules reside in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

## Type Syntax & Bounds

```ebnf
uint16_type ::= ( "uint16" | "ushort" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`uint16` is a reserved keyword; `ushort` is a contextual alias accepted in type positions. `sizeof(uint16)` evaluates to `2` (`int32`) and `default(uint16)` evaluates to `0`.

## Coercion, Widening & Arithmetic Semantics

- **Contextual Literal Coercion:** In a `uint16` context, any non-negative decimal, hex, or binary literal in `0 ..= 65_535` coerces implicitly. Negative literals (`-1`) or constants `>= 65_536` fail with `E0203`, `E0239`, `E0240`, `E0213`, or `E0286`.
- **Widening & Narrowing:** [`uint8`](uint8.md) widens implicitly into `uint16`, and `uint16` widens implicitly into `uint32`, `uint64`, `int32`, `int64`, `float32`, and `float64`. Neither `int8`/`int16` -> `uint16` nor `uint16` -> `int16` widens implicitly (`E0203`). Explicit [`cast(expr, uint16)`](../expressions/cast.md) masks to the low 16 unsigned bits.
- **Promotion & Wrapping Caveat:** Binary arithmetic (`+`, `-`, `*`, `/`, `%`) on two `uint16` operands promotes to `int32`, so intermediate results do not wrap at `65_535` until explicitly narrowed with `cast(..., uint16)` or written to a `uint16` field/array element. Division, modulo, `>>` (logical zero-fill), and comparisons use unsigned semantics.

> [!NOTE]
> **Compiler & Runtime Lowering:** Contextual range checks and promotion are implemented in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Packed 2-byte heap storage, zero-extended 32-bit register execution, and unsigned VM instructions are specified in [Object Layout](../../runtime/memory/object_layout.md), [Runtime Value Model](../../runtime/execution/value_model.md), and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

```solix
package app.prim_uint16;

public class Main {
    public static uint16 pack_port_and_flags(uint8 service_flag, uint16 base_port) {
        uint16 widened_flag = service_flag;
        return cast((widened_flag << 8) | (base_port & 0x00FF), uint16);
    }

    public static int32 main() {
        const uint16 default_http_port = 8080;
        uint16[] port_table = new uint16[3];
        port_table[0] = default_http_port;
        port_table[1] = Main::pack_port_and_flags(0x1F, 65_535);
        port_table[2] = default(uint16);

        int32 check_sum = port_table[0] + port_table[1] + port_table[2] + sizeof(uint16);
        return check_sum - 16273;
    }
}
```

```solix
// Anti-Pattern: weak scalar, overflow literal, signed-to-uint16 coercion, and const mutation
package app.prim_uint16_invalid;

public class BadPortConfig {
    // private weak uint16 weak_port = 80;       // E0229: weak requires a reference type

    public static int32 main() {
        // uint16 overflow_port = 65_536;        // E0203: exceeds uint16 max (65535)
        // int16 signed_offset = -10;
        // uint16 bad_port = signed_offset;      // E0203: signed int16 cannot widen to uint16
        // const uint16 fixed_port = 443;
        // fixed_port = 8443;                    // E0210: CannotAssignToConst
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Numeric widening matrix and binary promotion priority.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(expr, uint16)` 16-bit masking rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Register execution and packed 2-byte storage details.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`) and `R0026` (`InvalidOperand`).
