# `solix.math` — Math

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/math/Math.slx`](../../../../../libraries/solixlib/src/math/Math.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Trigonometric, exponential, rounding & root operations (`Math::sqrt` JIT intrinsic).

> [!NOTE]
> **Package:** `package solix.math;` | **Declarations:** class `Math`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static int32 abs(int32 target_val)`
- `static int32 min(int32 first_val, int32 second_val)`
- `static int32 max(int32 first_val, int32 second_val)`
- `static int32 clamp(int32 target_val, int32 min_val, int32 max_val)`
- `static int32 sign(int32 target_val)`
- `static int32 copy_sign(int32 magnitude, int32 sign_source)`
- `static int64 abs(int64 target_val)`
- `static int64 min(int64 first_val, int64 second_val)`
- `static int64 max(int64 first_val, int64 second_val)`
- `static int64 clamp(int64 target_val, int64 min_val, int64 max_val)`
- `static int32 sign(int64 target_val)`
- `static int64 copy_sign(int64 magnitude, int64 sign_source)`
- `static float64 abs(float64 target_val)`
- `static float64 min(float64 first_val, float64 second_val)`
- `static float64 max(float64 first_val, float64 second_val)`
- `static float64 clamp(float64 target_val, float64 min_val, float64 max_val)`
- `static int32 sign(float64 target_val)`
- `static float64 copy_sign(float64 magnitude, float64 sign_source)`
- `static float64 sqrt(float64 input_val)`
- `static float64 cbrt(float64 input_val)`
- `static float64 hypot(float64 first_coord, float64 second_coord)`
- `static float64 pow(float64 base_val, float64 exponent_val)`
- `static float64 exp(float64 input_val)`
- `static float64 log(float64 input_val)`
- `static float64 log10(float64 input_val)`
- `static float64 log2(float64 input_val)`
- `static float64 sin(float64 angle_radians)`
- `static float64 cos(float64 angle_radians)`

---

## References

### Uses / Redirects To
- [Math Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [JIT Codegen](../../runtime/execution/jit/codegen.md) — `Math::sqrt` hardware intrinsic.

### Used By / Referenced From
- [Math Index](README.md) — Parent module category.
