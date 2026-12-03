# `solix.core` — String Builder

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/StringBuilder.slx`](../../../../../libraries/solixlib/src/core/StringBuilder.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Mutable `StringBuilder` accumulator.

> [!NOTE]
> **Package:** `package solix.core;` | **Declarations:** class `StringBuilder`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `void ensure_capacity(int32 minimum_capacity)`
- `StringBuilder append(String text)`
- `StringBuilder append(string text)`
- `StringBuilder append(char[] characters)`
- `StringBuilder append_char(char character)`
- `StringBuilder append_int(int32 value)`
- `StringBuilder append_long(int64 value)`
- `StringBuilder append_double(float64 value)`
- `StringBuilder append_bool(bool value)`
- `StringBuilder append_line(String text)`
- `StringBuilder append_line(string text)`
- `StringBuilder append_line()`
- `StringBuilder insert(int32 index, String text)`
- `StringBuilder insert(int32 index, string text)`
- `StringBuilder delete_range(int32 start_index, int32 length_to_remove)`
- `StringBuilder remove(int32 start_index, int32 length_to_remove)`
- `StringBuilder replace(char old_character, char new_character)`
- `StringBuilder reverse()`
- `char char_at(int32 index)`
- `void set_char_at(int32 index, char character)`
- `int32 length()`
- `int32 capacity()`
- `void clear()`
- `char[] to_chars()`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Core Index](README.md) — Parent module category.
