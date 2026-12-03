# Quick-Fix Code Actions (`code_actions.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/code_actions.rs`](../../../../../crates/solix-lsp/src/code_actions.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `code_actions` module powers `textDocument/codeAction` in `solix-lsp`, translating active compiler diagnostics and cursor context into single-click `WorkspaceEdit` quick fixes (`CodeActionKind::QUICKFIX`) and source-level refactorings (`CodeActionKind::SOURCE_ORGANIZE_IMPORTS`). Rather than requiring developers to manually look up import paths, repair delimiter mistakes, or hand-write boilerplate `return` and `default` clauses, the server inspects the diagnostic codes and message payloads attached to `CodeActionParams::context` and synthesizes targeted text edits.

All diagnostics-driven quick fixes operate against the current `AnalysisSnapshot` and, for cross-module imports, the [Workspace & Manifest Resolution](workspace.md) cache. When the client specifies `params.context.only`, the handler filters the returned list so only actions whose `kind` prefix matches a requested `CodeActionKind` are returned.

> [!NOTE]
> Diagnostic codes referenced by quick-fix triggers correspond directly to the compiler's [Binder Errors](../../../compilation/diagnostics/binder_errors.md) and [Parser Errors](../../../compilation/diagnostics/parser_errors.md) catalogs.

## Access Delimiter & Syntax Quick Fixes

Solix enforces a strict syntactic distinction between `::` for static/enum scope resolution and `.` for instance member access. When `add_access_delimiter_actions` inspects a diagnostic, it matches both exact error codes and fallback message patterns so quick fixes remain available even when a diagnostic is surfaced from a partial parse:

- **`.` -> `::` (`E0226`):** Triggered when `code_str == "E0226"` or when the diagnostic message contains both `"static"` and `"via '.'"`. Emits a preferred quick fix titled `"Replace '.' with '::'"` that replaces `diagnostic.range` with `"::"`.
- **`::` -> `.` (`E0227`):** Triggered when `code_str == "E0227"` or when the diagnostic message contains both `"instance"` and `"via '::'"`. Emits a preferred quick fix titled `"Replace '::' with '.'"` that replaces `diagnostic.range` with `"."`.

In addition to delimiter swaps, `add_syntax_and_cleanup_actions` handles five single-edit structural and lexical repairs. On `E0101`, it inserts `";"` at `diagnostic.range.end` (`"Insert missing ';'"`). On `E0192`, it deletes `diagnostic.range` (`"Remove unexpected ';'"`). On `E0271` or `W0001`, it deletes unreachable statements (`"Remove unreachable code"`). On `E0112`, it deletes a duplicate `package` declaration (`"Remove duplicate 'package' statement"`). Finally, on `E0153`, if the diagnostic span begins and ends with `'`, it emits `"Convert to string literal"` by rewriting the outer single quotes to double quotes.

## Undefined Symbol Auto-Imports & Typo Suggestions

When `add_undefined_symbol_actions` encounters `E0201` (or a message containing `"Undefined symbol"` or `"Unresolved symbol"`), it extracts the single-quoted identifier from `diagnostic.message` and searches two sources via `collect_import_candidates`. First, it scans all other `AnalysisSnapshot` ASTs in `workspace.all_snapshots()` for `Public` classes, interfaces, enums, methods, and `Public` or `Const` fields matching the unresolved name. Second, it queries package indices for `solix`, `std`, `workspace.cached_dependency_package_names()`, and every resolved dependency in `manifest.resolved_dependencies()`.

For each candidate `(namespace_path, symbol_name)`, the engine skips any `import` statement already present in the file and computes the insertion point via `compute_import_insert_position`—placing the new `import` immediately after the last existing `import`, after the `package` statement, or at line `0`, column `0`. Each namespace emits an exact `"Import '<namespace>.<symbol>'"` action (marked `is_preferred: true` when only one candidate exists) plus a `"Import all from '<namespace>.*'"` wildcard action (`is_preferred: false`). If `snapshot.last_good_semantic` is available, the handler also computes Levenshtein edit distance (`<= 2`) against visible symbols (`source_id == snapshot.source_id || symbol.is_public()`) and emits up to three `"Replace with '<candidate>'"` fixes, marking them preferred when no import candidates were found.

## Control-Flow, Override, and Class Stub Quick Fixes

Four specialized handlers repair semantic contract violations inside classes, methods, and `switch` statements:

- **Missing Return (`E0212`):** `add_missing_return_action` triggers on `E0212` (or `"does not return a value"`). Using `find_enclosing_method_return_info`, it locates the enclosing top-level or class method containing the diagnostic offset, inspects `method_decl.return_type`, and maps it to a canonical zero/default literal (`false` for `bool`, `0.0` for `float32`/`float64`, `""` for `string`, `'\0'` for `char`, `0` for `int8`–`int64` and `uint8`–`uint64`, and `null` for all other types). It inserts `"return <literal>;"` immediately before the closing brace (`body.span.end.saturating_sub(1)`).
- **Inexhaustive Switch (`E0306`):** `add_switch_exhaustiveness_action` triggers strictly on `E0306`. Starting from the diagnostic byte offset, `find_matching_block_end` tracks brace nesting depth to locate the closing `}` of the `switch` block and inserts `"    default: {\n        break;\n    }\n"` immediately before that closing brace.
- **Override & Visibility (`E0207`, `E0282`, `E0283`, `E0268`):** `add_override_and_visibility_actions` inserts `"override "` at `diagnostic.range.start` on `E0207` (or `"override"` + `"missing"`), removes `"override "` on the diagnostic line for `E0282`/`E0283`, and replaces `"private"`, `"protected"`, or `"internal"` with `"public"` on `E0268`.
- **Missing Method Stub (`E0265`, `E0206`):** `add_missing_method_stub_action` extracts the missing method name from `diagnostic.message`, locates the enclosing `Declaration::Class`, and inserts a `public override void <method_name>() { // TODO: implement }` stub before `class_decl.span.end.saturating_sub(1)`.

> [!TIP]
> When multiple `import` declarations exist (`ast.imports.len() > 1`), `add_organize_imports_action` always offers a `"Organize Imports"` action (`CodeActionKind::SOURCE_ORGANIZE_IMPORTS`) that lexicographically sorts and deduplicates all import lines in place.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `code_actions.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Advertises `code_action_provider` and dispatches `textDocument/codeAction` requests.
- [Workspace & Manifest Resolution](workspace.md) — Provides workspace snapshots, cached dependency packages, and resolved manifest dependencies for auto-imports.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Defines `E0201`, `E0206`, `E0207`, `E0212`, `E0226`, `E0227`, `E0265`, `E0268`, `E0271`, `E0282`, `E0283`, and `E0306` diagnostics.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Defines `E0101`, `E0112`, `E0153`, and `E0192` diagnostics.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
