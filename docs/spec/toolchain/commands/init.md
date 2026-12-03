# `solix init` — Existing Directory Manifest Initialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/new.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Creates a starter `manifest.yaml` inside an existing directory without overwriting existing source files.

### Synopsis
```bash
solix init [PATH] [--name <NAME>] [--force]
```
* **Defaults:** `PATH` defaults to `.`; `--name` defaults to directory basename; refuses to overwrite an existing `manifest.yaml` unless `--force` is passed.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Manifest Schema](../../compilation/project_config/manifest_schema.md) — Initialized manifest file contract.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
