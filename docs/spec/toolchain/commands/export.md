# `solix export` — Package & Standalone Binary Export

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/export.rs`](../../../../crates/solix-toolchain/src/commands/export.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix export` command produces distributable release artifacts from a Solix project directory—either a full `.slxp` package archive (`export package`) or a standalone compiled `.slxb` bytecode binary (`export binaries`)—and writes them to a predictable destination path for sharing or deployment.

> [!NOTE]
> For the internal ZIP structure of `.slxp` archives, see [SLXP Container](../../compilation/bundling/slxp_container.md). For `.slxb` section encoding, see [SLXB Format](../../compilation/outputs/slxb_format.md).

## Synopsis

```bash
solix export package [PATH] [OPTIONS]
solix export binaries [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]` (`package`, `binaries`): Optional project root directory containing `manifest.yaml` (default: `.`). One of the two subcommands (`package` or `binaries`) is mandatory.

| Flag / Alias | Value | Default | Scope | Description |
| :--- | :--- | :--- | :--- | :--- |
| `-o`, `--output` | `<PATH>` | `<project_root>/<name>.slxp` (`package`), `<project_root>/<name>.slxb` (`binaries`) | `all` | Destination file path for the exported artifact (parent directories are created automatically). |
| `-p`, `--profile` | `<PROFILE>` | `release` | `all` | Manifest build profile to build or compile (`release`, `debug`, `test`, or custom). |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | `all` | Override the local package store root directory for dependency resolution. |

## Behavioral Workflow

1. **Subcommand Dispatch:** Canonicalizes `[PATH]`, parses `manifest.yaml`, and resolves `--profile` (default `"release"`).
2. **`export package`:** Invokes `execute_build` (`force: true`, `install: false`) to run hooks, compile native subprojects, stage `resources/`, and pack `build/<profile>/<name>.slxp`, then copies that archive to `--output` (creating missing parent directories).
3. **`export binaries`:** Bypasses `.slxp` archive packaging and native bundling, invoking `execute_compile_package_to_output` directly to emit a standalone `.slxb` bytecode container to `--output`.
4. **Output & Exit Codes:** Prints a confirmation naming the package and resolved output path and exits `0`; exits non-zero if `manifest.yaml` is absent, compilation/build fails, or the output file cannot be written.

> [!IMPORTANT]
> `export binaries` emits only the compiled `.slxb` bytecode container and does not bundle external `resources/` or native shared libraries. Use `export package` when distributing projects with native bridges or bundled assets.

## Usage Examples

Export a release `.slxp` package archive into a `dist/` release folder:

```bash
solix export package . --profile release --output dist/my_app-1.0.0.slxp
```

```text
Exported package 'my_app' to 'dist/my_app-1.0.0.slxp'
```

Export a standalone `.slxb` bytecode binary for a debug profile:

```bash
solix export binaries ./services/worker --profile debug -o /tmp/worker-debug.slxb
```

```text
Exported binary 'worker' to '/tmp/worker-debug.slxb'
```

---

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
