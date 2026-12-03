# `solix list` — Local Store Inventory & Inspection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix list` command inspects the local Solix package and binary store and renders a filtered, sorted inventory of all installed artifacts. Whether a developer needs a quick human-readable table of installed packages, target kinds, and SHA-256 digests, or a CI script needs machine-readable JSON metadata for downstream automation, `solix list` exposes the authoritative state of the local environment.

Mechanically, `execute_list` in [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs) resolves the target [Package Store](../store/package_store.md), ensures bundled first-party packages are bootstrapped via [Bundled Bootstrap](../store/bundled_bootstrap.md) (printing a non-fatal warning to `stderr` if auto-bootstrap fails), and loads or synchronizes [Local Registry](../store/registry.md). It normalizes container kinds (`slxb` and `binaries` to `"binaries"`, everything else to `"package"`), applies optional filter, profile, and kind predicates, sorts the resulting `PackageRecord` list, and formats the output either as a 10-column aligned table or as pretty-printed JSON.

> [!NOTE]
> Because `solix list` invokes `PackageRegistry::load_or_sync`, it reconciles `registry.json` with the actual contents of `~/.solix/packages/` before filtering and formatting, ensuring manually placed or removed store directories are accurately reflected.

If `-o, --output <PATH>` is provided, the formatted table or JSON document is written to disk (creating parent directories as needed); otherwise it is printed directly to `stdout`.

## Synopsis & Output Formats

```bash
solix list [-f, --filter <TEXT>] [--profile <PROFILE>] [-k, --kind <KIND>] [--sort <KEY>] [-r, --reverse] [--json] [-o, --output <PATH>] [--pkg-dir <DIR>]
```

In default human-readable mode, `solix list` prints a header line showing the resolved store directory path followed by a fixed-width table with ten columns: `NAME`, `VERSION`, `KIND` (`package` or `binaries`), `TARGET` (`executable` or `library`), `PROFILE`, `PLATFORMS` (comma-separated, defaulting to `universal` and truncated with `...` beyond 28 characters), `SIZE` (formatted in `B`, `KB`, or `MB`), `INSTALLED AT` (ISO-8601 timestamp), `SHA256` (first 12 hex characters followed by `...`), and `SOURCE` (origin project directory path or `-`). When no records match the active filters, it prints `  (no packages found)`.

In `--json` mode, `solix list --json` serializes the filtered and sorted `Vec<PackageRecord>` using `serde_json::to_string_pretty`. Each JSON object preserves the complete, untruncated `PackageRecord` fields—including full `sha256` digests, `size_bytes`, `installed_at_unix_secs`, `installed_at_iso8601`, `artifact_path`, `native_libraries`, `description`, `license`, `authors`, and `platforms`—making it suitable for programmatic consumption by build tools and IDE integrations.

## Filtering, Sorting & Output Flags

Three flags narrow the inventory returned by `solix list`. The `-f, --filter <TEXT>` flag performs a case-insensitive substring match against both `package.name` and `package.description`. The `--profile <PROFILE>` flag retains only records whose `build_profile` matches `<PROFILE>` case-insensitively (for example `debug`, `release`, or `test`). The `-k, --kind <KIND>` flag supports dual matching: if `<KIND>` parses as a `TargetKind` (`executable` or `library`), it filters by `package.target_kind`; otherwise it normalizes `binaries`/`slxb` to `"binaries"` and any other value to `"package"`, filtering by container `package.kind`.

Ordering is controlled by `--sort <KEY>` and `-r, --reverse`. The `--sort` flag defaults to `"name"` (sorting lexicographically by `name`, then `version`) and also accepts `"version"` (semantic version comparison via `PackageVersion::parse`), `"date"` (ascending `installed_at_unix_secs`), `"size"` (ascending `size_bytes`), and `"profile"` (lexicographical `build_profile`). Passing `-r, --reverse` reverses the sorted vector regardless of which sort key was selected.

The `-o, --output <PATH>` flag redirects the rendered table or JSON output to `<PATH>`, creating any missing parent directories and printing `Wrote package list to '<path>'` to `stdout`. The `--pkg-dir <DIR>` flag overrides the local package store directory scanned by `ensure_bundled_packages_installed` and `PackageRegistry::load_or_sync`.

> [!TIP]
> Combine `--json`, `--profile`, and `--output` (for example `solix list --profile release --json -o inventory.json`) to snapshot exact SHA-256 digests and artifact paths of installed release dependencies in CI pipelines.

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists all 19 Solix CLI subcommands and links to each command specification.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents global CLI argument parsing and subcommand dispatch.
- [Package Store](../store/package_store.md) — Specifies the local `~/.solix/packages/` store directory scanned by `solix list`.
- [Local Registry](../store/registry.md) — Documents `registry.json` and the `PackageRecord` structure serialized by `--json`.
- [Bundled Bootstrap](../store/bundled_bootstrap.md) — Explains automatic first-party package installation triggered before listing.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix list` as the local store inventory and inspection command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix list` in the beginner CLI workflow guide.
