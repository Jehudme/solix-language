# 10. Error Handling

> [!TIP]
> Solix reports recoverable runtime failures with typed exception classes inheriting from `solix.core.Exception`, handled via `try`, `catch`, and `finally` alongside `assert(...)`. See [Runtime Unwinding](../spec/runtime/memory/unwinding.md).

## 1. Throwing, Catching & Cleaning Up

Use `throw` to raise an instance of `solix.core.Exception` or a subclass. Built-in prelude exceptions include `RuntimeException`, `ArithmeticException`, `NullPointerException`, `IndexOutOfBoundsException`, `InvalidCastException`, `ArrayStoreException`, `OutOfMemoryException`, `StackOverflowError`, `AssertionError`, `ThreadInterruptedException`, `ThreadAbortError`, `ThreadStateException`, `LockPoisonedException`, and `LockStateException`; `solix-standart` adds types such as `IllegalArgumentException`. Order `catch` blocks from most-specific to most-general (a shadowed `catch` triggers warning `W0209`).

A `finally` block always executes whether the `try` body succeeds, returns early, or unwinds through a `catch` clause. While unwinding frames, the VM automatically runs ARC reference decrements and `~ClassName()` destructors on every local object leaving scope.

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
            Console::println("Caught error: " + arg_err.get_message());
        } catch (Exception general_err) {
            Console::println("Fallback: " + general_err.get_message());
        } finally {
            Console::println("Cleanup always runs.");
        }
        assert(true, "invariant holds");
        return 0;
    }
}
```

**Expected Output:**
```text
Caught error: denominator must be non-zero
Cleanup always runs.
```

## 2. Uncatchable Errors & Non-Throwing Alternatives

- **Re-throwing:** Inside a `catch` block, `throw err;` propagates the caught exception upward.
- **Uncatchable cancellation:** `ThreadAbortError` (Stage 2 forced thread abort) cannot be caught; attempting `catch (ThreadAbortError ...)` fails compilation with `E0329`.
- **Expected failures:** For routine missing values or validation failures without unwinding overhead, prefer `Optional<ValueType>` or `Result<OkType, ErrType>` from `solix.core` (see [13. Standard Library Essentials](13_stdlib_essentials.md)).

---

## Next & Further Reading
- Next Tutorial: [11. Memory Management & ARC](11_memory_and_arc.md)
- Deep Reference: [`try` Statement](../spec/language/statements/control_flow/try.md) · [Runtime Unwinding](../spec/runtime/memory/unwinding.md)
