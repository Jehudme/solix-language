# Context-Aware Auto-Completion (`completion.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/completion.rs`](../../../../../crates/solix-lsp/src/completion.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The completion engine in `completion.rs` powers `textDocument/completion` and `completionItem/resolve`, enforcing Solix's strict separation between instance member access (`.`) and static/namespace scope resolution (`::`). Using the live `AnalysisSnapshot` returned by `WorkspaceManager::get_live_snapshot`, it inspects the current line prefix at the cursor's byte offset to classify the completion context into import paths, member/scope access, or general identifier and keyword completion.

Because Solix uses `::` for static methods, `const` fields, `enum` variants, and package namespaces while reserving `.` for instance members, the completion engine actively guides developers toward idiomatic syntax. When `.` is typed on a class or type name rather than an instance expression, `handle_dot_completion` still surfaces the type's static members and attaches an `additional_text_edits` `TextEdit` that automatically rewrites the `.` delimiter into `::` upon acceptance.

> [!NOTE]
> `SolixLanguageServer::initialize` registers `[".", ":", "@", "<"]` as completion trigger characters. However, `completions` explicitly suppresses suggestions when the line prefix ends with a single `:` (not `::`), returning an empty `CompletionList` until the user completes the `::` scope operator. See [LSP Server Protocol & Lifecycle](protocol.md) for capability registration details.

## Access Delimiter Parsing & Receiver Type Resolution

`parse_member_access_context(line_prefix)` scans backward from the cursor to extract `(receiver_expr, AccessDelimiter, partial_member_prefix)`. It immediately bails out if the trimmed line begins with `//`, `import `, `extern import `, or `package `. Otherwise, it peels off any trailing alphanumeric/`_` partial member name, checks whether the preceding delimiter is `::` (`AccessDelimiter::DoubleColon`) or a single `.` (`AccessDelimiter::Dot`, rejecting `..` range syntax), and walks backward across balanced `()`, `[]`, and `{}` groups to capture chained receiver expressions such as `items[0].getName()`. Purely numeric receivers (e.g., float literals like `3.`) are rejected.

For `.` completions, `resolve_receiver_type` evaluates chained receiver expressions left-to-right against `last_good_semantic` and `snapshot.ast`. The base identifier is resolved in priority order: `this` (matched to the enclosing `Type::Class` span), local variables and parameters in `symbol_table.local_symbols` whose `scope_span` contains the cursor (with an unscoped local fallback), instance fields of the enclosing class, top-level non-static symbols, and finally variable declarations in `snapshot.ast` via `resolve_type_annotation`. Each subsequent `.segment` unwraps `Type::FunctionPointer` return types for calls (`(...)`) and `Type::Array` element types for indexing (`[...]`), then resolves non-static class fields or methods on `Type::Class`.

## Dot (`.`), Scope (`::`), Import & General Completion Modes

Depending on the parsed line prefix, `completions` dispatches into one of four specialized handlers:

1. **Instance & Postfix Dot Completion (`handle_dot_completion`)**: If `receiver_expr` matches a known `Type::Class` name, static and `const` members (excluding `constructor` and `~` destructors) are emitted with `(Static)` detail, `sort_text` prefix `"0_"`, and an `additional_text_edits` `TextEdit` replacing the `.` character with `::`. Otherwise, `resolve_receiver_type` resolves the receiver's `Type::Class` and emits direct non-static members (`"0_"` sort prefix) followed by inherited superclass members walked via `parent_symbol` (`"1_"` sort prefix, deduplicated by name). Every non-type `.` completion also appends eight `SNIPPET` postfix templates (`POSTFIX_TEMPLATES`: `.var`, `.null`, `.nn`, `.notnull`, `.if`, `.return`, `.ret`, `.println`) with `"2_"` sort priority and a `TextEdit` replacing `<receiver_expr>.<partial>` with the expanded snippet.
2. **Scope Resolution Completion (`handle_scope_resolution_completion`)**: Triggered by `::`, this handler checks three cases against `last_good_semantic` and `WorkspaceManager`: (a) `Type::Class` receivers emit static and `const` members (`"0_"` priority); (b) `Type::Enum` receivers emit `ENUM_MEMBER` variants; and (c) package namespace receivers normalize `::` to `.`, query `workspace.resolve_package_index(root_package)`, and emit immediate child `MODULE` sub-namespaces (`"0_"`), exported namespace symbols (`"1_"`), and matching `fully_qualified_name` symbols from `symbol_table.symbols`.
3. **Import Path Completion (`handle_import_completion`)**: Triggered after `import ` or `extern import `, root segments suggest packages from `ModuleSolver::list_packages()`, active workspace AST `package` declarations, and `manifest.yaml` dependencies/project name. After a `.`, `resolve_package_index` suggests immediate child namespaces, public symbols in `parent_namespace`, and the `*` wildcard, automatically appending `;` unless `line_suffix` already starts with `;`.
4. **General & Contextual Completion (`handle_general_completion`)**: Inside `package ` declarations, suggests `main;`. Otherwise, it filters `symbol_table.symbols` through `is_symbol_valid_in_bare_completion` (excluding constructors, destructors, `operator` overloads, enum variants, and out-of-scope class members) and appends `DECLARATION_KEYWORDS`, `CONTROL_FLOW_KEYWORDS`, `MODIFIER_KEYWORDS`, and `PRIMITIVE_TYPES`.

All completion items filter case-insensitively against `partial_member_prefix` when non-empty. When a user highlights an item in the editor, `resolve_completion_item` lazily attaches Markdown documentation extracted via `AnalysisSnapshot::extract_doc_comment_for_span` if `item.documentation` is not already populated.

> [!TIP]
> Because `WorkspaceManager::resolve_package_index` caches exported symbols per package keyed by `.slxarc` modification time, `import` and `::` completions work across both `solixlib` standard library packages and external dependencies without re-parsing binary archives on every keystroke.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](workspace.md) — Provides `get_live_snapshot`, `resolve_package_index`, `project_manifest_for_uri`, and `extract_doc_comment_for_span`.
- [Diagnostic Mapping & Doc Anchors](diagnostics.md) — Provides `position_to_byte_offset` for UTF-16 to UTF-8 cursor mapping.
- [Compilation Pipeline](../../../compilation/pipeline/README.md) — Documents the `SymbolTable`, `Type`, and `resolve_type_annotation` structures consumed during completion.

### Used By / Referenced From
- [LSP Index](README.md) — Indexes `completion.md` as the specification for `textDocument/completion` and `completionItem/resolve`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Dispatches `completion` and `completion_resolve` requests and configures trigger characters.
