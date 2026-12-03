# Project Configuration Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies `manifest.yaml` syntax, build profiles, target kinds, optimization preset derivations, transitive dependency visibility, and manifest validation diagnostics.

## Specifications

| Spec | Scope |
| :--- | :--- |
| [Manifest Schema](manifest_schema.md) | Top-level YAML 1.2 structure, `configuration:`, `vars:`, `profiles:`, & hooks |
| [Build Profiles](profiles.md) | Self-contained `release`, `debug`, `test`, & custom profiles |
| [Target Kinds](target_kinds.md) | `executable` vs `library` derivation defaults |
| [Optimization Presets](optimization_presets.md) | `optimization_level 0..=3` derivation matrix |
| [Visibility Rules](visibility_rules.md) | `private` vs `public` transitive export boundaries (`E0327`, `E0328`) |
| [Manifest Errors](manifest_errors.md) | `E0401`–`E0405` validation diagnostics |

---

## References

### Uses / Redirects To
- [Project Manifest Schema (`manifest.yaml`)](manifest_schema.md) — Defines the canonical YAML 1.2 structure parsed into `ProjectManifest` (`configuration:`, `profiles:`, `native_library_checksums:`, `natives:`, hooks, and package metadata).
- [Self-Contained Build Profiles](profiles.md) — Specifies how named profiles (`release`, `debug`, `test`, or custom profiles) configure independent sources, dependencies, native targets, hooks, and optimization flags without inheritance.
- [Compilation Target Kinds (`executable` vs `library`)](target_kinds.md) — Controls whether compilation preserves full exported API metadata (`library`) or prunes unreachable declarations (`executable`) via `TargetKind`.
- [Optimization Level Presets (`0..=3`)](optimization_presets.md) — Maps `optimization_level` (`0..=3`) onto deterministic compiler & runtime defaults inside `ResolvedProfile::apply_optimization_defaults`.
- [Dependency Transitive Visibility (`private` vs `public`)](visibility_rules.md) — Governs whether a package's dependencies become importable by downstream consumers and prevents private-type leakage in exported signatures (`E0327`, `E0328`).
- [Manifest Errors](manifest_errors.md) — `E0401`–`E0405` validation diagnostics.

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain.
- [Package Statement](../../language/statements/declarations/package.md) — Root package ownership contract.
- [Import Statement](../../language/statements/declarations/import.md) — Import visibility enforcement.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Reads `manifest.yaml`.
- [Toolchain Init Command](../../toolchain/commands/init.md) — Generates starter `manifest.yaml`.
- [LSP Workspace](../../toolchain/services/lsp/workspace.md) — Loads workspace manifest.
- [DAP Launch](../../toolchain/services/dap/launch.md) — Resolves launch profiles.
