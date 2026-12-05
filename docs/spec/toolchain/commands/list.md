# `solix list` — Local Store Inventory & Inspection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/pkg.rs`](../../../../crates/solix-toolchain/src/commands/pkg.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix list` command reconciles and inspects the local Solix package and binary store, rendering a filtered, sorted inventory of installed artifacts as either a 10-column aligned table or untruncated machine-readable JSON.

> [!NOTE]
> `solix list` reconciles `registry.json` against the actual contents of `~/.solix/packages/` via `PackageRegistry::load_or_sync` before filtering and formatting, ensuring manually placed or deleted store directories are accurately reflected.

## Synopsis

```bash
solix list [OPTIONS]
```

## Options & Flags

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `-f`, `--filter` | `<TEXT>` | `None` | Case-insensitive substring filter matched against package `name` and `description`. |
| `--profile` | `<PROFILE>` | `None` | Case-insensitive filter on `build_profile` (`debug`, `release`, `test`, or custom). |
| `-k`, `--kind` | `<KIND>` | `None` | Filter by target kind (`executable`, `library`) or container kind (`binaries`/`slxb`, `package`). |
| `--sort` | `<KEY>` | `name` | Sort key: `name` (then `version`), `version` (SemVer), `date` (install timestamp), `size` (bytes), or `profile`. |
| `-r`, `--reverse` | flag | `false` | Reverse the active sort order. |
| `--json` | flag | `false` | Serialize the filtered and sorted `Vec<PackageRecord>` as pretty-printed JSON with full SHA-256 digests and paths. |
| `-o`, `--output` | `<PATH>` | `stdout` | Redirect table or JSON output to a file (creating parent directories automatically). |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | Override the local package store root directory scanned by bootstrap and registry sync. |

## Behavioral Workflow

1. **Bootstrap & Sync:** Resolves the store directory (`--pkg-dir` or `~/.solix/packages/`), ensures bundled first-party packages are present (printing a non-fatal warning on `stderr` if auto-bootstrap fails), and loads/synchronizes `registry.json`.
2. **Filter & Sort:** Normalizes container kinds (`slxb`/`binaries` -> `"binaries"`, others -> `"package"`), applies `--filter`, `--profile`, and `--kind` predicates, and sorts by `--sort` (inverting order if `-r`/`--reverse` is set).
3. **Render & Exit Codes:** Formats either a 10-column table (`NAME`, `VERSION`, `KIND`, `TARGET`, `PROFILE`, `PLATFORMS`, `SIZE`, `INSTALLED AT`, `SHA256`, `SOURCE`; or `(no packages found)` when empty) or pretty JSON (`--json`). Writes to `-o <PATH>` (printing `Wrote package list to '<path>'`) or `stdout`, exiting `0` on success and non-zero on store read or output write failure.

> [!TIP]
> Combine `--json`, `--profile`, and `--output` (`solix list --profile release --json -o inventory.json`) to snapshot exact SHA-256 digests and artifact paths of installed release dependencies in CI pipelines.

## Usage Examples

Display all locally installed packages sorted largest first:

```bash
solix list --sort size --reverse
```

```text
Package Store: /home/user/.solix/packages
NAME       VERSION  KIND     TARGET   PROFILE  PLATFORMS  SIZE     INSTALLED AT          SHA256           SOURCE
solix      3.4.0    package  library  release  universal  412.5KB  2026-12-04T12:00:00Z  a1b2c3d4e5f6...  -
mathkit    1.0.0    package  library  release  host       48.2KB   2026-12-04T12:05:12Z  9f8e7d6c5b4a...  /work/mathkit
```

Filter for release library packages and export untruncated JSON inventory to a file:

```bash
solix list --profile release --kind library --json -o inventory.json
```

```text
Wrote package list to 'inventory.json'
```

---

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
