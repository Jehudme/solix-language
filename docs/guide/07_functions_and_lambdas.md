# 07. Functions, Function Pointers & Lambdas

> [!TIP]
> Solix separates static method lookup (`ClassName::method`) from instance dispatch (`object.method`), and supports typed function pointers (`RetType(*)(ParamTypes)`), stateless lambdas, and capturing closures. See the [Method Spec](../spec/language/statements/declarations/method.md) and [Lambda Spec](../spec/language/expressions/lambda.md).

## 1. Methods, Free Functions & Function Pointers

Functions can live inside a `class` (as instance methods invoked with `.` or `static` methods referenced with `::`) **or** as top-level free functions (supporting `public`, `internal`, `native`, `inline`, and `extern`; `static` is not valid on free functions). Methods and functions support overloading, default parameter values (`param = expr`), and variadic parameters (`...`), and can be assigned to typed function pointers using `RetType(*)(ParamTypes) name`:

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
        int32(*)(int32) stateless = (int32 item) => item + 1;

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
        Console::println("Stateless: " + Main::apply_fn(stateless, 4));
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
Stateless: 5
With bonus: 9
Clamped bonus: 10
```

## 2. Stateless Lambdas vs Capturing Closures

- **Stateless lambdas** (`(int32 item) => item + 1` or `[](int32 item) => item + 1`) capture nothing and compile to direct function pointers with zero heap allocation.
- **Untyped parameters & return annotations:** When constrained by a function-pointer type, parameter types may be omitted (`(item) => item + 1`), and an explicit return type may be written as `(int32 item): int32 => item`.
- **Capturing closures** (`[bonus](int32 item) => ...`, `[first, second](...) => { ... }`, or `[this](...) => ...` inside instance methods) list every captured outer variable explicitly inside `[...]`. Captured reference types are safely retained by ARC.
- Lambdas work seamlessly with higher-order APIs such as `Thread`, `ThreadPool`, and collection helpers.
- Control inlining with `@Inline(InlineMode::ON / OFF)` and enforce return-value checks with `@MustUse` (see [12. Attributes](12_attributes.md)).

---

## Next & Further Reading
- Next Tutorial: [08. Classes & Object-Oriented Programming](08_classes_and_oop.md)
- Deep Reference: [Method Spec](../spec/language/statements/declarations/method.md) · [Function Pointer Spec](../spec/language/expressions/function_pointer.md) · [Lambda Spec](../spec/language/expressions/lambda.md)
