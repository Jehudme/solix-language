# Semantic Syntax Highlighting (`semantic_tokens.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/semantic_tokens.rs`](../../../../../crates/solix-lsp/src/semantic_tokens.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The semantic tokens provider in `semantic_tokens.rs` implements `textDocument/semanticTokens/full` and `textDocument/semanticTokens/range`, overlaying compiler-resolved symbol classifications onto the lexical token stream. During `initialize`, `SolixLanguageServer` registers `semantic_tokens_legend()` for `{ language: "solix", scheme: "file" }` documents, advertising a 17-entry `TOKEN_TYPES` table and a 4-bit `TOKEN_MODIFIERS` bitmask.

Because `SolixLanguageServer` queries `workspace.get_live_snapshot(uri)` for both full and range semantic token requests, `compute_semantic_tokens` always operates on up-to-date `snapshot.tokens` produced by the live lexer overlay. For identifiers, it first checks `last_good_semantic.resolved_symbols` (verifying that `symbol.name == identifier_text` so stale semantic bindings never misclassify newly edited identifiers) and falls back to lexical heuristics when an identifier is unresolved or mid-edit.

> [!IMPORTANT]
> Semantic token lengths and column offsets are measured in UTF-16 code units, and multi-line tokens (such as `/* ... */` block comments or multi-line strings) are split at `'\n'` boundaries into per-line `RawSemanticToken` entries before sorting and delta-encoding.

## Canonical Token Legend (`TOKEN_TYPES` & `TOKEN_MODIFIERS`)

`semantic_tokens_legend()` exposes fixed, zero-based indices for `TOKEN_TYPES` and bit-shifted flags for `TOKEN_MODIFIERS`:

| Index | `SemanticTokenType` | Index | `SemanticTokenType` | Bitmask | `SemanticTokenModifier` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `0` | `NAMESPACE` | `9` | `VARIABLE` | `1 << 0` | `DECLARATION` |
| `1` | `TYPE` | `10` | `PARAMETER` | `1 << 1` | `STATIC` |
| `2` | `CLASS` | `11` | `KEYWORD` | `1 << 2` | `READONLY` |
| `3` | `INTERFACE` | `12` | `MODIFIER` | `1 << 3` | `DEFAULT_LIBRARY` |
| `4` | `ENUM` | `13` | `COMMENT` | | |
| `5` | `ENUM_MEMBER` | `14` | `STRING` | | |
| `6` | `FUNCTION` | `15` | `NUMBER` | | |
| `7` | `METHOD` | `16` | `OPERATOR` | | |
| `8` | `PROPERTY` | | | | |

## Binder-Driven Classification & Lexical Fallback

`compute_semantic_tokens(snapshot, range_filter)` iterates through `snapshot.tokens`, skipping tokens outside `range_filter` (when invoked via `semantic_tokens_range`) and classifying each `TokenKind`:

- **Resolved Identifiers (`TokenKind::Identifier`)**: If `last_good_semantic` maps `token.span` in `resolved_symbols` to a `SymbolEntry` whose `symbol.name == identifier_text`, the token receives `STATIC` (`1 << 1`) when `symbol.is_static` and `READONLY` (`1 << 2`) when `symbol.is_const`. Locals in `symbol_table.local_symbols` classify as `PARAMETER` (`10`) when `symbol.slot_index.is_some()` or `VARIABLE` (`9`) otherwise. Non-local symbols classify by `symbol.symbol_type`: `Type::Class` as `CLASS` (`2`) or `PROPERTY` (`8` for fields); `Type::Enum` as `ENUM` (`4`) or `ENUM_MEMBER` (`5`); `Type::Interface` as `INTERFACE` (`3`) or `PROPERTY` (`8`); `Type::FunctionPointer` as `METHOD` (`7` when `parent_symbol.is_some()`) or `FUNCTION` (`6`); and other member symbols as `PROPERTY` (`8`) or `VARIABLE` (`9`).
- **Lexical Fallback for Unresolved Identifiers**: When `resolved_symbols` has no matching entry (e.g., during syntax errors or on newly typed code before debounce finishes), `compute_semantic_tokens` checks whether the non-whitespace text immediately following the token begins with `(`. If so, it emits `METHOD` (`7`) when preceded by `::` or `.`, or `FUNCTION` (`6`) otherwise. Remaining identifiers starting with an ASCII uppercase letter emit `CLASS` (`2`), and lowercase identifiers emit `VARIABLE` (`9`).
- **Literals, Comments, Primitives, Keywords & Operators**: `TokenKind::String` and `TokenKind::Char` emit `STRING` (`14`); `TokenKind::Number` emits `NUMBER` (`15`); `CommentSingleLine` and `CommentMultiLine` emit `COMMENT` (`13`); primitive types (`token.kind.is_primitive()`) emit `TYPE` (`1`); visibility/dispatch keywords (`public`, `private`, `static`, `virtual`, `override`) emit `MODIFIER` (`12`) while other keywords emit `KEYWORD` (`11`); and operators (`token.kind.is_operator()`) emit `OPERATOR` (`16`).

## Multi-Line Splitting & Delta Encoding

Each classified token's text is checked for `'\n'`. Single-line tokens emit one `RawSemanticToken` with `length = token_text.encode_utf16().count() as u32`; multi-line tokens split on `'\n'` and emit one `RawSemanticToken` per non-empty line (re-checking `range_filter` per line).

Before delta encoding, `raw_tokens` is sorted strictly by `(line, start_char)`. The encoder then tracks `(previous_line, previous_start, previous_end)` to compute LSP-compliant relative deltas (`delta_line`, `delta_start`): if `delta_line == 0` and `raw.start_char < previous_end`, the overlapping token is skipped so the output stream never violates LSP's monotonic non-overlapping token invariant.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](workspace.md) — Provides `get_live_snapshot`, `snapshot.tokens`, and `BoundSemanticSnapshot::resolved_symbols`.
- [Diagnostic Mapping & Doc Anchors](diagnostics.md) — Provides `byte_offset_to_position` for UTF-16 token start coordinates.

### Used By / Referenced From
- [LSP Index](README.md) — Indexes `semantic_tokens.md` as the specification for `textDocument/semanticTokens/full` and `textDocument/semanticTokens/range`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Registers `semantic_tokens_legend()` during `initialize` and dispatches full and range semantic token requests.
