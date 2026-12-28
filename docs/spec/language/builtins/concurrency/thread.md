# `Thread` (`solix.core.Thread`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-runtime/src/native/thread_builtins.rs`](../../../../../crates/solix-runtime/src/native/thread_builtins.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

`solix.core.Thread` represents an OS-backed managed execution thread with deterministic destructor cleanup (`~Thread()`), two-stage cooperative/forced cancellation, priority and CPU affinity hints, uncaught exception handlers, and static thread queries.

## Constructors

| Signature | Description |
| :--- | :--- |
| `public Thread(void(*)() entry)` | Creates an unnamed owning thread running `entry`. |
| `public Thread(string name, void(*)() entry)` | Creates a named owning thread running `entry`. |
| `public Thread(void(*)(string[]) entry, string[] args)` | Creates an unnamed owning thread passing `args`. |
| `public Thread(string name, void(*)(string[]) entry, string[] args)` | Creates a named owning thread passing `args`. |

Non-owning aliases returned by `Thread::current()`, `Thread::all_threads()`, and `Thread::find_by_id(...)` use the private constructor `Thread(int64 existing_handle_id)` with `owns_lifecycle = false`, so dropping an alias does not stop or unregister the underlying thread.

## Instance Methods

### Lifecycle & Cancellation
- `public void start()` - spawns the OS thread and begins executing the entry callback.
- `public void run()` - executes the entry callback synchronously on the current thread.
- `public void join()` - blocks until termination (participates in wait-for deadlock detection).
- `public bool join_timeout(int64 timeout_ms)` - waits up to `timeout_ms`; returns `true` if joined.
- `public void detach()` - detaches and drops the OS join handle immediately.
- `public void request_stop()` / `public void request_stop_with_timeout(int64 timeout_ms)` - triggers Stage 1 cooperative cancellation.
- `public void force_abort()` - triggers Stage 2 forced abort (`ThreadAbortError`).
- `public void stop()` / `public void stop(int64 timeout_ms)` - requests stop, waits for timeout/budget, escalates to Stage 2 if needed.
- `public bool is_stop_requested()` / `public bool is_aborting()`

### Configuration & Inspection
- `public int64 get_id()`
- `public string get_name()` / `public void set_name(string name)`
- `public ThreadPriority get_priority()` / `public bool set_priority(ThreadPriority priority)`
- `public bool set_affinity(int32[] cpu_cores)`
- `public int64 get_cpu_time_ns()`
- `public ThreadState get_state()`
- `public bool is_alive()` / `public bool is_joinable()`
- `public bool is_daemon()` / `public void set_daemon(bool daemon)` (only valid while in `ThreadState::New`)
- `public void set_stack_size(int64 stack_bytes)` (only valid while in `ThreadState::New`)
- `public void set_stop_timeout(int64 timeout_ms)` / `public int64 get_stop_timeout()`
- `public void set_stop_budget(int64 safepoint_ticks)` / `public int64 get_stop_budget()`
- `public Exception get_exception()` / `public void set_uncaught_handler(void(*)(Exception) handler)`

## Static Methods

- `public static Thread current()` / `public static int64 current_id()`
- `public static void sleep(int64 millis)` / `sleep_ns(int64 nanos)` / `sleep_until(int64 epoch_millis)`
- `public static void yield_now()`
- `public static void check_interrupted()` / `public static bool is_current_stop_requested()`
- `public static bool is_fiber_mode()` / `public static bool is_entry_fiber_mode()`
- `public static int32 hardware_concurrency()` / `public static int32 active_count()`
- `public static Thread[] all_threads()` / `public static Thread find_by_id(int64 thread_id)`
- `public static void stop_all()` / `public static void stop_all(int64 timeout_ms)`
- `public static void set_default_uncaught_handler(void(*)(Thread, Exception) handler)`
- `public static void set_default_stop_timeout(int64 timeout_ms)` / `set_default_stop_budget(int64 safepoint_ticks)`

---

## References

### Uses / Redirects To
- [Concurrency Built-ins](README.md): Parent category index.
- [ThreadState](thread_state.md): Lifecycle states returned by `get_state()`.
- [ThreadPriority](thread_priority.md): Scheduling priority values.
- [ThreadInterruptedException](../exceptions/thread_interrupted_exception.md): Stage 1 cancellation exception.
- [ThreadAbortError](../exceptions/thread_abort_error.md): Uncatchable Stage 2 abort error.
- [ThreadStateException](../exceptions/thread_state_exception.md): Invalid lifecycle operation exception.
- [VM Built-in Intrinsics](../../../runtime/execution/builtins.md): Runtime `Thread::native_*` contract.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `Thread` in the concurrency catalog.
- [Multithreading Guide](../../../../guide/16_multithreading.md): Practical tutorial for spawning and stopping threads.
