# Primitive Type: `int64`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `int64` primitive is Solix's widest signed two's complement integer scalar, occupying `8` bytes across `-9_223_372_036_854_775_808 ..= 9_223_372_036_854_775_807` with contextual C-family alias `long`. Built for nanosecond timestamps, file offsets, monotonic counters, and 64-bit bitmasks, `int64` is a terminal signed widening target with zero heap allocation or ARC overhead. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules reside in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

> [!IMPORTANT]
> `int64` **never** widens implicitly to [`float64`](float64.md) (nor `float32`) because 64-bit signed integers exceed IEEE-754 `float64`'s `53`-bit significand precision and would silently round values above `2^53`. Use explicit [`cast(expr, float64)`](../expressions/cast.md).

## Type Syntax & Bounds

```ebnf
int64_type ::= ( "int64" | "long" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`int64` is a reserved keyword; `long` is a contextual alias accepted in type positions. `sizeof(int64)` evaluates to `8` (`int32`) and `default(int64)` evaluates to `0` (`int64`).

## Coercion, Widening & Arithmetic Semantics

- **Literal Inference & Coercion:** Decimal literals outside 32-bit signed range infer `int64` automatically (and `-9223372036854775808` binds cleanly as `int64`). In an `int64` context, any signed decimal literal and any `0x`/`0b` literal up to `9_223_372_036_854_775_807` coerces implicitly; unsigned hex/binary constants `>= 0x8000_0000_0000_0000` fail with `E0203` unless explicitly cast.
- **Widening & Narrowing:** `int8`, `int16`, `int32`, `uint8`, `uint16`, and `uint32` all widen implicitly into `int64`; `int64` widens implicitly to **no** other type. Unary `-` applied to a [`uint64`](uint64.md) expression yields `int64`.
- **64-Bit Shifts & Wrapping:** Arithmetic wraps in 64-bit two's complement (`i64::MIN / -1` wraps safely), division/modulo by `0` traps with `R0003`, negative shift counts trap with `R0026`, and non-negative shifts mask by `& 63` with arithmetic (sign-extending) `>>`.

> [!WARNING]
> Because bitwise and shift expressions inherit the type of their **left** operand, `1 << 40` evaluates in 32-bit `int32` (wrapping shift count modulo 32) rather than 64-bit `int64`! Write `cast(1, int64) << 40` or shift a typed `int64` variable (`int64 one = 1; one << 40`).

> [!NOTE]
> **Compiler & Runtime Lowering:** 64-bit constant-pool emission, literal promotion, and binary promotion are detailed in [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) and [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Dedicated 64-bit VM/JIT instructions, 8-byte heap packing, and runtime traps are specified in the [Runtime Value Model](../../runtime/execution/value_model.md) and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

```solix
package app.primitives_int64_demo;

import solix.io.Console;

public class TimestampWindow {
    public const int64 min_timestamp = -9223372036854775808;
    public int64 start_ns;
    public int64 duration_ns;

    public TimestampWindow(int64 initial_ns, uint32 delta_ns) {
        this.start_ns = initial_ns;
        this.duration_ns = delta_ns;
    }

    public int64 shifted_flag(int64 shift_amount) {
        int64 base_bit = 1;
        return base_bit << shift_amount;
    }
}

public class Main {
    public static int32 main() {
        TimestampWindow window = new TimestampWindow(1_700_000_000_000L, 500_000);
        int64 bit_mask = window.shifted_flag(40);
        float64 seconds = cast(window.start_ns + window.duration_ns + default(int64), float64) / 1_000_000_000.0;
        Console::println("width=" + sizeof(int64) + ", mask=" + bit_mask + ", sec=" + seconds);
        return 0;
    }
}
```

```solix
// Anti-Pattern: implicit float64 widening, high-bit hex literal, invalid main() return, negative shift
package app.primitives_int64_antipatterns;

public class Main {
    // public static int64 main() { return 0; }             // E0243: main() must return void or int32

    public static int32 main() {
        // int64 exact_counter = 9_007_199_254_740_993;
        // float64 lossy_float = exact_counter;             // E0203: explicit cast required
        // int64 high_bit = 0x8000_0000_0000_0000;          // E0203: exceeds int64 max
        // int64 bad_shift = cast(1, int64) << -1;          // R0026: InvalidOperand at runtime
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Widening rules into `int64` and IEEE-754 significand rationale.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(int64_expr, float64)` and narrowing conversions.
- [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) — Storage of 64-bit integer constants.
- [Runtime Value Model](../../runtime/execution/value_model.md) — 64-bit register value storage.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).
