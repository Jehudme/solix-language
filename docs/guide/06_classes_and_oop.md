# 06. Classes & Object-Oriented Programming

> [!TIP]
> Solix models data with single-inheritance classes, multi-interface contracts, enums, and explicit separation between static lookup (`::`) and instance access (`.`). See [Declarations Spec](../spec/language/statements/declarations/README.md).

Object-oriented programming in Solix combines familiar class, interface, and enum declarations with explicit syntax that makes ownership, dispatch, and scope resolution unambiguous when reading code.

## Showcase

The example below defines an `enum` (`Role`), an `interface` (`IGreeter`), and a `class` (`User`) that implements `IGreeter`, constructs instances with `new`, and provides a deterministic destructor:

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

## How Solix Separates Scope, Overrides, and Cleanup

Notice how `Role::Admin` and `Console::println(...)` use `::`, while `this.display_name` and `account.greet()` use `.`. Solix reserves `::` strictly for static members, enum variants, and namespace/type scope resolution, keeping `.` exclusively for instance fields and methods so you can always tell whether an access requires an object instance.

When implementing an interface method or overriding a base-class method, Solix requires the `override` modifier (`public override void greet()`), ensuring signature mismatches are caught at compile time rather than silently creating a new unrelated method. Finally, `~User()` defines a deterministic RAII destructor hook—it takes zero visibility or static modifiers and runs automatically as soon as the instance's reference count drops to zero, as explored further in [Memory & ARC](07_memory_and_arc.md).

> [!NOTE]
> Dive deeper into inheritance rules, interface dispatch, enum backing types, and visibility modifiers in the [Class Spec](../spec/language/statements/declarations/class.md), [Interface Spec](../spec/language/statements/declarations/interface.md), [Enum Spec](../spec/language/statements/declarations/enum.md), and [Modifiers Index](../spec/language/modifiers/README.md).

---

## Next & Further Reading
- Next Tutorial: [Memory & ARC](07_memory_and_arc.md)
- Deep Reference: [Class Spec](../spec/language/statements/declarations/class.md) · [Interface Spec](../spec/language/statements/declarations/interface.md) · [Enum Spec](../spec/language/statements/declarations/enum.md) · [Modifiers Index](../spec/language/modifiers/README.md)
