# `solix wiki` — Bundled Offline Documentation & Search Portal

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/wiki.rs`](../../../../crates/solix-toolchain/src/commands/wiki.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix wiki` subcommand provides instant, offline access to the versioned Solix documentation portal (`guide/`, `architecture/`, and `spec/`) directly from the installed `solix` binary. Because the rendered HTML portal and its client-side `search_index.js` are compiled into the toolchain binary at build time, developers can browse language syntax, compiler diagnostics, and runtime contracts in air-gapped environments without network access or version skew.

Mechanically, `execute_wiki` calls `resolve_wiki_docs_dir` to materialize or locate the embedded HTML bundle on disk, optionally copies the portal to a user-specified directory when `--output` is supplied, canonicalizes the `index.html` entry point, and constructs a `file://` launch target. If a search topic is provided either positionally or via `--search`, the command percent-encodes the query into a `?q=<query>` URL parameter so the portal opens directly to matching search results.

> [!NOTE]
> For how the offline HTML portal is built from Markdown sources (excluding internal `docs/guidelines/`) and embedded into the binary, see [Wiki Generator Tool](../tools/wiki_generator.md) and [Embedded Assets](../cli/embedded_assets.md).

## Synopsis & Portal Materialization

```bash
solix wiki [TOPIC] [--search <QUERY>] [--no-open] [-o, --output <DIR>] [--path]
```

When invoked without flags, `solix wiki` resolves the materialized portal directory via `resolve_wiki_docs_dir`, prints the versioned readiness banner (`Opening Solix v<version> offline wiki: <index.html>`), and opens `index.html` in the system's default web browser.

Passing `-o <DIR>` or `--output <DIR>` exports a standalone copy of the offline HTML documentation portal to `<DIR>` via `export_wiki_docs_to_dir` and uses that exported `index.html` as the active target for all subsequent flags (`--path`, `--no-open`, or browser launch). Unless `--path` is also set, the command prints the number of exported files (`Exported <N> offline documentation file(s) to '<DIR>'.`).

## Search Queries & Headless Flags

A pre-filtered search query can be supplied either as the optional positional `[TOPIC]` argument or explicitly via `--search <QUERY>` (which also accepts `--topic` as a CLI alias). When both are provided, `--search` takes precedence over `[TOPIC]`. Leading and trailing whitespace is trimmed, and empty strings are ignored. For non-empty queries, `build_browser_launch_target` converts the canonical `index.html` path to a normalized `file://` URI (handling Windows UNC/extended-length prefixes and percent-encoding unsafe path characters) and appends `?q=<encoded_query>`, encoding spaces as `%20` and escaping special characters such as `+` or `&`.

The `--no-open` flag suppresses launching a web browser and instead prints the resolved `index.html` path (along with the `Search target:` `file://...` URI if a query was given) to standard output. This is useful in headless terminals, SSH sessions, or containerized environments.

The `--path` flag prints only the raw canonical filesystem path to `index.html` with no banner or extra text and does not launch a browser, making it suitable for shell command substitution and editor integrations.

> [!TIP]
> Use `solix wiki --path` inside editor tasks or shell scripts to obtain the exact local `index.html` path for the active `solix` toolchain version without triggering a browser window.

## Usage Examples

Opening the offline documentation portal directly to ARC weak-reference documentation:

```bash
solix wiki "arc weak refs"
```

```text
Opening Solix v0.1.0 offline wiki: /home/user/.solix/wiki/0.1.0/index.html
```

Exporting a static copy of the portal for team hosting or inspecting the path headlessly:

```bash
solix wiki --output ./offline-docs --no-open
solix wiki --path
```

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix wiki` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing, `--version`, and clap argument parsing for `WikiArgs`.
- [Wiki Generator Tool](../tools/wiki_generator.md) — Documents the static HTML portal builder and `search_index.js` generation.
- [Embedded Assets](../cli/embedded_assets.md) — Specifies how compile-time embedded documentation assets are extracted and cached on disk.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix wiki` as the offline documentation portal command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix wiki` in the user-facing CLI walkthrough.
