# `WriteLock<T>` (`solix.core.WriteLock`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

`solix.core.WriteLock<T>` is the RAII exclusive-write guard returned by `Mutex<T>::write_lock()`, `lock()`, `try_write_lock()`, and `try_write_lock_for(...)`. If destroyed while still locked during a `ThreadAbortError` unwind, the underlying mutex is marked poisoned.

## Methods

| Signature | Behavior |
| :--- | :--- |
| `public T get()` | Reads the protected value. Throws [`LockStateException`](../exceptions/lock_state_exception.md) if unlocked. |
| `public void set(T next_value)` | Writes `next_value`. Throws `LockStateException` if unlocked. |
| `public void unlock()` | Releases the write lock cleanly without poisoning. Throws `LockStateException` if unlocked. |
| `public bool is_locked()` | Returns `true` while this guard holds the lock. |
| `public void wait_on_queue(int64 queue_id)` | Atomically releases the lock, waits on `queue_id`, and re-acquires. |
| `public bool wait_for_on_queue(int64 queue_id, int64 timeout_ms)` | Timed wait returning `true` if notified, `false` on timeout. |

---

## References

### Uses / Redirects To
- [Mutex\<T\>](mutex.md): Creates `WriteLock<T>` guards.
- [ConditionVariable](condition_variable.md): Uses `wait_on_queue` / `wait_for_on_queue`.
- [LockStateException](../exceptions/lock_state_exception.md): Thrown on invalid lock guard state.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `WriteLock<T>` in the concurrency catalog.
