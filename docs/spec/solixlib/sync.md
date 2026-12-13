# Standard Library Synchronization (`solix.sync`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/sync/`](../../../libraries/solixlib/src/sync/) |
| **Last Verified** | `2026-12-12` |

## Summary

The `solix.sync` namespace provides high-level, thread-safe concurrency utilities implemented in pure Solix atop `solix.core` primitives (`Thread`, `Atomic<T>`, `Mutex<T>` with `ReadLock<T>`/`WriteLock<T>`, and `ConditionVariable`). Every type is safe against spurious wakeups, integrates with cooperative Stage 1 thread interruption (`ThreadInterruptedException`), and maintains ARC memory safety across worker threads.

> [!NOTE]
> `ConditionVariable::wait` and `ConditionVariable::wait_for` keep `WriteLock.is_locked()` synchronized with actual mutex ownership: `WriteLock` is marked unlocked while parked and re-marked locked only when re-acquisition succeeds, so unwinding after `ThreadAbortError` or `LockPoisonedException` never triggers a secondary `LockStateException`.
>
> `ReadLock<T>` and `WriteLock<T>` constructors are `internal` to `solix.sync`; guards can only be obtained from `Mutex<T>` lock methods (`read_lock`, `try_read_lock*`, `write_lock`, `try_write_lock*`), preventing user code from forging a locked guard.

## Concurrency Primitives (`libraries/solixlib/src/sync/`)

| Class | File | Key API | Semantics |
| :--- | :--- | :--- | :--- |
| `Channel<T>` | [`Channel.slx`](../../../libraries/solixlib/src/sync/Channel.slx) | `Channel()`, `Channel(int32 capacity)`, `send`, `try_send`, `recv`, `try_recv`, `close`, `is_closed`, `size` | Bounded (`capacity > 0`) or unbounded (`capacity == 0`) MPMC queue; `close()` wakes all blocked producers/consumers |
| `ThreadPool` | [`ThreadPool.slx`](../../../libraries/solixlib/src/sync/ThreadPool.slx) | `ThreadPool()`, `ThreadPool(int32 num_workers)`, `submit(void(*)() task)`, `set_on_task_error(void(*)(string) handler)`, `shutdown`, `shutdown_now`, `await_termination`, `is_shutdown`, `is_terminated` | Fixed worker pool isolating task exceptions (routing to `set_on_task_error` or `Console::error`), guaranteeing `active_workers` cleanup via `finally`, and enforcing bounded `await_termination(timeout_ms)` deadlines |
| `Semaphore` | [`Semaphore.slx`](../../../libraries/solixlib/src/sync/Semaphore.slx) | `Semaphore(int32 initial_permits)`, `acquire`, `try_acquire`, `try_acquire_for`, `release`, `release(int32 count)`, `available_permits` | Counting semaphore with timed acquisition |
| `Barrier` | [`Barrier.slx`](../../../libraries/solixlib/src/sync/Barrier.slx) | `Barrier(int32 party_count)`, `wait` | Reusable generation-based barrier returning arrival index (`0` for the tripping leader) |
| `Once` | [`Once.slx`](../../../libraries/solixlib/src/sync/Once.slx) | `Once()`, `call_once(void(*)() init_fn)`, `is_completed` | Thread-safe single-execution initialization guard |
| `OnceLock<T>` | [`OnceLock.slx`](../../../libraries/solixlib/src/sync/OnceLock.slx) | `OnceLock()`, `get_or_init(T(*)() init_fn)`, `get`, `set`, `is_initialized` | Thread-safe lazy singleton cell returning `Optional<T>` |

---

## References

### Uses / Redirects To
- [Core Index](core/README.md) — Documents `Optional<T>` and standard exceptions (`InvalidOperationException`, `IllegalArgumentException`, `ArgumentNullException`).
- [Collections Index](collections/README.md) — Documents `Queue<T>` backing `Channel<T>` and `ThreadPool`.
- [Runtime Traps](../runtime/errors/runtime_traps.md) — Documents `R0032` (`ThreadDeadlock`), `R0033` (`LockPoisonedException`), and `R0034` (`LockStateException`).

### Used By / Referenced From
- [Solixlib Index](README.md) — Parent standard-library specification index.
- [Multithreading & Concurrency Guide](../../guide/13_multithreading.md) — Hands-on tutorial covering `Atomic<T>`, `Mutex<T>`, `ConditionVariable`, and `solix.sync`.
