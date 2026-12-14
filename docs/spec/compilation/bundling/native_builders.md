# Native Cargo (`solix-ffi`) & CMake (`solix::ffi`) Auto-Detection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-toolchain/assets/scripts/solix_build.py`](../../../../crates/solix-toolchain/assets/scripts/solix_build.py), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix projects frequently pair portable `.slx` bytecode with high-performance Rust or C/C++ FFI plugins. The Native Builders subsystem (`discover_native_entries`, `compile_cargo_native`, and `compile_cmake_native` in `crates/solix-toolchain/src/commands/build.rs`) automates discovery, FFI SDK wiring, containerized compilation, and staging of native shared libraries (`.so`, `.dll`, `.dylib`) into `build/<profile>/stage/bin/<target_triple>/`.

Rather than forcing developers to maintain separate per-OS build scripts, Solix inspects each configured entry under `profiles.<profile>.natives.<name>`, auto-detects whether the directory is a Cargo crate (`Cargo.toml`) or a CMake project (`CMakeLists.txt`), injects `SOLIX_NATIVE_BUILD` and local `crates/solix-ffi` or `ffi/c` SDK paths when available, and isolates intermediate build artifacts inside `build/.cache/`. Every native build must emit at least one shared library for each requested target triple; static archives or empty output directories fail the build immediately.

> [!NOTE]
> For how target triples and Docker container images (`cross`, `dockcross`, and OSXCross) are selected for each native entry, see [Cross-Compilation & Container Matrix](cross_compilation.md). For how the VM resolves and `dlopen`/`LoadLibrary`-loads staged shared libraries at runtime, see the [Runtime FFI Native Loader](../../runtime/ffi/native_loader.md).

After native compilation succeeds, [Project Builder](project_builder.md) hashes every emitted shared library into `native_library_checksums` using SHA-256 and records the resulting platform coverage in `supported_platforms` inside the slim packaged `manifest.yaml` and `binaries.slxb`.

## Native Subproject Discovery & `ResolvedNativeEntry`

During Phase 0, `discover_native_entries` iterates over `resolved_profile.natives` (`BTreeMap<String, NativeTargetConfig>`). For each entry, the source directory resolves to `project_root.join(path)` when `NativeTargetConfig::path` is set (or the path directly if absolute), and defaults to `project_root/natives/<name>` when `path` is omitted. If the directory does not exist, discovery fails immediately.

`detect_native_backend` selects `NativeBackend::Cargo` when `Cargo.toml` is present at the entry root, or `NativeBackend::Cmake` when `CMakeLists.txt` is present, failing if neither marker exists. Each entry's `native_profile` defaults to `resolved_profile.name` unless overridden by `NativeTargetConfig::profile`, its `target_triples` are resolved via `resolve_native_triples`, and for Cargo crates `cargo_has_solix_native_feature` parses `Cargo.toml` to check whether `[features].solix-native` is defined. All resolved fields—including `flags` and `docker_image`—are captured in `ResolvedNativeEntry`.

## Cargo (`solix-ffi`) Build Mechanics

`compile_cargo_native` builds each `NativeBackend::Cargo` entry across its `target_triples` using `cross` inside Docker containers, isolating all intermediate Rust artifacts under `build/.cache/cargo-docker/` (returned by `resolve_cargo_target_cache_dir(cache_dir, true)`). Before invoking `cross build`, the builder calls `prepare_effective_cross_config` to write a merged `Cross.<entry>.<triple>.toml` under `build/.cache/cross/` and passes its path via `CROSS_CONFIG`.

To support local SDK development without publishing crates, `resolve_ffi_rust_source_dir` probes `SOLIX_FFI_RUST_DIR` and ancestor directories of `project_root`, the running `solix` binary, and `CARGO_MANIFEST_DIR` for `crates/solix-ffi/Cargo.toml`. When found, the directory is bind-mounted into the `cross` container via `CROSS_CONTAINER_OPTS` (`-v <dir>:<dir>`), and if `cargo_uses_git_solix_ffi` detects a git dependency on `solix-ffi`, the builder passes `--config patch."https://github.com/Jehudme/solix-language.git".solix-ffi.path="<path>"` so the container builds against the local FFI crate.

For every target triple, `compile_cargo_native` sets `SOLIX_NATIVE_BUILD=1` and `CARGO_TARGET_DIR`. If `native_profile` is `"release"`, it passes `--release` and sets `CARGO_PROFILE_RELEASE_STRIP=symbols` on non-Darwin targets. If `has_solix_native_feature` is `true` and `entry.flags` does not already include `--features`, `--features=...`, or `--all-features`, it automatically appends `--features solix-native`, followed by `--target <triple>` and any user-configured `entry.flags`. Once `cross` exits cleanly, `copy_shared_libs_flat` copies all `.so`, `.dll`, and `.dylib` files from `build/.cache/cargo-docker/<triple>/<profile_subdir>/` into `stage/bin/<triple>/`, failing if zero shared libraries were emitted.

