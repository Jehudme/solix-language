# `solix install` — Local Store, Bundled Stdlib & VS Code Installation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix install` command populates the local Solix environment by installing `.slxp` (or `.slxarc`) package archives, building and installing project directories, placing standalone `.slxb` executables into `~/.solix/bin/`, extracting bundled first-party packages, or installing the official Solix editor extension. It serves as the single entry point for registering local artifacts so downstream `solix compile`, `solix build`, and `solix run` invocations can resolve dependencies by name and version without hardcoded filesystem paths.

Mechanically, `execute_install` in [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs) dispatches between explicit subcommands (`package` and `binaries`), asset-installation flags (`--vscode` and `--bundled`), and direct path installation (`solix install <PATH>`). When installing a package archive or `.slxb` into the package store, `install_package_artifact` computes its SHA-256 digest, validates host platform compatibility for archives, creates the canonical `<name>-<profile>@<version>` folder under the [Package Store](../store/package_store.md), warms the [Package Cache](../store/package_cache.md) with the primary binary when present, and records full metadata in [Local Registry](../store/registry.md).

> [!NOTE]
> When `--bundled` is passed, `solix install` delegates to [Bundled Bootstrap](../store/bundled_bootstrap.md) to extract embedded first-party packages such as the Solix standard library (`solix`) directly from the toolchain binary into the local store.

If an identically named package, profile, and version (or standalone binary file) already exists in the target store, `solix install` aborts to prevent accidental overwrites unless `-f, --force` is supplied.

## Synopsis & Installation Modes

```bash
solix install [PATH] [--bundled] [--vscode] [-f, --force] [--profile <PROFILE>] [--pkg-dir <DIR>]
solix install package <PATH> [-f, --force] [--profile <PROFILE>] [--pkg-dir <DIR>]
solix install binaries <PATH> [-f, --force] [--profile <PROFILE>] [--pkg-dir <DIR>]
```

In `solix install package <PATH>` mode (and when `solix install <PATH>` is given a directory or archive), `<PATH>` may be either a prebuilt `.slxp`/`.slxarc` archive or a project directory containing `manifest.yaml`. If `<PATH>` is a directory, the driver invokes `execute_build` for the resolved profile (defaulting to `release`), locates the generated `build/<profile>/<name>.slxp` (or `.slxarc`) archive, and installs it into `~/.solix/packages/<name>-<profile>@<version>/` while recording the project directory as `source` in `registry.json`. For `.slxp` archives, the installer also copies a dual-extension sibling file (`.slxarc`/`.slxp`) for container compatibility and warms `FilesystemPackageCache`.

In `solix install binaries <PATH>` mode, `<PATH>` must point to a compiled `.slxb` binary container. Unlike `install package` (which places `.slxb` artifacts into `~/.solix/packages/`), `install binaries` resolves the binary store directory—`~/.solix/bin/` by default, or `$SOLIX_BIN_DIR`, `$SOLIX_HOME/bin`, or `<pkg-dir>/bin`—copies `<binary_name>.slxb` there, and registers a `binaries` record in `registry.json` with `binary_name` derived from `program.package_name` (falling back to the file stem).

In direct `solix install [PATH]` mode without a subcommand, `--vscode` and `--bundled` act as standalone modes, and omitting both `<PATH>` and those flags returns an error prompting for a path or `--bundled`.

## Flag Reference & Store Resolution

The `--bundled` flag extracts all bundled first-party default packages embedded in the toolchain binary into the resolved package store directory and prints the count of installed packages. The `--vscode` flag conflicts with `<PATH>` and locates the bundled `solix-language.vsix` extension (respecting `SOLIX_VSCODE_VSIX_PATH`), then invokes `code`, `codium`, or `cursor` with `--install-extension` (and `--force` if requested). If none of those editor CLIs are found on `PATH`, `solix install --vscode` prints manual VSIX installation instructions with the resolved `.vsix` path; see [VS Code Extension](../services/vscode/extension.md) for extension packaging details.

The `-f, --force` flag permits overwriting an existing package entry (`<name>-<profile>@<version>`) in the package store, an existing `<binary_name>.slxb` in the binary store, existing bundled packages under `--bundled`, or an existing/newer editor extension under `--vscode` (where editors otherwise reject downgrades).

The `--profile <PROFILE>` flag sets the target build profile when building a project directory (defaulting to `"release"`) or overrides the recorded `build_profile` when installing an archive or binary. For `.slxp`/`.slxarc` archives where `--profile` is omitted, the installer defaults to `"release"` unless the manifest defines exactly one non-`release` profile, in which case that single profile is selected.

The `--pkg-dir <DIR>` flag overrides the local package store root directory (normally `~/.solix/packages/` or `$SOLIX_HOME/packages`). For `install binaries`, if `--pkg-dir` ends with `packages`, the binary store resolves to its sibling `bin/` directory; otherwise it resolves to `<pkg-dir>/bin/`.

> [!IMPORTANT]
> Installing an `.slxp` or `.slxarc` archive enforces `validate_archive_host_compatibility` before copying files into the store. Archives built exclusively for incompatible host platforms are rejected before modifying `~/.solix/packages/` or `registry.json`.

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI argument parsing and subcommand dispatch.
- [Package Store](../store/package_store.md) — Specifies the `~/.solix/packages/` and `~/.solix/bin/` directory layouts.
- [Package Cache](../store/package_cache.md) — Details `FilesystemPackageCache`, which is warmed during `.slxp` installation.
- [Local Registry](../store/registry.md) — Documents `registry.json` schemas and `PackageRecord` fields updated on install.
- [Bundled Bootstrap](../store/bundled_bootstrap.md) — Explains `--bundled` first-party package extraction mechanics.
- [VS Code Extension](../services/vscode/extension.md) — Details the `.vsix` extension installed by `--vscode`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix install` as the local store, stdlib, and VS Code installation command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix install` in the beginner CLI workflow guide.
