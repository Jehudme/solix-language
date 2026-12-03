# Dependency Resolution Phase (`DependencyResolutionPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/dependency.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Resolves declared package dependencies via `ModuleSolver`, enforces `private`/`public` `visible_packages` rules (`E0327`), rejects AST-less library `.slxb` dependencies (`E0325`), and loads pre-parsed dependency APIs (`SLXAST01`).

## Phase Contract
* Resolves declared package dependencies via `ModuleSolver`, enforces `private`/`public` `visible_packages` rules (`E0327`), rejects AST-less library `.slxb` dependencies (`E0325`), and loads pre-parsed dependency APIs (`SLXAST01`).

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Parent compiler pipeline.
- [Dependency Solver](../dependency_system/solver.md) — SemVer resolution engine.
- [SLXAST Metadata](../outputs/slxast_metadata.md) — Extracted library APIs.
- [Import Statement](../../language/statements/declarations/import.md) — Import bindings resolved.
- [Extern Import Statement](../../language/statements/declarations/extern_import.md) — Explicit external imports.
- [Binder Errors](../diagnostics/binder_errors.md) — `E0232`, `E0325`, `E0327` diagnostics.

### Used By / Referenced From
- [Pipeline Index](README.md) — Phase 1.
- [LSP Workspace](../../toolchain/services/lsp/workspace.md) — Uses resolved dependencies for IDE completion.
