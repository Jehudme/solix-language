# First-Run Bundled Standard Library Bootstrap

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/assets.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Automatically installs embedded bundled `solixlib` archives matching the running toolchain version into `~/.solix/packages/` on first CLI launch (or manually via `solix install --bundled --force`), upgrading stale versioned bundles automatically.

## Store Contract
* Automatically installs embedded bundled `solixlib` archives matching the running toolchain version into `~/.solix/packages/` on first CLI launch (or manually via `solix install --bundled --force`), upgrading stale versioned bundles automatically.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent store group.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Digest enforcement rules.

### Used By / Referenced From
- [Package Store Index](README.md) — Parent store group.
