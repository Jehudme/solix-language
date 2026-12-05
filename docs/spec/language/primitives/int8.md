# Primitive Type: `int8`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `int8` primitive is Solix's smallest signed two's complement integer scalar, occupying `1` byte (`8` bits) across the closed range `-128 ..= 127` with contextual C-family alias `byte`. Designed for compact binary protocols, signed byte deltas, packed `int8[]` buffers, and C-ABI interop, `int8` is non-nullable, copies by value, and incurs zero ARC overhead. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules are defined once in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

## Type Syntax & Bounds

```ebnf
int8_type ::= ( "int8" | "byte" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`int8` is a reserved keyword; `byte` is a contextual alias accepted in type positions. `sizeof(int8)` evaluates to `1` (`int32`) and `default(int8)` evaluates to `0`.

## Coercion, Widening & Arithmetic Semantics

- **Contextual Literal Coercion:** Bare integer literals never default to `int8`; in an `int8` target context, decimal and `0x`/`0b` literals in `0 ..= 127` and unary-negated literals down to `-128` coerce implicitly. Out-of-range literals (`128`, `-129`, `0x80`, `0xFF`) fail with `E0203`, `E0239`, `E0240`, or `E0213`.
- **Widening & Narrowing:** `int8` widens implicitly to `int16`, `int32`, `int64`, `float32`, and `float64`. No other primitive (including `uint8`) widens implicitly into `int8`. Explicit [`cast(expr, int8)`](../expressions/cast.md) truncates and sign-extends modulo `2^8`.
- **Binary Promotion:** Arithmetic operators (`+`, `-`, `*`, `/`, `%`) promote `int8` operands to `int32` (or wider if paired with a wider sibling), so storing `left_byte + right_byte` back into `int8` requires `cast(..., int8)`. Bitwise operators (`&`, `|`, `^`, `<<`, `>>`) preserve `int8` on the left operand.

> [!WARNING]
> Hexadecimal and binary literals such as `0xFF` (`255`) parse as unsigned values exceeding `127`. Initializing `int8 signed_byte = 0xFF;` fails with `E0203`; write `-1` or `cast(0xFF, int8)` instead.

> [!NOTE]
> **Compiler & Runtime Lowering:** Contextual narrowing and widening rules are implemented in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Packed 1-byte heap fields/arrays, sign-extended 32-bit register execution, and truncation/trap behavior are detailed in [Object Layout](../../runtime/memory/object_layout.md), [Runtime Value Model](../../runtime/execution/value_model.md), and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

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
        Console::println("width=" + sizeof(int8) + ", masked=" + masked_value);
        return cast(ByteDelta::bias, int32) + 128;
    }
}
```

```solix
// Anti-Pattern: out-of-range hex literal, uncast promoted sum, weak scalar, and main() return
package app.primitives_int8_antipatterns;

public class BrokenByteHolder {
    // public weak int8 bad_weak_byte;       // E0229: scalar primitives cannot be weak
    // public int8 overflow_field = 0xFF;    // E0240: 255 exceeds int8 max (127)
}

public class Main {
    // public static int8 main() { return 0; }  // E0243: main() must return void or int32

    public static int32 main() {
        // int8 left_byte = 10;
        // int8 right_byte = 20;
        // int8 uncast_sum = left_byte + right_byte; // E0203: int8 + int8 promotes to int32
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Numeric widening matrix, binary promotion priority, and assignability contracts.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(expr, int8)` two's complement truncation rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Register execution and packed scalar storage details.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).
