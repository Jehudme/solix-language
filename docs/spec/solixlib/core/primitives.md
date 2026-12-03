# `solix.core` — Primitives

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Primitives.slx`](../../../../../libraries/solixlib/src/core/Primitives.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Static `Primitives` conversion & formatting helpers.

> [!NOTE]
> **Package:** `package solix.core;` | **Declarations:** class `Primitives`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static int32 count_leading_zeros32(int32 value)`
- `static int32 count_trailing_zeros32(int32 value)`
- `static int32 bit_count32(int32 value)`
- `static int32 reverse_bytes32(int32 value)`
- `static int32 rotate_left32(int32 value, int32 distance)`
- `static int32 rotate_right32(int32 value, int32 distance)`
- `static int32 highest_one_bit32(int32 value)`
- `static int32 lowest_one_bit32(int32 value)`
- `static bool is_power_of_two32(int32 value)`
- `static int32 next_power_of_two32(int32 value)`
- `static int32 count_leading_zeros64(int64 value)`
- `static int32 count_trailing_zeros64(int64 value)`
- `static int32 bit_count64(int64 value)`
- `static int64 reverse_bytes64(int64 value)`
- `static int64 rotate_left64(int64 value, int32 distance)`
- `static int64 rotate_right64(int64 value, int32 distance)`
- `static bool is_power_of_two64(int64 value)`
- `static bool is_nan(float64 value)`
- `static bool is_infinite(float64 value)`
- `static bool is_finite(float64 value)`
- `static float64 nan()`
- `static float64 pos_inf()`
- `static float64 neg_inf()`
- `static float64 min_double()`
- `static float64 max_double()`
- `static int32 float_to_raw_bits(float64 value)`
- `static float64 raw_bits_to_float(int32 bits)`
- `static int64 double_to_raw_bits(float64 value)`

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Core Index](README.md) — Parent module category.
