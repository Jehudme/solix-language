# Toolchain Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/`](../../../../crates/solix-toolchain/), [`crates/solix-lsp/`](../../../../crates/solix-lsp/), [`crates/solix-dap/`](../../../../crates/solix-dap/), [`editors/vscode/`](../../../../editors/vscode/) |
| **Last Verified** | `2026-12-03` |

## Summary
Indexes the Solix CLI dispatcher, local package store & caches, 19 subcommand specs, formatting/doc/wiki developer tools, and LSP/DAP/VS Code services.

## Toolchain Subsystems

| Group | Scope | Link |
| :--- | :--- | :--- |
| **CLI Core** | `clap` entrypoint, subprocess runner, telemetry & embedded release assets | [cli/README.md](cli/README.md) |
| **Package Store** | `~/.solix/` store layout, caches, SHA-256 helpers, `registry.json` & bundled bootstrap | [store/README.md](store/README.md) |
| **CLI Commands** | Individual specifications for all 19 `solix` subcommands & flags | [commands/README.md](commands/README.md) |
| **Developer Tools** | Formatter (`fmt`), API doc generator (`doc`) & offline HTML portal (`wiki`) | [tools/README.md](tools/README.md) |
| **Editor Services** | Language Server (`lsp`), Debug Adapter (`dap`) & VS Code extension | [services/README.md](services/README.md) |

---

## References

### Uses / Redirects To
- [CLI Core Index](cli/README.md) — Root CLI parsing, process helpers & embedded assets.
- [Package Store Index](store/README.md) — Local store, caches & auto-bootstrap.
- [Commands Index](commands/README.md) — All 19 `solix` subcommands.
- [Tools Index](tools/README.md) — Formatter, API docs & offline HTML wiki.
- [Services Index](services/README.md) — LSP, DAP & VS Code extension.

### Used By / Referenced From
- [Toolchain Architecture](../../architecture/toolchain.md) — Parent domain architecture.
- [Specifications Hub](../README.md) — Top-level specifications tree.
- [CLI Core Index](cli/README.md) — Child group.
- [Package Store Index](store/README.md) — Child group.
- [Commands Index](commands/README.md) — Child group.
- [Tools Index](tools/README.md) — Child group.
- [Services Index](services/README.md) — Child group.
