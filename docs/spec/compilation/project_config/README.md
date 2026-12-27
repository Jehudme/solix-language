# Project Configuration Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-common/src/diagnostics/manifest.rs`](../../../../crates/solix-common/src/diagnostics/manifest.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Project Configuration category defines how Solix discovers, parses, validates, and resolves project manifests into deterministic compiler settings before any source file is lexed or bound. Implemented in `solix-common`, this layer establishes the canonical `manifest.yaml` contract (`ProjectManifest`), enforces strict schema validation with `#[serde(deny_unknown_fields)]`, and translates high-level user preferences into an explicit `ResolvedProfile` consumed by `CompilationOptions` and `ProjectBuilder`.

Every build configuration in Solix is organized around self-contained named profiles (`release`, `debug`, `test`, or custom profile names) that resolve independently without cross-profile inheritance. Within each profile, [Target Kinds](target_kinds.md) determine whether the compiler produces a pruned standalone `executable` or an API-preserving `library`, while [Optimization Presets](optimization_presets.md) map `optimization_level` (`0..=3`) onto deterministic defaults for inlining, debug symbols, static linking, disassembly emission, JIT mode, and checksum verification (validating decoded `bin/*.slxb` binaries before native library checksum checks and caching extracted `.slxb` bytes verbatim via `LoadedSlxp::raw_binary_bytes` so `content_sha256` remains identical across cache miss and cache hit).

> [!IMPORTANT]
> Transitive dependency exposure is also governed at the manifest boundary: [Visibility Rules](visibility_rules.md) isolate `private` dependencies from downstream consumers and prevent private types from leaking into public library signatures (`E0327`, `E0328`). Schema, syntax, and I/O failures during manifest loading are reported through [Manifest Errors](manifest_errors.md) (`E0401`–`E0405`).

## Specifications

| Spec | Scope |
| :--- | :--- |
| [Manifest Schema](manifest_schema.md) | Top-level YAML 1.2 structure, `configuration:`, `vars:`, `profiles:`, `natives:`, `native_library_checksums:`, and hooks |
| [Build Profiles](profiles.md) | Self-contained `release`, `debug`, `test`, and custom profiles via `ResolvedProfile` |
| [Target Kinds](target_kinds.md) | `executable` vs `library` derivation defaults for `embed_ast` and `strip_dead_code` |
| [Optimization Presets](optimization_presets.md) | `optimization_level` (`0..=3`) derivation matrix and explicit profile overrides |
| [Visibility Rules](visibility_rules.md) | `private` vs `public` transitive export boundaries and leak prevention (`E0327`, `E0328`) |
| [Manifest Errors](manifest_errors.md) | `E0401`–`E0405` `ManifestError` variants, breadcrumb enrichment, and remediation |

---

## References

### Uses / Redirects To
- [Project Manifest Schema (`manifest.yaml`)](manifest_schema.md) — Defines the canonical YAML 1.2 structure parsed into `ProjectManifest` (`configuration:`, `profiles:`, `native_library_checksums:`, `natives:`, hooks, and package metadata).
- [Self-Contained Build Profiles](profiles.md) — Specifies how named profiles (`release`, `debug`, `test`, or custom profiles) configure independent sources, dependencies, native targets, hooks, and optimization flags without inheritance.
- [Compilation Target Kinds (`executable` vs `library`)](target_kinds.md) — Controls whether compilation preserves full exported API metadata (`library`) or prunes unreachable declarations (`executable`) via `TargetKind`.
- [Optimization Level Presets (`0..=3`)](optimization_presets.md) — Maps `optimization_level` (`0..=3`) onto deterministic compiler and runtime defaults inside `ResolvedProfile::apply_optimization_defaults`.
- [Dependency Transitive Visibility (`private` vs `public`)](visibility_rules.md) — Governs whether a package's dependencies become importable by downstream consumers and prevents private-type leakage in exported signatures (`E0327`, `E0328`).
- [Manifest Validation Errors (`E0401`–`E0405`)](manifest_errors.md) — Documents all `ManifestError` variants, YAML breadcrumb path extraction, and `miette` source snippet rendering.

### Used By / Referenced From
- [Compilation Index](../README.md) — Parent compilation domain indexing project configuration as the entry specification group.
- [Package Statement](../../language/statements/declarations/package.md) — References project manifest configuration for root package ownership validation.
- [Import Statement](../../language/statements/declarations/import.md) — Relies on manifest dependency visibility rules to enforce import accessibility.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Reads `manifest.yaml` and resolves the target profile to orchestrate `.slxp` builds.
- [Toolchain Init Command](../../toolchain/commands/init.md) — Scaffolds a starter `manifest.yaml` conforming to this schema.
- [LSP Workspace](../../toolchain/services/lsp/protocol_and_workspace.md) — Loads workspace `manifest.yaml` profiles to configure background diagnostics and dependency resolution.
- [DAP Launch](../../toolchain/services/dap/session_and_launch.md) — Resolves launch profiles and entrypoints from `manifest.yaml` when starting debug sessions.
