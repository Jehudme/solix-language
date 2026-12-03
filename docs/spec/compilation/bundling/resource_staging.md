# Packaged Resources & `res://` URI Model

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`libraries/solixlib/src/io/Resource.slx`](../../../../libraries/solixlib/src/io/Resource.slx), [`libraries/solixlib/natives/solixlib_native/src/fs_path.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/fs_path.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Packaged Resources subsystem governs how static project assets (textures, shaders, configuration files, audio, and data tables) placed under a project's `resources/` directory are staged into `.slxp` archives, safely extracted into runtime caches, and resolved uniformly at runtime through `res://` URIs and the `solix.io.Resource` standard library API.

During Phase 2 of `solix build`, `copy_project_tree_filtered` copies `project_root/resources/` into `build/<profile>/stage/resources/`, preserving directory hierarchy while stripping hidden dot-prefixed files and folders. When the `.slxp` container is packed and later unpacked by `SlxpPackage::extract_and_load`, every archive member path passes through `validate_archive_relative_path` to prevent Zip-Slip directory traversal before any bytes are written to disk.

> [!NOTE]
> For the complete `solix.io.Resource` class API signatures and exception behavior, see the [Solixlib Resource API](../../solixlib/io/resource.md). For how `resources/` is stored alongside `binaries.slxb` and `bin/` inside the ZIP archive, see [`.slxp` Package Container Format](slxp_container.md).

At runtime, Solix programs access packaged assets either through `solix.io.Resource` methods or by passing `"res://<relative_path>"` strings to filesystem native helpers in `solixlib_native`. The native path resolver checks the `SOLIX_RESOURCE_ROOT` environment variable (pointing to the extracted archive's `resources/` directory during packaged execution) and falls back to `<current_working_directory>/resources` during local unbundled execution, giving identical behavior in both development and distributed `.slxp` runs.

## Build-Time Staging (`resources/` -> `.slxp`)

In `execute_declarative_build` (`crates/solix-toolchain/src/commands/build.rs`), static asset staging runs during Phase 2 via `copy_project_tree_filtered(&project_root.join("resources"), &stage_resources_dir, false)`. Unlike `bin/` copying (which sets `only_libs = true` to filter strictly to `.slxb`, `.slxarc`, and shared libraries), `resources/` copying sets `only_libs = false` so every non-dotfile asset is preserved regardless of file extension. Any file or directory whose basename begins with `.` (such as `.DS_Store` or `.gitkeep`) is skipped.

If `project_root/resources/` does not exist, `copy_project_tree_filtered` returns `Ok(())` without error, leaving `stage/resources/` empty. When `SlxpPackage::pack_directory_with_compression` serializes `stage/`, all staged files under `resources/` are written into the `.slxp` ZIP archive under `resources/<relative_path>` with normalized `/` separators.

## Zip-Slip Traversal Protection & Extraction

When `SlxpPackage::extract_and_load` unpacks a `.slxp` container into `extract_cache_directory`, every ZIP entry name is validated by `validate_archive_relative_path` (`crates/solix-common/src/project.rs`) before any file or directory is created on disk. The validator rejects:
any empty entry name, any path starting with `/`, any path containing a backslash `\`, any path containing a NUL byte `\0`, any path containing a `..` parent-directory segment, and any segment containing `:` (blocking Windows drive letters such as `C:` and alternate data streams). Empty segments and `.` segments are skipped cleanly, and if the resulting `PathBuf` is empty, the entry is rejected with `EmissionError::ContainerSerializationFailed`.

> [!CAUTION]
> `validate_archive_relative_path` is a mandatory security boundary on every `.slxp` extraction. Any crafted ZIP archive attempting Zip-Slip traversal (`../`, `..\\`, absolute paths, or drive-qualified paths) aborts loading with `EmissionError::ContainerSerializationFailed` before touching the host filesystem.

For valid entries whose path starts with `resources/`, `extract_and_load` creates parent directories under `extract_cache_directory.join(&safe_entry_rel_path)`, writes the payload to disk, increments `resource_total_bytes`, and appends the extracted path to both `LoadedSlxp::resource_files` and `LoadedSlxp::extracted_files`. On subsequent launches with an unchanged archive `(archive_size_bytes, archive_mtime_ns)` fingerprint, `extract_and_load` verifies that every path in `resource_files` still exists on disk before returning a sidecar cache hit.

## Runtime `res://` & `mount://` Resolution

At runtime, `libraries/solixlib/natives/solixlib_native/src/fs_path.rs` implements `get_resource_root()` and `resolve_target_path(path_str)`. `get_resource_root()` reads the `SOLIX_RESOURCE_ROOT` environment variable when non-empty and otherwise defaults to `std::env::current_dir().join("resources")`. Whenever a path string begins with `"res://"`, `resolve_target_path` strips the `"res://"` prefix and any leading `/` or `\` characters, then joins the cleaned relative path onto `get_resource_root()`. Paths without `"res://"` pass through as standard `PathBuf` values.

In pure Solix code, `libraries/solixlib/src/io/Resource.slx` exposes `Resource::get_resource_directory()`, `Resource::get_path(...)`, `Resource::exists(...)`, `Resource::read_all_text(...)`, and `Resource::read_all_lines(...)`. Before calling the underlying `private static native` methods (`native_get_resource_root`, `native_get_path`, `native_exists`, `native_read_all_text`), `Resource::strip_mount_prefix` strips any leading `"mount://"` prefix so callers can address mounted archive resources uniformly. Conversely, `libraries/solixlib/src/io/File.slx` enforces read-only isolation on `"mount://"` URIs, throwing `IOException` with diagnostic `[E0330]` if any write operation targets a `mount://` virtual path.

> [!WARNING]
> Packaged resources under `mount://` are strictly read-only at runtime. Attempting to open or write to a `mount://` path through `solix.io.File` throws `IOException` (`[E0330]`).

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling category overview indexing resource staging and container specifications.
- [Project Builder (`solix build` Phase 0–6 Orchestrator)](project_builder.md) — Executes Phase 2 `copy_project_tree_filtered` to populate `stage/resources/`.
- [`.slxp` Package Container Format](slxp_container.md) — Packs `resources/` into the `.slxp` ZIP container and invokes `validate_archive_relative_path` during `extract_and_load`.
- [Manifest Schema](../project_config/manifest_schema.md) — Defines the project structure and profile metadata bundled alongside `resources/`.
- [Solixlib Resource API](../../solixlib/io/resource.md) — Documents the public `solix.io.Resource` methods and `FileNotFoundException` / `E0330` runtime contracts.

### Used By / Referenced From
- [Bundling Index](README.md) — Lists this specification as the normative resource staging and `res://` URI contract.
- [`.slxp` Package Container Format](slxp_container.md) — Delegates Zip-Slip path sanitization and `resources/` semantics to this specification.
