# Project Builder (`solix build` Phase 0–6 Orchestrator)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-toolchain/assets/scripts/solix_build.py`](../../../../crates/solix-toolchain/assets/scripts/solix_build.py), [`crates/solix-common/src/project.rs`](../../../../crates/solix-common/src/project.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Project Builder (`execute_build` and `execute_declarative_build` in `crates/solix-toolchain/src/commands/build.rs`) is the top-level orchestrator behind `solix build`. It reads a project's `manifest.yaml`, resolves a single self-contained `ResolvedProfile` (`debug`, `release`, `test`, or a custom profile), verifies the host and container toolchain environment, executes lifecycle hooks, compiles native Rust and C/C++ subprojects, stages dependencies and static assets, invokes the Solix bytecode compiler, hashes emitted native binaries, and packs the final `.slxp` distribution archive.

Solix enforces strict directory isolation between incremental build caches (`build/.cache/`) and ephemeral per-profile staging trees (`build/<profile>/stage/`). Every build wipes and recreates `build/<profile>/stage/` before staging any artifact so stale binaries, deleted resources, or leftover libraries from earlier profile configurations can never leak into a packaged `.slxp` container. Meanwhile, expensive native build trees (`build/.cache/cargo-docker/`, `build/.cache/cmake-docker/`, and generated `Cross.toml` overrides under `build/.cache/cross/`) persist across builds to preserve incremental compilation speed.

> [!NOTE]
> For the CLI argument definitions (`--profile`, `--platform`, `--target`, `--check-env`, `--install`, `--force`, and compiler overrides), see the [Toolchain Build Command](../../toolchain/commands/build.md). For how `ResolvedProfile` derives optimization and linking defaults from `manifest.yaml`, see [Profiles](../project_config/profiles.md) and [Optimization Presets](../project_config/optimization_presets.md).

Alongside the native Rust orchestrator in `build.rs`, the repository ships a two-tier Python build engine at `crates/solix-toolchain/assets/scripts/solix_build.py`. Tier 1 exposes composable build primitives (`load_manifest`, `prepare_staging_dirs`, `detect_native_projects`, `compile_rust_project`) with `BuildError` diagnostic panels, while Tier 2 (`auto_build`) implements turnkey multi-target orchestration with Zig (`cargo-zigbuild`), `cargo-xwin`, and system cross-linkers for legacy build-script integrations.

## Build Pipeline Overview & Workspace Layout

```mermaid
flowchart TD
    Manifest["manifest.yaml + CLI BuildArgs"] --> Resolve["Resolve Profile & Discover Native Entries"]
    Resolve --> P0["Phase 0: verify_build_environment (Docker daemon + cross check)"]
    P0 -- "--check-env" --> DoneCheck["Exit 0 (Environment OK)"]
    P0 --> Wipe["Wipe & Recreate build/{profile}/stage/ (preserve build/.cache/)"]
    Wipe --> P1["Phase 1: pre_compile hooks & precompiled libraries check"]
    P1 --> P2["Phase 2: Cargo/CMake natives -> stage/bin/{triple}/, copy bin/ & resources/, stage dep natives"]
    P2 --> P3["Phase 3: Solix Compiler -> stage/binaries.slxb (+ optional .slxasm outside stage)"]
    P3 --> P4["Phase 4: SHA-256 hash stage/bin/ -> rewrite binaries.slxb + slim stage/manifest.yaml"]
    P4 --> P5["Phase 5: Pack build/{profile}/{name}.slxp & mirror .slxarc"]
    P5 --> P6["Phase 6: post_compile hooks & optional --install to package store"]
```

