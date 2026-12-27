# LSP Diagnostics & Code Actions

| Field | Value |
| :--- | :--- |
| **Tier** | Consolidated Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/diagnostics.rs`](../../../../../crates/solix-lsp/src/diagnostics.rs), [`crates/solix-lsp/src/code_actions.rs`](../../../../../crates/solix-lsp/src/code_actions.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Consolidated behavioral specification covering: diagnostics, code_actions.

## Diagnostic Mapping & Doc Anchors (`diagnostics.rs`)

The diagnostics module bridges Solix's byte-indexed compiler error types and the Language Server Protocol's UTF-16 `Diagnostic` model. Every compiler error produced during lexing, resilient parsing, dependency resolution, and semantic binding is translated into an LSP `Diagnostic` carrying an accurate `Range`, `DiagnosticSeverity`, string error code, `"solix"` source tag, and a clickable `CodeDescription` hyperlink pointing directly to the matching specification anchor under `docs/spec/`.

In addition to translating hard compiler errors, `diagnostics.rs` performs two lightweight static-analysis passes over each compiled `AnalysisSnapshot`: `collect_dead_code_diagnostics` emits `W0001` warnings for unreachable statements following terminal control flow, and `collect_unused_symbols_diagnostics` emits `W0002` hints for unreferenced `private` declarations. Both passes attach `DiagnosticTag::UNNECESSARY` so editors visually fade dead or unused code.

> [!IMPORTANT]
> Because Solix compiler `Span` offsets measure UTF-8 byte indices while LSP `Position` coordinates measure 0-based lines and UTF-16 code units, every LSP capability module—including completion, hover, navigation, and semantic tokens—imports `byte_offset_to_position`, `position_to_byte_offset`, and `span_to_range` from `diagnostics.rs` to guarantee coordinate consistency across multi-byte Unicode files and CRLF line endings.

#### UTF-8 Byte Offset to UTF-16 Position Mapping

`byte_offset_to_position(source_text, byte_offset)` converts a 0-based UTF-8 byte offset into an LSP `Position { line, character }`. It clamps `byte_offset` to `source_text.len()` and scans `source_text.char_indices()` up to the clamped offset. Each `'\n'` increments `line_number` and resets `character_offset` to `0`, carriage returns (`'\r'`) are skipped without advancing `character_offset` so CRLF files never shift column counts, and every other Unicode scalar advances `character_offset` by `character.len_utf16() as u32` (1 for BMP characters, 2 for astral-plane characters such as emoji).

Conversely, `position_to_byte_offset(source_text, position)` translates an incoming LSP `Position` back into a 0-based UTF-8 byte offset. Scanning `char_indices()`, it counts `'\n'` characters until `current_line == position.line`—returning `byte_index + 1` immediately when `position.character == 0` on the target line—and then accumulates `character.len_utf16() as u32` until `current_character_utf16 >= position.character` or a newline is reached. If the requested position lies beyond the end of the buffer, it returns `source_text.len()`. `span_to_range(source_text, span)` composes `byte_offset_to_position` over `span.start` and `span.end` to build an LSP `Range`.

#### Compiler Diagnostic Translation & URL Routing

Compiler errors from `solix-compilation` are converted through dedicated translators—`lexing_error_to_diagnostic`, `parsing_error_to_diagnostic`, `binding_error_to_diagnostic`, and `compilation_diagnostic_to_lsp`. Each sets `severity: Some(DiagnosticSeverity::ERROR)`, `source: Some("solix".to_string())`, `code: Some(NumberOrString::String(error_code.to_string()))`, and `message: error.to_string()`. `compilation_diagnostic_to_lsp` dispatches `Lex`, `Parse`, and `Bind` variants to their specialized translators, unwraps `CompilationDiagnostic::Located` recursively, and handles any remaining variants (such as dependency or manifest errors) using `diagnostic.source_span()` (defaulting to `(0, 0)..(0, 0)` when spanless) and `make_code_description(error_code)`.

Every translated diagnostic receives a `CodeDescription { href }` built against `ERROR_WIKI_BASE_URL` (`https://github.com/Jehudme/solix-language/blob/master/docs/spec/`) with the lowercase error code as the fragment (`#<error_code>`). `make_code_description` routes error codes to their authoritative specification pages as follows:

