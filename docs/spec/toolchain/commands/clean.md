# `solix clean` — Build Artifact & Cache Cleanup

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/clean.rs`](../../../../crates/solix-toolchain/src/commands/clean.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-06` |

## Summary

The `solix clean` command removes generated build outputs and intermediate compilation caches under a project's `build/` directory, providing a deterministic, symlink-safe way to reclaim disk space or force a clean rebuild without touching the global `~/.solix/` store.

> [!TIP]
> Pass `--dry-run` before running a destructive cleanup in unfamiliar workspaces to inspect the exact target directory, file count, and reclaimable byte total without modifying disk state.

## Synopsis

```bash
solix clean [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional project root directory (default: `.`). `[PATH]` and `<PATH>/manifest.yaml` must exist on disk; `solix clean` refuses to delete `build/` in unrecognized directories without a manifest.

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--cache-only` | flag | `false` | Clean only intermediate caches (`build/.cache/`) while keeping final `.slxp`/`.slxb` outputs under `build/<profile>/`. |
| `--dry-run` | flag | `false` | Preview the target path, file count, and reclaimable byte size without deleting any files. |

## Behavioral Workflow

1. **Target Selection & Manifest Guard:** Canonicalizes `[PATH]`, verifies that `manifest.yaml` exists at `[PATH]`, and selects `<project_root>/build` by default, or `<project_root>/build/.cache` when `--cache-only` is active. Global stores under `~/.solix/packages/` and `~/.solix/bin/` are never modified.
2. **Symlink-Safe Accounting:** If the target directory does not exist, prints a status message stating there is nothing to clean and exits `0`. Otherwise recursively counts files and bytes while treating symbolic links as single entries without descending into link targets, preventing directory loops or accounting outside `build/`.
3. **Deletion & Exit Codes:** With `--dry-run`, prints `[dry-run] Would clean '<path>': <size> across <count> file(s).` and exits `0`. Without `--dry-run`, removes the directory tree, prints `Cleaned '<path>': Reclaimed <size> across <count> file(s).`, and exits `0` (or non-zero if canonicalization or filesystem removal fails).

## Usage Examples

Preview reclaimable build artifacts without deleting anything:

```bash
solix clean --dry-run
```

```text
[dry-run] Would clean '/path/to/my_app/build': 4.82 MB across 27 file(s).
```

Purge only intermediate build caches while preserving packaged `.slxp` outputs:

```bash
solix clean --cache-only
```

```text
Cleaned '/path/to/my_app/build/.cache': Reclaimed 1.15 MB across 12 file(s).
```

Remove the entire `build/` directory of a sibling project:

```bash
solix clean ./services/worker
```

```text
Cleaned '/path/to/services/worker/build': Reclaimed 6.40 MB across 34 file(s).
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI argument parsing and subcommand dispatch.
- [Package Cache](../store/package_cache.md) — Contrasts project-local `build/.cache/` cleanup with global `~/.solix/` cache management.
- [`solix uninstall`](uninstall.md) — Documents removal of globally installed packages and binaries from `~/.solix/`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix clean` as the build artifact and cache cleanup command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix clean` in the beginner CLI workflow guide.
