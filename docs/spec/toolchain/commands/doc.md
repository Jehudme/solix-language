# `solix doc` — API Documentation Generator

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/doc.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Extracts `///` doc comments and public package declarations from a project or source tree to emit HTML or Markdown API documentation.

### Synopsis
```bash
solix doc [PATH] [-o, --output <DIR>] [-f, --format <html|markdown>] [--open] [-p, --profile <PROFILE>]
```
* **Defaults:** `PATH = .`, `--output docs/api`, `--format html`.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Doc Generator Tool](../tools/doc_generator.md) — API extraction & output templates.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
