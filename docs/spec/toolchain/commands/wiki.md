# `solix wiki` — Bundled Offline Documentation & Search Portal

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/wiki.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Extracts and launches the compile-time bundled HTML documentation portal (`guide/`, `architecture/`, `spec/`) with instant client-side search (`search_index.js`).

### Synopsis
```bash
solix wiki [TOPIC] [--search <QUERY>] [--no-open] [-o, --output <DIR>] [--path]
```
* **Options:** `TOPIC` / `--search` opens matching documentation directly; `--no-open` skips browser launch; `--output` writes an exported site copy; `--path` prints the materialized portal directory path.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Wiki Generator Tool](../tools/wiki_generator.md) — Generates offline HTML portal.
- [Embedded Assets](../cli/embedded_assets.md) — Compile-time embedded portal materialization.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
