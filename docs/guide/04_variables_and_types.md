# 04. Variables & Types

> [!TIP]
> This showcase highlights everyday local variables, constants, primitives, tuples, and arrays. For exact type rules and storage widths, see [Static Type System](../spec/language/types.md).

## Showcase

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

        Console::println(greeting + " max=" + max_users);
        return 0;
    }
}
```

## Explicit Conversion (`cast`)

```solix
float64 measured = 12.75;
int32 truncated = cast(measured, int32);
```

---

## Next & Further Reading
- Next Tutorial: [Control Flow](05_control_flow.md)
- Deep Reference: [Static Type System](../spec/language/types.md) · [Primitives Index](../spec/language/primitives/README.md) · [Variable Declaration](../spec/language/statements/declarations/variable.md) · [Solixlib Core Primitives](../spec/solixlib/core/primitives.md)
