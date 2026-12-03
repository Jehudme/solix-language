# Type & Documentation Hover (`hover.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/hover.rs`](../../../../../crates/solix-lsp/src/hover.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The hover provider in `hover.rs` implements `textDocument/hover`, surfacing symbol signatures, memory layout diagnostics, Automatic Reference Counting (ARC) representation status, and attached doc comments in a structured Markdown tooltip. When an editor requests hover information at a cursor `Position`, the handler converts the UTF-16 coordinate to a UTF-8 byte offset via `position_to_byte_offset` and queries the live `AnalysisSnapshot`'s `last_good_semantic` bindings.

If a declared or referenced symbol spans the cursor offset (`snapshot.symbol_at_offset`), `hover` builds a multi-section Markdown card separated by horizontal rules (`---`) and highlights the symbol's `Range` in the editor. If no symbol entry is directly under the cursor—such as on a literal or compound sub-expression—it falls back to `snapshot.type_at_offset` to display the inferred `Type` from `BoundSemanticSnapshot::node_types`.

> [!NOTE]
> Because `SolixLanguageServer::hover` requests `workspace.get_live_snapshot(uri)`, hover tooltips remain available using the last-known-good `BoundSemanticSnapshot` even while the user is typing unclosed expressions before a clean re-bind succeeds. See [Workspace & Manifest Resolution](workspace.md) for details on semantic snapshot retention.

## Symbol Tooltip Formatting & ARC Layout Metadata

When `snapshot.symbol_at_offset(offset)` returns a `SymbolEntry`, `hover` assembles up to three Markdown sections joined by `"\n\n---\n\n"`:

1. **Solix Signature Block**: Formatted as a fenced `solix` code block. `Type::Class` symbols render as `class <symbol_name>`; `Type::FunctionPointer` symbols render `symbol.to_signature_string()` prefixed with `static ` when `symbol.is_static` is true; all other symbols (fields, locals, parameters, constants) render `[const |static ]<symbol_type> <name>`.
2. **Memory Layout & ARC Representation**: Using `BoundSemanticSnapshot::layouts` (populated by the binder's layout pass), `hover` enriches class and field tooltips with runtime memory details:
   - For `Type::Class` symbols with a matching `ClassLayout`, it displays **`sizeof`**: `` `<instance_size_bytes>B` `` and the **ARC Status**. Classes with zero `reference_field_offsets` are labeled `` `ObjectPod` (Value/Pod payload, zero ref-fields) ``, while classes containing managed references display `` `Object` (<N> ref-fields, <M> weak) ``.
   - For member fields with a `parent_symbol` whose `ClassLayout::field_offsets` contains `symbol.name`, it displays **Field Offset**: `` `+<byte_offset>B` ``.
3. **Attached Doc Comments**: Calls `snapshot.extract_doc_comment_for_span(symbol.span)` to append any immediately preceding `///` or `/** ... */` documentation block.

Finally, `hover` computes `range: Some(span_to_range(&snapshot.source_text, symbol.span))` and returns `MarkupContent { kind: MarkupKind::Markdown, value }`.

## Expression Type Fallback

When the cursor rests on an anonymous expression (for example, a binary arithmetic expression, array literal, or chained call result) that does not map to a single `SymbolEntry`, `hover` invokes `snapshot.type_at_offset(offset)`. This helper searches `BoundSemanticSnapshot::node_types` for the smallest-length `Span` enclosing `offset`. When found, `hover` returns a concise `solix` fenced code block containing the evaluated `Type` with `range: None`; otherwise, it returns `None`.

> [!TIP]
> The `ObjectPod` vs `Object` distinction shown in class hover cards reflects the VM's cycle-collector and heap-header optimization: classes without reference fields avoid cycle-collector tracking overhead at runtime. See [Memory & ARC](../../../runtime/memory/README.md) for the underlying object layout contract.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](workspace.md) — Provides `AnalysisSnapshot`, `BoundSemanticSnapshot::layouts`, `symbol_at_offset`, `type_at_offset`, and `extract_doc_comment_for_span`.
- [Diagnostic Mapping & Doc Anchors](diagnostics.md) — Provides `position_to_byte_offset` and `span_to_range` for coordinate conversion.
- [Memory & ARC](../../../runtime/memory/README.md) — Specifies the `Object` and `ObjectPod` runtime representations surfaced in hover layout metadata.

### Used By / Referenced From
- [LSP Index](README.md) — Indexes `hover.md` as the specification for `textDocument/hover`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Dispatches `textDocument/hover` requests to `hover::hover` using `get_live_snapshot`.
