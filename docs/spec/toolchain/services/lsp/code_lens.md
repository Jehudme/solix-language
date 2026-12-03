# Executable Main & Test CodeLens (`code_lens.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/code_lens.rs`](../../../../../crates/solix-lsp/src/code_lens.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `code_lens` module implements `textDocument/codeLens` for `solix-lsp`, surfacing inline actionable commands directly above executable entry points, test functions, and symbol declarations. Editors such as the [VS Code Extension](../vscode/extension.md) render these lenses as clickable links (`▶ Run Main`, `Debug Main`, `▶ Run Test`, `Debug Test`, and `<N> references`) without requiring users to switch to a terminal or remember CLI flags.

Because `server.rs` registers `CodeLensOptions { resolve_provider: Some(false) }`, every `CodeLens` returned by `code_lenses(&self.workspace, &snapshot)` is fully populated with its `Command` title, command identifier, and JSON arguments in a single pass. If the current buffer lacks a parsed `ProgramAst` (`snapshot.ast` is `None`), `code_lenses` returns an empty vector.

> [!NOTE]
> Executable lens commands (`solix.runMain`, `solix.debugMain`, `solix.runTest`, `solix.debugTest`) are handled client-side by the [VS Code Commands](../vscode/commands.md) layer, which delegates execution to `solix run`, `solix test`, or the DAP debug adapter.

## Entrypoint Matching for `main` and `test_*`

Before scanning declarations, `code_lenses` queries `workspace.project_manifest_for_uri(&snapshot.uri)` to read `manifest.main_entrypoint()` (defaulting to `"main"`) and `manifest.test_entrypoint()` (defaulting to `"test"`). It also reconstructs `file_package` by joining `ast.package` path segments with `"::"`.

The traversal inspects both top-level `Declaration::Method` nodes and `ClassMember::Method` nodes nested inside `Declaration::Class`. For class member methods, `Modifier::Static` is mandatory for both `main` and `test` lenses—instance methods are never treated as runnable entry points. Entry-point matching uses `matches_entrypoint(candidate_name, qualifier, target_symbol)`, where `qualifier` is `file_package` for top-level methods or `"{file_package}::{class_name}"` (or `class_name` when no package is declared) for static class methods. A method matches if `candidate_name == target_symbol`, `target_symbol` ends with `"::{candidate_name}"`, or the qualified candidate matches or suffixes `target_symbol`.

Test detection applies an additional convention: any top-level function or `static` class method whose name starts with `"test"` and whose parameter list is empty (`method_decl.parameters.is_empty()`) is classified as a test entry point alongside explicit `configured_test` matches. When a method matches both, `is_main` takes precedence over `is_test` (`if is_main { ... } else if is_test { ... }`).

## Emitted Commands & Reference Count Lenses

For each matched `main` entry point, `code_lenses` emits two lenses anchored at the method's `range`: `"▶ Run Main"` invoking `solix.runMain` with `[uri]`, and `"Debug Main"` invoking `solix.debugMain` with `[uri]`. For each matched `test_*` entry point, it emits `"▶ Run Test"` invoking `solix.runTest` with `[uri, method_name]` and `"Debug Test"` invoking `solix.debugTest` with `[uri, method_name]`.

In addition to execution lenses, every top-level `Declaration::Method` and `Declaration::Class` receives a `"{ref_count} references"` lens invoking `solix.showReferences` with `[uri, { "line": range.start.line, "character": range.start.character }]`. The `count_references` helper resolves the declaration's `fully_qualified_name` from `target_snapshot.last_good_semantic` when available (matching `source_id`, `name`, and `span` containment), then counts all matching entries in `semantic.resolved_symbols.values()` across every snapshot in `workspace.all_snapshots()`, falling back to `symbol.name` matching when semantic FQN metadata is absent.

> [!IMPORTANT]
> Because `count_references` aggregates `resolved_symbols` across `workspace.all_snapshots()`, reference counts reflect the last valid semantic pass of all open or indexed workspace files.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `code_lens.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Configures `CodeLensOptions` with `resolve_provider: Some(false)` and dispatches `textDocument/codeLens`.
- [Workspace & Manifest Resolution](workspace.md) — Supplies `project_manifest_for_uri` and `all_snapshots()` for entry-point configuration and reference counting.
- [VS Code Commands](../vscode/commands.md) — Implements the client-side `solix.runMain`, `solix.debugMain`, `solix.runTest`, `solix.debugTest`, and `solix.showReferences` handlers.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
