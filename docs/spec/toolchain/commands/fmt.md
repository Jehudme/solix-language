# `solix fmt` — Official Source Code Formatter

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/fmt.rs`](../../../../crates/solix-toolchain/src/commands/fmt.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix fmt` subcommand enforces Solix's canonical source formatting rules across individual `.slx` files or entire workspace directory trees. By delegating directly to the shared `solix_lsp::format_source` engine used by the [Language Server](../services/lsp/README.md), `solix fmt` guarantees that command-line formatting, CI style gates, and IDE "Format Document" actions produce byte-for-byte identical output.

When invoked, `execute_fmt` expands every positional path in `[FILES...]` into a flat list of `.slx` source files, reading each file from disk, computing its canonical formatted text, and comparing the result against the original contents. In default write mode, only files whose contents differ from the formatted output are rewritten on disk, minimizing unnecessary filesystem churn and preserving timestamps on already-compliant files. In verification mode (`--check`), no files are modified; instead, `solix fmt` reports each non-conforming file and exits with status code `1` so continuous integration pipelines can reject unformatted pull requests.

> [!NOTE]
> The underlying token and AST formatting rules—indentation width, brace placement, spacing, and comment preservation—are specified in [Formatter Tool](../tools/formatter.md).

## Synopsis & File Discovery

```bash
solix fmt [FILES...] [--check]
```

The optional `[FILES...]` positional argument accepts one or more file or directory paths and defaults to `.` (the current working directory) when omitted. For each argument, `execute_fmt` checks whether the path is a regular file or a directory; if any explicitly specified path does not exist on disk, `solix fmt` aborts immediately with an error (`Path does not exist: '<path>'`).

When an argument is a directory (including the default `.`), `collect_slx_files` recursively walks the directory tree and collects every regular file whose extension equals `slx`. To avoid touching version-control metadata, build outputs, or external dependency caches, directory traversal automatically skips any directory whose name starts with `.` (such as `.git` or `.vscode`) as well as `build`, `target`, `.cache`, and `node_modules`.

## Formatting & Check Mode Behavior

For every discovered `.slx` file, `execute_fmt` reads the UTF-8 source text and passes it to `solix_lsp::format_source`. If the returned string matches the original file byte-for-byte, the file is left untouched and produces no console output.

When a file differs from the canonical output, behavior branches based on the `--check` flag. Without `--check`, `solix fmt` writes the formatted contents back to the file in place, prints `Formatted: <path>` to standard output, and returns exit code `0` once all files are processed. With `--check`, `solix fmt` leaves the file unmodified on disk, prints `Would format: <path>` for every non-conforming file, and returns exit code `1` if at least one file required formatting (or exit code `0` if all files were already formatted).

> [!IMPORTANT]
> Because `solix fmt` shares `solix_lsp::format_source` with the LSP daemon, running `solix fmt --check` in CI verifies the exact formatting style applied automatically by IDE integrations.

## Usage Examples

Formatting an entire project from its root directory or targeting specific source files:

```bash
solix fmt
solix fmt src/main.slx src/utils.slx
```

```text
Formatted: src/main.slx
```

Running the non-mutating style check in a CI workflow:

```bash
solix fmt --check src/
```

```text
Would format: src/utils.slx
```

When `Would format:` is printed under `--check`, the process exits with code `1`; when all `.slx` files conform, no lines are printed and the process exits with code `0`.

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix fmt` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `FmtArgs`.
- [Formatter Tool](../tools/formatter.md) — Specifies the canonical `solix_lsp::format_source` formatting rules invoked by `solix fmt`.
- [LSP Protocol Index](../services/lsp/README.md) — Documents the IDE formatting capability powered by the same formatting engine.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix fmt` as the official source code formatter.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix fmt` in the user-facing CLI walkthrough.
