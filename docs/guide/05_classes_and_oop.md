# 05. Control Flow

> [!TIP]
> Branching and loops follow C-style syntax with strict `bool` conditions. Inspect every control-flow rule in [Control Flow Spec](../spec/language/statements/control_flow/README.md).

Solix keeps control flow predictable by requiring every branch and loop condition to evaluate strictly to `bool`—integers and objects are never implicitly coerced into truthy or falsy values.

## Conditional Branches & `switch`

Use `if`, `else if`, and `else` for boolean conditions, or `switch` when dispatching on discrete constant cases. Each `case` arm ends with an explicit `break` statement so execution never falls through silently into the next branch:

```solix
package guide.control_flow;

import solix.io.Console;

public class Main {
    public static int32 main() {
        int32 status_code = 2;
        if (status_code == 1) {
            Console::println("starting");
        } else if (status_code == 2) {
            Console::println("running");
        } else {
            Console::println("stopped");
        }

        switch (status_code) {
            case 2:
                Console::println("active branch");
                break;
            default:
                Console::println("fallback branch");
                break;
        }
        return 0;
    }
}
```

## Loops (`for`, `while`, `do..while`)

Solix provides `for` loops for counted or indexed iteration, `while` loops when the termination condition is checked before each iteration, and `do..while` loops when the body must execute at least once. Inside any loop, `continue` skips to the next iteration and `break` exits the loop early:

```solix
int32 total = 0;
for (int32 index = 0; index < 5; index++) {
    if (index == 2) {
        continue;
    }
    total += index;
}

int32 countdown = 3;
while (countdown > 0) {
    countdown--;
}
```

> [!NOTE]
> See the [Control Flow Spec](../spec/language/statements/control_flow/README.md) for `do..while` syntax and labeled loop rules, and the [Expressions Spec](../spec/language/expressions/README.md) for comparison and logical operator precedence.

---

## Next & Further Reading
- Next Tutorial: [Classes & OOP](06_classes_and_oop.md)
- Deep Reference: [Control Flow Spec](../spec/language/statements/control_flow/README.md) · [Expressions Spec](../spec/language/expressions/README.md)
