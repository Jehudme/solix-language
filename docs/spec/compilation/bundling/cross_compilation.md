# Cross-Compilation & Container Matrix

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs), [`crates/solix-toolchain/assets/scripts/solix_build.py`](../../../../crates/solix-toolchain/assets/scripts/solix_build.py) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix supports building universal multi-platform `.slxp` packages from a single host machine by expanding declarative platform specifiers into concrete Rust and CMake target triples and executing native builds inside deterministic Docker containers. While Solix VM bytecode (`binaries.slxb`) is inherently portable across architectures, native FFI plugins compiled via [Native Builders](native_builders.md) must produce binary shared libraries (`.so`, `.dll`, `.dylib`) for every requested desktop target.

To eliminate host-environment drift across Linux, Windows, and macOS developer machines, `solix build` defaults to containerized Docker compilation (`NativeTargetConfig::is_docker_strategy` defaults `docker` to `true`). Cargo subprojects compile via `cross` using `ghcr.io/cross-rs/<triple>:edge` images, CMake subprojects compile via `dockcross/*` images, and Apple Darwin targets (`x86_64-apple-darwin` and `aarch64-apple-darwin`) compile via a locally built OSXCross container (`solix/apple-darwin-cross:15.5-ubuntu`) provisioned automatically on first use.

> [!NOTE]
> For how `verify_build_environment` validates Docker daemon reachability and `cross` availability during Phase 0, see [Project Builder](project_builder.md). For how `stage/bin/<triple>/` outputs are hashed and packed, see [`.slxp` Package Container Format](slxp_container.md).

In addition to the Docker container matrix in `build.rs`, `build.rs` provides a Zig CMake toolchain generator (`write_zig_toolchain_file`) and `crates/solix-toolchain/assets/scripts/solix_build.py` implements a multi-strategy native plan (`_select_release_target_plan`) supporting macOS `native-clang`, `cargo-zigbuild` + `zig`, `cargo-xwin`, and system cross-GCC linkers.

## Cross-Compilation Matrix Tables

### Platform Token, Target Triple, Container & Zig Mapping

The table below unifies `platform_id_to_target_triple` (`crates/solix-common/src/project.rs`) with `cross_image_for_triple`, `dockcross_image_for_triple`, and `cmake_target_descriptor` (`crates/solix-toolchain/src/commands/build.rs`):

| Shorthand Token(s) | Canonical Platform ID | Target Triple | `cross` Cargo Image | `dockcross` CMake Image | Zig Target (`CMAKE_SYSTEM_NAME` / `PROCESSOR`) |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `linux`, `all` | `linux-x86_64` | `x86_64-unknown-linux-gnu` | `ghcr.io/cross-rs/x86_64-unknown-linux-gnu:edge` | `dockcross/linux-x64` | `x86_64-linux-gnu.2.28` (`Linux` / `x86_64`) |
| `linux`, `all` | `linux-aarch64` | `aarch64-unknown-linux-gnu` | `ghcr.io/cross-rs/aarch64-unknown-linux-gnu:edge` | `dockcross/linux-arm64` | `aarch64-linux-gnu.2.28` (`Linux` / `aarch64`) |
| `windows`, `win`, `win32`, `win64`, `all` | `windows-x86_64` | `x86_64-pc-windows-gnu` (MSVC normalized to GNU in `cross`) | `ghcr.io/cross-rs/x86_64-pc-windows-gnu:edge` | `dockcross/windows-static-x64` | `x86_64-windows-gnu` (`Windows` / `x86_64`) |
| `macos`, `apple`, `darwin`, `all` | `macos-x86_64` | `x86_64-apple-darwin` | `solix/apple-darwin-cross:15.5-ubuntu` | `solix/apple-darwin-cross:15.5-ubuntu` | `x86_64-macos` (`Darwin` / `x86_64`) |
| `macos`, `apple`, `darwin`, `all` | `macos-aarch64` | `aarch64-apple-darwin` | `solix/apple-darwin-cross:15.5-ubuntu` | `solix/apple-darwin-cross:15.5-ubuntu` | `aarch64-macos` (`Darwin` / `arm64`) |

> [!TIP]
> `"host"` expands to `host_platform_id()` and maps to `host_target_triple()` (preserving `x86_64-pc-windows-msvc` on Windows hosts when targeting the host), while `"universal"` is skipped during native triple expansion.

### Apple Darwin OSXCross Environment Variables (`osxcross_cargo_env_vars`)

For `x86_64-apple-darwin` and `aarch64-apple-darwin`, `osxcross_cargo_env_vars` injects the following variables (and adds them to `[build.env].passthrough` in the generated `Cross.toml`), where `<u_triple>` is `triple.replace('-', "_")` and `<U_TRIPLE>` is its uppercase form:

