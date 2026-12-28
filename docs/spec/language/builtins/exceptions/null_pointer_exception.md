# `NullPointerException` (`solix.core.NullPointerException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Thrown when dereferencing a `null` object or array reference. Default message: `"Null reference encountered."`.

## Constructors

- `public NullPointerException()`
- `public NullPointerException(string message)`
- `public NullPointerException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `NullPointerException` in the hierarchy.
