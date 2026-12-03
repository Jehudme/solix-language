# `solix.io` — Console

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/Console.slx`](../../../../../libraries/solixlib/src/io/Console.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Colored stdout/stderr & stdin line/char I/O (`Console`).

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `Console`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static void print(string text)`
- `static void print(String text)`
- `static void print(char[] text)`
- `static void print(int32 value)`
- `static void print(int64 value)`
- `static void print(float64 value)`
- `static void print(bool value)`
- `static void print(char character)`
- `static void print(IStringable item)`
- `static void println()`
- `static void println(string text)`
- `static void println(String text)`
- `static void println(char[] text)`
- `static void println(int32 value)`
- `static void println(int64 value)`
- `static void println(float64 value)`
- `static void println(bool value)`
- `static void println(char character)`
- `static void println(IStringable item)`
- `static void error(string message)`
- `static void error(String message)`
- `static void warning(string message)`
- `static void warning(String message)`
- `static void info(string message)`
- `static void info(String message)`
- `static void success(string message)`
- `static void success(String message)`
- `static String read_line()`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
- [Hello World Guide](../../../guide/03_hello_world.md) — Uses `Console::println`.
