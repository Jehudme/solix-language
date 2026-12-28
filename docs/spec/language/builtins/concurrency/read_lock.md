# `ReadLock<T>` (`solix.core.ReadLock`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx) |
| **Last Verified** | `2026-12-27` |

## Summary

`solix.core.ReadLock<T>` is the RAII shared-read guard returned by `Mutex<T>::read_lock()`, `try_read_lock()`, and `try_read_lock_for(...)`. Its destructor automatically releases the read lock if still held.

## Methods

| Signature | Behavior |
| :--- | :--- |
| `public T get()` | Returns the protected value. Throws [`LockStateException`](../exceptions/lock_state_exception.md) if already unlocked. |
| `public void unlock()` | Releases the read lock immediately. Throws `LockStateException` if already unlocked. |
| `public bool is_locked()` | Returns `true` while this guard holds the lock. |

---

## References

### Uses / Redirects To
- [Mutex\<T\>](mutex.md): Creates `ReadLock<T>` guards.
- [LockStateException](../exceptions/lock_state_exception.md): Thrown on double-unlock or reading after unlock.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `ReadLock<T>` in the concurrency catalog.
