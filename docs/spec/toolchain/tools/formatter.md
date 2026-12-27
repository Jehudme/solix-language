# Source Formatter Engine

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-lsp/src/formatter.rs`](../../../../crates/solix-lsp/src/formatter.rs), [`crates/solix-toolchain/src/commands/fmt.rs`](../../../../crates/solix-toolchain/src/commands/fmt.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Source Formatter Engine (`crates/solix-lsp/src/formatter.rs`, `#![forbid(unsafe_code)]`) enforces Solix's canonical code style across individual files, editor selections, and entire workspaces. By hosting the formatting logic inside `solix_lsp` and calling `solix_lsp::format_source` directly from [`solix fmt`](../commands/fmt.md), the toolchain guarantees that CLI formatting, CI `--check` gates, and IDE formatting requests produce byte-for-byte identical output.

Rather than parsing into an AST and pretty-printing from scratch—which would strip comments or fail on incomplete code during active editing—the formatter uses a comment-preserving, lexically aware line scanner. It tracks multi-line block comment boundaries, counts brace nesting while ignoring string literals, character literals, and comments, normalizes indentation to 4 spaces (`INDENT_SPACES`), and standardizes punctuation and operator spacing per line.

> [!NOTE]
> CLI argument handling (`[FILES...]`, `--check`) and process exit codes are specified in [`solix fmt`](../commands/fmt.md). Editor-side LSP capability registration and request dispatch are documented in [LSP Formatting Integration](../services/lsp/editing_and_highlighting.md).

Because `format_source` always normalizes trailing newlines and returns an unmodified string when a file already conforms, both the CLI wrapper and the LSP handlers (`format_document` and `format_range`) avoid redundant disk writes or editor buffer churn on already-formatted code.

## Comment-Preserving Lexical Scanner & Block Indentation

Formatting entrypoints delegate to `format_source_with_base_indent(source, initial_indent_level)`, which processes input line by line while maintaining `indent_level` and an `in_block_comment` flag. Blank lines (after trimming whitespace) are emitted as empty lines without trailing indentation spaces. When `in_block_comment` is active—or when a trimmed line starts with `/*` and does not close with `*/` on the same line—the scanner emits the line prefixed by `INDENT_SPACES.repeat(indent_level)` without modifying the comment's inner text, resetting `in_block_comment` once `*/` is encountered.

