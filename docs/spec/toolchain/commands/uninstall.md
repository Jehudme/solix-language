# `solix uninstall` — Local Store Package & Binary Removal

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix uninstall` command removes installed packages or standalone binaries from the local Solix store while keeping `registry.json`, `~/.solix/packages/`, `~/.solix/bin/`, and the native extraction cache synchronized.

> [!NOTE]
> Uninstalling a package also purges matching entries from the native extraction cache so stale shared libraries from removed package versions do not linger on disk.

## Synopsis

```bash
solix uninstall <SPEC> [OPTIONS]
solix uninstall package <SPEC> [OPTIONS]
solix uninstall binaries <SPEC> [OPTIONS]
```

## Options & Flags

Positional arguments:
- `<SPEC>` (`all`): Package or binary specifier parsed into `(name, optional_profile, optional_version)` — accepts `<name>`, `<name>@<version>`, `<name>:<profile>`, or `<name>:<profile>@<version>`. Required in all forms.

| Flag / Alias | Value | Default | Scope | Description |
| :--- | :--- | :--- | :--- | :--- |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | `all` | Override the local package store root directory (for `binaries`, resolves to sibling `bin/` if ending in `packages`, else `<DIR>/bin/`). |

## Behavioral Workflow

1. **Matching Scope:**
   - **`uninstall package <SPEC>`:** Filters `registry.json` removal strictly to `kind = "package"`, deletes matching `<name>-<profile>@<version>` directories (and any legacy nested `<store>/<name>/<version>` trees), and sweeps matching folders from the native extraction cache.
   - **`uninstall binaries <SPEC>`:** Filters `registry.json` removal strictly to `kind = "binaries"` and removes `<binary_name>.slxb` from the resolved binary store (`~/.solix/bin/`, `$SOLIX_BIN_DIR`, `$SOLIX_HOME/bin`, or derived from `--pkg-dir`).
   - **Top-level `uninstall <SPEC>`:** Unregisters matching records across all kinds and removes matching package-store folders, legacy nested folders, and native cache directories.
2. **Exit Codes:** Exits `0` after removing matching artifacts and persisting `registry.json`. Exits non-zero if `<SPEC>` is omitted or if neither `registry.json` nor the filesystem contains any matching installation.

> [!WARNING]
> Omitting `@<version>` and `:<profile>` from `<SPEC>` removes every installed version and build profile matching that package name, including entries in both `registry.json` and the native extraction cache.

## Usage Examples

Uninstall a specific profile and version of an installed library package:

```bash
solix uninstall package raylib:debug@5.5.0
```

```text
Uninstalled package 'raylib:debug@5.5.0' from ~/.solix/packages/
```

Remove a standalone binary from `~/.solix/bin/`:

```bash
solix uninstall binaries formatter
```

```text
Uninstalled binary 'formatter.slxb' from ~/.solix/bin/
```

Remove all installed versions of a package from a custom store directory:

```bash
solix uninstall mathkit --pkg-dir /opt/solix-store
```

```text
Uninstalled 2 matching entry(s) for 'mathkit' from /opt/solix-store
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI argument parsing and subcommand dispatch.
- [Package Store](../store/package_store.md) — Specifies the `~/.solix/packages/` and `~/.solix/bin/` layouts cleaned during uninstallation.
- [Package Cache](../store/package_cache.md) — Details the native extraction cache cleaned alongside package directories.
- [Local Registry](../store/registry.md) — Documents `registry.json` record removal via `unregister` and `unregister_matching`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix uninstall` as the local store package and binary removal command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix uninstall` in the beginner CLI workflow guide.