| Error Code Pattern | Target Specification Page | Domain |
| :--- | :--- | :--- |
| `E00xx` | [`compilation/diagnostics/lexer_errors.md`](../../../compilation/diagnostics/lexer_errors.md) | Lexical analysis errors |
| `E01xx` | [`compilation/diagnostics/parser_errors.md`](../../../compilation/diagnostics/parser_errors.md) | Syntax and parser errors |
| `E02xx`, `E0315`–`E0328` | [`compilation/diagnostics/binder_errors.md`](../../../compilation/diagnostics/binder_errors.md) | Semantic binding, type, and import errors |
| `E0301`–`E0314`, `E9001` | [`compilation/diagnostics/emission_errors.md`](../../../compilation/diagnostics/emission_errors.md) | Bytecode emission and linking errors |
| `E0341` | [`runtime/errors/cycle_config.md`](../../../runtime/errors/cycle_config.md) | Cycle collector configuration errors |
| `E04xx` | [`compilation/project_config/manifest_errors.md`](../../../compilation/project_config/manifest_errors.md) | `manifest.yaml` schema and dependency errors |
| `R00xx` | [`runtime/errors/runtime_traps.md`](../../../runtime/errors/runtime_traps.md) | VM runtime trap specifications |
| Any other code | [`compilation/diagnostics/README.md`](../../../compilation/diagnostics/README.md) | General diagnostics index fallback |

> [!NOTE]
> The specialized `lexing_error_to_diagnostic`, `parsing_error_to_diagnostic`, and `binding_error_to_diagnostic` helpers call `make_code_description_for_page` directly with their respective `lexer_errors.md`, `parser_errors.md`, and `binder_errors.md` pages, while `make_code_description` handles generic `CompilationDiagnostic` variants and LSP-generated warnings (`W0001`, `W0002`).

#### Dead Code & Unused Symbol Diagnostics

After parsing and binding complete in `WorkspaceManager::analyze_document`, two static inspection passes enrich the published diagnostic list:

- **Unreachable Code (`W0001`)**: `collect_dead_code_diagnostics(source_text, ast)` walks top-level and class-member methods, constructors, destructors, and operators, recursing into nested `Block`, `If`, `While`, `DoWhile`, `For`, `Try` (`try`/`catch`/`finally`), and `Switch` (`case`/`default`) statement lists. Whenever `statement_always_terminates` returns `true`—which holds for `return`, `break`, `continue`, `throw`, `exit`, any `Block` containing a terminating statement, or an `If` statement whose `then_branch` and `else_branch` both terminate—all subsequent statements in that block are flagged with `DiagnosticSeverity::WARNING`, code `"W0001"`, and `DiagnosticTag::UNNECESSARY`.
- **Unused Private Symbols (`W0002`)**: `collect_unused_symbols_diagnostics(source_text, source_id, symbol_table, resolved_symbols)` collects the set of all `SymbolId` values referenced in `resolved_symbols`. It then inspects every `SymbolEntry` belonging to `source_id` where `is_private()` is true and `symbol_entry.name != "main"`. Any unreferenced private symbol receives `DiagnosticSeverity::HINT`, code `"W0002"`, and `DiagnosticTag::UNNECESSARY`.

---

---

## Quick-Fix Code Actions (`code_actions.rs`)

