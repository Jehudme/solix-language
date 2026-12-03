# `solix.core` — Exceptions

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/core/Exceptions.slx`](../../../../../libraries/solixlib/src/core/Exceptions.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Base `Exception` and 24 concrete standard exception subclasses.

> [!NOTE]
> **Package:** `package solix.core;` | **Declarations:** class `Exception`, class `RuntimeException`, class `IllegalArgumentException`, class `ArgumentNullException`, class `ArgumentOutOfRangeException`, class `IndexOutOfBoundsException`, class `NullPointerException`, class `InvalidOperationException`, class `ArithmeticException`, class `FormatException`, class `NumberFormatException`, class `IOException`, class `FileNotFoundException`, class `EndOfStreamException`, class `DirectoryNotFoundException`, class `TimeoutException`, class `KeyNotFoundException`, class `InvalidCastException`, class `UnsupportedOperationException`, class `NoSuchElementException`, class `SecurityException`, class `CryptoException`, class `ProcessException`, class `OutOfMemoryException`, class `AssertionError`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `string get_message()`
- `Exception get_cause()`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Core Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Core Index](README.md) — Parent module category.
