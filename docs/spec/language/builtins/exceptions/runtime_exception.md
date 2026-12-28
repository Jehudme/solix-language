# `RuntimeException` (`solix.core.RuntimeException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Base class extending [`Exception`](exception.md) for all standard recoverable runtime exceptions (excluding [`ThreadAbortError`](thread_abort_error.md), which extends `Exception` directly and is uncatchable).

## Constructors

- `public RuntimeException()`
- `public RuntimeException(string message)`
- `public RuntimeException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [Exception](exception.md): Direct superclass.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `RuntimeException` in the hierarchy.