For code lines, the formatter adjusts `indent_level` before and after emitting each line using lexical brace tracking. If a trimmed line begins with `}` or `]`, `indent_level` is decremented (saturating at zero) before the line is emitted so closing delimiters align with their opening block. After formatting the line content, `count_code_braces` scans the line character-by-character to count `{` and `}` tokens outside strings (`"..."`), character literals (`'...'`), backslash escapes (`\`), `//` line comments, and `/* ... */` block comments. If the line began with a closing brace, one closing brace is already accounted for, and the remaining open-versus-close brace delta updates `indent_level` for subsequent lines—allowing constructs such as `} else {` to outdent the closing line and immediately re-indent the following block.

When formatting a sub-range of a document, `compute_indent_level_at_line(source_text, target_line_index)` runs the same lexical brace and block-comment state machine from line `0` up to `target_line_index` so range formatting inherits the exact enclosing block depth.

## Line-Level Token & Operator Spacing Normalization

Each non-block-comment line passes through `format_line_content`. Pure comment lines starting with `//`, `/*`, or `*` are returned verbatim. For code lines, the scanner preserves all characters inside `"..."` and `'...'` literals (including escaped quotes) verbatim, collapses consecutive spaces outside literals into a single space, and copies any trailing `//` inline comment through to the end of the line untouched.

Punctuation and delimiter rules normalize spacing without breaking Solix syntax. Commas (`,`) always receive a single trailing space unless already followed by a space or newline. Semicolons (`;`) receive a single trailing space unless followed by a space, newline, or closing brace `}`. Empty parenthesized parameter or argument lists containing only spaces (`( )`) are collapsed to `()`, and an opening brace `{` is preceded by a space when not at the start of the line or already preceded by a space.

Solix scope resolution and member access operators are kept tightly bound with zero surrounding whitespace. When `::` is encountered, any preceding space in the output buffer is popped and all trailing spaces are skipped; the same rule applies to `.` when neither the preceding character nor the following character is an ASCII digit, ensuring floating-point literals are never altered. Conversely, lambda arrows (`=>`), equality (`==`), relational compound operators (`!=`, `<=`, `>=`), shift compound assignments (`<<=`, `>>=`), arithmetic/bitwise compound assignments (`+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `|=`, `^=`), and simple assignment (`=`) are normalized to have exactly one space before and after the operator (omitting the trailing space only before `;` or newline).

## Document & Range Formatting (`format_document` and `format_range`)

The LSP crate exposes two `tower_lsp` edit builders over the core formatter. `format_document(snapshot)` computes `format_source(&snapshot.source_text)` and returns an empty `Vec<TextEdit>` if the result matches `snapshot.source_text` byte-for-byte. Otherwise, it returns a single `TextEdit` spanning from `Position { line: 0, character: 0 }` to `byte_offset_to_position(&snapshot.source_text, snapshot.source_text.len())` with `new_text` set to the formatted document.

`format_range(snapshot, range)` restricts formatting to the requested line span. If `range.end.character == 0` and `range.end.line > range.start.line`, the exclusive trailing line is decremented so whole-line selections do not spill onto the next line. It computes `initial_indent_level` via `compute_indent_level_at_line`, slices `document_lines[start_line..=clamped_end_line]`, formats that slice with `format_source_with_base_indent`, and compares the result against the original byte slice. If unchanged (ignoring a trailing newline difference), it returns an empty `Vec<TextEdit>`; otherwise it emits a single `TextEdit` covering the full line span from column `0` of `start_line` to the start of `clamped_end_line + 1` (or end-of-file).

> [!IMPORTANT]
> Both `format_document` and `format_range` operate on `AnalysisSnapshot` text without requiring a clean parse tree, ensuring formatting remains responsive even when a buffer contains syntax errors elsewhere in the file.

## CLI Workspace Traversal & Write-If-Changed Semantics

When invoked from the command line via [`solix fmt`](../commands/fmt.md), `execute_fmt` in `crates/solix-toolchain/src/commands/fmt.rs` expands every path in `FmtArgs::files` (defaulting to the current working directory when empty). Explicit file paths are queued directly, directory paths are walked recursively by `collect_slx_files`, and any missing path aborts immediately with an error.

During directory traversal, `collect_slx_files` collects regular files with the `.slx` extension while skipping any directory whose name starts with `.` as well as `build`, `target`, `.cache`, and `node_modules`. For each collected file, `execute_fmt` compares the on-disk text against `solix_lsp::format_source(&file_content)`: unchanged files are skipped silently, modified files are either reported (`Would format: <path>`) under `--check` or written in place (`Formatted: <path>`), and `--check` exits with code `1` whenever at least one file required formatting.

---

## References

### Uses / Redirects To
- [Tools Index](README.md) — Parent Developer Tools specification group indexing the formatter alongside documentation generators.
- [`solix fmt`](../commands/fmt.md) — Documents CLI flags (`[FILES...]`, `--check`), console output, and exit codes for `execute_fmt`.
- [LSP Formatting Integration](../services/lsp/editing_and_highlighting.md) — Documents how the Language Server exposes `format_document` and `format_range` to editors.
- [Lexical Structure](../../language/lexical.md) — Defines the Solix string, character, comment, and operator tokens respected by the formatter scanner.

### Used By / Referenced From
- [Tools Index](README.md) — Indexes the Source Formatter Engine as the canonical `.slx` formatting specification.
- [`solix fmt`](../commands/fmt.md) — Delegates all token, indentation, and comment-preservation rules to this specification.
