# Dependency System Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/solver.rs`](../../../../../crates/solix-common/src/solver.rs), [`crates/solix-common/src/hash.rs`](../../../../../crates/solix-common/src/hash.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies dependency requirement strings, SemVer compatibility resolution (`ModuleSolver`), and SHA-256 package & native library verification.

## Dependency Components

| Component | Focus | Link |
| :--- | :--- | :--- |
| **Requirement Syntax** | Version constraints, `#profile`, `#sha256` digest pinning & `:public`/`:private` visibility | [requirement_syntax.md](requirement_syntax.md) |
| **Package Solver** | `ModuleSolver` trait, `ClientModuleSolver`, `InMemoryModuleSolver` & SemVer matching | [solver.md](solver.md) |
| **Checksum Verification** | SHA-256 `.slxp`/native digest authentication & `--no-verify` bypass | [checksum_verification.md](checksum_verification.md) |

---

## References

### Uses / Redirects To
- [Requirement Syntax](requirement_syntax.md) — Dependency specifier strings & YAML format.
- [Package Solver](solver.md) — SemVer solver implementations.
- [Checksum Verification](checksum_verification.md) — Cryptographic verification guarantees.

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain.
- [Dependency Resolution Phase](../pipeline/dependency_resolution.md) — Invokes solver during compilation.
- [Package Store Spec](../../toolchain/store/package_store.md) — Physical package layout searched by `ClientModuleSolver`.
