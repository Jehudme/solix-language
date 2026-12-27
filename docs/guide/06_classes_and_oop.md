# 06. Classes & Object-Oriented Programming

> [!TIP]
> Solix models data with single-inheritance classes, multi-interface contracts, enums, and explicit separation between static lookup (`::`) and instance access (`.`). See [Declarations Spec](../spec/language/statements/declarations/README.md).

Object-oriented programming in Solix combines familiar class, interface, and enum declarations with explicit syntax that makes ownership, dispatch, and scope resolution unambiguous when reading code.

## Showcase

The example below defines an `enum` (`Role`), an `interface` (`IGreeter`), an `abstract` base class (`Account`) with a `virtual` method and an `abstract` method, and a concrete subclass (`User`) that chains to its base constructor with `super(...)`, overrides both methods, and defines a deterministic destructor:

```solix
package guide.oop;

import solix.io.Console;

public enum Role { Admin, Member }

public interface IGreeter {
    void greet();
}

public abstract class Account implements IGreeter {
    public string display_name;

    public Account(string name_input) {
        this.display_name = name_input;
    }

    public abstract string role_label();

    public virtual void greet() {
        Console::println("Hello, " + this.display_name + " (" + this.role_label() + ")");
    }
}

public class User extends Account {
    public Role user_role;

    public User(string name_input, Role role_input) : super(name_input) {
        this.user_role = role_input;
    }

    ~User() {
        // Deterministic RAII cleanup hook (takes zero modifiers)
    }

    public override string role_label() {
        if (this.user_role == Role::Admin) {
            return "Admin";
        }
        return "Member";
    }

    public override void greet() {
        Console::println("Welcome, " + this.display_name + " [" + this.role_label() + "]");
    }
}

public class Main {
    public static int32 main() {
        Account account = new User("Ada", Role::Admin);
        account.greet();
        return 0;
    }
}
```

**Expected Output:**
```text
Welcome, Ada [Admin]
```

## How Solix Separates Scope, Inheritance, and Cleanup

Notice how `Role::Admin` and `Console::println(...)` use `::`, while `this.display_name`, `this.role_label()`, and `account.greet()` use `.`. Solix reserves `::` strictly for static members, enum variants, and namespace/type scope resolution, keeping `.` exclusively for instance fields and methods so you can always tell whether an access requires an object instance.

Single-inheritance hierarchies use `extends` and delegate base-class initialization explicitly via `: super(...)` in the subclass constructor header. Base methods opt into polymorphic dispatch explicitly with `virtual` or `abstract`, and subclasses or interface implementers must mark overriding definitions with `override` (`public override void greet()`), ensuring signature mismatches are caught at compile time rather than silently creating a new unrelated method. Finally, `~User()` defines a deterministic RAII destructor hook—it takes zero visibility or static modifiers and runs automatically as soon as the instance's reference count drops to zero, as explored further in [Memory & ARC](07_memory_and_arc.md).

> [!NOTE]
> Dive deeper into inheritance rules, interface dispatch, enum backing types, and visibility modifiers in the [Class Spec](../spec/language/statements/declarations/class.md), [Interface Spec](../spec/language/statements/declarations/interface.md), [Enum Spec](../spec/language/statements/declarations/enum.md), and [Modifiers Index](../spec/language/modifiers/README.md).

---

## Next & Further Reading
- Next Tutorial: [Memory & ARC](07_memory_and_arc.md)
- Deep Reference: [Class Spec](../spec/language/statements/declarations/class.md) · [Interface Spec](../spec/language/statements/declarations/interface.md) · [Enum Spec](../spec/language/statements/declarations/enum.md) · [Modifiers Index](../spec/language/modifiers/README.md)
