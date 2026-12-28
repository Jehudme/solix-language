# `ThreadStateException` (`solix.core.ThreadStateException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Thrown for invalid thread lifecycle operations (e.g., modifying daemon status or stack size after leaving `ThreadState::New`, double-start, join deadlock, or stop timeout exhaustion). Default message: `"Invalid thread state operation."`.

## Constructors

- `public ThreadStateException()`
- `public ThreadStateException(string message)`
- `public ThreadStateException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.
- [Thread](../concurrency/thread.md): Raises this exception on invalid state transitions.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `ThreadStateException` in the hierarchy.
