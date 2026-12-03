# `solix.io` — Path

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Path.slx`](../../../../../libraries/solixlib/src/io/Path.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Cross-platform path join, normalize, stem & extension utilities.

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `Path`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `String value()`
- `String to_string()`
- `bool is_empty()`
- `Path parent()`
- `Path filename()`
- `String extension()`
- `String filename_without_extension()`
- `bool is_absolute_path()`
- `bool is_resource()`
- `Path normalized()`
- `bool equals(Path other_path)`
- `static String combine(String first_path, String second_path)`
- `static String combine(string first_path, string second_path)`
- `static String get_directory_name(String target_path)`
- `static String get_file_name(String target_path)`
- `static String get_extension(String target_path)`
- `static String get_file_name_without_extension(String target_path)`
- `static bool is_absolute(String target_path)`
- `static String get_temp_path()`
- `static String normalize(String target_path)`
- `static bool is_resource_path(String target_path)`
- `static String to_resource_path(String relative_path)`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