> [!IMPORTANT]
> Cargo native crates must configure `[lib] crate-type = ["cdylib"]` in `Cargo.toml` and name the library `__native_<name>` (or declare it in `dynamic_libraries`) so `copy_shared_libs_flat` finds a shared library and the runtime loader recognizes the FFI module.

## CMake (`solix::ffi`) Build Mechanics

`compile_cmake_native` builds each `NativeBackend::Cmake` entry inside Docker via `build_cmake_docker_command`. On Unix hosts, the container runs with `-u <uid>:<gid>` matching `project_root` ownership so generated build files are not owned by `root`. The container bind-mounts `project_root` at `/work`, mounts external `entry.directory` paths if outside `project_root`, and sets `SOLIX_FFI_SOURCE_DIR` (bind-mounting `ffi/c` at `/ffi_c:ro` when resolved outside `project_root` via `resolve_ffi_c_source_dir`).

Each `(entry.name, native_profile, triple)` tuple receives an isolated CMake binary directory at `build/.cache/cmake-docker/<name>/<profile>/<triple>/` (`resolve_cmake_target_cache_dir`) and an archive directory at `build/.cache/archives/<name>/<triple>/`. The configure step invokes `cmake -S <entry_dir> -B <build_dir>` with `-DCMAKE_BUILD_TYPE={Release|Debug}`, `-DSOLIX_NATIVE_BUILD=ON`, `-DBUILD_SHARED_LIBS=ON`, `-DCMAKE_POSITION_INDEPENDENT_CODE=ON`, and `-DBUILD_TESTING=OFF`. To ensure shared libraries land directly in the staging tree without polluting `build/.cache/` or static archives leaking into `.slxp`, the builder sets `CMAKE_LIBRARY_OUTPUT_DIRECTORY`, `CMAKE_LIBRARY_OUTPUT_DIRECTORY_RELEASE`, `CMAKE_LIBRARY_OUTPUT_DIRECTORY_DEBUG`, `CMAKE_RUNTIME_OUTPUT_DIRECTORY*` to `stage/bin/<triple>/`, and `CMAKE_ARCHIVE_OUTPUT_DIRECTORY` to the archive cache directory, appending any `entry.flags` afterward. For Apple Darwin triples, it additionally injects `-DCMAKE_TOOLCHAIN_FILE=/osxcross/toolchain.cmake`, `-DCMAKE_OSX_ARCHITECTURES`, `-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0`, `-DCMAKE_INSTALL_RPATH=@loader_path`, and `-DCMAKE_BUILD_WITH_INSTALL_RPATH=ON`.

After `cmake --build <build_dir> --config <Release|Debug>` completes, `count_shared_libs_in_dir` verifies that shared libraries were written to `stage/bin/<triple>/`. If none were placed directly in the stage directory (for example, when a subproject overrides output directories), `copy_shared_libs_recursive` scans `cmake_build_dir` while skipping `CMakeFiles` and `_deps` directories. If still zero shared libraries are found, the build aborts.

## Python Build Engine Fallback (`solix_build.py`)

For standalone script-driven workflows, `crates/solix-toolchain/assets/scripts/solix_build.py` provides `detect_native_projects` (scanning `natives/*/Cargo.toml`) and `compile_rust_project`. It enforces `CARGO_TARGET_DIR` isolation under `build/.cache/cargo/`, appends `~/.cargo/bin` to `PATH`, and stages emitted `.so`, `.dll`, and `.dylib` artifacts into per-triple subdirectories under the staging `bin/` directory before checksum calculation.

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling category overview indexing native builders and packaging specs.
- [Project Builder (`solix build` Phase 0–6 Orchestrator)](project_builder.md) — Orchestrates Phase 0 verification, Phase 2 native compilation, and Phase 5 SHA-256 checksum hashing.
- [Cross-Compilation & Container Matrix](cross_compilation.md) — Defines Docker `cross`, `dockcross`, and OSXCross container selection and `Cross.toml` generation used by both backends.
- [Manifest Schema](../project_config/manifest_schema.md) — Documents `NativeTargetConfig` (`path`, `profile`, `flags`, `docker_image`) under `profiles.<name>.natives`.
- [Runtime FFI Native Loader](../../runtime/ffi/native_loader.md) — Specifies how the VM loads staged `__native_<name>` and `dynamic_libraries` shared objects at runtime.

### Used By / Referenced From
- [Bundling Index](README.md) — Lists this specification as the authoritative Cargo and CMake native build contract.
- [Native Rust Guide](../../../guide/11_native_rust.md) — Guides users through authoring `solix-ffi` Cargo plugins compiled by this subsystem.
- [Native C Guide](../../../guide/12_native_c.md) — Guides users through authoring `solix::ffi` CMake plugins compiled by this subsystem.
