# Time, Durations & Clocks Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/`](../../../../libraries/solixlib/src/time/), [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.time` package separates timekeeping into four distinct abstractions—calendar wall-clock timestamps ([`DateTime`](date_time.md)), signed nanosecond spans ([`Duration`](duration.md)), monotonic clock points ([`Instant`](instant.md)), and mutable elapsed-time accumulators ([`Stopwatch`](stopwatch.md))—so application code never conflates wall-clock adjustments with steady elapsed intervals. Calendar timestamps anchor to the Unix epoch in millisecond resolution for human-readable dates and ISO-8601 serialization, whereas monotonic clocks anchor to a process-local steady origin in nanosecond resolution so benchmarking, timeouts, and retry backoffs remain immune to NTP jumps or manual clock resets.

At the implementation boundary, [`Duration`](duration.md) executes entirely in pure Solix bytecode over a signed `int64` nanosecond count, while [`DateTime`](date_time.md), [`Instant`](instant.md), and [`Stopwatch`](stopwatch.md) delegate host clock queries, calendar decomposition, ISO-8601 formatting, and thread sleeping through `private static native` methods into [`libraries/solixlib/natives/solixlib_native/src/math_time.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/math_time.rs). All four classes are managed under Automatic Reference Counting (ARC) with value-like cloning and zero circular references, ensuring deterministic cleanup across scope exits.

> [!NOTE]
> For details on how `private static native` declarations bind at runtime via `solix_register_natives`, `SolixCValue`, and `SolixVmContext`, see [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md).

## Module Types

| Spec | Backing Source | Description |
| :--- | :--- | :--- |
| [DateTime](date_time.md) | [`DateTime.slx`](../../../../libraries/solixlib/src/time/DateTime.slx) | Wall-clock Unix-epoch millisecond timestamps, calendar field decomposition, duration arithmetic, and ISO-8601 formatting. |
| [Duration](duration.md) | [`Duration.slx`](../../../../libraries/solixlib/src/time/Duration.slx) | Pure Solix signed 64-bit nanosecond spans, unit factories and conversions, checked division, and operator overloads. |
| [Instant](instant.md) | [`Instant.slx`](../../../../libraries/solixlib/src/time/Instant.slx) | Monotonic steady-clock timestamps for non-decreasing elapsed-time measurement and instant arithmetic. |
| [Stopwatch](stopwatch.md) | [`Stopwatch.slx`](../../../../libraries/solixlib/src/time/Stopwatch.slx) | Mutable start/stop/reset/restart elapsed timer and thread sleep helper backed by the monotonic clock. |

---

## References

### Uses / Redirects To
- [DateTime](date_time.md) — Specifies wall-clock `DateTime` construction, calendar components, arithmetic, and ISO-8601 formatting.
- [Duration](duration.md) — Specifies signed nanosecond `Duration` spans, unit conversions, and arithmetic operators.
- [Instant](instant.md) — Specifies monotonic `Instant` timestamps, elapsed queries, and `Duration` offsets.
- [Stopwatch](stopwatch.md) — Specifies mutable `Stopwatch` timer controls and `Stopwatch::sleep`.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `solixlib_native` C-ABI boundary (`SolixCValue`, `SolixVmContext`, and `solix_register_natives`) backing `math_time.rs`.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent standard-library domain index routing `solix.time` documentation readers here.
- [DateTime](date_time.md) — Leaf specification referencing this category index for sibling clock and duration types.
- [Duration](duration.md) — Leaf specification referencing this category index for sibling clock and timestamp types.
- [Instant](instant.md) — Leaf specification referencing this category index for sibling duration and timer types.
- [Stopwatch](stopwatch.md) — Leaf specification referencing this category index for sibling monotonic and duration types.
