# `ThreadInterruptedException` (`solix.core.ThreadInterruptedException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`RuntimeException`](runtime_exception.md). Thrown at safepoints, sleeps, joins, or lock waits when a thread receives a Stage 1 cooperative stop request.

## Extra Fields

- `public int64 thread_id` (default `0L`)
- `public string reason` (default `"stop requested"`)

## Constructors

- `public ThreadInterruptedException()`
- `public ThreadInterruptedException(string message)`
- `public ThreadInterruptedException(string message, int64 thread_id)`
- `public ThreadInterruptedException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [RuntimeException](runtime_exception.md): Direct superclass.
- [Thread](../concurrency/thread.md): Raises this exception on cooperative cancellation.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `ThreadInterruptedException` in the hierarchy.
