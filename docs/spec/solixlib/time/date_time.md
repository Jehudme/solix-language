# `solix.time` — DateTime

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/DateTime.slx`](../../../../libraries/solixlib/src/time/DateTime.slx), [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

`DateTime` (`package solix.time;`) represents a calendar wall-clock timestamp measured as signed milliseconds relative to the Unix epoch (`1970-01-01T00:00:00.000Z`), paired with decomposed Gregorian calendar fields (`year`, `month`, `day`, `hour`, `minute`, `second`, `millisecond`) and a `is_utc` flag. Unlike [`Instant`](instant.md) and [`Stopwatch`](stopwatch.md), which sample a process-local monotonic clock for elapsed intervals, `DateTime` reads the host wall clock (`std::time::SystemTime`) so applications can record external timestamps, format ISO-8601 strings, and compute calendar offsets using [`Duration`](duration.md).

Constructing a `DateTime` eagerly decomposes its `epoch_ms` value into seven `int32` calendar components by allocating a temporary `int64[7]` buffer and invoking either `DateTime::native_utc_parts` or `DateTime::native_local_parts` in [`math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs). Inside `solixlib_native`, `time_native_utc_parts` converts Unix-epoch milliseconds into civil date components via Euclidean division and the Hinnant civil-from-days algorithm, writing each component back into the guest array through `SolixVmContext::array_set_u64` after validating `SOLIX_VM_CONTEXT_MAGIC`.

> [!NOTE]
> For deterministic portability across host environments, `time_native_local_parts` in `math_time.rs` delegates directly to `time_native_utc_parts` rather than querying OS timezone databases. The `is_utc` flag still controls ISO-8601 formatting behavior (`to_iso_string()` emits a trailing `Z` via `native_iso8601` only when `is_utc` is `true`). For details on the `SolixVmContext` array callback and `alloc_solix_chars`, see [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md).

`DateTime` implements `IStringable`, `IEquatable<DateTime>`, `IComparable<DateTime>`, and `ICloneable<DateTime>` from [`solix.core`](../core/interfaces.md). Because instances hold only primitive fields and are never mutated after construction, `DateTime` values behave as immutable ARC-managed objects whose arithmetic and comparison methods operate cleanly without cycles or side effects.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `DateTime(int64 epoch_ms, bool is_utc)` | `DateTime` | — | Constructs a `DateTime` and eagerly decomposes calendar fields. |
| `DateTime::now()` / `now_local()` | `DateTime` | — | Samples the system wall clock with `is_utc == false`. |
| `DateTime::now_utc()` / `utc_now()` | `DateTime` | — | Samples the system wall clock with `is_utc == true`. |
| `DateTime::from_epoch_millis(int64 epoch_ms, bool is_utc)` | `DateTime` | — | Static factory forwarding to `new DateTime(epoch_ms, is_utc)`. |
| `epoch_millis()` / `is_utc()` | `int64` / `bool` | — | Returns signed Unix-epoch milliseconds or UTC mode flag. |
| `year()` / `month()` / `day()` / `hour()` / `minute()` / `second()` / `millisecond()` | `int32` | — | Returns cached Gregorian calendar components (`month` 1–12, `day` 1–31, etc.). |
| `add(Duration)` / `operator+(Duration)` | `DateTime` | — | Shifts timestamp forward by `duration.to_milliseconds()` (`this` if `null`). |
| `subtract(Duration)` / `operator-(Duration)` | `DateTime` | — | Shifts timestamp backward by `duration.to_milliseconds()` (`this` if `null`). |
| `subtract(DateTime)` / `operator-(DateTime)` | `Duration` | — | Computes elapsed `Duration` between two `DateTime` timestamps. |
| `equals(DateTime)` / `operator==` / `operator!=` | `bool` | — | Compares `epoch_millis()` equality (`false` for `null`). |
| `compare_to(DateTime)` / `<` / `<=` / `>` / `>=` | `int32` / `bool` | — | Orders timestamps by `epoch_millis()` (`null` sorts less than non-null). |
| `clone()` | `DateTime` | — | Returns a copy with identical `epoch_millis()` and `is_utc()`. |
| `to_iso_string()` / `to_string()` | `String` | — | Formats ISO-8601 (`YYYY-MM-DDTHH:MM:SS.mmm[Z]`). |

## Constructors & Static Factories

```solix
public DateTime(int64 epoch_ms, bool is_utc);
public static DateTime now();
public static DateTime now_local();
public static DateTime now_utc();
public static DateTime utc_now();
public static DateTime from_epoch_millis(int64 epoch_ms, bool is_utc);
```

Programs construct `DateTime` instances either from an explicit Unix-epoch millisecond offset or by sampling the host wall clock. Calling the public constructor `DateTime(int64 epoch_ms, bool is_utc)` stores `epoch_ms` and `is_utc`, allocates `new int64[7]`, populates the seven calendar fields through the native decomposition bridge, and caches them as private `int32` fields (`year_component` through `millisecond_component`) for constant-time accessor reads.

The static factory `DateTime::from_epoch_millis(int64 epoch_ms, bool is_utc)` forwards directly to `new DateTime(epoch_ms, is_utc)`. To read the current system wall clock, `DateTime::now()` and its alias `DateTime::now_local()` call `DateTime::native_system_millis()` and construct a `DateTime` with `is_utc` set to `false`, whereas `DateTime::now_utc()` and its alias `DateTime::utc_now()` construct a `DateTime` with `is_utc` set to `true`.

