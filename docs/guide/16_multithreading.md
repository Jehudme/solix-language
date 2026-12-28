# 16. Multithreading & Concurrency

> [!TIP]
> Solix provides OS-backed threads (`solix.core.Thread`), lock-free atomics, reader-writer mutexes, condition variables, and high-level `solix.sync` helpers (`Channel`, `ThreadPool`, `Semaphore`, `Barrier`, `Once`, `OnceLock`). For runtime trap codes `R0028`–`R0034`, see [Runtime Traps](../spec/runtime/errors/runtime_traps.md).

## 1. Creating & Launching Threads: `start()` vs `run()`

- **`thread.start()`** spawns a new OS thread with its own VM stack and call frames sharing the managed heap.
- **`thread.run()`** executes the thread synchronously on the caller's OS thread without spawning a new one.

Daemon status and stack size can only be changed before `start()`, and concurrent `start()` calls respect the configured active-thread limit (including the main thread).

```solix
package guide.threads;

import solix.core.Thread;
import solix.io.Console;

public class Main {
    public static int32 main() {
        Thread worker = new Thread("worker-1", () => {
            Console::println("running on thread " + Thread::current_id());
        });
        worker.start();
        worker.join();
        return 0;
    }
}
```

## 2. RAII Cleanup (`~Thread()`) & Two-Stage Cancellation

When a joinable, owning `Thread` leaves scope without `detach()`, `~Thread()` requests a cooperative stop and joins the worker automatically.

Stopping a thread follows a two-stage escalation:
1. **Stage 1 - `ThreadInterruptedException` (Catchable):** Triggered by `thread.stop()`, `thread.request_stop()`, `Thread::stop_all()`, or the first `SIGINT`/`SIGTERM`. Delivered at safepoint polls and parked calls (`Thread::sleep`, `Thread::sleep_until`, `Thread::join`).
2. **Stage 2 - `ThreadAbortError` (Uncatchable):** Escalates if Stage 1 does not exit within either the safepoint opcode budget (`thread.set_stop_budget(ticks)` / `--thread-stop-budget`) or wall-clock timeout (`thread.set_stop_timeout(ms)` / `--thread-stop-timeout-ms`), or on a second signal / `thread.force_abort()`. Catching `ThreadAbortError` fails compilation with [`E0329`](../spec/compilation/diagnostics/binder_errors.md#e0329--uncatchableexceptiontype).

```solix
package guide.cancellation;

import solix.core.Thread;
import solix.core.ThreadInterruptedException;
import solix.io.Console;

public class Main {
    public static int32 main() {
        Thread worker = new Thread("graceful", () => {
            try {
                while (true) {
                    Thread::sleep(50L);
                }
            } catch (ThreadInterruptedException err) {
                Console::println("cleaning up before exit");
            }
        });
        worker.start();
        Thread::sleep(20L);
        worker.stop();
        return 0;
    }
}
```

Runtime queries include `Thread::current()`, `Thread::current_id()`, `Thread::hardware_concurrency()`, `Thread::active_count()`, `Thread::all_threads()`, `Thread::find_by_id(int64)`, `Thread::stop_all()`, and `Thread::set_default_uncaught_handler(...)`. Self-join, double `start()`, joining a detached thread, or circular wait-for chains throw `ThreadStateException`.

## 3. Synchronization (`Atomic<T>`, `Mutex<T>`, `ConditionVariable`)

```solix
package guide.sync_primitives;

import solix.core.Atomic;
import solix.core.ConditionVariable;
import solix.core.Mutex;
import solix.core.WriteLock;
import solix.io.Console;

public class CounterExample {
    public static Atomic<int32> total_ops = new Atomic<int32>(0);
    public static Mutex<int32> shared_value = new Mutex<int32>(0);
    public static ConditionVariable ready_cv = new ConditionVariable();

    public static void update_shared() {
        WriteLock<int32> write_guard = CounterExample::shared_value.write_lock();
        write_guard.set(write_guard.get() + 1);
        CounterExample::ready_cv.notify_one();
        CounterExample::total_ops.fetch_add(1);
    } // write_guard unlocks automatically on scope exit or exception

    public static int32 main() {
        CounterExample::update_shared();
        Console::println("ops=" + CounterExample::total_ops.load());
        return 0;
    }
}
```

**Expected Output:**
```text
ops=1
```

- **`Atomic<T>`:** `load`, `store`, `exchange`, `compare_exchange`, and integer RMW (`fetch_add`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor`).
- **`Mutex<T>`:** concurrent readers (`read_lock`, `try_read_lock`, `try_read_lock_for`) and exclusive writers (`write_lock`, `lock`, `try_write_lock`, `try_write_lock_for`), writer-preference scheduling, deadlock detection (`ThreadStateException`), and poisoning (`LockPoisonedException`, cleared via `clear_poison()`).
- **`ConditionVariable`:** `wait(guard)`, `wait_for(guard, timeout_ms)`, `notify_one()`, and `notify_all()`. Always update/check the shared predicate while holding the write lock to avoid lost wakeups.

## 4. High-Level Concurrency (`solix.sync`)

Import `solix.sync.*` for structured concurrency primitives:
- **`Channel<T>`:** bounded or unbounded MPMC queue (`send`, `try_send`, `recv`, `try_recv`, `close`).
- **`ThreadPool`:** fixed worker pool (`submit`, `set_on_task_error`, `shutdown`, `shutdown_now`, `await_termination`). Task exceptions are isolated per task and routed to `set_on_task_error` (or `Console::error` by default).
- **`Semaphore`**, **`Barrier`**, **`Once`**, and **`OnceLock<T>`:** counting permits, reusable multi-thread barriers, and one-time lazy initialization.

## Execution Mode: OS Threads vs Stackful Fibers

Solix supports both real OS threads (`os`) and lightweight `corosensei` stackful fibers (`fiber`) with full Cranelift JIT compatibility:

- **In `manifest.yaml`:** set `thread_mode: fiber` (or `os`, the default) inside a profile to stamp the preferred guest `new Thread()` mode into `.slxb`.
- **At runtime:** override with `--thread-mode <os|fiber>` (guest `new Thread()`) and `--entry-thread-mode <os|fiber>` (host entrypoint, default `fiber`) on `solix run` and `solix test`.
- **Fast path:** when both entry and guest modes are `fiber`, the VM stays on a single OS thread with non-atomic ARC refcounting, one shared TLAB, and zero STW pauses. When either side uses `os`, the VM enables full atomic multithreading automatically.

---

## Next & Further Reading
- Next Tutorial: [17. Native Extensions in Rust](17_native_rust.md)
- Deep Reference: [Runtime Traps (`R0028`–`R0034`)](../spec/runtime/errors/runtime_traps.md) · [`E0329` Diagnostic](../spec/compilation/diagnostics/binder_errors.md#e0329--uncatchableexceptiontype) · [`solix run` Command](../spec/toolchain/commands/run.md)
