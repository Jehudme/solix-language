# `solix.time` — Stopwatch

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/Stopwatch.slx`](../../../../libraries/solixlib/src/time/Stopwatch.slx), [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

`Stopwatch` (`package solix.time;`) is a mutable, start/stop/reset elapsed-time accumulator backed by the same monotonic nanosecond clock as [`Instant`](instant.md). Whereas `Instant` captures immutable point-in-time snapshots, `Stopwatch` maintains three private fields—`start_nanos`, `accumulated_nanos`, and `running_flag`—so callers can pause, resume, and inspect cumulative execution time across multiple intervals without manual timestamp bookkeeping.

Both `Stopwatch::native_steady_nanos()` and `Stopwatch::native_sleep_millis(int64 millis)` delegate to [`math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) in `__native_solixlib`. `time_native_steady_nanos` samples the process-wide `START_INSTANT` monotonic clock, while `time_native_sleep_millis` suspends the current OS thread via `std::thread::sleep(Duration::from_millis(milliseconds as u64))`.

> [!NOTE]
> Unlike `DateTime`, `Duration`, and `Instant`, `Stopwatch` is a mutable stateful helper and does not implement `IStringable`, `IEquatable`, `IComparable`, or `ICloneable`. For details on the native C-ABI bridge, see [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `Stopwatch()` | `Stopwatch` | — | Constructs a stopped timer initialized to `0L`. |
| `Stopwatch::start_new()` | `Stopwatch` | — | Allocates, starts, and returns a running `Stopwatch`. |
| `Stopwatch::sleep(int64 milliseconds)` | `void` | — | Sleeps the calling OS thread for `milliseconds` (no-op if `<= 0L`). |
| `start()` / `stop()` | `void` | — | Idempotently starts or pauses interval accumulation. |
| `reset()` / `restart()` | `void` | — | Resets elapsed time to zero (and restarts immediately for `restart()`). |
| `is_running()` | `bool` | — | Reports whether the stopwatch is currently running. |
| `elapsed()` / `elapsed_nanos()` / `elapsed_millis()` | `Duration` / `int64` / `int64` | — | Reads cumulative elapsed time without stopping the timer. |

## Constructors & Static Methods

```solix
public Stopwatch();
public static Stopwatch start_new();
public static void sleep(int64 milliseconds);
```

Calling `new Stopwatch()` creates a stopped timer with `start_nanos = 0L`, `accumulated_nanos = 0L`, and `running_flag = false`. For immediate timing, the static factory `Stopwatch::start_new()` allocates a `Stopwatch`, invokes `start()`, and returns the running instance.

`Stopwatch` also hosts the static thread-pause utility `Stopwatch::sleep(int64 milliseconds)`. When `milliseconds > 0L`, it calls `Stopwatch::native_sleep_millis(milliseconds)` to block the calling thread for at least the requested millisecond count; zero or negative arguments are treated as a no-op and return immediately without entering native code.

## Timer Lifecycle & Elapsed Queries

```solix
public void start();
public void stop();
public void reset();
public void restart();
public bool is_running();
public Duration elapsed();
public int64 elapsed_nanos();
public int64 elapsed_millis();
```

State transitions on a `Stopwatch` are idempotent and non-throwing. Calling `start()` when `running_flag` is `false` records `Stopwatch::native_steady_nanos()` into `start_nanos` and sets `running_flag` to `true`; calling `start()` while already running has no effect, preserving the active interval. Calling `stop()` when `running_flag` is `true` samples `native_steady_nanos()`, adds `now_nanos - start_nanos` to `accumulated_nanos`, and sets `running_flag` to `false`; calling `stop()` while already stopped is a no-op.

Calling `reset()` clears `accumulated_nanos` and `start_nanos` to `0L` and sets `running_flag` to `false`. Calling `restart()` executes `reset()` followed immediately by `start()`, beginning a fresh measurement from zero. The current running state can be queried at any time with `is_running()`.

To read the total elapsed time without stopping the timer, `elapsed()` starts from `accumulated_nanos` and, if `running_flag` is `true`, adds `Stopwatch::native_steady_nanos() - start_nanos`, returning the sum as a [`Duration`](duration.md). `elapsed_nanos()` and `elapsed_millis()` delegate to `elapsed().to_nanoseconds()` and `elapsed().to_milliseconds()`, respectively.

## Usage Example

```solix
package time_stopwatch_demo;

import solix.time.Stopwatch;
import solix.time.Duration;
import solix.io.Console;

public class Main {
    public static int32 main() {
        Stopwatch timer = Stopwatch::start_new();
        Stopwatch::sleep(20L);
        timer.stop();

        Duration first_leg = timer.elapsed();
        timer.start();
        Stopwatch::sleep(15L);
        timer.stop();

        Console::println("First leg (ms): " + first_leg.to_milliseconds());
        Console::println("Total (ms):     " + timer.elapsed_millis());
        Console::println("Running:        " + timer.is_running());
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Time Index](README.md) — Parent `solix.time` category overview indexing all clock, duration, and timer types.
- [Duration](duration.md) — Defines the `Duration` type returned by `Stopwatch::elapsed()`.
- [Instant](instant.md) — Documents the monotonic `time_native_steady_nanos` clock shared with `Stopwatch`.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents `SolixCValue` marshaling and `solix_register_natives` binding `Stopwatch::native_steady_nanos` and `Stopwatch::native_sleep_millis`.

### Used By / Referenced From
- [Time Index](README.md) — Indexes `Stopwatch` as the mutable elapsed-timer and sleep specification for `solix.time`.
