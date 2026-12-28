# `solix build`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/build.rs`](../../../../crates/solix-toolchain/src/commands/build.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-23` |

## Summary

The `solix build` subcommand orchestrates end-to-end declarative project builds from `manifest.yaml`: verifying native cross-compilation environments, executing `pre_compile` hooks, compiling Cargo or CMake native subprojects, staging shared libraries and `resources/`, compiling Solix sources into `binaries.slxb`, recording SHA-256 native checksums, packing the `.slxp` (and companion `.slxarc`) archive under `build/<profile>/`, and running `post_compile` hooks.

> [!NOTE]
> For the phase-by-phase breakdown of staging, hooks, and archive assembly, see [Project Builder](../../compilation/bundling/project_builder.md) and [SLXP Container](../../compilation/bundling/slxp_container.md). Native Cargo/CMake containerization rules are detailed in [Cross Compilation](../../compilation/bundling/cross_compilation.md) and [Native Builders](../../compilation/bundling/native_builders.md).

## Synopsis

```bash
solix build [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional project root directory containing `manifest.yaml` (default: `.`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--profile` | `<PROFILE>` | `release` | Target build profile override (`debug`, `release`, `test`, or a custom profile). Takes precedence over shorthand profile flags. |
| `--debug` | flag (hidden shorthand) | `false` | Shorthand for `--profile debug`. Conflicts with `--release` and `--test`. |
| `--release` | flag (hidden shorthand) | `false` | Shorthand for `--profile release`. Conflicts with `--debug` and `--test`. |
| `--test` | flag (hidden shorthand) | `false` | Shorthand for `--profile test`. Conflicts with `--debug` and `--release`. |
| `--platform` | `<FAMILY>` | Profile `platforms` | Filter expanded native build targets by platform (`windows`, `linux`, `macos`, `host`, `universal`; comma-separated). |
| `--target` | `<TRIPLE>` | `None` | Override target triple list with one or more comma-separated Rust triples or `host` (overrides `SOLIX_TARGET_TRIPLE` and manifest platforms). |
| `--pkg-dir` | `<DIR>` (hidden) | `~/.solix/packages` | Override the local package store root directory for dependency resolution and `-i`/`--install`. |
| `-i`, `--install` (`--sync`) | flag | `false` | Automatically install the built `.slxp` archive into the local package store after packaging completes. |
| `-f`, `--force` | flag | `false` | Overwrite an existing package installation of the same name, profile, and version when paired with `--install`. |
| `--check-env` (`--verify-only`) | flag | `false` | Run pre-flight environment and toolchain verification only, then exit without building. |
| `--jit` | `<off\|tiered\|eager>` | Profile default | Override Cranelift JIT compilation mode stamped into compiled bytecode functions. |
| `--thread-mode` | `<os\|fiber>` | Profile default (`os`) | Stamp preferred guest `new Thread()` execution mode into compiled `.slxb` header flags (`FLAG_THREAD_MODE_FIBER`). |
| `--heap-size` | `<SIZE>` | Profile default (`None`) | Stamp recommended dynamic heap size hint (e.g. `64MB`, `256MB`, `1GB`) into compiled SLXB 1.6+ headers. |
| `--rate-limit` | `<OPS_PER_SEC>` | Profile default (`None`) | Stamp recommended bytecode rate limit (ops per second; must be `> 0`) into compiled SLXB 1.7+ headers. |
| `--kind` | `<executable\|library>` | Profile default | Override compilation target kind and apply its default `embed_ast` and `strip_dead_code` rules. |
| `--embed-ast` / `--no-embed-ast` | mutually exclusive flags | Profile / kind default | Force embedding or omitting `SLXAST01` export AST metadata in the compiled binary. |
| `--strip-dead-code` / `--no-strip-dead-code` | mutually exclusive flags | Profile / kind default | Force enabling or disabling pre-emission AST dead-code pruning (requires a valid local or dependency entrypoint). |
| `--docs` / `--no-docs` | mutually exclusive flags | Profile default (`false`) | Force enabling or disabling bundling package `docs/` into the built `.slxp` archive. |
| `--disasm` | flag | `false` | Emit human-readable bytecode disassembly (`build/<profile>/<name>.slxasm`) alongside the packaged archive. |
| `--log-level` | `<off\|error\|warn\|info\|debug\|trace>` | Profile default (`warn`) | Override compiler and runtime `tracing` log verbosity (`SOLIX_LOG` env fallback). |
| `--log-file` | `<PATH>` | None | Mirror logs to a file in addition to console (`stderr`). |
| `--log-format` | `<text\|txt\|json>` | `text` *(inferred from `.json`)* | Format for exported log files. |
| `--deny-warnings` | flag | `false` | Treat emitted warnings as fatal build errors. |
| `-D`, `--flag` | `<NAME>` *(repeatable)* | None | Define a compilation flag for `@Conditional` (`__<PROFILE>_PROFILE` is auto-injected). |
| `--log-file` | `<PATH>` | Console (`stderr`) | Write structured compiler and runtime logs to a file instead of `stderr`. |
| `--deny-warnings` | flag | `false` | Treat emitted `W01xx`–`W04xx` warning diagnostics as fatal build errors. |

