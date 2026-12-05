# `solix.time` — Duration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/Duration.slx`](../../../../libraries/solixlib/src/time/Duration.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`Duration` (`package solix.time;`) represents a signed span of time stored at nanosecond resolution in a single `int64` field (`nanoseconds`). It serves as the common interval currency across `solix.time`: [`Instant::elapsed()`](instant.md) and [`Stopwatch::elapsed()`](stopwatch.md) produce `Duration` values from monotonic clocks, while [`DateTime`](date_time.md) accepts `Duration` offsets for calendar shifting and yields `Duration` differences between two wall-clock timestamps.

Unlike the clock-reading types in `solix.time`, `Duration` is implemented entirely in pure Solix bytecode with zero `private static native` calls. All factory scaling, unit conversions, arithmetic operators, comparisons, and string formatting execute deterministically on the VM without crossing into `__native_solixlib`, and `Duration` implements `IStringable`, `IEquatable<Duration>`, `IComparable<Duration>`, and `ICloneable<Duration>` from [`solix.core`](../core/interfaces.md).

> [!IMPORTANT]
> `Duration::divide(int64 divisor_factor)` (and `operator/`) explicitly guards against both division by zero (`divisor_factor == 0L`) and signed 64-bit minimum overflow (`divisor_factor == -1L` when `nanoseconds == -9223372036854775808L`), throwing [`ArithmeticException`](../core/exceptions.md) in both cases.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `nanoseconds` | `int64` | — | Underlying signed nanosecond span. |
| `Duration()` / `Duration(int64 nanos)` | `Duration` | — | Constructs a zero or nanosecond-initialized `Duration`. |
| `Duration::zero()` / `from_nanos` / `from_millis` / `from_seconds` / `from_minutes` / `from_hours` / `from_days` | `Duration` | — | Static factories constructing a `Duration` from the named time unit. |
| `to_nanoseconds()` / `to_milliseconds()` / `to_seconds()` / `to_minutes()` / `to_hours()` / `to_days()` | `int64` | — | Converts the span into whole units (truncating toward zero). |
| `add(Duration)` / `operator+(Duration)` | `Duration` | — | Sums two durations (returns `this` if operand is `null`). |
| `subtract(Duration)` / `operator-(Duration)` | `Duration` | — | Subtracts two durations (returns `this` if operand is `null`). |
| `multiply(int64 scale_factor)` / `operator*(int64)` | `Duration` | — | Scales `nanoseconds` by `scale_factor`. |
| `divide(int64 divisor_factor)` / `operator/(int64)` | `Duration` | `ArithmeticException` | Divides `nanoseconds` by `divisor_factor` (guards `/ 0` and `i64::MIN / -1`). |
| `equals(Duration)` / `operator==` / `operator!=` | `bool` | — | Compares `nanoseconds` equality (`false` for `null`). |
| `compare_to(Duration)` / `<` / `<=` / `>` / `>=` | `int32` / `bool` | — | Orders durations by `nanoseconds` (`null` sorts less than non-null). |
| `clone()` | `Duration` | — | Returns a copy with identical `nanoseconds`. |
| `to_string()` | `String` | — | Formats `<seconds>.<9-digit-nanos>s` (handling negative sub-second spans). |

## Constructors & Static Factories

```solix
public int64 nanoseconds;

public Duration();
public Duration(int64 nanos);
public static Duration zero();
public static Duration from_nanos(int64 nanos);
public static Duration from_millis(int64 millis);
public static Duration from_seconds(int64 seconds);
public static Duration from_minutes(int64 minutes);
public static Duration from_hours(int64 hours);
public static Duration from_days(int64 days);
```

`Duration` exposes a public `int64 nanoseconds` field alongside two constructors: the no-argument `Duration()` constructor initializes `nanoseconds` to `0L`, and `Duration(int64 nanos)` initializes it to the supplied nanosecond count.

For readable unit construction, `Duration` provides seven static (`::`) factory methods: `Duration::zero()` returns a zero-nanosecond span; `Duration::from_nanos(int64 nanos)` wraps raw nanoseconds; `Duration::from_millis(int64 millis)` multiplies by `1_000_000L`; `Duration::from_seconds(int64 seconds)` multiplies by `1_000_000_000L`; `Duration::from_minutes(int64 minutes)` scales `minutes * 60L` seconds; `Duration::from_hours(int64 hours)` scales `hours * 60L` minutes; and `Duration::from_days(int64 days)` scales `days * 24L` hours.

