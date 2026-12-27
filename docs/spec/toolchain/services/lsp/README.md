# Language Server Protocol (`solix-lsp`) Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/`](../../../../../crates/solix-lsp/src/) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix-lsp` crate implements Solix's Language Server Protocol 3.17 backend on top of `tower-lsp`, providing real-time IDE intelligence for single-file scripts and multi-file `manifest.yaml` projects. Built with `#![forbid(unsafe_code)]`, the server maintains live in-memory document overlays and debounced compilation snapshots so editors receive up-to-date diagnostics, type-aware completions, hover metadata, and structural navigation even while the user is actively typing incomplete code.

At the core of the server's responsiveness is a split between immediate lexical overlays and resilient semantic caching. In [LSP Server Protocol & Lifecycle](protocol_and_workspace.md), incoming `didOpen`, `didChange`, and `didSave` notifications synchronize editor buffers and schedule debounced background compilation on blocking worker threads, while [Workspace & Manifest Resolution](protocol_and_workspace.md) drives the compiler's lexing, resilient parsing, dependency resolution, and semantic binding passes. Whenever a syntax error prevents a clean re-bind, the workspace manager retains the last-known-good `BoundSemanticSnapshot` so interactive queries like [Type & Documentation Hover](intelligence.md) and [Context-Aware Auto-Completion](intelligence.md) continue operating seamlessly.

> [!IMPORTANT]
> `solix-lsp` configures `CompilationOptions` with `implicit_link_dependency_binaries = false` during workspace analysis so that missing `import` declarations surface the exact same binding errors in the editor as during `solix build`. See [Workspace & Manifest Resolution](protocol_and_workspace.md) and the [Compilation Pipeline](../../../compilation/pipeline/README.md) for the underlying semantic analysis contract.

## Core Protocol, Workspace & Intelligence Capabilities

The capabilities below form the foundation of `solix-lsp`—handling JSON-RPC lifecycle negotiation, multi-file workspace state, diagnostic translation, type-driven code intelligence, and symbol navigation.

| Capability | Source Module | Primary JSON-RPC Methods | Specification |
| :--- | :--- | :--- | :--- |
| **Protocol & Lifecycle** | [`server.rs`](../../../../../crates/solix-lsp/src/server.rs) | `initialize`, `initialized`, `shutdown`, `textDocument/didOpen`, `textDocument/didChange`, `textDocument/didSave`, `textDocument/didClose`, `workspace/didChangeWatchedFiles` | [protocol.md](protocol_and_workspace.md) |
| **Workspace & Manifest** | [`workspace.rs`](../../../../../crates/solix-lsp/src/workspace.rs) | Internal state (`WorkspaceManager`, `AnalysisSnapshot`, `BoundSemanticSnapshot`) | [workspace.md](protocol_and_workspace.md) |
| **Diagnostics & Doc Anchors** | [`diagnostics.rs`](../../../../../crates/solix-lsp/src/diagnostics.rs) | `textDocument/publishDiagnostics` (push) | [diagnostics.md](diagnostics_and_actions.md) |
| **Context-Aware Completion** | [`completion.rs`](../../../../../crates/solix-lsp/src/completion.rs) | `textDocument/completion`, `completionItem/resolve` | [completion.md](intelligence.md) |
| **Type & Layout Hover** | [`hover.rs`](../../../../../crates/solix-lsp/src/hover.rs) | `textDocument/hover` | [hover.md](intelligence.md) |
| **Signature Help** | [`signature_help.rs`](../../../../../crates/solix-lsp/src/signature_help.rs) | `textDocument/signatureHelp` | [signature_help.md](intelligence.md) |
| **Navigation & Links** | [`navigation.rs`](../../../../../crates/solix-lsp/src/navigation.rs) | `textDocument/definition`, `textDocument/typeDefinition`, `textDocument/implementation`, `textDocument/references`, `textDocument/documentHighlight`, `textDocument/documentLink` | [navigation.md](navigation_and_symbols.md) |
| **Document & Workspace Symbols** | [`symbols.rs`](../../../../../crates/solix-lsp/src/symbols.rs) | `textDocument/documentSymbol`, `workspace/symbol` | [symbols.md](navigation_and_symbols.md) |
| **Semantic Tokens** | [`semantic_tokens.rs`](../../../../../crates/solix-lsp/src/semantic_tokens.rs) | `textDocument/semanticTokens/full`, `textDocument/semanticTokens/range` | [semantic_tokens.md](editing_and_highlighting.md) |

## Refactoring, Structural & Formatting Capabilities

In addition to core analysis and navigation, `solix-lsp` exposes editor productivity features for inline hints, automated quick fixes, executable CodeLens triggers, safe workspace renaming, hierarchical browsing, and canonical formatting.

