# `solix.io` — Resource

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Resource.slx`](../../../../../libraries/solixlib/src/io/Resource.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Packaged `res://` asset loader with local filesystem fallback.

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `Resource`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static String get_resource_directory()`
- `static String get_path(string relative_path)`
- `static String get_path(String relative_path)`
- `static bool exists(string relative_path)`
- `static bool exists(String relative_path)`
- `static String read_all_text(string relative_path)`
- `static String read_all_text(String relative_path)`
- `static List<String> read_all_lines(string relative_path)`
- `static List<String> read_all_lines(String relative_path)`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [Resource Staging](../../compilation/bundling/resource_staging.md) — `res://` container bundling.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
