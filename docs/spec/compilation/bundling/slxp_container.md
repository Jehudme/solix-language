# `.slxp` Package Container Format

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `.slxp` package container (managed by `SlxpPackage`, aliased as `SlxarcArchive`, in `crates/solix-common/src/project.rs`) is Solix's deterministic ZIP distribution format for compiled executables, reusable libraries, native FFI shared libraries, and static assets. Every `solix build` invocation packages the contents of `build/<profile>/stage/` into `build/<profile>/<name>.slxp` and mirrors it to `build/<profile>/<name>.slxarc` so both application bundles and package-store archives share a single verified container specification.

Rather than embedding raw build scripts, source files, or multi-profile configuration matrices, a packaged `.slxp` container stores a slimmed single-profile `manifest.yaml`, the compiled root `binaries.slxb`, platform-indexed native shared libraries under `bin/<target_triple>/`, and static assets under `resources/`. During packaging, entries are sorted lexicographically and normalized to POSIX `/` separators with `0o755` Unix permissions, ensuring reproducible archive layouts across host operating systems.

> [!NOTE]
> For how the staging directory is assembled prior to ZIP serialization, see [Project Builder](project_builder.md). For runtime `dlopen`/`LoadLibrary` loading of extracted native shared libraries, see the [Runtime FFI Native Loader](../../runtime/ffi/native_loader.md).

On the consumption side, `SlxpPackage::inspect` performs read-only inspection into `SlxpInspection`, while `SlxpPackage::extract_and_load` validates ZIP header consistency, enforces Zip-Slip path sanitization (`validate_archive_relative_path`), checks host platform compatibility (`validate_archive_host_compatibility`), verifies SHA-256 digests (`verify_extracted_native_checksums`), and maintains a sidecar metadata cache (`.slxp_meta_<prefix>.bin`) for fast repeated launches.

## Archive Directory Layout & Compression Presets

When `SlxpPackage::pack_directory_with_compression` packs `staging_directory`, it recursively collects all files and subdirectories, sorts them deterministically, strips `staging_directory`, and converts path separators to `/`. Directory entries are written with a trailing `/`, and file entries are written with `SimpleFileOptions::default().compression_method(compression_method).unix_permissions(0o755)`.

```text
<package>.slxp (ZIP Archive)
├── manifest.yaml                 # Slimmed single-profile ProjectManifest
├── binaries.slxb                 # Root compiled BinaryProgram (with native_library_checksums)
├── bin/
│   ├── <target_triple>/
│   │   ├── lib<native>.so        # Linux x86_64 / aarch64 native shared library
│   │   ├── <native>.dll          # Windows x86_64 native shared library
│   │   └── lib<native>.dylib     # macOS x86_64 / aarch64 native shared library
│   └── <dependency>.slxb         # Optional staged .slxb / .slxarc libraries
└── resources/
    └── <relative_asset_path>     # Static assets resolved via res:// at runtime
```

Compression selection is governed by the active build profile in `execute_declarative_build`: `debug` and `test` profiles pass `zip::CompressionMethod::Stored` to eliminate compression overhead during rapid edit-compile-run cycles, whereas `release` and all other profiles pass `zip::CompressionMethod::Deflated` to minimize distribution size. `SlxpPackage::pack_directory` defaults to `Deflated`.

## Slim `manifest.yaml` & Integrity Metadata

A packaged `.slxp` container never ships the full authoring `manifest.yaml` verbatim. Instead, `execute_declarative_build` clones `ProjectManifest`, clears `extra_fields`, and populates `native_library_checksums`, `supported_platforms`, and `dynamic_libraries`. It then constructs a single-entry `profiles` map keyed by `resolved_profile.name` containing only `entrypoint`, `kind`, `dependencies`, and `dynamic_libraries`, leaving `sources`, `platforms`, `pre_compile`, `post_compile`, and `natives` empty. Because non-release builds omit `profiles.release`, `SlxpPackage::inspect` and `SlxpPackage::extract_and_load` parse packaged manifests using `ProjectManifest::from_packaged_yaml_str`, which relaxes the top-level `profiles.release` requirement.

Native library integrity is anchored in two places: `manifest.native_library_checksums` and `BinaryProgram::native_library_checksums` inside `binaries.slxb`. Each entry maps `"bin/<triple>/<filename>"` (or `"bin/<filename>"` for unqualified libraries) to its lowercase SHA-256 hex digest computed by `sha256_file`. If no native libraries are staged, `supported_platforms` is recorded as `["universal"]`; otherwise, it records the sorted set of canonical `<os>-<arch>` platform identifiers derived from the `bin/<triple>/` subdirectories (defaulting to `host_platform_id()` when only unqualified libraries exist).

## Inspection, Host Compatibility & Sidecar Extraction Cache

