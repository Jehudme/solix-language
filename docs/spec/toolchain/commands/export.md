# `solix export` — Package & Standalone Binary Export

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/export.rs`](../../../../crates/solix-toolchain/src/commands/export.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix export` command produces distributable artifacts from a Solix project directory—either a full `.slxp` package archive (`export package`) or a standalone compiled `.slxb` bytecode binary (`export binaries`)—and writes them to a clean, predictable destination path for sharing, release publishing, or deployment. Unlike `solix build`, which leaves profile-scoped artifacts nested inside `build/<profile>/`, `solix export` places the final artifact directly at a user-specified output path or in the project root.

Mechanically, `execute_export` in [`crates/solix-toolchain/src/commands/export.rs`](../../../../crates/solix-toolchain/src/commands/export.rs) requires one of two subcommands: `package` or `binaries`. Both subcommands canonicalize the project directory, locate and parse `manifest.yaml` (or `manifest.toml`), and resolve the target build profile (defaulting to `"release"`). For `export package`, the driver runs the full [Project Builder](../../compilation/bundling/project_builder.md) pipeline via `execute_build` and copies the resulting `build/<profile>/<name>.slxp` archive to the destination. For `export binaries`, it bypasses archive bundling and invokes `execute_compile_package_to_output` directly to emit a standalone `.slxb` binary container.

> [!NOTE]
> For the internal ZIP structure, manifest embedding, and native library layout of `.slxp` archives, see [SLXP Container](../../compilation/bundling/slxp_container.md). For `.slxb` section encoding and symbol tables, see [SLXB Format](../../compilation/outputs/slxb_format.md).

Both subcommands create any missing parent directories for `-o, --output` automatically before writing or copying the exported artifact, and print a confirmation line naming the package and resolved output path.

## Synopsis & Export Subcommands

```bash
solix export package [PATH] [-o, --output <PATH>] [-p, --profile <PROFILE>] [--pkg-dir <DIR>]
solix export binaries [PATH] [-o, --output <PATH>] [-p, --profile <PROFILE>] [--pkg-dir <DIR>]
```

Unlike `run`, `install`, or `uninstall`, `solix export` does not accept a top-level fallback without a subcommand; callers must specify either `package` or `binaries`. In both subcommands, `[PATH]` is optional and defaults to the current working directory (`.`), which must contain a valid `manifest.yaml` (or `manifest.toml`).

In `solix export package [PATH]` mode, `execute_export_package` invokes `execute_build` with `force: true` and `install: false` for the selected profile, verifies that `build/<profile>/<name>.slxp` was produced, and copies it to the destination path. Because `execute_build` runs the complete project build lifecycle, exported `.slxp` packages include compiled Solix bytecode, staged `resources/`, native shared libraries, and manifest metadata.

In `solix export binaries [PATH]` mode, `execute_export_binaries` invokes `execute_compile_package_to_output` directly without building native archive wrappers or `.slxp` ZIP containers, emitting a standalone `.slxb` bytecode container to the destination path.

## Flag Reference & Output Resolution

The `-o, --output <PATH>` flag sets the destination file path for the exported artifact. When `--output` is omitted, `export package` defaults to `<project_root>/<name>.slxp` and `export binaries` defaults to `<project_root>/<name>.slxb`, where `<name>` is `manifest.configuration.name`. Whenever an explicit `--output` path includes parent directories that do not yet exist, `solix export` creates them via `fs::create_dir_all` before copying or emitting the file.

The `-p, --profile <PROFILE>` flag selects which profile in `manifest.yaml` to build or compile, defaulting to `"release"` when omitted. This controls profile-specific optimization levels, entrypoints, source sets, and dependency resolution.

The `--pkg-dir <DIR>` flag overrides the local [Package Store](../store/package_store.md) root directory passed to `execute_build` (in `export package`) or `execute_compile_package_to_output` (in `export binaries`), enabling deterministic dependency resolution against isolated or CI-specific package stores.

> [!IMPORTANT]
> Because `export binaries` delegates to `execute_compile_package_to_output` rather than `execute_build`, it emits only the compiled `.slxb` bytecode container and does not bundle external `resources/` directories or native shared libraries into a `.slxp` archive. Use `export package` when distributing projects with native bridges or bundled assets.

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI argument parsing and subcommand dispatch.
- [Package Store](../store/package_store.md) — Describes the local dependency store overridden by `--pkg-dir`.
- [Project Builder](../../compilation/bundling/project_builder.md) — Specifies the full build pipeline invoked by `solix export package`.
- [SLXP Container](../../compilation/bundling/slxp_container.md) — Details the `.slxp` ZIP archive format produced by `export package`.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Details the `.slxb` binary container format emitted by `export binaries`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix export` as the package and standalone binary export command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix export` in the beginner CLI workflow guide.
