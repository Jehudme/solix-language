# LSP Code Intelligence (Completion, Hover, Signature Help & Inlay Hints)

| Field | Value |
| :--- | :--- |
| **Tier** | Consolidated Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/completion.rs`](../../../../../crates/solix-lsp/src/completion.rs), [`crates/solix-lsp/src/hover.rs`](../../../../../crates/solix-lsp/src/hover.rs), [`crates/solix-lsp/src/signature_help.rs`](../../../../../crates/solix-lsp/src/signature_help.rs), [`crates/solix-lsp/src/inlay_hints.rs`](../../../../../crates/solix-lsp/src/inlay_hints.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Consolidated behavioral specification covering: completion, hover, signature_help, inlay_hints.

## Context-Aware Auto-Completion (`completion.rs`)

The completion engine in `completion.rs` powers `textDocument/completion` and `completionItem/resolve`, enforcing Solix's strict separation between instance member access (`.`) and static/namespace scope resolution (`::`). Using the live `AnalysisSnapshot` returned by `WorkspaceManager::get_live_snapshot`, it inspects the current line prefix at the cursor's byte offset to classify the completion context into import paths, member/scope access, or general identifier and keyword completion.

Because Solix uses `::` for static methods, `const` fields, `enum` variants, and package namespaces while reserving `.` for instance members, the completion engine actively guides developers toward idiomatic syntax. When `.` is typed on a class or type name rather than an instance expression, `handle_dot_completion` still surfaces the type's static members and attaches an `additional_text_edits` `TextEdit` that automatically rewrites the `.` delimiter into `::` upon acceptance.

> [!NOTE]
> `SolixLanguageServer::initialize` registers `[".", ":", "@", "<"]` as completion trigger characters. However, `completions` explicitly suppresses suggestions when the line prefix ends with a single `:` (not `::`), returning an empty `CompletionList` until the user completes the `::` scope operator. See [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) for capability registration details.

#### Access Delimiter Parsing & Receiver Type Resolution

`parse_member_access_context(line_prefix)` scans backward from the cursor to extract `(receiver_expr, AccessDelimiter, partial_member_prefix)`. It immediately bails out if the trimmed line begins with `//`, `import `, `extern import `, or `package `. Otherwise, it peels off any trailing alphanumeric/`_` partial member name, checks whether the preceding delimiter is `::` (`AccessDelimiter::DoubleColon`) or a single `.` (`AccessDelimiter::Dot`, rejecting `..` range syntax), and walks backward across balanced `()`, `[]`, and `{}` groups to capture chained receiver expressions such as `items[0].getName()`. Purely numeric receivers (e.g., float literals like `3.`) are rejected.

For `.` completions, `resolve_receiver_type` evaluates chained receiver expressions left-to-right against `last_good_semantic` and `snapshot.ast`. The base identifier is resolved in priority order: `this` (matched to the enclosing `Type::Class` span), local variables and parameters in `symbol_table.local_symbols` whose `scope_span` contains the cursor (with an unscoped local fallback), instance fields of the enclosing class, top-level non-static symbols, and finally variable declarations in `snapshot.ast` via `resolve_type_annotation`. Each subsequent `.segment` unwraps `Type::FunctionPointer` return types for calls (`(...)`) and `Type::Array` element types for indexing (`[...]`), then resolves non-static class fields or methods on `Type::Class`.

#### Dot (`.`), Scope (`::`), Import & General Completion Modes

Depending on the parsed line prefix, `completions` dispatches into one of four specialized handlers:

