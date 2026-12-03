# `solix.io` — Stream Reader

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/StreamReader.slx`](../../../../../libraries/solixlib/src/io/StreamReader.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Text reader over `IStream`.

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `StreamReader`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `int32 read()`
- `String read_line()`
- `String read_to_end()`
- `void close()`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
