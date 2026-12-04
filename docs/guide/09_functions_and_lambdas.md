# 09. Functions, Function Pointers & Lambdas

> [!TIP]
> Solix separates static method lookup (`ClassName::method`) from instance dispatch (`object.method`), and lets you pass both named functions and capture-enabled closures through typed function pointers (`RetType(*)(ParamTypes)`). For full typing and closure-lowering rules, see the [Method Specification](../spec/language/statements/declarations/method.md) and [Lambda Specification](../spec/language/expressions/lambda.md).

## 1. Static Methods & Typed Function Pointers

In Solix, every function lives inside a `class` declaration as either a `static` method or an instance method. Static methods are referenced with `::` (for example `Main::triple_value`), which can also be assigned directly to a typed function-pointer variable using C-style syntax: `int32(*fn_ref)(int32)`.

Using explicit function-pointer types keeps higher-order helpers statically type-checked at compile time while compiling down to direct VM call targets. You can review the exact signature grammar and ABI representation in the [Function Pointer Specification](../spec/language/expressions/function_pointer.md).

## 2. Capture Closures (`[captures](params) => expr`)

When behavior depends on local state from an enclosing scope, Solix provides lambda expressions written as `[captures](params) => expr` (or a `{ ... }` block body for multi-statement lambdas). Listing `bonus` inside `[bonus]` explicitly declares which outer variables the closure captures, making data dependencies visible at the call site and ensuring ARC safely retains any captured heap references.

Because a lambda with matching parameter and return types is assignable to a function-pointer type, `Main::apply_fn` accepts both `Main::triple_value` and `[bonus](int32 item) => item + bonus` uniformly:

```solix
package guide.functions;

import solix.io.Console;

public class Main {
    public static int32 triple_value(int32 input_val) {
        return input_val * 3;
    }

    public static int32 apply_fn(int32(*transform)(int32), int32 value) {
        return transform(value);
    }

    public static int32 main() {
        int32(*fn_ref)(int32) = Main::triple_value;
        int32 bonus = 5;
        int32(*with_bonus)(int32) = [bonus](int32 item) => item + bonus;

        Console::println("Triple: " + Main::apply_fn(fn_ref, 4));
        Console::println("With bonus: " + Main::apply_fn(with_bonus, 4));
        return 0;
    }
}
```

> [!NOTE]
> Solix requires explicit capture lists (`[bonus]`) rather than implicit environment capture so readers and the compiler agree on every variable crossing the closure boundary. See the [Lambda Specification](../spec/language/expressions/lambda.md) for capture-mode and block-body rules.

## Next & Further Reading
- Next Tutorial: [Generics](10_generics.md)
- Deep Reference: [Method Spec](../spec/language/statements/declarations/method.md) · [Function Pointer Spec](../spec/language/expressions/function_pointer.md) · [Lambda Spec](../spec/language/expressions/lambda.md)
