# Editor Intelligence Services Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/`](../../../../../crates/solix-lsp/), [`crates/solix-dap/`](../../../../../crates/solix-dap/), [`editors/vscode/`](../../../../../editors/vscode/) |
| **Last Verified** | `2026-12-03` |

## Summary
Organizes Solix's Language Server Protocol (`solix-lsp`), Debug Adapter Protocol (`solix-dap`), and Visual Studio Code extension specifications.

## Service Subsystems

| Service | Scope | Link |
| :--- | :--- | :--- |
| **LSP Server** | JSON-RPC capabilities, workspace loading, diagnostics, completion, hover, navigation & formatting | [lsp/README.md](lsp/README.md) |
| **DAP Server** | Breakpoints, stepping, frame/heap inspection & interactive Watch evaluator | [dap/README.md](dap/README.md) |
| **VS Code Extension** | Activation, commands, CodeLens, tasks, manifest discovery & TextMate grammars | [vscode/README.md](vscode/README.md) |

---

## References

### Uses / Redirects To
- [LSP Index](lsp/README.md) — LSP 3.17 implementation specs.
- [DAP Index](dap/README.md) — Debug adapter protocol specs.
- [VS Code Index](vscode/README.md) — VS Code client & grammars specs.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Parent toolchain domain.
- [LSP Command](../commands/lsp.md) — Launches LSP service.
- [DAP Command](../commands/dap.md) — Launches DAP service.
