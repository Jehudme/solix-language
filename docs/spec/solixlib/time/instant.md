# `solix.time` — Instant

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/time/Instant.slx`](../../../../../libraries/solixlib/src/time/Instant.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Monotonic clock timestamp for elapsed measurements.

> [!NOTE]
> **Package:** `package solix.time;` | **Declarations:** class `Instant`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static Instant now()`
- `Duration elapsed()`
- `int64 elapsed_millis()`
- `Duration duration_since(Instant earlier_instant)`
- `int64 to_nanoseconds()`
- `bool equals(Instant other_instant)`
- `int32 compare_to(Instant other_instant)`
- `Instant clone()`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Time Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Time Index](README.md) — Parent module category.
