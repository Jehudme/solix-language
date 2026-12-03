# `solix.core` — Result

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Result.slx`](../../../../../libraries/solixlib/src/core/Result.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Typed `Result<ValueType, ErrorType>` outcome container.

> [!NOTE]
> **Package:** `package solix.core;` | **Declarations:** class `Result<T, E>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `static Result<T, E> ok(T value)`
- `static Result<T, E> err(E error)`
- `bool is_ok()`
- `bool is_err()`
- `T unwrap()`
- `E unwrap_err()`
- `T unwrap_or(T fallback)`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Core Index](README.md) — Parent module category.
