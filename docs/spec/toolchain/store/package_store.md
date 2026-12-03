# Local Package & Binary Store Layout

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/solver.rs`](../../../../crates/solix-common/src/solver.rs), [`crates/solix-toolchain/src/solver.rs`](../../../../crates/solix-toolchain/src/solver.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The local package and binary store provides the canonical on-disk filesystem layout for installed Solix library packages (`~/.solix/packages/<name>-<profile>@<version>/`) and standalone compiled `.slxb` executables (`~/.solix/bin/`). By isolating each installed library by package name, build profile (`release`, `debug`, or `test`), and semantic version (`Major.Medium.Minor`), the store allows debug, release, and test variants of the same dependency to coexist without overwriting one another.

Directory resolution honors a strict precedence chain across CLI flags and environment variables so CI pipelines, isolated test harnesses, and custom user installations can relocate the store cleanly. For package archives, `resolve_package_store_dir` checks an explicit `--pkg-dir` override first, then `SOLIX_PKG_DIR`, then `$SOLIX_HOME/packages`, then platform-specific home directories (`%USERPROFILE%\.solix\packages` or `%LOCALAPPDATA%\solix\packages` on Windows, `$HOME/.solix/packages` on Unix), and finally `.solix/packages` in the current working directory. Standalone executables follow a parallel chain in `resolve_bin_store_dir`, honoring `--pkg-dir` (mapping a trailing `packages` directory to its sibling `bin` folder), `SOLIX_BIN_DIR`, and `$SOLIX_HOME/bin`.

> [!IMPORTANT]
> Whenever the toolchain extracts a `.slxarc` or `.slxp` ZIP container into the store's native cache, every archive member path is validated by `validate_archive_relative_path` against ZIP-Slip traversal before any directory or file is created on disk.

## Store Directory Resolution & Layout

The package store root (`~/.solix/packages/` by default) houses one subdirectory per installed `(name, profile, version)` tuple alongside the [`registry.json`](registry.md) inventory file. Each package directory follows the canonical `<name>-<profile>@<version>` naming convention—for example, `solix-release@2.0.0` or `raylib-debug@5.5.0`—and contains the primary `.slxarc` (or `.slxb` / `.slxp`) container artifact. For compatibility with older installations, `ClientModuleSolver::scan_all_installed_candidates` also recognizes `<name>@<version>` (defaulting to the `release` profile) and nested `<name>/<version>/` directories, while skipping hidden dot-entries, `registry.json`, and `cache` directories.

When a caller requests a package without specifying an explicit profile suffix (`-debug`, `-release`, or `-test`), `ClientModuleSolver::scan_installed_versions` applies deterministic profile fallback in `release` -> `debug` -> `test` order. When multiple compatible versions or layouts exist at equal semantic version, `installed_profile_rank` breaks ties deterministically by preferring explicit `-release@` directories (rank `3`), followed by unqualified or legacy `<name>/<version>` directories (rank `2`), `-test@` directories (rank `1`), and `-debug@` directories (rank `0`).

Standalone executable binaries installed for direct CLI invocation reside separately under `~/.solix/bin/` (resolved by `resolve_bin_store_dir` in [`pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs)). If a caller supplies `--pkg-dir` pointing to a `.../packages` directory, `resolve_bin_store_dir` automatically resolves its sibling `.../bin` directory so custom store roots keep libraries and executables grouped under a shared parent.

## Archive Extraction & ZIP-Slip Guards

When `ClientModuleSolver::load_package_from_dir` resolves a `.slxarc` or `.slxp` package container and misses the [Extracted Archive & Native Build Caches](package_cache.md), it delegates extraction to `SlxpPackage::extract_and_load` in [`project.rs`](../../../../crates/solix-common/src/project.rs). Extracted native shared libraries (`.so`, `.dll`, or `.dylib`) and secondary `.slxb` bytecode modules are materialized under the native cache directory resolved by `resolve_native_cache_dir`, which maps `$SOLIX_HOME/packages` to `$SOLIX_HOME/cache/natives/<name>-<profile>@<version>/`.

> [!CAUTION]
> Malicious or corrupted `.slxarc` archives can attempt directory traversal (ZIP-Slip) to overwrite arbitrary host files outside the cache directory. All archive extraction paths are strictly rejected if they violate canonical relative path invariants.

Before any archive entry is read or written, `ZipArchive::validate_header_consistency` verifies ZIP header integrity and `validate_archive_relative_path` inspects every member path segment-by-segment. An entry path is immediately rejected with `EmissionError::ContainerSerializationFailed` if it is empty, begins with `/`, contains a backslash (`\`) or null byte (`\0`), contains any `..` parent-traversal segment, or contains a colon (`:`) indicative of a Windows drive prefix. Entries that normalize to an empty path after stripping `.` segments are likewise rejected, guaranteeing that all extracted files remain strictly confined within the target cache directory.

## Checksum & Host Compatibility Enforcement

During both cache-hit validation and fresh archive extraction, `ClientModuleSolver` enforces host platform compatibility and cryptographic integrity before returning a `SolvedPackage` to the [Dependency Solver](../../compilation/dependency_system/solver.md). If the archive's embedded manifest declares supported platforms, `validate_archive_host_compatibility` verifies that the host operating system and architecture are permitted.

When `verify_checksums` is enabled (the default on `ClientModuleSolver::new`), every discovered host native shared library is verified against `native_library_checksums` recorded in the archive manifest or primary `BinaryProgram` using streaming [Store & Registry SHA-256 Utilities](sha256_utils.md). Detailed digest verification rules across compilation and runtime loading are specified in [Checksum Verification](../../compilation/dependency_system/checksum_verification.md).

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent category overview indexing all local store, cache, registry, bootstrap, and hashing components.
- [Local Package Registry Index (`registry.json`)](registry.md) — Documents the `registry.json` manifest stored at the root of `~/.solix/packages/`.
- [Extracted Archive & Native Build Caches](package_cache.md) — Specifies the `~/.solix/cache/packages/` bytecode cache paired with native library extraction.
- [Store & Registry SHA-256 Utilities](sha256_utils.md) — Provides the `sha256_file` helper used to verify extracted native shared libraries.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Defines normative digest enforcement rules during dependency resolution and loading.
- [Dependency Solver](../../compilation/dependency_system/solver.md) — Consumes `SolvedPackage` payloads produced by `ClientModuleSolver`.

### Used By / Referenced From
- [Package Store Index](README.md) — Lists this specification as the primary contract for `~/.solix/packages/` and `~/.solix/bin/`.
- [First-Run Bundled Standard Library Bootstrap](bundled_bootstrap.md) — Installs embedded `solixlib` archives into the store directory resolved by `resolve_package_store_dir`.
- [Commands Index](../commands/README.md) — CLI package management commands (`install`, `uninstall`, `export`, `list`, `clean`) operate on the directories defined here.
