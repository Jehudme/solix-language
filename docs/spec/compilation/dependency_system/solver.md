# Package Version Solver (`ModuleSolver`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/solver.rs`](../../../../crates/solix-common/src/solver.rs), [`crates/solix-common/src/cache.rs`](../../../../crates/solix-common/src/cache.rs), [`crates/solix-toolchain/src/solver.rs`](../../../../crates/solix-toolchain/src/solver.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Solix package solver resolves `DependencyRequirement` specifications into concrete `SolvedPackage` payloads containing a primary `.slxb` `BinaryProgram`, optional secondary `.slxb` programs bundled inside an archive, and extracted host-platform native shared libraries. Rather than coupling the compiler directly to filesystem I/O, `solix-compilation` interacts exclusively through the pluggable `ModuleSolver` trait, allowing production builds to use the disk-backed `ClientModuleSolver` while compiler tests execute hermetically against `InMemoryModuleSolver`.

Version compatibility follows Solix's `Major.Medium.Minor` SemVer contract, where backward compatibility requires an exact `major` match and a `(medium, minor)` pair at or above the requested minimum. Installed packages are stored side-by-side in profile- and version-qualified directories under the [Package Store](../../toolchain/store/package_store.md), ensuring that incompatible major versions or distinct build profiles (`release`, `debug`, `test`) never overwrite one another.

During compilation, [Dependency Resolution Phase](../pipeline/dependency_resolution.md) drives the solver in breadth-first order across direct and transitive dependencies, enforcing cryptographic digest pins via [Checksum Verification](checksum_verification.md) and tracking unbroken `public` re-export chains. Both `InMemoryModuleSolver` and `ClientModuleSolver` implement deterministic candidate ordering so builds remain reproducible across hosts.

> [!IMPORTANT]
> A candidate `PackageVersion` (`cand`) satisfies a minimum requirement (`req`) if and only if `cand.major == req.major` and either `cand.medium > req.medium`, or `cand.medium == req.medium && cand.minor >= req.minor`. Multiple incompatible versions remain isolated side-by-side in `~/.solix/packages/<name>-<profile>@<version>/`.

## SemVer Compatibility Contract

`PackageVersion::is_compatible_with` evaluates compatibility between a candidate version and a required minimum version in constant time. Major versions represent breaking API boundaries and must match identically (`candidate.major == required.major`). Within the same major version, a candidate with a strictly lower `medium` component is rejected; if `candidate.medium == required.medium`, `candidate.minor` must be greater than or equal to `required.minor`; if `candidate.medium > required.medium`, any `minor` value is accepted.

When no installed candidate matches the package name (or requested profile), the solver returns `SolverError::PackageNotFound`. When candidates exist for the package name but none satisfy `is_compatible_with`, the solver returns `SolverError::NoCompatibleVersion` carrying both the required version and the list of available versions for diagnostic reporting.

## The `ModuleSolver` Trait and `SolvedPackage`

`ModuleSolver` exposes four methods: `resolve_compatible` (selects the highest compatible version), `resolve_latest` (selects the absolute highest installed version regardless of major version), `resolve_by_sha256` (selects a compatible candidate whose primary binary matches an explicit SHA-256 digest), and `list_packages` (returns a sorted list of top-level package names).

Notice an intentional invariant on `resolve_by_sha256`: if `expected_sha256` is empty, or if no compatible candidate matches `expected_sha256`, `resolve_by_sha256` falls back to `resolve_compatible(package_name, min_version)`. Returning the highest compatible candidate on a digest miss allows the caller—specifically [Dependency Resolution Phase](../pipeline/dependency_resolution.md)—to compare the pinned hash against the resolved artifact and emit a deterministic `E0291` checksum mismatch diagnostic rather than masking tampering as a missing package.

A successful resolution yields a `SolvedPackage` containing the canonical `name`, exact `version`, primary `program` (`BinaryProgram`), `secondary_programs` (`Vec<BinaryProgram>`), and `native_libraries` (`Vec<PathBuf>`).

## `InMemoryModuleSolver` vs `ClientModuleSolver` Ordering

Although both solvers implement `ModuleSolver`, their storage models and tie-breaking rules differ to match their respective environments.

`InMemoryModuleSolver` (`crates/solix-common/src/solver.rs`) maintains a `HashMap<String, Vec<SolvedPackage>>` keyed by package name. For `resolve_compatible`, it filters registered entries using `is_compatible_with`, sorts compatible candidates by `PackageVersion` in ascending order, and clones the last entry (highest version). `resolve_latest` similarly sorts all entries for the package by `PackageVersion` ascending and returns the last entry. `resolve_by_sha256` filters candidates that are both version-compatible and match `program.compute_sha256()` case-insensitively (`eq_ignore_ascii_case`), sorts matches ascending by `PackageVersion`, and returns the highest matching version—falling back to `resolve_compatible` if none match.

`ClientModuleSolver` (`crates/solix-common/src/solver.rs`, re-exported by `crates/solix-toolchain/src/solver.rs`) resolves packages from the local filesystem store root determined by `resolve_package_store_dir`. Resolution checks an explicit override path first, then `SOLIX_PKG_DIR`, then `SOLIX_HOME/packages`, then platform user directories (`USERPROFILE/.solix/packages` or `LOCALAPPDATA/solix/packages` on Windows, `HOME/.solix/packages` on Unix), and finally `.solix/packages`.

