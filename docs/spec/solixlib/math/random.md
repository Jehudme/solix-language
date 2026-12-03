# `solix.math` — Random

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/math/Random.slx`](../../../../../libraries/solixlib/src/math/Random.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Seeded deterministic `Random` number generator.

> [!NOTE]
> **Package:** `package solix.math;` | **Declarations:** class `Random`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `int64 next_int64()`
- `int32 next_int32()`
- `int32 next_int32(int32 upper_bound)`
- `int32 next_int32(int32 lower_bound, int32 upper_bound)`
- `int32 next_int()`
- `int32 next_int(int32 upper_bound)`
- `int32 next_int(int32 lower_bound, int32 upper_bound)`
- `float64 next_float64()`
- `float64 next_double()`
- `bool next_bool()`
- `void next_bytes(int8[] target_buffer)`

---

## References

### Uses / Redirects To
- [Math Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Math Index](README.md) — Parent module category.