## Unit Conversions

```solix
public int64 to_nanoseconds();
public int64 to_milliseconds();
public int64 to_seconds();
public int64 to_minutes();
public int64 to_hours();
public int64 to_days();
```

Six instance accessor methods convert `nanoseconds` into whole-unit counts using signed `int64` integer division (truncating toward zero): `to_nanoseconds()` returns `this.nanoseconds` directly, `to_milliseconds()` divides by `1_000_000L`, `to_seconds()` divides by `1_000_000_000L`, `to_minutes()` divides `to_seconds()` by `60L`, `to_hours()` divides `to_minutes()` by `60L`, and `to_days()` divides `to_hours()` by `24L`.

## Arithmetic, Comparison & Formatting

```solix
public Duration add(Duration other_duration);
public Duration subtract(Duration other_duration);
public Duration multiply(int64 scale_factor);
public Duration divide(int64 divisor_factor);
public Duration operator+(Duration other_duration);
public Duration operator-(Duration other_duration);
public Duration operator*(int64 scale_factor);
public Duration operator/(int64 divisor_factor);
public bool equals(Duration other_duration);
public bool operator==(Duration other_duration);
public bool operator!=(Duration other_duration);
public int32 compare_to(Duration other_duration);
public bool operator<(Duration other_duration);
public bool operator<=(Duration other_duration);
public bool operator>(Duration other_duration);
public bool operator>=(Duration other_duration);
public Duration clone();
public String to_string();
```

`Duration` provides both named arithmetic methods and matching operator overloads. `add(Duration other_duration)` (`operator+`) and `subtract(Duration other_duration)` (`operator-`) return a new `Duration` with summed or differenced `nanoseconds`, or return `this` unchanged if `other_duration` is `null`. Scaling via `multiply(int64 scale_factor)` (`operator*`) multiplies `nanoseconds` by `scale_factor`, while `divide(int64 divisor_factor)` (`operator/`) divides `nanoseconds` by `divisor_factor` after checking for zero and `i64::MIN / -1` overflow (throwing `ArithmeticException` on violation).

Value equality (`equals`, `operator==`, `operator!=`) returns `false` when `other_duration` is `null` and otherwise compares `nanoseconds`. Ordering (`compare_to`, `operator<`, `operator<=`, `operator>`, `operator>=`) returns `1` when `other_duration` is `null` and otherwise returns `-1`, `0`, or `1` by comparing `nanoseconds`. `clone()` returns `new Duration(this.nanoseconds)`.

Formatting via `to_string()` constructs `<seconds>.<9-digit-nanos>s` using a pre-sized [`StringBuilder`](../core/string_builder.md). When `nanoseconds` is negative and `to_seconds()` truncates to `0L` (such as `-500_000_000L`), `to_string()` explicitly prepends `'-'` before `0.` and pads the absolute remainder nanoseconds to nine digits so sub-second negative spans render accurately as `-0.500000000s`.

## Usage Example

```solix
package time_duration_demo;

import solix.time.Duration;
import solix.io.Console;

public class Main {
    public static int32 main() {
        Duration base_timeout = Duration::from_seconds(2L);
        Duration jitter_offset = Duration::from_millis(250L);
        Duration total_wait = (base_timeout + jitter_offset) * 2L;
        Duration half_wait = total_wait / 2L;

        Console::println("Total: " + total_wait.to_string());
        Console::println("Half (ms): " + half_wait.to_milliseconds());
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Time Index](README.md) — Parent `solix.time` category overview indexing all clock, duration, and timer types.
- [Core Interfaces](../core/interfaces.md) — Defines `IStringable`, `IEquatable<T>`, `IComparable<T>`, and `ICloneable<T>` implemented by `Duration`.
- [Core Exceptions](../core/exceptions.md) — Documents `ArithmeticException` thrown by `Duration::divide` on zero or `i64::MIN / -1` overflow.

### Used By / Referenced From
- [Time Index](README.md) — Indexes `Duration` as the signed nanosecond interval type for `solix.time`.
- [DateTime](date_time.md) — Uses `Duration` for calendar shifting (`add`, `subtract`, `+`, `-`) and timestamp differencing.
- [Instant](instant.md) — Returns `Duration` from `elapsed()`, `duration_since()`, and `-`, and accepts `Duration` in `+` and `-`.
- [Stopwatch](stopwatch.md) — Returns `Duration` from `Stopwatch::elapsed()`.
