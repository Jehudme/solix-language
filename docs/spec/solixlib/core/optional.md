# `solix.core` — Optional

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Optional.slx`](../../../../libraries/solixlib/src/core/Optional.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`Optional<T>` is a generic, null-safe single-value container in `solix.core` (implementing `IStringable`) that explicitly models the presence or absence of a value of type `ItemType` (`T`). Standard library APIs—particularly collection lookups and search routines in `solix.collections`—return `Optional<T>` instead of bare `null` references so callers are forced to acknowledge and handle missing values explicitly rather than risking unexpected [`NullPointerException`](exceptions.md) traps.

Implemented entirely in pure Solix bytecode with zero native FFI dependencies, `Optional<T>` stores two private fields: `private T value_field` and `private bool has_value_flag`. Under deterministic Automatic Reference Counting (ARC), a populated `Optional<T>` retains a strong reference to `value_field` until the `Optional<T>` instance is released, while an empty `Optional<T>` leaves `value_field` uninitialized (`null`/zero) and `has_value_flag` set to `false`. Because `Optional<T>` provides no mutator methods after construction, instances behave as immutable value wrappers, and `filter` returns `this` directly when its predicate succeeds.

> [!NOTE]
> When an operation needs to return a structured error payload explaining *why* a value is absent rather than merely signaling absence, prefer [`Result<T, E>`](result.md) over `Optional<T>`.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `Optional()` / `Optional(T value)` | `Optional<T>` | — | Constructs an empty or unconditionally populated `Optional<T>`. |
| `Optional::of(T value)` | `Optional<T>` | `NullPointerException` | Wraps a non-null `value` (throws if `value == null`). |
| `Optional::empty()` / `Optional::of_nullable(T value)` | `Optional<T>` | — | Constructs an empty `Optional<T>` or wraps `value` (empty if `null`). |
| `is_present()` / `has_value()` / `is_empty()` | `bool` | — | Queries whether a value is stored. |
| `get()` / `value()` | `T` | `NoSuchElementException` | Returns the stored value or throws when empty. |
| `or_else(T fallback)` / `or_else_get(T(*)() supplier)` | `T` | — | Returns the stored value or an eager/lazy fallback when empty. |
| `if_present(void(*)(T) consumer)` | `void` | — | Invokes `consumer` with the stored value if present. |
| `filter(bool(*)(T) predicate)` | `Optional<T>` | — | Returns `this` if present and `predicate` holds, otherwise an empty `Optional<T>`. |
| `to_string()` | `String` | — | Formats `"Optional::empty"` or `"Optional[<value>]"`. |

## Constructors and Static Factories

`Optional<T>` exposes two public constructors alongside three preferred static factory methods:

```solix
public Optional()
public Optional(T value)
public static Optional<T> of(T value)
public static Optional<T> empty()
public static Optional<T> of_nullable(T value)
```

The no-argument constructor `Optional()` and static factory `Optional::empty()` both construct an empty container with `has_value_flag = false`. The single-argument constructor `Optional(T value)` assigns `this.value_field = value` and sets `this.has_value_flag = true` unconditionally without performing a `null` check.

By contrast, `Optional::of(T value)` enforces non-nullity at construction time: if `value == null`, it throws [`NullPointerException`](exceptions.md) (`"Optional::of() value cannot be null."`); otherwise it returns `new Optional<T>(value)`. When bridging nullable inputs from external or legacy APIs, `Optional::of_nullable(T value)` checks `value == null` and returns `new Optional<T>()` (empty) for `null` or `new Optional<T>(value)` for non-null values.

## State Predicates and Value Extraction

Callers inspect presence and extract the wrapped value using three predicates and four retrieval methods:

```solix
public bool is_present()
public bool is_empty()
public bool has_value()
public T get()
public T value()
public T or_else(T fallback)
public T or_else_get(T(*)() supplier)
```

`is_present()` and `has_value()` are equivalent aliases returning `this.has_value_flag`, while `is_empty()` returns `!this.has_value_flag`. Both `get()` and `value()` return `this.value_field` when `has_value_flag` is `true`, and throw [`NoSuchElementException`](exceptions.md) (`"Optional has no value."`) when called on an empty `Optional<T>`.

For safe extraction without exceptions, `or_else(T fallback)` eagerly evaluates `fallback` at the call site and returns it when empty. When computing the fallback is expensive or has side effects, `or_else_get(T(*)() supplier)` accepts a zero-argument function pointer `T(*)()` and invokes `supplier()` lazily only when `has_value_flag` is `false`.

> [!WARNING]
> Calling `get()` or `value()` on an empty `Optional<T>` always throws `NoSuchElementException`. Guard access with `is_present()` / `has_value()`, or prefer `or_else` / `or_else_get` / `if_present`.

## Functional Combinators and Stringification

`Optional<T>` provides two higher-order combinators accepting Solix function pointers (`void(*)(T)` and `bool(*)(T)`) plus `IStringable` formatting:

```solix
public void if_present(void(*)(T) consumer)
public Optional<T> filter(bool(*)(T) predicate)
public String to_string()
```

`if_present(consumer)` invokes `consumer(this.value_field)` if and only if `has_value_flag` is `true`, doing nothing when empty. `filter(predicate)` evaluates `predicate(this.value_field)` when a value is present: if the predicate returns `true`, `filter` returns `this` unchanged; if the predicate returns `false` or the `Optional<T>` is already empty, it returns a fresh empty `new Optional<T>()`.

`to_string()` returns `new String("Optional::empty")` when empty, or `new String("Optional[" + this.value_field + "]")` when populated.

## Usage Example

```solix
package examples.core.optional;

import solix.core.NoSuchElementException;
import solix.core.Optional;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static Optional<String> find_non_empty(String candidate) {
        return Optional::of_nullable(candidate).filter((String text) => !text.is_blank());
    }

    public static int32 main() {
        Optional<String> present_name = Main::find_non_empty(new String("Solix"));
        Optional<String> blank_name = Main::find_non_empty(new String("   "));

        present_name.if_present((String text) => {
            Console::println("Found: " + text);
        });

        String resolved = blank_name.or_else(new String("default-profile"));
        Console::println("Resolved: " + resolved);

        try {
            String missing = blank_name.get();
            Console::println(missing);
        } catch (NoSuchElementException empty_error) {
            Console::println("Expected absence: " + empty_error.get_message());
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent `solix.core` package overview and type directory.
- [`result`](result.md) — Companion outcome container when absence requires an explicit typed error value.
- [`interfaces`](interfaces.md) — Defines `IStringable` implemented by `Optional<T>`.
- [`exceptions`](exceptions.md) — Defines `NullPointerException` (thrown by `Optional::of`) and `NoSuchElementException` (thrown by `get` and `value`).
- [`string`](string.md) — Return type of `to_string()`.

### Used By / Referenced From
- [Core Index](README.md) — Indexes `optional.md` as the null-safe single-value container specification.
- [Collections Index](../collections/README.md) — Uses `Optional<T>` across collection search and pop/peek APIs.
