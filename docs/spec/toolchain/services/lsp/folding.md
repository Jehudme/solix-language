# Code Folding Ranges (`folding.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/folding.rs`](../../../../../crates/solix-lsp/src/folding.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `folding` module implements `textDocument/foldingRange` for `solix-lsp`, computing collapsible editor regions for contiguous `import` blocks, top-level and class-nested declarations, and multi-line block comments. By deriving fold boundaries directly from parsed `ProgramAst` spans and lexical `TokenKind::CommentMultiLine` tokens, the language server gives editors accurate structural folding that respects Solix syntax rather than relying on fragile indentation heuristics.

Every emitted `FoldingRange` carries zero-based `start_line`, `start_character`, `end_line`, and `end_character` coordinates converted from byte offsets via `byte_offset_to_position`, along with a standardized `collapsed_text` placeholder of `"..."`. Single-line constructs are automatically filtered out so editors never display redundant fold gutters on one-line declarations or inline comments.

> [!NOTE]
> The server advertises `folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true))` in [LSP Protocol & Lifecycle](protocol.md) and calls `folding_ranges(&snapshot)` on demand.

## Region Categories & AST Traversal

`folding_ranges` constructs its output in three sequential passes over `AnalysisSnapshot`:

1. **Contiguous Import Block (`FoldingRangeKind::Imports`):** If `snapshot.ast` is present and `ast.imports` is non-empty, the engine spans from `ast.imports[0].span.start` to `ast.imports[last].span.end`. When `end_pos.line > start_pos.line`, it emits a single `FoldingRange` with `kind: Some(FoldingRangeKind::Imports)` covering the entire import header.
2. **Declarations (`FoldingRangeKind::Region`):** Iterating through `ast.declarations`, `folding_ranges` emits `FoldingRangeKind::Region` entries for every `Declaration::Class`, `Declaration::Interface`, `Declaration::Enum`, and top-level `Declaration::Method`. For `Declaration::Class`, it also descends into `class_decl.members` to emit nested `FoldingRangeKind::Region` entries for `ClassMember::Method`, `ClassMember::Constructor`, and `ClassMember::Destructor` declarations.
3. **Multi-Line Comments (`FoldingRangeKind::Comment`):** Independently of `snapshot.ast`, the engine scans `snapshot.tokens` for `TokenKind::CommentMultiLine` tokens and passes each token span to `add_folding_range_from_span` with `kind: Some(FoldingRangeKind::Comment)`. Because this pass operates on lexer tokens, comment folding remains functional even when syntax errors prevent full AST construction.

## Single-Line Suppression & Partial-Parse Behavior

All declaration and comment folding ranges pass through `add_folding_range_from_span`, which enforces the invariant `end_pos.line > start_pos.line`. Any import list, one-line method, empty single-line class, or single-line `/* comment */` whose start and end positions fall on the same line is silently omitted.

When `snapshot.ast` is `None` due to a severe syntax error, passes 1 and 2 are skipped while pass 3 continues to emit `FoldingRangeKind::Comment` ranges from `snapshot.tokens`. Statement-level control-flow blocks inside method bodies (such as `if` or `for` bodies) are not emitted as separate folding ranges; folding granularity stops at the method, constructor, and destructor level.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `folding.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Advertises `folding_range_provider` and dispatches `textDocument/foldingRange`.
- [Workspace & Manifest Resolution](workspace.md) — Provides the `AnalysisSnapshot` containing `ast`, `tokens`, and `source_text`.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
