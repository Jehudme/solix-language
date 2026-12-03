# Local Package & Binary Store Layout

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-common/src/solver.rs, crates/solix-toolchain/src/solver.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Manages `~/.solix/packages/<name>-<profile>@<version>/` package installations and `~/.solix/bin/` standalone compiled `.slxb` executables, honoring `--pkg-dir`, `SOLIX_PKG_DIR`, and `SOLIX_HOME` resolution priority.

## Store Contract
* Manages `~/.solix/packages/<name>-<profile>@<version>/` package installations and `~/.solix/bin/` standalone compiled `.slxb` executables, honoring `--pkg-dir`, `SOLIX_PKG_DIR`, and `SOLIX_HOME` resolution priority.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent store group.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Digest enforcement rules.

### Used By / Referenced From
- [Package Store Index](README.md) — Parent store group.
