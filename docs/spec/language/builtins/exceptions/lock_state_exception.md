# `LockStateException` (`solix.core.LockStateException`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`ThreadStateException`](thread_state_exception.md). Thrown when calling `get()`, `set()`, `unlock()`, or `ConditionVariable::wait*` with an unlocked or `null` [`ReadLock<T>`](../concurrency/read_lock.md) / [`WriteLock<T>`](../concurrency/write_lock.md). Default message: `"Invalid lock state operation."`.

## Constructors

- `public LockStateException()`
- `public LockStateException(string message)`
- `public LockStateException(string message, Exception cause)`

---

## References

### Uses / Redirects To
- [ThreadStateException](thread_state_exception.md): Direct superclass.
- [ReadLock\<T\>](../concurrency/read_lock.md): Guard raising `LockStateException`.
- [WriteLock\<T\>](../concurrency/write_lock.md): Guard raising `LockStateException`.
- [ConditionVariable](../concurrency/condition_variable.md): Throws `LockStateException` if guard is `null` or unlocked.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `LockStateException` in the hierarchy.
