# `ThreadAbortError` (`solix.core.ThreadAbortError`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

Extends [`Exception`](exception.md) directly (not `RuntimeException`). Raised by Stage 2 forced thread abort after a stop timeout or safepoint budget expires. Its constructors are `private`, and the compiler binder forbids catching `ThreadAbortError` in user `catch` clauses.

## Extra Fields

- `public int64 thread_id` (default `0L`)
- `public int64 timeout_ms` (default `0L`)

> [!CAUTION]
> `finally` blocks and destructors still execute during unwinding, and any held [`WriteLock<T>`](../concurrency/write_lock.md) poisons its parent [`Mutex<T>`](../concurrency/mutex.md).

---

## References

### Uses / Redirects To
- [Exception](exception.md): Direct superclass.
- [Thread](../concurrency/thread.md): Escalates to `ThreadAbortError` on Stage 2 abort.
- [Mutex\<T\>](../concurrency/mutex.md): Poisoned if a writer aborts with `ThreadAbortError`.

### Used By / Referenced From
- [Exception Built-ins](README.md): Lists `ThreadAbortError` in the hierarchy.
