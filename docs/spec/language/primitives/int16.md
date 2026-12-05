# Primitive Type: `int16`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `int16` primitive is Solix's 16-bit signed two's complement integer scalar, occupying `2` bytes across the closed range `-32_768 ..= 32_767` with contextual C-family alias `short`. Designed for compact audio PCM samples, signed coordinate deltas, and dense `int16[]` buffers, `int16` is non-nullable, copies by value, and incurs zero ARC overhead. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules reside in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

## Type Syntax & Bounds

```ebnf
int16_type ::= ( "int16" | "short" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`int16` is a reserved keyword; `short` is a contextual alias accepted in type positions. `sizeof(int16)` evaluates to `2` (`int32`) and `default(int16)` evaluates to `0`.

## Coercion, Widening & Arithmetic Semantics

- **Contextual Literal Coercion:** In an `int16` target context, decimal and `0x`/`0b` literals in `0 ..= 32_767` and unary-negated literals down to `-32_768` coerce implicitly. Out-of-range constants (`32_768`, `0x8000`) fail with `E0203`, `E0239`, `E0240`, or `E0213`.
- **Widening & Narrowing:** Both [`int8`](int8.md) and [`uint8`](uint8.md) widen implicitly into `int16`, and `int16` widens implicitly into `int32`, `int64`, `float32`, and `float64`. Explicit [`cast(expr, int16)`](../expressions/cast.md) truncates and sign-extends modulo `2^16`.
- **Binary Promotion:** Arithmetic operators (`+`, `-`, `*`, `/`, `%`) promote `int16` operands to `int32` (or wider if paired with a wider sibling), requiring `cast(..., int16)` when assigning the sum back to `int16`. Bitwise operators (`&`, `|`, `^`, `<<`, `>>`) preserve `int16`.

> [!IMPORTANT]
> Unsigned 16-bit values ([`uint16`](uint16.md), `0 ..= 65_535`) never widen implicitly to `int16` because values above `32_767` cannot fit without sign reinterpretation (`E0203`); use `cast(unsigned_val, int16)` or widen both operands to `int32`.

> [!NOTE]
> **Compiler & Runtime Lowering:** Contextual range checks and promotion are implemented in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Packed 2-byte heap fields/arrays, sign-extended 32-bit register execution, and trap semantics are specified in [Object Layout](../../runtime/memory/object_layout.md), [Runtime Value Model](../../runtime/execution/value_model.md), and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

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
        this.samples[index] = cast(base_sample + widened_offset, int16);
    }
}

public class Main {
    public static int32 main() {
        SampleBuffer audio = new SampleBuffer(4);
        audio.write_biased(0, default(int16), 200);
        int16 masked = audio.samples[0] & 0x00FF;
        Console::println("size=" + sizeof(int16) + ", masked=" + masked);
        return cast(SampleBuffer::min_sample, int32) + 32768;
    }
}
```

```solix
// Anti-Pattern: out-of-range literal, implicit uint16 conversion, and invalid main() return
package app.primitives_int16_antipatterns;

public class Main {
    // public static int16 main() { return 0; }  // E0243: main() must return void or int32

    public static int32 main() {
        // int16 too_large = 32768;              // E0203: exceeds int16 max (32767)
        // uint16 raw_port = 8080;
        // int16 signed_port = raw_port;         // E0203: uint16 does not widen to int16
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Numeric widening matrix and binary promotion priority.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(expr, int16)` truncation rules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Register execution and packed 2-byte storage details.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).
