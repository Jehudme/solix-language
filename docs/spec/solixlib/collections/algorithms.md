# `solix.collections` — Algorithms

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Algorithms.slx`](../../../../../libraries/solixlib/src/collections/Algorithms.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Sorting, binary search & sequence algorithms.

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `Algorithms`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `static void sort_int32(List<int32> list)`
- `static void sort_int64(List<int64> list)`
- `static void sort_float64(List<float64> list)`
- `static int32 binary_search_int32(List<int32> list, int32 target_value)`
- `static int32 binary_search_int64(List<int64> list, int64 target_value)`

---

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Collections Index](README.md) — Parent module category.