| Environment Variable | Value (`x86_64-apple-darwin` / `aarch64-apple-darwin`) |
| :--- | :--- |
| `OSXCROSS_HOST` | `x86_64-apple-darwin24.5` / `aarch64-apple-darwin24.5` |
| `CMAKE_TOOLCHAIN_FILE_<u_triple>` | `/osxcross/toolchain.cmake` |
| `MACOSX_DEPLOYMENT_TARGET` | `11.0` |
| `CMAKE_OSX_DEPLOYMENT_TARGET` | `11.0` |
| `CC_<u_triple>` | `<OSXCROSS_HOST>-clang` |
| `CXX_<u_triple>` | `<OSXCROSS_HOST>-clang++` |
| `AR_<u_triple>` | `<OSXCROSS_HOST>-ar` |
| `RANLIB_<u_triple>` | `<OSXCROSS_HOST>-ranlib` |
| `CARGO_TARGET_<U_TRIPLE>_LINKER` | `<OSXCROSS_HOST>-clang` |
| `CARGO_TARGET_<U_TRIPLE>_AR` | `<OSXCROSS_HOST>-ar` |

### Concrete `manifest.yaml` Cross-Compilation Example

```yaml
profiles:
  release:
    entrypoint: Main::main
    optimization_level: 3
    platforms: ["linux", "windows", "macos"]
    natives:
      audio_dsp:
        path: natives/audio_dsp
        backend: cargo
        profile: release
        features: ["simd"]
      codec_c:
        path: natives/codec_c
        backend: cmake
        docker_image: dockcross/linux-x64   # optional explicit container override
```

## Platform Token & Target Triple Expansion

Platform expansion is governed by `expand_platform_list` and `expand_platforms_to_triples` in `crates/solix-common/src/project.rs`. Solix defines five canonical desktop platform identifiers in `ALL_DESKTOP_PLATFORMS`: `linux-x86_64`, `linux-aarch64`, `windows-x86_64`, `macos-x86_64`, and `macos-aarch64`. Shorthand tokens expand deterministically without duplicates: `"all"` expands to all five desktop platforms, `"host"` expands to `host_platform_id()`, `"linux"` expands to `linux-x86_64` and `linux-aarch64`, `"macos"`, `"apple"`, and `"darwin"` expand to `macos-x86_64` and `macos-aarch64`, and `"windows"`, `"win"`, `"win32"`, and `"win64"` expand to `windows-x86_64`.

When `expand_platforms_to_triples` converts platform identifiers to target triples, `"universal"` is skipped, `host_platform_id()` maps to `host_target_triple()` (preserving native MSVC on Windows hosts when targeting host), and canonical IDs map via `platform_id_to_target_triple`: `linux-x86_64` to `x86_64-unknown-linux-gnu`, `linux-aarch64` to `aarch64-unknown-linux-gnu`, `windows-x86_64` to `x86_64-pc-windows-gnu`, `macos-x86_64` to `x86_64-apple-darwin`, and `macos-aarch64` to `aarch64-apple-darwin`. Explicit triples pass through unchanged, and an empty result falls back to `[host_target_triple()]`.

At build time, `resolve_native_triples` applies CLI and environment overrides in strict priority order. First, `--target <TRIPLE,...>` (or the `SOLIX_TARGET_TRIPLE` environment variable) overrides all profile platforms, splitting on commas and expanding `"host"` to `host_target_triple()`. Otherwise, `profiles.<profile>.platforms` is expanded (any legacy `natives.<name>.platforms` setting emits a deprecation warning and is ignored). If `--platform <TOKEN,...>` is also supplied, it filters the expanded profile triples to those matching the requested platform tokens or substrings.

## Docker `cross`, `dockcross` & `Cross.toml` Merging

For `NativeBackend::Cargo`, `cross_image_for_triple` selects `ghcr.io/cross-rs/<canonical_triple>:edge`, normalizing `x86_64-pc-windows-msvc` to `x86_64-pc-windows-gnu` for container compatibility, and routing any `*-apple-darwin` triple to `APPLE_DARWIN_CROSS_IMAGE` (`solix/apple-darwin-cross:15.5-ubuntu`). Before invoking `cross build`, `prepare_effective_cross_config` reads an optional crate-local `Cross.toml`, populates `[target.<triple>].image` (honoring `NativeTargetConfig::docker_image` or custom non-Darwin `Cross.toml` images while replacing unreachable `ghcr.io/cross-rs/*-apple-darwin:edge` defaults), and merges `SOLIX_NATIVE_BUILD` plus any Darwin OSXCross variables into `[build.env].passthrough`. The merged configuration is written to `build/.cache/cross/Cross.<entry>.<triple>.toml` and injected via `CROSS_CONFIG`.

For `NativeBackend::Cmake`, `dockcross_image_for_triple` maps `x86_64-unknown-linux-gnu` to `dockcross/linux-x64`, `aarch64-unknown-linux-gnu` to `dockcross/linux-arm64`, `x86_64-pc-windows-gnu` and `x86_64-pc-windows-msvc` to `dockcross/windows-static-x64`, and both Apple Darwin triples to `solix/apple-darwin-cross:15.5-ubuntu`. Any triple without a default mapping requires an explicit `docker_image` field under `profiles.<profile>.natives.<name>` in `manifest.yaml`.

