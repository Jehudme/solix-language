# 05. Control Flow

> [!TIP]
> Branching and loops follow C-style syntax with strict `bool` conditions. Inspect every control-flow rule in [Control Flow Spec](../spec/language/statements/control_flow/README.md).

## Conditional Branches & `switch`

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

---

## Next & Further Reading
- Next Tutorial: [Classes & OOP](06_classes_and_oop.md)
- Deep Reference: [Control Flow Spec](../spec/language/statements/control_flow/README.md) · [Expressions Spec](../spec/language/expressions/README.md)
