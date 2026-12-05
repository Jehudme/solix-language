# `solix.time` — Instant

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/Instant.slx`](../../../../libraries/solixlib/src/time/Instant.slx), [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

`Instant` (`package solix.time;`) represents a point on a monotonically non-decreasing steady clock stored as an `int64` nanosecond offset (`nanoseconds`) from a process-wide origin. Unlike [`DateTime`](date_time.md), which reflects the host wall clock and can jump backward or forward during NTP synchronization or manual clock changes, `Instant` is designed exclusively for measuring elapsed intervals, timeouts, and latencies reliably.

Under the hood, `Instant::now()` and `Instant::elapsed()` invoke `Instant::native_steady_nanos()`, which maps to `time_native_steady_nanos` in [`math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs). That native function initializes a single process-wide `LazyLock<std::time::Instant>` (`START_INSTANT`) on first call and returns `START_INSTANT.elapsed().as_nanos() as i64`, ensuring every `Instant` and [`Stopwatch`](stopwatch.md) sample within the VM shares the same monotonic baseline.

> [!NOTE]
> Because `Instant` timestamps are anchored to a process-local `START_INSTANT`, raw `to_nanoseconds()` values are only meaningful within the same VM process and should not be persisted across restarts or compared against Unix-epoch [`DateTime`](date_time.md) values. For details on native symbol registration, see [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md).

`Instant` implements `IStringable`, `IEquatable<Instant>`, `IComparable<Instant>`, and `ICloneable<Instant>` from [`solix.core`](../core/interfaces.md), providing full comparison operators, [`Duration`](duration.md) arithmetic, and diagnostic string formatting.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `nanoseconds` | `int64` | — | Process-relative monotonic nanosecond timestamp. |
| `Instant()` / `Instant(int64 nanos)` | `Instant` | — | Samples the steady clock or wraps an explicit nanosecond offset. |
| `Instant::now()` | `Instant` | — | Captures the current monotonic timestamp. |
| `elapsed()` / `elapsed_millis()` | `Duration` / `int64` | — | Measures time elapsed since this `Instant` as `Duration` or whole milliseconds. |
| `duration_since(Instant earlier_instant)` / `operator-(Instant)` | `Duration` | — | Computes signed interval `this - earlier_instant`. |
| `to_nanoseconds()` | `int64` | — | Returns raw process-relative `nanoseconds`. |
| `operator+(Duration)` / `operator-(Duration)` | `Instant` | — | Shifts `Instant` forward or backward by a `Duration` (`this` if `null`). |
| `equals(Instant)` / `operator==` / `operator!=` | `bool` | — | Compares `nanoseconds` equality (`false` for `null`). |
| `compare_to(Instant)` / `<` / `<=` / `>` / `>=` | `int32` / `bool` | — | Orders instants by `nanoseconds` (`null` sorts less than non-null). |
| `clone()` | `Instant` | — | Returns a copy with identical `nanoseconds`. |
| `to_string()` | `String` | — | Formats `"Instant(<nanoseconds> ns)"`. |

## Constructors & Static Factories

```solix
public int64 nanoseconds;

public Instant();
public Instant(int64 nanos);
public static Instant now();
```

`Instant` exposes a public `int64 nanoseconds` field and two constructors. The no-argument constructor `Instant()` samples `Instant::native_steady_nanos()` directly so `new Instant()` captures the current monotonic timestamp, while `Instant(int64 nanos)` constructs an instance from an explicit nanosecond offset. The static factory `Instant::now()` is equivalent to `new Instant()` and is the idiomatic entry point for capturing a timestamp.

## Elapsed Queries & Instant Arithmetic

```solix
public Duration elapsed();
public int64 elapsed_millis();
public Duration duration_since(Instant earlier_instant);
public int64 to_nanoseconds();
public Duration operator-(Instant earlier_instant);
public Instant operator+(Duration added_duration);
public Instant operator-(Duration subtracted_duration);
```

To measure time passed since a captured `Instant`, `elapsed()` samples `Instant::native_steady_nanos()` and returns `new Duration(current_nanos - this.nanoseconds)`, while `elapsed_millis()` returns `this.elapsed().to_milliseconds()` as an `int64`. To compute the signed interval between two captured timestamps, `duration_since(Instant earlier_instant)` (and `operator-(Instant earlier_instant)`) returns `new Duration(this.nanoseconds - earlier_instant.nanoseconds)`, or `new Duration(this.nanoseconds)` if `earlier_instant` is `null`.

Raw nanosecond access is provided by `to_nanoseconds()`, which returns `this.nanoseconds`. Shifting an `Instant` forward or backward by a [`Duration`](duration.md) uses `operator+(Duration added_duration)` and `operator-(Duration subtracted_duration)`, each returning `this` unchanged if the `Duration` operand is `null`.

## Equality, Comparison & Formatting

```solix
public bool equals(Instant other_instant);
public bool operator==(Instant other_instant);
public bool operator!=(Instant other_instant);
public int32 compare_to(Instant other_instant);
public bool operator<(Instant other_instant);
public bool operator<=(Instant other_instant);
public bool operator>(Instant other_instant);
public bool operator>=(Instant other_instant);
public Instant clone();
public String to_string();
```

`equals(Instant other_instant)` (along with `==` and `!=`) returns `false` when `other_instant` is `null` and otherwise compares `nanoseconds`. `compare_to(Instant other_instant)` (along with `<`, `<=`, `>`, and `>=`) treats `null` as less than any non-null `Instant` (returning `1`) and otherwise returns `-1`, `0`, or `1` by comparing `nanoseconds`. `clone()` returns `new Instant(this.nanoseconds)`, and `to_string()` formats `"Instant(" + String::from_int64(this.nanoseconds) + " ns)"`.

## Usage Example

```solix
package time_instant_demo;

import solix.time.Instant;
import solix.time.Duration;
import solix.time.Stopwatch;
import solix.io.Console;

public class Main {
    public static int32 main() {
        Instant start_point = Instant::now();
        Stopwatch::sleep(25L);
        Instant end_point = Instant::now();

        Duration measured_span = end_point - start_point;
        Console::println("Start: " + start_point.to_string());
        Console::println("Elapsed (ms): " + measured_span.to_milliseconds());
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Time Index](README.md) — Parent `solix.time` category overview indexing all clock, duration, and timer types.
- [Duration](duration.md) — Defines the `Duration` type returned by `elapsed()`, `duration_since()`, and `-`, and accepted by `+` and `-`.
- [Core Interfaces](../core/interfaces.md) — Defines `IStringable`, `IEquatable<T>`, `IComparable<T>`, and `ICloneable<T>` implemented by `Instant`.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents `SolixCValue` marshaling and `solix_register_natives` binding `Instant::native_steady_nanos`.

### Used By / Referenced From
- [Time Index](README.md) — Indexes `Instant` as the monotonic timestamp specification for `solix.time`.
- [DateTime](date_time.md) — Contrasts wall-clock `DateTime` semantics against monotonic `Instant` semantics.
- [Stopwatch](stopwatch.md) — Shares the underlying `time_native_steady_nanos` monotonic clock for accumulated elapsed timing.