`SlxpPackage::inspect` opens the ZIP archive without writing to disk and returns `SlxpInspection` containing `manifest: Option<ProjectManifest>`, `file_entries: Vec<SlxpFileEntry>` (`path`, `uncompressed_size`, `compressed_size`, `is_directory`), deserialized `binaries: Vec<(String, BinaryProgram)>`, and `native_libraries: Vec<String>`.

For execution, `SlxpPackage::extract_and_load(archive_path, extract_cache_directory)` returns `LoadedSlxp` (`manifest`, `binaries`, `native_libraries`, `secondary_binaries`, `extracted_files`, `resource_files`, `resource_total_bytes`). Before touching the ZIP stream, it computes `archive_metadata_fingerprint` (`archive_size_bytes`, `archive_mtime_ns`) and `archive_sidecar_prefix` (the first 16 hex characters of the SHA-256 hash of the canonical archive path) to probe `.slxp_meta_<prefix>.bin` (`ExtractedArchiveCacheMeta`). On a cache hit where all cached `.slxb`, native library, and resource files still exist on disk, `extract_and_load` validates `validate_archive_host_compatibility` and `verify_extracted_native_checksums` and returns immediately without re-extracting the ZIP.

> [!IMPORTANT]
> On a cache miss, `extract_and_load` calls `zip_reader.validate_header_consistency()` and validates every member path through `validate_archive_relative_path` before extracting any bytes, blocking malformed ZIP headers and Zip-Slip (`..`, leading `/`, `\`, `\0`, or `:` drive) traversal attacks.

During extraction, `extract_and_load` processes entries in deterministic categories:
It decodes `manifest.yaml` (or `manifest.yml`), loads root `binaries.slxb` at index `0` while recording its SHA-256 hash in `seen_binary_hashes`, queues `bin/*.slxb` entries in `pending_bin_slxb` (deduplicating by SHA-256 against `binaries.slxb` so legacy copies are never loaded twice), and decodes `lib/*.slxb` entries into `secondary_binaries`. For native shared libraries matching the host extension (`.dll` on Windows, `.dylib` on macOS, `.so` otherwise), `native_target_subdir_priority` ranks exact host-ABI subdirectories highest, compatible sibling ABIs next, and unqualified `bin/<file>` or `lib/<file>` entries lowest (`1`), skipping incompatible target architectures (`0`). Selected libraries are written atomically via `<filename>.<pid>.<seq>.tmp` with `0o755` permissions and `fs::rename` into `extract_cache_directory`, skipping writes when an existing file already matches the expected SHA-256 hash.

After extraction completes, `validate_archive_host_compatibility` checks `manifest.supported_platforms` against `host_platform_id()` (allowing empty lists, `"universal"`, or `"all"`), and `verify_extracted_native_checksums` hashes every extracted native library against `manifest.native_library_checksums` or `binaries[0].native_library_checksums`. Any mismatch aborts loading with `EmissionError::ContainerSerializationFailed`. Finally, `extract_and_load` filters `native_libraries` to declared `dynamic_libraries` or recognized `solix` native module names and persists `.slxp_meta_<prefix>.bin` alongside cached `.slxb_bin_<prefix>_<idx>.slxb` and `.slxb_sec_<prefix>_<idx>.slxb` files.

> [!CAUTION]
> Checksum verification in `verify_extracted_native_checksums` is enforced on every `.slxp` load. Tampering with a bundled `.so`, `.dll`, or `.dylib` inside `bin/` causes `EmissionError::ContainerSerializationFailed` before the runtime invokes `dlopen`/`LoadLibrary`.

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling category overview indexing all container and build specifications.
- [Project Builder (`solix build` Phase 0–6 Orchestrator)](project_builder.md) — Details how staging directories, slim manifests, checksums, and `.slxp` archives are produced during a build.
- [Packaged Resources & `res://` URI Model](resource_staging.md) — Specifies Zip-Slip path validation (`validate_archive_relative_path`) and `resources/` extraction rules.
- [Manifest Schema](../project_config/manifest_schema.md) — Defines `ProjectManifest`, `ProfileConfig`, and `supported_platforms` / `native_library_checksums` serialization.
- [SLXB Binary Format](../outputs/slxb_format.md) — Documents the `BinaryProgram` binary encoding stored in `binaries.slxb`.
- [Runtime FFI Native Loader](../../runtime/ffi/native_loader.md) — Explains how the VM loads extracted host shared libraries from `LoadedSlxp::native_libraries`.

### Used By / Referenced From
- [Bundling Index](README.md) — Lists this specification as the normative `.slxp` ZIP container contract.
- [Toolchain Build Command](../../toolchain/commands/build.md) — References this specification for the packaged `.slxp` / `.slxarc` output format emitted by `solix build`.
