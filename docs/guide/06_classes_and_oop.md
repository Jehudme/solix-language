# 06. Classes & Object-Oriented Programming

> [!TIP]
> Solix models data with single-inheritance classes, multi-interface contracts, enums, and explicit separation between static lookup (`::`) and instance access (`.`). See [Declarations Spec](../spec/language/statements/declarations/README.md).

## Showcase

```solix
package guide.oop;

import solix.io.Console;

public enum Role { Admin, Member }

public interface IGreeter {
    void greet();
}

public class User implements IGreeter {
    public string display_name;
    public Role user_role;

    public User(string name_input, Role role_input) {
        this.display_name = name_input;
        this.user_role = role_input;
    }

    ~User() {
        // Deterministic RAII cleanup hook (takes zero modifiers)
    }

    public override void greet() {
        Console::println("Hello, " + this.display_name);
    }
}

public class Main {
    public static int32 main() {
        User account = new User("Ada", Role::Admin);
        account.greet();
        return 0;
    }
}
```

---

## Next & Further Reading
- Next Tutorial: [Memory & ARC](07_memory_and_arc.md)
- Deep Reference: [Class Spec](../spec/language/statements/declarations/class.md) · [Interface Spec](../spec/language/statements/declarations/interface.md) · [Enum Spec](../spec/language/statements/declarations/enum.md) · [Modifiers Index](../spec/language/modifiers/README.md)
