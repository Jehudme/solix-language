# Editor Intelligence Services Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/`](../../../../crates/solix-lsp/), [`crates/solix-dap/`](../../../../crates/solix-dap/) |
| **Last Verified** | `2026-12-14` |

## Summary

The Editor Intelligence Services subsystem encompasses the long-running protocol servers that expose Solix compiler semantics, bytecode debugging, and syntax tooling to interactive development environments. Rather than embedding compiler internals or virtual machine inspection logic directly inside IDE extensions, Solix isolates language intelligence and debug orchestration into dedicated Rust crates—[`solix-lsp`](lsp/README.md) and [`solix-dap`](dap/README.md)—that communicate over standard JSON-RPC and Debug Adapter Protocol streams.

This separation ensures that every editor capable of speaking Language Server Protocol 3.17 or Debug Adapter Protocol receives identical diagnostics, symbol resolution, formatting, and breakpoint stepping behavior without duplicating parsing or VM state machines in TypeScript. Both protocol servers are launched directly by the `solix` CLI binary via [`solix lsp`](../commands/lsp.md) and [`solix dap`](../commands/dap.md) over standard input/output streams, allowing the toolchain binary to act as the single version-matched host for compiler analysis and runtime debugging.

> [!NOTE]
> The LSP and DAP services share the same underlying `manifest.yaml` project discovery and `CompilationContext` resolution rules as batch CLI commands, ensuring that diagnostics and runtime behavior observed in an editor match `solix build` and `solix run`. For CLI invocation flags and process startup details, see [LSP Command](../commands/lsp.md) and [DAP Command](../commands/dap.md).

## Service Subsystems

Each service subsystem lives in its own specification directory covering protocol lifecycle, state management, and individual feature contracts.

| Service | Protocol / Host | Core Responsibilities | Specification |
| :--- | :--- | :--- | :--- |
| **LSP Server (`solix-lsp`)** | LSP 3.17 over JSON-RPC (`stdio`) | Incremental document overlays, resilient AST caching, semantic diagnostics, completion, hover, signature help, navigation, symbols, semantic tokens, code actions, CodeLens, rename, hierarchy, folding, selection ranges, and formatting | [LSP Index](lsp/README.md) |
| **DAP Server (`solix-dap`)** | Debug Adapter Protocol (`stdio`) | Debug session launch/attach, breakpoint and exception management, stepping, stack frame and ARC heap inspection, and interactive expression evaluation | [DAP Index](dap/README.md) |

---

## References

### Uses / Redirects To
- [LSP Index](lsp/README.md) — Indexes all Language Server Protocol 3.17 capability specifications implemented in `crates/solix-lsp/`.
- [DAP Index](dap/README.md) — Indexes all Debug Adapter Protocol specifications implemented in `crates/solix-dap/`.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Parent toolchain specification directory organizing CLI commands, package store, tools, and editor services.
- [LSP Command](../commands/lsp.md) — CLI subcommand specification that launches the `solix-lsp` stdio server.
- [DAP Command](../commands/dap.md) — CLI subcommand specification that launches the `solix-dap` stdio server.
