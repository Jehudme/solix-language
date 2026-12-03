# Toolchain Architecture

| Field | Value |
| :--- | :--- |
| **Tier** | Architecture |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/`](../../crates/solix-toolchain/), [`crates/solix-lsp/`](../../crates/solix-lsp/), [`crates/solix-dap/`](../../crates/solix-dap/), [`editors/vscode/`](../../editors/vscode/) |
| **Last Verified** | `2026-12-03` |

## Summary
The Toolchain Architecture provides the unified `solix` CLI binary, local package store and extraction caches, 19 subcommand drivers, formatting/API-doc/offline-wiki tools, and IDE intelligence services (LSP server, DAP debugger, and Visual Studio Code extension).

> [!NOTE]
> The Toolchain Architecture owns user commands, local filesystem store state, and IDE protocols, while delegating compilation/bundling internals to [Compilation Architecture](compilation.md) and VM execution internals to [Runtime VM Architecture](runtime.md).

---

## Toolchain Control Plane

```mermaid
flowchart TD
    Cli["solix CLI Dispatcher (cli.rs)"] --> CfgCmds["check / compile / build / new / init / add -> Compilation"]
    Cli --> RunCmds["run / test -> Runtime VM"]
    Cli --> StoreCmds["install / uninstall / export / list / clean -> Package Store"]
    Cli --> InspectCmds["info -> Container & API Inspection"]
    Cli --> DevTools["fmt / doc / wiki -> Developer Tools"]
    Cli --> Services["lsp / dap -> IDE Protocol Servers & VS Code"]
```

* **CLI Driver & Telemetry:** `clap` command router (`19` subcommands), embedded release assets (`assets.rs`), subprocess wrapper (`process.rs`), and `--time` / `--metrics` telemetry reporters.
* **Local Package Store (`~/.solix/`):** Multi-version, profile-aware package store (`<name>-<profile>@<version>`), standalone binary installation, `registry.json` index, SHA-256 verification helpers, extraction caches, and automatic first-run bootstrap of bundled `solixlib`.
* **Developer Tools & IDE Services:** Opinionated source formatter (`solix fmt`), doc-comment generator (`solix doc`), offline HTML portal launcher (`solix wiki`), LSP 3.17 language server (`solix-lsp`), DAP debug server (`solix-dap`), and the official VS Code extension (`editors/vscode`).

---

## References

### Uses / Redirects To
- [Toolchain Specifications Index](../spec/toolchain/README.md) — Entrypoint into CLI core, store, 19 commands, tools, and LSP/DAP/VS Code services.
- [Compilation Architecture](compilation.md) — Compiler, solver, manifest schema, and `.slxp` builder invoked by CLI & LSP.
- [Runtime VM Architecture](runtime.md) — VM loader, interpreter, JIT, and debugger hooks invoked by `run`, `test`, and `dap`.
- [Solixlib Architecture](solixlib.md) — Bundled standard library bootstrapped into the local store.
- [CLI Overview Tutorial](../guide/02_cli_overview.md) — Beginner walkthrough of everyday CLI workflows.

### Used By / Referenced From
- [Architectures Index](README.md) — Top-level architecture hub.
- [Toolchain Specifications Index](../spec/toolchain/README.md) — Child specification tree.
- [Installation Tutorial](../guide/01_installation.md) — Verifies installed `solix --version` and store bootstrap.
- [CLI Lifecycle Runner Spec](../spec/cicd/verification/cli_lifecycle_runner.md) — Tests all CLI workflows end-to-end.
