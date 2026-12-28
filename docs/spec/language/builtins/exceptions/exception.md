# `Exception` (`solix.core.Exception`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Root base class for all throwable and catchable exception types in Solix.

## Fields & Methods

| Member | Signature / Type | Description |
| :--- | :--- | :--- |
| `message` | `public string` | Human-readable error description (default `""`). |
| `cause` | `public Exception` | Optional nested cause exception (default `null`). |
| Constructors | `Exception()`, `Exception(string message)`, `Exception(string message, Exception cause)` | Initializes `message` and `cause`. |
| `get_message()` | `public string get_message()` | Returns `this.message`. |
| `get_cause()` | `public Exception get_cause()` | Returns `this.cause`. |

---

## References

### Uses / Redirects To
- [Exception Built-ins](README.md): Parent category index.
- [RuntimeException](runtime_exception.md): Recoverable runtime exception base class.
- [Runtime Unwinding](../../../runtime/memory/unwinding.md): Stack unwinding and `catch` matching rules.

### Used By / Referenced From
- [Exception Built-ins](README.md): Root of the exception hierarchy.
- [Error Handling Guide](../../../../guide/10_error_handling.md): Usage guide for `try`/`catch`/`finally`.
