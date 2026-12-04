# Cryptography & Text Encodings Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/crypto/`](../../../../libraries/solixlib/src/crypto/), [`libraries/solixlib/natives/solixlib_native/src/crypto.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/crypto.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.crypto` package provides cryptographic message digests, constant-time byte comparison, Base64 binary-to-text encoding, and hexadecimal byte codecs for Solix applications. All three utility classes—[`Hash`](hash.md), [`Base64`](base64.md), and [`Hex`](hex.md)—expose purely static (`::`) methods that accept raw `int8[]` byte buffers or [`String`](../core/string.md) / `string` text payloads without requiring object instantiation or mutable state.

Null-safety guards and `Hash::constant_time_equals` execute in pure Solix bytecode, while all digest compression loops and byte-to-character codecs delegate via `private static native` into `crypto.rs` inside [`__native_solixlib`](../packaging/native_companion.md). The Rust native module implements FIPS 180-4 SHA-256, RFC 3174 SHA-1, RFC 1321 MD5, standard RFC 4648 Base64, and lowercase hexadecimal encoding with zero external crate dependencies.

> [!WARNING]
> SHA-1 and MD5 are included in [`Hash`](hash.md) strictly for legacy protocol compatibility and non-security checksums. Use `Hash::sha256` or `Hash::sha256_hex` paired with `Hash::constant_time_equals` for integrity verification and security-sensitive digest comparisons.

## Module Types

| Spec | Focus | Reference |
| :--- | :--- | :--- |
| **Cryptographic Hashing** | SHA-256, SHA-1, and MD5 raw/hex digests plus `constant_time_equals`. | [`Hash`](hash.md) |
| **Base64 Codec** | Standard RFC 4648 Base64 encoding and decoding for bytes and UTF-8 strings. | [`Base64`](base64.md) |
| **Hexadecimal Codec** | Lowercase two-digit hexadecimal byte encoding and decoding. | [`Hex`](hex.md) |

---

## References

### Uses / Redirects To
- [`Hash`](hash.md) — Specifies SHA-256, SHA-1, MD5, and `constant_time_equals` methods and digest formats.
- [`Base64`](base64.md) — Specifies standard Base64 encoding and decoding methods for `int8[]` and `String`.
- [`Hex`](hex.md) — Specifies hexadecimal byte encoding and decoding methods.
- [Native Companion Library (`__native_solixlib`)](../packaging/native_companion.md) — Documents the `solixlib_native` C-ABI bridge and `crypto.rs` native registration.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Parent standard-library index routing `solix.crypto` readers to this category.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Architectural monograph summarizing `solix.crypto` within the standard library.
