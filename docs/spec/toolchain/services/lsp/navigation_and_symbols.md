# LSP Navigation, Symbols, Hierarchy, Code Lens & Rename

| Field | Value |
| :--- | :--- |
| **Tier** | Consolidated Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/navigation.rs`](../../../../../crates/solix-lsp/src/navigation.rs), [`crates/solix-lsp/src/symbols.rs`](../../../../../crates/solix-lsp/src/symbols.rs), [`crates/solix-lsp/src/hierarchy.rs`](../../../../../crates/solix-lsp/src/hierarchy.rs), [`crates/solix-lsp/src/code_lens.rs`](../../../../../crates/solix-lsp/src/code_lens.rs), [`crates/solix-lsp/src/rename.rs`](../../../../../crates/solix-lsp/src/rename.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Consolidated behavioral specification covering: navigation, symbols, hierarchy, code_lens, rename.

## Go-To Definition & References (`navigation.rs`)

The navigation module implements six cross-file and intra-document LSP capabilities: `textDocument/definition`, `textDocument/typeDefinition`, `textDocument/implementation`, `textDocument/references`, `textDocument/documentHighlight`, and `textDocument/documentLink`. Operating on the compiled `AnalysisSnapshot` and `WorkspaceManager::all_snapshots()`, these handlers resolve symbol declarations, concrete class implementations, workspace-wide usages, read/write highlights, and clickable `import` or `"res://"` asset links.

A defining ergonomic feature of `navigation.rs` is **Definition Chaining** in `find_definition`: when the cursor is on a symbol usage, Go-To Definition jumps to the symbol's declaration; when the cursor is already inside the symbol's declaration span, invoking Go-To Definition a second time automatically chains to the declaration's underlying `Type` definition (such as the class defining a variable's type).

> [!NOTE]
> All six navigation handlers in `SolixLanguageServer` retrieve `workspace.get_snapshot(uri)` rather than `get_live_snapshot(uri)` so symbol spans align with the most recent compiled `ProgramAst` and `BoundSemanticSnapshot::resolved_symbols`. See [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) for request dispatch details.

#### Definition Chaining, Type Definition & Implementations

1. **Go-To Definition (`find_definition`)**: First checks if `target_offset` falls inside an `import` statement in `snapshot.ast.imports`; if so, it extracts the final path segment and searches `workspace.all_snapshots()` via `find_symbol_declaration_by_name`. Otherwise, it resolves `snapshot.symbol_at_offset(offset)`. If the cursor lies within `symbol.span` (`is_on_declaration`), it delegates to `resolve_type_location(workspace, semantic, &symbol.symbol_type)` to chain directly to the type's class declaration. Otherwise, it resolves the declaring file's `Url` via `resolve_source_url` (matching `symbol.source_id` across `workspace.all_snapshots()`) and returns `Location { uri, range }`.
2. **Go-To Type Definition (`find_type_definition`)**: Evaluates `snapshot.type_at_offset(offset)` and passes the resulting `Type` to `resolve_type_location`. `resolve_type_location` unwraps `Type::Class` and `Type::Array` (when its `element_type` is `Type::Class`), looks up the matching `Type::Class` symbol in `semantic.symbol_table.symbols`, locates its owning snapshot by `source_id`, and returns its declaration `Location` (falling back to `find_symbol_declaration_by_name`).
3. **Go-To Implementation (`find_implementations`)**: Resolves `snapshot.symbol_at_offset(offset)` and scans every `ClassLayout` in `semantic.layouts.values()` across two cases:
   - **Interface Declarations**: Matches `class_layout.itable_methods` keys against `symbol.name` or `symbol.fully_qualified_name`, returning the implementing class's `class_symbol_id` declaration location.
   - **Interface & Virtual Methods**: Inspects `class_layout.itable_methods.get(&symbol.name)` for interface method implementations, and iterates `class_layout.vtable_methods` for overriding methods where `impl_method.name == symbol.name && impl_method.id != symbol.id`.

---

## Document & Workspace Symbols (`symbols.rs`)

The symbols module implements both `textDocument/documentSymbol` (the per-file hierarchical outline tree used for editor breadcrumbs and outline views) and `workspace/symbol` (cross-project symbol search). By separating structural outline generation from semantic workspace indexing, `symbols.rs` keeps file outlines accurate even when semantic binding has not completed while still supporting fast fuzzy symbol lookup across all analyzed files.

`document_symbols` reads directly from `snapshot.ast` (`ProgramAst`), translating `package` declarations, classes (with nested fields, methods, constructors, and destructors), interfaces (with method signatures), enums (with variants), and top-level functions into `DocumentSymbolResponse::Nested`. Conversely, `workspace_symbols` queries `BoundSemanticSnapshot::symbol_table.symbols` across every snapshot in `WorkspaceManager::all_snapshots()`, matching case-insensitively against both `symbol.name` and `symbol.fully_qualified_name`.

> [!NOTE]
> In `SolixLanguageServer::symbol`, the `WorkspaceSymbolResponse::Nested` items returned by `workspace_symbols` are converted into `Vec<SymbolInformation>` so clients expecting the flat `SymbolInformation[]` response format receive uniform results. See [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) for the exact adapter logic.

#### Hierarchical Document Outline (`textDocument/documentSymbol`)

When `document_symbols(snapshot)` is called, it requires `snapshot.ast` to be present (returning `None` otherwise) and builds a `Vec<DocumentSymbol>` tree:

- **Package Declaration**: If `ast.package` is present, its `path` segments are joined with `.` and emitted as `SymbolKind::PACKAGE` with `detail: Some("package")`.
- **Classes (`Declaration::Class`)**: Emitted as `SymbolKind::CLASS` (`detail: Some("class")`) using `class_decl.span` as `range` and `class_decl.name_span` as `selection_range`. Its `children` list indexes `ClassMember::Field` (`SymbolKind::FIELD`), `ClassMember::Method` (`SymbolKind::METHOD`), `ClassMember::Constructor` (`SymbolKind::CONSTRUCTOR`, `detail: Some("constructor")`), and `ClassMember::Destructor` (`SymbolKind::METHOD`, `detail: Some("destructor")`, named `~<ClassName>`).
- **Interfaces (`Declaration::Interface`)**: Emitted as `SymbolKind::INTERFACE` (`detail: Some("interface")`) with `iface_decl.methods` nested as `SymbolKind::METHOD` children.
- **Enums (`Declaration::Enum`)**: Emitted as `SymbolKind::ENUM` (`detail: Some("enum")`) with `enum_decl.variants` nested as `SymbolKind::ENUM_MEMBER` children.
- **Top-Level Functions (`Declaration::Method`)**: Emitted as `SymbolKind::FUNCTION` (`detail: Some("function")`) with `children: None`.

Every `range` and `selection_range` is converted from UTF-8 byte spans to UTF-16 LSP ranges via `span_to_range`, and empty `children` vectors are normalized to `None`.

#### Workspace Symbol Search (`workspace/symbol`)

`workspace_symbols(workspace, query)` lowercases `query` and iterates over every `AnalysisSnapshot` returned by `workspace.all_snapshots()`. For each snapshot that has a `last_good_semantic` binding, it scans `semantic.symbol_table.symbols` and retains every symbol where `query_lower` is empty or appears as a substring of either `symbol.name.to_lowercase()` or `symbol.fully_qualified_name.to_lowercase()`.

Each matched symbol is mapped to a `SymbolKind` based on `symbol.symbol_type`: `Type::Class` maps to `SymbolKind::CLASS`, `Type::FunctionPointer` maps to `SymbolKind::METHOD`, and all other types map to `SymbolKind::FIELD`. The resulting `WorkspaceSymbol` records `container_name: Some(symbol.fully_qualified_name.clone())` and `location: OneOf::Left(Location { uri: snapshot.uri.clone(), range })`, returning `Some(WorkspaceSymbolResponse::Nested(results))`.

---

---

## Type & Call Hierarchy (`hierarchy.rs`)

The `hierarchy` module implements both the LSP Call Hierarchy (`callHierarchy/prepare`, `callHierarchy/incomingCalls`, `callHierarchy/outgoingCalls`) and Type Hierarchy (`typeHierarchy/prepare`, `typeHierarchy/supertypes`, `typeHierarchy/subtypes`) protocols for `solix-lsp`. These capabilities allow IDE users to trace caller/callee relationships across workspace files and inspect class/interface inheritance trees interactively.

Both hierarchies bootstrap from `snapshot.symbol_at_offset(offset)` during the `prepare` phase, then traverse `AnalysisSnapshot` ASTs across `workspace.all_snapshots()` to resolve incoming callers, outgoing callees, supertypes, and subtypes. When no matching items exist, each resolution handler returns `None` in accordance with LSP optional-result semantics.

> [!NOTE]
> Call and type hierarchy handlers are wired directly in [LSP Protocol & Lifecycle](protocol_and_workspace.md) (`prepare_call_hierarchy`, `incoming_calls`, `outgoing_calls`, `prepare_type_hierarchy`, `supertypes`, `subtypes`).

#### Call Hierarchy Resolution

`prepare_call_hierarchy` resolves the cursor position via `position_to_byte_offset` and `snapshot.symbol_at_offset(offset)`, wrapping the resulting symbol into a single-element `Vec<CallHierarchyItem>` with `SymbolKind::METHOD` and matching `range` and `selection_range`.

When the client requests `incoming_calls` for a `CallHierarchyItem`, the engine iterates over every snapshot in `workspace.all_snapshots()` that has a parsed `ProgramAst`. `collect_callers_in_ast` walks all top-level `Declaration::Method` and `ClassMember::Method` bodies, descending through `Statement::Expression` and `Statement::Block` statements. Whenever an `Expression::MethodCall` has a callee whose `Identifier` or `MemberAccess::member_span` text equals `item.name`, its call-site `Range` is recorded. If a method body contains one or more matching calls, a `CallHierarchyIncomingCall` is emitted with `from` set to the enclosing caller method and `from_ranges` containing every call-site range.

Conversely, `outgoing_calls` looks up the snapshot for `item.uri`, locates the `Declaration::Method` or `ClassMember::Method` whose span contains `item.range.start`, and walks its body statements (`Statement::Expression` and `Statement::Block`) to collect every `Expression::MethodCall` into `CallHierarchyOutgoingCall` entries. Both `incoming_calls` and `outgoing_calls` return `None` when the collected list is empty.

#### Type Hierarchy Resolution

`prepare_type_hierarchy` resolves `snapshot.symbol_at_offset(offset)` and requires `matches!(symbol.symbol_type, Type::Class { .. })`. If `symbol.modifiers` includes `Modifier::Abstract`, the returned `TypeHierarchyItem` is assigned `SymbolKind::INTERFACE`; otherwise it receives `SymbolKind::CLASS`, with `detail` populated from `symbol.fully_qualified_name`.

For `supertypes`, `hierarchy.rs` inspects the `Declaration::Class` matching `item.name` in `item.uri` and resolves both `class_decl.super_class` and every entry in `class_decl.interfaces` across `workspace.all_snapshots()` via `find_type_item`. For `subtypes`, it scans all `Declaration::Class` declarations across `workspace.all_snapshots()` and includes any class whose `super_class` or `interfaces` annotation text matches `item.name`. Both `supertypes` and `subtypes` return `None` when no related types are found.

> [!IMPORTANT]
> Cross-file hierarchy lookups depend on the ASTs currently cached in `WorkspaceManager`; files outside the active workspace or files with unrecoverable parse errors are skipped.

---

## Executable Main & Test CodeLens (`code_lens.rs`)

The `code_lens` module implements `textDocument/codeLens` for `solix-lsp`, surfacing inline actionable commands directly above executable entry points, test functions, and symbol declarations. Editors render these lenses as clickable links (`▶ Run Main`, `Debug Main`, `▶ Run Test`, `Debug Test`, and `<N> references`) without requiring users to switch to a terminal or remember CLI flags.

Because `server.rs` registers `CodeLensOptions { resolve_provider: Some(false) }`, every `CodeLens` returned by `code_lenses(&self.workspace, &snapshot)` is fully populated with its `Command` title, command identifier, and JSON arguments in a single pass. If the current buffer lacks a parsed `ProgramAst` (`snapshot.ast` is `None`), `code_lenses` returns an empty vector.

> [!NOTE]
> Executable lens commands (`solix.runMain`, `solix.debugMain`, `solix.runTest`, `solix.debugTest`) are handled client-side by the editor extension layer, which delegates execution to `solix run`, `solix test`, or the DAP debug adapter.

#### Entrypoint Matching for `main` and `test_*`

Before scanning declarations, `code_lenses` queries `workspace.project_manifest_for_uri(&snapshot.uri)` to read `manifest.main_entrypoint()` (defaulting to `"main"`) and `manifest.test_entrypoint()` (defaulting to `"test"`). It also reconstructs `file_package` by joining `ast.package` path segments with `"::"`.

The traversal inspects both top-level `Declaration::Method` nodes and `ClassMember::Method` nodes nested inside `Declaration::Class`. For class member methods, `Modifier::Static` is mandatory for both `main` and `test` lenses—instance methods are never treated as runnable entry points. Entry-point matching uses `matches_entrypoint(candidate_name, qualifier, target_symbol)`, where `qualifier` is `file_package` for top-level methods or `"{file_package}::{class_name}"` (or `class_name` when no package is declared) for static class methods. A method matches if `candidate_name == target_symbol`, `target_symbol` ends with `"::{candidate_name}"`, or the qualified candidate matches or suffixes `target_symbol`.

Test detection applies an additional convention: any top-level function or `static` class method whose name starts with `"test"` and whose parameter list is empty (`method_decl.parameters.is_empty()`) is classified as a test entry point alongside explicit `configured_test` matches. When a method matches both, `is_main` takes precedence over `is_test` (`if is_main { ... } else if is_test { ... }`).

#### Emitted Commands & Reference Count Lenses

For each matched `main` entry point, `code_lenses` emits two lenses anchored at the method's `range`: `"▶ Run Main"` invoking `solix.runMain` with `[uri]`, and `"Debug Main"` invoking `solix.debugMain` with `[uri]`. For each matched `test_*` entry point, it emits `"▶ Run Test"` invoking `solix.runTest` with `[uri, method_name]` and `"Debug Test"` invoking `solix.debugTest` with `[uri, method_name]`.

In addition to execution lenses, every top-level `Declaration::Method` and `Declaration::Class` receives a `"{ref_count} references"` lens invoking `solix.showReferences` with `[uri, { "line": range.start.line, "character": range.start.character }]`. The `count_references` helper resolves the declaration's `fully_qualified_name` from `target_snapshot.last_good_semantic` when available (matching `source_id`, `name`, and `span` containment), then counts all matching entries in `semantic.resolved_symbols.values()` across every snapshot in `workspace.all_snapshots()`, falling back to `symbol.name` matching when semantic FQN metadata is absent.

> [!IMPORTANT]
> Because `count_references` aggregates `resolved_symbols` across `workspace.all_snapshots()`, reference counts reflect the last valid semantic pass of all open or indexed workspace files.

---

## Workspace Symbol Rename (`rename.rs`)

The `rename` module implements `textDocument/prepareRename` and `textDocument/rename` for `solix-lsp`, enabling safe, workspace-wide renaming of local variables, methods, classes, and fields. Rather than performing blind textual find-and-replace, `rename.rs` enforces lexical, semantic, and ownership invariants before delegating reference collection to [Go-To Definition & References](navigation_and_symbols.md) (`find_references`).

The server advertises `rename_provider` with `prepare_provider: Some(true)` in [LSP Protocol & Lifecycle](protocol_and_workspace.md). During `textDocument/rename`, `server.rs` calls `rename_symbol_checked` and maps any `Err(message)` validation failure directly into a JSON-RPC `invalid_params` error so the editor surfaces a clear explanation to the user instead of applying a broken edit.

> [!IMPORTANT]
> Renaming external dependency symbols, synthetic built-in symbols, or the `main` program entry point is strictly blocked at both the `prepare_rename` and `rename_symbol_checked` stages.

#### Prepare Rename Validation (`prepare_rename`)

When an editor triggers `textDocument/prepareRename`, `prepare_rename` converts the cursor `Position` into a byte offset and looks up the symbol via `snapshot.symbol_at_offset(offset)`. If no symbol exists at the cursor, it returns `None`.

Before returning `PrepareRenameResponse::Range`, `prepare_rename` enforces three safety guards:
- **Entry-point protection:** Symbols named `"main"` are rejected (`symbol.name == "main"`).
- **Workspace ownership:** Symbols belonging to another source unit or external package (`symbol.source_id != snapshot.source_id`) are rejected so read-only library headers and dependencies cannot be mutated.
- **Valid source span:** Synthetic or compiler-generated symbols with a default span (`symbol.span == Span::default()`) are rejected.

If all checks pass, `prepare_rename` returns `PrepareRenameResponse::Range(span_to_range(&snapshot.source_text, symbol.span))` so the client can highlight the exact identifier range for inline editing.

#### Safe Multi-File Rename Checks (`rename_symbol_checked`)

When the user commits a new identifier, `rename_symbol_checked` runs four sequential validation and edit-generation stages (with `rename_symbol` providing an `Option<WorkspaceEdit>` wrapper around `.ok()`):

1. **Identifier & Keyword Validation:** `is_valid_identifier(&new_name)` verifies that `new_name` is non-empty, begins with an alphabetic character or `_`, and consists solely of alphanumeric characters or `_`. Immediately afterward, `solix_common::tokens::lookup_keyword(&new_name)` ensures the proposed name is not a reserved Solix keyword, returning `Err("Cannot rename symbol to reserved keyword '<new_name>'")` if it matches.
2. **Target Symbol Mutability Re-Check:** Re-validates `snapshot.symbol_at_offset(offset)` against the same `"main"`, `source_id != snapshot.source_id`, and `Span::default()` guards, returning descriptive error strings (`"Cannot rename the 'main' entry point"` or `"Cannot rename external or read-only library symbol"`).
3. **Same-Scope Collision Detection:** Inspects `snapshot.last_good_semantic` (`symbol_table.symbols`) for any other symbol (`candidate.id != target_symbol.id`) in the same file (`candidate.source_id == snapshot.source_id`) and same enclosing parent (`candidate.parent_symbol == target_symbol.parent_symbol`) whose `name == new_name`. If a collision is detected, the rename aborts with `Err("Symbol '<new_name>' already exists in this scope")`.
4. **Workspace-Wide `WorkspaceEdit` Assembly:** Invokes `find_references(workspace, snapshot, position, true)` (including the declaration itself) and groups every resulting `Location` into `HashMap<Url, Vec<TextEdit>>` with `new_text: new_name.clone()`, returning `WorkspaceEdit { changes: Some(changes_map), ..Default::default() }`.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides `AnalysisSnapshot`, `BoundSemanticSnapshot::layouts`, `resolved_symbols`, and `workspace_root()`.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Provides `position_to_byte_offset` and `span_to_range`.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides `AnalysisSnapshot::ast`, `last_good_semantic`, and `WorkspaceManager::all_snapshots()`.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Provides `span_to_range` for UTF-16 outline and workspace location ranges.
- [LSP Index](README.md) — Lists `hierarchy.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Dispatches all six call and type hierarchy JSON-RPC requests.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Supplies `get_snapshot` and `all_snapshots()` for cross-file traversal.
- [Go-To Definition & References](navigation_and_symbols.md) — Companion symbol navigation module operating on `AnalysisSnapshot`.
- [LSP Index](README.md) — Lists `code_lens.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Configures `CodeLensOptions` with `resolve_provider: Some(false)` and dispatches `textDocument/codeLens`.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Supplies `project_manifest_for_uri` and `all_snapshots()` for entry-point configuration and reference counting.
- [LSP Index](README.md) — Lists `rename.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Registers `prepare_provider: Some(true)` and maps `rename_symbol_checked` errors to JSON-RPC `invalid_params`.
- [Go-To Definition & References](navigation_and_symbols.md) — Provides `find_references(..., true)` for multi-file declaration and reference span collection.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Supplies `AnalysisSnapshot` and `WorkspaceManager` state.

### Used By / Referenced From
- [Toolchain Services Index](../README.md) — Navigates consolidated LSP and DAP specifications.
