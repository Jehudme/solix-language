# Store & Registry SHA-256 Utilities

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/hash.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Provides streaming SHA-256 hashing (`sha256_bytes`, `sha256_file`, `sha256_hex`) for verifying installed `.slxp` archives, native shared libraries, and cache freshness.

## Store Contract
* Provides streaming SHA-256 hashing (`sha256_bytes`, `sha256_file`, `sha256_hex`) for verifying installed `.slxp` archives, native shared libraries, and cache freshness.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent store group.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Digest enforcement rules.

### Used By / Referenced From
- [Package Store Index](README.md) — Parent store group.