> [!IMPORTANT]
> When `native_entries` is non-empty, `verify_docker_daemon_active` requires a running Docker daemon on the host, and Cargo native builds require `cross` (`cross-rs`) on `PATH` (including `~/.cargo/bin`).

## Apple Darwin OSXCross Container Provisioning

Because `cross-rs` does not publish prebuilt macOS SDK containers, `ensure_apple_darwin_docker_image` automatically provisions `solix/apple-darwin-cross:15.5-ubuntu` whenever a build targets `x86_64-apple-darwin` or `aarch64-apple-darwin` without a custom `docker_image` override. It first runs `docker image inspect` to check whether the local image carries the label `org.solix.osxcross.schema="15.5-ubuntu-v1"`. If absent or mismatched, it writes `APPLE_DARWIN_DOCKERFILE` to a temporary build context and runs `docker build -t solix/apple-darwin-cross:15.5-ubuntu`.

The generated image layers `ghcr.io/crazy-max/osxcross:15.5-ubuntu` (`/osxcross`, `OSXCROSS_TARGET=darwin24.5`, `OSXCROSS_SDK=/osxcross/SDK/MacOSX15.5.sdk`) onto `ghcr.io/cross-rs/x86_64-unknown-linux-gnu:edge` with `clang`, `lld`, `cmake`, and `pkg-config`. For Cargo builds targeting Darwin, `osxcross_cargo_env_vars` exports `OSXCROSS_HOST` (`x86_64-apple-darwin24.5` or `aarch64-apple-darwin24.5`), `CMAKE_TOOLCHAIN_FILE_<underscored>` (`/osxcross/toolchain.cmake`), `MACOSX_DEPLOYMENT_TARGET=11.0`, `CMAKE_OSX_DEPLOYMENT_TARGET=11.0`, `CC_<underscored>`, `CXX_<underscored>`, `AR_<underscored>`, `RANLIB_<underscored>`, `CARGO_TARGET_<UPPER>_LINKER`, and `CARGO_TARGET_<UPPER>_AR`.

## Zig CMake Toolchains & Python `solix_build.py` Strategies

To support Zig-based C/C++ cross-compilation, `write_zig_toolchain_file` (`crates/solix-toolchain/src/commands/build.rs`) translates target triples via `cmake_target_descriptor` into `(CMAKE_SYSTEM_NAME, CMAKE_SYSTEM_PROCESSOR, zig_target)`: `x86_64-linux-gnu.2.28`, `aarch64-linux-gnu.2.28`, `x86_64-windows-gnu`, `x86_64-macos`, and `aarch64-macos`. It generates `zig-cc-<triple>`, `zig-cxx-<triple>`, `zig-ar`, and `zig-ranlib` wrapper scripts alongside `toolchain-<triple>.cmake` configured with `$ORIGIN` (Linux) or `@loader_path` (Darwin) install RPATHs.

In the Python build engine (`crates/solix-toolchain/assets/scripts/solix_build.py`), `_select_release_target_plan` evaluates host capabilities in priority order for each release target triple: native macOS `clang` on Darwin hosts (`native-clang`), `cargo zigbuild` when both `cargo-zigbuild` and `zig` are installed for non-MSVC targets (`zigbuild`), `cargo xwin build` for `-pc-windows-msvc` targets on non-Windows hosts (`cargo-xwin`), system cross-GCC toolchains (`aarch64-linux-gnu-gcc` or `x86_64-w64-mingw32-gcc` with `CARGO_TARGET_<TRIPLE>_LINKER`), and finally `host-cargo` or `explicit-cargo`. Before invoking Cargo, `_ensure_rustup_target` checks `rustup target list --installed` and installs missing target standard libraries automatically unless `SOLIX_NO_AUTO_RUSTUP=1` is set.

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling category overview indexing cross-compilation and packaging contracts.
- [Project Builder (`solix build` Phase 0–6 Orchestrator)](project_builder.md) — Invokes Phase 0 Docker verification and drives per-triple native compilation in Phase 2.
- [Native Cargo (`solix-ffi`) & CMake (`solix::ffi`) Auto-Detection](native_builders.md) — Consumes resolved target triples, `Cross.toml` configs, and Docker/OSXCross images during Cargo and CMake builds.
- [`.slxp` Package Container Format](slxp_container.md) — Stores cross-compiled shared libraries under `bin/<target_triple>/` and records `supported_platforms`.
- [Manifest Schema](../project_config/manifest_schema.md) — Defines `platforms` and `natives.<name>.docker_image` fields in `manifest.yaml`.

### Used By / Referenced From
- [Bundling Index](README.md) — Lists this specification as the normative platform expansion and container matrix contract.
- [Toolchain Build Command](../../toolchain/commands/build.md) — References this specification for `--platform`, `--target`, and Docker container execution behavior.
