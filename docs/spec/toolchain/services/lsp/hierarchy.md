# Type & Call Hierarchy (`hierarchy.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/hierarchy.rs`](../../../../../crates/solix-lsp/src/hierarchy.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `hierarchy` module implements both the LSP Call Hierarchy (`callHierarchy/prepare`, `callHierarchy/incomingCalls`, `callHierarchy/outgoingCalls`) and Type Hierarchy (`typeHierarchy/prepare`, `typeHierarchy/supertypes`, `typeHierarchy/subtypes`) protocols for `solix-lsp`. These capabilities allow IDE users to trace caller/callee relationships across workspace files and inspect class/interface inheritance trees interactively.

Both hierarchies bootstrap from `snapshot.symbol_at_offset(offset)` during the `prepare` phase, then traverse `AnalysisSnapshot` ASTs across `workspace.all_snapshots()` to resolve incoming callers, outgoing callees, supertypes, and subtypes. When no matching items exist, each resolution handler returns `None` in accordance with LSP optional-result semantics.

> [!NOTE]
> Call and type hierarchy handlers are wired directly in [LSP Protocol & Lifecycle](protocol.md) (`prepare_call_hierarchy`, `incoming_calls`, `outgoing_calls`, `prepare_type_hierarchy`, `supertypes`, `subtypes`).

## Call Hierarchy Resolution

`prepare_call_hierarchy` resolves the cursor position via `position_to_byte_offset` and `snapshot.symbol_at_offset(offset)`, wrapping the resulting symbol into a single-element `Vec<CallHierarchyItem>` with `SymbolKind::METHOD` and matching `range` and `selection_range`.

When the client requests `incoming_calls` for a `CallHierarchyItem`, the engine iterates over every snapshot in `workspace.all_snapshots()` that has a parsed `ProgramAst`. `collect_callers_in_ast` walks all top-level `Declaration::Method` and `ClassMember::Method` bodies, descending through `Statement::Expression` and `Statement::Block` statements. Whenever an `Expression::MethodCall` has a callee whose `Identifier` or `MemberAccess::member_span` text equals `item.name`, its call-site `Range` is recorded. If a method body contains one or more matching calls, a `CallHierarchyIncomingCall` is emitted with `from` set to the enclosing caller method and `from_ranges` containing every call-site range.

Conversely, `outgoing_calls` looks up the snapshot for `item.uri`, locates the `Declaration::Method` or `ClassMember::Method` whose span contains `item.range.start`, and walks its body statements (`Statement::Expression` and `Statement::Block`) to collect every `Expression::MethodCall` into `CallHierarchyOutgoingCall` entries. Both `incoming_calls` and `outgoing_calls` return `None` when the collected list is empty.

## Type Hierarchy Resolution

`prepare_type_hierarchy` resolves `snapshot.symbol_at_offset(offset)` and requires `matches!(symbol.symbol_type, Type::Class { .. })`. If `symbol.modifiers` includes `Modifier::Abstract`, the returned `TypeHierarchyItem` is assigned `SymbolKind::INTERFACE`; otherwise it receives `SymbolKind::CLASS`, with `detail` populated from `symbol.fully_qualified_name`.

For `supertypes`, `hierarchy.rs` inspects the `Declaration::Class` matching `item.name` in `item.uri` and resolves both `class_decl.super_class` and every entry in `class_decl.interfaces` across `workspace.all_snapshots()` via `find_type_item`. For `subtypes`, it scans all `Declaration::Class` declarations across `workspace.all_snapshots()` and includes any class whose `super_class` or `interfaces` annotation text matches `item.name`. Both `supertypes` and `subtypes` return `None` when no related types are found.

> [!IMPORTANT]
> Cross-file hierarchy lookups depend on the ASTs currently cached in `WorkspaceManager`; files outside the active workspace or files with unrecoverable parse errors are skipped.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `hierarchy.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Dispatches all six call and type hierarchy JSON-RPC requests.
- [Workspace & Manifest Resolution](workspace.md) — Supplies `get_snapshot` and `all_snapshots()` for cross-file traversal.
- [Go-To Definition & References](navigation.md) — Companion symbol navigation module operating on `AnalysisSnapshot`.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
