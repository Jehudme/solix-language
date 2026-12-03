# LSP Formatting Integration (`formatter.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/formatter.rs`](../../../../../crates/solix-lsp/src/formatter.rs), [`crates/solix-lsp/src/server.rs`](../../../../../crates/solix-lsp/src/server.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `formatter` module implements Solix's comment-preserving code formatter, powering both LSP editor formatting requests (`textDocument/formatting`, `textDocument/rangeFormatting`, and `textDocument/onTypeFormatting`) and the [`solix fmt`](../../commands/fmt.md) CLI command. By routing all formatting paths through the shared `format_source` and `format_source_with_base_indent` functions, IDE formatting and CI style checks (`solix fmt --check`) produce byte-for-byte identical output.

In [LSP Protocol & Lifecycle](protocol.md), the server advertises `document_formatting_provider: Some(OneOf::Left(true))`, `document_range_formatting_provider: Some(OneOf::Left(true))`, and `document_on_type_formatting_provider` triggered on `"}"` (primary) as well as `";"` and `"\n"` (additional). When formatted output already matches the input buffer, both whole-document and range formatters return an empty `Vec<TextEdit>` to avoid dirtying editor undo stacks.

> [!NOTE]
> The canonical lexical spacing and indentation rules shared between `solix fmt` and `solix-lsp` are also cataloged in [Formatter Tool](../../tools/formatter.md).

## Whole-Document & On-Type Formatting

`format_document(&snapshot)` passes `&snapshot.source_text` directly to `format_source`, which delegates to `format_source_with_base_indent(source, 0)`. If `formatted == snapshot.source_text`, it returns `Vec::new()`; otherwise it emits a single `TextEdit` spanning from `Position { line: 0, character: 0 }` to `byte_offset_to_position(&snapshot.source_text, snapshot.source_text.len())`.

For `textDocument/onTypeFormatting`, `server.rs` handles `DocumentOnTypeFormattingParams` by selecting `cursor_position.line - 1` when `params.ch == "\n"` and `cursor_position.line > 0` (formatting the line just exited by pressing Enter), or `cursor_position.line` for `}` and `;`. It constructs a single-line `Range` from `(target_line, 0)` to `(target_line + 1, 0)` and delegates directly to `format_range(&snapshot, line_range)`.

## Document Range Formatting (`format_range`)

`format_range(&snapshot, range)` formats a contiguous line slice while preserving the surrounding file's nesting context:

1. **Exclusive End-Line Normalization:** Following LSP convention, if `range.end.character == 0 && range.end.line > range.start.line`, `end_line` is decremented to `range.end.line - 1` so trailing newline boundaries do not pull in the following line. Lines are clamped to `document_lines.len().saturating_sub(1)`, and out-of-bounds `start_line` values return `Vec::new()`.
2. **Base Indentation Discovery:** `compute_indent_level_at_line(&snapshot.source_text, start_line)` scans lines `0..start_line` to compute the active brace-nesting depth at `start_line`. It tracks multi-line `/* ... */` block comments, accounts for lines starting with `}` or `]`, and calls `count_code_braces` so braces inside strings, character literals, `//` comments, and `/* ... */` comments are ignored.
3. **Slice Formatting & No-Op Check:** `format_source_with_base_indent` formats `document_lines[start_line..=clamped_end_line]` starting at `initial_indent_level`. `format_range` then compares `formatted_text` (and `formatted_text.trim_end_matches('\n')`) against `original_slice`, returning `Vec::new()` if unchanged or a single `TextEdit` covering `(start_line, 0)` through the end of `clamped_end_line`.

## Canonical Formatting & Comment Preservation Rules

`format_source_with_base_indent` formats code line by line using `INDENT_SPACES` (`"    "`, 4 spaces per block level). Empty lines are emitted as blank lines, lines inside multi-line `/* ... */` block comments preserve their inner content verbatim with base indentation, and lines starting with `//`, `/*`, or `*` pass through `format_line_content` untouched.

For code lines, `format_line_content` preserves string literals, character literals, and trailing `//` inline comments verbatim while normalizing surrounding tokens: it collapses consecutive spaces, enforces a single space after `,` and `;` (except before `\n` or `}`), strips spaces around `::` and non-numeric `.` member access, normalizes spacing around `=>`, `==`, `!=`, `<=`, `>=`, `<<=`, `>>=`, compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`), and `=`, collapses `( )` to `()`, and ensures a space before `{`.

## References

### Uses / Redirects To
- [LSP Index](README.md) — Lists `formatter.rs` among the JSON-RPC capabilities provided by `solix-lsp`.
- [LSP Server Protocol & Lifecycle](protocol.md) — Advertises document, range, and on-type formatting providers and routes requests to `formatter.rs`.
- [Formatter Tool](../../tools/formatter.md) — Documents the standalone formatter engine shared across the toolchain.
- [`solix fmt` Command](../../commands/fmt.md) — CLI subcommand invoking `solix_lsp::format_source` for directory formatting and `--check` CI gates.

### Used By / Referenced From
- [LSP Index](README.md) — Parent LSP capability index referencing this leaf specification.
- [`solix fmt` Command](../../commands/fmt.md) — References `solix-lsp` formatting parity for CI and editor consistency.
