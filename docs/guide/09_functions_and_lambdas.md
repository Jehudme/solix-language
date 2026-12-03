# 09. Functions, Function Pointers & Lambdas

> [!TIP]
> Solix supports static/instance methods, C-style typed function pointers (`RetType(*)(ParamTypes)`), and capture closures (`[captures](params) => expr`). See [Lambdas Spec](../spec/language/expressions/lambda.md) and [Function Pointer Spec](../spec/language/expressions/function_pointer.md).

## Showcase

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

---

## Next & Further Reading
- Next Tutorial: [Generics](10_generics.md)
- Deep Reference: [Method Spec](../spec/language/statements/declarations/method.md) · [Function Pointer Spec](../spec/language/expressions/function_pointer.md) · [Lambda Spec](../spec/language/expressions/lambda.md)
