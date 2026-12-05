# Primitive Type: `int32`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-runtime/src/value/model.rs`](../../../../crates/solix-runtime/src/value/model.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `int32` primitive is Solix's canonical 32-bit signed two's complement integer scalar, occupying `4` bytes across `-2_147_483_648 ..= 2_147_483_647` with contextual C-family alias `int`. It is the workhorse integer of Solix: untyped decimal literals within 32-bit signed range infer `int32`, narrow integer arithmetic (`int8`, `int16`, `uint8`, `uint16`) promotes to `int32`, `sizeof(Type)` evaluates to `int32`, and `int32` is the sole non-`void` return type permitted for an application `main()` entry point. Shared integer literal EBNF, lexical diagnostics (`E0014`–`E0017`, `E0150`), and universal scalar modifier/ARC rules reside in the [Primitives Index](README.md#shared-integer-literal-grammar--universal-scalar-rules).

> [!IMPORTANT]
> Application entry points permit **only** `int32` or `void` as the return type of `main()` (`E0243` `MainMethodSignatureInvalid` for any other type, including `int8`, `int16`, `int64`, or `uint32`).

## Type Syntax & Bounds

```ebnf
int32_type ::= ( "int32" | "int" ) [ "(*)" "(" [ type_list ] ")" ] { "[]" } ;
```

`int32` is a reserved keyword; `int` is a contextual alias accepted in type positions. `sizeof(int32)` evaluates to `4` and `default(int32)` evaluates to `0`.

## Coercion, Widening & Arithmetic Semantics

- **Default Literal Typing & Coercion:** Decimal literals in `-2_147_483_648 ..= 2_147_483_647` (including `-2147483648` directly without an `int64` intermediate) infer `int32`; larger decimals infer `int64`. Hexadecimal and binary literals up to `2_147_483_647` coerce contextually to `int32`.
- **Widening & Narrowing:** `int8`, `int16`, `uint8`, and `uint16` widen implicitly into `int32`, and `int32` widens implicitly into `int64` and `float64`. Crucially, `int32` does **not** widen implicitly to [`float32`](float32.md) (which holds only `24` significand bits and rounds integers above `16_777_216`), and [`uint32`](uint32.md) does not widen to `int32`.
- **Wrapping & Shifts:** Arithmetic wraps in 32-bit two's complement (`-2147483648 / -1` wraps without host panics), division/modulo by `0` traps with `R0003`, negative shift counts trap with `R0026`, and non-negative shifts mask by `& 31` with arithmetic (sign-extending) `>>`.

> [!WARNING]
> Hexadecimal and binary literals in `0x8000_0000 ..= 0xFFFF_FFFF` infer `uint32` and exceed `2_147_483_647`, so `int32 high_bit = 0x8000_0000;` fails with `E0203`. Write `-2147483648` or `cast(0x8000_0000, int32)` instead.

> [!NOTE]
> **Compiler & Runtime Lowering:** Entry-point validation (`E0243`), literal inference, and promotion are implemented in [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md). Dedicated 32-bit fast-path VM/JIT opcodes, 4-byte field/array packing, and runtime traps are detailed in the [Runtime Value Model](../../runtime/execution/value_model.md), [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md), and [Runtime Traps](../../runtime/errors/runtime_traps.md).

## Verified Examples and Anti-Patterns

```solix
package app.primitives_int32_demo;

import solix.io.Console;

public class Counter {
    public const int32 min_bound = -2147483648;
    public int32 total_value;

    public Counter(int32 initial_value) {
        this.total_value = initial_value;
    }

    public int32 advance(int32 step_amount) {
        this.total_value += step_amount;
        return this.total_value;
    }
}

public class Main {
    public static int32 main() {
        Counter metric = new Counter(default(int32));
        int32[] buckets = [10, 20, 30];
        int32 shifted_val = (buckets[1] << 2) >> 1;
        int32 updated = metric.advance(shifted_val + sizeof(int32));
        Console::println("updated=" + updated + ", min=" + Counter::min_bound);
        return 0;
    }
}
```

```solix
// Anti-Pattern: implicit int64 narrowing, high-bit hex literal, instanceof on scalar, and / 0 trap
package app.primitives_int32_antipatterns;

public class Main {
    public static int32 main() {
        // int64 wide_total = 5_000_000_000;
        // int32 narrowed_total = wide_total;          // E0203: explicit cast required
        // int32 high_bit = 0x8000_0000;               // E0203: exceeds int32 max
        // bool bad_check = 42 instanceof int32;       // E0270: instanceof forbids primitives
        // int32 zero_divisor = 0;
        // int32 trapped = 100 / zero_divisor;         // R0003: DivideByZero at runtime
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Shared integer literal grammar, lexical error codes, and universal scalar modifier/ARC rules.
- [Static Type System](../types.md) — Numeric widening matrix and binary promotion priority.
- [Literal Expressions](../expressions/literal.md) — Default `int32` typing for decimal literals.
- [Cast Expression](../expressions/cast.md) — Explicit `cast(expr, int32)` narrowing and float conversions.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Unboxed 32-bit register storage details.
- [Runtime Traps](../../runtime/errors/runtime_traps.md) — `R0003` (`DivideByZero`), `R0006` (`InvalidCast`), and `R0026` (`InvalidOperand`).
