# `solix fmt` — Official Source Code Formatter

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/fmt.rs`](../../../../crates/solix-toolchain/src/commands/fmt.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-06` |

## Summary

The `solix fmt` subcommand enforces Solix's canonical source formatting rules across individual `.slx` files or workspace directory trees. Because it delegates directly to the shared `solix_lsp::format_source` engine used by the [Language Server](../services/lsp/README.md), CLI formatting, CI style gates, and IDE "Format Document" actions produce byte-for-byte identical output.

> [!NOTE]
> The underlying token and AST formatting rules—4-space indentation, brace placement, spacing, and comment preservation—are specified in [Formatter Tool](../tools/formatter.md).

## Synopsis

```bash
solix fmt [FILES...] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[FILES...]`: Optional list of `.slx` source files or directories to format (default: `.`). Aborts if any explicitly named path does not exist.

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--check` | flag | `false` | Verify formatting without modifying files on disk; prints `Would format: <path>` and exits with code `1` if any file differs. |

## Behavioral Workflow

1. **File Discovery:** Expands every entry in `[FILES...]`. Directories are traversed recursively for `.slx` files (with canonical-path cycle detection to guard against circular symlinks), automatically skipping hidden directories starting with `.` (such as `.git`, `.vscode`, `.cache`) as well as `build`, `target`, and `node_modules`.
2. **Formatting Comparison:** Reads each `.slx` file as UTF-8 and invokes `solix_lsp::format_source`. Files that already match byte-for-byte are untouched and produce no output.
3. **Write vs. Check Mode & Exit Codes:** Without `--check`, non-conforming files are rewritten in place, `Formatted: <path>` is printed for each changed file, and the command exits `0`. With `--check`, files remain unmodified, `Would format: <path>` is printed for each diff, and the command exits `1` if any file needed formatting (or `0` if all files already conformed).

## Usage Examples

Format the entire project in place or target specific `.slx` files:

```bash
solix fmt
solix fmt src/main.slx src/utils.slx
```

```text
Formatted: src/main.slx
```

Verify formatting in CI without modifying files on disk:

```bash
solix fmt --check src/
```

```text
Would format: src/utils.slx
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix fmt` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `FmtArgs`.
- [Formatter Tool](../tools/formatter.md) — Specifies the canonical `solix_lsp::format_source` formatting rules invoked by `solix fmt`.
- [LSP Protocol Index](../services/lsp/README.md) — Documents the IDE formatting capability powered by the same formatting engine.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix fmt` as the official source code formatter.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix fmt` in the user-facing CLI walkthrough.
