# 05. Control Flow

> [!TIP]
> Branching and loops follow C-style syntax with strict `bool` conditions. Inspect every control-flow rule in [Control Flow Spec](../spec/language/statements/control_flow/README.md).

Solix control-flow statements use familiar C-style structure while enforcing strict compile-time safety: every condition in `if`, `while`, and `do..while` must evaluate to a `bool` (integers and references never coerce implicitly to truth values), and every non-empty `switch` `case` automatically exits the `switch` without implicit fallthrough.

## Conditional Branches & `switch`

Use `if` / `else if` / `else` for ordered boolean checks and `switch` for multi-way dispatch on scalars, strings, enums, tuples, or runtime types. Each non-empty `case` and `default` body has its own lexical block scope (releasing any local references declared inside that branch on exit) and terminates automatically at the end of its body (you may still include `break;` for early exit or readability), while empty stacked `case` labels share the next non-empty body:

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

**Expected Output:**
```text
running
active branch
```

## Loops (`for`, `while`, `do..while`)

Solix provides `for` loops for indexed iteration, `while` loops for pre-tested repetition, and `do..while` loops whenever the body must execute at least once before checking the exit condition. Both `break;` and `continue;` work inside all three loop forms:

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

int32 attempts = 0;
do {
    attempts++;
} while (attempts < 3);
```

---

## Next & Further Reading
- Next Tutorial: [Classes & OOP](06_classes_and_oop.md)
- Deep Reference: [Control Flow Spec](../spec/language/statements/control_flow/README.md) · [Expressions Spec](../spec/language/expressions/README.md)
