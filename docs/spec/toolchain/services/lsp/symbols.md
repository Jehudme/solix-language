# Document & Workspace Symbols (`symbols.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/symbols.rs`](../../../../../crates/solix-lsp/src/symbols.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The symbols module implements both `textDocument/documentSymbol` (the per-file hierarchical outline tree used for editor breadcrumbs and outline views) and `workspace/symbol` (cross-project symbol search). By separating structural outline generation from semantic workspace indexing, `symbols.rs` keeps file outlines accurate even when semantic binding has not completed while still supporting fast fuzzy symbol lookup across all analyzed files.

`document_symbols` reads directly from `snapshot.ast` (`ProgramAst`), translating `package` declarations, classes (with nested fields, methods, constructors, and destructors), interfaces (with method signatures), enums (with variants), and top-level functions into `DocumentSymbolResponse::Nested`. Conversely, `workspace_symbols` queries `BoundSemanticSnapshot::symbol_table.symbols` across every snapshot in `WorkspaceManager::all_snapshots()`, matching case-insensitively against both `symbol.name` and `symbol.fully_qualified_name`.

> [!NOTE]
> In `SolixLanguageServer::symbol`, the `WorkspaceSymbolResponse::Nested` items returned by `workspace_symbols` are converted into `Vec<SymbolInformation>` so clients expecting the flat `SymbolInformation[]` response format receive uniform results. See [LSP Server Protocol & Lifecycle](protocol.md) for the exact adapter logic.

## Hierarchical Document Outline (`textDocument/documentSymbol`)

When `document_symbols(snapshot)` is called, it requires `snapshot.ast` to be present (returning `None` otherwise) and builds a `Vec<DocumentSymbol>` tree:

- **Package Declaration**: If `ast.package` is present, its `path` segments are joined with `.` and emitted as `SymbolKind::PACKAGE` with `detail: Some("package")`.
- **Classes (`Declaration::Class`)**: Emitted as `SymbolKind::CLASS` (`detail: Some("class")`) using `class_decl.span` as `range` and `class_decl.name_span` as `selection_range`. Its `children` list indexes `ClassMember::Field` (`SymbolKind::FIELD`), `ClassMember::Method` (`SymbolKind::METHOD`), `ClassMember::Constructor` (`SymbolKind::CONSTRUCTOR`, `detail: Some("constructor")`), and `ClassMember::Destructor` (`SymbolKind::METHOD`, `detail: Some("destructor")`, named `~<ClassName>`).
- **Interfaces (`Declaration::Interface`)**: Emitted as `SymbolKind::INTERFACE` (`detail: Some("interface")`) with `iface_decl.methods` nested as `SymbolKind::METHOD` children.
- **Enums (`Declaration::Enum`)**: Emitted as `SymbolKind::ENUM` (`detail: Some("enum")`) with `enum_decl.variants` nested as `SymbolKind::ENUM_MEMBER` children.
- **Top-Level Functions (`Declaration::Method`)**: Emitted as `SymbolKind::FUNCTION` (`detail: Some("function")`) with `children: None`.

Every `range` and `selection_range` is converted from UTF-8 byte spans to UTF-16 LSP ranges via `span_to_range`, and empty `children` vectors are normalized to `None`.

## Workspace Symbol Search (`workspace/symbol`)

`workspace_symbols(workspace, query)` lowercases `query` and iterates over every `AnalysisSnapshot` returned by `workspace.all_snapshots()`. For each snapshot that has a `last_good_semantic` binding, it scans `semantic.symbol_table.symbols` and retains every symbol where `query_lower` is empty or appears as a substring of either `symbol.name.to_lowercase()` or `symbol.fully_qualified_name.to_lowercase()`.

Each matched symbol is mapped to a `SymbolKind` based on `symbol.symbol_type`: `Type::Class` maps to `SymbolKind::CLASS`, `Type::FunctionPointer` maps to `SymbolKind::METHOD`, and all other types map to `SymbolKind::FIELD`. The resulting `WorkspaceSymbol` records `container_name: Some(symbol.fully_qualified_name.clone())` and `location: OneOf::Left(Location { uri: snapshot.uri.clone(), range })`, returning `Some(WorkspaceSymbolResponse::Nested(results))`.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](workspace.md) — Provides `AnalysisSnapshot::ast`, `last_good_semantic`, and `WorkspaceManager::all_snapshots()`.
- [Diagnostic Mapping & Doc Anchors](diagnostics.md) — Provides `span_to_range` for UTF-16 outline and workspace location ranges.

### Used By / Referenced From
- [LSP Index](README.md) — Indexes `symbols.md` as the specification for `textDocument/documentSymbol` and `workspace/symbol`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Dispatches `document_symbol` and `symbol` requests and adapts `WorkspaceSymbolResponse` to `SymbolInformation`.
