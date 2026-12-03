# `solix.io` — Memory Stream

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/io/MemoryStream.slx`](../../../../../libraries/solixlib/src/io/MemoryStream.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
In-memory byte buffer `MemoryStream`.

> [!NOTE]
> **Package:** `package solix.io;` | **Declarations:** class `MemoryStream`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `int32 read(int8[] destination_buffer, int32 target_offset, int32 bytes_to_read)`
- `void write(int8[] source_buffer, int32 source_offset, int32 bytes_to_write)`
- `int32 read_byte()`
- `void write_byte(int32 byte_value)`
- `int64 seek(int64 byte_offset, SeekOrigin seek_origin)`
- `void flush()`
- `void close()`
- `int64 length()`
- `int64 position()`
- `int8[] to_array()`
- `bool can_read()`
- `bool can_write()`
- `bool can_seek()`

---

## References

### Uses / Redirects To
- [Io Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Io Index](README.md) — Parent module category.
