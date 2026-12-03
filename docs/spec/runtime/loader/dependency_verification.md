# Load-Time Dependency & Native Verification

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Load-Time Dependency & Native Verification guarantees that every transitive Solix package binary and host dynamic shared library required by a program is present, SemVer-compatible, and cryptographically authentic before module relocation or execution begins. Operating entirely inside `crates/solix-runtime/src/context.rs` under `#![forbid(unsafe_code)]`, this stage prevents stale caches, ABI-mismatched libraries, or tampered native plugins from entering the VM's address space.

Immediately after reading explicit `binary_paths` from `RuntimeOptions`, `RuntimeContext::new` invokes `verify_and_resolve_runtime_dependencies`. Using a breadth-first search (BFS) `VecDeque` seeded with every pre-loaded binary's `export_manifest.dependencies`, the resolver checks whether each requirement is already satisfied in `loaded_by_hash` or `loaded_by_name`, or delegates missing units to `options.solver.resolve_by_sha256`. Any returned primary or secondary `BinaryProgram` is hashed with `compute_sha256()`, checked against `requirement.sha256` when `options.verify_checksums` is enabled, and enqueued for its own transitive dependencies.

> [!NOTE]
> Compile-time dependency solving and `ExportManifest` hash embedding are specified in [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) and [Dependency Solver](../../compilation/dependency_system/solver.md).

Once all bytecode units are relocated, `RuntimeContext::new` filters and validates host shared libraries listed in `options.native_libraries`. When `verify_checksums` is enabled, each library's on-disk SHA-256 digest is compared against `native_library_checksums` embedded in the loaded `.slxb` containers (`R0025`). Conversely, when `--no-verify` sets `verify_checksums = false`, the loader relaxes exact hash matching and registers compatibility aliases in `accepted_hash16_prefixes` for local debugging.

## BFS Dependency Graph & SHA-256 Verification

`verify_and_resolve_runtime_dependencies` maintains two index structures across the BFS traversal: `loaded_by_hash`, keyed by `(normalized_pkg, sha256)`, and `loaded_by_name`, keyed by `normalized_pkg` (where `.` separators are normalized to `::`). Pre-loaded binaries in `options.binaries` populate both maps first, and all entries in each binary's `export_manifest.dependencies` are pushed onto `work_queue` alongside the requester's package name for diagnostic attribution.

For each popped `(requirement, requester_name)` pair, the resolver normalizes `requirement.name` and branches on whether the manifest specifies a pinned `requirement.sha256`:

- **Pinned Hash Present:** The resolver probes `loaded_by_hash` for `(req_pkg, requirement.sha256)`. If found, it verifies `existing_version.is_compatible_with(&requirement.version)` and rejects version mismatches with `RuntimeError::DependencyError` (`R0023`). If not found and `verify_checksums` is `false`, it falls back to `loaded_by_name` for any SemVer-compatible unit.
- **No Pinned Hash:** The resolver checks `loaded_by_name` for any loaded unit whose `PackageVersion` satisfies `requirement.version`. If a unit of the same package is loaded with an incompatible version, it immediately raises `R0023`.

When no already-loaded binary satisfies the requirement, the loader requires `options.solver` to be configured; otherwise it fails with `R0023` (distinguishing checksum mismatches on already-loaded compatible versions from missing solvers). If a solver is present, it queries `solver.resolve_by_sha256(&lookup_name, requirement.version, &requirement.sha256)` where `lookup_name` appends `-{profile}` if `requirement.profile` is set. The returned `SolvedPackage` must pass both SemVer compatibility and—when `verify_checksums` is `true` and `requirement.sha256` is non-empty—exact SHA-256 equality (`R0023`). Both `solved_package.program` and all `solved_package.secondary_programs` are indexed, their transitive dependencies are pushed onto `work_queue`, and any bundled `native_libraries` paths are appended to `options.native_libraries` without duplicates.

## Content-Addressed Symbol Aliasing & `--no-verify`

During multi-binary symbol registration in `RuntimeContext::new`, every named package computes `actual_hash16 = sha256_prefix_16(&full_sha256)` and initializes `accepted_hash16_prefixes` with `actual_hash16`. External references emitted by the compiler use `<pkg>#<sha256_16>::<symbol>` mangling so callers bind deterministically to the exact binary hash they were compiled against.

> [!CAUTION]
> Passing `--no-verify` (which sets `RuntimeOptions::verify_checksums = false`) disables both bytecode SHA-256 enforcement and native shared-library digest verification (`R0025`). Use this flag strictly for local development and never in untrusted production environments.

When `verify_checksums` is `false`, `RuntimeContext::new` inspects every `dep_req` in every other loaded binary's `export_manifest.dependencies`. Whenever a `dep_req` targets `normalized_pkg` with a SemVer-compatible version and a non-empty `dep_req.sha256` whose exact owner is not loaded, the loader pushes `sha256_prefix_16(&dep_req.sha256)` into `accepted_hash16_prefixes`. Both `symbol_to_static_slot`, `symbol_to_vtable_id`, and `symbol_to_function_id` register entries for every prefix in `accepted_hash16_prefixes`, allowing a locally rebuilt dependency binary to satisfy pre-compiled callers without recompiling the entire dependency tree.

## Native Shared Library Filtering & Checksum Gate

After bytecode relocation and verification, `RuntimeContext::new` iterates over `options.native_libraries`. Libraries residing inside target-triple subdirectories (identified by a parent directory name containing `-`) are skipped unless they match a declared entry in `binary_program.dynamic_libraries` via `matches_declared_dynamic_library` or pass `is_solix_native_module_name`, preventing accidental loading of unrelated transitive support artifacts.

For every retained library, if `options.verify_checksums` is `true`, the loader queries `resolve_expected_native_checksum(&binary_program.native_library_checksums, file_name, None)` across all loaded binaries. When an expected digest is present, `solix_common::hash::sha256_file(library_path)` hashes the file on disk; any mismatch against the expected digest aborts startup with `RuntimeError::NativeLibraryChecksumMismatch` (`R0025`). Libraries that pass verification are opened via `SharedLibraryLoader::load_library` and their exported `solix_*` C-ABI symbols are registered in `NativeRegistry`.

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Places dependency and native verification as Stage 2 of the runtime loader pipeline.
- [Binary Container Loader](binary_loader.md) — Computes single-pass `content_sha256` during `.slxb` deserialization and consumes `accepted_hash16_prefixes` during symbol registration.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Specifies how the compiler records dependency hashes and `native_library_checksums` in `ExportManifest`.
- [Dependency Solver](../../compilation/dependency_system/solver.md) — Specifies `PackageVersion` SemVer matching and `resolve_by_sha256` store resolution.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `R0023` (`DependencyError`) and `R0025` (`NativeLibraryChecksumMismatch`).

### Used By / Referenced From
- [Loader Index](README.md) — Indexes this specification as Stage 2 of the loader pipeline.
- [Runtime Options](../embedding/runtime_options.md) — Documents `verify_checksums`, `solver`, and `native_libraries` fields on `RuntimeOptions`.
