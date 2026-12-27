# LSP Editing, Formatting, Folding & Semantic Tokens

| Field | Value |
| :--- | :--- |
| **Tier** | Consolidated Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/semantic_tokens.rs`](../../../../../crates/solix-lsp/src/semantic_tokens.rs), [`crates/solix-lsp/src/folding.rs`](../../../../../crates/solix-lsp/src/folding.rs), [`crates/solix-lsp/src/selection_range.rs`](../../../../../crates/solix-lsp/src/selection_range.rs), [`crates/solix-lsp/src/formatter.rs`](../../../../../crates/solix-lsp/src/formatter.rs), [`crates/solix-lsp/src/server.rs`](../../../../../crates/solix-lsp/src/server.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

Consolidated behavioral specification covering: semantic_tokens, folding, selection_range, formatter_integration.

## Semantic Syntax Highlighting (`semantic_tokens.rs`)

The semantic tokens provider in `semantic_tokens.rs` implements `textDocument/semanticTokens/full` and `textDocument/semanticTokens/range`, overlaying compiler-resolved symbol classifications onto the lexical token stream. During `initialize`, `SolixLanguageServer` registers `semantic_tokens_legend()` for `{ language: "solix", scheme: "file" }` documents, advertising a 17-entry `TOKEN_TYPES` table and a 4-bit `TOKEN_MODIFIERS` bitmask.

Because `SolixLanguageServer` queries `workspace.get_live_snapshot(uri)` for both full and range semantic token requests, `compute_semantic_tokens` always operates on up-to-date `snapshot.tokens` produced by the live lexer overlay. For identifiers, it first checks `last_good_semantic.resolved_symbols` (verifying that `symbol.name == identifier_text` so stale semantic bindings never misclassify newly edited identifiers) and falls back to lexical heuristics when an identifier is unresolved or mid-edit.

> [!IMPORTANT]
> Semantic token lengths and column offsets are measured in UTF-16 code units, and multi-line tokens (such as `/* ... */` block comments or multi-line strings) are split at `'\n'` boundaries into per-line `RawSemanticToken` entries before sorting and delta-encoding.

#### Canonical Token Legend (`TOKEN_TYPES` & `TOKEN_MODIFIERS`)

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

#### Binder-Driven Classification & Lexical Fallback

`compute_semantic_tokens(snapshot, range_filter)` iterates through `snapshot.tokens`, skipping tokens outside `range_filter` (when invoked via `semantic_tokens_range`) and classifying each `TokenKind`:

- **Resolved Identifiers (`TokenKind::Identifier`)**: If `last_good_semantic` maps `token.span` in `resolved_symbols` to a `SymbolEntry` whose `symbol.name == identifier_text`, the token receives `STATIC` (`1 << 1`) when `symbol.is_static` and `READONLY` (`1 << 2`) when `symbol.is_const`. Locals in `symbol_table.local_symbols` classify as `PARAMETER` (`10`) when `symbol.slot_index.is_some()` or `VARIABLE` (`9`) otherwise. Non-local symbols classify by `symbol.symbol_type`: `Type::Class` as `CLASS` (`2`) or `PROPERTY` (`8` for fields); `Type::Enum` as `ENUM` (`4`) or `ENUM_MEMBER` (`5`); `Type::Interface` as `INTERFACE` (`3`) or `PROPERTY` (`8`); `Type::FunctionPointer` as `METHOD` (`7` when `parent_symbol.is_some()`) or `FUNCTION` (`6`); and other member symbols as `PROPERTY` (`8`) or `VARIABLE` (`9`).
- **Lexical Fallback for Unresolved Identifiers**: When `resolved_symbols` has no matching entry (e.g., during syntax errors or on newly typed code before debounce finishes), `compute_semantic_tokens` checks whether the non-whitespace text immediately following the token begins with `(`. If so, it emits `METHOD` (`7`) when preceded by `::` or `.`, or `FUNCTION` (`6`) otherwise. Remaining identifiers starting with an ASCII uppercase letter emit `CLASS` (`2`), and lowercase identifiers emit `VARIABLE` (`9`).
- **Literals, Comments, Primitives, Keywords & Operators**: `TokenKind::String` and `TokenKind::Char` emit `STRING` (`14`); `TokenKind::Number` emits `NUMBER` (`15`); `CommentSingleLine` and `CommentMultiLine` emit `COMMENT` (`13`); primitive types (`token.kind.is_primitive()`) emit `TYPE` (`1`); visibility/dispatch keywords (`public`, `private`, `static`, `virtual`, `override`) emit `MODIFIER` (`12`) while other keywords emit `KEYWORD` (`11`); and operators (`token.kind.is_operator()`) emit `OPERATOR` (`16`).

#### Multi-Line Splitting & Delta Encoding

Each classified token's text is checked for `'\n'`. Single-line tokens emit one `RawSemanticToken` with `length = token_text.encode_utf16().count() as u32`; multi-line tokens split on `'\n'` and emit one `RawSemanticToken` per non-empty line (re-checking `range_filter` per line).

Before delta encoding, `raw_tokens` is sorted strictly by `(line, start_char)`. The encoder then tracks `(previous_line, previous_start, previous_end)` to compute LSP-compliant relative deltas (`delta_line`, `delta_start`): if `delta_line == 0` and `raw.start_char < previous_end`, the overlapping token is skipped so the output stream never violates LSP's monotonic non-overlapping token invariant.

---

---

## Code Folding Ranges (`folding.rs`)

The `folding` module implements `textDocument/foldingRange` for `solix-lsp`, computing collapsible editor regions for contiguous `import` blocks, top-level and class-nested declarations, and multi-line block comments. By deriving fold boundaries directly from parsed `ProgramAst` spans and lexical `TokenKind::CommentMultiLine` tokens, the language server gives editors accurate structural folding that respects Solix syntax rather than relying on fragile indentation heuristics.

Every emitted `FoldingRange` carries zero-based `start_line`, `start_character`, `end_line`, and `end_character` coordinates converted from byte offsets via `byte_offset_to_position`, along with a standardized `collapsed_text` placeholder of `"..."`. Single-line constructs are automatically filtered out so editors never display redundant fold gutters on one-line declarations or inline comments.

> [!NOTE]
> The server advertises `folding_range_provider: Some(FoldingRangeProviderCapability::Simple(true))` in [LSP Protocol & Lifecycle](protocol_and_workspace.md) and calls `folding_ranges(&snapshot)` on demand.

#### Region Categories & AST Traversal

`folding_ranges` constructs its output in three sequential passes over `AnalysisSnapshot`:

1. **Contiguous Import Block (`FoldingRangeKind::Imports`):** If `snapshot.ast` is present and `ast.imports` is non-empty, the engine spans from `ast.imports[0].span.start` to `ast.imports[last].span.end`. When `end_pos.line > start_pos.line`, it emits a single `FoldingRange` with `kind: Some(FoldingRangeKind::Imports)` covering the entire import header.
2. **Declarations (`FoldingRangeKind::Region`):** Iterating through `ast.declarations`, `folding_ranges` emits `FoldingRangeKind::Region` entries for every `Declaration::Class`, `Declaration::Interface`, `Declaration::Enum`, and top-level `Declaration::Method`. For `Declaration::Class`, it also descends into `class_decl.members` to emit nested `FoldingRangeKind::Region` entries for `ClassMember::Method`, `ClassMember::Constructor`, and `ClassMember::Destructor` declarations.
3. **Multi-Line Comments (`FoldingRangeKind::Comment`):** Independently of `snapshot.ast`, the engine scans `snapshot.tokens` for `TokenKind::CommentMultiLine` tokens and passes each token span to `add_folding_range_from_span` with `kind: Some(FoldingRangeKind::Comment)`. Because this pass operates on lexer tokens, comment folding remains functional even when syntax errors prevent full AST construction.

#### Single-Line Suppression & Partial-Parse Behavior

All declaration and comment folding ranges pass through `add_folding_range_from_span`, which enforces the invariant `end_pos.line > start_pos.line`. Any import list, one-line method, empty single-line class, or single-line `/* comment */` whose start and end positions fall on the same line is silently omitted.

When `snapshot.ast` is `None` due to a severe syntax error, passes 1 and 2 are skipped while pass 3 continues to emit `FoldingRangeKind::Comment` ranges from `snapshot.tokens`. Statement-level control-flow blocks inside method bodies (such as `if` or `for` bodies) are not emitted as separate folding ranges; folding granularity stops at the method, constructor, and destructor level.

---

## Smart AST Selection Ranges (`selection_range.rs`)

The `selection_range` module implements `textDocument/selectionRange` for `solix-lsp`, enabling editors to expand or shrink text selections along Solix's syntactic hierarchy rather than relying solely on character or word boundaries. Given a list of cursor `Position` values, `selection_ranges` constructs a linked chain of `SelectionRange` nodes for each cursor, starting at the innermost enclosing token or identifier and stepping outward through method, class, program AST, and full-document spans.

Because `SelectionRange` chains are built from byte-offset spans in `AnalysisSnapshot`, the module operates purely on lexical tokens and parsed `ProgramAst` nodes without requiring a successful semantic binding pass. Even when a file contains syntax errors that prevent AST construction, token-level and full-document fallback spans remain available.

> [!NOTE]
> The server advertises `selection_range_provider: Some(SelectionRangeProviderCapability::Simple(true))` in [LSP Protocol & Lifecycle](protocol_and_workspace.md) and dispatches requests to `selection_ranges(&snapshot, positions)`.

#### Span Collection & Nesting Algorithm

For each `Position` in `positions`, `selection_ranges` converts the UTF-16 line/character coordinates to a `u32` byte offset (`target_offset`) via `position_to_byte_offset`. It then populates a flat vector `enclosing_spans` from three sources:

1. **Full Document Span:** Unconditionally pushes `Span::new(0, 0, snapshot.source_text.len() as u32)` as the outermost boundary.
2. **AST Declaration Hierarchy:** When `snapshot.ast` is present, `collect_selection_spans_in_ast` checks `ast.span`, then descends into `Declaration::Class` (`class_decl.span`, `class_decl.name_span`, and nested `ClassMember::Method` `method_decl.span` and `method_decl.name_span`) as well as top-level `Declaration::Method` (`method_decl.span` and `method_decl.name_span`). Any span satisfying `span.start <= target_offset && target_offset <= span.end` is appended.
3. **Lexical Token:** Scans `snapshot.tokens` and appends the first token whose span satisfies `token.span.start <= target_offset && target_offset <= token.span.end`.

Once all enclosing spans are collected, `selection_ranges` sorts them ascending by `span.length()` and calls `dedup()` to eliminate identical adjacent spans (for example, when a `name_span` and its underlying identifier token share exact offsets). It then iterates in reverse (`enclosing_spans.iter().rev()`, from largest to smallest), converting each `Span` via `span_to_range` and wrapping each inner `SelectionRange` with `parent: current_range`.

#### Edge Cases & Fallback Behavior

If `enclosing_spans` produces a valid chain, the innermost `SelectionRange` is pushed to the result list. In the degenerate case where no spans are constructed (for example, an empty document or unexpected state where `current_range` is `None`), `selection_ranges` falls back to a zero-width `Range { start: pos, end: pos }` with `parent: None` so the returned vector always preserves a 1-to-1 positional correspondence with the input `positions` slice.

---

## LSP Formatting Integration (`formatter.rs`)

The `formatter` module implements Solix's comment-preserving code formatter, powering both LSP editor formatting requests (`textDocument/formatting`, `textDocument/rangeFormatting`, and `textDocument/onTypeFormatting`) and the [`solix fmt`](../../commands/fmt.md) CLI command. By routing all formatting paths through the shared `format_source` and `format_source_with_base_indent` functions, IDE formatting and CI style checks (`solix fmt --check`) produce byte-for-byte identical output.

In [LSP Protocol & Lifecycle](protocol_and_workspace.md), the server advertises `document_formatting_provider: Some(OneOf::Left(true))`, `document_range_formatting_provider: Some(OneOf::Left(true))`, and `document_on_type_formatting_provider` triggered on `"}"` (primary) as well as `";"` and `"\n"` (additional). When formatted output already matches the input buffer, both whole-document and range formatters return an empty `Vec<TextEdit>` to avoid dirtying editor undo stacks.

> [!NOTE]
> The canonical lexical spacing and indentation rules shared between `solix fmt` and `solix-lsp` are also cataloged in [Formatter Tool](../../tools/formatter.md).

#### Whole-Document & On-Type Formatting

`format_document(&snapshot)` passes `&snapshot.source_text` directly to `format_source`, which delegates to `format_source_with_base_indent(source, 0)`. If `formatted == snapshot.source_text`, it returns `Vec::new()`; otherwise it emits a single `TextEdit` spanning from `Position { line: 0, character: 0 }` to `byte_offset_to_position(&snapshot.source_text, snapshot.source_text.len())`.

For `textDocument/onTypeFormatting`, `server.rs` handles `DocumentOnTypeFormattingParams` by selecting `cursor_position.line - 1` when `params.ch == "\n"` and `cursor_position.line > 0` (formatting the line just exited by pressing Enter), or `cursor_position.line` for `}` and `;`. It constructs a single-line `Range` from `(target_line, 0)` to `(target_line + 1, 0)` and delegates directly to `format_range(&snapshot, line_range)`.

#### Document Range Formatting (`format_range`)

`format_range(&snapshot, range)` formats a contiguous line slice while preserving the surrounding file's nesting context:

1. **Exclusive End-Line Normalization:** Following LSP convention, if `range.end.character == 0 && range.end.line > range.start.line`, `end_line` is decremented to `range.end.line - 1` so trailing newline boundaries do not pull in the following line. Lines are clamped to `document_lines.len().saturating_sub(1)`, and out-of-bounds `start_line` values return `Vec::new()`.
2. **Base Indentation Discovery:** `compute_indent_level_at_line(&snapshot.source_text, start_line)` scans lines `0..start_line` to compute the active brace-nesting depth at `start_line`. It tracks multi-line `/* ... */` block comments, accounts for lines starting with `}` or `]`, and calls `count_code_braces` so braces inside strings, character literals, `//` comments, and `/* ... */` comments are ignored.
3. **Slice Formatting & No-Op Check:** `format_source_with_base_indent` formats `document_lines[start_line..=clamped_end_line]` starting at `initial_indent_level`. `format_range` then compares `formatted_text` (and `formatted_text.trim_end_matches('\n')`) against `original_slice`, returning `Vec::new()` if unchanged or a single `TextEdit` covering `(start_line, 0)` through the end of `clamped_end_line`.

