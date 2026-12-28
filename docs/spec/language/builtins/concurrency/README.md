# Concurrency Built-in Types (`solix.core`)

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-runtime/src/native/thread_builtins.rs`](../../../../../crates/solix-runtime/src/native/thread_builtins.rs), [`crates/solix-runtime/src/native/sync_builtins.rs`](../../../../../crates/solix-runtime/src/native/sync_builtins.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Built-in concurrency primitives live directly in `package solix.core;` so every Solix program can spawn threads, coordinate cancellation, and share synchronized state without importing external packages.

These types bridge directly to `VirtualMachine::thread_manager`, OS thread handles, and interruptible wait queues with safepoint cancellation and deadlock detection. Destructors enforce deterministic cleanup for owning threads, atomics, lock guards, and condition variables.

## Catalog

| Type | Kind | Specification |
| :--- | :--- | :--- |
| `Thread` | class | [thread.md](thread.md) |
| `ThreadState` | enum | [thread_state.md](thread_state.md) |
| `ThreadPriority` | enum | [thread_priority.md](thread_priority.md) |
| `Atomic<T>` | generic class | [atomic.md](atomic.md) |
| `Mutex<T>` | generic class | [mutex.md](mutex.md) |
| `ReadLock<T>` | generic class | [read_lock.md](read_lock.md) |
| `WriteLock<T>` | generic class | [write_lock.md](write_lock.md) |
| `ConditionVariable` | class | [condition_variable.md](condition_variable.md) |

---

## References

### Uses / Redirects To
- [Built-in Prelude Types](../README.md): Parent index of `solix.core` built-ins.
- [Thread](thread.md): Managed OS thread lifecycle, cancellation, and static helpers.
- [ThreadState](thread_state.md): Thread lifecycle state enumeration.
- [ThreadPriority](thread_priority.md): Thread scheduling priority enumeration.
- [Atomic\<T\>](atomic.md): Atomic value container with CAS and fetch-modify operations.
- [Mutex\<T\>](mutex.md): Reader-writer mutex with RAII guards and poisoning.
- [ReadLock\<T\>](read_lock.md): Scoped shared read guard for `Mutex<T>`.
- [WriteLock\<T\>](write_lock.md): Scoped exclusive write guard for `Mutex<T>`.
- [ConditionVariable](condition_variable.md): Wait/notify queue synchronized with `WriteLock<T>`.

### Used By / Referenced From
- [Built-in Prelude Types](../README.md): Links concurrency built-ins alongside exceptions and marker bounds.
- [Multithreading Guide](../../../../guide/16_multithreading.md): Hands-on usage guide for `Thread`, `Atomic`, `Mutex`, and `ConditionVariable`.
