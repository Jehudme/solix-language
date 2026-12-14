# Chapter 13: Multithreading & Cancellation

Solix provides native OS-backed multithreading through `solix.core.Thread` in the prelude, combining C++ `std::jthread`-style RAII lifecycle semantics with two-stage cooperative/forced cancellation, safepoint polling, and OS signal shutdown.

## Creating and Launching Threads: `start()` vs `run()`

`solix.core.Thread` distinguishes between **parallel OS execution** and **synchronous VM-thread execution**:

- **`thread.start()`**: Spawns a new Rust OS thread with its own VM register stack, call frames, and 32 KiB Thread-Local Allocation Buffer (TLAB) inside the shared `VirtualHeap`.
- **`thread.run()`**: Creates and runs the VM thread synchronously on the caller's OS thread without spawning a new OS thread.

The configured active-thread limit is reserved atomically across concurrent starts, so racing `start()` calls cannot exceed the cap. The main VM thread counts toward the limit.

Daemon status and stack size can only be changed before `start()`. These settings are serialized with the start transition, so shutdown accounting and the OS thread builder use a consistent configuration.

```solix
public class Main {
    public static int32 main() {
        Thread worker = new Thread("worker-1", () => {
            println("running on thread " + Thread::current_id());
        });
        worker.start();
        worker.join();
        return 0;
    }
}
```

## RAII Destructor (`~Thread()`)

When a joinable, owning `Thread` instance goes out of scope (and is not detached), its destructor `~Thread()` automatically requests a cooperative stop and joins the underlying thread before returning, preventing dangling background threads.

Destroying an owning `Thread` also removes its handle from the VM registry. `detach()` drops the OS join handle whether called before or after `start()`, while the detached worker continues independently.

## Two-Stage Cancellation (`ThreadInterruptedException` & `ThreadAbortError`)

Stopping a thread uses a two-stage escalation model:

1. **Stage 1 — `ThreadInterruptedException` (Catchable):** Triggered by `thread.stop()`, `thread.request_stop()`, `Thread::stop_all()`, or the first `SIGINT`/`SIGTERM`. Delivered at periodic safepoint polls (every 256 backward jumps or call boundaries) and when parked in `Thread::sleep`, `Thread::sleep_until`, or `Thread::join`. Guest code can `catch (ThreadInterruptedException err)` to flush buffers, close handles, and exit cleanly.
2. **Stage 2 — `ThreadAbortError` (Uncatchable):** Escalates automatically if a caught Stage 1 handler fails to exit within **either** the safepoint opcode budget (`thread.set_stop_budget(ticks)` / `--thread-stop-budget`, default `10000`) **or** the wall-clock fallback (`thread.set_stop_timeout(ms)` / `--thread-stop-timeout-ms`, default `5000`), or on a second `SIGINT`/`SIGTERM` or `thread.force_abort()`. Attempting to `catch (ThreadAbortError ...)` is rejected at compile time with [`E0329`](../spec/compilation/diagnostics/binder_errors.md#e0329--uncatchableexceptiontype).

`stop()` waits for the Stage 1 timeout, requests Stage 2 if needed, and waits for one more bounded interval. If the worker still has not terminated, the caller receives `ThreadStateException` instead of waiting forever. Native host callbacks cannot be forcibly killed; they must return or poll the host API's stop-request query for shutdown to complete.

If a worker panics in Rust runtime code, the runtime records it as an uncaught thread failure, releases retained entry references, and marks the worker terminated so joiners can proceed.

Thread termination is final: a concurrent or late forced-abort request cannot change a terminated handle back to an active state.

Starting a thread fails before changing it from `New` if any entry closure, argument, or uncaught handler cannot be retained. Exception retrieval likewise reports retain failures rather than returning an unowned reference.

```solix
Thread worker = new Thread("graceful", () => {
    try {
        while (true) {
            Thread::sleep(50L);
        }
    } catch (ThreadInterruptedException err) {
        println("cleaning up before exit");
    }
});
worker.start();
Thread::sleep(20L);
worker.stop();
```

## Runtime Attributes, Queries & Deadlock Detection

- **Runtime Priority & Name:** `set_name(string)`, `get_name()`, `set_priority(ThreadPriority)`, `get_priority()`, and `set_affinity(int32[])` can be updated at runtime.
- **Static Queries:** `Thread::current()`, `Thread::current_id()`, `Thread::hardware_concurrency()`, `Thread::active_count()`, `Thread::all_threads()`, `Thread::find_by_id(int64)`, `Thread::stop_all()`, and `Thread::set_default_uncaught_handler(...)`.
- **Deadlock & State Errors:** Self-join, double `start()`, joining a detached thread, or circular wait-for chains (`A -> B -> A`) throw `ThreadStateException` ([`R0030`](../spec/runtime/errors/runtime_traps.md#r0030--threadstateerror) / [`R0032`](../spec/runtime/errors/runtime_traps.md#r0032--threaddeadlock)).

---

## References

- [Runtime Traps](../spec/runtime/errors/runtime_traps.md) — `R0028`–`R0032` thread runtime trap codes.
- [Binder Diagnostics](../spec/compilation/diagnostics/binder_errors.md) — `E0329` uncatchable `ThreadAbortError` compile-time diagnostic.
- [`solix run` Command](../spec/toolchain/commands/run.md) — `--thread-stop-timeout-ms`, `--thread-stop-budget`, `--no-signal-handlers`, and OS signal shutdown.
## Synchronization Primitives (`Atomic<T>`, `Mutex<T>`, `ConditionVariable`)

`solix.core` provides lock-free atomics, a unified reader-writer `Mutex<T>` with RAII guards (`ReadLock<T>` and `WriteLock<T>`), and `ConditionVariable`:

```solix
public class CounterExample {
    public static Atomic<int32> total_ops = new Atomic<int32>(0);
    public static Mutex<int32> shared_value = new Mutex<int32>(0);
    public static ConditionVariable ready_cv = new ConditionVariable();

    public static void update_shared() {
        WriteLock<int32> write_guard = CounterExample::shared_value.write_lock();
        write_guard.set(write_guard.get() + 1);
        CounterExample::ready_cv.notify_one();
        CounterExample::total_ops.fetch_add(1);
    } // write_guard automatically unlocks on scope exit or exception
}
```

- **`Atomic<T>`** supports `load()`, `store(value)`, `exchange(value)`, `compare_exchange(expected, desired)`, and integer RMW (`fetch_add`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor`) for primitives, plus ARC-safe spin-locked `load`/`store`/`exchange`/`compare_exchange` for classes, strings, and arrays.
- **`Mutex<T>`** supports concurrent readers (`read_lock()`, `try_read_lock()`, `try_read_lock_for(timeout_ms)`) and exclusive writers (`write_lock()`, `lock()`, `try_write_lock()`, `try_write_lock_for(timeout_ms)`), writer-preference scheduling, deadlock detection (`ThreadStateException`), and writer-abort poisoning (`LockPoisonedException`, recoverable via `clear_poison()`).
- **`ConditionVariable`** supports `wait(guard)`, `wait_for(guard, timeout_ms)`, `notify_one()`, and `notify_all()` with `WriteLock<T>`.

Condition-variable notifications are not stored when no waiter is registered; register by calling `wait()` while holding the associated write lock, and update/check the shared predicate under that lock to avoid lost wakeups.

Cycle collection may briefly pause VM workers at safepoints. New workers wait until an active pause ends, and if a running worker cannot park within 250 ms the collection is deferred without consuming its candidate roots. Long-running native callbacks can therefore delay cycle reclamation, but they do not let collection proceed over a mutating heap.

## High-Level Concurrency (`solix.sync`)

Import `solix.sync.*` for structured concurrency helpers built on top of `Thread`, `Atomic<T>`, `Mutex<T>`, and `ConditionVariable`:

- **`Channel<T>`**: Bounded or unbounded MPMC message queue (`send`, `try_send`, `recv`, `try_recv`, `close`).
- **`ThreadPool`**: Fixed worker pool (`submit`, `set_on_task_error`, `shutdown`, `shutdown_now`, `await_termination`). Task exceptions are isolated per task and routed to `set_on_task_error` (or `Console::error` by default), worker exit always updates `active_workers` so `await_termination` never hangs, and `await_termination(timeout_ms)` bounds total wait time against a monotonic deadline.
- **`Semaphore`**, **`Barrier`**, **`Once`**, and **`OnceLock<T>`**: Counting permits, reusable multi-thread barriers, and one-time lazy initialization.

See [Standard Library Synchronization](../spec/solixlib/sync.md) for the full API reference.

---

- [Guide Index](README.md) — Returns to the Solix User Guide chapter table.
