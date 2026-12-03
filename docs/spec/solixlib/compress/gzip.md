# `solix.compress` — Gzip

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/compress/Gzip.slx`](../../../../../libraries/solixlib/src/compress/Gzip.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
`Gzip` compressor/decompressor & `CompressionException` (`E0334`).

> [!NOTE]
> **Package:** `package solix.compress;` | **Declarations:** class `CompressionException`, class `Gzip`
> **Implementation Boundary:** Native-backed via `private static native` -> `__native_solixlib` (`solixlib_native`).

## Exported Public Signatures (Excerpt)
- `static int8[] compress(int8[] uncompressed_data)`
- `static int8[] decompress(int8[] compressed_data)`
- `static int8[] compress_string(string text)`
- `static int8[] compress_string(String text)`
- `static String decompress_to_string(int8[] compressed_data)`

---

## References

### Uses / Redirects To
- [Compress Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.
- [Stdlib Errors](../errors/stdlib_errors.md) — `E0330`–`E0334` structured error codes.

### Used By / Referenced From
- [Compress Index](README.md) — Parent module category.
