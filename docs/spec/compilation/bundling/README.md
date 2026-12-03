# Project Bundling & Packaging Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-toolchain/assets/scripts/solix_build.py`](../../../../crates/solix-toolchain/assets/scripts/solix_build.py), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Project Bundling subsystem governs how Solix transforms a project directory containing `manifest.yaml`, `.slx` source trees, optional native Rust or C/C++ subprojects under `natives/`, and static assets under `resources/` into a self-contained, verifiable `.slxp` distribution archive. Rather than treating bytecode compilation and native library distribution as separate manual steps, the [Project Builder](project_builder.md) orchestrates a deterministic multi-phase pipeline that isolates build caches under `build/.cache/`, rebuilds staging trees from scratch on every invocation, and binds compiled bytecode together with platform-indexed native shared libraries and cryptographic integrity metadata.

Because Solix applications frequently pair portable VM bytecode with platform-specific FFI bindings, the bundling layer separates portable compilation from target-specific native compilation. [Native Builders](native_builders.md) auto-detects `Cargo.toml` and `CMakeLists.txt` subprojects, enforces shared-library emission conventions, and routes compilation through the [Cross-Compilation & Container Matrix](cross_compilation.md) using Docker `cross`, `dockcross`, and OSXCross containers—or composable Zig and `cargo-xwin` toolchains in the Python build engine. Static assets follow a parallel path through [Packaged Resources & `res://` URI Model](resource_staging.md), which stages `resources/` into the archive and enforces Zip-Slip path sanitization during extraction.

> [!NOTE]
> For CLI flag ergonomics, positional arguments, and package-store installation triggers (`--install`, `--check-env`, `--platform`, `--target`), consult the [Toolchain Build Command](../../toolchain/commands/build.md). For the underlying project manifest schema consumed by the builder, see the [Manifest Schema](../project_config/manifest_schema.md).

Once native compilation, resource staging, and Solix bytecode emission finish, the [`.slxp` Package Container Format](slxp_container.md) serializes the staging directory into a deterministic ZIP archive (`build/<profile>/<name>.slxp` and its `.slxarc` mirror). Each archive embeds a pruned single-profile `manifest.yaml`, root `binaries.slxb`, platform-qualified `bin/<target_triple>/` shared libraries with SHA-256 digests, and `resources/`, enabling the runtime loader to verify host compatibility and extract artifacts safely into sidecar caches without re-parsing source trees.

## Bundling Specifications

| Component | Focus | Source Scope |
| :--- | :--- | :--- |
| [Project Builder](project_builder.md) | Multi-phase `solix build` orchestration, `pre_compile`/`post_compile` hooks, `build/.cache/` isolation, and slim manifest generation | `crates/solix-toolchain/src/commands/build.rs`, `solix_build.py` |
| [`.slxp` Package Container Format](slxp_container.md) | Deterministic ZIP layout (`binaries.slxb`, `manifest.yaml`, `bin/<triple>/`, `resources/`), compression presets, and sidecar extraction cache | `crates/solix-common/src/project.rs` |
| [Native Builders](native_builders.md) | Cargo (`solix-ffi`) and CMake (`solix::ffi`) auto-detection, `SOLIX_NATIVE_BUILD` injection, and shared-library staging | `crates/solix-toolchain/src/commands/build.rs` |
| [Packaged Resources & `res://` URI Model](resource_staging.md) | `resources/` staging, `validate_archive_relative_path` Zip-Slip protection, `SOLIX_RESOURCE_ROOT`, and `res://` resolution | `crates/solix-common/src/project.rs`, `Resource.slx`, `fs_path.rs` |
| [Cross-Compilation & Container Matrix](cross_compilation.md) | `--platform` and `--target` triple expansion, Docker `cross`/`dockcross`/`osxcross` containers, `Cross.toml` merging, and Zig toolchains | `crates/solix-toolchain/src/commands/build.rs`, `project.rs`, `solix_build.py` |

## References

### Uses / Redirects To
- [Project Builder (`solix build` Phase 0–6 Orchestrator)](project_builder.md) — Specifies the end-to-end declarative build lifecycle, hook environment variables, dependency native staging, and cache isolation under `build/.cache/`.
- [`.slxp` Package Container Format](slxp_container.md) — Defines the deterministic ZIP structure, pruned `manifest.yaml` serialization, SHA-256 verification, and sidecar cache extraction rules.
- [Native Cargo (`solix-ffi`) & CMake (`solix::ffi`) Auto-Detection](native_builders.md) — Documents how native subprojects under `natives/` are discovered, compiled with local FFI source patching, and staged into `bin/<triple>/`.
- [Packaged Resources & `res://` URI Model](resource_staging.md) — Details how `resources/` trees are filtered, validated against Zip-Slip traversal, and resolved at runtime via `SOLIX_RESOURCE_ROOT` and `res://`.
- [Cross-Compilation & Container Matrix](cross_compilation.md) — Explains platform token expansion, Docker `cross`/`dockcross` container mapping, OSXCross Darwin image provisioning, and Zig CMake toolchains.
- [Manifest Schema](../project_config/manifest_schema.md) — Defines the `manifest.yaml` configuration, profile, dependency, and native target fields consumed by the bundling pipeline.

### Used By / Referenced From
- [Compilation Index](../README.md) — Routes compilation readers to the bundling subsystem for packaging, native builds, and cross-compilation contracts.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Delegates CLI build execution semantics, container orchestration, and `.slxp` packaging details to this subsystem.
- [Native Rust Guide](../../../guide/11_native_rust.md) — Provides a developer-facing walkthrough of Cargo native plugins built by this subsystem.
- [Native C Guide](../../../guide/12_native_c.md) — Provides a developer-facing walkthrough of CMake native plugins built by this subsystem.
