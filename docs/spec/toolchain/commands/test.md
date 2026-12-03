# `solix test` — Project Test Suite Execution

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/workflow.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Builds and runs discovered `test_*` functions under the project's `test` profile (`TestRunner::test`).

### Synopsis
```bash
solix test [PATH] [-p, --profile <PROFILE>] [--filter <PATTERN>] [--pkg-dir <DIR>] [--no-verify] [--jit <off|tiered|eager>]
```
* **Defaults:** `PATH = .`, `--profile test`.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Project Builder](../../compilation/bundling/project_builder.md) — Builds test profile artifacts.
- [Virtual Machine](../../runtime/embedding/virtual_machine.md) — Executes test suite in VM.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
