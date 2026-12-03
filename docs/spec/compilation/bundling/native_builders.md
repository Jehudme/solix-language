# Native Cargo (`solix-ffi`) & CMake (`solix::ffi`) Auto-Detection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/build.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Detects `Cargo.toml` or `CMakeLists.txt` native subprojects under `natives/`, enforces `__native_<name>` shared-library naming, computes SHA-256 digests into `native_library_checksums`, and injects host build caches under `build/.cache/`.

## Packaging Contract
* Detects `Cargo.toml` or `CMakeLists.txt` native subprojects under `natives/`, enforces `__native_<name>` shared-library naming, computes SHA-256 digests into `native_library_checksums`, and injects host build caches under `build/.cache/`.

---

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling group.
- [Manifest Schema](../project_config/manifest_schema.md) — Project build directives.
- [Runtime FFI Native Loader](../../runtime/ffi/native_loader.md) — Runtime library loading.

### Used By / Referenced From
- [Bundling Index](README.md) — Parent bundling group.
