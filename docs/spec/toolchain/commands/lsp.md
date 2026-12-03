# `solix lsp` — Language Server Protocol Daemon

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/lsp.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Launches `solix-lsp` over stdio for IDE autocompletion, hover, signature help, inlay hints, diagnostics, navigation, semantic tokens, symbols, rename, and formatting.

### Synopsis
```bash
solix lsp [--stdio] [PATH] [--pkg-dir <DIR>]
```
* **Note:** Intended for IDEs (VS Code / Neovim / Helix) rather than manual invocation.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [LSP Protocol Index](../services/lsp/README.md) — JSON-RPC server capabilities.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
