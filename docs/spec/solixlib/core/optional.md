# `solix.core` — Optional

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Optional.slx`](../../../../../libraries/solixlib/src/core/Optional.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Null-safe `Optional<ItemType>` container.

> [!NOTE]
> **Package:** `package solix.core;` | **Declarations:** class `Optional<T>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `static Optional<T> of(T value)`
- `static Optional<T> empty()`
- `static Optional<T> of_nullable(T value)`
- `bool is_present()`
- `bool is_empty()`
- `bool has_value()`
- `T get()`
- `T value()`
- `T or_else(T fallback)`
- `T or_else_get(T(*)`
- `void if_present(void(*)`
- `Optional<T> filter(bool(*)`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Core Index](README.md) — Parent module category.
