# Language Server Protocol (`solix-lsp`) Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/`](../../../../../../crates/solix-lsp/src/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies every JSON-RPC capability and IDE feature implemented by `solix-lsp`.

## Capabilities

- [LSP Server Protocol & Lifecycle (`server.rs`)](protocol.md) — Implements `tower-lsp` `LanguageServer` initialization, `ServerCapabilities` negotiation, incremental text document sync, and `Cargo`/store dependency loading.
- [Workspace & Manifest Resolution (`workspace.rs`)](workspace.md) — Discovers enclosing `manifest.yaml`, loads active profile sources & dependencies using `CompilationPipeline::lsp()` with `implicit_link_dependency_binaries = false` so explicit `import` errors match CLI compilation.
- [Context-Aware Auto-Completion (`completion.rs`)](completion.md) — Suggests scope-qualified (`::`) static members/enums, instance (`.`) members, importable packages, local symbols, and keywords.
- [Type & Documentation Hover (`hover.rs`)](hover.md) — Displays inferred `BindingArtifacts::node_types`, resolved signatures, doc comments, and primitive/generic types under cursor spans.
- [Call Parameter Signature Help (`signature_help.rs`)](signature_help.md) — Tracks active parameter index inside function, method, and constructor argument lists.
- [Inline Type & Parameter Inlay Hints (`inlay_hints.rs`)](inlay_hints.md) — Renders inferred lambda types and call-argument parameter labels within editor viewports.
- [Quick-Fix Code Actions (`code_actions.rs`)](code_actions.md) — Proposes quick fixes such as adding missing `import` declarations or correcting `::` vs `.` access diagnostics.
- [Executable Main & Test CodeLens (`code_lens.rs`)](code_lens.md) — Emits clickable `Run` / `Debug` / `Run Test` CodeLens actions above `Main::main` and `test_*` methods.
- [Diagnostic Mapping & Doc Anchors (`diagnostics.rs`)](diagnostics.md) — Translates `LexingError`, `ParsingError`, `BindingError`, and `ManifestError` into LSP `Diagnostic` ranges with clickable `CodeDescription` URLs pointing into `docs/spec/` error tables.
- [Go-To Definition & References (`navigation.rs`)](navigation.md) — Resolves cross-file and library-header (`SLXAST01`) definitions and all reference spans via `resolved_symbols`.
- [Workspace Symbol Rename (`rename.rs`)](rename.md) — Prepares and applies validated workspace edits when renaming local variables, methods, classes, and fields.
- [Semantic Syntax Highlighting (`semantic_tokens.rs`)](semantic_tokens.md) — Classifies types, interfaces, enums, statics, functions, parameters, and modifiers into LSP delta-encoded semantic tokens.
- [Document & Workspace Symbols (`symbols.rs`)](symbols.md) — Indexes outline hierarchies (`DocumentSymbol`) and workspace symbol search (`workspace/symbol`).
- [Type & Call Hierarchy (`hierarchy.rs`)](hierarchy.md) — Resolves superclass/interface supertypes/subtypes and incoming/outgoing call trees.
- [Code Folding Ranges (`folding.rs`)](folding.md) — Computes foldable regions for imports, classes, methods, blocks, and multi-line comments.
- [Smart AST Selection Ranges (`selection_range.rs`)](selection_range.md) — Computes nested AST parent expansion ranges for smart editor selection.
- [LSP Formatting Integration (`formatter.rs`)](formatter_integration.md) — Applies `solix-lsp` formatting rules on `textDocument/formatting` matching `solix fmt` byte-for-byte.

---

## References

### Uses / Redirects To
- [LSP Server Protocol & Lifecycle (`server.rs`)](protocol.md) — Implements `tower-lsp` `LanguageServer` initialization, `ServerCapabilities` negotiation, 
- [Workspace & Manifest Resolution (`workspace.rs`)](workspace.md) — Discovers enclosing `manifest.yaml`, loads active profile sources & dependencies using `Co
- [Context-Aware Auto-Completion (`completion.rs`)](completion.md) — Suggests scope-qualified (`::`) static members/enums, instance (`.`) members, importable p
- [Type & Documentation Hover (`hover.rs`)](hover.md) — Displays inferred `BindingArtifacts::node_types`, resolved signatures, doc comments, and p
- [Call Parameter Signature Help (`signature_help.rs`)](signature_help.md) — Tracks active parameter index inside function, method, and constructor argument lists.
- [Inline Type & Parameter Inlay Hints (`inlay_hints.rs`)](inlay_hints.md) — Renders inferred lambda types and call-argument parameter labels within editor viewports.
- [Quick-Fix Code Actions (`code_actions.rs`)](code_actions.md) — Proposes quick fixes such as adding missing `import` declarations or correcting `::` vs `.
- [Executable Main & Test CodeLens (`code_lens.rs`)](code_lens.md) — Emits clickable `Run` / `Debug` / `Run Test` CodeLens actions above `Main::main` and `test
- [Diagnostic Mapping & Doc Anchors (`diagnostics.rs`)](diagnostics.md) — Translates `LexingError`, `ParsingError`, `BindingError`, and `ManifestError` into LSP `Di
- [Go-To Definition & References (`navigation.rs`)](navigation.md) — Resolves cross-file and library-header (`SLXAST01`) definitions and all reference spans vi
- [Workspace Symbol Rename (`rename.rs`)](rename.md) — Prepares and applies validated workspace edits when renaming local variables, methods, cla
- [Semantic Syntax Highlighting (`semantic_tokens.rs`)](semantic_tokens.md) — Classifies types, interfaces, enums, statics, functions, parameters, and modifiers into LS
- [Document & Workspace Symbols (`symbols.rs`)](symbols.md) — Indexes outline hierarchies (`DocumentSymbol`) and workspace symbol search (`workspace/sym
- [Type & Call Hierarchy (`hierarchy.rs`)](hierarchy.md) — Resolves superclass/interface supertypes/subtypes and incoming/outgoing call trees.
- [Code Folding Ranges (`folding.rs`)](folding.md) — Computes foldable regions for imports, classes, methods, blocks, and multi-line comments.
- [Smart AST Selection Ranges (`selection_range.rs`)](selection_range.md) — Computes nested AST parent expansion ranges for smart editor selection.
- [LSP Formatting Integration (`formatter.rs`)](formatter_integration.md) — Applies `solix-lsp` formatting rules on `textDocument/formatting` matching `solix fmt` byt
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Shared semantic analysis engine.
- [Formatter Tool](../../tools/formatter.md) — Shared formatting implementation.

### Used By / Referenced From
- [Services Index](../README.md) — Parent editor services group.
- [LSP Command](../../commands/lsp.md) — Launches server.
- [VS Code Extension](../vscode/extension.md) — Primary LSP client.
