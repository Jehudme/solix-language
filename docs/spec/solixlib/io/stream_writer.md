# `solix.io` — Stream Writer

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/StreamWriter.slx`](../../../../../libraries/solixlib/src/io/StreamWriter.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Text writer over `IStream`.

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `StreamWriter`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `void write(string text)`
- `void write(String text)`
- `void write_line(string text)`
- `void write_line(String text)`
- `void write_line()`
- `void flush()`
- `void close()`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
