# Local Package Store Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/`](../../../../crates/solix-toolchain/src/), [`crates/solix-common/src/`](../../../../crates/solix-common/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The local package store subsystem manages persistent on-disk storage under `~/.solix/` (or `$SOLIX_HOME`) for installed Solix library packages, standalone compiled executables, extracted native shared libraries, cryptographic content caches, and inventory metadata. Rather than scattering build artifacts across per-project directories or requiring network access during offline compilation, the toolchain centralizes all resolved dependencies in a deterministic, profile-aware directory hierarchy that both the compiler's [Dependency Solver](../../compilation/dependency_system/solver.md) and runtime dynamic library loaders query directly.

Every artifact entering the store passes through strict structural and cryptographic boundaries. Installed packages are isolated by name, build profile, and semantic version in the [Local Package & Binary Store Layout](package_store.md), while an atomic JSON inventory in [Local Package Registry Index (`registry.json`)](registry.md) tracks installed records and self-heals from on-disk directories if the manifest is missing or out of sync. To avoid repeatedly decompressing `.slxarc` or `.slxp` ZIP containers on every build, the [Extracted Archive & Native Build Caches](package_cache.md) validate archive size, modification timestamps, and FIPS 180-4 digests computed by the [Store & Registry SHA-256 Utilities](sha256_utils.md) before reusing cached `.slxb` bytecode and host-platform shared libraries.

## Store Components

| Component | Purpose | Backing Source |
| :--- | :--- | :--- |
| [Local Package & Binary Store Layout](package_store.md) | Governs `~/.solix/packages/<name>-<profile>@<version>/`, `~/.solix/bin/`, environment overrides, and ZIP-Slip extraction guards. | [`solver.rs`](../../../../crates/solix-common/src/solver.rs), [`pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs) |
| [Extracted Archive & Native Build Caches](package_cache.md) | Specifies `PackageCache`, `InMemoryPackageCache`, `FilesystemPackageCache`, `NoopPackageCache`, and `meta.json` sidecar validation. | [`cache.rs`](../../../../crates/solix-common/src/cache.rs), [`toolchain/cache.rs`](../../../../crates/solix-toolchain/src/cache.rs) |
| [Local Package Registry Index (`registry.json`)](registry.md) | Documents `PackageRegistry`, `PackageRecord`, atomic persistence, self-healing backfill, and `parse_package_spec`. | [`registry.rs`](../../../../crates/solix-toolchain/src/registry.rs) |
| [Store & Registry SHA-256 Utilities](sha256_utils.md) | Defines the dependency-free `#![forbid(unsafe_code)]` FIPS 180-4 `Sha256Hasher` and streaming `sha256_file` helpers. | [`hash.rs`](../../../../crates/solix-common/src/hash.rs) |
| [GitHub Package Resolution](github_resolution.md) | Resolves `github:<owner>/<repo>[@<version>]` release assets with source-build fallback and mirror overrides. | [`github.rs`](../../../../crates/solix-toolchain/src/github.rs) |
| [Lockfile Specification (`solix.lock`)](lockfile.md) | TOML v1 lockfile pinning resolved versions, sources, profiles, and SHA-256 digests. | [`project.rs`](../../../../crates/solix-common/src/project.rs) |

---

## References

### Uses / Redirects To
- [Local Package & Binary Store Layout](package_store.md) — Specifies directory resolution priority, profile-aware package folders, standalone binary storage, and ZIP-Slip path sanitization.
- [Extracted Archive & Native Build Caches](package_cache.md) — Defines the `PackageCache` trait, cache directory resolution, and `CachedPackageMeta` fast-path invalidation rules.
- [Local Package Registry Index (`registry.json`)](registry.md) — Details the JSON schema, atomic write protocol, profile fallback ranking, and directory self-healing logic.
- [Store & Registry SHA-256 Utilities](sha256_utils.md) — Specifies the streaming FIPS 180-4 SHA-256 implementation used across store verification and cache keying.
- [Dependency Solver](../../compilation/dependency_system/solver.md) — Consumes the local store layout and `ClientModuleSolver` to resolve compile-time package dependencies.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Aggregates the store subsystem alongside CLI commands, tools, and IDE protocol services.
- [Toolchain Architecture](../../../architecture/toolchain.md) — Integrates the local package store into the end-to-end toolchain architecture monograph.
- [Commands Index](../commands/README.md) — Uses the store, registry, and caches during `install`, `uninstall`, `export`, `list`, and `clean` operations.
- [Dependency Solver](../../compilation/dependency_system/solver.md) — Scans installed packages under `~/.solix/packages/` during dependency resolution.
