# `StackOverflowError` (`solix.core.StackOverflowError`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Raised when call depth exceeds the VM call stack limit. Default message: `"Call stack overflow."`.

## Constructors

- `public StackOverflowError()`
- `public StackOverflowError(string message)`
- `public StackOverflowError(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `StackOverflowError` in the hierarchy.