```text
<project_root>/build/
├── .cache/                              # Persistent across builds (incremental speed)
│   ├── cargo-docker/                    # Shared Cargo target cache for cross containers
│   ├── cmake-docker/                    # Persistent CMake/dockcross build trees
│   └── cross/
│       └── Cross.<entry>.<triple>.toml  # Generated Cross.toml overrides (CROSS_CONFIG)
└── <profile>/                           # e.g. release/, debug/, test/
    ├── <name>.slxp                      # Final packaged archive (Stored for debug/test, Deflated otherwise)
    ├── <name>.slxarc                    # Mirror copy of <name>.slxp for archive compatibility
    ├── <name>.slxasm                    # Optional disassembly (copied out, never packed into .slxp)
    └── stage/                           # Ephemeral: wiped & recreated on every build
        ├── manifest.yaml                # Slim single-profile manifest + native_library_checksums
        ├── binaries.slxb                # Compiled Solix bytecode (+ embedded checksums)
        ├── bin/
        │   └── <target_triple>/         # Native .so/.dll/.dylib + staged dependency libs
        └── resources/                   # Non-dotfile assets copied from project_root/resources/
```

## Manifest Resolution & Workspace Isolation

Execution begins in `execute_build` by canonicalizing `BuildArgs::path` via `solix_common::canonicalize_host_path`, which also strips Windows verbatim path prefixes (`\\?\` and `\\?\UNC\`) so downstream tools such as CMake and MSBuild receive standard host paths. The builder locates the manifest via `find_manifest_path(&project_root)`, parses it into `ProjectManifest`, and resolves the active profile name in `resolve_cli_profile`: explicit `--profile <name>` takes precedence, followed by `--release`, `--test`, `--debug`, and finally `"release"` when no flag is supplied. Calling `ProjectManifest::resolve_profile` yields a `ResolvedProfile` containing resolved `entrypoint`, `kind`, `opt_level`, `is_static`, `verify_checksum`, `sources`, `platforms`, `pre_compile`, `post_compile`, `dependencies`, `natives`, `dynamic_libraries`, and `libraries`.

Before executing any build step, `execute_declarative_build` establishes the workspace directory hierarchy under `project_root/build/`. The shared cache root `build/.cache/` holds persistent native target directories and generated container configurations, whereas `build/<profile>/` holds the profile outputs (`<name>.slxp`, `<name>.slxarc`, and optional `<name>.slxasm` disassembly) alongside the ephemeral `build/<profile>/stage/` directory. If `stage/` already exists, `fs::remove_dir_all(&stage_dir)` removes it completely before `stage/bin/` and `stage/resources/` are created.

## Phase 0: Pre-Flight Environment Verification

Phase 0 (`verify_build_environment`) inspects the project's native surface before any hook or compiler runs. It calls `discover_native_entries` to build a list of `ResolvedNativeEntry` records from `resolved_profile.natives`, resolving each entry's directory (defaulting to `natives/<name>` unless `path` is specified), backend (`NativeBackend::Cargo` or `NativeBackend::Cmake`), native profile, target triples, feature flags, and optional `docker_image`.

When `native_entries` is empty, Phase 0 identifies the project as a pure Solix archive, expands `resolved_profile.platforms` via `expand_platforms_to_triples`, and passes verification without requiring Docker. When one or more native entries are present, Phase 0 calls `verify_docker_daemon_active()`—which executes `docker version --format "{{.Server.Version}}"`—and fails immediately with an actionable diagnostic if Docker is missing from `PATH` or the daemon is unreachable. For every `NativeBackend::Cargo` entry, Phase 0 additionally verifies that the `cross` executable is available on `PATH` (augmented with `~/.cargo/bin`) and logs the resolved container image for each target triple. Passing `--check-env` terminates execution cleanly immediately after Phase 0.

> [!IMPORTANT]
> When `native_entries` is non-empty, Phase 0 mandates an active Docker daemon and, for Cargo subprojects, `cross` on `PATH`. See [Cross-Compilation & Container Matrix](cross_compilation.md) for the exact image selection and OSXCross provisioning rules.

## Phase 1: Pre-Compile Hooks & External Library Checks

If `resolved_profile.pre_compile` is non-empty, Phase 1 executes each configured shell command sequentially with `current_dir` set to `project_root`. On Unix, commands run via `sh -c "<command>"`; on Windows, `cmd /S /C "<command>"` is invoked with `raw_arg` so embedded quotes are preserved without extra backslash escaping. Each hook receives five environment variables constructed by `build_hook_environment`: `SOLIX_PROJECT_ROOT`, `SOLIX_PROFILE`, `SOLIX_BIN` (resolved path to the `solix` executable), `SOLIX_STAGE_DIR`, and `SOLIX_CACHE_DIR`. Any non-zero exit status aborts the build immediately.

Immediately following `pre_compile` hooks, the builder validates `resolved_profile.libraries`—external pre-compiled shared libraries required by the profile that are not built by `resolved_profile.natives`. For every target triple expanded from `resolved_profile.platforms`, `check_precompiled_library_exists` probes `project_root/bin/<triple>/` for exact filenames as well as platform-prefixed/suffixed stems (`lib<base>.so`, `<base>.dll`, `lib<base>.dylib`, and versioned `.so.*` files). Missing any declared pre-compiled library aborts the build before native or Solix compilation begins.

## Phase 2: Native Compilation, Asset Staging & Dependency Propagation

Phase 2 compiles every `ResolvedNativeEntry` through `compile_cargo_native` or `compile_cmake_native`, writing platform-qualified shared libraries directly into `stage/bin/<triple>/` as specified in [Native Builders](native_builders.md). Next, `copy_project_tree_filtered` copies pre-existing project artifacts from `project_root/bin/` into `stage/bin/`—filtering strictly to `.slxb`, `.slxarc`, and `.so`/`.dll`/`.dylib` files while skipping dotfiles—and copies all non-dotfile entries from `project_root/resources/` into `stage/resources/` as detailed in [Packaged Resources & `res://` URI Model](resource_staging.md).

Once local native and resource artifacts are staged, `stage_dependency_native_libraries` walks the transitive dependency graph in the local package store (`ClientModuleSolver`). For each dependency `.slxp` or `.slxarc` archive, it inspects packaged native shared libraries and verifies that all `required_platforms` are covered unless `platforms` includes `"all"` without an explicit `--target` or `--platform` CLI override and the host platform is covered (in which case missing non-host targets are logged and omitted). When `resolved_profile.is_static` is `true`, the builder extracts dependency shared libraries into `stage/bin/`, skipping unqualified duplicates when a platform-qualified library with the same filename is already present and validating every archive entry path with `validate_archive_relative_path`. Regardless of static or dynamic linking, all `dynamic_libraries` and `natives` keys declared by transitive dependencies are merged into `resolved_profile.dynamic_libraries`.

## Phase 3: Solix Bytecode Compilation

Before invoking the compiler, the builder applies any CLI overrides from `BuildArgs` onto the mutable `resolved_profile`: `--kind` calls `apply_target_kind_defaults`, `--embed-ast` / `--no-embed-ast` toggles `embed_ast`, `--strip-dead-code` / `--no-strip-dead-code` toggles `strip_dead_code`, `--jit` overrides `jit_mode`, and `--disasm` enables `emit_disassembly`.

`compile_solix_project_sources` then resolves every directory or file path in `resolved_profile.sources`, recursively collects all `.slx` source files via `collect_slx_sources_recursively`, and gathers any `.slxb` or `.slxarc` libraries present in `stage/bin/`. It translates `resolved_profile.dependencies` into CLI dependency specs and invokes `execute_compile_source_with_resolved` with `output` set to `stage/binaries.slxb`, `link` set to `"static"` or `"dynamic"`, and `no_verify` set to `!resolved_profile.verify_checksum`. If `emit_disassembly` is enabled and `stage/binaries.slxasm` is emitted, the builder copies it out to `build/<profile>/<name>.slxasm` and deletes the staged copy so disassembly text is never bundled inside the `.slxp` archive.

> [!NOTE]
> For details on the internal compiler phases (`DependencyPhase` through `Emitter` and `StaticLinker`) invoked during Phase 3, see the [Compilation Pipeline](../pipeline/README.md) and [SLXB Binary Format](../outputs/slxb_format.md).

## Phases 4–6: Integrity Hashing, Slim Manifest, Packaging & Post-Compile Hooks

Immediately after Solix bytecode emission, `collect_native_checksums_and_platforms` walks `stage/bin/` recursively in sorted order, computes the SHA-256 hex digest (`sha256_file`) of every `.so`, `.dll`, and `.dylib` file keyed as `"bin/<rel_path>"`, and derives `supported_platforms` from the directory prefixes (`["universal"]` when no native libraries are staged, or the canonicalized platform IDs, falling back to `host_platform_id()` if only unqualified libraries exist). When checksums are non-empty, the builder reads `stage/binaries.slxb` back into `BinaryProgram`, writes `native_library_checksums`, and re-serializes `stage/binaries.slxb`.

Next, the builder constructs a pruned `ProjectManifest` for `stage/manifest.yaml`: it clears `extra_fields`, embeds `native_library_checksums`, `supported_platforms`, and `dynamic_libraries`, and replaces `profiles` with a single-entry map containing only the active profile's `entrypoint`, `kind`, `dependencies`, and `dynamic_libraries`. Removing old `build/<profile>/<name>.slxp` and `.slxarc` outputs, it calls `SlxpPackage::pack_directory_with_compression` using `CompressionMethod::Stored` for `debug` and `test` profiles (optimizing iteration speed) and `CompressionMethod::Deflated` for all other profiles, then mirrors `<name>.slxp` to `<name>.slxarc` for archive compatibility.

If `resolved_profile.post_compile` is non-empty, the builder executes Phase 4 (`post_compile` hooks) using the same shell runner and environment variables as `pre_compile`, plus `SOLIX_OUTPUT_SLXARC` pointing to `build/<profile>/<name>.slxarc`. Finally, if `--install` was passed on the CLI, `install_package_artifact` installs the packaged archive into the local package store.

> [!CAUTION]
> `pre_compile` and `post_compile` hooks execute arbitrary host shell commands (`sh -c` or `cmd /S /C`) with full user privileges in `project_root`. Never build untrusted projects without inspecting `manifest.yaml` hook arrays first.

## References

### Uses / Redirects To
- [Bundling Index](README.md) — Parent bundling category overview indexing all packaging and cross-compilation specifications.
- [`.slxp` Package Container Format](slxp_container.md) — Defines the deterministic ZIP structure, slim `manifest.yaml` contract, and extraction cache consumed at the end of the build.
- [Native Cargo (`solix-ffi`) & CMake (`solix::ffi`) Auto-Detection](native_builders.md) — Specifies how `compile_cargo_native` and `compile_cmake_native` compile `natives/` subprojects into `stage/bin/<triple>/`.
- [Packaged Resources & `res://` URI Model](resource_staging.md) — Documents how `resources/` is copied during Phase 2 and protected against Zip-Slip traversal.
- [Cross-Compilation & Container Matrix](cross_compilation.md) — Details `--platform` and `--target` expansion, Docker daemon checks, `Cross.toml` generation, and OSXCross image builds.
- [Manifest Schema](../project_config/manifest_schema.md) — Defines the `ProjectManifest`, `ProfileConfig`, and `NativeTargetConfig` fields parsed at the start of `execute_build`.
- [Profiles](../project_config/profiles.md) — Explains `ResolvedProfile` resolution and optimization/target-kind defaults.

### Used By / Referenced From
- [Bundling Index](README.md) — Lists this specification as the primary Phase 0–6 build pipeline reference.
- [Toolchain Build Command](../../toolchain/commands/build.md) — Delegates declarative build orchestration, hooks, and packaging semantics to this specification.
