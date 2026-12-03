# `solix clean` — Build Artifact & Cache Cleanup

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/clean.rs`](../../../../crates/solix-toolchain/src/commands/clean.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix clean` command removes generated build outputs and intermediate compilation caches from a Solix project directory. During normal development with `solix build`, `solix test`, and `solix export`, projects accumulate profile output directories, `.slxb` binaries, `.slxp` archives, and incremental cache metadata under `build/`. `solix clean` provides a safe, deterministic way to reclaim disk space or force a clean rebuild from scratch.

Mechanically, `execute_clean` in [`crates/solix-toolchain/src/commands/clean.rs`](../../../../crates/solix-toolchain/src/commands/clean.rs) canonicalizes the target project path and inspects `<project_root>/build` (or `<project_root>/build/.cache` when `--cache-only` is active). Before deleting anything, it traverses the target directory recursively using `count_files_and_bytes` to tally total file count and byte size while explicitly avoiding recursion into symbolic links, then formats the reclaimed footprint into human-readable units (`B`, `KB`, `MB`, or `GB`).

> [!TIP]
> Pass `--dry-run` before running a destructive cleanup in unfamiliar workspaces to inspect the exact target directory, file count, and reclaimable byte total without modifying disk state.

If the `build/` directory (or `build/.cache/` in cache-only mode) does not exist, `solix clean` prints a status message indicating there is nothing to clean and exits with status `0` rather than treating an already-clean workspace as an error.

## Synopsis & Cleanup Scope

```bash
solix clean [PATH] [--cache-only] [--dry-run]
```

The optional `[PATH]` positional argument specifies the project root directory and defaults to the current working directory (`.`). `solix clean` does not require `manifest.yaml` to be present in order to delete an existing `build/` directory, though canonicalizing `[PATH]` fails if the directory itself does not exist.

When invoked without flags, `solix clean` targets the entire `<project_root>/build` directory tree, removing all profile subdirectories (`debug/`, `release/`, `test/`), compiled `.slxb` binaries, packaged `.slxp` archives, and `build/.cache/`. Global user-level stores under `~/.solix/packages/` and `~/.solix/bin/` are never touched by `solix clean`; managing global installations is the responsibility of [`solix uninstall`](uninstall.md) and the [Package Cache](../store/package_cache.md).

## Flag Reference & Symlink Safety

The `--cache-only` flag narrows the cleanup target from `<project_root>/build` to `<project_root>/build/.cache`. This preserves final distribution archives (`.slxp`) and compiled binaries (`.slxb`) under `build/<profile>/` while purging intermediate cache state. If `build/` exists but `build/.cache/` does not, the command reports that the cache directory does not exist and exits cleanly.

The `--dry-run` flag computes the exact file count and human-readable byte size of the target directory and prints `[dry-run] Would clean '<path>': <size> across <count> file(s).` without invoking `fs::remove_dir_all`. When `--dry-run` is omitted, `solix clean` removes the target directory recursively and prints `Cleaned '<path>': Reclaimed <size> across <count> file(s).`.

> [!IMPORTANT]
> During size calculation, `count_files_and_bytes` checks `file_type.is_symlink()` and counts symbolic links as single entries without descending into their targets. This prevents infinite directory-traversal loops and ensures symlinks pointing outside the project's `build/` tree are never traversed during accounting.

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI argument parsing and subcommand dispatch.
- [Package Cache](../store/package_cache.md) — Contrasts project-local `build/.cache/` cleanup with global `~/.solix/` cache management.
- [`solix uninstall`](uninstall.md) — Documents removal of globally installed packages and binaries from `~/.solix/`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix clean` as the build artifact and cache cleanup command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix clean` in the beginner CLI workflow guide.