#### Canonical Formatting & Comment Preservation Rules

`format_source_with_base_indent` formats code line by line using `INDENT_SPACES` (`"    "`, 4 spaces per block level). Empty lines are emitted as blank lines, lines inside multi-line `/* ... */` block comments preserve their inner content verbatim with base indentation, and lines starting with `//`, `/*`, or `*` pass through `format_line_content` untouched.

For code lines, `format_line_content` preserves string literals, character literals, and trailing `//` inline comments verbatim while normalizing surrounding tokens: it collapses consecutive spaces, enforces a single space after `,` and `;` (except before `\n` or `}`), strips spaces around `::` and non-numeric `.` member access, normalizes spacing around `=>`, `==`, `!=`, `<=`, `>=`, `<<=`, `>>=`, compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`), and `=`, collapses `( )` to `()`, and ensures a space before `{`.

---

## References

### Uses / Redirects To
- [LSP Index](README.md) — Parent category index for `solix-lsp`.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides `get_live_snapshot`, `snapshot.tokens`, and `BoundSemanticSnapshot::resolved_symbols`.
- [Diagnostic Mapping & Doc Anchors](diagnostics_and_actions.md) — Provides `byte_offset_to_position` for UTF-16 token start coordinates.
- [LSP Index](README.md) — Lists `folding.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Advertises `folding_range_provider` and dispatches `textDocument/foldingRange`.
- [Workspace & Manifest Resolution](protocol_and_workspace.md) — Provides the `AnalysisSnapshot` containing `ast`, `tokens`, and `source_text`.
- [LSP Index](README.md) — Lists `selection_range.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Advertises `selection_range_provider` and dispatches `textDocument/selectionRange`.
- [LSP Index](README.md) — Lists `formatter.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol_and_workspace.md) — Advertises document, range, and on-type formatting providers and routes requests to `formatter.rs`.
- [Formatter Tool](../../tools/formatter.md) — Documents the standalone formatter engine shared across the toolchain.
- [`solix fmt` Command](../../commands/fmt.md) — CLI subcommand invoking `solix_lsp::format_source` for directory formatting and `--check` CI gates.

### Used By / Referenced From
- [Toolchain Services Index](../README.md) — Navigates consolidated LSP and DAP specifications.
