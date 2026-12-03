# Package Version Solver (`ModuleSolver`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/solver.rs`](../../../../../crates/solix-common/src/solver.rs), [`crates/solix-toolchain/src/solver.rs`](../../../../../crates/solix-toolchain/src/solver.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies SemVer `Major.Medium.Minor` compatibility rules and the pluggable `ModuleSolver` trait implemented by `ClientModuleSolver` and `InMemoryModuleSolver`.

> [!IMPORTANT]
> Candidate `Major.Medium.Minor` matches minimum requirement `(maj, med, min)` iff `cand.major == req.major` and `(cand.medium, cand.minor) >= (req.medium, req.minor)`. Multiple incompatible versions remain isolated side-by-side in `~/.solix/packages/<name>-<profile>@<version>/`.

## Solver Implementations
* **`ClientModuleSolver` (`solix-toolchain`):** Scans `~/.solix/packages/`, inspects `.slxp` manifests, validates checksums, and loads dependency `.slxb` containers with cache reuse.
* **`InMemoryModuleSolver` (`solix-common`):** Hermetic in-memory solver used for compiler tests and isolated diagnostics.

---

## References

### Uses / Redirects To
- [Dependency System Index](README.md) — Parent dependency group.
- [Package Store](../../toolchain/store/package_store.md) — Store directory hierarchy resolved by `ClientModuleSolver`.
- [Checksum Verification](checksum_verification.md) — Digest enforcement during resolution.

### Used By / Referenced From
- [Dependency System Index](README.md) — Parent group.
- [Dependency Resolution Phase](../pipeline/dependency_resolution.md) — Compiler Phase 1 caller.
- [Extern Import Statement](../../language/statements/declarations/extern_import.md) — External library resolution.
