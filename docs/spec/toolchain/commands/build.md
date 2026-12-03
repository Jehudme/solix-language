# `solix build` — Declarative Project & Native Packaging (`.slxp`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix build` subcommand orchestrates end-to-end declarative project builds from `manifest.yaml`, compiling any Cargo or CMake native subprojects, staging pre-compiled libraries and resources, compiling Solix sources into `binaries.slxb`, recording SHA-256 native library checksums, and packaging the final `.slxp` (and companion `.slxarc`) archive under `build/<profile>/`. Implemented in [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), it is the standard build driver for multi-file Solix applications and native-backed libraries.

Before emitting any artifacts, `solix build` discovers native subprojects declared in the active profile, verifies that required build tools (such as Docker for containerized native cross-compilation) are reachable, and resets the staging directory under `build/<profile>/stage/`. It then executes `pre_compile` hooks, builds native libraries, stages `bin/` and `resources/`, resolves dependency native libraries, compiles Solix sources via `compile_solix_project_sources`, writes a minimal packaged `manifest.yaml`, packs the `.slxp` ZIP archive (`Stored` for `debug`/`test`, `Deflated` for `release`), and runs `post_compile` hooks.

> [!NOTE]
> For the full phase-by-phase breakdown of staging, hooks, and archive assembly, see [Project Builder](../../compilation/bundling/project_builder.md) and [SLXP Container](../../compilation/bundling/slxp_container.md). Native Cargo/CMake containerization rules are detailed in [Cross Compilation](../../compilation/bundling/cross_compilation.md) and [Native Builders](../../compilation/bundling/native_builders.md).

### Synopsis

```bash
solix build [PATH] [OPTIONS]
```

## Project, Profile & Environment Flags

The optional positional `PATH` argument specifies the project root directory containing `manifest.yaml` and defaults to the current working directory (`"."`). The `--profile <PROFILE>` flag selects which manifest profile to build (`debug`, `release`, or `test`), defaulting to `"release"` when omitted. Once the profile is resolved, `solix build` runs pre-flight environment verification (`verify_build_environment`) to ensure Docker and any required toolchains are available for the discovered native entries.

Passing `--check-env` (which exposes the visible alias `--verify-only`) stops execution immediately after pre-flight environment verification, printing `[check] Pre-flight environment verification passed.` without running hooks, native compilers, or bytecode compilation. This provides a fast readiness check in CI runners and developer workstations.

## Native Target & Platform Filtering

When a project declares native subprojects under `natives:` or `platforms:`, `solix build` expands the profile's platform list into Rust target triples. Two flags narrow or override this matrix at build time: `--platform <TARGET>` and `--target <TRIPLE>`. Passing `--platform <TARGET>` filters the profile's expanded triples by platform family (such as `windows`, `linux`, `darwin`, or `all`, supporting comma-separated values). Passing `--target <TRIPLE>` overrides the target triple list directly with one or more comma-separated Rust target triples or the special token `host` (which resolves to the host machine's triple), taking precedence over both `SOLIX_TARGET_TRIPLE` and `manifest.yaml` platform filters.

Both flags also govern which dependency native shared libraries are staged into `build/<profile>/stage/bin/` from upstream `.slxp` dependencies, ensuring that cross-compiled packages only bundle the native binaries matching the requested target platforms.

## Bytecode Codegen & Store Installation Flags

Although bytecode compilation settings normally come from the selected `manifest.yaml` profile, `solix build` exposes direct CLI overrides for rapid testing and inspection. Passing `--kind <KIND>` overrides the target kind (`executable` or `library`) and applies its default `embed_ast` and `strip_dead_code` settings. Passing `--jit <MODE>` overrides the Cranelift JIT compilation mode (`off`, `tiered`, or `eager`) stamped into the compiled binary.

Metadata embedding and dead-code elimination can be toggled explicitly with the mutually exclusive pairs `--embed-ast` / `--no-embed-ast` (controlling `SLXAST01` export metadata) and `--strip-dead-code` / `--no-strip-dead-code` (controlling pre-emission dead-code pruning). Passing `--disasm` emits a human-readable bytecode disassembly file at `build/<profile>/<name>.slxasm` alongside the packaged `.slxp` archive.

Finally, `-i` / `--install` (which exposes the visible alias `--sync`) automatically installs the built package archive into the local package store (`~/.solix/packages/<name>-<profile>@<version>/`) immediately after packaging and post-compile hooks complete. Passing `-f` / `--force` overwrites an existing installation of the same package name, profile, and version in the local store.

> [!IMPORTANT]
> If a project's `manifest.yaml` declares `pre_compile` or `post_compile` hooks, `solix build` executes them via `sh -c` (or `cmd /S /C` on Windows) with `SOLIX_PROJECT_ROOT`, `SOLIX_PROFILE`, `SOLIX_BIN`, `SOLIX_STAGE_DIR`, `SOLIX_CACHE_DIR`, and (for post-compile) `SOLIX_OUTPUT_SLXARC` exported in the environment.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents top-level `clap` parsing and command routing.
- [Project Builder](../../compilation/bundling/project_builder.md) — Specifies the full Phase 0–6 declarative build pipeline.
- [SLXP Container](../../compilation/bundling/slxp_container.md) — Defines the `.slxp` ZIP archive layout emitted under `build/<profile>/`.
- [Cross Compilation](../../compilation/bundling/cross_compilation.md) — Details the `--platform`, `--target`, and Docker cross-compilation matrix.
- [Native Builders](../../compilation/bundling/native_builders.md) — Explains Cargo and CMake native subproject compilation.
- [Package Store](../store/package_store.md) — Describes the local store destination used by `-i` / `--install`.

### Used By / Referenced From
- [Commands Index](README.md) — Lists `solix build` as the declarative project and native packaging command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Demonstrates building and installing projects with `solix build`.
