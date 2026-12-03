# Smart AST Selection Ranges (`selection_range.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/selection_range.rs`](../../../../../crates/solix-lsp/src/selection_range.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `selection_range` module implements `textDocument/selectionRange` for `solix-lsp`, enabling editors to expand or shrink text selections along Solix's syntactic hierarchy rather than relying solely on character or word boundaries. Given a list of cursor `Position` values, `selection_ranges` constructs a linked chain of `SelectionRange` nodes for each cursor, starting at the innermost enclosing token or identifier and stepping outward through method, class, program AST, and full-document spans.

Because `SelectionRange` chains are built from byte-offset spans in `AnalysisSnapshot`, the module operates purely on lexical tokens and parsed `ProgramAst` nodes without requiring a successful semantic binding pass. Even when a file contains syntax errors that prevent AST construction, token-level and full-document fallback spans remain available.

> [!NOTE]
> The server advertises `selection_range_provider: Some(SelectionRangeProviderCapability::Simple(true))` in [LSP Protocol & Lifecycle](protocol.md) and dispatches requests to `selection_ranges(&snapshot, positions)`.

## Span Collection & Nesting Algorithm

For each `Position` in `positions`, `selection_ranges` converts the UTF-16 line/character coordinates to a `u32` byte offset (`target_offset`) via `position_to_byte_offset`. It then populates a flat vector `enclosing_spans` from three sources:

1. **Full Document Span:** Unconditionally pushes `Span::new(0, 0, snapshot.source_text.len() as u32)` as the outermost boundary.
2. **AST Declaration Hierarchy:** When `snapshot.ast` is present, `collect_selection_spans_in_ast` checks `ast.span`, then descends into `Declaration::Class` (`class_decl.span`, `class_decl.name_span`, and nested `ClassMember::Method` `method_decl.span` and `method_decl.name_span`) as well as top-level `Declaration::Method` (`method_decl.span` and `method_decl.name_span`). Any span satisfying `span.start <= target_offset && target_offset <= span.end` is appended.
3. **Lexical Token:** Scans `snapshot.tokens` and appends the first token whose span satisfies `token.span.start <= target_offset && target_offset <= token.span.end`.

Once all enclosing spans are collected, `selection_ranges` sorts them ascending by `span.length()` and calls `dedup()` to eliminate identical adjacent spans (for example, when a `name_span` and its underlying identifier token share exact offsets). It then iterates in reverse (`enclosing_spans.iter().rev()`, from largest to smallest), converting each `Span` via `span_to_range` and wrapping each inner `SelectionRange` with `parent: current_range`.

## Edge Cases & Fallback Behavior

If `enclosing_spans` produces a valid chain, the innermost `SelectionRange` is pushed to the result list. In the degenerate case where no spans are constructed (for example, an empty document or unexpected state where `current_range` is `None`), `selection_ranges` falls back to a zero-width `Range { start: pos, end: pos }` with `parent: None` so the returned vector always preserves a 1-to-1 positional correspondence with the input `positions` slice.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `selection_range.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Advertises `selection_range_provider` and dispatches `textDocument/selectionRange`.
- [Workspace & Manifest Resolution](workspace.md) — Provides the `AnalysisSnapshot` containing `ast`, `tokens`, and `source_text`.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
