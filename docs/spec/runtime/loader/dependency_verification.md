# Load-Time Dependency & Native Verification

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/context.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Validates external `<pkg>#<sha256_16>` binary hashes and host native library SHA-256 digests against `native_library_checksums` (`R0023`, `R0025`). `--no-verify` (`verify_checksums = false`) registers unhashed aliases for debugging.

## Loader Contract
* Validates external `<pkg>#<sha256_16>` binary hashes and host native library SHA-256 digests against `native_library_checksums` (`R0023`, `R0025`). `--no-verify` (`verify_checksums = false`) registers unhashed aliases for debugging.

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Parent loader group.
- [Runtime Traps](../errors/runtime_traps.md) — `R0008`, `R0013`, `R0020`, `R0023`–`R0025`.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Compile-time hash publisher.

### Used By / Referenced From
- [Loader Index](README.md) — Parent loader group.
