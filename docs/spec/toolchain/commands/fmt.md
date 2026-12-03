# `solix fmt` — Official Source Code Formatter

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/fmt.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Formats `.slx` source files in-place or verifies formatting conformance in CI (`--check`).

### Synopsis
```bash
solix fmt [FILES...] [--check]
```
* **Defaults:** `FILES = .`. `--check` exits non-zero when any file requires formatting changes.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Formatter Tool](../tools/formatter.md) — Canonical AST/token formatting rules.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