1. **Instance & Postfix Dot Completion (`handle_dot_completion`)**: If `receiver_expr` matches a known `Type::Class` name, static and `const` members (excluding `constructor` and `~` destructors) are emitted with `(Static)` detail, `sort_text` prefix `"0_"`, and an `additional_text_edits` `TextEdit` replacing the `.` character with `::`. Otherwise, `resolve_receiver_type` resolves the receiver's `Type::Class` and emits direct non-static members (`"0_"` sort prefix) followed by inherited superclass members walked via `parent_symbol` (`"1_"` sort prefix, deduplicated by name). Every non-type `.` completion also appends eight `SNIPPET` postfix templates (`POSTFIX_TEMPLATES`: `.var`, `.null`, `.nn`, `.notnull`, `.if`, `.return`, `.ret`, `.println`) with `"2_"` sort priority and a `TextEdit` replacing `<receiver_expr>.<partial>` with the expanded snippet.
2. **Scope Resolution Completion (`handle_scope_resolution_completion`)**: Triggered by `::`, this handler checks three cases against `last_good_semantic` and `WorkspaceManager`: (a) `Type::Class` receivers emit static and `const` members (`"0_"` priority); (b) `Type::Enum` receivers emit `ENUM_MEMBER` variants; and (c) package namespace receivers normalize `::` to `.`, query `workspace.resolve_package_index(root_package)`, and emit immediate child `MODULE` sub-namespaces (`"0_"`), exported namespace symbols (`"1_"`), and matching `fully_qualified_name` symbols from `symbol_table.symbols`.
3. **Import Path Completion (`handle_import_completion`)**: Triggered after `import ` or `extern import `, root segments suggest packages from `ModuleSolver::list_packages()`, active workspace AST `package` declarations, and `manifest.yaml` dependencies/project name. After a `.`, `resolve_package_index` suggests immediate child namespaces, public symbols in `parent_namespace`, and the `*` wildcard, automatically appending `;` unless `line_suffix` already starts with `;`.
4. **General & Contextual Completion (`handle_general_completion`)**: Inside `package ` declarations, suggests `main;`. Otherwise, it filters `symbol_table.symbols` through `is_symbol_valid_in_bare_completion` (excluding constructors, destructors, `operator` overloads, enum variants, and out-of-scope class members) and appends `DECLARATION_KEYWORDS`, `CONTROL_FLOW_KEYWORDS`, `MODIFIER_KEYWORDS`, and `PRIMITIVE_TYPES`.

All completion items filter case-insensitively against `partial_member_prefix` when non-empty. When a user highlights an item in the editor, `resolve_completion_item` lazily attaches Markdown documentation extracted via `AnalysisSnapshot::extract_doc_comment_for_span` if `item.documentation` is not already populated.

> [!TIP]
> Because `WorkspaceManager::resolve_package_index` caches exported symbols per package keyed by `.slxarc` modification time, `import` and `::` completions work across both `solixlib` standard library packages and external dependencies without re-parsing binary archives on every keystroke.

---

---

## Type & Documentation Hover (`hover.rs`)

The hover provider in `hover.rs` implements `textDocument/hover`, surfacing symbol signatures, memory layout diagnostics, Automatic Reference Counting (ARC) representation status, and attached doc comments in a structured Markdown tooltip. When an editor requests hover information at a cursor `Position`, the handler converts the UTF-16 coordinate to a UTF-8 byte offset via `position_to_byte_offset` and queries the live `AnalysisSnapshot`'s `last_good_semantic` bindings.

If a declared or referenced symbol spans the cursor offset (`snapshot.symbol_at_offset`), `hover` builds a multi-section Markdown card separated by horizontal rules (`---`) and highlights the symbol's `Range` in the editor. If no symbol entry is directly under the cursor—such as on a literal or compound sub-expression—it falls back to `snapshot.type_at_offset` to display the inferred `Type` from `BoundSemanticSnapshot::node_types`.

> [!NOTE]
> Because `SolixLanguageServer::hover` requests `workspace.get_live_snapshot(uri)`, hover tooltips remain available using the last-known-good `BoundSemanticSnapshot` even while the user is typing unclosed expressions before a clean re-bind succeeds. See [Workspace & Manifest Resolution](protocol_and_workspace.md) for details on semantic snapshot retention.

#### Symbol Tooltip Formatting & ARC Layout Metadata

When `snapshot.symbol_at_offset(offset)` returns a `SymbolEntry`, `hover` assembles up to three Markdown sections joined by `"\n\n---\n\n"`:

