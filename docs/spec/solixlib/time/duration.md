# `solix.time` — Duration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/Duration.slx`](../../../../../libraries/solixlib/src/time/Duration.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Signed nanosecond/millisecond/second duration spans.

> [!NOTE]
> **Package:** `package solix.time;` | **Declarations:** class `Duration`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `static Duration from_nanos(int64 nanos)`
- `static Duration from_millis(int64 millis)`
- `static Duration from_seconds(int64 seconds)`
- `static Duration from_minutes(int64 minutes)`
- `static Duration from_hours(int64 hours)`
- `static Duration from_days(int64 days)`
- `static Duration zero()`
- `int64 to_nanoseconds()`
- `int64 to_milliseconds()`
- `int64 to_seconds()`
- `int64 to_minutes()`
- `int64 to_hours()`
- `int64 to_days()`
- `Duration add(Duration other_duration)`
- `Duration subtract(Duration other_duration)`
- `Duration multiply(int64 scale_factor)`
- `Duration divide(int64 divisor_factor)`
- `bool equals(Duration other_duration)`
- `int32 compare_to(Duration other_duration)`
- `Duration clone()`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Time Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Time Index](README.md) — Parent module category.
