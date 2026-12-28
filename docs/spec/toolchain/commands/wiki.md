# `solix wiki` - Bundled Offline Documentation & Search Portal

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/wiki.rs`](../../../../crates/solix-toolchain/src/commands/wiki.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix wiki` subcommand provides instant, offline access to the versioned Solix documentation portal (`guide/`, `architecture/`, and `spec/`) embedded inside the `solix` binary at build time, supporting browser launching, pre-filtered client-side search queries, headless path printing, and static HTML export.

> [!NOTE]
> For how the offline HTML portal is compiled from Markdown sources (excluding internal `docs/guidelines/`) and embedded into the binary, see [Wiki Generator Tool](../tools/wiki_generator.md) and [Embedded Assets](../cli/embedded_assets.md).

## Synopsis

```bash
solix wiki [TOPIC] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[TOPIC]`: Optional search query or topic string to pre-filter in the documentation portal (`?q=<encoded>`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--search` (`--topic`) | `<QUERY>` | `None` | Explicit search query flag; takes precedence over positional `[TOPIC]`. |
| `--no-open` | flag | `false` | Print the resolved `index.html` path (and `Search target:` `file://` URI if queried) without launching a browser. |
| `-o`, `--output` | `<PATH>` | `None` | Export the offline documentation portal to directory `<PATH>`, or create a deflated `.zip` archive when `<PATH>` ends with `.zip` (with `--pkg`). |
| `--raw` | flag | `false` | Export raw Markdown package docs instead of rendered HTML (use with `--pkg`; supports both directories and `.zip` outputs). |
| `--path` | flag | `false` | Print only the raw canonical filesystem path to `index.html` with no banner and without opening a browser. |
| `--pkg` | `<TARGET>` | `None` | Render offline HTML docs from bundled `docs/` for a project folder (`is_dir()`), `.slxp`/`.slxarc` archive (`is_file()`), or installed package `<name>[@<version>]`, including all direct dependencies and transitive `visibility: public` dependencies under `dependencies/<name>/`. |
| `--pkg-dir` | `<DIR>` | `None` | Optional package store root directory override when resolving `--pkg` and dependencies. |
| `--with-packages` | flag | `false` | Include installed package documentation alongside the main Solix wiki. |

## Behavioral Workflow

1. **Materialization & Optional Export:** Resolves or extracts the embedded HTML bundle on disk via `resolve_wiki_docs_dir`. When `-o`/`--output <DIR>` is supplied, exports the full static portal into `<DIR>` (printing `Exported <N> offline documentation file(s) to '<DIR>'.` unless `--path` is set) and switches the active target to `<DIR>/index.html`.
2. **Search Query Encoding:** Trims `--search` (or positional `[TOPIC]` if `--search` is omitted). When non-empty, normalizes the canonical `index.html` path into a cross-platform `file://` URI and appends `?q=<percent_encoded_query>` (encoding spaces as `%20` and escaping special characters such as `+` and `&`).
3. **Output Modes & Exit Codes:** With `--path`, prints only the raw `index.html` path. With `--no-open`, prints the resolved target path and optional `Search target:` URI. Otherwise prints the readiness banner (`Opening Solix v<version> offline wiki: <index.html>`) and launches the system web browser. Exits `0` on success and non-zero if asset extraction, export, or browser launch fails.

> [!TIP]
> Use `solix wiki --path` inside shell scripts or editor tasks to retrieve the exact local `index.html` path for the active `solix` toolchain version without opening a browser window.

## Usage Examples

Open the offline documentation portal pre-filtered to ARC weak references:

```bash
solix wiki "arc weak refs"
```

```text
Opening Solix v3.4.0 offline wiki: /home/user/.solix/wiki/3.4.0/index.html
```

Export a static HTML copy of the documentation portal headlessly:

```bash
solix wiki --output ./offline-docs --no-open
```

```text
Exported 214 offline documentation file(s) to './offline-docs'.
Resolved wiki index: /path/to/offline-docs/index.html
```

Print only the canonical `index.html` path for shell integration:

```bash
solix wiki --path
```

```text
/home/user/.solix/wiki/3.4.0/index.html
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md): Lists `solix wiki` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md): Defines global CLI routing, `--version`, and clap argument parsing for `WikiArgs`.
- [Wiki Generator Tool](../tools/wiki_generator.md): Documents the static HTML portal builder and `search_index.js` generation.
- [Embedded Assets](../cli/embedded_assets.md): Specifies how compile-time embedded documentation assets are extracted and cached on disk.

### Used By / Referenced From
- [Commands Index](README.md): Indexes `solix wiki` as the offline documentation portal command.
- [CLI Overview Guide](../../../guide/03_cli_overview.md): Introduces `solix wiki` in the user-facing CLI walkthrough.