## Behavioral Workflow

1. **Manifest & Profile Resolution:** `execute_build` canonicalizes `[PATH]`, locates `manifest.yaml` (or legacy `manifest.toml`), and resolves the active profile in precedence order: explicit `--profile`, then `--release`, `--test`, `--debug`, and finally `"release"` when none is supplied.
2. **Incremental Fingerprint Check:** Unless `-f`/`--force` is set, `execute_build` computes `build/<profile>/.build_fingerprint.json` (Solix version, resolved profile config, `manifest.yaml` and `solix.lock` SHA-256 digests, sorted source/bin/native file stamps, and output `.slxp` stamp). If the fingerprint and output `.slxp` match, it prints `Up to date` and exits `0` immediately. Per-subproject `natives/<name>/.native_fingerprint.json` files similarly skip spawning `cargo`/`cmake` when only `.slx` sources change.
3. **Pre-Flight Environment Check:** Native entries under `natives:` are discovered and target triples are computed from `--target`, `--platform`, and profile `platforms`. If `--check-env` (`--verify-only`) is set, the command validates required native toolchains/Docker availability, prints `[check] Pre-flight environment verification passed.`, and exits `0`.
4. **Hooks, Native Build & Staging:** The staging folder `build/<profile>/stage/` is reset. `pre_compile` shell hooks run via `sh -c` (or `cmd /S /C` on Windows) with `SOLIX_PROJECT_ROOT`, `SOLIX_PROFILE`, `SOLIX_BIN`, `SOLIX_STAGE_DIR`, and `SOLIX_CACHE_DIR` exported. Cargo/CMake native subprojects are compiled (resolving local `crates/solix-ffi` and `ffi/c` SDKs when present, or restoring from `build/.cache/native_stage/` when `.native_fingerprint.json` matches), shared libraries and `resources/` are staged, and upstream dependency native libraries matching the active target triples are collected.
5. **Bytecode Compilation, Packaging & Post-Hooks:** Exact semantic dependency versions (e.g. `"4.0.1"`) are resolved literally via `ClientModuleSolver::resolve_exact_container_path` before falling back to compatible range resolution (`resolve_compatible`), ensuring `solix.lock` and static-linker SHA-256 verification stay pinned to the declared version. Solix sources are compiled into `binaries.slxb` with native library SHA-256 digests recorded, a packaged `manifest.yaml` is written, and the archive is packed (`Stored` for `debug`/`test`, `Deflated` for `release`) to `build/<profile>/<name>.slxp`, then `build/<profile>/.build_fingerprint.json` is saved. `post_compile` hooks then run with `SOLIX_OUTPUT_SLXARC` additionally exported. If `-i`/`--install` is set, the archive is installed into `~/.solix/packages/<name>-<profile>@<version>/`. Exits `0` on success and non-zero on verification, hook, native compiler, Solix compiler, or packaging failure.

## Usage Examples

Build the default `release` profile and install the resulting `.slxp` package into the local store:

```bash
solix build --install --force
```

```text
Building Solix project '/path/to/my_app' (profile: release)...
Packaged 'build/release/my_app.slxp' (42.1 KiB)
Installed package 'my_app-release@0.1.0' into ~/.solix/packages/
```

Build the `debug` profile for the host architecture only and emit bytecode disassembly:

```bash
solix build --debug --target host --disasm
```

```text
Building Solix project '/path/to/my_app' (profile: debug)...
Packaged 'build/debug/my_app.slxp' (58.4 KiB)
Wrote disassembly to 'build/debug/my_app.slxasm'
```

Verify Docker and cross-compilation toolchain readiness in CI without compiling:

```bash
solix build ./my_native_lib --profile release --platform linux --check-env
```

```text
[check] Pre-flight environment verification passed.
```

> [!NOTE]
> Native CMake bridges default to containerized Docker builds for cross-compilation, or compile directly on the host with `cmake` when `docker: false` is configured under `natives.<name>` for the host target triple.

---

## References

### Uses / Redirects To
- [Commands Index](README.md): Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md): Documents top-level `clap` parsing and command routing.
- [Project Builder](../../compilation/bundling/project_builder.md): Specifies the full Phase 0–6 declarative build pipeline.
- [SLXP Container](../../compilation/bundling/slxp_container.md): Defines the `.slxp` ZIP archive layout emitted under `build/<profile>/`.
- [Cross Compilation](../../compilation/bundling/cross_compilation.md): Details the `--platform`, `--target`, and Docker cross-compilation matrix.
- [Native Builders](../../compilation/bundling/native_builders.md): Explains Cargo and CMake native subproject compilation.
- [Package Store](../store/package_store.md): Describes the local store destination used by `-i` / `--install`.

### Used By / Referenced From
- [Commands Index](README.md): Lists `solix build` as the declarative project and native packaging command.
- [CLI Overview Guide](../../../guide/03_cli_overview.md): Demonstrates building and installing projects with `solix build`.
