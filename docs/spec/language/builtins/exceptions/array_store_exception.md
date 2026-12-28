# `ArrayStoreException` (`solix.core.ArrayStoreException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Thrown when attempting to store an element of an incompatible runtime type into an array. Default message: `"Attempted to store an element of the wrong type into an array."`.

## Constructors

- `public ArrayStoreException()`
- `public ArrayStoreException(string message)`
- `public ArrayStoreException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `ArrayStoreException` in the hierarchy.
