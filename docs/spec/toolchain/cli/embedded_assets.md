# Compile-Time Embedded Assets

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/assets.rs`](../../../../crates/solix-toolchain/src/assets.rs), [`crates/solix-toolchain/build.rs`](../../../../crates/solix-toolchain/build.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Embedded Assets module (`crates/solix-toolchain/src/assets.rs`, paired with `crates/solix-toolchain/build.rs`) ensures that a compiled `solix` executable remains completely self-contained across standalone installations. During compilation, `build.rs` stages sibling `assets/` directories alongside the binary and generates `OUT_DIR/embedded_assets.rs`, packing the Visual Studio Code `.vsix` extension and the offline HTML wiki portal directly into static byte slices inside the executable, alongside `include_str!` copies of `solix_scaffold.py` and `solix_build.py`.

At runtime, `assets.rs` resolves each asset class through a deterministic priority chain: explicit environment variable overrides take precedence, followed by disk probes next to the executable or workspace when permitted, and finally on-demand materialization of the compiled-in payloads into `$SOLIX_HOME/cache/` (or `~/.solix/cache/`). Setting `SOLIX_FORCE_EMBEDDED_ASSETS=1` (or `true`) bypasses all sibling and workspace disk probes, forcing the toolchain to materialize and consume the embedded payloads directly.

> [!NOTE]
> For how the offline HTML portal is generated prior to embedding, see the [Wiki Generator](../tools/wiki_generator.md).

## Build-Time Staging & Packed Asset Format

In `crates/solix-toolchain/build.rs`, the build script emits `OUT_DIR/embedded_assets.rs` defining `EMBEDDED_VSCODE_VSIX` and `EMBEDDED_WIKI_DOCS_PACK`. Query helpers `has_embedded_vscode_extension()` and `has_embedded_wiki_docs()` allow runtime callers to inspect whether each payload was compiled into the binary.

Multi-file packs are decoded by `decode_packed_assets`, which reads a 4-byte little-endian `u32` entry count followed by sequential `[path_len: u32, data_len: u32, rel_path_utf8, payload]` records and validates every bound and UTF-8 path slice. For `EMBEDDED_WIKI_DOCS_PACK`, `materialize_embedded_wiki_docs` also detects ZIP-compressed bundles beginning with the `PK\x03\x04` signature and decompresses each entry via `zip::ZipArchive`. Every materialized file is written through `write_bytes_if_changed`, which skips unchanged files and otherwise writes to a process-unique temporary file (`.<name>.tmp.<pid>.<counter>`) before atomically renaming it into place.

## Asset Resolution Priority & `SOLIX_FORCE_EMBEDDED_ASSETS`

Before probing the filesystem near the binary or repository, `assets.rs` checks `should_force_embedded_assets()`. When `SOLIX_FORCE_EMBEDDED_ASSETS` is set to `"1"` or `"true"` (case-insensitive, trimmed), disk probes under `<exe_dir>/assets/`, `<exe_dir>/../assets/`, `CARGO_MANIFEST_DIR/assets/`, and `<current_dir>` are skipped so release-artifact behavior can be tested deterministically even inside a source checkout.

Explicit environment overrides remain active regardless of `SOLIX_FORCE_EMBEDDED_ASSETS` when they point to valid targets:
- **VS Code Extension (`resolve_bundled_vscode_extension_path`):** Checks `SOLIX_VSCODE_VSIX_PATH`, then `<exe_dir>/assets/vscode/`, `<exe_dir>/../assets/vscode/`, `CARGO_MANIFEST_DIR/assets/vscode/`, `<current_dir>/editors/vscode/build/`, `<current_dir>/editors/vscode/`, `<current_dir>/crates/solix-toolchain/assets/vscode/`, and finally `materialize_embedded_vscode_extension()`. Directory searches use `find_vsix_in_directory`, preferring `solix-language.vsix` or the lexicographically highest `.vsix` file.
- **Offline Wiki (`resolve_wiki_docs_dir`):** Checks `SOLIX_WIKI_DIR`, then `<exe_dir>/assets/docs/`, `<exe_dir>/../assets/docs/`, `CARGO_MANIFEST_DIR/assets/docs/`, `<current_dir>/crates/solix-toolchain/assets/docs/`, and finally `materialize_embedded_wiki_docs()`, verifying `index.html` presence via `directory_has_wiki_index`. `export_wiki_docs_to_dir` recursively copies the resolved portal to a user-specified destination.
- **Scaffold & Build Scripts (`resolve_scaffold_script_path`):** Checks `SOLIX_SCAFFOLD_PY` (or legacy `SOLIX_INIT_PROJECT_PY`), then `<exe_dir>/assets/scripts/solix_scaffold.py`, and finally materializes both `EMBEDDED_SOLIX_SCAFFOLD_SCRIPT` (`solix_scaffold.py`) and `EMBEDDED_SOLIX_BUILD_SCRIPT` (`solix_build.py`) into the scripts cache directory.

## Cache Materialization

Cache directories are resolved uniformly by `resolve_solix_cache_subdir`, which selects `$SOLIX_HOME/cache/<subdir>` when `SOLIX_HOME` is non-empty, `~/.solix/cache/<subdir>` (`%USERPROFILE%\.solix\cache\<subdir>` on Windows) when a home directory is available, or a named fallback directory inside `std::env::temp_dir()`. Subdirectories are separated by asset type: `scripts`, `vscode`, and version-isolated `wiki/v<CARGO_PKG_VERSION>/` so different toolchain versions never collide on stale HTML assets.

> [!IMPORTANT]
> When unpacking embedded wiki paths, `materialize_relative_file` splits each relative path on `/` and rejects any segment equal to `".."` or containing `'\\'` or `'\0'`, preventing path traversal from malformed asset archives.

---

## References

### Uses / Redirects To
- [Package Store](../store/package_store.md) — Defines the `$SOLIX_HOME` and `~/.solix/packages/` directory structure.
- [Wiki Generator](../tools/wiki_generator.md) — Explains how `scripts/docs/build_docs_site.py` builds the offline HTML portal staged into `EMBEDDED_WIKI_DOCS_PACK`.
- [VS Code Extension](../services/vscode/README.md) — Documents the extension packaged into the `.vsix` materialized by `resolve_bundled_vscode_extension_path`.

### Used By / Referenced From
- [CLI Core Index](README.md) — Parent index categorizing embedded asset management as a core CLI infrastructure module.
- [CLI Argument Dispatcher](dispatcher.md) — Routes `solix wiki`, `solix install --vscode`, and `solix new` to asset resolution helpers.
