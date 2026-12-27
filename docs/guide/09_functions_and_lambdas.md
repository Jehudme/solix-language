# 09. Functions, Function Pointers & Lambdas

> [!TIP]
> Solix separates static method lookup (`ClassName::method`) from instance dispatch (`object.method`), and lets you pass both named functions and capture-enabled closures through typed function pointers (`RetType(*)(ParamTypes)`). For full typing and closure-lowering rules, see the [Method Specification](../spec/language/statements/declarations/method.md) and [Lambda Specification](../spec/language/expressions/lambda.md).

## 1. Instance Methods, Static Methods & Typed Function Pointers

In Solix, every function lives inside a `class` declaration as either an instance method (invoked with `.`, such as `scaler.scale_value(4)`) or a `static` method (referenced with `::`, such as `Main::triple_value`). Static methods can also be assigned directly to a typed function-pointer variable using C-style syntax: `int32(*fn_ref)(int32)`.

Using explicit function-pointer types keeps higher-order helpers statically type-checked at compile time while compiling down to direct VM call targets. You can review the exact signature grammar and ABI representation in the [Function Pointer Specification](../spec/language/expressions/function_pointer.md).

## 2. Capture Closures (`[captures](params) => expr` & `{ ... }` Blocks)

When behavior depends on local state from an enclosing scope, Solix provides lambda expressions written as `[captures](params) => expr` for concise expressions or `[captures](params) => { ... }` for multi-statement block bodies. Listing `bonus` inside `[bonus]` makes the captured outer variable explicit at the call site and ensures ARC safely retains any captured heap references.

Because any lambda with matching parameter and return types is assignable to a function-pointer type, `Main::apply_fn` accepts `Main::triple_value`, an expression lambda, and a multi-statement `{ ... }` block lambda uniformly:

```solix
package guide.functions;

import solix.io.Console;

public class Scaler {
    public int32 factor;

    public Scaler(int32 initial_factor) {
        this.factor = initial_factor;
    }

    public int32 scale_value(int32 input_val) {
        return input_val * this.factor;
    }
}

public class Main {
    public static int32 triple_value(int32 input_val) {
        return input_val * 3;
    }

    public static int32 apply_fn(int32(*)(int32) transform, int32 value) {
        return transform(value);
    }

    public static int32 main() {
        Scaler doubler = new Scaler(2);
        int32(*)(int32) fn_ref = Main::triple_value;
        int32 bonus = 5;
        int32(*)(int32) with_bonus = [bonus](int32 item) => item + bonus;
        int32(*)(int32) clamped_bonus = [bonus](int32 item) => {
            int32 adjusted = item + bonus;
            if (adjusted > 10) {
                return 10;
            }
            return adjusted;
        };

        Console::println("Instance scaled: " + doubler.scale_value(4));
        Console::println("Triple: " + Main::apply_fn(fn_ref, 4));
        Console::println("With bonus: " + Main::apply_fn(with_bonus, 4));
        Console::println("Clamped bonus: " + Main::apply_fn(clamped_bonus, 8));
        return 0;
    }
}
```

**Expected Output:**
```text
Instance scaled: 8
Triple: 12
With bonus: 9
Clamped bonus: 10
```

> [!NOTE]
> Solix requires explicit capture lists (`[bonus]`) rather than implicit environment capture so readers and the compiler agree on every variable crossing the closure boundary. See the [Lambda Specification](../spec/language/expressions/lambda.md) for capture-mode and block-body rules.

## Next & Further Reading
- Next Tutorial: [Generics](10_generics.md)
- Deep Reference: [Method Spec](../spec/language/statements/declarations/method.md) · [Function Pointer Spec](../spec/language/expressions/function_pointer.md) · [Lambda Spec](../spec/language/expressions/lambda.md)
