# Extracted Archive & Native Build Caches

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/cache.rs`](../../../../crates/solix-common/src/cache.rs), [`crates/solix-toolchain/src/cache.rs`](../../../../crates/solix-toolchain/src/cache.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The package extraction cache eliminates redundant ZIP decompression and `.slxb` bytecode deserialization when resolving `.slxarc` or `.slxp` package containers across repeated builds and CLI invocations. By indexing extracted primary `BinaryProgram` artifacts against cryptographic SHA-256 digests and filesystem metadata of their source archives, the cache allows `ClientModuleSolver` in the [Local Package & Binary Store Layout](package_store.md) to load verified bytecode in constant time on warm runs.

The subsystem defines a pluggable `PackageCache` trait (`Send + Sync + Debug`) with three concrete implementations tailored to distinct execution environments: `FilesystemPackageCache` for persistent on-disk caching under `~/.solix/cache/packages/`, `InMemoryPackageCache` for hermetic, zero-disk-I/O unit and integration tests, and `NoopPackageCache` for explicitly bypassing all caching. Both `FilesystemPackageCache` and `InMemoryPackageCache` isolate cache entries by package name, semantic version, and a 16-hex-character path discriminator derived from the source archive path so identically named packages in separate stores never collide.

> [!NOTE]
> `crates/solix-toolchain/src/cache.rs` re-exports the core cache types (`CachedPackageMeta`, `FilesystemPackageCache`, `InMemoryPackageCache`, `NoopPackageCache`, `PackageCache`, and `resolve_packages_cache_dir`) directly from `solix_common::cache`, ensuring identical cache invariants across compiler and CLI layers.

## Cache Directory Resolution & Trait Contract

`resolve_packages_cache_dir` determines the root directory for `FilesystemPackageCache` using a deterministic fallback chain. If an explicit `override_directory` is supplied, that path is returned immediately. Otherwise, the resolver checks `SOLIX_CACHE_DIR` (appending `packages`), then `SOLIX_HOME` (appending `cache/packages`), then platform home directories (`%USERPROFILE%\.solix\cache\packages` on Windows or `$HOME/.solix/cache/packages` on Unix), and finally `.solix/cache/packages` relative to the current working directory.

Every implementation of `PackageCache` exposes two operations: `get_cached_binary` and `put_cached_binary`. When `get_cached_binary` is called with a package name, `PackageVersion`, and source archive path, it returns `Ok(Some(BinaryProgram))` only if the cached entry exists and passes all integrity checks; any missing file, malformed metadata, or fingerprint mismatch returns `Ok(None)` so the caller falls back cleanly to archive extraction. Conversely, `put_cached_binary` records the extracted `BinaryProgram` bytes alongside the source archive's SHA-256 digest and metadata.

## `InMemoryPackageCache` & `NoopPackageCache`

`InMemoryPackageCache` stores cached entries in a `RwLock`-protected `HashMap` keyed by `(package_name, version, archive_cache_discriminator)`. The discriminator is computed by hashing the source archive's path string with `sha256_bytes` from the [Store & Registry SHA-256 Utilities](sha256_utils.md) and taking the first 16 lowercase hexadecimal characters. On lookup, `InMemoryPackageCache::get_cached_binary` hashes the on-disk source archive via `sha256_file` and returns the cloned `BinaryProgram` only if the stored digest matches the live archive digest. Lock poisoning surfaces as `EmissionError::ContainerSerializationFailed`.

`NoopPackageCache` is a zero-sized unit struct whose `get_cached_binary` method unconditionally returns `Ok(None)` and whose `put_cached_binary` method is a no-op returning `Ok(())`. It is used when deterministic cold-extraction behavior is required without altering solver wiring.

## `FilesystemPackageCache` & Sidecar Validation

`FilesystemPackageCache` persists each cached package inside `<cache_root>/<package_name>-<version>-<discriminator>/`, containing a `meta.json` sidecar (`CachedPackageMeta`) and `bin/<package_name>.slxb`. The `CachedPackageMeta` structure records `package_name`, `package_version`, `source_archive_sha256`, `source_archive_size_bytes`, an optional `source_archive_mtime_ns` nanosecond timestamp, and `cached_binary_sha256`.

```text
~/.solix/cache/packages/<name>-<version>-<16hex_discriminator>/
├── meta.json               # CachedPackageMeta (source SHA-256, size, mtime_ns, binary SHA-256)
└── bin/
    └── <name>.slxb         # Atomically written primary BinaryProgram payload
```

During `get_cached_binary`, `FilesystemPackageCache` executes a staged validation pipeline designed to avoid re-hashing multi-megabyte archives on every compile while still catching tampering or stale entries:

1. **Metadata Presence & Size Gate:** The cache reads and parses `meta.json` and checks `fs::metadata` on the source archive. If the source archive's byte length differs from `source_archive_size_bytes`, the cache directory is removed and `Ok(None)` is returned.
2. **Modification Timestamp Fast-Path:** If `source_archive_mtime_ns` is present and matches the source archive's current modification timestamp in nanoseconds since the UNIX epoch, the cache skips re-hashing both the source archive and the cached `.slxb` file.
3. **Full Cryptographic Fallback:** Whenever the modification timestamp is absent or differs, `FilesystemPackageCache` computes `sha256_file` on the source archive and `sha256_bytes` on the cached `.slxb` binary, comparing both against `CachedPackageMeta`. Any mismatch deletes the stale cache directory and triggers a cache miss.
4. **Deserialization Guard:** Finally, `BinaryProgram::from_bytes` decodes the cached binary; if deserialization fails, the corrupted cache directory is deleted and `Ok(None)` is returned.

> [!TIP]
> When populating the cache, `FilesystemPackageCache::put_cached_binary` writes both `<package_name>.slxb` and `meta.json` to process-and-sequence-unique temporary files (`<name>.<pid>.<seq>.tmp`) and flushes them before invoking `fs::rename`, preventing concurrent builds from observing partially written cache artifacts.

## Native Library & Sidecar Extraction Caches

In addition to `FilesystemPackageCache` for primary `.slxb` binaries, `SlxpPackage::extract_and_load` maintains a `.slxp_meta_<sidecar_prefix>.bin` sidecar inside `~/.solix/cache/natives/<name>-<profile>@<version>/` to cache extracted host shared libraries and resource files. On a sidecar hit, `ClientModuleSolver` still verifies that every expected native library file exists on disk and satisfies the SHA-256 checksums declared in the package manifest before returning the `SolvedPackage` to the [Dependency Solver](../../compilation/dependency_system/solver.md) and [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) gates.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent category overview for the local storage and caching subsystem.
- [Local Package & Binary Store Layout](package_store.md) — Defines the package store and native cache directories consumed by `ClientModuleSolver`.
- [Store & Registry SHA-256 Utilities](sha256_utils.md) — Provides `sha256_bytes`, `sha256_file`, and `format_hex_digest` used for discriminators and sidecar verification.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Documents normative digest enforcement across dependency resolution and native loading.

### Used By / Referenced From
- [Package Store Index](README.md) — Indexes this specification as the contract for `~/.solix/cache/packages/`.
- [Dependency Solver](../../compilation/dependency_system/solver.md) — Queries `PackageCache` implementations during `ClientModuleSolver` package loading.
