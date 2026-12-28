# `LockPoisonedException` (`solix.core.LockPoisonedException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`ThreadStateException`](thread_state_exception.md). Thrown when attempting to acquire a [`Mutex<T>`](../concurrency/mutex.md) that was poisoned because a previous writer thread aborted with [`ThreadAbortError`](thread_abort_error.md). Default message: `"Mutex lock is poisoned because a writer thread aborted."`.

## Constructors

- `public LockPoisonedException()`
- `public LockPoisonedException(string message)`
- `public LockPoisonedException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [ThreadStateException](thread_state_exception.md): Direct superclass.
- [Mutex\<T\>](../concurrency/mutex.md): Call `clear_poison()` after repairing shared invariants.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `LockPoisonedException` in the hierarchy.
