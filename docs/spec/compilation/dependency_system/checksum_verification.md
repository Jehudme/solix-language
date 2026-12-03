# Cryptographic SHA-256 Checksum Verification

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/hash.rs`](../../../../crates/solix-common/src/hash.rs), [`crates/solix-common/src/cache.rs`](../../../../crates/solix-common/src/cache.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-compilation/src/phases/dependency.rs`](../../../../crates/solix-compilation/src/phases/dependency.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix enforces single-pass cryptographic SHA-256 integrity verification across compiled `.slxb` package dependencies, extracted archive caches, and host-platform native shared libraries. Rather than delegating to third-party cryptography crates or unsafe system bindings, `solix-common` implements a self-contained, `#![forbid(unsafe_code)]` FIPS 180-4 SHA-256 engine (`Sha256Hasher`) used uniformly by the compiler, the package cache, the toolchain installer, and the runtime loader.

At compile time, [Dependency Resolution Phase](../pipeline/dependency_resolution.md) verifies pinned `#sha256` digests on resolved dependencies (`E0291`), embeds resolved full SHA-256 digests into dynamic dependency metadata, and encodes 16-character lowercase hex prefixes into [SLXB Symbols](../outputs/slxb_symbols.md). At load time, [Runtime Dependency Verification](../../runtime/loader/dependency_verification.md) recomputes digests against loaded `.slxb` containers and host native libraries (`native_library_checksums`), rejecting tampered or substituted artifacts before any bytecode or native code executes.

> [!CAUTION]
> Passing `--no-verify` (`verify_checksums = false`) disables compile-time `E0291` checksum enforcement, omits SHA-256 pinning on dynamically linked dependencies, and causes `RuntimeContext` to register unverified hash aliases. Use `--no-verify` strictly for local development debugging of modified dependencies.

## FIPS 180-4 SHA-256 Engine

`crates/solix-common/src/hash.rs` provides `Sha256Hasher`, an incremental accumulator initialized with the standard FIPS 180-4 `INITIAL_HASH_VALUES` and 64-round `ROUND_CONSTANTS`. Callers feed arbitrary byte slices into `Sha256Hasher::update`, which processes complete 64-byte big-endian message blocks and buffers trailing bytes until `finalize` appends the `0x80` padding bit, zero-fills to 56 bytes (spilling into an extra block if needed), writes the 64-bit big-endian bit length, and returns `[u8; 32]`.

Convenience helpers wrap `Sha256Hasher` for common workflows: `sha256_bytes` returns a raw `[u8; 32]` digest, `sha256_hex` and `Sha256Hasher::finalize_hex` format the 32-byte digest into a canonical 64-character lowercase hexadecimal string via `format_hex_digest`, and `sha256_file` streams on-disk files through a 64 KiB read buffer without loading multi-megabyte archives or native binaries into memory at once.

## Bytecode Dependency and Symbol Pinning

Every `BinaryProgram` exposes `compute_sha256()`, which returns its cached `content_sha256` field when populated or computes `sha256_hex(&self.to_bytes())` directly (`compute_fresh_sha256()` always hashes `self.to_bytes()`). For external symbol disambiguation, `sha256_prefix_16()` slices the first 16 lowercase hexadecimal characters of the digest to form `<pkg>#<sha256_16>` symbol identifiers.

During `resolve_dependency_seeds` in `crates/solix-compilation/src/phases/dependency.rs`, the compiler computes `actual_sha256 = program.compute_sha256()` for every resolved package. When `context.options.verify_checksums` is `true` and the `DependencyRequirement` carries a non-empty `sha256` pin, any mismatch (`item.requirement.sha256 != actual_sha256`) immediately emits `E0291` (`BindingError::DependencyChecksumMismatch`) and halts ingestion of that dependency.

For direct dependencies, when `verify_checksums` is `true` and `link_mode` is not `LinkMode::Static`, the compiler records `actual_sha256` on the dependency entry in `context.dependencies_map` so the emitted `.slxb` binary pins the exact content hash expected at runtime. Static builds omit runtime dependency hashes because all dependency code is linked directly into the output binary.

## Extraction Cache Integrity

To avoid re-decompressing `.slxp` and `.slxarc` archives on every build, `ClientModuleSolver` delegates binary caching to `FilesystemPackageCache` (`crates/solix-common/src/cache.rs`), rooted under `~/.solix/cache/packages/<name>-<version>-<discriminator>/` where `<discriminator>` is the first 16 hex characters of the source archive path's SHA-256 digest. Each cache entry stores `bin/<name>.slxb` alongside a `meta.json` `CachedPackageMeta` sidecar recording `package_name`, `package_version`, `source_archive_sha256`, `source_archive_size_bytes`, `source_archive_mtime_ns`, and `cached_binary_sha256`.

On `get_cached_binary`, `FilesystemPackageCache` first checks that `source_archive_size_bytes` matches the on-disk archive; if not, it deletes the stale cache directory and returns a miss. If both `source_archive_size_bytes` and `source_archive_mtime_ns` match, it takes a fast path to avoid re-hashing multi-megabyte archives on every compile. Otherwise, it streams `sha256_file` on the source archive to verify `source_archive_sha256` and hashes the cached `.slxb` bytes to verify `cached_binary_sha256`, deleting the cache directory on any mismatch or deserialization failure. On `put_cached_binary`, both `bin/<name>.slxb` and `meta.json` are written to unique process- and sequence-tagged `.tmp` files and atomically renamed into place.

## Native Shared Library Checksums

Packages bundling host native shared libraries (`.so`, `.dylib`, `.dll`) declare expected 64-character SHA-256 digests in `manifest.yaml` under `native_library_checksums` (and propagate them into `BinaryProgram::native_library_checksums`). Keys may be qualified by target subdirectory (for example, `lib/linux-x86_64/libfoo.so`) or unqualified (`bin/<file>`, `lib/<file>`, or `<file>`).

When resolving an expected digest for a native library filename, `resolve_expected_native_checksum` in `crates/solix-common/src/project.rs` checks an optional `preferred_entry_name` first, then scans `bin/<subdir>/<file>` and `lib/<subdir>/<file>` entries using host ABI priority (`3` for exact-ABI host matches, `2` for compatible sibling-ABI matches, `0` for foreign targets), and finally falls back to `bin/<file>`, `lib/<file>`, or `<file>`. Both `ClientModuleSolver` (when validating cached native libraries under `verify_checksums = true`) and the runtime `SharedLibraryLoader` require `sha256_file` on the host binary to match this expected digest.

## Verification Bypass (`--no-verify`)

Passing `--no-verify` sets `verify_checksums = false` across both compilation (`CompilationOptions::verify_checksums`) and solver/runtime contexts (`ClientModuleSolver::with_verify_checksums(false)`). At compile time, the compiler skips `E0291` mismatch checks and omits embedding `sha256` into `dependencies_map` entries. At load time, `RuntimeContext` bypasses `R0023` and `R0025` traps and registers unverified hash aliases so locally modified `.slxb` or native artifacts can be tested without repackaging.

---

## References

### Uses / Redirects To
- [Dependency System Index](README.md) — Parent category overview connecting requirement syntax, solver resolution, and checksum verification.
- [Package Solver](solver.md) — Uses `FilesystemPackageCache` and `verify_checksums` when loading `.slxp`, `.slxarc`, `.slxb`, and native library artifacts.
- [SLXB Symbols](../outputs/slxb_symbols.md) — Documents the 16-character hexadecimal SHA-256 prefix embedded in external symbol names.
- [Runtime Dependency Verification](../../runtime/loader/dependency_verification.md) — Specifies load-time verification of `.slxb` and `native_library_checksums` digests (`R0023`, `R0025`).

### Used By / Referenced From
- [Dependency System Index](README.md) — Indexes this specification as the cryptographic verification contract for dependencies.
- [Runtime Dependency Verification](../../runtime/loader/dependency_verification.md) — Consumes the compile-time SHA-256 digests and symbol prefixes produced by this subsystem.
- [Toolchain Install Command](../../toolchain/commands/install.md) — Validates package archive and native library checksums during installation into the package store.
