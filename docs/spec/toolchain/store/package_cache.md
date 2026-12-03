# Extracted Archive & Native Build Caches

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/cache.rs, crates/solix-toolchain/src/cache.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Maintains `InMemoryPackageCache`, `FilesystemPackageCache`, and `NoopPackageCache` keyed by SHA-256 content digests (`~/.solix/cache/`), avoiding repeated ZIP extraction and recompilation.

## Store Contract
* Maintains `InMemoryPackageCache`, `FilesystemPackageCache`, and `NoopPackageCache` keyed by SHA-256 content digests (`~/.solix/cache/`), avoiding repeated ZIP extraction and recompilation.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent store group.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Digest enforcement rules.

### Used By / Referenced From
- [Package Store Index](README.md) — Parent store group.
