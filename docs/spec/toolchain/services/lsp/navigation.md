# Go-To Definition & References (`navigation.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/navigation.rs`](../../../../../crates/solix-lsp/src/navigation.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The navigation module implements six cross-file and intra-document LSP capabilities: `textDocument/definition`, `textDocument/typeDefinition`, `textDocument/implementation`, `textDocument/references`, `textDocument/documentHighlight`, and `textDocument/documentLink`. Operating on the compiled `AnalysisSnapshot` and `WorkspaceManager::all_snapshots()`, these handlers resolve symbol declarations, concrete class implementations, workspace-wide usages, read/write highlights, and clickable `import` or `"res://"` asset links.

A defining ergonomic feature of `navigation.rs` is **Definition Chaining** in `find_definition`: when the cursor is on a symbol usage, Go-To Definition jumps to the symbol's declaration; when the cursor is already inside the symbol's declaration span, invoking Go-To Definition a second time automatically chains to the declaration's underlying `Type` definition (such as the class defining a variable's type).

> [!NOTE]
> All six navigation handlers in `SolixLanguageServer` retrieve `workspace.get_snapshot(uri)` rather than `get_live_snapshot(uri)` so symbol spans align with the most recent compiled `ProgramAst` and `BoundSemanticSnapshot::resolved_symbols`. See [LSP Server Protocol & Lifecycle](protocol.md) for request dispatch details.

## Definition Chaining, Type Definition & Implementations

1. **Go-To Definition (`find_definition`)**: First checks if `target_offset` falls inside an `import` statement in `snapshot.ast.imports`; if so, it extracts the final path segment and searches `workspace.all_snapshots()` via `find_symbol_declaration_by_name`. Otherwise, it resolves `snapshot.symbol_at_offset(offset)`. If the cursor lies within `symbol.span` (`is_on_declaration`), it delegates to `resolve_type_location(workspace, semantic, &symbol.symbol_type)` to chain directly to the type's class declaration. Otherwise, it resolves the declaring file's `Url` via `resolve_source_url` (matching `symbol.source_id` across `workspace.all_snapshots()`) and returns `Location { uri, range }`.
2. **Go-To Type Definition (`find_type_definition`)**: Evaluates `snapshot.type_at_offset(offset)` and passes the resulting `Type` to `resolve_type_location`. `resolve_type_location` unwraps `Type::Class` and `Type::Array` (when its `element_type` is `Type::Class`), looks up the matching `Type::Class` symbol in `semantic.symbol_table.symbols`, locates its owning snapshot by `source_id`, and returns its declaration `Location` (falling back to `find_symbol_declaration_by_name`).
3. **Go-To Implementation (`find_implementations`)**: Resolves `snapshot.symbol_at_offset(offset)` and scans every `ClassLayout` in `semantic.layouts.values()` across two cases:
   - **Interface Declarations**: Matches `class_layout.itable_methods` keys against `symbol.name` or `symbol.fully_qualified_name`, returning the implementing class's `class_symbol_id` declaration location.
   - **Interface & Virtual Methods**: Inspects `class_layout.itable_methods.get(&symbol.name)` for interface method implementations, and iterates `class_layout.vtable_methods` for overriding methods where `impl_method.name == symbol.name && impl_method.id != symbol.id`.

## References, Document Highlights & Document Links

- **Workspace-Wide References (`find_references`)**: Resolves `target_symbol` via `symbol_at_offset(offset)`. If `params.context.include_declaration` is true, it pushes the declaration `Location` first. It then iterates over every `other_snapshot` in `workspace.all_snapshots()` and collects every `(usage_span, symbol_id)` in `semantic.resolved_symbols` where `*symbol_id == target_symbol.id`.
- **Read/Write Document Highlights (`document_highlights`)**: Highlights all occurrences of `target_symbol` within the current document, distinguishing writes from reads. `collect_write_spans_in_ast` walks `Declaration::Method` and `Declaration::Class` method bodies (`Expression::Assignment` targets and `OperatorIncrement`/`OperatorDecrement` unary operands) to build a `write_spans` set. The declaration span is emitted as `DocumentHighlightKind::READ`, and each matching usage in `semantic.resolved_symbols` is tagged `DocumentHighlightKind::WRITE` if present in `write_spans` or `DocumentHighlightKind::READ` otherwise.
- **Document Links (`document_links`)**: Emits clickable `DocumentLink` ranges for two kinds of targets: (1) every `import` statement in `snapshot.ast.imports` whose final segment resolves via `find_symbol_declaration_by_name`, and (2) every `TokenKind::String` literal in `snapshot.tokens` whose unquoted text begins with `"res://"`, mapping it to `<workspace_root>/assets/<resource_path>` when `workspace.workspace_root()` is configured.

> [!TIP]
> Because `find_references` searches all cached `AnalysisSnapshot` entries in `WorkspaceManager`, closed project files that were previously analyzed remain searchable without re-opening them in the editor.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](workspace.md) — Provides `AnalysisSnapshot`, `BoundSemanticSnapshot::layouts`, `resolved_symbols`, and `workspace_root()`.
- [Diagnostic Mapping & Doc Anchors](diagnostics.md) — Provides `position_to_byte_offset` and `span_to_range`.

### Used By / Referenced From
- [LSP Index](README.md) — Indexes `navigation.md` as the specification for Go-To Definition, Type Definition, Implementation, References, Document Highlights, and Document Links.
- [LSP Server Protocol & Lifecycle](protocol.md) — Dispatches all six navigation JSON-RPC requests to `navigation.rs`.
