# 08. Classes & Object-Oriented Programming

> [!TIP]
> Solix models data with single-inheritance classes, multi-interface contracts, enums, operator overloading, and explicit `::` (static) vs `.` (instance) access. See [Declarations Spec](../spec/language/statements/declarations/README.md).

## 1. Classes, Inheritance, Interfaces, Enums & Destructors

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

public final class User extends Account {
    public Role user_role;

    public User(string name_input, Role role_input) : super(name_input) {
        this.user_role = role_input;
    }

    ~User() {
        Console::println("Disposing user: " + this.display_name);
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
        if (account instanceof User) {
            account.greet();
        }
        return 0;
    }
}
```

**Expected Output:**
```text
Welcome, Ada [Admin]
```

Key rules:
- Use `::` for static members, enum variants (`Role::Admin`, with optional explicit integer values like `Admin = 1`), and namespaces; use `.` for instance members (`account.greet()`).
- Use `extends` for single inheritance and `: super(...)` to chain base constructors (or `: this(...)` to delegate to another constructor on the same class); call `super.method(...)` inside overrides to reuse base behavior.
- Mark polymorphic base methods `virtual` or `abstract`, and mark overrides explicitly with `override`.
- Mark classes or methods `final` to forbid further inheritance or overriding.
- Classes may also declare nested `class`, `interface`, and `enum` types, and `weak` fields to break ARC cycles (empty destructors trigger `W0400`; throwing inside `~ClassName()` triggers `W0405`).
- `~ClassName()` runs deterministically when the strong reference count drops to zero and takes zero modifiers.

## 2. Operator Overloading

Classes can overload arithmetic, comparison, bitwise, unary, and subscript (`[]`) operators using `public` (and optionally `inline`) member declarations:

```solix
package guide.operators;

import solix.io.Console;

public class Vector2 {
    public int32 coord_x;
    public int32 coord_y;

    public Vector2(int32 initial_x, int32 initial_y) {
        this.coord_x = initial_x;
        this.coord_y = initial_y;
    }

    public Vector2 operator +(Vector2 rhs) {
        return new Vector2(this.coord_x + rhs.coord_x, this.coord_y + rhs.coord_y);
    }

    public bool operator ==(Vector2 rhs) {
        return this.coord_x == rhs.coord_x && this.coord_y == rhs.coord_y;
    }
}

public class Main {
    public static int32 main() {
        Vector2 sum = new Vector2(2, 3) + new Vector2(4, 5);
        bool matches = sum == new Vector2(6, 8);
        Console::println("sum=(" + sum.coord_x + "," + sum.coord_y + ") eq=" + matches);
        return 0;
    }
}
```

**Expected Output:**
```text
sum=(6,8) eq=true
```

> [!NOTE]
> Comparisons against `null` (`obj == null`, `obj != null`) always perform built-in reference null-checks and never invoke `operator ==` or `operator !=`. Operators also support trailing return types (`operator +(Vector2 rhs) => Vector2 { ... }`), unary `+`/`-` (0 params), and subscript `[]` (1 param getter, 2 params setter). See the [Operator Overload Spec](../spec/language/statements/declarations/operator.md) for all 21 supported tokens (`+`, `-`, `*`, `/`, `%`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&`, `|`, `^`, `<<`, `>>`, `~`, `!`, `++`, `--`, `[]`).

---

## Next & Further Reading
- Next Tutorial: [09. Generics](09_generics.md)
- Deep Reference: [Class Spec](../spec/language/statements/declarations/class.md) · [Interface Spec](../spec/language/statements/declarations/interface.md) · [Enum Spec](../spec/language/statements/declarations/enum.md) · [Operator Spec](../spec/language/statements/declarations/operator.md)
