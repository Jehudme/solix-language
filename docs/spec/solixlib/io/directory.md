# `solix.io` — Directory

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Directory.slx`](../../../../../libraries/solixlib/src/io/Directory.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Directory creation, listing & removal helpers.

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `Directory`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static bool exists(string directory_path)`
- `static bool exists(String directory_path)`
- `static void create_directory(string directory_path)`
- `static void create_directory(String directory_path)`
- `static void delete(string directory_path)`
- `static void delete(String directory_path)`
- `static void delete_with_recursive(String directory_path, bool recursive)`
- `static List<String> list_files(string directory_path)`
- `static List<String> list_files(String directory_path)`
- `static List<String> list_directories(string directory_path)`
- `static List<String> list_directories(String directory_path)`
- `static String get_current_directory()`
- `static void set_current_directory(string directory_path)`
- `static void set_current_directory(String directory_path)`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
