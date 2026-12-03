# `solix.system` — Environment

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/Environment.slx`](../../../../../libraries/solixlib/src/system/Environment.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Environment variables, working dir, CLI args & OS metadata.

> [!NOTE]
> **Package:** `package solix.system;` | **Declarations:** class `Environment`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static String get_env(String key_name)`
- `static String get_env(string key_name)`
- `static String get_environment_variable(String key_name)`
- `static String get_environment_variable(string key_name)`
- `static bool has_environment_variable(String key_name)`
- `static bool has_environment_variable(string key_name)`
- `static void set_env(String key_name, String variable_value)`
- `static void set_env(string key_name, string variable_value)`
- `static void set_environment_variable(String key_name, String variable_value)`
- `static void set_environment_variable(string key_name, string variable_value)`
- `static HashMap<String, String> get_all_env()`
- `static List<String> get_command_line_args()`
- `static List<String> get_args()`
- `static String os_name()`
- `static String os_version()`
- `static bool is_windows()`
- `static bool is_linux()`
- `static bool is_macos()`
- `static int32 processor_count()`
- `static int64 process_id()`
- `static void exit_process(int32 exit_code)`
- `static String get_current_directory()`
- `static String get_temp_directory()`
- `static bool is_slxpac()`
- `static bool is_container_slxpac()`
- `static bool is_container_slxarc()`
- `static String get_container_kind()`

---

## References

### Uses / Redirects To
- [System Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [System Index](README.md) — Parent module category.
