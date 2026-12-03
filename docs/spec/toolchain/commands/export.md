# `solix export` — Package & Standalone Binary Export

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/export.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Exports a project's built `.slxp` package (`export package`) or standalone compiled `.slxb` binary (`export binaries`) to a specified output file or directory.

### Synopsis
```bash
solix export [package|binaries] [PATH] [-o, --output <PATH>] [-p, --profile <PROFILE>] [--pkg-dir <DIR>]
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [SLXP Container](../../compilation/bundling/slxp_container.md) — Exported `.slxp` archive.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Exported `.slxb` binary.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
