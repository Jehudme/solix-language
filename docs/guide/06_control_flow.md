# 06. Control Flow

> [!TIP]
> Branching and loops follow C-style syntax with strict `bool` conditions and zero implicit `switch` fallthrough. See the [Control Flow Spec](../spec/language/statements/control_flow/README.md) for formal grammar.

Solix enforces strict boolean conditions in `if`, `while`, `do..while`, and ternary expressions (`cond ? when_true : when_false`): integers and references never coerce implicitly to `bool`.

## 1. Conditional Branches, Ternary & `switch`

Each non-empty `case` and `default` body in `switch` has its own lexical block scope (releasing local references on exit) and exits automatically without implicit fallthrough. Stacked empty `case` labels share the next non-empty body. You can switch on numbers, `char`, `string`, `enum` variants (enforced exhaustive when no `default:` is present), `null`, tuples (`case (left, right):`), runtime types (`case instanceof SubType:`), or class instances implementing `operator ==` / `operator !=`:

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

        string label = status_code == 2 ? "active" : "idle";
        Console::println("label=" + label);

        switch (label) {
            case "ready":
            case "active":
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
label=active
active branch
```

## 2. Loops (`for`, `while`, `do..while`)

Solix provides `for`, `while`, and `do..while` loops with `break;` and `continue;`:

```solix
package guide.loops;

import solix.io.Console;

public class Main {
    public static int32 main() {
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

        Console::println("total=" + total + " countdown=" + countdown + " attempts=" + attempts);
        return 0;
    }
}
```

**Expected Output:**
```text
total=8 countdown=0 attempts=3
```

## 3. Runtime Type Checks & Conditional Blocks

- Use `value instanceof TargetType` to test a class/interface instance's runtime type before casting.
- Use `exit(code);` to terminate execution with an explicit exit code when needed.
- Wrap debug-only or feature-flagged statements inside `@Conditional("DEBUG") { ... }` so they vanish entirely when the flag is off (see [12. Attributes](12_attributes.md)).

---

## Next & Further Reading
- Next Tutorial: [07. Functions, Function Pointers & Lambdas](07_functions_and_lambdas.md)
- Deep Reference: [Control Flow Spec](../spec/language/statements/control_flow/README.md) · [Expressions Spec](../spec/language/expressions/README.md)