The `code_actions` module powers `textDocument/codeAction` in `solix-lsp`, translating active compiler diagnostics and cursor context into single-click `WorkspaceEdit` quick fixes (`CodeActionKind::QUICKFIX`) and source-level refactorings (`CodeActionKind::SOURCE_ORGANIZE_IMPORTS`). Rather than requiring developers to manually look up import paths, repair delimiter mistakes, or hand-write boilerplate `return` and `default` clauses, the server inspects the diagnostic codes and message payloads attached to `CodeActionParams::context` and synthesizes targeted text edits.

All diagnostics-driven quick fixes operate against the current `AnalysisSnapshot` and, for cross-module imports, the [Workspace & Manifest Resolution](protocol_and_workspace.md) cache. When the client specifies `params.context.only`, the handler filters the returned list so only actions whose `kind` prefix matches a requested `CodeActionKind` are returned.

> [!NOTE]
> Diagnostic codes referenced by quick-fix triggers correspond directly to the compiler's [Binder Errors](../../../compilation/diagnostics/binder_errors.md) and [Parser Errors](../../../compilation/diagnostics/parser_errors.md) catalogs.

#### Access Delimiter & Syntax Quick Fixes

Solix enforces a strict syntactic distinction between `::` for static/enum scope resolution and `.` for instance member access. When `add_access_delimiter_actions` inspects a diagnostic, it matches both exact error codes and fallback message patterns so quick fixes remain available even when a diagnostic is surfaced from a partial parse:

- **`.` -> `::` (`E0226`):** Triggered when `code_str == "E0226"` or when the diagnostic message contains both `"static"` and `"via '.'"`. Emits a preferred quick fix titled `"Replace '.' with '::'"` that replaces `diagnostic.range` with `"::"`.
- **`::` -> `.` (`E0227`):** Triggered when `code_str == "E0227"` or when the diagnostic message contains both `"instance"` and `"via '::'"`. Emits a preferred quick fix titled `"Replace '::' with '.'"` that replaces `diagnostic.range` with `"."`.

In addition to delimiter swaps, `add_syntax_and_cleanup_actions` handles five single-edit structural and lexical repairs. On `E0101`, it inserts `";"` at `diagnostic.range.end` (`"Insert missing ';'"`). On `E0192`, it deletes `diagnostic.range` (`"Remove unexpected ';'"`). On `E0271` or `W0001`, it deletes unreachable statements (`"Remove unreachable code"`). On `E0112`, it deletes a duplicate `package` declaration (`"Remove duplicate 'package' statement"`). Finally, on `E0153`, if the diagnostic span begins and ends with `'`, it emits `"Convert to string literal"` by rewriting the outer single quotes to double quotes.

#### Undefined Symbol Auto-Imports & Typo Suggestions

When `add_undefined_symbol_actions` encounters `E0201` (or a message containing `"Undefined symbol"` or `"Unresolved symbol"`), it extracts the single-quoted identifier from `diagnostic.message` and searches two sources via `collect_import_candidates`. First, it scans all other `AnalysisSnapshot` ASTs in `workspace.all_snapshots()` for `Public` classes, interfaces, enums, methods, and `Public` or `Const` fields matching the unresolved name. Second, it queries package indices for `solix`, `std`, `workspace.cached_dependency_package_names()`, and every resolved dependency in `manifest.resolved_dependencies()`.

For each candidate `(namespace_path, symbol_name)`, the engine skips any `import` statement already present in the file and computes the insertion point via `compute_import_insert_position`—placing the new `import` immediately after the last existing `import`, after the `package` statement, or at line `0`, column `0`. Each namespace emits an exact `"Import '<namespace>.<symbol>'"` action (marked `is_preferred: true` when only one candidate exists) plus a `"Import all from '<namespace>.*'"` wildcard action (`is_preferred: false`). If `snapshot.last_good_semantic` is available, the handler also computes Levenshtein edit distance (`<= 2`) against visible symbols (`source_id == snapshot.source_id || symbol.is_public()`) and emits up to three `"Replace with '<candidate>'"` fixes, marking them preferred when no import candidates were found.

#### Control-Flow, Override, and Class Stub Quick Fixes

