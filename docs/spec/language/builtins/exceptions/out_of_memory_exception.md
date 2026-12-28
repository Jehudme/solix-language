# `OutOfMemoryException` (`solix.core.OutOfMemoryException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Raised when the VM heap cannot satisfy an allocation request. Default message: `"Insufficient memory to continue execution of the program."`.

## Constructors

- `public OutOfMemoryException()`
- `public OutOfMemoryException(string message)`
- `public OutOfMemoryException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `OutOfMemoryException` in the hierarchy.