| Capability | Source Module | Primary JSON-RPC Methods | Specification |
| :--- | :--- | :--- | :--- |
| **Inlay Hints** | [`inlay_hints.rs`](../../../../../crates/solix-lsp/src/inlay_hints.rs) | `textDocument/inlayHint` | [inlay_hints.md](intelligence.md) |
| **Code Actions** | [`code_actions.rs`](../../../../../crates/solix-lsp/src/code_actions.rs) | `textDocument/codeAction` | [code_actions.md](diagnostics_and_actions.md) |
| **CodeLens** | [`code_lens.rs`](../../../../../crates/solix-lsp/src/code_lens.rs) | `textDocument/codeLens` | [code_lens.md](navigation_and_symbols.md) |
| **Workspace Rename** | [`rename.rs`](../../../../../crates/solix-lsp/src/rename.rs) | `textDocument/prepareRename`, `textDocument/rename` | [rename.md](navigation_and_symbols.md) |
| **Call & Type Hierarchy** | [`hierarchy.rs`](../../../../../crates/solix-lsp/src/hierarchy.rs) | `textDocument/prepareCallHierarchy`, `callHierarchy/incomingCalls`, `callHierarchy/outgoingCalls`, `textDocument/prepareTypeHierarchy`, `typeHierarchy/supertypes`, `typeHierarchy/subtypes` | [hierarchy.md](navigation_and_symbols.md) |
| **Folding Ranges** | [`folding.rs`](../../../../../crates/solix-lsp/src/folding.rs) | `textDocument/foldingRange` | [folding.md](editing_and_highlighting.md) |
| **Selection Ranges** | [`selection_range.rs`](../../../../../crates/solix-lsp/src/selection_range.rs) | `textDocument/selectionRange` | [selection_range.md](editing_and_highlighting.md) |
| **Formatting Integration** | [`formatter.rs`](../../../../../crates/solix-lsp/src/formatter.rs) | `textDocument/formatting`, `textDocument/rangeFormatting`, `textDocument/onTypeFormatting` | [formatter_integration.md](editing_and_highlighting.md) |

---

## References

### Uses / Redirects To
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Specifies `tower-lsp` initialization, `ServerCapabilities` negotiation, debounced document synchronization, and JSON-RPC request dispatch.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Specifies `WorkspaceManager`, `manifest.yaml` discovery, dependency caching, and resilient `AnalysisSnapshot` retention.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Specifies UTF-16 position conversion, compiler diagnostic translation, dead-code/unused-symbol hints, and `CodeDescription` URL routing.
- [Context-Aware Auto-Completion](intelligence.md) — Specifies `.` instance/postfix completion, `::` scope completion, `import` path completion, and `completionItem/resolve`.
- [Type & Documentation Hover](intelligence.md) — Specifies signature formatting, ARC `sizeof`/field-offset metadata, and doc comment extraction for `textDocument/hover`.
- [Call Parameter Signature Help](intelligence.md) — Specifies AST and lexical fallback call detection for overload-aware `textDocument/signatureHelp`.
- [Go-To Definition & References](navigation_and_symbols.md) — Specifies definition chaining, type definition, implementation, references, document highlights, and `res://` document links.
- [Document & Workspace Symbols](navigation_and_symbols.md) — Specifies hierarchical `DocumentSymbol` outlines and `workspace/symbol` fuzzy search.
- [Semantic Syntax Highlighting](editing_and_highlighting.md) — Specifies the 17-type, 4-modifier semantic token legend and delta-encoded token emission.
- [Inline Type & Parameter Inlay Hints](intelligence.md) — Specifies viewport-bounded parameter and type inlay hints.
- [Quick-Fix Code Actions](diagnostics_and_actions.md) — Specifies diagnostic-driven quick fixes for imports and access delimiters.
- [Executable Main & Test CodeLens](navigation_and_symbols.md) — Specifies `Run`, `Debug`, and `Run Test` CodeLens generation.
- [Workspace Symbol Rename](navigation_and_symbols.md) — Specifies `prepareRename` validation and cross-file `WorkspaceEdit` generation.
- [Type & Call Hierarchy](navigation_and_symbols.md) — Specifies call graph and class/interface inheritance hierarchy resolution.
- [Code Folding Ranges](editing_and_highlighting.md) — Specifies foldable AST and comment block ranges.
- [Smart AST Selection Ranges](editing_and_highlighting.md) — Specifies nested AST parent expansion ranges.
- [LSP Formatting Integration](editing_and_highlighting.md) — Specifies full-document, range, and on-type formatting parity with `solix fmt`.
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Documents the underlying lexing, resilient parsing, dependency resolution, and semantic binding passes invoked by `solix-lsp`.
- [Formatter Tool](../../tools/formatter.md) — Documents the canonical formatting engine shared with `solix fmt`.

### Used By / Referenced From
- [Services Index](../README.md) — Parent editor intelligence services index grouping LSP and DAP specifications.
- [LSP Command](../../commands/lsp.md) — Documents the `solix lsp` CLI entrypoint that runs `run_stdio_server`.
