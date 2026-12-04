# Compression Codecs Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/compress/`](../../../../libraries/solixlib/src/compress/), [`libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.compress` package provides RFC-compliant lossless compression and decompression codecs for byte buffers and text strings through three static utility classes—[`Gzip`](gzip.md), [`Zlib`](zlib.md), and [`Deflate`](deflate.md)—alongside the package-scoped [`CompressionException`](gzip.md) class. All three codecs expose an identical static API (`compress`, `decompress`, `compress_string`, `decompress_to_string`), allowing applications to switch wire formats cleanly without changing call-site ergonomics.

Each codec delegates its core compression and decompression work via `private static native` methods into [`compress_bridge.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/compress_bridge.rs) inside [`__native_solixlib`](../packaging/native_companion.md), backed by the Rust `flate2` crate (`1.1.11`) configured with `Compression::default()`. While the underlying DEFLATE compression algorithm is shared across all three codecs, each wrapper applies distinct framing: [`Gzip`](gzip.md) emits and validates RFC 1952 headers and CRC-32/ISIZE trailers, [`Zlib`](zlib.md) emits and validates RFC 1950 2-byte `CMF`/`FLG` headers and Adler-32 checksum trailers, and [`Deflate`](deflate.md) reads and writes raw RFC 1951 DEFLATE streams with zero container framing.

Pure Solix wrapper methods normalize `null` byte-array inputs to empty `int8[0]` buffers and convert [`String`](../core/string.md) values to/from `int8[]` via `char[]` casts, while native callbacks allocate fresh guest `int8[]` arrays on the ARC-managed heap via `alloc_solix_bytes`. When `flate2` encounters truncated payloads, corrupted checksums, or mismatched framing headers during decompression, `compress_bridge.rs` invokes `set_native_error` with diagnostic code `[E0334]`, raising `RuntimeError::NativeFunctionError` (`R0015`).

> [!IMPORTANT]
> Framing formats are not interchangeable: passing raw DEFLATE bytes to `Gzip::decompress` or gzip bytes to `Zlib::decompress` fails validation in `flate2` and triggers an uncatchable `[E0334]` native error (`R0015`). See [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) for failure and recovery details.

## Module Types

| Spec | Wire Standard | Framing & Checksum | Description |
| :--- | :--- | :--- | :--- |
| [`gzip`](gzip.md) | RFC 1952 | 10-byte gzip header + CRC-32 & ISIZE trailer | `Gzip` static codec and `CompressionException` (`[E0334]`). |
| [`zlib`](zlib.md) | RFC 1950 | 2-byte `CMF`/`FLG` header + Adler-32 trailer | `Zlib` static codec (`[E0334]`). |
| [`deflate`](deflate.md) | RFC 1951 | Raw DEFLATE stream (no header or checksum) | `Deflate` static codec (`[E0334]`). |

---

## References

### Uses / Redirects To
- [`gzip`](gzip.md) — Specifies `Gzip` RFC 1952 compression/decompression and `CompressionException`.
- [`zlib`](zlib.md) — Specifies `Zlib` RFC 1950 compression/decompression.
- [`deflate`](deflate.md) — Specifies raw `Deflate` RFC 1951 compression/decompression.
- [Native Companion (`__native_solixlib`)](../packaging/native_companion.md) — Documents `compress_bridge.rs` symbol registration and `SolixVmContext` heap allocation.
- [Stdlib Errors (`E0330`–`E0334`)](../errors/stdlib_errors.md) — Documents `[E0334]` decompression stream failure semantics.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Integrates `solix.compress` as the standard compression domain within `solixlib`.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Summarizes the `solix.compress` native bridge boundary and codec offerings.
