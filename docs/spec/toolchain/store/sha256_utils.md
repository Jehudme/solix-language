# Store & Registry SHA-256 Utilities

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/hash.rs`](../../../../crates/solix-common/src/hash.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The SHA-256 utility module provides self-contained, zero-dependency cryptographic hashing for verifying installed `.slxp` and `.slxarc` archives, standalone `.slxb` binaries, native shared libraries, and extraction cache freshness across the toolchain. Compiled with `#![forbid(unsafe_code)]`, it implements the complete FIPS 180-4 SHA-256 specification in pure safe Rust without pulling in external C bindings or third-party cryptography crates.

The module exposes both a stateful incremental accumulator (`Sha256Hasher`) and ergonomic one-shot helpers (`sha256_bytes`, `sha256_hex`, `sha256_file`, and `format_hex_digest`). Because package archives and native shared libraries can span multiple megabytes, `sha256_file` streams file contents through a fixed 64 KiB (`65536`-byte) stack buffer rather than loading entire artifacts into heap memory, keeping memory overhead constant regardless of package size.

> [!NOTE]
> Downstream dependency-graph verification rules—including lockfile digest pinning and compiler diagnostic triggers on checksum mismatch—are specified in [Checksum Verification](../../compilation/dependency_system/checksum_verification.md).

## FIPS 180-4 `Sha256Hasher` State Machine

`Sha256Hasher` maintains the standard 256-bit internal state (`[u32; 8]` initialized to `INITIAL_HASH_VALUES`, the first 32 bits of the fractional parts of the square roots of the first 8 primes `0x6a09_e667` through `0x5be0_cd19`), a 64-byte block staging buffer, the current buffer fill length, and a 64-bit `total_bytes` counter.

Callers feed arbitrary byte slices via `Sha256Hasher::update`. When buffered bytes plus incoming bytes reach 64 bytes, `process_block` expands the 512-bit big-endian block into a 64-word message schedule using the FIPS 180-4 `sigma0` and `sigma1` bitwise rotations and shifts, then executes 64 compression rounds using `ROUND_CONSTANTS` (the first 32 bits of the fractional parts of the cube roots of the first 64 primes `0x428a_2f98` through `0xc671_78f2`). Any trailing bytes shorter than 64 bytes remain in the staging buffer until subsequent `update` calls or finalization.

When `Sha256Hasher::finalize` is called, it computes the total bit length (`total_bytes.wrapping_mul(8)`), appends the mandatory `0x80` padding byte, and zero-pads to 56 bytes modulo 64. If the `0x80` byte pushes `buffer_length` past `56`, the current 64-byte block is zero-filled and compressed first, followed by a second block zero-filled through byte `56`. The 64-bit big-endian bit length is written into bytes `56..64`, the final block is compressed, and the eight 32-bit state words are serialized in big-endian byte order into `[u8; 32]`.

## Public Hashing & Formatting Helpers

To serve both binary-level integrity checks and JSON manifest serialization in [`registry.json`](registry.md) and [Extracted Archive & Native Build Caches](package_cache.md), `crates/solix-common/src/hash.rs` provides four public functions:

- **`sha256_bytes(data: &[u8]) -> [u8; 32]`:** Computes a raw 32-byte digest for in-memory buffers such as `BinaryProgram` payloads or path discriminator strings.
- **`sha256_hex(data: &[u8]) -> String`:** Computes the digest of an in-memory slice and formats it via `Sha256Hasher::finalize_hex` as a canonical 64-character lowercase hexadecimal string.
- **`sha256_file(file_path: impl AsRef<Path>) -> io::Result<String>`:** Opens the target file and streams chunks into a 64 KiB (`[0u8; 65536]`) buffer until EOF, returning the 64-character lowercase hexadecimal digest or an `io::Error` if opening or reading fails.
- **`format_hex_digest(digest: &[u8; 32]) -> String`:** Converts any 32-byte digest array into a pre-allocated 64-character lowercase hexadecimal `String` using nibble lookup against `b"0123456789abcdef"`.

> [!IMPORTANT]
> Canonical digests across `registry.json`, `CachedPackageMeta`, and `DependencyRequirement` are always 64-character lowercase hexadecimal strings; NIST test vectors for `""`, `"abc"`, and the 56-byte `"abcdbcdecdef..."` sequence are verified by unit tests in `hash.rs`.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent category overview for the local storage and verification subsystem.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Defines normative digest enforcement rules during dependency resolution and loading.

### Used By / Referenced From
- [Package Store Index](README.md) — Lists this specification as the cryptographic hashing foundation of the store subsystem.
- [Local Package & Binary Store Layout](package_store.md) — Uses `sha256_file` to verify extracted native shared libraries in `ClientModuleSolver`.
- [Extracted Archive & Native Build Caches](package_cache.md) — Uses `sha256_bytes`, `sha256_file`, and `format_hex_digest` for cache discriminators and `CachedPackageMeta` validation.
- [Local Package Registry Index (`registry.json`)](registry.md) — Uses `sha256_file` and `sha256_hex` when backfilling unlisted store directories into `registry.json`.
