# Inline Type & Parameter Inlay Hints (`inlay_hints.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/inlay_hints.rs`](../../../../../crates/solix-lsp/src/inlay_hints.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `inlay_hints` module implements the LSP `textDocument/inlayHint` capability for `solix-lsp`, rendering non-intrusive inline annotations inside the editor's visible viewport without mutating source text. Specifically, the engine emits two categories of virtual hints: call-site parameter name labels (`param_name: `) before arguments in method and constructor calls, and RAII scope-exit markers (` ~RAII`) at the closing brace of lexical blocks that own local instances with destructors.

Because Solix uses deterministic Automatic Reference Counting (ARC) with lexical `~ClassName()` finalization, understanding when a block triggers deterministic cleanup and which parameter receives each positional argument can be non-obvious in dense call chains. By combining parsed AST spans from `AnalysisSnapshot` with resolved type and symbol metadata from the [Binder](../../../compilation/pipeline/binder/README.md), `inlay_hints` computes viewport-filtered annotations on demand while suppressing noisy or redundant hints whenever semantic data is unavailable or a block owns no RAII-managed locals.

> [!NOTE]
> The server advertises `inlay_hint_provider: Some(OneOf::Left(true))` during capability negotiation in [LSP Protocol & Lifecycle](protocol.md) and dispatches viewport requests to `inlay_hints(&snapshot, range)`.

## Viewport Filtering & AST Traversal

When an editor requests `textDocument/inlayHint`, `inlay_hints` converts the requested LSP `Range` into byte offsets (`start_offset` and `end_offset`) using `position_to_byte_offset`. If `snapshot.ast` is `None` because the current buffer failed to parse into a recoverable `ProgramAst`, the handler returns an empty vector immediately rather than guessing from raw tokens.

For a valid AST, `collect_inlay_hints_in_ast` iterates over top-level `Declaration::Method` bodies and every `Declaration::Class` member body (`Method`, `Constructor`, `Destructor`, and `Operator`). Statement traversal recursively descends through nested `Block`, `Expression`, `VariableDeclaration`, `If`, `While`, `DoWhile`, `For`, and `Return` nodes, while expression traversal descends through nested `MethodCall`, `NewInstance`, `Assignment`, `Binary`, `Unary`, `MemberAccess`, `ArrayAccess`, and `ArrayLiteral` nodes. Every candidate hint is checked against `[start_offset, end_offset]` so only hints overlapping the requested viewport range are emitted.

## Call-Site Parameter Labels

For `Expression::MethodCall` and `Expression::NewInstance` expressions whose spans overlap `[start_offset, end_offset]`, `collect_inlay_hints_in_expression` queries `snapshot.last_good_semantic` to resolve the target signature. For method calls, it first checks `semantic.resolved_symbols` at the `MemberAccess::member_span` or `Identifier::span`, preferring a `Type::FunctionPointer` symbol whose `parameter_types.len()` matches `arguments.len()`. If direct span resolution does not yield an exact arity match, it falls back to scanning `semantic.symbol_table.symbols` by `callee_name`, again prioritizing arity matches before falling back to the first matching symbol name.

For `NewInstance` expressions, the engine extracts the base type name from `TypeAnnotation::Named` or `TypeAnnotation::Generic`, resolves the class symbol via `resolved_symbols` or `symbol_table.symbols`, and locates the child symbol where `parent_symbol == Some(class_sym.id)` and `name == "constructor"` (preferring exact argument count). For each argument at `index < parameter_types.len()`, an `InlayHint` with `InlayHintKind::PARAMETER` is placed at `argument.span().start` with label `"{param_name}: "` (defaulting to `"arg"` if the parameter name is missing or empty) and a tooltip showing `"{param_type} {param_name}"`.

## RAII & Type Inlay Suppression Rules

Unlike languages that annotate every inferred local binding with `: Type`, Solix suppresses redundant local variable type hints and restricts `InlayHintKind::TYPE` annotations strictly to RAII scope-exit markers (` ~RAII`). During `collect_inlay_hints_in_statements`, every `Statement::Block` whose closing offset `block.span.end` falls within `[start_offset, end_offset]` is evaluated by `block_owns_raii_locals`.

If `block_owns_raii_locals` returns `true`, the engine places a ` ~RAII` hint at `block.span.end.saturating_sub(1)` (immediately before the closing `}`) with `padding_left: Some(true)` and tooltip `"Scope exit: destructors invoked for block locals"`. To prevent visual clutter on ordinary control-flow blocks, RAII and type hints are suppressed under all of the following conditions:

- **Missing semantic snapshot:** If `snapshot.last_good_semantic` is `None`, both `~RAII` scope markers and call-site parameter labels are suppressed completely.
- **No class-typed locals in block:** Blocks containing only primitive locals, control-flow statements, or expressions without `Statement::VariableDeclaration` bindings suppress the `~RAII` hint.
- **No explicit destructor:** Even when a block declares a `Type::Class` local variable matching `snapshot.source_id`, `block_owns_raii_locals` verifies that `semantic.symbol_table.symbols` contains a destructor symbol (`candidate.name.starts_with('~')`) whose `parent_symbol` matches `symbol_name` or `fully_qualified_name`. Classes without a `~ClassName()` destructor suppress the `~RAII` hint.
- **Out-of-bounds arity or unresolved callee:** Parameter hints are suppressed for any argument whose index exceeds `parameter_types.len()` or whose callee symbol does not resolve to `Type::FunctionPointer`.

> [!IMPORTANT]
> Suppressing `~RAII` on blocks without explicit `~ClassName()` destructors ensures that the ` ~RAII` marker reliably signals deterministic finalization side effects rather than appearing on every brace pair in a file.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `inlay_hints.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Advertises `inlay_hint_provider` and dispatches `textDocument/inlayHint` requests.
- [Workspace & Manifest Resolution](workspace.md) — Supplies the `AnalysisSnapshot` containing `ast` and `last_good_semantic`.
- [Binder Index](../../../compilation/pipeline/binder/README.md) — Produces `symbol_table` and `resolved_symbols` used for parameter and destructor lookups.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
