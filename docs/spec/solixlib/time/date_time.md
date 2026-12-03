# `solix.time` — Date Time

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/DateTime.slx`](../../../../../libraries/solixlib/src/time/DateTime.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
UTC/local calendar date-time formatting & arithmetic.

> [!NOTE]
> **Package:** `package solix.time;` | **Declarations:** class `DateTime`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static DateTime now()`
- `static DateTime now_local()`
- `static DateTime now_utc()`
- `static DateTime utc_now()`
- `static DateTime from_epoch_millis(int64 epoch_ms, bool is_utc)`
- `int64 epoch_millis()`
- `bool is_utc()`
- `int32 year()`
- `int32 month()`
- `int32 day()`
- `int32 hour()`
- `int32 minute()`
- `int32 second()`
- `int32 millisecond()`
- `DateTime add(Duration duration)`
- `DateTime subtract(Duration duration)`
- `Duration subtract(DateTime earlier_time)`
- `bool equals(DateTime other_time)`
- `int32 compare_to(DateTime other_time)`
- `DateTime clone()`
- `String to_iso_string()`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Time Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Time Index](README.md) — Parent module category.
