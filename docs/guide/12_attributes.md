# 12. Attributes

> [!TIP]
> Attach compile-time checked metadata to classes, interfaces, enums, fields, methods, constructors, and `{ ... }` blocks using `@Name(...)` syntax. For formal contracts, binary layout, and errors `E0340`–`E0353`, see [Attribute Annotations](../spec/language/attributes/README.md) and [Built-in Attributes](../spec/language/attributes/builtins.md).

## 1. Built-in Attributes Quick Reference

All built-in attributes live in `solix.core` (automatically available without an explicit import):

| Attribute | Category | Purpose |
| :--- | :--- | :--- |
| `@Retention(RetentionPolicy::...)` | Meta | `SOURCE`, `CLASS`, or `RUNTIME` (default) |
| `@Target(AttributeTarget::...)` | Meta | Restricts valid targets (repeatable; includes `BLOCK`) |
| `@Repeatable(min = 0, max = 1)` | Meta | Allowed count per declaration (`max = -1` for unlimited) |
| `@Requires<T : Attribute>` | Meta | Requires attribute `T` on the same declaration (`E0350`) |
| `@ConflictsWith<T : Attribute>` | Meta | Symmetric exclusion with attribute `T` (`E0349`) |
| `@Conditional(flag, enabled = true)` | Compile | Strips declaration or `{ ... }` block if flag state differs |
| `@Keep(reason = "")` | Compile | Protects declaration from `strip_dead_code` pruning and suppresses unused warnings `W0100`, `W0101`, `W0103`, `W0104`, `W0105` |
| `@Inline(InlineMode::ON / OFF)` | Hint | Forces inlining consideration `ON` or forbids it `OFF` |
| `@Jit(JitMode::OFF / TIERED / EAGER)` | Hint | Records JIT recommendation (runtime `--jit` always wins) |
| `@EntryPoint(priority = 0)` | Runtime | Marks executable entry point root for DCE & selection |
| `@Deprecated(message, since)` | Diagnostic | Emits warning `W0500` on use |
| `@MustUse(reason)` | Diagnostic | Emits warning `W0501` if return value is discarded |
| `@Experimental(message, since)` | Diagnostic | Emits warning `W0502` on use |
| `@Suppress(["W0500", ...])` | Diagnostic | Suppresses matching warning codes or aliases (case-insensitive, e.g. `"deprecated_usage"`) |
| `@Generated(generator)` | Diagnostic | Marks generated code and suppresses all warnings inside its span |

```solix
package guide.attributes;

import solix.io.Console;

public class MathUtils {
    @Inline(InlineMode::ON)
    public static int32 add(int32 left, int32 right) {
        return left + right;
    }

    @Deprecated(message = "Use add() instead", since = "2.0")
    public static int32 sum(int32 left, int32 right) {
        return MathUtils::add(left, right);
    }

    @MustUse(reason = "Ignoring the status code may hide failures")
    public static int32 validate() {
        return 0;
    }

    @Experimental(message = "API may change before v4", since = "3.13")
    public static int32 fast_hash(int32 seed) {
        return seed * 31;
    }

    @Suppress(["W0500", "W0503"])
    public static int32 caller(int64 big_value) {
        int32 narrowed = big_value; // W0503 (implicit_narrowing_conversion) suppressed
        return MathUtils::sum(narrowed, 1); // W0500 (deprecated_usage) suppressed
    }
}

public class Main {
    public static int32 main() {
        int32 status = MathUtils::validate();
        Console::println("result=" + MathUtils::caller(41L) + " status=" + status);
        return 0;
    }
}
```

**Expected Output:**
```text
result=42 status=0
```

## 2. Custom & Generic Template Attributes

Custom attributes are `abstract` subclasses of `Attribute`. They support default field values, positional or named arguments, generic type parameters with `:` bounds (`PrimitiveNumber`, `PrimitiveArray`, `PrimitiveNumberArray`, `Attribute`), and automatic type deduction:

```solix
@Repeatable(min = 0, max = -1)
@Target(AttributeTarget::METHOD)
@Retention(RetentionPolicy::RUNTIME)
public abstract class Route extends Attribute {
    public string method = "GET";
    public string path;
}

public abstract class UUID<Format> extends Attribute {
    public Format uuid;
}

public abstract class Range<ValueType : PrimitiveNumber> extends Attribute {
    public ValueType min;
    public ValueType max;
}
```

Compose attribute invariants using `@Requires<T>` and `@ConflictsWith<T>`:

```solix
@Target(AttributeTarget::METHOD)
public abstract class AuthRequired extends Attribute {}

@Requires<AuthRequired>
@Target(AttributeTarget::METHOD)
public abstract class AdminOnly extends Attribute {}

@ConflictsWith<AuthRequired>
@Target(AttributeTarget::METHOD)
public abstract class PublicEndpoint extends Attribute {}
```

## 3. Conditional Compilation (`@Conditional`) & Block Attributes

Flags come from `profiles.<name>.flags` in `manifest.yaml`, repeatable `-D` / `--flag <NAME>` CLI options, and the automatic `__<PROFILE>_PROFILE` flag (such as `__DEBUG_PROFILE` or `__RELEASE_PROFILE`).

Because stripped declarations disappear completely before binding (no silent `0`/`null` rewriting), provide a matching `enabled = false` stub for unconditionally called functions, or use a block-level `@Conditional("DEBUG") { ... }` inside a method:

```solix
@Conditional("DEBUG") {
    string dump = "diagnostics";
    Console::println(dump);
}

@Suppress(["W0503"]) {
    int32 quiet_narrow = big_value;
}

@Generated("codegen-v1") {
    int32 unused_scratch = big_value;
}
```

`@Inline` is **not** valid on blocks (`E0342`); apply it to classes or methods instead.

## 4. `@EntryPoint` & Runtime Reflection

Frameworks such as `solix-test` ship their own `@EntryPoint(priority = 100)` (higher than default app `main` priority `0`) and discover user-annotated methods via `__solix_reflect_find_methods_with_attr(...)` and `__solix_reflect_invoke_static(...)`. If two `@EntryPoint` methods tie for the highest priority, the container leaves `entry_point` blank so the host/CLI picks one explicitly at runtime.

---

## Next & Further Reading
- Next Tutorial: [13. Standard Library Essentials](13_stdlib_essentials.md)
- Deep Reference: [Attribute Annotations Spec](../spec/language/attributes/README.md) · [Built-in Attributes Spec](../spec/language/attributes/builtins.md) · [Warning Codes](../spec/compilation/diagnostics/warning_codes.md)
