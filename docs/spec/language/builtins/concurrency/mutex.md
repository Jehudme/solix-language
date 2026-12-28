# `Mutex<T>` (`solix.core.Mutex`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-runtime/src/native/sync_builtins.rs`](../../../../../crates/solix-runtime/src/native/sync_builtins.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

`solix.core.Mutex<T>` is a reader-writer mutual exclusion container protecting a value of type `T`. Access is granted through RAII guards (`ReadLock<T>` for shared reads, `WriteLock<T>` for exclusive mutation). Contended waits park interruptibly with deadlock detection and support poisoning when a writer thread aborts via `ThreadAbortError`.

## Constructor & Destructor

- `public Mutex(T initial)` - wraps `initial` in an unlocked mutex.
- `~Mutex()` - invokes `Mutex::native_destroy(this)`.

## Methods

| Signature | Behavior |
| :--- | :--- |
| `public ReadLock<T> read_lock()` | Blocks until shared read access is acquired; returns a `ReadLock<T>`. |
| `public ReadLock<T> try_read_lock()` | Non-blocking read attempt; returns `null` if unavailable. |
| `public ReadLock<T> try_read_lock_for(int64 timeout_ms)` | Timed read attempt; returns `null` on timeout. |
| `public WriteLock<T> write_lock()` | Blocks until exclusive write access is acquired; returns a `WriteLock<T>`. |
| `public WriteLock<T> lock()` | Alias for `write_lock()`. |
| `public WriteLock<T> try_write_lock()` | Non-blocking write attempt; returns `null` if unavailable. |
| `public WriteLock<T> try_write_lock_for(int64 timeout_ms)` | Timed write attempt; returns `null` on timeout. |
| `public bool is_poisoned()` | Returns `true` if a writer aborted while holding the lock. |
| `public void clear_poison()` | Clears the poisoned flag. |

> [!WARNING]
> Acquiring a poisoned mutex throws [`LockPoisonedException`](../exceptions/lock_poisoned_exception.md) until `clear_poison()` is called.

---

## References

### Uses / Redirects To
- [ReadLock\<T\>](read_lock.md): Shared read guard returned by `read_lock*`.
- [WriteLock\<T\>](write_lock.md): Exclusive write guard returned by `write_lock*` / `lock()`.
- [LockPoisonedException](../exceptions/lock_poisoned_exception.md): Thrown when accessing a poisoned mutex.
- [VM Built-in Intrinsics](../../../runtime/execution/builtins.md): Runtime `sync_builtins.rs` backing.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `Mutex<T>` in the concurrency catalog.
- [ConditionVariable](condition_variable.md): Waits using an active `WriteLock<T>`.
