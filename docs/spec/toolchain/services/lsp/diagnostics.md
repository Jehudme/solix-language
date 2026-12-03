# Diagnostic Mapping & Doc Anchors (`diagnostics.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/diagnostics.rs`](../../../../../crates/solix-lsp/src/diagnostics.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The diagnostics module bridges Solix's byte-indexed compiler error types and the Language Server Protocol's UTF-16 `Diagnostic` model. Every compiler error produced during lexing, resilient parsing, dependency resolution, and semantic binding is translated into an LSP `Diagnostic` carrying an accurate `Range`, `DiagnosticSeverity`, string error code, `"solix"` source tag, and a clickable `CodeDescription` hyperlink pointing directly to the matching specification anchor under `docs/spec/`.

In addition to translating hard compiler errors, `diagnostics.rs` performs two lightweight static-analysis passes over each compiled `AnalysisSnapshot`: `collect_dead_code_diagnostics` emits `W0001` warnings for unreachable statements following terminal control flow, and `collect_unused_symbols_diagnostics` emits `W0002` hints for unreferenced `private` declarations. Both passes attach `DiagnosticTag::UNNECESSARY` so editors visually fade dead or unused code.

> [!IMPORTANT]
> Because Solix compiler `Span` offsets measure UTF-8 byte indices while LSP `Position` coordinates measure 0-based lines and UTF-16 code units, every LSP capability module—including completion, hover, navigation, and semantic tokens—imports `byte_offset_to_position`, `position_to_byte_offset`, and `span_to_range` from `diagnostics.rs` to guarantee coordinate consistency across multi-byte Unicode files and CRLF line endings.

## UTF-8 Byte Offset to UTF-16 Position Mapping

`byte_offset_to_position(source_text, byte_offset)` converts a 0-based UTF-8 byte offset into an LSP `Position { line, character }`. It clamps `byte_offset` to `source_text.len()` and scans `source_text.char_indices()` up to the clamped offset. Each `'\n'` increments `line_number` and resets `character_offset` to `0`, carriage returns (`'\r'`) are skipped without advancing `character_offset` so CRLF files never shift column counts, and every other Unicode scalar advances `character_offset` by `character.len_utf16() as u32` (1 for BMP characters, 2 for astral-plane characters such as emoji).

Conversely, `position_to_byte_offset(source_text, position)` translates an incoming LSP `Position` back into a 0-based UTF-8 byte offset. Scanning `char_indices()`, it counts `'\n'` characters until `current_line == position.line`—returning `byte_index + 1` immediately when `position.character == 0` on the target line—and then accumulates `character.len_utf16() as u32` until `current_character_utf16 >= position.character` or a newline is reached. If the requested position lies beyond the end of the buffer, it returns `source_text.len()`. `span_to_range(source_text, span)` composes `byte_offset_to_position` over `span.start` and `span.end` to build an LSP `Range`.

## Compiler Diagnostic Translation & URL Routing

Compiler errors from `solix-compilation` are converted through dedicated translators—`lexing_error_to_diagnostic`, `parsing_error_to_diagnostic`, `binding_error_to_diagnostic`, and `compilation_diagnostic_to_lsp`. Each sets `severity: Some(DiagnosticSeverity::ERROR)`, `source: Some("solix".to_string())`, `code: Some(NumberOrString::String(error_code.to_string()))`, and `message: error.to_string()`. `compilation_diagnostic_to_lsp` dispatches `Lex`, `Parse`, and `Bind` variants to their specialized translators, unwraps `CompilationDiagnostic::Located` recursively, and handles any remaining variants (such as dependency or manifest errors) using `diagnostic.source_span()` (defaulting to `(0, 0)..(0, 0)` when spanless) and `make_code_description(error_code)`.

Every translated diagnostic receives a `CodeDescription { href }` built against `ERROR_WIKI_BASE_URL` (`https://github.com/Jehudme/solix-language/blob/master/docs/spec/`) with the lowercase error code as the fragment (`#<error_code>`). `make_code_description` routes error codes to their authoritative specification pages as follows:

