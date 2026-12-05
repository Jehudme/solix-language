# 04. Variables & Types

> [!TIP]
> This showcase highlights everyday local variables, constants, primitives, tuples, and arrays. For exact type rules and storage widths, see [Static Type System](../spec/language/types.md).

Solix is statically typed: every variable and constant has a concrete type checked at compile time. Declaring types explicitly makes data widths and mutability clear at a glance, while `const` bindings prevent accidental reassignment after initialization.

## Showcase

The example below declares a compile-time `const`, several fixed-width primitives (`int64`, `float64`, `bool`, `char`, `string`), a homogeneous array (`int32[]`), and a fixed-length tuple (`(int32, bool)`):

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
        (int32, bool) pair = (42, true);

        int32 first_score = scores[0];
        int32 answer_value = pair[0];
        bool answer_ready = pair[1];
        if (is_active && answer_ready) {
            Console::println(
                greeting + " (" + initial + ") max=" + max_users
                + " score0=" + first_score + " answer=" + answer_value
                + " ratio=" + ratio + " ts=" + timestamp_ms
            );
        }
        return 0;
    }
}
```

Numeric literals support `_` visual separators for readability and type suffixes such as `L` for `int64`. Strings support `+` concatenation with other strings and primitive values. For the full catalog of signed/unsigned integer widths, floating-point rules, and declaration syntax, consult the [Primitives Index](../spec/language/primitives/README.md) and [Variable Declaration](../spec/language/statements/declarations/variable.md).

## Explicit Conversion (`cast`)

Solix does not perform silent narrowing conversions between numeric types, because dropping fractional precision or truncating bit widths can introduce subtle bugs. Instead, use `cast(value, TargetType)` whenever you intentionally convert from one primitive type to another:

```solix
float64 measured = 12.75;
int32 truncated = cast(measured, int32);
```

> [!NOTE]
> Complete rules for widening, narrowing, and type-checking live in the [Static Type System](../spec/language/types.md) specification, while runtime primitive methods are documented in [Solixlib Core Primitives](../spec/solixlib/core/primitives.md).

---

## Next & Further Reading
- Next Tutorial: [Control Flow](05_control_flow.md)
- Deep Reference: [Static Type System](../spec/language/types.md) · [Primitives Index](../spec/language/primitives/README.md) · [Variable Declaration](../spec/language/statements/declarations/variable.md) · [Solixlib Core Primitives](../spec/solixlib/core/primitives.md)
