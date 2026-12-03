# `solix.core` — String

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/String.slx`](../../../../../libraries/solixlib/src/core/String.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Immutable UTF-8 `String` class & formatting API.

> [!NOTE]
> **Package:** `package solix.core;` | **Declarations:** class `String`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `int32 length()`
- `bool is_empty()`
- `bool is_blank()`
- `char char_at(int32 index)`
- `String substring(int32 start_index)`
- `String substring(int32 start_index, int32 count)`
- `String slice(int32 start_index, int32 end_index)`
- `String to_upper()`
- `String to_lower()`
- `String trim()`
- `String trim_start()`
- `String trim_end()`
- `bool starts_with(String prefix)`
- `bool starts_with(string prefix)`
- `bool ends_with(String suffix)`
- `bool ends_with(string suffix)`
- `bool contains(String needle)`
- `bool contains(string needle)`
- `int32 index_of(String needle)`
- `int32 index_of(string needle)`
- `int32 index_of(String needle, int32 start_index)`
- `int32 index_of(string needle, int32 start_index)`
- `int32 index_of(char needle)`
- `int32 index_of(char needle, int32 start_index)`
- `int32 last_index_of(char needle)`
- `int32 last_index_of(String needle)`
- `int32 last_index_of(string needle)`
- `int32 count(String needle)`

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Core Index](README.md) — Parent module category.
