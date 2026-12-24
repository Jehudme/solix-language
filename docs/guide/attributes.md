# Attributes Guide

Attributes let you attach structured, compile-time checked metadata to classes, interfaces, enums, fields, methods, parameters, and more using `@Name(...)` syntax. Because attributes are simply `abstract` subclasses of `solix.core.Attribute`, you use the same language rules you already know—fields, defaults, enums, and generics—to describe metadata.

> [!TIP]
> For the complete normative specification, error codes (`E0340`–`E0353`), and binary layout, see [Attribute Annotations](../spec/language/attributes/README.md) and [Built-in Attributes](../spec/language/attributes/builtins.md).

## 1. Using Built-in Attributes

Built-in attributes are automatically available from `solix.core`:

```solix
package app;

public class MathUtils {
    @Inline(InlineMode::ON)
    public static int32 add(int32 left, int32 right) {
        return left + right;
    }

    @Deprecated(message = "Use add() instead", since = "2.0")
    public static int32 sum(int32 left, int32 right) {
        return add(left, right);
    }

    @MustUse(reason = "Ignoring the status code may hide failures")
    public static int32 validate() {
        return 0;
    }

    @Suppress(["W0500", "W0503"])
    public static int32 caller(int64 big_value) {
        int32 narrowed = big_value; // W0503 suppressed
        return sum(narrowed, 1);    // W0500 suppressed
    }
}
```

Use `@Jit(JitMode::EAGER)` or `@Jit(JitMode::OFF)` to record a JIT recommendation on hot or cold code. Note that passing a runtime JIT override flag (such as `--jit`) always takes precedence over `@Jit`.

Use `@Keep` when a library function is only invoked through reflection or dynamic discovery and must survive `strip_dead_code: true`.

## 2. Defining Custom Attributes

Every custom attribute must extend `Attribute` and be declared `abstract`:

```solix
@Repeatable(min = 0, max = -1)
@Target(AttributeTarget::METHOD)
@Retention(RetentionPolicy::RUNTIME)
public abstract class Route extends Attribute {
    public string method = "GET";
    public string path;
}

public class UserController {
    @Route(path = "/users")
    public static void list_users() {
        print("listing users");
    }
}
```

When an attribute has exactly one field, you can omit the field name (`@Tag("v1")`). Otherwise pass arguments positionally or by name (`field = value`).

## 3. Generic Template Attributes

Attributes support generic type parameters with Solix's standard `:` bound syntax—and deduce type arguments automatically from field values when omitted:

```solix
public abstract class UUID<Format> extends Attribute {
    public Format uuid;
}

@UUID<string>(uuid = "a1b2c3")
public class Player {}

@UUID<uint64>(uuid = 73827483)
public class Session {}

@UUID(uuid = 998738974) // Format deduced as int32/int64
public class Ticket {}
```

You can also constrain generic parameters with built-in marker classes:

```solix
public abstract class Range<T : PrimitiveNumber> extends Attribute {
    public T min;
    public T max;
}
```

The built-in markers are `PrimitiveNumber`, `PrimitiveArray`, `PrimitiveNumberArray`, and `Attribute`.

## 4. Composing Attributes with `@Requires` and `@ConflictsWith`

Enforce invariants across your own attributes using `@Requires<T>` and `@ConflictsWith<T>`:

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

Applying `@AdminOnly` without `@AuthRequired` fails compilation with `E0350`. Applying `@PublicEndpoint` together with `@AuthRequired` fails with `E0349`.

## 5. Conditional Compilation with `@Conditional`

Combine `@Conditional(flag, enabled = true)` with `profiles.<name>.flags` in `manifest.yaml` or `-D` / `--flag <NAME>` on the CLI. Solix also injects `__<PROFILE>_PROFILE` automatically (for example `__DEBUG_PROFILE` or `__RELEASE_PROFILE`).

Because stripped declarations disappear completely before semantic binding (no silent `0`/`null` call-site rewriting), provide a matching `enabled = false` stub whenever active code calls the function unconditionally:

```solix
@Conditional("TRACE_IO")
public static void trace_packet(string payload) {
    print("[TRACE] " + payload);
}

@Conditional("TRACE_IO", enabled = false)
public static void trace_packet(string payload) {
}
```

### Block-level `@Conditional`, `@Suppress`, and `@Generated`

You can also attach `@Conditional`, `@Suppress`, `@Generated`, or custom `@Target(AttributeTarget::BLOCK)` attributes directly to a `{ ... }` block inside a method—no stub needed even when calling stripped non-`void` helpers:

```solix
@Conditional("DEBUG")
public class DebugTools {
    public static int32 measure() { return 7; }
}

public class App {
    public static int32 run(int64 big_value) {
        @Conditional("DEBUG") {
            int32 elapsed = DebugTools::measure();
            print(elapsed);
        }

        @Suppress(["W0503"]) {
            int32 quiet_narrow = big_value;
        }

        @Generated("codegen-v1") {
            int32 unused_scratch = big_value;
        }
        return 0;
    }
}
```

Note that `@Inline` is **not** valid on blocks (`E0342`); apply it to classes or methods instead.

## 6. Framework Pattern: `@EntryPoint` + Runtime Reflection

A test runner or Spring-Boot-style micro-framework can ship its own `@EntryPoint` with a higher priority than default app `main` (`0`) and discover user-annotated methods at runtime:

```solix
@Retention(RetentionPolicy::RUNTIME)
@Target(AttributeTarget::METHOD)
public abstract class Test extends Attribute {}

public class Runner {
    @EntryPoint(priority = 100)
    public static int32 run_all() {
        int64[] methods = __solix_reflect_find_methods_with_attr("Test");
        for (int32 idx = 0; idx < methods.length; idx = idx + 1) {
            __solix_reflect_invoke_static(methods[idx]);
        }
        return 0;
    }
}
```

If two `@EntryPoint` methods tie for the highest priority, the compiler leaves the `.slxb` entry point blank so you select the entry point explicitly at runtime.

## Next Steps
- [Attribute Annotations Specification](../spec/language/attributes/README.md)
- [Built-in Attributes Specification](../spec/language/attributes/builtins.md)
- [Generics Guide](10_generics.md)
