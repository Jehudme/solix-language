# 05. Variables & Types

> [!TIP]
> This guide covers variables, constants, primitive types, strings, arrays, tuples, type aliases, and numeric conversions. For formal storage widths and typing rules, see [Static Type System](../spec/language/types.md).

Solix is statically typed: every variable, field, parameter, and constant has a concrete type checked at compile time. Mark immutable bindings with `const` to prevent reassignment after initialization.

## 1. Primitive Types

| Category | Types |
| :--- | :--- |
| Signed integers | `int8`, `int16`, `int32`, `int64` |
| Unsigned integers | `uint8`, `uint16`, `uint32`, `uint64` |
| Floating-point | `float32`, `float64` |
| Character & text | `char`, `string` |
| Boolean & unit | `bool`, `void` |

Numeric literals support `_` visual separators (`1_700_000_000L`), prefixes (`0xFF`, `0b1010`, `0o755`), and suffixes (`L` for `int64`, `f` for `float32`).

## 2. Variables, Arrays, Tuples & `default`/`sizeof`

```solix
package guide.variables;

import solix.io.Console;

public class Main {
    public static int32 main() {
        const int32 max_users = 100;
        int64 timestamp_ms = 1_700_000_000L;
        float64 ratio = 0.75;
        bool is_active = true;
        char initial = 'S';
        string greeting = "Solix";

        int32[] scores = [10, 20, 30];
        int32[] buffer = new int32[4];
        (int32, bool) pair = (42, true);

        int32 zero_val = default(int32);
        int32 int_bytes = sizeof(int32);

        if (is_active && pair[1]) {
            Console::println(
                greeting + " (" + initial + ") max=" + max_users
                + " len=" + scores.length + " buf0=" + buffer[0]
                + " pair0=" + pair[0] + " ratio=" + ratio
                + " ts=" + timestamp_ms + " zero=" + zero_val
                + " sizeof_int32=" + int_bytes
            );
        }
        return 0;
    }
}
```

**Expected Output:**
```text
Solix (S) max=100 len=3 buf0=0 pair0=42 ratio=0.75 ts=1700000000 zero=0 sizeof_int32=4
```

- Arrays expose `.length` and raise an index-out-of-bounds trap if accessed past the end.
- Reference types (`string`, arrays, tuples, classes, interfaces) can hold `null`; primitive numeric/bool/char values always hold a concrete value.
- `string` and `char[]` convert automatically when assigned or passed between compatible contexts.

## 3. Type Aliases (`alias`)

Declare transparent compile-time synonyms at the top level of a file (zero runtime overhead, supports generic parameters):

```solix
alias ScoreList = int32[];
alias IdMap<ValueType> = HashMap<string, ValueType>;
```

See the [Type Alias Spec](../spec/language/statements/declarations/alias.md) for scoping and export rules.

## 4. Conversions & Narrowing Warnings (`W0503`)

Widening conversions (for example `int32` to `int64`) are implicit and lossless. Implicit narrowing conversions between numeric types that may lose range, sign, or precision are allowed but emit compiler warning **`W0503`** (`implicit_narrowing_conversion`).

Use an explicit cast — either `cast(value, TargetType)` or `(TargetType)value` — when intentionally converting:

```solix
float64 measured = 12.75;
int32 truncated = cast(measured, int32);
int32 also_truncated = (int32)measured;
```

Combine `--deny-warnings` in CI or `@Suppress(["W0503"])` on intentional sites to keep numeric conversions explicit.

---

## Next & Further Reading
- Next Tutorial: [06. Control Flow](06_control_flow.md)
- Deep Reference: [Static Type System](../spec/language/types.md) · [Primitives Index](../spec/language/primitives/README.md) · [Warning Codes](../spec/compilation/diagnostics/warning_codes.md)
