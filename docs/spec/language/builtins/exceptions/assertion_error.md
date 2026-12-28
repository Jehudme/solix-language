# `AssertionError` (`solix.core.AssertionError`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Thrown when an `assert` statement or test framework assertion fails. Default message: `"Assertion failed."`.

## Constructors

- `public AssertionError()`
- `public AssertionError(string message)`
- `public AssertionError(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `AssertionError` in the hierarchy.