## Properties & Calendar Accessors

```solix
public int64 epoch_millis();
public bool is_utc();
public int32 year();
public int32 month();
public int32 day();
public int32 hour();
public int32 minute();
public int32 second();
public int32 millisecond();
```

Every `DateTime` exposes its raw epoch offset, timezone-mode flag, and decomposed calendar fields through zero-argument instance methods. Calling `epoch_millis()` returns the signed `int64` millisecond count since `1970-01-01T00:00:00.000Z`, and `is_utc()` returns the `bool` flag passed at construction.

The seven calendar component accessors return `int32` values computed during construction: `year()`, `month()` (`1`–`12`), `day()` (`1`–`31`), `hour()` (`0`–`23`), `minute()` (`0`–`59`), `second()` (`0`–`59`), and `millisecond()` (`0`–`999`). Because these fields are cached on the `DateTime` instance, repeated calls incur no native FFI overhead.

## Arithmetic, Comparison & Formatting

```solix
public DateTime add(Duration duration);
public DateTime subtract(Duration duration);
public Duration subtract(DateTime earlier_time);
public DateTime operator+(Duration duration);
public DateTime operator-(Duration duration);
public Duration operator-(DateTime earlier_time);
public bool equals(DateTime other_time);
public bool operator==(DateTime other_time);
public bool operator!=(DateTime other_time);
public int32 compare_to(DateTime other_time);
public bool operator<(DateTime other_time);
public bool operator<=(DateTime other_time);
public bool operator>(DateTime other_time);
public bool operator>=(DateTime other_time);
public DateTime clone();
public String to_iso_string();
public String to_string();
```

`DateTime` supports calendar shifting with [`Duration`](duration.md) and timestamp differencing via both named methods and overloaded operators. Calling `add(Duration duration)` or `operator+(Duration duration)` returns a new `DateTime` shifted forward by `duration.to_milliseconds()` while preserving `this.is_utc()`; if `duration` is `null`, it returns `this` unchanged. Symmetrically, `subtract(Duration duration)` and the `Duration` overload of `operator-` shift backward by `duration.to_milliseconds()`, returning `this` when `duration` is `null`. Subtracting another timestamp via `subtract(DateTime earlier_time)` or `operator-(DateTime earlier_time)` returns `Duration::from_millis(this.epoch_millis() - earlier_time.epoch_millis())`, or `Duration::from_millis(this.epoch_millis())` when `earlier_time` is `null`.

Equality and ordering compare `epoch_millis()` directly regardless of `is_utc()`. `equals(DateTime other_time)` (along with `==` and `!=`) returns `false` when `other_time` is `null` and `true` when both timestamps share the same `epoch_millis()`. `compare_to(DateTime other_time)` (along with `<`, `<=`, `>`, and `>=`) treats `null` as less than any non-null instance (returning `1`) and otherwise returns `-1`, `0`, or `1` by comparing `epoch_millis()`. `clone()` returns a fresh `DateTime` with identical `epoch_millis()` and `is_utc()`.

Formatting via `to_iso_string()` (and `to_string()`, which delegates to it) branches on `is_utc()`. When `is_utc()` is `true`, `DateTime` invokes `DateTime::native_iso8601(epoch_millis)` to format `YYYY-MM-DDTHH:MM:SS.mmmZ` in Rust and wrap the returned `char[]` in a [`String`](../core/string.md). When `is_utc()` is `false`, `DateTime` formats `YYYY-MM-DDTHH:MM:SS.mmm` in pure Solix using [`StringBuilder`](../core/string_builder.md) and zero-padding without a trailing `Z`.

## Native Bridge (`__native_solixlib`)

`DateTime` declares four `private static native` methods registered by `register_math_time_natives` in [`math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs): `native_system_millis`, `native_utc_parts`, `native_local_parts`, and `native_iso8601`. `time_native_system_millis` queries `SystemTime::now().duration_since(UNIX_EPOCH)` and falls back to `0` if the host clock precedes the Unix epoch. Both `time_native_utc_parts` and `time_native_iso8601` use Euclidean division (`div_euclid` / `rem_euclid`) so pre-1970 negative timestamps decompose accurately without truncation bugs.

## Usage Example

```solix
package time_datetime_demo;

import solix.time.DateTime;
import solix.time.Duration;
import solix.io.Console;

public class Main {
    public static int32 main() {
        DateTime epoch_start = DateTime::from_epoch_millis(0L, true);
        DateTime next_day = epoch_start + Duration::from_hours(24L);
        Duration span = next_day - epoch_start;

        Console::println("Start: " + epoch_start.to_iso_string());
        Console::println("Next:  " + next_day.to_iso_string());
        Console::println("Hours: " + span.to_hours());
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Time Index](README.md) — Parent `solix.time` category overview indexing all clock, duration, and timer types.
- [Duration](duration.md) — Defines the `Duration` type accepted by `DateTime::add` / `subtract` and returned by timestamp differencing.
- [Core Interfaces](../core/interfaces.md) — Defines `IStringable`, `IEquatable<T>`, `IComparable<T>`, and `ICloneable<T>` implemented by `DateTime`.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents `SolixCValue`, `SolixVmContext`, and `solix_register_natives` used by `math_time.rs`.

### Used By / Referenced From
- [Time Index](README.md) — Indexes `DateTime` as the wall-clock calendar timestamp specification for `solix.time`.
- [Instant](instant.md) — Contrasts monotonic `Instant` timestamps against wall-clock `DateTime` timestamps.
