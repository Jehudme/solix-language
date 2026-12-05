# `solix install` — Local Store, Bundled Stdlib & VS Code Installation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix install` command populates the local Solix environment by installing `.slxp` (or `.slxarc`) package archives, building and installing project directories, placing standalone `.slxb` executables into `~/.solix/bin/`, extracting bundled first-party packages, or installing the official Solix editor extension for VS Code, VSCodium, or Cursor.

> [!NOTE]
> When `--bundled` is passed, `solix install` delegates to [Bundled Bootstrap](../store/bundled_bootstrap.md) to extract embedded first-party packages (such as `solix`) directly from the toolchain binary into the local store.

## Synopsis

```bash
solix install [PATH] [OPTIONS]
solix install package <PATH> [OPTIONS]
solix install binaries <PATH> [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]` (`install`): Path to a `.slxb` binary, `.slxp`/`.slxarc` archive, or project directory. Required unless `--bundled` or `--vscode` is set.
- `<PATH>` (`install package`): Required path to a `.slxp`/`.slxarc` archive or project directory containing `manifest.yaml`.
- `<PATH>` (`install binaries`): Required path to a standalone compiled `.slxb` binary container.

| Flag / Alias | Value | Default | Scope | Description |
| :--- | :--- | :--- | :--- | :--- |
| `--bundled` | flag | `false` | `install` | Extract all bundled first-party default libraries from the toolchain binary into the local package store. |
| `--vscode` | flag | `false` | `install` | Install the bundled `solix-language.vsix` extension into VS Code, VSCodium, or Cursor. Conflicts with `<PATH>`. |
| `-f`, `--force` | flag | `false` | `all` | Overwrite an existing package, standalone binary, bundled package, or editor extension version. |
| `--profile` | `<PROFILE>` | `release` | `all` | Target build profile when building a project directory, or override the recorded `build_profile` for archives/binaries. |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | `all` | Override the local package store root (`binaries` resolves to sibling `bin/` if ending in `packages`, else `<DIR>/bin/`). |

## Behavioral Workflow

1. **Mode Dispatch:**
   - **`install package <PATH>` (and direct `install <PATH>` for archives/directories):** If `<PATH>` is a directory, invokes `solix build` for `--profile` (default `release`) and locates `build/<profile>/<name>.slxp`. Validates host platform compatibility via `validate_archive_host_compatibility`, computes SHA-256 digests, installs into `~/.solix/packages/<name>-<profile>@<version>/` (keeping dual `.slxp`/`.slxarc` compatibility), warms `FilesystemPackageCache`, and registers the record in `registry.json`. For archives where `--profile` is omitted, defaults to `"release"` unless the manifest defines exactly one non-`release` profile.
   - **`install binaries <PATH>`:** Copies `<binary_name>.slxb` (name derived from `program.package_name`, falling back to file stem) into `~/.solix/bin/` (or `$SOLIX_BIN_DIR`, `$SOLIX_HOME/bin`, or derived from `--pkg-dir`) and records a `binaries` entry in `registry.json`.
   - **`--bundled` / `--vscode`:** `--bundled` extracts all embedded first-party packages and prints the installed count. `--vscode` locates `solix-language.vsix` (respecting `SOLIX_VSCODE_VSIX_PATH`) and runs `code`, `codium`, or `cursor` with `--install-extension` (plus `--force` when set), or prints manual installation instructions if none are on `PATH`.
2. **Collision Protection & Exit Codes:** Aborts with a non-zero exit code if an identical `<name>-<profile>@<version>` or `<binary_name>.slxb` already exists without `-f`/`--force`, if an archive targets an incompatible host platform, or if neither `<PATH>`, `--bundled`, nor `--vscode` is supplied. Exits `0` on successful installation.

## Usage Examples

Build and install a Solix library project from its directory, overwriting any prior version:

```bash
solix install package ./my_math_lib --profile release --force
```

```text
Building Solix project '/path/to/my_math_lib' (profile: release)...
Installed package 'my_math_lib-release@0.1.0' into ~/.solix/packages/
```

Install a standalone compiled `.slxb` executable into `~/.solix/bin/`:

```bash
solix install binaries ./build/release/formatter.slxb
```

```text
Installed binary 'formatter.slxb' into ~/.solix/bin/
```

Re-extract bundled standard library packages or install the official VS Code extension:

```bash
solix install --bundled --force
solix install --vscode
```

```text
Installed 1 bundled package(s) into ~/.solix/packages/
Installed Solix VS Code extension via 'code --install-extension ...'
```

---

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
