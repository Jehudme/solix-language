# Local Package Registry Index (`registry.json`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/registry.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Tracks installed package/binary entries, versions, target kinds, profiles, timestamps, and digests under `~/.solix/registry.json` for fast `solix list` and exact `solix uninstall`.

## Store Contract
* Tracks installed package/binary entries, versions, target kinds, profiles, timestamps, and digests under `~/.solix/registry.json` for fast `solix list` and exact `solix uninstall`.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent store group.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Digest enforcement rules.

### Used By / Referenced From
- [Package Store Index](README.md) — Parent store group.
