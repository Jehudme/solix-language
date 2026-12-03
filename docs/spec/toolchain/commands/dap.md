# `solix dap` — Debug Adapter Protocol Server

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/dap.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Launches `solix-dap` over stdio or TCP (`--port`) for interactive breakpoints, stepping, call-stack frame inspection, heap inspection, and Watch evaluation.

### Synopsis
```bash
solix dap [--stdio] [--port <PORT>] [PATH]
```
* **Note:** Intended for VS Code / DAP debug clients rather than manual end-user invocation.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [DAP Protocol Index](../services/dap/README.md) — Debug adapter requests & VM hook integration.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
