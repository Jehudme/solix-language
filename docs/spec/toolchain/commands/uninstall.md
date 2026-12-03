# `solix uninstall` — Local Store Package & Binary Removal

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix uninstall` command removes previously installed packages or standalone binaries from the local Solix environment, keeping on-disk storage, native extraction caches, and `registry.json` metadata synchronized. Whether a developer wants to remove all versions of a library, prune a specific profile and semantic version such as `raylib:debug@1.0.0`, or delete a standalone executable from `~/.solix/bin/`, `solix uninstall` performs deterministic matching and cleanup without leaving orphaned registry records.

Mechanically, `execute_uninstall` in [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs) routes between `uninstall package <SPEC>`, `uninstall binaries <SPEC>`, and the top-level fallback `uninstall <SPEC>`. Each mode parses `<SPEC>` via `parse_package_spec` into `(name, optional_profile, optional_version)`, updates [Local Registry](../store/registry.md) to drop matching `PackageRecord` entries, and deletes the corresponding directories or `.slxb` files from the [Package Store](../store/package_store.md) and native cache.

> [!NOTE]
> Uninstalling a package also sweeps matching entries from the native extraction cache (`resolve_native_cache_dir`) so stale shared libraries from removed package versions do not linger on disk.

If neither `registry.json` nor the filesystem contains any entry matching `<SPEC>`, `solix uninstall` fails with an explicit error reporting that the target package or binary is not currently installed.

## Synopsis & Matching Modes

```bash
solix uninstall [SPEC] [--pkg-dir <DIR>]
solix uninstall package <SPEC> [--pkg-dir <DIR>]
solix uninstall binaries <SPEC> [--pkg-dir <DIR>]
```

In `solix uninstall package <SPEC>` mode, `<SPEC>` accepts a bare package name (removing all installed profiles and versions of that package), a version-qualified specifier (`<name>@<version>`), or a profile-qualified specifier (`<name>:<profile>` or `<name>:<profile>@<version>`). The driver calls `registry.unregister_matching` filtered to `kind = "package"`, removes matching `<name>-<profile>@<version>` folders from the package store, cleans any legacy nested `<store>/<name>/<version>` directories (removing the parent `<store>/<name>` folder if empty), and purges matching folders from the native cache directory.

In `solix uninstall binaries <SPEC>` mode, the driver filters registry removal to `kind = "binaries"` and deletes `<binary_name>.slxb` from the resolved binary store (`~/.solix/bin/` by default, or `$SOLIX_BIN_DIR` / `$SOLIX_HOME/bin`). Notice that `uninstall binaries` removes the `<binary_name>.slxb` file in `bin/` rather than scanning `~/.solix/packages/` folders.

In top-level `solix uninstall <SPEC>` mode (when neither `package` nor `binaries` is specified), `<SPEC>` is required; omitting it fails with a usage error. When provided, it invokes `registry.unregister` across all record kinds and removes matching package-store folders, legacy nested folders, and native cache directories.

## Flag Reference & Store Overrides

The `--pkg-dir <DIR>` flag is available across `uninstall`, `uninstall package`, and `uninstall binaries`, overriding the default `~/.solix/packages/` store root. Both `resolve_package_store_dir` and `resolve_native_cache_dir` derive their paths from `--pkg-dir` when supplied. For `uninstall binaries`, `--pkg-dir` also governs `resolve_bin_store_dir`: if `--pkg-dir` ends with `packages`, the binary directory resolves to its sibling `bin/` folder; otherwise it resolves to `<pkg-dir>/bin/`.

> [!WARNING]
> Omitting `@<version>` and `:<profile>` from `<SPEC>` removes every installed version and build profile matching that package name, including entries in both `registry.json` and the native extraction cache.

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
