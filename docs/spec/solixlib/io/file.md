# `solix.io` — File

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/File.slx`](../../../../../libraries/solixlib/src/io/File.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Static file read/write helpers (`E0330` on read-only `mount://`).

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `File`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static bool is_mount_path(String file_path)`
- `static String resolve_mount_path(String file_path, bool is_write_operation)`
- `static bool exists(string file_path)`
- `static bool exists(String file_path)`
- `static bool exists(String file_path, bool is_resource)`
- `static String read_all_text(string file_path)`
- `static String read_all_text(String file_path)`
- `static String read_all_text(String file_path, bool is_resource)`
- `static int8[] read_all_bytes(string file_path)`
- `static int8[] read_all_bytes(String file_path)`
- `static void write_all_text(string file_path, string file_contents)`
- `static void write_all_text(String file_path, String file_contents)`
- `static void append_all_text(string file_path, string file_contents)`
- `static void append_all_text(String file_path, String file_contents)`
- `static List<String> read_all_lines(string file_path)`
- `static List<String> read_all_lines(String file_path)`
- `static List<String> read_all_lines(String file_path, bool is_resource)`
- `static void delete(string file_path)`
- `static void delete(String file_path)`
- `static void copy(string source_path, string destination_path)`
- `static void copy(String source_path, String destination_path)`
- `static void move(string source_path, string destination_path)`
- `static void move(String source_path, String destination_path)`
- `static int64 get_size(string file_path)`
- `static int64 get_size(String file_path)`
- `static int64 get_last_modified_time(string file_path)`
- `static int64 get_last_modified_time(String file_path)`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [Stdlib Errors](../errors/stdlib_errors.md) — `E0330`–`E0334` structured error codes.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