1. **Solix Signature Block**: Formatted as a fenced `solix` code block. `Type::Class` symbols render as `class <symbol_name>`; `Type::FunctionPointer` symbols render `symbol.to_signature_string()` prefixed with `static ` when `symbol.is_static` is true; all other symbols (fields, locals, parameters, constants) render `[const |static ]<symbol_type> <name>`.
2. **Memory Layout & ARC Representation**: Using `BoundSemanticSnapshot::layouts` (populated by the binder's layout pass), `hover` enriches class and field tooltips with runtime memory details:
   - For `Type::Class` symbols with a matching `ClassLayout`, it displays **`sizeof`**: `` `<instance_size_bytes>B` `` and the **ARC Status**. Classes with zero `reference_field_offsets` are labeled `` `ObjectPod` (Value/Pod payload, zero ref-fields) ``, while classes containing managed references display `` `Object` (<N> ref-fields, <M> weak) ``.
   - For member fields with a `parent_symbol` whose `ClassLayout::field_offsets` contains `symbol.name`, it displays **Field Offset**: `` `+<byte_offset>B` ``.
3. **Attached Doc Comments**: Calls `snapshot.extract_doc_comment_for_span(symbol.span)` to append any immediately preceding `///` or `/** ... */` documentation block.

Finally, `hover` computes `range: Some(span_to_range(&snapshot.source_text, symbol.span))` and returns `MarkupContent { kind: MarkupKind::Markdown, value }`.

#### Expression Type Fallback

When the cursor rests on an anonymous expression (for example, a binary arithmetic expression, array literal, or chained call result) that does not map to a single `SymbolEntry`, `hover` invokes `snapshot.type_at_offset(offset)`. This helper searches `BoundSemanticSnapshot::node_types` for the smallest-length `Span` enclosing `offset`. When found, `hover` returns a concise `solix` fenced code block containing the evaluated `Type` with `range: None`; otherwise, it returns `None`.

> [!TIP]
> The `ObjectPod` vs `Object` distinction shown in class hover cards reflects the VM's cycle-collector and heap-header optimization: classes without reference fields avoid cycle-collector tracking overhead at runtime. See [Memory & ARC](../../../runtime/memory/README.md) for the underlying object layout contract.

---

---

## Call Parameter Signature Help (`signature_help.rs`)

The signature help provider in `signature_help.rs` implements `textDocument/signatureHelp`, displaying overload-aware parameter signatures, return types, active parameter highlighting, and `@param` documentation as the developer types inside a function, method, or constructor argument list. `SolixLanguageServer::initialize` registers `(`, `,`, and `<` as trigger characters so editors request updated parameter hints immediately upon opening a call or advancing past a comma.

To remain responsive while arguments are still incomplete or syntactically invalid, `signature_help` combines AST traversal with a resilient lexical fallback. It first searches `snapshot.ast` for the innermost `Expression::MethodCall` enclosing the cursor; if the parser could not form a call node (or if the AST node lacks a qualifier), `find_enclosing_call_lexical` scans backward through `source_text` tracking balanced parentheses and top-level commas to recover the callee name, optional `.` or `::` qualifier, and zero-based active parameter index.

> [!NOTE]
> `SolixLanguageServer::signature_help` reads from `workspace.get_live_snapshot(uri)` so newly typed commas and unclosed parentheses are visible immediately during the `250ms` diagnostic debounce window. See [Workspace & Manifest Resolution](protocol_and_workspace.md) for live snapshot mechanics.

#### Enclosing Call Detection & Active Parameter Tracking

When `signature_help(snapshot, position)` runs, it converts `position` to a byte offset via `position_to_byte_offset` and requires `snapshot.last_good_semantic` to be present. Call detection proceeds in two stages:

1. **AST Search (`find_enclosing_call_in_ast`)**: Walks top-level `Declaration::Method` and `Declaration::Class` member bodies recursively across expression statements and nested blocks, looking for `Expression::MethodCall { span, callee, arguments, .. }` where `span.start <= target_offset <= span.end`. It selects the smallest enclosing call span so nested calls (such as `outer(inner(x))`) resolve to the innermost active call. The `active_parameter` index is computed by counting how many parsed arguments end strictly before `target_offset` (`target_offset > arg.span().end`).
2. **Lexical Fallback (`find_enclosing_call_lexical`)**: When `snapshot.ast` has no enclosing `MethodCall` (common while typing an unclosed `foo(arg1, `), or when the AST node has no qualifier, the lexical scanner clamps `target_offset` to a UTF-8 char boundary and scans backward. It tracks `paren_depth` for nested `)`/`(` pairs, counts `,` characters at `paren_depth == 0` to determine `comma_count`, and stops if it hits `;`, `{`, or `}` at `paren_depth == 0`. Once it locates the unmatched `(`, it extracts the preceding identifier as `callee_name` and checks for a trailing `::` or `.` to extract an optional `qualifier_name`.

#### Overload Resolution & `@param` Documentation

Once `(callee_name, qualifier_name, active_parameter_index)` is determined, `signature_help` collects all matching `SignatureInformation` entries from `semantic.symbol_table`:

- **Qualified Lookup**: If `qualifier_name` is `Some(qualifier)`, it first searches `symbol_table.symbols` for a `Type::Class` whose `name == qualifier` and inspects its `members` for `Type::FunctionPointer` entries matching `callee_name`.
- **Unqualified & Constructor Fallback**: If qualified lookup yields no signatures, it scans `symbol_table.symbols` (filtering out non-public symbols from other `source_id` files) for either `Type::FunctionPointer` symbols with `symbol.name == callee_name` or `symbol.name == "constructor"` whose `parent_symbol` class has `parent_class.name == callee_name`.

For each matching symbol, `build_signature_info` extracts doc comments via `snapshot.extract_doc_comment_for_span(symbol.span)` and parses `@param <name> <description>` lines into per-parameter documentation. Each parameter in `parameter_types` is formatted as `<parameter_type> <parameter_name>` (defaulting to `"arg"` if unnamed) and wrapped in `ParameterInformation` with `ParameterLabel::Simple`. Constructors format as `<display_name>(<params>)`, while functions and methods format as `<return_type> <display_name>(<params>)`. The returned `SignatureHelp` sets `active_signature: Some(0)` and `active_parameter: Some(active_parameter_index as u32)`.

---

---

## Inline Type & Parameter Inlay Hints (`inlay_hints.rs`)

The `inlay_hints` module implements the LSP `textDocument/inlayHint` capability for `solix-lsp`, rendering non-intrusive inline annotations inside the editor's visible viewport without mutating source text. Specifically, the engine emits two categories of virtual hints: call-site parameter name labels (`param_name: `) before arguments in method and constructor calls, and RAII scope-exit markers (` ~RAII`) at the closing brace of lexical blocks that own local instances with destructors.

Because Solix uses deterministic Automatic Reference Counting (ARC) with lexical `~ClassName()` finalization, understanding when a block triggers deterministic cleanup and which parameter receives each positional argument can be non-obvious in dense call chains. By combining parsed AST spans from `AnalysisSnapshot` with resolved type and symbol metadata from the [Binder](../../../compilation/pipeline/binder/README.md), `inlay_hints` computes viewport-filtered annotations on demand while suppressing noisy or redundant hints whenever semantic data is unavailable or a block owns no RAII-managed locals.

> [!NOTE]
> The server advertises `inlay_hint_provider: Some(OneOf::Left(true))` during capability negotiation in [LSP Protocol & Lifecycle](protocol_and_workspace.md) and dispatches viewport requests to `inlay_hints(&snapshot, range)`.

#### Viewport Filtering & AST Traversal

When an editor requests `textDocument/inlayHint`, `inlay_hints` converts the requested LSP `Range` into byte offsets (`start_offset` and `end_offset`) using `position_to_byte_offset`. If `snapshot.ast` is `None` because the current buffer failed to parse into a recoverable `ProgramAst`, the handler returns an empty vector immediately rather than guessing from raw tokens.

For a valid AST, `collect_inlay_hints_in_ast` iterates over top-level `Declaration::Method` bodies and every `Declaration::Class` member body (`Method`, `Constructor`, `Destructor`, and `Operator`). Statement traversal recursively descends through nested `Block`, `Expression`, `VariableDeclaration`, `If`, `While`, `DoWhile`, `For`, and `Return` nodes, while expression traversal descends through nested `MethodCall`, `NewInstance`, `Assignment`, `Binary`, `Unary`, `MemberAccess`, `ArrayAccess`, and `ArrayLiteral` nodes. Every candidate hint is checked against `[start_offset, end_offset]` so only hints overlapping the requested viewport range are emitted.

#### Call-Site Parameter Labels

For `Expression::MethodCall` and `Expression::NewInstance` expressions whose spans overlap `[start_offset, end_offset]`, `collect_inlay_hints_in_expression` queries `snapshot.last_good_semantic` to resolve the target signature. For method calls, it first checks `semantic.resolved_symbols` at the `MemberAccess::member_span` or `Identifier::span`, preferring a `Type::FunctionPointer` symbol whose `parameter_types.len()` matches `arguments.len()`. If direct span resolution does not yield an exact arity match, it falls back to scanning `semantic.symbol_table.symbols` by `callee_name`, again prioritizing arity matches before falling back to the first matching symbol name.

For `NewInstance` expressions, the engine extracts the base type name from `TypeAnnotation::Named` or `TypeAnnotation::Generic`, resolves the class symbol via `resolved_symbols` or `symbol_table.symbols`, and locates the child symbol where `parent_symbol == Some(class_sym.id)` and `name == "constructor"` (preferring exact argument count). For each argument at `index < parameter_types.len()`, an `InlayHint` with `InlayHintKind::PARAMETER` is placed at `argument.span().start` with label `"{param_name}: "` (defaulting to `"arg"` if the parameter name is missing or empty) and a tooltip showing `"{param_type} {param_name}"`.

#### RAII & Type Inlay Suppression Rules

Unlike languages that annotate every inferred local binding with `: Type`, Solix suppresses redundant local variable type hints and restricts `InlayHintKind::TYPE` annotations strictly to RAII scope-exit markers (` ~RAII`). During `collect_inlay_hints_in_statements`, every `Statement::Block` whose closing offset `block.span.end` falls within `[start_offset, end_offset]` is evaluated by `block_owns_raii_locals`.

If `block_owns_raii_locals` returns `true`, the engine places a ` ~RAII` hint at `block.span.end.saturating_sub(1)` (immediately before the closing `}`) with `padding_left: Some(true)` and tooltip `"Scope exit: destructors invoked for block locals"`. To prevent visual clutter on ordinary control-flow blocks, RAII and type hints are suppressed under all of the following conditions:

- **Missing semantic snapshot:** If `snapshot.last_good_semantic` is `None`, both `~RAII` scope markers and call-site parameter labels are suppressed completely.
- **No class-typed locals in block:** Blocks containing only primitive locals, control-flow statements, or expressions without `Statement::VariableDeclaration` bindings suppress the `~RAII` hint.
- **No explicit destructor:** Even when a block declares a `Type::Class` local variable matching `snapshot.source_id`, `block_owns_raii_locals` verifies that `semantic.symbol_table.symbols` contains a destructor symbol (`candidate.name.starts_with('~')`) whose `parent_symbol` matches `symbol_name` or `fully_qualified_name`. Classes without a `~ClassName()` destructor suppress the `~RAII` hint.
- **Out-of-bounds arity or unresolved callee:** Parameter hints are suppressed for any argument whose index exceeds `parameter_types.len()` or whose callee symbol does not resolve to `Type::FunctionPointer`.

> [!IMPORTANT]
> Suppressing `~RAII` on blocks without explicit `~ClassName()` destructors ensures that the ` ~RAII` marker reliably signals deterministic finalization side effects rather than appearing on every brace pair in a file.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides `get_live_snapshot`, `resolve_package_index`, `project_manifest_for_uri`, and `extract_doc_comment_for_span`.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Provides `position_to_byte_offset` for UTF-16 to UTF-8 cursor mapping.
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Documents the `SymbolTable`, `Type`, and `resolve_type_annotation` structures consumed during completion.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides `AnalysisSnapshot`, `BoundSemanticSnapshot::layouts`, `symbol_at_offset`, `type_at_offset`, and `extract_doc_comment_for_span`.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Provides `position_to_byte_offset` and `span_to_range` for coordinate conversion.
- [Memory & ARC](../../../runtime/memory/README.md) — Specifies the `Object` and `ObjectPod` runtime representations surfaced in hover layout metadata.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides `AnalysisSnapshot`, `BoundSemanticSnapshot::symbol_table`, and `extract_doc_comment_for_span`.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Provides `position_to_byte_offset` for UTF-16 cursor translation.
- [LSP Index](README.md) — Lists `inlay_hints.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Advertises `inlay_hint_provider` and dispatches `textDocument/inlayHint` requests.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Supplies the `AnalysisSnapshot` containing `ast` and `last_good_semantic`.
- [Binder Index](../../../compilation/pipeline/binder/README.md) — Produces `symbol_table` and `resolved_symbols` used for parameter and destructor lookups.

### Used By / Referenced From
- [Toolchain Services Index](../README.md) — Navigates consolidated LSP and DAP specifications.
