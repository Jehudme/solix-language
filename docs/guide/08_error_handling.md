# 08. Error Handling

> [!TIP]
> Solix reports recoverable runtime failures with typed exception classes inheriting from `solix.core.Exception`, handled via `try`, `catch`, and `finally` blocks alongside `assert(...)` invariant checks. For the full exception hierarchy and VM unwinding mechanics, see [Runtime Unwinding](../spec/runtime/memory/unwinding.md).

## 1. Throwing & Catching Typed Exceptions

When a method encounters invalid input or an unrecoverable state, `throw` raises an instance of `solix.core.Exception` or one of its standard subclasses such as `IllegalArgumentException`. Control transfers immediately to the nearest enclosing `catch` handler whose declared exception type matches the thrown object.

A `finally` block executes unconditionally whether the `try` body completes normally, returns early, or unwinds through a `catch` clause. If a `finally` block itself executes `return`, `break`, or `continue`, that control flow overrides the pending exit and transfers directly to the enclosing function or loop/switch target. While unwinding frames, the Solix VM still runs ARC reference decrements and `~ClassName()` destructors on every local object leaving scope so resources are never leaked on error paths. You can inspect the formal grammar and unwinding contract in the [`try` Statement Specification](../spec/language/statements/control_flow/try.md) and [Runtime Unwinding](../spec/runtime/memory/unwinding.md).

## 2. Showcase: Checked Division & `assert`

The program below validates a divisor before dividing, catches the resulting `IllegalArgumentException`, guarantees cleanup inside `finally`, and verifies a runtime invariant with `assert`:

```solix
package guide.errors;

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

> [!NOTE]
> Standard library exception types such as `IllegalArgumentException`, `NullPointerException`, and `IndexOutOfBoundsException` are cataloged in [Solixlib Exceptions](../spec/solixlib/core/exceptions.md).

## Next & Further Reading
- Next Tutorial: [Functions & Lambdas](09_functions_and_lambdas.md)
- Deep Reference: [`try` Statement](../spec/language/statements/control_flow/try.md) · [Runtime Unwinding](../spec/runtime/memory/unwinding.md) · [Solixlib Exceptions](../spec/solixlib/core/exceptions.md)