When scanning the store (`scan_all_installed_candidates`), `ClientModuleSolver` skips hidden entries, `registry.json`, and `cache`, and recognizes two directory layouts: `<name>-<profile>@<version>` (or `<name>@<version>`, defaulting profile to `"release"`) and `<name>/<version>/` (defaulting profile to `"release"`). If the lookup name includes a `-debug`, `-release`, or `-test` suffix, `ClientModuleSolver` restricts candidates to that exact profile; otherwise, `scan_installed_versions` applies a deterministic profile fallback order (`release` -> `debug` -> `test`), returning the first non-empty profile tier.

For `resolve_compatible` and `resolve_latest`, `ClientModuleSolver` sorts candidates in ascending order by three keys: `PackageVersion` first, then `installed_profile_rank` (which ranks `-release@` = `3` > `<name>/<version>/` = `2` > `-test@` = `1` > `-debug@` = `0`), and finally `dir_path` lexicographically, selecting the last element. For `resolve_by_sha256`, `ClientModuleSolver` collects all compatible candidates matching the package name (and optional explicit profile), sorts them in descending order by `(PackageVersion, installed_profile_rank)`, loads each candidate in order, and returns the first whose `program.compute_sha256()` matches `expected_sha256` case-insensitively—again falling back to `resolve_compatible` if no digest matches.

When loading an archive (`.slxp` or `.slxarc`) in `load_package_from_dir`, `ClientModuleSolver` first queries its `PackageCache` (by default `FilesystemPackageCache` under `~/.solix/cache/packages`). On a cache hit, it validates that any required host native libraries are already extracted and pass `native_library_checksums` verification (when `verify_checksums` is enabled) and checks host platform compatibility before returning without re-inflating the archive. On a cache miss, it extracts the archive into `native_cache_directory`, populates the `PackageCache`, and returns the loaded `SolvedPackage`.

## Transitive Graph Ordering and Visibility

```mermaid
flowchart TD
    App["Root Package: my-app"]
    App -- "public / direct" --> LibA["lib-a"]
    App -- "public / direct" --> LibB["lib-b"]

    subgraph conflict ["Conflict Case: Unbroken public chains -> E0327"]
        direction TB
        LibA -- "visibility: public" --> CoreV1["core@1.2.0 (sha256: aaa...)"]
        LibB -- "visibility: public" --> CoreV2["core@2.0.0 (sha256: bbb...)"]
        CoreV1 -. "chain_visible = true" .-> Dict["visible_packages['core'] -> E0327 Conflict!"]
        CoreV2 -. "chain_visible = true" .-> Dict
    end

    subgraph isolated ["Isolated Case: private breaks chain_visible"]
        direction TB
        LibC["lib-c"] -- "visibility: private (default)" --> UtilV1["util@1.0.0 (hidden from root)"]
        LibD["lib-d"] -- "visibility: private (default)" --> UtilV2["util@2.0.0 (hidden from root)"]
    end

    App -- "direct" --> LibC
    App -- "direct" --> LibD
```

During compiler Phase 1, `resolve_dependency_seeds` in `crates/solix-compilation/src/phases/dependency.rs` expands the dependency graph using a FIFO `VecDeque<DependencyQueueItem>` (breadth-first traversal). Direct dependencies from the root project are enqueued first with `is_direct = true`, `chain_visible = true`, and `public_reexport` matching the requirement's visibility. Each popped item is resolved against preloaded binaries or `context.solver.resolve_by_sha256`.

To prevent infinite cycles and redundant work while still propagating visibility accurately across diamond graphs, the solver loop deduplicates `(identity_key, chain_visible, public_reexport)` tuples in an `expanded_states` set, where `identity_key` is the resolved `actual_sha256` (or `<name>@<version>` if empty). Each resolved package's transitive `export_manifest.dependencies` are pushed to the back of the queue with `chain_visible = item.chain_visible && transitive.visibility.is_public()` and `public_reexport = item.public_reexport && transitive.visibility.is_public()`.

If two different packages or incompatible major versions/digests become chain-visible under the same package name, the compiler emits `E0327` (`VisiblePackageConflict`). Missing packages emit `E0290` (`ExternalPackageNotFound`), incompatible versions emit `E0289` (`IncompatibleDependencyVersion`), checksum mismatches emit `E0291` (`DependencyChecksumMismatch`), and library dependencies lacking embedded `SLXAST01` metadata emit `E0325` (`DependencyMissingExportedAst`).

---

## References

### Uses / Redirects To
- [Dependency System Index](README.md) — Parent category overview linking requirement syntax, version solving, and checksum verification.
- [Requirement Syntax](requirement_syntax.md) — Defines the `DependencyRequirement` and `PackageVersion` inputs consumed by `ModuleSolver`.
- [Checksum Verification](checksum_verification.md) — Specifies the SHA-256 verification and `PackageCache` integrity checks enforced during package loading.
- [Package Store](../../toolchain/store/package_store.md) — Documents the `~/.solix/packages/` directory hierarchy scanned by `ClientModuleSolver`.

### Used By / Referenced From
- [Dependency System Index](README.md) — Indexes this specification as the authoritative solver contract.
- [Dependency Resolution Phase](../pipeline/dependency_resolution.md) — Compiler Phase 1 caller that drives `ModuleSolver::resolve_by_sha256` across the dependency graph.
- [Extern Import Statement](../../language/statements/declarations/extern_import.md) — Relies on resolved external package namespaces and native libraries.
