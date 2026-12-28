# `ConditionVariable` (`solix.core.ConditionVariable`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-runtime/src/native/sync_builtins.rs`](../../../../../crates/solix-runtime/src/native/sync_builtins.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

`solix.core.ConditionVariable` lets threads park interruptibly until notified by another thread, synchronized with an active [`WriteLock<T>`](write_lock.md).

## Constructor & Destructor

- `public ConditionVariable()` - allocates a wait queue handle.
- `~ConditionVariable()` - releases the wait queue handle.

## Methods

| Signature | Behavior |
| :--- | :--- |
| `public void wait<T>(WriteLock<T> guard)` | Releases `guard`, waits until notified, and re-acquires `guard`. Throws `LockStateException` if `guard` is `null` or unlocked. |
| `public bool wait_for<T>(WriteLock<T> guard, int64 timeout_ms)` | Timed wait (`int64`). Returns `true` if woken, `false` on timeout. |
| `public bool wait_for<T>(WriteLock<T> guard, int32 timeout_ms)` | Timed wait (`int32` convenience overload). |
| `public void notify_one()` | Wakes one waiter registered before releasing its lock. Unused notifications do **not** persist. |
| `public void notify_all()` | Wakes all currently waiting threads. |

---

## References

### Uses / Redirects To
- [WriteLock\<T\>](write_lock.md): Required active guard for `wait` / `wait_for`.
- [LockStateException](../exceptions/lock_state_exception.md): Thrown if `guard` is `null` or unlocked.
- [VM Built-in Intrinsics](../../../runtime/execution/builtins.md): Runtime `VmSyncWaitQueue` semantics.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `ConditionVariable` in the concurrency catalog.