| Error Code Pattern | Target Specification Page | Domain |
| :--- | :--- | :--- |
| `E00xx` | [`compilation/diagnostics/lexer_errors.md`](../../../compilation/diagnostics/lexer_errors.md) | Lexical analysis errors |
| `E01xx` | [`compilation/diagnostics/parser_errors.md`](../../../compilation/diagnostics/parser_errors.md) | Syntax and parser errors |
| `E02xx`, `E0315`–`E0328` | [`compilation/diagnostics/binder_errors.md`](../../../compilation/diagnostics/binder_errors.md) | Semantic binding, type, and import errors |
| `E0301`–`E0314`, `E9001` | [`compilation/diagnostics/emission_errors.md`](../../../compilation/diagnostics/emission_errors.md) | Bytecode emission and linking errors |
| `E0330`–`E0334` | [`solixlib/errors/stdlib_errors.md`](../../../solixlib/errors/stdlib_errors.md) | Standard library diagnostics |
| `E0341` | [`runtime/errors/cycle_config.md`](../../../runtime/errors/cycle_config.md) | Cycle collector configuration errors |
| `E04xx` | [`compilation/project_config/manifest_errors.md`](../../../compilation/project_config/manifest_errors.md) | `manifest.yaml` schema and dependency errors |
| `R00xx` | [`runtime/errors/runtime_traps.md`](../../../runtime/errors/runtime_traps.md) | VM runtime trap specifications |
| Any other code | [`compilation/diagnostics/README.md`](../../../compilation/diagnostics/README.md) | General diagnostics index fallback |

> [!NOTE]
> The specialized `lexing_error_to_diagnostic`, `parsing_error_to_diagnostic`, and `binding_error_to_diagnostic` helpers call `make_code_description_for_page` directly with their respective `lexer_errors.md`, `parser_errors.md`, and `binder_errors.md` pages, while `make_code_description` handles generic `CompilationDiagnostic` variants and LSP-generated warnings (`W0001`, `W0002`).

## Dead Code & Unused Symbol Diagnostics

After parsing and binding complete in `WorkspaceManager::analyze_document`, two static inspection passes enrich the published diagnostic list:

- **Unreachable Code (`W0001`)**: `collect_dead_code_diagnostics(source_text, ast)` walks top-level and class-member methods, constructors, destructors, and operators, recursing into nested `Block`, `If`, `While`, `DoWhile`, `For`, `Try` (`try`/`catch`/`finally`), and `Switch` (`case`/`default`) statement lists. Whenever `statement_always_terminates` returns `true`—which holds for `return`, `break`, `continue`, `throw`, `exit`, any `Block` containing a terminating statement, or an `If` statement whose `then_branch` and `else_branch` both terminate—all subsequent statements in that block are flagged with `DiagnosticSeverity::WARNING`, code `"W0001"`, and `DiagnosticTag::UNNECESSARY`.
- **Unused Private Symbols (`W0002`)**: `collect_unused_symbols_diagnostics(source_text, source_id, symbol_table, resolved_symbols)` collects the set of all `SymbolId` values referenced in `resolved_symbols`. It then inspects every `SymbolEntry` belonging to `source_id` where `is_private()` is true and `symbol_entry.name != "main"`. Any unreferenced private symbol receives `DiagnosticSeverity::HINT`, code `"W0002"`, and `DiagnosticTag::UNNECESSARY`.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Diagnostics Index](../../../compilation/diagnostics/README.md) — Root compilation diagnostics specification referenced as the default anchor fallback.
- [Lexer Errors](../../../compilation/diagnostics/lexer_errors.md) — Anchor target for `E00xx` lexical diagnostics.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Anchor target for `E01xx` syntax diagnostics.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Anchor target for `E02xx` and `E0315`–`E0328` semantic diagnostics.
- [Emission Errors](../../../compilation/diagnostics/emission_errors.md) — Anchor target for `E0301`–`E0314` and `E9001` codegen diagnostics.
- [Manifest Errors](../../../compilation/project_config/manifest_errors.md) — Anchor target for `E04xx` manifest diagnostics.
- [Stdlib Errors](../../../solixlib/errors/stdlib_errors.md) — Anchor target for `E0330`–`E0334` standard library diagnostics.
- [Cycle Config](../../../runtime/errors/cycle_config.md) — Anchor target for `E0341` cycle-collector configuration diagnostics.
- [Runtime Traps](../../../runtime/errors/runtime_traps.md) — Anchor target for `R00xx` runtime trap codes.

### Used By / Referenced From
- [LSP Index](README.md) — Indexes `diagnostics.md` as the coordinate-mapping and diagnostic-translation specification.
- [Workspace & Manifest Resolution](workspace.md) — Calls the diagnostic translators and dead-code/unused-symbol collectors during `analyze_document`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Publishes the resulting `Vec<Diagnostic>` via `textDocument/publishDiagnostics`.
- [Quick-Fix Code Actions](code_actions.md) — Inspects diagnostic codes and ranges produced by `diagnostics.rs` to offer targeted quick fixes.
