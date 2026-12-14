# `solix install` — Local Store, Bundled Stdlib & VS Code Installation

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix install` command populates the local Solix environment by installing `.slxp` (or `.slxarc`) package archives, building and installing project directories, placing standalone `.slxb` executables into `~/.solix/bin/`, or installing the official Solix editor extension for VS Code, VSCodium, or Cursor.

## Synopsis

```bash
solix install [PATH] [OPTIONS]
solix install package <PATH> [OPTIONS]
solix install binaries <PATH> [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]` (`install`): Path to a `.slxb` binary, `.slxp`/`.slxarc` archive, or project directory. Required unless `--vscode` is set.
- `<PATH>` (`install package`): Required path to a `.slxp`/`.slxarc` archive or project directory containing `manifest.yaml`.
- `<PATH>` (`install binaries`): Required path to a standalone compiled `.slxb` binary container.

| Flag / Alias | Value | Default | Scope | Description |
| :--- | :--- | :--- | :--- | :--- |
| `--vscode` | flag | `false` | `install` | Install the bundled `solix-language.vsix` extension into VS Code, VSCodium, or Cursor. Conflicts with `<PATH>`. |
| `-f`, `--force` | flag | `false` | `all` | Overwrite an existing package, standalone binary, or editor extension version. |
| `--profile` | `<PROFILE>` | `release` | `all` | Target build profile when building a project directory, or override the recorded `build_profile` for archives/binaries. |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | `all` | Override the local package store root (`binaries` resolves to sibling `bin/` if ending in `packages`, else `<DIR>/bin/`). |

## Behavioral Workflow

1. **Mode Dispatch:**
   - **`install package <PATH>` (and direct `install <PATH>` for archives/directories):** If `<PATH>` is a directory, invokes `solix build` for `--profile` (default `release`) and locates `build/<profile>/<name>.slxp`. Validates host platform compatibility via `validate_archive_host_compatibility`, computes SHA-256 digests, installs into `~/.solix/packages/<name>-<profile>@<version>/` (keeping dual `.slxp`/`.slxarc` compatibility), warms `FilesystemPackageCache`, and registers the record in `registry.json`. For archives where `--profile` is omitted, defaults to `"release"` unless the manifest defines exactly one non-`release` profile.
   - **`install binaries <PATH>`:** Copies `<binary_name>.slxb` (name derived from `program.package_name`, falling back to file stem) into `~/.solix/bin/` (or `$SOLIX_BIN_DIR`, `$SOLIX_HOME/bin`, or derived from `--pkg-dir`) and records a `binaries` entry in `registry.json`.
   - **`--vscode`:** Locates `solix-language.vsix` (respecting `SOLIX_VSCODE_VSIX_PATH`) and runs `code`, `codium`, or `cursor` with `--install-extension` (plus `--force` when set), or prints manual installation instructions if none are on `PATH`.
2. **Collision Protection & Exit Codes:** Aborts with a non-zero exit code if an identical `<name>-<profile>@<version>` or `<binary_name>.slxb` already exists without `-f`/`--force`, if an archive targets an incompatible host platform, or if neither `<PATH>` nor `--vscode` is supplied. Exits `0` on successful installation.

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

Install the official VS Code extension:

```bash
solix install --vscode
```

```text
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
- [VS Code Extension](../services/vscode/extension.md) — Details the `.vsix` extension installed by `--vscode`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix install` as the local store, stdlib, and VS Code installation command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix install` in the beginner CLI workflow guide.
