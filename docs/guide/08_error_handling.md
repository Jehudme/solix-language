# 08. Error Handling

> [!TIP]
> Throw typed exception classes inheriting from `solix.core.Exception`, catch them in `try`/`catch`/`finally` blocks, or assert invariants cleanly. See [Runtime Unwinding](../spec/runtime/memory/unwinding.md).

## Showcase

```solix
package guide.errors;

import solix.core.Exception;
import solix.core.IllegalArgumentException;
import solix.io.Console;

public class Main {
    public static int32 divide_checked(int32 numerator, int32 denominator) {
        if (denominator == 0) {
            throw new IllegalArgumentException("denominator must be non-zero");
        }
        return numerator / denominator;
    }

    public static int32 main() {
        try {
            int32 quotient = Main::divide_checked(10, 0);
            Console::println("Quotient: " + quotient);
        } catch (IllegalArgumentException arg_err) {
            Console::println("Caught error: " + arg_err.message);
        } finally {
            Console::println("Cleanup always runs.");
        }
        assert(true, "invariant holds");
        return 0;
    }
}
```

---

## Next & Further Reading
- Next Tutorial: [Functions & Lambdas](09_functions_and_lambdas.md)
- Deep Reference: [`try` Statement](../spec/language/statements/control_flow/try.md) · [Runtime Unwinding](../spec/runtime/memory/unwinding.md) · [Solixlib Exceptions](../spec/solixlib/core/exceptions.md)