Four specialized handlers repair semantic contract violations inside classes, methods, and `switch` statements:

- **Missing Return (`E0212`):** `add_missing_return_action` triggers on `E0212` (or `"does not return a value"`). Using `find_enclosing_method_return_info`, it locates the enclosing top-level or class method containing the diagnostic offset, inspects `method_decl.return_type`, and maps it to a canonical zero/default literal (`false` for `bool`, `0.0` for `float32`/`float64`, `""` for `string`, `'\0'` for `char`, `0` for `int8`–`int64` and `uint8`–`uint64`, and `null` for all other types). It inserts `"return <literal>;"` immediately before the closing brace (`body.span.end.saturating_sub(1)`).
- **Inexhaustive Switch (`E0306`):** `add_switch_exhaustiveness_action` triggers strictly on `E0306`. Starting from the diagnostic byte offset, `find_matching_block_end` tracks brace nesting depth to locate the closing `}` of the `switch` block and inserts `"    default: {\n        break;\n    }\n"` immediately before that closing brace.
- **Override & Visibility (`E0207`, `E0282`, `E0283`, `E0268`):** `add_override_and_visibility_actions` inserts `"override "` at `diagnostic.range.start` on `E0207` (or `"override"` + `"missing"`), removes `"override "` on the diagnostic line for `E0282`/`E0283`, and replaces `"private"`, `"protected"`, or `"internal"` with `"public"` on `E0268`.
- **Missing Method Stub (`E0265`, `E0206`):** `add_missing_method_stub_action` extracts the missing method name from `diagnostic.message`, locates the enclosing `Declaration::Class`, and inserts a `public override void <method_name>() { // TODO: implement }` stub before `class_decl.span.end.saturating_sub(1)`.

> [!TIP]
> When multiple `import` declarations exist (`ast.imports.len() > 1`), `add_organize_imports_action` always offers a `"Organize Imports"` action (`CodeActionKind::SOURCE_ORGANIZE_IMPORTS`) that lexicographically sorts and deduplicates all import lines in place.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Diagnostics Index](../../../compilation/diagnostics/README.md) — Root compilation diagnostics specification referenced as the default anchor fallback.
- [Lexer Errors](../../../compilation/diagnostics/lexer_errors.md) — Anchor target for `E00xx` lexical diagnostics.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Anchor target for `E01xx` syntax diagnostics.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Anchor target for `E02xx` and `E0315`–`E0328` semantic diagnostics.
- [Warning Codes](../../../compilation/diagnostics/warning_codes.md) — Maps non-fatal `W01xx`–`W04xx` warnings via `compilation_warning_to_lsp` (`DiagnosticSeverity::WARNING`).
- [Emission Errors](../../../compilation/diagnostics/emission_errors.md) — Anchor target for `E0301`–`E0314` and `E9001` codegen diagnostics.
- [Manifest Errors](../../../compilation/project_config/manifest_errors.md) — Anchor target for `E04xx` manifest diagnostics.
- [Cycle Config](../../../runtime/errors/cycle_config.md) — Anchor target for `E0341` cycle-collector configuration diagnostics.
- [Runtime Traps](../../../runtime/errors/runtime_traps.md) — Anchor target for `R00xx` runtime trap codes.
- [LSP Index](README.md) — Lists `code_actions.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Advertises `code_action_provider` and dispatches `textDocument/codeAction` requests.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides workspace snapshots, cached dependency packages, and resolved manifest dependencies for auto-imports.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Defines `E0201`, `E0206`, `E0207`, `E0212`, `E0226`, `E0227`, `E0265`, `E0268`, `E0271`, `E0282`, `E0283`, and `E0306` diagnostics.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Defines `E0101`, `E0112`, `E0153`, and `E0192` diagnostics.

### Used By / Referenced From
- [Toolchain Services Index](../README.md) — Navigates consolidated LSP and DAP specifications.
